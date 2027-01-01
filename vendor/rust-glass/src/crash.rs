//! A graphics driver is a part of the program that uses it, so its crash ends the program. No error
//! comes back, and whoever started it sees nothing at all. While a driver has something to prove, a
//! crash therefore starts the program once more, and that one draws another way.

use std::sync::OnceLock;

pub(crate) use imp::Watch;

/// Tells the program that is started again which way to draw crashed.
const CRASHED: &str = "RUST_GLASS_CRASHED";

/// The way to draw that ended the process before this one, which started this one again.
pub(crate) fn before() -> Option<&'static str> {
    static BEFORE: OnceLock<Option<String>> = OnceLock::new();
    let read = || {
        let way = std::env::var(CRASHED).ok().filter(|_| cfg!(windows))?;
        // What this program starts later has nothing to do with it.
        // SAFETY: on Windows other threads may use the environment meanwhile.
        unsafe { std::env::remove_var(CRASHED) };
        Some(way)
    };
    BEFORE.get_or_init(read).as_deref()
}

#[cfg(windows)]
mod imp {
    use super::CRASHED;
    use std::ffi::c_void;
    use std::process::Command;
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
    use std::sync::{Mutex, OnceLock, PoisonError, mpsc};
    use std::thread::{self, Thread};
    use std::time::Duration;

    /// The beginning of an `EXCEPTION_RECORD`.
    #[repr(C)]
    struct Record {
        code: u32,
        flags: u32,
        next: *const Record,
        address: *mut c_void,
    }
    /// An `EXCEPTION_POINTERS`.
    #[repr(C)]
    struct Pointers {
        record: *const Record,
        context: *const c_void,
    }
    type Filter = unsafe extern "system" fn(*const Pointers) -> i32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetUnhandledExceptionFilter(filter: Option<Filter>) -> Option<Filter>;
        fn GetModuleHandleExW(flags: u32, address: *const c_void, module: *mut *mut c_void) -> i32;
        fn GetModuleFileNameW(module: *mut c_void, name: *mut u16, size: u32) -> u32;
        fn GetCurrentProcess() -> *mut c_void;
        fn TerminateProcess(process: *mut c_void, code: u32) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn AllowSetForegroundWindow(process: u32) -> i32;
    }

    const STACK_OVERFLOW: u32 = 0xc000_00fd;
    /// How long it may take to start the program again.
    const PATIENCE: Duration = Duration::from_secs(if cfg!(test) { 3 } else { 30 });

    static WAY: Mutex<&str> = Mutex::new("");
    /// Runs [`help`].
    static HELPER: OnceLock<Option<Thread>> = OnceLock::new();
    /// The crash, for the helper.
    static ADDRESS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    static CODE: AtomicU32 = AtomicU32::new(0);

    /// Starts the program again after a crash, for as long as this is there.
    pub(crate) struct Watch(Option<Filter>);

    impl Watch {
        /// `way` is what the driver is used with, for [`super::before`].
        pub fn new(way: &'static str) -> Self {
            *WAY.lock().unwrap_or_else(PoisonError::into_inner) = way;
            HELPER.get_or_init(|| {
                let (ready, is_ready) = mpsc::channel();
                let helper = thread::Builder::new().name("crash helper".into()).spawn(move || {
                    let _ = ready.send(());
                    help()
                });
                // After a crash a thread may not start any more, not even one that is about to.
                let _ = is_ready.recv();
                helper.ok().map(|h| h.thread().clone())
            });
            // SAFETY: the filter is there as long as the program.
            Self(unsafe { SetUnhandledExceptionFilter(Some(crashed)) })
        }
    }

    impl Drop for Watch {
        fn drop(&mut self) {
            // SAFETY: this is what was set before.
            unsafe { SetUnhandledExceptionFilter(self.0) };
        }
    }

    /// Runs in the thread that crashed. That one starts the program again itself, if it can: it may hold
    /// the lock that Windows needs for this, when it crashed while a file was loaded.
    unsafe extern "system" fn crashed(info: *const Pointers) -> i32 {
        static BUSY: AtomicBool = AtomicBool::new(false);
        // SAFETY: Windows passes both, and they stay until this returns.
        let &Record { code, address, .. } = unsafe { &*(*info).record };
        if BUSY.swap(true, Ordering::Relaxed) {
            // Another thread crashed first.
            thread::sleep(PATIENCE);
            return 0;
        }
        if let Some(Some(helper)) = HELPER.get() {
            ADDRESS.store(address, Ordering::Relaxed);
            CODE.store(code, Ordering::Release);
            helper.unpark();
        }
        if code == STACK_OVERFLOW {
            // There is no room left for it here.
            thread::sleep(PATIENCE);
        } else {
            start_again(code, address);
        }
        // Windows goes on as with any other crash.
        0
    }

    fn help() {
        let code = loop {
            match CODE.load(Ordering::Acquire) {
                0 => thread::park(),
                code => break code,
            }
        };
        if code == STACK_OVERFLOW {
            start_again(code, ADDRESS.load(Ordering::Relaxed));
        } else {
            thread::sleep(PATIENCE);
        }
        // The other thread waits for something it will not get. A program that stays and shows nothing
        // is in the way of the next start.
        // SAFETY: it takes no pointer.
        unsafe { TerminateProcess(GetCurrentProcess(), code) };
    }

    /// Only returns when that fails.
    fn start_again(code: u32, address: *mut c_void) {
        let way = *WAY.lock().unwrap_or_else(PoisonError::into_inner);
        crate::gpu::trace(&format!("{way} crashed: {code:08x} in {}", place(address)));
        let again = std::env::current_exe()
            .and_then(|exe| Command::new(exe).args(std::env::args_os().skip(1)).env(CRASHED, way).spawn());
        let Ok(again) = again else { return };
        // SAFETY: neither takes a pointer. No code of the driver runs any more when the program ends this way.
        unsafe {
            // Its window may come to the front, as the one of this program could.
            AllowSetForegroundWindow(again.id());
            TerminateProcess(GetCurrentProcess(), code);
        }
    }

    /// The file that has the code at `address`, and how far into it. Windows writes both into its log too.
    fn place(address: *mut c_void) -> String {
        const BY_ADDRESS_WITHOUT_KEEPING_IT: u32 = 4 | 2;
        let (mut module, mut path) = (null_mut(), [0; 1024]);
        // SAFETY: both only write to what is passed, no more than its size.
        let length = unsafe {
            GetModuleHandleExW(BY_ADDRESS_WITHOUT_KEEPING_IT, address, &mut module);
            if module.is_null() { 0 } else { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) }
        };
        let path = String::from_utf16_lossy(&path[..length as usize]);
        // Without the folders, which can have the name of a person.
        let file = path.rsplit('\\').next().filter(|f| !f.is_empty()).unwrap_or("an unknown place");
        format!("{file}+{:#x}", address as usize - module as usize)
    }
}

#[cfg(not(windows))]
mod imp {
    pub(crate) struct Watch;

    impl Watch {
        pub fn new(_way: &'static str) -> Self {
            Self
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::process::Command;

    /// What a driver can do to a program. All of it happens in the process of `crashing_program`.
    fn crash(how: &str) {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn RaiseException(code: u32, flags: u32, count: u32, arguments: *const usize);
            fn CreateThread(security: usize, stack: usize, run: unsafe extern "system" fn(u64) -> u32, with: u64, flags: u32, id: usize) -> isize;
            fn WaitForSingleObject(thread: isize, milliseconds: u32) -> u32;
        }
        #[link(name = "ntdll")]
        unsafe extern "system" {
            fn LdrLockLoaderLock(flags: u32, disposition: *mut u32, cookie: *mut usize) -> i32;
        }
        #[allow(unconditional_recursion)]
        fn deeper(n: u64) -> u64 {
            let room = std::hint::black_box([n; 64]);
            deeper(n + 1) + room[3]
        }
        unsafe extern "system" fn fill(n: u64) -> u32 {
            deeper(n) as u32
        }
        match how {
            "null" => unsafe { std::ptr::null_mut::<u32>().write_volatile(1) },
            "thread" => std::thread::spawn(|| crash("null")).join().unwrap(),
            "threads" => {
                let together = std::sync::Barrier::new(8);
                std::thread::scope(|all| {
                    for _ in 0..8 {
                        all.spawn(|| {
                            together.wait();
                            crash("null")
                        });
                    }
                })
            }
            // The threads of Rust keep some room for the time after.
            "stack" => assert_ne!(deeper(1), 0),
            // Those of a driver do not.
            "driver-stack" => unsafe {
                WaitForSingleObject(CreateThread(0, 0, fill, 1, 0, 0), u32::MAX);
            },
            "instruction" => unsafe { std::arch::asm!("ud2") },
            // While Windows calls into the files of the program, as it does when it loads one.
            "loading" => {
                struct Last;
                impl Drop for Last {
                    fn drop(&mut self) {
                        crash("null")
                    }
                }
                thread_local!(static LAST: Last = const { Last });
                std::thread::spawn(|| LAST.with(|_| {})).join().unwrap()
            }
            // Holds the lock that a new thread waits for, and starting a program waits for that thread.
            "stuck" | "stuck-full" => unsafe {
                assert_eq!(LdrLockLoaderLock(0, &mut 0, &mut 0), 0);
                std::thread::spawn(|| {});
                std::thread::sleep(std::time::Duration::from_secs(1));
                if how == "stuck" { crash("null") } else { assert_ne!(deeper(1), 0) }
            },
            // An exception of C++ that nobody catches.
            "exception" => unsafe { RaiseException(0xe06d_7363, 1, 0, std::ptr::null()) },
            _ => panic!("no crash is called {how}"),
        }
        unreachable!("{how} did not crash");
    }

    struct Ran {
        /// By the program, and by all that came of it.
        said: Vec<String>,
        /// What it wrote down about its crashes.
        written: Vec<String>,
        code: u32,
    }

    /// Runs `crashing_program`.
    fn run(plan: &str) -> Ran {
        static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let number = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let trace = std::env::temp_dir().join(format!("rust-glass-crash-{}-{number}", std::process::id()));
        let out = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash::tests::crashing_program", "--ignored", "--nocapture"])
            .env("RUST_GLASS_TEST_PLAN", plan)
            .env("RUST_GLASS_STARTUP_TRACE", &trace)
            .output()
            .unwrap();
        let written = std::fs::read_to_string(&trace).unwrap_or_default();
        let _ = std::fs::remove_file(&trace);
        let text = String::from_utf8_lossy(&out.stdout);
        Ran {
            said: text.lines().filter_map(|l| l.split_once("said: ")).map(|(_, said)| said.to_owned()).collect(),
            written: written.lines().map(str::to_owned).collect(),
            code: out.status.code().unwrap() as u32,
        }
    }

    /// Crashes with each step of its plan that is still ahead, one per process.
    #[test]
    #[ignore = "a program for the tests below, which start it"]
    fn crashing_program() {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn SetErrorMode(mode: u32) -> u32;
        }
        let Ok(plan) = std::env::var("RUST_GLASS_TEST_PLAN") else { return };
        // Nobody is there to close a window about the crash, or to end a process that hangs.
        unsafe { SetErrorMode(3) };
        let (ready, is_ready) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            ready.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_secs(20));
            // An `exit` waits for the same lock as a program that hangs.
            std::process::abort();
        });
        is_ready.recv().unwrap();
        println!("said: after {:?}", before());
        let mut steps = plan.split_whitespace();
        let Some(step) = steps.next() else { return println!("said: works") };
        // The next process goes on with the rest.
        unsafe { std::env::set_var("RUST_GLASS_TEST_PLAN", steps.collect::<Vec<_>>().join(" ")) };
        let (way, how) = step.split_once(':').unwrap();
        match way {
            "dx12" => {
                let _watch = Watch::new("dx12");
                crash(how)
            }
            "vulkan" => {
                let _watch = Watch::new("vulkan");
                crash(how)
            }
            "over" => {
                drop(Watch::new("dx12"));
                crash(how)
            }
            _ => panic!("{way}"),
        }
    }

    /// Before Windows calls anybody about a crash, it puts the registers of the processor on the stack.
    /// Some Xeons have AMX, and its registers alone are 8 KB. A full stack has less than 12 KB left, which
    /// is not enough then, so no program hears of it.
    fn has_amx() -> bool {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetEnabledXStateFeatures() -> u64;
        }
        const TILES: u64 = 1 << 18;
        unsafe { GetEnabledXStateFeatures() & TILES != 0 }
    }

    #[test]
    fn a_crash_starts_the_program_again() {
        for (how, code) in [
            ("null", 0xc000_0005),
            ("thread", 0xc000_0005),
            ("threads", 0xc000_0005),
            ("stack", 0xc000_00fd),
            ("driver-stack", 0xc000_00fd),
            ("instruction", 0xc000_001d),
            ("loading", 0xc000_0005),
            ("exception", 0xe06d_7363),
        ] {
            if how == "driver-stack" && has_amx() {
                continue;
            }
            let Ran { said, written, code: ended } = run(&format!("dx12:{how}"));
            assert_eq!(said, ["after None", r#"after Some("dx12")"#, "works"], "{how} ended with {ended:08x} and wrote {written:?}");
            assert_eq!(ended, code, "{how}");
            assert_eq!(written.len(), 1, "{how}: only one thread may start the program: {written:?}");
            assert!(written[0].starts_with(&format!("dx12 crashed: {code:08x} in ")) && written[0].contains("+0x"), "{how}: {written:?}");
            assert!(!written[0].contains('\\'), "no folders: {written:?}");
        }
    }

    #[test]
    fn a_second_crash_does_so_too() {
        let said = run("dx12:null vulkan:null").said;
        assert_eq!(said, ["after None", r#"after Some("dx12")"#, r#"after Some("vulkan")"#, "works"]);
    }

    /// A program that stays and shows nothing is in the way of the next start, so it is worse than a
    /// crash.
    #[test]
    fn a_crash_ends_the_program_even_when_it_cannot_start_again() {
        std::thread::scope(|all| {
            for (how, code) in [("stuck", 0xc000_0005), ("stuck-full", 0xc000_00fd)].repeat(4) {
                all.spawn(move || assert_eq!(run(&format!("dx12:{how}")).code, code, "{how}"));
            }
        });
    }

    #[test]
    fn a_crash_later_on_is_left_to_windows() {
        let ran = run("over:null");
        assert_eq!((ran.said, ran.written, ran.code), (vec!["after None".to_owned()], vec![], 0xc000_0005));
    }
}
