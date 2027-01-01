//! What becomes of a program whose graphics driver crashes. It has to come back by itself, and to
//! draw another way.
//!
//! Each scene is a program of its own with a window that nobody sees, so this has a `main` instead
//! of the test harness: Windows wants the window in the main thread. It works without a graphics
//! card too, but shows less then. `RUST_GLASS_TEST_WINDOW=1` adds the scenes that need a window in
//! sight for a moment.

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    if let Ok(scene) = std::env::var("RUST_GLASS_TEST_SCENE") {
        program::run(&scene);
    } else if !std::env::args().skip(1).any(|a| !a.starts_with('-')) {
        // Somebody who asks for a test by its name means another one.
        scenes::play_all();
    }
}

/// What the scenes run.
#[cfg(windows)]
mod program {
    use rust_glass::context::HostCommand;
    use rust_glass::{App, Color, Context, FrameInfo, GraphicsNote, ImageId, Options, rect};
    use std::cell::Cell;
    use std::ffi::{CStr, c_void};
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use std::sync::{Arc, OnceLock};
    use std::time::Duration;
    use winit::window::Window;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetErrorMode(mode: u32) -> u32;
        fn GetModuleHandleA(name: *const i8) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const i8) -> *const c_void;
        fn LoadLibraryA(name: *const i8) -> *mut c_void;
        fn VirtualProtect(at: *mut c_void, size: usize, new: u32, old: *mut u32) -> i32;
    }

    fn say(what: &str) {
        println!("said: {what}");
    }

    /// As a driver does it: an access violation, and nothing that Rust could catch.
    fn crash() {
        unsafe { std::ptr::null_mut::<u32>().write_volatile(1) }
    }

    fn module(name: &CStr) -> *mut c_void {
        unsafe { GetModuleHandleA(name.as_ptr()) }
    }

    /// Takes the device away from wgpu, as an update of the driver does. Whoever asks Direct3D for the
    /// device of a graphics card gets the same one.
    fn remove_device() {
        type Create = unsafe extern "system" fn(*mut c_void, u32, *const u128, *mut *mut *const [*const c_void; 59]) -> i32;
        type Remove = unsafe extern "system" fn(*mut c_void);
        const LEVEL_11: u32 = 0xb000;
        // ID3D12Device5: 8b4f173b-2fea-4b80-8f58-4307191ab95d
        const DEVICE: u128 = u128::from_le_bytes([
            0x3b, 0x17, 0x4f, 0x8b, 0xea, 0x2f, 0x80, 0x4b, 0x8f, 0x58, 0x43, 0x07, 0x19, 0x1a, 0xb9, 0x5d,
        ]);
        let mut device = std::ptr::null_mut();
        unsafe {
            let create: Create = std::mem::transmute(GetProcAddress(module(c"d3d12.dll"), c"D3D12CreateDevice".as_ptr()));
            assert_eq!(create(std::ptr::null_mut(), LEVEL_11, &DEVICE, &mut device), 0);
            let remove: Remove = std::mem::transmute((**device)[58]);
            remove(device.cast());
        }
    }

    type Adapter = *mut *const [*const c_void; 11];
    type Adapters = unsafe extern "system" fn(*mut c_void, u32, *mut Adapter) -> i32;
    /// How DXGI lists the adapters itself.
    static ALL: OnceLock<Adapters> = OnceLock::new();

    /// Lists only the adapter that Windows has made of software.
    unsafe extern "system" fn without_cards(factory: *mut c_void, mut index: u32, found: *mut Adapter) -> i32 {
        const SOFTWARE: u64 = 2;
        let mut number = 0;
        unsafe {
            loop {
                let error = ALL.get().unwrap()(factory, number, found);
                if error != 0 {
                    return error;
                }
                let adapter = *found;
                // A DXGI_ADAPTER_DESC1, with its flags at the end.
                let mut about = [0u64; 39];
                let describe: unsafe extern "system" fn(Adapter, *mut [u64; 39]) -> i32 = std::mem::transmute((**adapter)[10]);
                assert_eq!(describe(adapter, &mut about), 0);
                if about[38] & SOFTWARE != 0 {
                    if index == 0 {
                        return 0;
                    }
                    index -= 1;
                }
                let release: unsafe extern "system" fn(Adapter) -> u32 = std::mem::transmute((**adapter)[2]);
                release(adapter);
                number += 1;
            }
        }
    }

    /// From now on this program is on a computer whose graphics driver is missing or turned off.
    fn hide_cards() {
        type Create = unsafe extern "system" fn(*const u128, *mut *mut *mut [*const c_void; 13]) -> i32;
        const READ_AND_WRITE: u32 = 4;
        // IDXGIFactory1: 770aae78-f26f-4dba-a829-253c83d1b387
        const FACTORY: u128 = u128::from_le_bytes([
            0x78, 0xae, 0x0a, 0x77, 0x6f, 0xf2, 0xba, 0x4d, 0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87,
        ]);
        let mut factory = null_mut();
        unsafe {
            let create: Create = std::mem::transmute(GetProcAddress(LoadLibraryA(c"dxgi.dll".as_ptr()), c"CreateDXGIFactory1".as_ptr()));
            assert_eq!(create(&FACTORY, &mut factory), 0);
            // All factories share this table.
            let list = &raw mut (**factory)[12];
            ALL.set(std::mem::transmute::<*const c_void, Adapters>(*list)).unwrap();
            assert_ne!(VirtualProtect(list.cast(), size_of_val(&*list), READ_AND_WRITE, &mut 0), 0);
            *list = without_cards as *const c_void;
        }
    }

    /// Stands in for the driver. wgpu logs a line from inside each call that makes a pipeline, and
    /// there this crashes, at the pipeline with that number.
    struct Driver(u32);
    static MADE: AtomicU32 = AtomicU32::new(0);

    impl log::Log for Driver {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }
        fn log(&self, line: &log::Record) {
            let line = line.args().to_string();
            let made = line.starts_with("Device::create_render_pipeline") || line.starts_with("Device::create_compute_pipeline");
            if made && MADE.fetch_add(1, Relaxed) + 1 == self.0 {
                crash();
            }
        }
        fn flush(&self) {}
    }

    struct Picture {
        scene: String,
        /// How often [`App::see_through`] was asked: first for the window, then with each graphics.
        asked: Cell<u32>,
        frames: u32,
        image: Option<ImageId>,
        window: Option<Arc<Window>>,
    }

    impl App for Picture {
        fn see_through(&self) -> bool {
            self.asked.set(self.asked.get() + 1);
            match (&*self.scene, self.asked.get()) {
                ("crash with every graphics", 2..) | ("later the device goes and the next one crashes", 4) => crash(),
                ("the driver refuses once", 2) => panic!("as wgpu does when a pipeline cannot be made"),
                ("started twice", 2) => {
                    let _ = std::process::Command::new(std::env::current_exe().unwrap()).env("RUST_GLASS_TEST_SCENE", "draw").status();
                }
                _ => {}
            }
            false
        }

        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            if self.scene == "crash in the first picture" && !ctx.software_renderer() {
                crash();
            }
            self.frames += 1;
            if self.scene.starts_with("back from the tray") && self.frames == 1 && !rust_glass::after_crash() {
                return;
            }
            if self.scene.starts_with("later") && self.frames < 20 {
                if self.frames == 4 && self.scene.contains("the device goes") && !rust_glass::after_crash() {
                    remove_device();
                }
                // As on the page of an artist, there comes a picture that needs a pipeline of its own.
                if self.frames > 3 {
                    let image = *self.image.get_or_insert_with(|| ctx.add_image(2, 2, vec![200; 16]));
                    let (whole, place) = (rect(0.0, 0.0, 1.0, 1.0), rect(0.0, 0.0, 90.0, 90.0));
                    ctx.background().soft_image(place, image, whole, Color::WHITE, 0.0, 8.0, 0.5, 1.0, 0.0, 0.0, 0.0);
                }
                return ctx.request_repaint();
            }
            say(&format!("drew with {}", ctx.graphics));
            for driver in [c"d3d12.dll", c"vulkan-1.dll"] {
                if !module(driver).is_null() {
                    say(&format!("has {}", driver.to_string_lossy()));
                }
            }
            ctx.host_commands.push(HostCommand::Close);
        }

        fn host_window(&mut self, window: Arc<Window>) {
            self.window = Some(window);
        }

        fn minimized_interval(&self) -> Option<Duration> {
            self.scene.starts_with("back from the tray").then_some(Duration::from_millis(50))
        }

        /// The window has been gone for so long that all pipelines are too.
        fn sleep(&mut self, _: &mut Context) {
            say("sleeps");
            self.window.as_ref().unwrap().set_visible(true);
        }

        fn closed(&mut self) {
            if self.scene == "crash at the end" {
                crash();
            }
        }
    }

    pub fn run(scene: &str) {
        // Nobody is there to close a message about the crash, or to end a program that hangs.
        unsafe { SetErrorMode(3) };
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(60));
            // An `exit` waits for the same lock as a program that hangs.
            std::process::abort();
        });
        say(if rust_glass::after_crash() { "started again" } else { "started" });
        if scene.ends_with("without a card") {
            hide_cards();
        }
        if let Some((_, number)) = scene.split_once("crash at pipeline ") {
            // Only the first driver does it.
            let number = if rust_glass::after_crash() { 0 } else { number.parse().unwrap() };
            log::set_logger(Box::leak(Box::new(Driver(number)))).unwrap();
            log::set_max_level(log::LevelFilter::Trace);
        }
        let options = Options {
            title: "rust-glass test".into(),
            size: (120.0, 120.0),
            min_size: (100.0, 100.0),
            visible: scene.starts_with("later"),
            graphics_note: Some(GraphicsNote { file: std::env::var_os("RUST_GLASS_TEST_NOTE").unwrap().into(), version: "1".into() }),
            ..Default::default()
        };
        let picture = Picture { scene: scene.into(), asked: Cell::new(0), frames: 0, image: None, window: None };
        match rust_glass::run(options, picture) {
            Ok(()) => say("ended"),
            Err(e) => say(&format!("could not start: {e}")),
        }
    }
}

#[cfg(windows)]
mod scenes {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::{Condvar, Mutex};

    const CRASHED: i32 = 0xc000_0005_u32 as i32;

    struct Played {
        said: Vec<String>,
        code: Option<i32>,
    }

    impl Played {
        fn starts(&self) -> usize {
            self.said.iter().filter(|s| s.starts_with("started")).count()
        }
        /// What each picture was drawn with.
        fn drawn(&self) -> Vec<&str> {
            self.said.iter().filter_map(|s| s.strip_prefix("drew with ")).collect()
        }
        fn failed(&self) -> bool {
            self.said.last().is_some_and(|s| s.starts_with("could not start: "))
        }
    }

    /// The folder of one test, with the note about the graphics.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("rust-glass-driver-{}-{name}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
        fn note(&self) -> PathBuf {
            self.0.join("graphics.txt")
        }
        fn text(&self) -> Option<String> {
            std::fs::read_to_string(self.note()).ok()
        }
        fn play(&self, scene: &str) -> Played {
            play(scene, &self.note())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Runs a program until it and all that it started have ended. Each has graphics of its own, and
    /// not every computer has the memory for all at once, so the others wait for their turn.
    fn play(scene: &str, note: &Path) -> Played {
        static FREE: Mutex<u32> = Mutex::new(4);
        static NEXT: Condvar = Condvar::new();
        *NEXT.wait_while(FREE.lock().unwrap(), |free| *free == 0).unwrap() -= 1;
        let out = Command::new(std::env::current_exe().unwrap())
            .env("RUST_GLASS_TEST_SCENE", scene)
            .env("RUST_GLASS_TEST_NOTE", note)
            .env_remove("WGPU_BACKEND")
            // Vulkan has no card to offer either.
            .envs(scene.ends_with("without a card").then_some(("VK_LOADER_DRIVERS_DISABLE", "*")))
            .output();
        *FREE.lock().unwrap() += 1;
        NEXT.notify_one();
        let out = out.unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let said = text.lines().filter_map(|l| l.strip_prefix("said: ")).map(str::to_owned).collect();
        Played { said, code: out.status.code() }
    }

    pub fn play_all() {
        let folder = Folder::new("usual");
        let usual = folder.play("draw");
        println!("a start as usual: {:?}", usual.said);
        assert_eq!((usual.starts(), usual.drawn().len(), usual.code), (1, 1, Some(0)));
        assert_eq!(folder.text(), None, "nothing to remember when nothing happens");
        let usual = usual.drawn()[0];
        let dx12 = usual.contains("Dx12") && !by_processor(usual);

        // The rest does not depend on each other.
        std::thread::scope(|all| {
            let mut running = vec![
                ("crash in the first picture", all.spawn(first_picture)),
                ("the note cannot be written", all.spawn(no_note)),
                ("crash with every graphics", all.spawn(every_way)),
                ("the driver refuses", all.spawn(|| refuses(usual))),
                ("started twice", all.spawn(|| twice(usual))),
                ("crash at the end", all.spawn(at_the_end)),
                ("no graphics card", all.spawn(no_card)),
            ];
            if dx12 {
                running.push(("crash at a pipeline", all.spawn(at_a_pipeline)));
                if std::env::var_os("RUST_GLASS_TEST_WINDOW").is_some() {
                    running.push(("crash at a later pipeline", all.spawn(at_a_later_pipeline)));
                    running.push(("the device goes", all.spawn(device_goes)));
                    running.push(("back from the tray", all.spawn(back_from_the_tray)));
                }
            }
            let bad: Vec<_> = running.into_iter().filter_map(|(name, scene)| scene.join().is_err().then_some(name)).collect();
            assert!(bad.is_empty(), "failed: {bad:?}");
        });
        println!("all scenes went well");
    }

    /// Whether a picture was drawn without a graphics card.
    fn by_processor(drawn: &str) -> bool {
        drawn.starts_with("Software") || drawn.contains(", Cpu, ")
    }

    fn first_picture() {
        let folder = Folder::new("first-picture");
        let played = folder.play("crash in the first picture");
        if played.starts() == 1 {
            // Without a graphics card there is no driver that could crash.
            assert!(by_processor(played.drawn()[0]), "{:?}", played.said);
            return assert_eq!(folder.text(), None);
        }
        assert_eq!(played.drawn(), ["Software, after a crash"], "{:?}", played.said);
        assert_eq!(folder.text().as_deref(), Some("1 software works\n"));
        // The next start knows, and leaves the drivers alone.
        let next = folder.play("crash in the first picture");
        assert_eq!(next.said, ["started", "drew with Software, after a crash", "ended"]);
    }

    fn no_note() {
        let folder = Folder::new("no-note");
        let played = play("crash in the first picture", &folder.0.join("missing").join("graphics.txt"));
        assert!(by_processor(played.drawn()[0]), "{:?}", played.said);
        assert!(played.starts() <= 3, "{:?}", played.said);
    }

    fn every_way() {
        let folder = Folder::new("every-way");
        let played = folder.play("crash with every graphics");
        assert!(played.failed() && played.drawn().is_empty(), "it has to say so: {:?}", played.said);
        assert!((2..=4).contains(&played.starts()), "{:?}", played.said);
    }

    fn refuses(usual: &str) {
        let folder = Folder::new("refuses");
        let played = folder.play("the driver refuses once");
        assert_eq!(played.starts(), 1, "no crash, so no new start: {:?}", played.said);
        if by_processor(usual) {
            assert!(played.failed(), "{:?}", played.said);
        } else {
            assert!(!played.drawn().is_empty() && played.drawn()[0] != usual, "{:?}", played.said);
        }
        assert_eq!(folder.text(), None, "it may work next time");
    }

    fn twice(usual: &str) {
        let folder = Folder::new("twice");
        let played = folder.play("started twice");
        assert_eq!(played.drawn(), [usual, usual], "the second start takes the first for crashed");
        assert_eq!(folder.text(), None);
    }

    fn at_the_end() {
        let folder = Folder::new("at-the-end");
        let played = folder.play("crash at the end");
        assert_eq!((played.starts(), played.code), (1, Some(CRASHED)), "{:?}", played.said);
        assert_eq!(folder.text(), None, "the graphics worked");
    }

    /// Nothing crashes there. The device that Windows has made of software stays, because overlays such as
    /// RivaTuner go on using the first one they see. With a driver, the next start takes the card again.
    fn no_card() {
        let folder = Folder::new("no-card");
        let played = folder.play("draw without a card");
        assert_eq!((played.starts(), played.drawn().len(), played.code), (1, 1, Some(0)), "{:?}", played.said);
        assert!(played.drawn()[0].starts_with("Microsoft Basic Render Driver"), "{:?}", played.said);
        assert_eq!(folder.text(), None);
    }

    /// What the reports were about, for each of the pipelines there are when the first picture is drawn.
    fn at_a_pipeline() {
        std::thread::scope(|all| {
            for number in 1..=8 {
                all.spawn(move || {
                    let folder = Folder::new(&format!("pipeline-{number}"));
                    let played = folder.play(&format!("crash at pipeline {number}"));
                    let drawn = played.drawn();
                    assert_eq!((played.starts(), drawn.len()), (2, 1), "pipeline {number}: {:?}", played.said);
                    assert!(!drawn[0].contains("Dx12"), "pipeline {number}: {:?}", played.said);
                });
            }
        });
    }

    fn at_a_later_pipeline() {
        let folder = Folder::new("later");
        let played = folder.play("later crash at pipeline 9");
        assert_eq!((played.starts(), played.drawn().len()), (2, 1), "{:?}", played.said);
        assert!(!played.drawn()[0].contains("Dx12"), "{:?}", played.said);
    }

    /// A window that comes back after a while has all of its pipelines made again.
    fn back_from_the_tray() {
        let folder = Folder::new("tray");
        let played = folder.play("back from the tray");
        assert_eq!((played.starts(), played.drawn().len(), played.code), (1, 1, Some(0)), "{:?}", played.said);
        assert!(played.said.contains(&"sleeps".to_owned()), "{:?}", played.said);
        assert_eq!(folder.text(), None);
        let played = folder.play("back from the tray, crash at pipeline 9");
        assert!(played.said.contains(&"sleeps".to_owned()), "{:?}", played.said);
        assert_eq!((played.starts(), played.drawn().len()), (2, 1), "{:?}", played.said);
        assert!(!played.drawn()[0].contains("Dx12"), "{:?}", played.said);
    }

    fn device_goes() {
        let folder = Folder::new("device-goes");
        let played = folder.play("later the device goes");
        let drawn = played.drawn();
        assert_eq!((played.starts(), drawn.len()), (1, 1), "it has to draw on: {:?}", played.said);
        assert!(!by_processor(drawn[0]), "{:?}", played.said);
        assert_eq!(folder.text(), None);
        let played = folder.play("later the device goes and the next one crashes");
        assert_eq!((played.starts(), played.drawn().len()), (2, 1), "{:?}", played.said);
        assert!(!played.drawn()[0].contains("Dx12"), "{:?}", played.said);
    }
}
