//! Window host: event loop, surface, clipboard, input method and the bridge
//! to screen readers. Draws only when something changes; an idle window uses
//! no CPU or GPU time.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{Seek as _, Write as _};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WKey, KeyCode, NamedKey, PhysicalKey};
use winit::window::Theme as WinitTheme;
use winit::window::{CursorIcon, Window, WindowId};

use crate::clipboard::Clipboard;
use crate::color::Color;
use crate::context::{Context, Cursor, HostCommand, Waker};
use crate::geometry::{Rect, vec2};
pub use crate::gpu::{FrameStats, Quality};
use crate::gpu::{Gpu, Renderer};
use crate::input::{Event, Key, Modifiers};

/// Timings of recent frames, passed to [`App::update`].
///
/// `ui_ms`, `encode_ms`, `interval_ms` and `gpu.gpu_ms` are smoothed over
/// many frames, which suits a readout. To find a hitch, look at [`Self::last`]
/// and [`Self::peak`], or set the environment variable `RUST_GLASS_TRACE` to a
/// file name to have every frame written there.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameInfo {
    /// Time spent in UI code and building the draw list, in milliseconds.
    pub ui_ms: f32,
    /// Time spent sending the frame to the GPU, in milliseconds.
    pub encode_ms: f32,
    /// What the renderer did.
    pub gpu: FrameStats,
    /// Time between frames while animating, in milliseconds.
    pub interval_ms: f32,
    /// The last frame, not smoothed.
    pub last: FrameTimes,
    /// The slowest values of the frames in the last two seconds.
    pub peak: FrameTimes,
    /// Frames per second of the display the window is on, 0 while unknown.
    pub refresh_hz: f32,
}

/// Timings of one frame, or the largest of several. See [`FrameInfo`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameTimes {
    /// Time in UI code and building the draw list, in milliseconds.
    pub ui_ms: f32,
    /// Time sending the frame to the GPU, in milliseconds.
    pub encode_ms: f32,
    /// GPU time in milliseconds, where the GPU can measure it. The GPU
    /// reports it a frame or two late.
    pub gpu_ms: Option<f32>,
    /// Time since the frame before, in milliseconds. 0 after an idle gap.
    pub interval_ms: f32,
}

impl FrameTimes {
    fn max(self, o: FrameTimes) -> FrameTimes {
        FrameTimes {
            ui_ms: self.ui_ms.max(o.ui_ms),
            encode_ms: self.encode_ms.max(o.encode_ms),
            gpu_ms: match (self.gpu_ms, o.gpu_ms) {
                (Some(a), Some(b)) => Some(a.max(b)),
                (a, b) => a.or(b),
            },
            interval_ms: self.interval_ms.max(o.interval_ms),
        }
    }
}

/// The largest timings of the last two seconds.
#[derive(Default)]
pub(crate) struct Peaks(VecDeque<(f64, FrameTimes)>);

impl Peaks {
    pub(crate) fn add(&mut self, time: f64, t: FrameTimes) -> FrameTimes {
        self.0.push_back((time, t));
        while self.0.front().is_some_and(|(at, _)| time - at > 2.0) {
            self.0.pop_front();
        }
        self.0.iter().fold(FrameTimes::default(), |m, (_, t)| m.max(*t))
    }
}

/// Your application. [`run`] calls it to draw each frame.
pub trait App {
    /// Use native window frames unless the application draws its own.
    fn decorations(&self) -> bool { true }
    /// Corner radius of the window in points, for an application that draws its
    /// own frame. Corners stay square when maximized, in full screen and where
    /// the surface cannot be transparent. Read when the window is created.
    fn corner_radius(&self) -> f32 { 0.0 }
    /// Lets the desktop show where [`Context::clear_color`] is not opaque and nothing is painted.
    /// Read when the window is created.
    fn see_through(&self) -> bool { false }
    /// Width in UI points from the left edge that reveals the desktop behind the
    /// window through a native sidebar backdrop on macOS, and whether that backdrop
    /// uses a dark appearance. The rest of the window stays opaque for direct
    /// Metal compositing. Returning `0.0` keeps the whole window opaque.
    fn see_through_left(&self) -> (f32, bool) { (0.0, true) }
    /// Minimum time between scheduled frames. None allows display refresh rate.
    fn frame_limit(&self) -> Option<Duration> { None }
    /// How much larger than usual the interface is drawn. It stops where the window
    /// would have less room than [`Options::min_size`].
    fn zoom(&self) -> f32 { 1.0 }
    /// Opt in to servicing background work without drawing a minimized window.
    fn minimized_interval(&self) -> Option<Duration> { None }
    /// Service non-visual work at the interval requested above.
    fn minimized_update(&mut self) {}
    /// The window has been out of sight for a while. Drop images and pages that the
    /// frame it comes back with does not need. Needs [`Self::minimized_interval`].
    fn rest(&mut self, _ctx: &mut Context) {}
    /// The app keeps running without a window, so what draws is gone, and with it every image that was
    /// added. Drop their ids, and what else only a window needs.
    fn sleep(&mut self, _ctx: &mut Context) {}
    /// The window is about to be back after [`Self::sleep`]. Load the images again that
    /// [`Self::setup`] loaded.
    fn awake(&mut self, _ctx: &mut Context) {}
    /// Images of the last frame are on their way and will be there in a moment. A window that comes
    /// back after [`Self::sleep`] waits a little for them.
    fn loading(&self) -> bool { false }
    /// Retain the host window when native integration needs a live window handle.
    /// Called again when a window that Wayland had to destroy to hide it is back.
    fn host_window(&mut self, window: Arc<Window>) { self.window_created(&window); }
    /// The window is about to be destroyed, because Wayland cannot hide one or the app
    /// ends there. Drop every handle from [`Self::host_window`], or it stays open.
    fn window_dropped(&mut self) {}
    /// A [`Waker`] was used. Runs at once, also while the window is hidden or gets no frames.
    fn woken(&mut self, _ctx: &mut Context) {}
    /// Called last, when the window is gone. Slow goodbyes belong here.
    fn closed(&mut self) {}
    /// Called once, before the first frame. Load images here.
    fn setup(&mut self, _ctx: &mut Context) {}
    /// Describes the whole interface for this frame. Runs only when something
    /// changed or an animation is running.
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo);
    /// Called when a file is dropped on the window.
    fn file_dropped(&mut self, _ctx: &mut Context, _path: &std::path::Path) {}
    /// Called when the user closes the window. Return `false` to keep the
    /// app running, for example after hiding the window with
    /// [`Context::hide_window`] to keep it in the tray.
    fn close_requested(&mut self, _ctx: &mut Context) -> bool {
        true
    }
    /// Called once with the window, after it is created and before it is
    /// shown. It gives the platform handle for calls rust-glass does not make
    /// itself, through `winit::raw_window_handle::HasWindowHandle`.
    fn window_created(&mut self, _window: &winit::window::Window) {}
}

/// An image for the window and the task bar, in RGBA order with 8 bits per
/// channel.
#[derive(Clone, Debug)]
pub struct WindowIcon {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The pixels, row by row.
    pub rgba: Vec<u8>,
}

/// Settings of the window opened by [`run`].
#[derive(Clone, Debug)]
pub struct Options {
    /// Window title.
    pub title: String,
    /// Wayland app id and X11 window class: the name of the `.desktop` file.
    pub app_id: String,
    /// Initial size in points. The window is made smaller if the screen is.
    pub size: (f32, f32),
    /// Outer position in desktop pixels to reopen the window at. `None` centers it on its monitor.
    pub position: Option<(i32, i32)>,
    /// Smallest size in points.
    pub min_size: (f32, f32),
    /// Wait for the display refresh before showing a frame.
    pub vsync: bool,
    /// Prefer the integrated GPU on machines with two. With `false` the system
    /// chooses, keeping the first GPU it lists. That is usually the one driving
    /// the main display, and on Windows Settings > Display > Graphics can change
    /// it per app. On Wayland it stays off: with the compositor on a discrete
    /// NVIDIA card, preferring an AMD iGPU made Cogl reject its dmabufs. X11 and
    /// macOS keep the integrated preference.
    pub low_power: bool,
    /// Show the window once the first frame is ready. With `false` the app
    /// starts hidden and shows it with [`Context::show_window`].
    pub visible: bool,
    /// Icon of the window and the task bar. Windows and X11 only.
    pub icon: Option<WindowIcon>,
    /// The title bar follows [`Theme::dark`](crate::Theme::dark): a dark
    /// title bar on a dark theme.
    pub title_bar_follows_theme: bool,
    /// Title bar background for the light and the dark theme. Windows 11
    /// only; elsewhere the system draws the title bar.
    pub title_bar_colors: Option<[Color; 2]>,
    /// Remembers a graphics driver that takes the program down, and starts the program again without
    /// it. Windows only.
    pub graphics_note: Option<GraphicsNote>,
}

/// A small file that is there while the graphics start. A driver that crashes ends the program, and
/// no error comes back to try something else after. So the program is started again, finds the file
/// and goes on with the next way. With another version of the app all of them get their chance again.
#[derive(Clone, Debug)]
pub struct GraphicsNote {
    /// Its folder has to exist.
    pub file: PathBuf,
    /// Version of the app, without spaces.
    pub version: String,
}

/// The ways to draw, in the order they are tried on Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Way {
    Dx12,
    Vulkan,
    /// The processor draws, and no driver is needed.
    Software,
    /// Whatever there is: on other systems, and where somebody chose a backend by hand.
    Any,
}

impl Way {
    fn all() -> &'static [Way] {
        // Who chooses a backend by hand wants that one.
        let by_hand = std::env::var_os("WGPU_BACKEND").is_some();
        if cfg!(windows) && !by_hand { &[Way::Dx12, Way::Vulkan, Way::Software] } else { &[Way::Any] }
    }

    fn name(self) -> &'static str {
        match self {
            Way::Dx12 => "dx12",
            Way::Vulkan => "vulkan",
            Way::Software => "software",
            Way::Any => "any",
        }
    }
}

impl GraphicsNote {
    /// The way to start with: the one that worked, or the one after the one that did not come back.
    fn way(&self) -> Way {
        let text = std::fs::read_to_string(&self.file).unwrap_or_default();
        let mut words = text.split_whitespace();
        if words.next() != Some(self.version.as_str()) {
            return Way::Dx12;
        }
        match (words.next(), words.next()) {
            (Some("dx12"), Some("trying")) | (Some("vulkan"), Some("works")) => Way::Vulkan,
            (Some("vulkan" | "software"), _) => Way::Software,
            _ => Way::Dx12,
        }
    }

    fn text(&self, way: Way, state: &str) -> String {
        format!("{} {} {state}\n", self.version, way.name())
    }

    /// Nobody else can read the note while it is open. A program that is started twice must not
    /// take the first one for crashed. One that did crash still has it until the system is done
    /// with that process, so the start after it has to `wait`.
    fn open(&self, wait: bool) -> std::io::Result<File> {
        const SHARING_VIOLATION: i32 = 32;
        let mut options = File::options();
        options.write(true).create(true).truncate(true);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
        let until = Instant::now() + Duration::from_secs(if wait { 10 } else { 0 });
        loop {
            match options.open(&self.file) {
                Err(e) if e.raw_os_error() == Some(SHARING_VIOLATION) && Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                opened => return opened,
            }
        }
    }
}

/// Whether a graphics driver took this program down and it was started again, which it is with a
/// [`GraphicsNote`]. The process that crashed may still be about to end. Wait for it before you
/// ask for what only one can have, such as a lock.
pub fn after_crash() -> bool {
    crate::crash::before().is_some()
}

/// For as long as this is there, a crash is held against the way to draw.
struct Trial {
    /// The way that the next start begins with, unless this one crashes.
    keep: Way,
    note: GraphicsNote,
    open: Option<File>,
    _watch: crate::crash::Watch,
}

impl Trial {
    /// Only for the ways of Windows. One that was chosen by hand has nothing to come after it.
    fn new(options: &Options, way: Way, keep: Way) -> Option<Self> {
        let note = options.graphics_note.clone().filter(|_| way != Way::Any)?;
        let open = note.open(after_crash()).and_then(|mut file| write_through(&mut file, &note.text(way, "trying")).map(|()| file));
        let open = open.inspect_err(|e| log::warn!("the note about the graphics: {e}")).ok();
        Some(Self { keep, note, open, _watch: crate::crash::Watch::new(way.name()) })
    }
}

impl Drop for Trial {
    /// Also after an error or a panic, which are no crash.
    fn drop(&mut self) {
        // Without a file it is the note of another start.
        let Some(mut file) = self.open.take() else { return };
        if let Err(e) = write_through(&mut file, &self.note.text(self.keep, "works")) {
            log::warn!("the note about the graphics: {e}");
        }
        drop(file);
        if self.keep == Way::Dx12 {
            // Every start begins with that one, also without a note.
            let _ = std::fs::remove_file(&self.note.file);
        }
    }
}

/// Some drivers take the whole system down, so this waits for the disk.
fn write_through(file: &mut File, text: &str) -> std::io::Result<()> {
    file.set_len(0)?;
    file.rewind()?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

impl Default for Options {
    fn default() -> Self {
        Self {
            title: "rust-glass".into(),
            app_id: String::new(),
            size: (1180.0, 780.0),
            position: None,
            min_size: (480.0, 360.0),
            vsync: true,
            low_power: cfg!(target_os = "macos")
                || (cfg!(target_os = "linux") && std::env::var_os("WAYLAND_DISPLAY").is_none()),
            visible: true,
            icon: None,
            title_bar_follows_theme: true,
            title_bar_colors: None,
            graphics_note: None,
        }
    }
}

#[test]
fn a_driver_that_crashes_is_not_asked_again() {
    let file = std::env::temp_dir().join(format!("rust-glass-graphics-{}", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let note = GraphicsNote { file: file.clone(), version: "1.2.3".into() };
    let options = Options { graphics_note: Some(note.clone()), ..Default::default() };
    let on_trial = |way, keep| Trial::new(&options, way, keep).unwrap();
    for way in [Way::Dx12, Way::Vulkan, Way::Software, Way::Software] {
        assert_eq!(note.way(), way);
        let mut trial = on_trial(way, way);
        if cfg!(windows) {
            assert_eq!(note.way(), Way::Dx12, "one that goes on is no crash");
            // The second start of two. It leaves the note of the first alone.
            drop(on_trial(Way::Dx12, Way::Dx12));
        }
        // As a crash does it: the file is closed as it is.
        trial.open = None;
    }
    drop(on_trial(Way::Vulkan, Way::Vulkan));
    assert_eq!(note.way(), Way::Vulkan, "one that works is kept");
    let newer = GraphicsNote { version: "1.2.4".into(), ..note.clone() };
    assert_eq!(newer.way(), Way::Dx12, "another version starts afresh");
    // DX12 crashed before, and now there is no Vulkan. That is an error and no crash.
    drop(on_trial(Way::Software, Way::Vulkan));
    assert_eq!(note.way(), Way::Vulkan, "only crashes are remembered");
    drop(on_trial(Way::Dx12, Way::Dx12));
    assert!(!file.exists(), "nothing to remember when the first way works");
    for text in ["", "1.2.3", "1.2.3 metal trying", "\u{0}\u{0}"] {
        std::fs::write(&file, text).unwrap();
        assert_eq!(note.way(), Way::Dx12, "{text:?}");
    }
    let _ = std::fs::remove_file(&file);
}

#[cfg(windows)]
#[test]
fn a_program_that_crashed_still_has_the_note_for_a_moment() {
    let file = std::env::temp_dir().join(format!("rust-glass-graphics-late-{}", std::process::id()));
    let note = GraphicsNote { file: file.clone(), version: "1".into() };
    let crashed = note.open(false).unwrap();
    assert!(note.open(false).is_err(), "a second start does not wait for the first");
    let end = std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(300));
        drop(crashed);
    });
    let open = note.open(true);
    end.join().unwrap();
    assert!(open.is_ok(), "{open:?}");
    drop(open);
    let _ = std::fs::remove_file(&file);
}

/// Events sent to the event loop from other threads.
#[derive(Debug)]
pub(crate) enum HostEvent {
    Access(accesskit_winit::Event),
    Wake,
}

impl From<accesskit_winit::Event> for HostEvent {
    fn from(e: accesskit_winit::Event) -> Self {
        HostEvent::Access(e)
    }
}

/// Writes frames to the file named by `RUST_GLASS_TRACE`.
struct Trace {
    out: std::io::BufWriter<std::fs::File>,
    /// First input since the last frame, and what it was.
    input: Option<(Instant, &'static str)>,
}

impl Trace {
    fn open() -> Option<Self> {
        let path = std::env::var_os("RUST_GLASS_TRACE")?;
        match std::fs::File::create(&path) {
            Ok(f) => Some(Trace { out: std::io::BufWriter::new(f), input: None }),
            Err(e) => {
                log::warn!("cannot write the trace to {}: {e}", path.to_string_lossy());
                None
            }
        }
    }
}

/// Runs one frame of UI code, again when sizes were guessed.
pub(crate) fn run_ui(
    ctx: &mut Context,
    app: &mut dyn App,
    info: &FrameInfo,
    size: crate::geometry::Vec2,
    ppp: f32,
    time: f64,
    events: &[Event],
) {
    ctx.begin_frame(size, ppp, time, events);
    app.update(ctx, info);
    ctx.end_frame();
    let mut tries = 0;
    while ctx.wants_relayout() && tries < 3 {
        tries += 1;
        ctx.begin_frame(size, ppp, time, &[]);
        app.update(ctx, info);
        ctx.end_frame();
    }
    if ctx.wants_relayout() {
        ctx.request_repaint();
    }
}

struct Live {
    window: Arc<Window>,
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Option<Renderer>,
    raster: Option<crate::raster::Raster>,
    /// Radius of the window corners in points, 0 for a surface without alpha.
    corner: f32,
    cursor: Cursor,
    access: accesskit_winit::Adapter,
    /// Caret rectangle given to the input method, `None` while no field has focus.
    ime: Option<Rect>,
    /// macOS split-layer surfaces: transparent sidebar over `NSVisualEffectView`
    /// plus an opaque main `CAMetalLayer`.
    #[cfg(target_os = "macos")]
    split: Option<macos_split::SplitViews>,
}

/// What draws in a window, all of it made with the same device.
struct Graphics {
    gpu: Gpu,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    renderer: Option<Renderer>,
    raster: Option<crate::raster::Raster>,
    corner: f32,
    #[cfg(target_os = "macos")]
    split: Option<macos_split::SplitViews>,
}

/// What outlives a destroyed window, so that images and glyphs are still there in the next one.
struct Parked {
    gpu: Gpu,
    config: wgpu::SurfaceConfiguration,
    renderer: Option<Renderer>,
    maximized: bool,
    fullscreen: bool,
}

fn round_corners(window: &Window, caps: &wgpu::SurfaceCapabilities, config: &mut wgpu::SurfaceConfiguration, radius: f32, see_through: bool) -> f32 {
    if radius <= 0.0 && !see_through {
        return 0.0;
    }
    // A Metal layer always takes premultiplied colors, although wgpu gives that mode another name.
    let mode = if cfg!(target_os = "macos") { wgpu::CompositeAlphaMode::PostMultiplied } else { wgpu::CompositeAlphaMode::PreMultiplied };
    if caps.alpha_modes.contains(&mode) {
        config.alpha_mode = mode;
        return radius;
    }
    config.alpha_mode = wgpu::CompositeAlphaMode::Auto;
    window.set_transparent(false);
    0.0
}

/// Wayland has no way to hide a window.
fn hides_by_closing(_el: &ActiveEventLoop) -> bool {
    #[cfg(target_os = "linux")]
    return winit::platform::wayland::ActiveEventLoopExtWayland::is_wayland(_el);
    #[cfg(not(target_os = "linux"))]
    false
}

/// Ends what a destroyed window was in the middle of, so that it does not go on in the next one.
fn abandoned_input() -> Vec<Event> {
    vec![Event::Focus(false), Event::PointerLeft, Event::Modifiers(Modifiers::default()), Event::Preedit(String::new(), None)]
}

#[test]
fn a_press_does_not_outlive_its_window() {
    let mut input = crate::input::Input::new();
    let ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
    input.begin(&[Event::PointerMoved(vec2(9.0, 9.0)), Event::PointerDown, Event::Modifiers(ctrl)], 0.0);
    assert!(input.down);
    input.begin(&abandoned_input(), 1.0);
    assert!(!input.down && input.pointer.is_none(), "the release must not click what was under the pointer");
    assert_eq!(input.modifiers, Modifiers::default());
}

/// Whether a hidden window is closed (not merely minimized).
/// On macOS, a miniaturized window also reports `is_visible() == Some(false)`.
fn is_closed_window(hidden: bool, has_live: bool, visible: Option<bool>, minimized: Option<bool>) -> bool {
    hidden && (!has_live || (visible == Some(false) && minimized != Some(true)))
}

#[test]
fn minimized_macos_window_is_not_treated_as_closed() {
    assert!(is_closed_window(true, false, None, None));
    assert!(is_closed_window(true, true, Some(false), Some(false)));
    assert!(!is_closed_window(true, true, Some(false), Some(true)));
    assert!(!is_closed_window(true, true, Some(true), Some(true)));
    assert!(!is_closed_window(false, true, Some(true), Some(false)));
}

/// How long a window has to be out of sight before its memory is given back.
const REST_AFTER: Duration = Duration::from_secs(20);
/// How long the app has to be without a window before all that draws goes.
const SLEEP_AFTER: Duration = Duration::from_secs(4);
/// How long a window that comes back waits for its images at most.
const LOADING: Duration = Duration::from_millis(150);

/// Hands new images and glyphs to the renderer, and takes away those that were removed.
fn send_images(renderer: &mut Renderer, ctx: &mut Context) {
    for u in ctx.uploads.drain(..) {
        renderer.upload_image(u);
    }
    for id in ctx.removed_images.drain(..) {
        renderer.remove_image(id);
    }
    renderer.upload_atlas(&mut ctx.text);
}

/// Shortest time between frames that the GPU surface does not pace.
const UNPACED_INTERVAL: Duration = Duration::from_micros(16666);
/// How often an app runs that is covered by other windows, unless it says so itself.
const COVERED_INTERVAL: Duration = Duration::from_millis(400);

/// What the next frame has to wait for.
#[derive(Clone, Copy, PartialEq)]
enum Paced {
    /// The last frame reached the GPU surface, whose present mode paces the next.
    Display,
    /// It looked like the one before, so the window kept that.
    Same,
    /// It returned at once: software rendering, or a surface with nothing to present to.
    No,
}

/// Minimum time between frames. Without a surface that paces them an uncapped
/// frame rate would spin the event loop. Explicit limits (60/90 fps or Energy
/// saver) are honored in any case.
fn frame_interval(limit: Option<Duration>, paced: Paced, refresh_hz: f32) -> Option<Duration> {
    match paced {
        Paced::Display => limit,
        Paced::Same if refresh_hz > 0.0 => limit.max(Some(Duration::from_secs_f32(1.0 / refresh_hz))),
        _ => limit.or(Some(UNPACED_INTERVAL)),
    }
}

#[test]
fn frames_the_surface_does_not_pace_are_limited() {
    let eco = Duration::from_micros(33333);
    let fps90 = Duration::from_micros(11111);
    assert_eq!(frame_interval(None, Paced::Display, 144.0), None);
    assert_eq!(frame_interval(Some(eco), Paced::Display, 144.0), Some(eco));
    assert_eq!(frame_interval(None, Paced::No, 144.0), Some(UNPACED_INTERVAL));
    assert_eq!(frame_interval(Some(eco), Paced::No, 144.0), Some(eco));
    assert_eq!(frame_interval(Some(fps90), Paced::No, 144.0), Some(fps90));
    // What looks the same is not shown, so the display does not hold it back either.
    assert_eq!(frame_interval(None, Paced::Same, 100.0), Some(Duration::from_millis(10)));
    assert_eq!(frame_interval(Some(eco), Paced::Same, 100.0), Some(eco));
    assert_eq!(frame_interval(None, Paced::Same, 0.0), Some(UNPACED_INTERVAL));
}

/// Pixels per point of a window of `size` pixels, with the zoom of the app as far as it leaves
/// the window `min` points.
fn pixels_per_point(size: PhysicalSize<u32>, scale: f64, zoom: f32, min: (f32, f32)) -> f32 {
    let scale = scale as f32;
    let room = (size.width as f32 / min.0).min(size.height as f32 / min.1) / scale;
    scale * zoom.min(room.max(1.0))
}

#[test]
fn zoom_leaves_room_for_the_smallest_window() {
    let ppp = |w, h, scale, zoom| pixels_per_point(PhysicalSize::new(w, h), scale, zoom, (760.0, 540.0));
    assert_eq!(ppp(1520, 1080, 1.0, 1.5), 1.5);
    assert_eq!(ppp(1520, 1080, 1.0, 3.0), 2.0);
    assert_eq!(ppp(1520, 1080, 2.0, 1.5), 2.0, "no room, and the scale of the display stays");
    assert_eq!(ppp(400, 300, 1.0, 1.0), 1.0, "a tiled window can be smaller than allowed");
    assert_eq!(ppp(400, 300, 1.0, 0.5), 0.5);
}

struct Host<A: App> {
    app: A,
    ctx: Context,
    options: Options,
    /// How the window is drawn.
    way: Way,
    /// The first way that did not crash.
    from: Way,
    trial: Option<Trial>,
    live: Option<Live>,
    /// Set instead of `live` while the window is hidden on Wayland.
    parked: Option<Parked>,
    /// Since when the window is out of sight, and whether its memory was given back since.
    away: Option<(Instant, bool)>,
    proxy: EventLoopProxy<HostEvent>,
    events: Vec<Event>,
    start: Instant,
    last: Instant,
    info: FrameInfo,
    clipboard: Option<Clipboard>,
    redraw: bool,
    was_animating: bool,
    paced: Paced,
    /// The window may have lost what it shows, so the next frame is presented in any case.
    exposed: bool,
    /// Since when a redraw that this loop asked for is on its way. Any other one comes from the system.
    asked: Option<Instant>,
    /// It has been on its way for so long that nobody can see the window.
    unseen: bool,
    /// When the refresh rate of the display is read again.
    look_at: Instant,
    error: Option<String>,
    /// See [`Host::sleep`].
    asleep: bool,
    /// When the app asked for a frame with `request_repaint_after`.
    wake_at: Option<Instant>,
    peaks: Peaks,
    trace: Option<Trace>,
    window_dark: Option<bool>,
}

/// Opens a window and runs `app` until the window closes.
///
/// # Errors
///
/// Returns an error when the window or the GPU cannot be set up.
pub fn run(options: Options, app: impl App + 'static) -> Result<(), String> {
    let start = Instant::now();
    let el = EventLoop::<HostEvent>::with_user_event().build().map_err(|e| e.to_string())?;
    let mut host = Host {
        app,
        ctx: Context::new(),
        options,
        way: Way::Dx12,
        from: Way::Dx12,
        trial: None,
        live: None,
        parked: None,
        away: None,
        proxy: el.create_proxy(),
        events: Vec::new(),
        start,
        last: Instant::now(),
        info: FrameInfo::default(),
        clipboard: None,
        redraw: true,
        was_animating: false,
        paced: Paced::No,
        exposed: true,
        asked: None,
        unseen: false,
        look_at: start,
        error: None,
        asleep: false,
        wake_at: None,
        peaks: Peaks::default(),
        trace: Trace::open(),
        window_dark: None,
    };
    let ran = el.run_app(&mut host).map_err(|e| e.to_string());
    host.app.closed();
    ran?;
    match host.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

impl<A: App> Host<A> {
    fn open_window(&mut self, el: &ActiveEventLoop, maximized: bool, fullscreen: bool) -> Result<(Arc<Window>, accesskit_winit::Adapter), String> {
        let o = &self.options;
        let attrs = Window::default_attributes()
            .with_decorations(self.app.decorations())
            .with_transparent(self.app.corner_radius() > 0.0 || self.app.see_through())
            .with_title(&o.title)
            .with_inner_size(LogicalSize::new(o.size.0, o.size.1))
            .with_min_inner_size(LogicalSize::new(o.min_size.0, o.min_size.1))
            .with_maximized(maximized)
            .with_fullscreen(fullscreen.then_some(winit::window::Fullscreen::Borderless(None)))
            // Shown after the first frame, so there is no flash.
            .with_visible(false);
        let attrs = match o.position {
            Some((x, y)) => attrs.with_position(PhysicalPosition::new(x, y)),
            None => attrs,
        };
        #[cfg(target_os = "linux")]
        let attrs = winit::platform::wayland::WindowAttributesExtWayland::with_name(attrs, &o.app_id, &o.app_id);
        let attrs = match &o.icon {
            Some(i) => match winit::window::Icon::from_rgba(i.rgba.clone(), i.width, i.height) {
                Ok(icon) => {
                    #[cfg(windows)]
                    let attrs = {
                        use winit::platform::windows::WindowAttributesExtWindows;
                        // winit sets only ICON_SMALL from with_window_icon; the
                        // taskbar button uses ICON_BIG and needs this as well.
                        attrs
                            .with_window_icon(Some(icon.clone()))
                            .with_taskbar_icon(Some(icon))
                    };
                    #[cfg(not(windows))]
                    let attrs = attrs.with_window_icon(Some(icon));
                    attrs
                }
                Err(e) => {
                    log::warn!("window icon: {e}");
                    attrs
                }
            },
            None => attrs,
        };
        let window = Arc::new(el.create_window(attrs).map_err(|e| e.to_string())?);
        // Must exist before the window is shown.
        let access = accesskit_winit::Adapter::with_event_loop_proxy(el, &window, self.proxy.clone());
        fit_on_screen(&window, o.position.is_some());
        Ok((window, access))
    }

    fn create(&mut self, el: &ActiveEventLoop) -> Result<Live, String> {
        let (window, access) = self.open_window(el, false, false)?;
        let proxy = self.proxy.clone();
        self.ctx.set_waker(Waker(Arc::new(move || {
            let _ = proxy.send_event(HostEvent::Wake);
        })));
        let Graphics { gpu, surface, config, renderer, raster, corner, #[cfg(target_os = "macos")] split } = self.first_graphics(&window)?;
        Ok(Live { window, gpu, surface, config, renderer, raster, corner, cursor: Cursor::Default, access, ime: None, #[cfg(target_os = "macos")] split })
    }

    fn first_graphics(&mut self, window: &Arc<Window>) -> Result<Graphics, String> {
        if let Some(note) = &self.options.graphics_note {
            // What the process before this one could not write down is known all the same.
            let after = match crate::crash::before() {
                Some("dx12") => Way::Vulkan,
                Some("vulkan") => Way::Software,
                Some(_) => return Err("it crashed with DX12, with Vulkan and without a graphics card".into()),
                None => Way::Dx12,
            };
            self.from = note.way().max(after);
        }
        self.graphics(window)
    }

    /// Makes the graphics the first way that works. They are on trial until the next frame is drawn.
    fn graphics(&mut self, window: &Arc<Window>) -> Result<Graphics, String> {
        let (from, mut error) = (self.from, String::new());
        // Without a graphics card there is still the adapter that Windows has made of software.
        let mut made_of_software = None;
        for &way in Way::all().iter().filter(|way| **way >= from) {
            self.way = way;
            // The old one writes its note first.
            self.trial = None;
            self.trial = Trial::new(&self.options, way, from);
            // A driver that refuses a shader or a pipeline makes the renderer panic.
            error = match catch_unwind(AssertUnwindSafe(|| self.graphics_by(way, window, &mut made_of_software))) {
                Ok(Ok(made)) => return Ok(made),
                Ok(Err(e)) => e,
                Err(panic) => match panic.downcast::<String>() {
                    Ok(e) => *e,
                    Err(panic) => panic.downcast_ref::<&str>().unwrap_or(&"a panic").to_string(),
                },
            };
            log::warn!("no graphics with {}: {error}", way.name());
            crate::gpu::trace(&format!("no graphics with {}: {error}", way.name()));
        }
        self.trial = None;
        Err(error)
    }

    fn graphics_by(&mut self, way: Way, window: &Arc<Window>, made_of_software: &mut Option<(Gpu, wgpu::Surface<'static>)>) -> Result<Graphics, String> {
        crate::gpu::trace(&format!("graphics start: {}", way.name()));
        let o = &self.options;
        let surface_of = |instance: &wgpu::Instance| instance.create_surface(window.clone()).map_err(|e| e.to_string());
        let open = |instance: wgpu::Instance, software: bool| {
            let surface = surface_of(&instance)?;
            let gpu = if software {
                Gpu::new_software(instance, Some(&surface), o.low_power)?
            } else {
                Gpu::new(instance, Some(&surface), o.low_power)?
            };
            Ok::<_, String>((gpu, surface))
        };
        // Prefer the native DX12 stack on Windows, then Vulkan, then the processor.
        // Some third-party Vulkan drivers crash while creating the device even
        // though DX12 works, so DX12 is the safer default.
        let no_card = |info: &wgpu::AdapterInfo| {
            info.device_type == wgpu::DeviceType::Cpu || info.name.contains("Microsoft Basic Render")
        };
        let (gpu, surface) = match way {
            Way::Dx12 | Way::Vulkan => {
                let backend = if way == Way::Dx12 { wgpu::Backends::DX12 } else { wgpu::Backends::VULKAN };
                let made = open(Gpu::instance_for(backend), false)?;
                if no_card(&made.0.adapter.get_info()) {
                    // Overlays such as RivaTuner go on using the first device they see, and crash without it.
                    made_of_software.get_or_insert(made);
                    return Err("there is no graphics card".into());
                }
                made
            }
            Way::Software => match made_of_software.take() {
                Some(made) => made,
                // What is left when the drivers crash, so none of them gets a turn.
                None => {
                    let instance = Gpu::instance_without_driver();
                    let surface = surface_of(&instance)?;
                    (Gpu::new(instance, None, o.low_power)?, surface)
                }
            },
            Way::Any => open(Gpu::instance(), false).or_else(|_| open(Gpu::instance(), true))?,
        };
        let info = gpu.adapter.get_info();
        self.ctx.paint.software = way == Way::Software || no_card(&info);
        let caps = surface.get_capabilities(&gpu.adapter);
        let cpu = cfg!(windows) && self.ctx.paint.software;
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .or(caps.formats.first().copied())
            // Pixels from the processor do not go through the surface.
            .or(cpu.then_some(wgpu::TextureFormat::Bgra8Unorm))
            .ok_or("the surface is not supported by the adapter")?;
        let size = window.inner_size();
        let mut config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: if o.vsync { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync },
            // With a third buffer the CPU prepares the next frame while the GPU finishes the current one, so
            // high-refresh displays (120/180 Hz) do not halve to 60/90 fps on minor overlap. It shows every
            // frame one refresh later, so only the Mac, where two buffers are too few, has it.
            desired_maximum_frame_latency: if cfg!(target_os = "macos") { 2 } else { 1 },
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            view_formats: Vec::new(),
        };
        let corner = round_corners(window, &caps, &mut config, self.app.corner_radius(), self.app.see_through());
        #[cfg(target_os = "macos")]
        let (split, scene_alpha) = {
            let (side_ui, dark) = self.app.see_through_left();
            if !cpu && !self.app.see_through() && side_ui > 0.0 {
                let sf = window.scale_factor();
                let ppp = pixels_per_point(size, sf, self.app.zoom(), self.options.min_size);
                let side_px = (side_ui * ppp).round().max(0.0) as u32;
                match macos_split::SplitViews::create(window, &gpu.instance, &gpu, format, config.present_mode, side_px, dark) {
                    Ok(s) => {
                        // Keep the base winit surface minimal so it holds no 4K drawables.
                        (config.width, config.height) = (1, 1);
                        surface.configure(&gpu.device, &config);
                        (Some(s), true)
                    }
                    Err(e) => {
                        log::warn!("split sidebar surface unavailable: {e}");
                        surface.configure(&gpu.device, &config);
                        (None, false)
                    }
                }
            } else {
                if !cpu { surface.configure(&gpu.device, &config); }
                (None, self.app.see_through())
            }
        };
        #[cfg(not(target_os = "macos"))]
        let scene_alpha = {
            if !cpu { surface.configure(&gpu.device, &config); }
            self.app.see_through()
        };
        let renderer = (!cpu).then(|| Renderer::new(&gpu, format, scene_alpha));
        let raster = cpu.then(crate::raster::Raster::default);
        crate::gpu::trace(&format!("graphics ready: {}", gpu.describe()));
        log::info!("rendering on {}", gpu.describe());
        self.ctx.graphics = if info.backend == wgpu::Backend::Noop {
            "Software".into()
        } else {
            format!("{}, {:?}, {:?}, driver {} {}", info.name, info.device_type, info.backend, info.driver, info.driver_info).trim_end().trim_end_matches(", driver").into()
        };
        if self.from != Way::Dx12 && way != Way::Any {
            self.ctx.graphics += ", after a crash";
        }
        Ok(Graphics { gpu, surface, config, renderer, raster, corner, #[cfg(target_os = "macos")] split })
    }

    /// Replaces a graphics device that is gone, for example after a driver update, and all that was
    /// made with it. A driver that restarts takes a moment, so this tries for some seconds.
    fn restore(&mut self) -> bool {
        let Some(live) = self.live.take() else { return false };
        let Live { window, access, gpu, surface, renderer, cursor, ime, #[cfg(target_os = "macos")] split, .. } = live;
        // The window takes a new surface only when the old one is gone.
        #[cfg(target_os = "macos")]
        drop(split);
        drop((renderer, surface));
        // Overlays such as RivaTuner go on using the queue they saw first, and crash without it.
        std::mem::forget(gpu);
        let mut made = self.graphics(&window);
        for _ in 0..20 {
            // While the driver is away there may be a software one to be had.
            if made.as_ref().is_ok_and(|g| g.raster.is_none()) {
                break;
            }
            drop(made);
            self.trial = None;
            std::thread::sleep(Duration::from_millis(250));
            made = self.graphics(&window);
        }
        match made {
            Ok(Graphics { gpu, surface, config, renderer, raster, corner, #[cfg(target_os = "macos")] split }) => {
                self.live = Some(Live { window, gpu, surface, config, renderer, raster, corner, cursor, access, ime, #[cfg(target_os = "macos")] split });
                self.ctx.forget_drawing();
                self.app.sleep(&mut self.ctx);
                self.app.awake(&mut self.ctx);
                self.exposed = true;
                self.redraw = true;
                true
            }
            Err(e) => {
                self.error = Some(e);
                false
            }
        }
    }

    /// Gives back what only a window in sight needs.
    fn rest(&mut self) {
        self.app.rest(&mut self.ctx);
        let renderer = match (&mut self.live, &mut self.parked) {
            (Some(l), _) => l.renderer.as_mut(),
            (_, Some(p)) => p.renderer.as_mut(),
            _ => None,
        };
        if let Some(renderer) = renderer {
            send_images(renderer, &mut self.ctx);
            renderer.rest();
        }
        if let Some(raster) = self.live.as_mut().and_then(|l| l.raster.as_mut()) {
            raster.upload(&mut self.ctx);
            raster.rest()
        }
    }

    /// Gives back everything on the graphics card, and what was kept to draw faster. Only the app
    /// itself goes on. The device stays: overlays such as RivaTuner go on using its queue, and
    /// crash when there is another one.
    fn sleep(&mut self) {
        let gpu = match (&mut self.live, &mut self.parked) {
            (Some(l), _) => {
                if l.renderer.take().is_some() {
                    // As small as a surface gets. The first frame gives it its size again.
                    (l.config.width, l.config.height) = (1, 1);
                    l.surface.configure(&l.gpu.device, &l.config);
                    #[cfg(target_os = "macos")]
                    if let Some(split) = &mut l.split {
                        split.sleep(&l.gpu.device);
                    }
                }
                l.raster = l.raster.take().map(|_| Default::default());
                &l.gpu
            }
            (_, Some(p)) => {
                p.renderer = None;
                &p.gpu
            }
            _ => return,
        };
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        self.trial = None;
        self.asleep = true;
        self.ctx.forget_drawing();
        self.app.sleep(&mut self.ctx);
    }

    /// Gets a window that is there ready to draw again after [`Self::sleep`].
    fn wake(&mut self) -> bool {
        let Some(live) = self.live.as_mut().filter(|_| self.asleep) else { return false };
        self.asleep = false;
        if live.gpu.lost() {
            return self.restore();
        }
        if live.raster.is_none() {
            let alpha = self.app.see_through() || (cfg!(target_os = "macos") && self.app.see_through_left().0 > 0.0);
            // The driver makes every pipeline again, and it may have been updated or turned off since.
            self.trial = Trial::new(&self.options, self.way, self.from);
            live.renderer = Some(Renderer::new(&live.gpu, live.config.format, alpha))
        }
        self.app.awake(&mut self.ctx);
        self.exposed = true;
        self.redraw = true;
        true
    }

    fn hide(&mut self, el: &ActiveEventLoop) {
        if !hides_by_closing(el) {
            if let Some(l) = &self.live {
                l.window.set_visible(false);
            }
            return;
        }
        let Some(Live { window, gpu, config, renderer, .. }) = self.live.take() else { return };
        let (maximized, fullscreen) = (window.is_maximized(), window.fullscreen().is_some());
        if !maximized && !fullscreen {
            let size = window.inner_size().to_logical(window.scale_factor());
            self.options.size = (size.width, size.height);
        }
        self.app.window_dropped();
        self.parked = Some(Parked { gpu, config, renderer, maximized, fullscreen });
        self.events = abandoned_input();
        self.ctx.set_accessibility(false);
        self.window_dark = None;
        self.was_animating = false;
        (self.asked, self.unseen) = (None, false);
    }

    /// Opens the window again after [`Self::hide`] destroyed it.
    fn reopen(&mut self, el: &ActiveEventLoop) {
        let Some(mut p) = self.parked.take() else { return };
        let opened = self.open_window(el, p.maximized, p.fullscreen).and_then(|(window, access)| {
            let surface = p.gpu.instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
            let caps = surface.get_capabilities(&p.gpu.adapter);
            if !caps.formats.contains(&p.config.format) {
                return Err("the surface has another format than the one before".into());
            }
            let corner = round_corners(&window, &caps, &mut p.config, self.app.corner_radius(), self.app.see_through());
            Ok((window, access, surface, corner))
        });
        match opened {
            Ok((window, access, surface, corner)) => {
                // Makes the first frame configure the surface.
                p.config.width = 0;
                self.app.host_window(window.clone());
                let Parked { gpu, config, renderer, .. } = p;
                self.live = Some(Live { window, gpu, surface, config, renderer, raster: None, corner, cursor: Cursor::Default, access, ime: None, #[cfg(target_os = "macos")] split: None });
            }
            Err(e) => {
                log::error!("the window stays hidden: {e}");
                self.parked = Some(p);
            }
        }
    }

    fn frame(&mut self) {
        let Some(live) = self.live.as_mut().filter(|_| !self.asleep) else { return };
        let PhysicalSize { width, height } = live.window.inner_size();
        if width == 0 || height == 0 || live.gpu.lost() && !self.restore() {
            return;
        }
        let Some(live) = &mut self.live else { return };
        #[cfg(target_os = "macos")]
        let using_split_base = live.split.is_some();
        #[cfg(not(target_os = "macos"))]
        let using_split_base = false;
        if !using_split_base && (width, height) != (live.config.width, live.config.height) {
            live.config.width = width;
            live.config.height = height;
            if live.raster.is_none() { live.surface.configure(&live.gpu.device, &live.config); }
            self.exposed = true;
        }
        let now = Instant::now();
        if now >= self.look_at {
            self.look_at = now + Duration::from_secs(2);
            let hz = live.window.current_monitor().and_then(|m| m.refresh_rate_millihertz());
            self.info.refresh_hz = hz.unwrap_or(0) as f32 / 1000.0;
        }
        let mut interval = 0.0;
        if self.was_animating {
            interval = (now - self.last).as_secs_f32() * 1000.0;
            self.info.interval_ms = if self.info.interval_ms == 0.0 {
                interval
            } else {
                self.info.interval_ms * 0.9 + interval * 0.1
            };
        }
        self.last = now;
        self.wake_at = None;
        self.paced = Paced::No;

        if let Some(renderer) = &mut live.renderer { self.ctx.apply_stats(renderer.poll_stats()); }
        if live.gpu.lost() {
            self.redraw = true;
            return;
        }
        let scale = live.window.scale_factor();
        let ppp = pixels_per_point(PhysicalSize { width, height }, scale, self.app.zoom(), self.options.min_size);
        let size = vec2(width as f32, height as f32) / ppp;
        let mut events = std::mem::take(&mut self.events);
        // A new scale moves everything under a pointer that rests.
        let old = self.ctx.pixels_per_point;
        if old != ppp
            && let Some(p) = self.ctx.input.pointer
        {
            events.insert(0, Event::PointerMoved(p * (old / ppp)));
        }
        let time = (now - self.start).as_secs_f64();
        run_ui(&mut self.ctx, &mut self.app, &self.info, size, ppp, time, &events);
        if self.ctx.accessibility() {
            let (ctx, title) = (&self.ctx, &self.options.title);
            live.access.update_if_active(|| ctx.access_update(title));
        }
        if live.ime != self.ctx.ime_area {
            match self.ctx.ime_area {
                Some(r) => {
                    if live.ime.is_none() {
                        live.window.set_ime_allowed(true);
                    }
                    live.window.set_ime_cursor_area(
                        PhysicalPosition::new(r.min.x * ppp, r.min.y * ppp),
                        PhysicalSize::new(r.width().max(1.0) * ppp, r.height().max(1.0) * ppp),
                    );
                }
                None => live.window.set_ime_allowed(false),
            }
            live.ime = self.ctx.ime_area;
        }
        let ui_done = Instant::now();
        let smooth = |old: f32, new: f32| if old == 0.0 { new } else { old * 0.9 + new * 0.1 };
        let ui_ms = (ui_done - now).as_secs_f32() * 1000.0;
        self.info.ui_ms = smooth(self.info.ui_ms, ui_ms);

        if let Some(renderer) = &mut live.renderer {
            send_images(renderer, &mut self.ctx);
        } else if let Some(raster)=&mut live.raster {raster.upload(&mut self.ctx); }

        // On macOS, lazily activate or update split-layer sidebar vibrancy while keeping
        // the main content surface opaque for direct Metal compositing.
        #[cfg(target_os = "macos")]
        let split_side_px: Option<u32> = if live.renderer.is_some() && !self.app.see_through() {
            let (side_ui, dark) = self.app.see_through_left();
            let side_px = if side_ui > 0.0 {
                ((side_ui * ppp).round() as u32).min(width.saturating_sub(1))
            } else {
                0
            };
            if side_px > 0 && live.split.is_none() {
                match macos_split::SplitViews::create(
                    &live.window,
                    &live.gpu.instance,
                    &live.gpu,
                    live.config.format,
                    live.config.present_mode,
                    side_px,
                    dark,
                ) {
                    Ok(s) => {
                        (live.config.width, live.config.height) = (1, 1);
                        live.surface.configure(&live.gpu.device, &live.config);
                        live.split = Some(s);
                        self.exposed = true;
                    }
                    Err(e) => log::warn!("split sidebar surface unavailable: {e}"),
                }
            }
            if let Some(split) = &mut live.split {
                if let Some(renderer) = &mut live.renderer {
                    let want_alpha = side_px > 0;
                    if renderer.has_scene_alpha() != want_alpha {
                        renderer.set_scene_alpha(want_alpha);
                        self.exposed = true;
                    }
                }
                if split.sync(&live.window, &live.gpu.device, width, height, side_px, dark) {
                    self.exposed = true;
                }
                Some(side_px)
            } else {
                None
            }
        } else {
            None
        };

        let mut enc = Instant::now();
        let same = live.renderer.as_mut().is_some_and(|r| !r.changed(&self.ctx.paint.data, width, height)) && !self.exposed;
        if same {
            self.info.gpu = live.renderer.as_ref().map(|r| r.frame_stats).unwrap_or_default();
            self.paced = Paced::Same;
        } else if let Some(renderer) = &mut live.renderer {
            #[cfg(target_os = "macos")]
            let handled_split = if let (Some(split), Some(side_px)) = (&mut live.split, split_side_px) {
                use wgpu::CurrentSurfaceTexture as C;
                let looked = enc.elapsed();
                let (side_dirty, main_dirty) = renderer.dirty_split(side_px);
                let need_side = side_px > 0 && (side_dirty || !split.side_drawn || self.exposed);
                let need_main = width > side_px && (main_dirty || !split.main_drawn || self.exposed);
                let acquire = |surf: &wgpu::Surface<'static>, cfg: &mut wgpu::SurfaceConfiguration, dev: &wgpu::Device| -> Result<Option<wgpu::SurfaceTexture>, bool> {
                    match surf.get_current_texture() {
                        C::Success(t) => Ok(Some(t)),
                        C::Suboptimal(t) => {
                            cfg.width = 0;
                            Ok(Some(t))
                        }
                        C::Outdated | C::Lost => {
                            surf.configure(dev, cfg);
                            Err(true)
                        }
                        C::Occluded => Err(false),
                        _ => Err(true),
                    }
                };
                let main_frame = if need_main {
                    match acquire(&split.main_surface, &mut split.main_config, &live.gpu.device) {
                        Ok(f) => f,
                        Err(false) => {
                            renderer.forget();
                            self.wake_at = Some(now + self.app.minimized_interval().unwrap_or(COVERED_INTERVAL));
                            return;
                        }
                        Err(true) => {
                            renderer.forget();
                            self.exposed = true;
                            self.redraw = !live.window.is_minimized().unwrap_or(false);
                            return;
                        }
                    }
                } else {
                    None
                };
                let side_frame = if need_side {
                    match acquire(&split.side_surface, &mut split.side_config, &live.gpu.device) {
                        Ok(f) => f,
                        Err(false) => {
                            renderer.forget();
                            self.wake_at = Some(now + self.app.minimized_interval().unwrap_or(COVERED_INTERVAL));
                            return;
                        }
                        Err(true) => {
                            renderer.forget();
                            self.exposed = true;
                            self.redraw = !live.window.is_minimized().unwrap_or(false);
                            return;
                        }
                    }
                } else {
                    None
                };
                enc = Instant::now() - looked;
                let main_view = main_frame.as_ref().map(|f| f.texture.create_view(&Default::default()));
                let side_view = side_frame.as_ref().map(|f| f.texture.create_view(&Default::default()));
                renderer.corner = 0.0;
                renderer.render_split(&self.ctx.paint.data, main_view.as_ref(), side_view.as_ref(), side_px, width, height);
                self.info.gpu = renderer.frame_stats;
                live.window.pre_present_notify();
                if let Some(f) = main_frame {
                    live.gpu.queue.present(f);
                    split.main_drawn = true;
                }
                if let Some(f) = side_frame {
                    live.gpu.queue.present(f);
                    split.side_drawn = true;
                }
                self.paced = Paced::Display;
                self.exposed = false;
                true
            } else {
                false
            };
            #[cfg(not(target_os = "macos"))]
            let handled_split = false;
            if !handled_split {
            use wgpu::CurrentSurfaceTexture as C;
            let looked = enc.elapsed();
            let frame = match live.surface.get_current_texture() {
                C::Success(t) => t,
                C::Suboptimal(t) => {
                    // Use it now, reconfigure on the next frame.
                    live.config.width = 0;
                    t
                }
                C::Outdated | C::Lost => {
                    live.surface.configure(&live.gpu.device, &live.config);
                    renderer.forget();
                    self.exposed = true;
                    self.redraw = true;
                    return;
                }
                // Other windows cover all of it. The app goes on at the pace of a minimized one, and
                // input, a wake or the window coming into view draw at once.
                C::Occluded => {
                    renderer.forget();
                    self.wake_at = Some(now + self.app.minimized_interval().unwrap_or(COVERED_INTERVAL));
                    return;
                }
                _ => {
                    renderer.forget();
                    self.exposed = true;
                    self.redraw = !live.window.is_minimized().unwrap_or(false);
                    return;
                }
            };
            // Without the wait for the display.
            enc = Instant::now() - looked;
            let view = frame.texture.create_view(&Default::default());
            let square = live.corner <= 0.0
                || live.window.is_maximized()
                || live.window.fullscreen().is_some();
            renderer.corner = if square { 0.0 } else { live.corner * ppp };
            if self.trial.is_none() && renderer.lacks_pipeline(&self.ctx.paint.data) {
                self.trial = Trial::new(&self.options, self.way, self.from);
            }
            renderer.render(&self.ctx.paint.data, &view, width, height);
            self.info.gpu = renderer.frame_stats;
            live.window.pre_present_notify();
            live.gpu.queue.present(frame);
            self.trial = None;
            self.paced = Paced::Display;
            self.exposed = false;
            }
        } else {
            #[cfg(windows)]
            if let Some(raster) = &mut live.raster {
                let pixels = raster.draw(&self.ctx, width as usize, height as usize);
                live.window.pre_present_notify();
                crate::raster::present(&live.window, pixels, width, height);
                self.trial = None;
                // Drawn in full, and how long that took is in `encode_ms`.
                self.info.gpu = crate::FrameStats { redrawn_px: u64::from(width) * u64::from(height), ..Default::default() };
            }
        }
        let encode_ms = enc.elapsed().as_secs_f32() * 1000.0;
        self.info.encode_ms = smooth(self.info.encode_ms, encode_ms);

        let last = FrameTimes { ui_ms, encode_ms, gpu_ms: self.info.gpu.gpu_ms_last, interval_ms: interval };
        self.info.last = last;
        self.info.peak = self.peaks.add(time, last);
        if let Some(t) = &mut self.trace {
            let g = &self.info.gpu;
            let gpu = g.gpu_ms_last.map_or("-".into(), |ms| format!("{ms:.2}"));
            let _ = write!(
                t.out,
                "t={time:.3} frame ui {ui_ms:.2} encode {encode_ms:.2} gpu {gpu} interval {interval:.1} ms, \
                 {} passes, {} kpx redrawn, {} kpx captured",
                g.passes,
                g.redrawn_px / 1000,
                g.captured_px / 1000,
            );
            if let Some((at, what)) = t.input.take() {
                let _ = write!(t.out, ", {what} to present {:.1} ms", at.elapsed().as_secs_f32() * 1000.0);
            }
            let _ = writeln!(t.out);
            let _ = t.out.flush();
        }

        if live.cursor != self.ctx.cursor {
            live.cursor = self.ctx.cursor;
            live.window.set_cursor(match live.cursor {
                Cursor::Default => CursorIcon::Default,
                Cursor::Pointer => CursorIcon::Pointer,
                Cursor::Text => CursorIcon::Text,
                Cursor::Grab => CursorIcon::Default,
                Cursor::ResizeHorizontal => CursorIcon::EwResize,
                Cursor::ResizeVertical => CursorIcon::NsResize,
                Cursor::ResizeNwSe => CursorIcon::NwseResize,
                Cursor::ResizeNeSw => CursorIcon::NeswResize,
                Cursor::NotAllowed => CursorIcon::NotAllowed,
            });
        }
        self.was_animating = self.ctx.wants_repaint();
        self.redraw |= self.was_animating;
        self.wake_at =
            self.ctx.repaint_deadline().map(|at| self.start + Duration::from_secs_f64(at.max(0.0)));
        self.sync_window_theme();
    }

    /// A dark title bar on a dark theme, and the title bar colors of the
    /// options.
    fn sync_window_theme(&mut self) {
        let Some(live) = &self.live else { return };
        let dark = self.ctx.theme.dark;
        if !self.options.title_bar_follows_theme || self.window_dark == Some(dark) {
            return;
        }
        self.window_dark = Some(dark);
        live.window.set_theme(Some(if dark { WinitTheme::Dark } else { WinitTheme::Light }));
        #[cfg(target_os = "windows")]
        if let Some(colors) = self.options.title_bar_colors {
            use winit::platform::windows::{Color as WinColor, WindowExtWindows};
            let c = colors[dark as usize].to_array();
            let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            let background = WinColor::from_rgb(byte(c[0]), byte(c[1]), byte(c[2]));
            live.window.set_title_background_color(Some(background));
            let text = if dark { WinColor::from_rgb(255, 255, 255) } else { WinColor::from_rgb(0, 0, 0) };
            live.window.set_title_text_color(text);
        }
    }

    fn run_commands(&mut self, el: &ActiveEventLoop) {
        for c in std::mem::take(&mut self.ctx.host_commands) {
            match c {
                HostCommand::Copy(s) => {
                    if self.clipboard.is_none() {
                        self.clipboard = Clipboard::new(el);
                    }
                    if let Some(cb) = &mut self.clipboard {
                        cb.set_text(s);
                    }
                }
                HostCommand::OpenUrl(u) => open_url(&u),
                HostCommand::Close => if self.app.close_requested(&mut self.ctx) {
                    self.hide(el);
                    el.exit();
                },
                HostCommand::Hide => self.hide(el),
                HostCommand::Show => {
                    // X11 says a moment later that the window is there.
                    self.away = None;
                    self.reopen(el);
                    // The first picture is there before the window is.
                    if self.wake() {
                        let begun = Instant::now();
                        self.frame();
                        // macOS may keep back the frames of a window that nobody sees.
                        while self.app.loading() && begun.elapsed() < LOADING && !cfg!(target_os = "macos") {
                            std::thread::sleep(Duration::from_millis(8));
                            self.frame()
                        }
                    }
                    if let Some(l) = &self.live {
                        let minimized = l.window.is_minimized() == Some(true);
                        if l.window.is_minimized() != Some(false) {
                            l.window.set_minimized(false);
                        }
                        if !(cfg!(target_os = "macos") && minimized) && l.window.is_visible() != Some(true) {
                            l.window.set_visible(true);
                        }
                        l.window.focus_window();
                        self.exposed = true;
                        self.redraw = true;
                    }
                }
            }
        }
    }

    fn key(&mut self, k: &WKey, physical: PhysicalKey) -> Option<Key> {
        Some(match k {
            WKey::Named(n) => match n {
                NamedKey::Enter => Key::Enter,
                NamedKey::Escape => Key::Escape,
                NamedKey::Tab => Key::Tab,
                NamedKey::Space => Key::Space,
                NamedKey::Backspace => Key::Backspace,
                NamedKey::Delete => Key::Delete,
                NamedKey::ArrowLeft => Key::Left,
                NamedKey::ArrowRight => Key::Right,
                NamedKey::ArrowUp => Key::Up,
                NamedKey::ArrowDown => Key::Down,
                NamedKey::Home => Key::Home,
                NamedKey::End => Key::End,
                NamedKey::PageUp => Key::PageUp,
                NamedKey::PageDown => Key::PageDown,
                NamedKey::F1 => Key::F(1),
                NamedKey::F2 => Key::F(2),
                NamedKey::F3 => Key::F(3),
                NamedKey::F4 => Key::F(4),
                NamedKey::F5 => Key::F(5),
                NamedKey::F6 => Key::F(6),
                NamedKey::F7 => Key::F(7),
                NamedKey::F8 => Key::F(8),
                NamedKey::F9 => Key::F(9),
                NamedKey::F10 => Key::F(10),
                NamedKey::F11 => Key::F(11),
                NamedKey::F12 => Key::F(12),
                NamedKey::F13 => Key::F(13),
                NamedKey::F14 => Key::F(14),
                NamedKey::F15 => Key::F(15),
                NamedKey::F16 => Key::F(16),
                NamedKey::F17 => Key::F(17),
                NamedKey::F18 => Key::F(18),
                NamedKey::F19 => Key::F(19),
                NamedKey::F20 => Key::F(20),
                NamedKey::F21 => Key::F(21),
                NamedKey::F22 => Key::F(22),
                NamedKey::F23 => Key::F(23),
                NamedKey::F24 => Key::F(24),
                _ => return None,
            },
            WKey::Character(s) => Key::Char(shortcut_letter(s.chars().next()?, physical)),
            // With Option some letters of macOS wait for the one they are an accent of.
            WKey::Dead(_) => Key::Char(letter(physical).or_else(|| place(physical))?),
            _ => return None,
        })
    }
}

// Preserve logical Latin shortcuts (e.g. AZERTY). With a non-Latin layout
// use the physical letter key for commands only. Text stays in event.text.
fn shortcut_letter(logical: char, physical: PhysicalKey) -> char {
    if logical.is_ascii_alphabetic() {
        return logical.to_ascii_lowercase();
    }
    letter(physical).unwrap_or(logical)
}

/// The letter a US keyboard has there.
fn letter(physical: PhysicalKey) -> Option<char> {
    use KeyCode::*;
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    Some(match code {
        KeyA => 'a',
        KeyB => 'b',
        KeyC => 'c',
        KeyD => 'd',
        KeyE => 'e',
        KeyF => 'f',
        KeyG => 'g',
        KeyH => 'h',
        KeyI => 'i',
        KeyJ => 'j',
        KeyK => 'k',
        KeyL => 'l',
        KeyM => 'm',
        KeyN => 'n',
        KeyO => 'o',
        KeyP => 'p',
        KeyQ => 'q',
        KeyR => 'r',
        KeyS => 's',
        KeyT => 't',
        KeyU => 'u',
        KeyV => 'v',
        KeyW => 'w',
        KeyX => 'x',
        KeyY => 'y',
        KeyZ => 'z',
        _ => return None,
    })
}

/// The digit or symbol a US keyboard has there.
fn place(physical: PhysicalKey) -> Option<char> {
    use KeyCode::*;
    let PhysicalKey::Code(code) = physical else {
        return None;
    };
    Some(match code {
        Digit1 => '1',
        Digit2 => '2',
        Digit3 => '3',
        Digit4 => '4',
        Digit5 => '5',
        Digit6 => '6',
        Digit7 => '7',
        Digit8 => '8',
        Digit9 => '9',
        Digit0 => '0',
        Minus => '-',
        Equal => '=',
        BracketLeft => '[',
        BracketRight => ']',
        Backslash => '\\',
        Semicolon => ';',
        Quote => '\'',
        Comma => ',',
        Period => '.',
        Slash => '/',
        Backquote => '`',
        _ => return None,
    })
}

#[test]
fn shortcut_letters_follow_non_latin_key_positions() {
    assert_eq!(shortcut_letter('ь', KeyCode::KeyM.into()), 'm');
    assert_eq!(shortcut_letter('А', KeyCode::KeyF.into()), 'f');
    assert_eq!(shortcut_letter('М', KeyCode::KeyV.into()), 'v');
    assert_eq!(shortcut_letter('Q', KeyCode::KeyA.into()), 'q');
    assert_eq!(shortcut_letter('!', KeyCode::Digit1.into()), '!');
    assert_eq!((place(KeyCode::Digit1.into()), place(KeyCode::KeyA.into())), (Some('1'), None));
}

impl<A: App> ApplicationHandler<HostEvent> for Host<A> {
    fn user_event(&mut self, el: &ActiveEventLoop, ev: HostEvent) {
        use accesskit_winit::WindowEvent as W;
        let ev = match ev {
            HostEvent::Access(ev) => ev,
            HostEvent::Wake => {
                self.redraw = true;
                self.app.woken(&mut self.ctx);
                self.run_commands(el);
                return;
            }
        };
        match ev.window_event {
            W::InitialTreeRequested => self.ctx.set_accessibility(true),
            W::ActionRequested(req) => {
                if let Some((id, a)) = crate::accessibility::from_accesskit(&req, self.ctx.access_nodes()) {
                    self.events.push(Event::Access(id, a));
                }
            }
            W::AccessibilityDeactivated => self.ctx.set_accessibility(false),
        }
        self.redraw = true;
    }

    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.clipboard = None;
    }

    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.live.is_some() || self.parked.is_some() {
            return;
        }
        match self.create(el) {
            Ok(l) => {
                self.clipboard = Clipboard::new(el);
                self.app.host_window(l.window.clone());
                self.live = Some(l);
                self.app.setup(&mut self.ctx);
                self.frame();
                if let Some(l) = &self.live
                    && self.options.visible
                {
                    l.window.set_visible(true);
                }
                self.redraw = true;
                self.run_commands(el);
            }
            Err(e) => {
                self.error = Some(e);
                el.exit();
            }
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, id: WindowId, ev: WindowEvent) {
        // The app has shut down, or this is the rest of a window that was destroyed to hide it.
        if el.exiting() || self.live.as_ref().is_none_or(|l| l.window.id() != id) {
            return;
        }
        if let Some(l) = &mut self.live {
            l.access.process_event(&l.window, &ev);
        }
        let ppp = self.live.as_ref().map_or(1.0, |l| {
            let (size, scale) = (l.window.inner_size(), l.window.scale_factor());
            pixels_per_point(size, scale, self.app.zoom(), self.options.min_size).into()
        });
        let mut dirty = true;
        let label = match &ev {
            WindowEvent::MouseInput { state: ElementState::Pressed, .. } => "press",
            WindowEvent::MouseInput { .. } => "release",
            WindowEvent::KeyboardInput { .. } => "key",
            WindowEvent::MouseWheel { .. } => "scroll",
            WindowEvent::CursorMoved { .. } => "move",
            _ => "input",
        };
        match ev {
            WindowEvent::CloseRequested => {
                if self.app.close_requested(&mut self.ctx) {
                    self.hide(el);
                    el.exit();
                    return;
                }
            }
            WindowEvent::RedrawRequested => {
                self.redraw = false;
                self.exposed |= self.asked.take().is_none();
                self.unseen = false;
                self.frame();
                dirty = false;
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f32>(ppp);
                self.events.push(Event::PointerMoved(vec2(p.x, p.y)));
            }
            WindowEvent::CursorLeft { .. } => self.events.push(Event::PointerLeft),
            WindowEvent::MouseInput { state, button, .. } => match (state, button) {
                (ElementState::Pressed, MouseButton::Left) => self.events.push(Event::PointerDown),
                (ElementState::Released, MouseButton::Left) => self.events.push(Event::PointerUp),
                (ElementState::Pressed, MouseButton::Right) => self.events.push(Event::SecondaryDown),
                (ElementState::Pressed, MouseButton::Back) => self.events.push(Event::Back),
                (ElementState::Pressed, MouseButton::Forward) => self.events.push(Event::Forward),
                _ => dirty = false,
            },
            WindowEvent::Touch(t) => {
                let p = t.location.to_logical::<f32>(ppp);
                self.events.push(Event::PointerMoved(vec2(p.x, p.y)));
                match t.phase {
                    winit::event::TouchPhase::Started => self.events.push(Event::PointerDown),
                    winit::event::TouchPhase::Moved => {}
                    winit::event::TouchPhase::Ended => {
                        self.events.push(Event::PointerUp);
                        self.events.push(Event::PointerLeft);
                    }
                    winit::event::TouchPhase::Cancelled => {
                        self.events.push(Event::PointerCanceled);
                        self.events.push(Event::PointerLeft);
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let ev = match delta {
                    // Also touchpads on Windows and X11, in parts of a line. They send fewer events than a
                    // fast display has frames, so they glide like the wheel.
                    MouseScrollDelta::LineDelta(x, y) => Event::Scroll(vec2(x, y) * 56.0),
                    MouseScrollDelta::PixelDelta(p) => {
                        let p = p.to_logical::<f32>(ppp);
                        let d = vec2(p.x, p.y);
                        // Only macOS sends one for every frame, with the inertia in it.
                        if cfg!(target_os = "macos") { Event::ScrollPrecise(d) } else { Event::Scroll(d) }
                    }
                };
                self.events.push(ev);
            }
            WindowEvent::ModifiersChanged(m) => {
                let s = m.state();
                self.events.push(Event::Modifiers(Modifiers {
                    shift: s.shift_key(),
                    ctrl: s.control_key(),
                    alt: s.alt_key(),
                    command: if cfg!(target_os = "macos") { s.super_key() } else { s.control_key() },
                    system: !cfg!(target_os = "macos") && s.super_key(),
                }));
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                // A whole chord may arrive between redraws. Use the most
                // recent queued modifiers, not just the previous frame.
                let m = self.events.iter().rev().find_map(|e| match e {
                    Event::Modifiers(m) => Some(*m),
                    _ => None,
                }).unwrap_or(self.ctx.input.modifiers);
                if let Some(k) = self.key(&event.logical_key, event.physical_key) {
                    if let Some(c) = place(event.physical_key) {
                        self.events.push(Event::Place(c));
                    }
                    if k == Key::Char('v') && m.command && !m.alt {
                        if self.clipboard.is_none() {
                            self.clipboard = Clipboard::new(el);
                        }
                        if let Some(t) = self.clipboard.as_mut().and_then(Clipboard::text) {
                            self.events.push(Event::Paste(t));
                        }
                    } else {
                        self.events.push(if event.repeat { Event::Repeat(k) } else { Event::Key(k) });
                    }
                }
                if !m.command
                    && let Some(t) = &event.text
                    && !t.chars().all(char::is_control)
                {
                    self.events.push(Event::Text(t.to_string()));
                }
            }
            WindowEvent::Ime(Ime::Commit(t)) => {
                self.events.push(Event::Preedit(String::new(), None));
                self.events.push(Event::Text(t));
            }
            WindowEvent::Ime(Ime::Preedit(t, c)) => self.events.push(Event::Preedit(t, c)),
            WindowEvent::Ime(Ime::Disabled) => self.events.push(Event::Preedit(String::new(), None)),
            WindowEvent::Focused(f) => self.events.push(Event::Focus(f)),
            WindowEvent::DroppedFile(p) => self.app.file_dropped(&mut self.ctx, &p),
            WindowEvent::Moved(_) => {
                self.look_at = Instant::now();
                dirty = false
            }
            WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. }
            | WindowEvent::Occluded(false)
            | WindowEvent::ThemeChanged(_) => self.exposed = true,
            _ => dirty = false,
        }
        self.redraw |= dirty;
        if dirty
            && let Some(t) = &mut self.trace
            && t.input.is_none()
        {
            t.input = Some((Instant::now(), label));
        }
        self.run_commands(el);
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        self.run_commands(el);
        if self.error.is_some() {
            el.exit();
        }
        if el.exiting() {
            return;
        }
        let now = Instant::now();
        let hidden = match &self.live {
            Some(l) => l.window.is_minimized() == Some(true) || l.window.is_visible() == Some(false),
            None => self.parked.is_some(),
        };
        if !hidden {
            self.away = None;
            // Something else than this program may have shown the window.
            self.wake();
        }
        // Closed, and not only minimized.
        let closed = is_closed_window(
            hidden,
            self.live.is_some(),
            self.live.as_ref().and_then(|l| l.window.is_visible()),
            self.live.as_ref().and_then(|l| l.window.is_minimized()),
        );
        if let Some(dt) = self.app.minimized_interval()
            && hidden
        {
            if now.duration_since(self.last) >= dt {
                self.last = now;
                self.app.minimized_update();
            }
            let (since, rested) = *self.away.get_or_insert((now, false));
            if !rested && now.duration_since(since) >= REST_AFTER {
                self.away = Some((since, true));
                self.rest();
            }
            if closed && !self.asleep && now.duration_since(since) >= SLEEP_AFTER {
                self.sleep();
            }
            self.was_animating = false;
            self.redraw = true;
            el.set_control_flow(ControlFlow::WaitUntil(self.last + dt));
            return;
        }
        let Some(live) = &mut self.live else { return el.set_control_flow(ControlFlow::Wait) };
        if self.wake_at.is_some_and(|at| at <= now) {
            self.wake_at = None;
            self.redraw = true;
        }
        if self.redraw {
            if let Some(dt) = frame_interval(self.app.frame_limit(), self.paced, self.info.refresh_hz) {
                let ready = self.last + dt;
                if now < ready {
                    el.set_control_flow(ControlFlow::WaitUntil(ready));
                    return;
                }
            }
            let rest_at = *self.asked.get_or_insert(now) + REST_AFTER;
            live.window.request_redraw();
            // Wayland does not tell that a window is minimized or covered, but it gets no frames.
            if !self.unseen && now >= rest_at {
                self.unseen = true;
                self.rest();
            }
            el.set_control_flow(if self.unseen { ControlFlow::Wait } else { ControlFlow::WaitUntil(rest_at) });
            return;
        }
        // Nothing to draw, but measurements may still be on their way.
        let mut until = self.wake_at;
        if let Some(renderer)=&mut live.renderer && renderer.stats_pending() {
            let stats = renderer.poll_stats();
            if self.ctx.apply_stats(stats) {
                self.asked.get_or_insert(now);
                live.window.request_redraw();
            }
            let soon = now + Duration::from_millis(8);
            until = Some(until.map_or(soon, |at| at.min(soon)));
        }
        el.set_control_flow(match until {
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        });
    }
}

/// Center the window on its monitor, or keep a restored position on the monitor it belongs to,
/// smaller if it would not fit.
fn fit_on_screen(window: &Window, placed: bool) {
    let saved = placed.then(|| window.outer_position().ok().map(|p| (p.x, p.y))).flatten();
    let monitors: Vec<_> = window.available_monitors().collect();
    let monitor_at = |x: i32, y: i32| {
        monitors.iter().find(|m| {
            let (p, s) = (m.position(), m.size());
            x >= p.x && x < p.x + s.width as i32 && y >= p.y && y < p.y + s.height as i32
        })
    };
    let m = saved
        .and_then(|(x, y)| monitor_at(x + 32, y + 32).cloned())
        .or_else(|| window.current_monitor())
        .or_else(|| window.primary_monitor())
        .or_else(|| monitors.first().cloned());
    let Some(m) = m else { return };
    let (area, at) = (m.size(), m.position());
    // Room for a taskbar or dock and the title bar.
    let reserve = (96.0 * m.scale_factor()) as u32;
    let size = window.inner_size();
    let w = size.width.min(area.width.saturating_sub(reserve / 4));
    let h = size.height.min(area.height.saturating_sub(reserve));
    if (w, h) != (size.width, size.height) {
        let _ = window.request_inner_size(PhysicalSize::new(w, h));
    }
    if let Some((x, y)) = saved {
        // Keep the restored window whole on that monitor, clear of a taskbar at the bottom.
        let outer = window.outer_size();
        let right = at.x + area.width as i32;
        let bottom = at.y + area.height.saturating_sub(reserve) as i32;
        let nx = x.clamp(at.x, (right - outer.width as i32).max(at.x));
        let ny = y.clamp(at.y, (bottom - outer.height as i32).max(at.y));
        if (nx, ny) != (x, y) {
            window.set_outer_position(PhysicalPosition::new(nx, ny));
        }
    } else {
        let x = at.x + (area.width.saturating_sub(w) / 2) as i32;
        let y = at.y + (area.height.saturating_sub(h + reserve / 2) / 3) as i32;
        window.set_outer_position(PhysicalPosition::new(x, y));
    }
}

#[cfg(target_os = "windows")]
fn open_url_windows(u: &str) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: *mut std::ffi::c_void,
            operation: *const u16,
            file: *const u16,
            parameters: *const u16,
            directory: *const u16,
            show: i32,
        ) -> isize;
    }
    let operation: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = std::ffi::OsStr::new(u)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        )
    };
    if result > 32 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

fn open_url(u: &str) {
    if !(u.starts_with("https://") || u.starts_with("http://")) {
        return;
    }
    #[cfg(target_os = "windows")]
    let r = open_url_windows(u);
    // Something has to wait for the program, or it stays in the process list until this one ends.
    #[cfg(not(target_os = "windows"))]
    let r = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" })
        .arg(u)
        .spawn()
        .map(|mut child| drop(std::thread::spawn(move || child.wait())));
    if let Err(e) = r {
        log::warn!("could not open {u}: {e}");
    }
}

/// Native macOS split-layer presentation: an `NSVisualEffectView` (Sidebar, BehindWindow)
/// plus a narrow transparent `CAMetalLayer` on the left, paired with a fully opaque
/// `CAMetalLayer` covering the rest of the window. Both subviews override `hitTest:` to
/// return `nil` so all mouse, scroll, drag, and titlebar events pass straight through to
/// winit's `NSView`.
#[cfg(target_os = "macos")]
mod macos_split {
    use std::ffi::{c_char, c_void};
    use std::sync::Once;
    use winit::raw_window_handle::{
        AppKitDisplayHandle, AppKitWindowHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
    };
    use winit::window::Window;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }

    #[link(name = "objc")]
    unsafe extern "C" {
        fn objc_getClass(name: *const c_char) -> *mut c_void;
        fn objc_allocateClassPair(superclass: *mut c_void, name: *const c_char, extra: usize) -> *mut c_void;
        fn objc_registerClassPair(cls: *mut c_void);
        fn class_addMethod(cls: *mut c_void, sel: *mut c_void, imp: *const c_void, types: *const c_char) -> bool;
        fn sel_registerName(name: *const c_char) -> *mut c_void;
        fn objc_msgSend();
    }

    unsafe fn sel(name: &[u8]) -> *mut c_void {
        unsafe { sel_registerName(name.as_ptr().cast()) }
    }
    unsafe fn cls(name: &[u8]) -> *mut c_void {
        unsafe { objc_getClass(name.as_ptr().cast()) }
    }

    unsafe extern "C" fn pass_through_hit_test(
        _this: *mut c_void,
        _cmd: *mut c_void,
        _point: CGPoint,
    ) -> *mut c_void {
        std::ptr::null_mut()
    }

    fn register_classes() {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| unsafe {
            let hit_sel = sel(b"hitTest:\0");
            let types = b"@24@0:8{CGPoint=dd}16\0".as_ptr().cast();
            for (super_name, sub_name) in [
                (b"NSView\0".as_slice(), b"RustGlassMetalView\0".as_slice()),
                (b"NSVisualEffectView\0".as_slice(), b"RustGlassBackdropView\0".as_slice()),
            ] {
                if cls(sub_name).is_null() {
                    let sup = cls(super_name);
                    let pair = objc_allocateClassPair(sup, sub_name.as_ptr().cast(), 0);
                    if !pair.is_null() {
                        class_addMethod(pair, hit_sel, pass_through_hit_test as *const c_void, types);
                        objc_registerClassPair(pair);
                    }
                }
            }
        });
    }

    unsafe fn msg0_ptr(obj: *mut c_void, s: *mut c_void) -> *mut c_void {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s) }
    }
    unsafe fn msg0_void(obj: *mut c_void, s: *mut c_void) {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void) =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s) }
    }
    unsafe fn msg1_void_bool(obj: *mut c_void, s: *mut c_void, v: bool) {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, i8) =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s, v as i8) }
    }
    unsafe fn msg1_void_isize(obj: *mut c_void, s: *mut c_void, v: isize) {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, isize) =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s, v) }
    }
    unsafe fn msg1_void_usize(obj: *mut c_void, s: *mut c_void, v: usize) {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, usize) =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s, v) }
    }
    unsafe fn msg1_void_ptr(obj: *mut c_void, s: *mut c_void, v: *mut c_void) {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s, v) }
    }
    unsafe fn msg1_ptr_rect(obj: *mut c_void, s: *mut c_void, r: CGRect) -> *mut c_void {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s, r) }
    }
    unsafe fn msg1_void_rect(obj: *mut c_void, s: *mut c_void, r: CGRect) {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, CGRect) =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s, r) }
    }
    unsafe fn msg1_ptr_ptr(obj: *mut c_void, s: *mut c_void, a: *mut c_void) -> *mut c_void {
        let f: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        unsafe { f(obj, s, a) }
    }
    unsafe fn set_vfx_appearance(vfx: *mut c_void, dark: bool) {
        let name: &[u8] = if dark { b"NSAppearanceNameDarkAqua\0" } else { b"NSAppearanceNameAqua\0" };
        let f_str: unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_char) -> *mut c_void =
            unsafe { std::mem::transmute(objc_msgSend as *const ()) };
        let ns_str = unsafe { f_str(cls(b"NSString\0"), sel(b"stringWithUTF8String:\0"), name.as_ptr().cast()) };
        let app_obj = unsafe { msg1_ptr_ptr(cls(b"NSAppearance\0"), sel(b"appearanceNamed:\0"), ns_str) };
        unsafe { msg1_void_ptr(vfx, sel(b"setAppearance:\0"), app_obj) };
    }

    struct NativeViews {
        vfx: *mut c_void,
        side: *mut c_void,
        main: *mut c_void,
    }

    impl Drop for NativeViews {
        fn drop(&mut self) {
            unsafe {
                let remove = sel(b"removeFromSuperview\0");
                let release = sel(b"release\0");
                for v in [self.main, self.side, self.vfx] {
                    if !v.is_null() {
                        msg0_void(v, remove);
                        msg0_void(v, release);
                    }
                }
            }
        }
    }

    pub struct SplitViews {
        // Declared before `views` so Rust drops both wgpu surfaces before the
        // underlying NSViews are removed and released.
        pub side_surface: wgpu::Surface<'static>,
        pub side_config: wgpu::SurfaceConfiguration,
        pub main_surface: wgpu::Surface<'static>,
        pub main_config: wgpu::SurfaceConfiguration,
        views: NativeViews,
        last_w: u32,
        last_h: u32,
        last_side_px: u32,
        last_dark: bool,
        pub side_drawn: bool,
        pub main_drawn: bool,
    }

    impl SplitViews {
        pub fn create(
            window: &Window,
            instance: &wgpu::Instance,
            gpu: &crate::gpu::Gpu,
            format: wgpu::TextureFormat,
            present_mode: wgpu::PresentMode,
            side_px: u32,
            dark: bool,
        ) -> Result<Self, String> {
            register_classes();
            let handle = window.window_handle().map_err(|e| e.to_string())?;
            let RawWindowHandle::AppKit(raw) = handle.as_raw() else {
                return Err("not an AppKit window".into());
            };
            let page = raw.ns_view.as_ptr();
            let size = window.inner_size();
            let sf = window.scale_factor().max(1.0);
            let w_px = size.width.max(1);
            let h_px = size.height.max(1);
            let side_px = side_px.min(w_px.saturating_sub(1));
            let main_px = w_px.saturating_sub(side_px).max(1);
            let side_pt = side_px as f64 / sf;
            let main_pt = main_px as f64 / sf;
            let h_pt = h_px as f64 / sf;

            let side_rect = CGRect {
                origin: CGPoint { x: 0.0, y: 0.0 },
                size: CGSize { width: side_pt.max(1.0), height: h_pt.max(1.0) },
            };
            let main_rect = CGRect {
                origin: CGPoint { x: side_pt, y: 0.0 },
                size: CGSize { width: main_pt.max(1.0), height: h_pt.max(1.0) },
            };

            unsafe {
                let vfx_cls = {
                    let c = cls(b"RustGlassBackdropView\0");
                    if c.is_null() { cls(b"NSVisualEffectView\0") } else { c }
                };
                let metal_cls = {
                    let c = cls(b"RustGlassMetalView\0");
                    if c.is_null() { cls(b"NSView\0") } else { c }
                };

                let vfx = msg1_ptr_rect(msg0_ptr(vfx_cls, sel(b"alloc\0")), sel(b"initWithFrame:\0"), side_rect);
                msg1_void_isize(vfx, sel(b"setMaterial:\0"), 7); // NSVisualEffectMaterialSidebar
                msg1_void_isize(vfx, sel(b"setBlendingMode:\0"), 0); // BehindWindow
                msg1_void_isize(vfx, sel(b"setState:\0"), 0); // FollowsWindowActiveState
                msg1_void_usize(vfx, sel(b"setAutoresizingMask:\0"), 16); // ViewHeightSizable
                set_vfx_appearance(vfx, dark);
                msg1_void_bool(vfx, sel(b"setHidden:\0"), side_px == 0);

                let side_view = msg1_ptr_rect(msg0_ptr(metal_cls, sel(b"alloc\0")), sel(b"initWithFrame:\0"), side_rect);
                msg1_void_bool(side_view, sel(b"setWantsLayer:\0"), true);
                msg1_void_usize(side_view, sel(b"setAutoresizingMask:\0"), 16);
                msg1_void_bool(side_view, sel(b"setHidden:\0"), side_px == 0);

                let main_view = msg1_ptr_rect(msg0_ptr(metal_cls, sel(b"alloc\0")), sel(b"initWithFrame:\0"), main_rect);
                msg1_void_bool(main_view, sel(b"setWantsLayer:\0"), true);
                msg1_void_usize(main_view, sel(b"setAutoresizingMask:\0"), 16 | 2);

                let views = NativeViews { vfx, side: side_view, main: main_view };
                msg1_void_ptr(page, sel(b"addSubview:\0"), views.vfx);
                msg1_void_ptr(page, sel(b"addSubview:\0"), views.side);
                msg1_void_ptr(page, sel(b"addSubview:\0"), views.main);

                let make_surface = |v: *mut c_void| -> Result<wgpu::Surface<'static>, String> {
                    let ptr = std::ptr::NonNull::new(v).ok_or("null NSView")?;
                    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
                        raw_display_handle: Some(RawDisplayHandle::AppKit(AppKitDisplayHandle::new())),
                        raw_window_handle: RawWindowHandle::AppKit(AppKitWindowHandle::new(ptr)),
                    };
                    instance.create_surface_unsafe(target).map_err(|e| e.to_string())
                };
                let side_surface = make_surface(views.side)?;
                let main_surface = make_surface(views.main)?;

                let mut side_config = side_surface
                    .get_default_config(&gpu.adapter, side_px.max(1), if side_px > 0 { h_px } else { 1 })
                    .ok_or("side surface unsupported")?;
                side_config.format = format;
                side_config.present_mode = present_mode;
                side_config.desired_maximum_frame_latency = 2;
                side_config.alpha_mode = wgpu::CompositeAlphaMode::PostMultiplied;
                side_surface.configure(&gpu.device, &side_config);

                let mut main_config = main_surface
                    .get_default_config(&gpu.adapter, main_px, h_px)
                    .ok_or("main surface unsupported")?;
                main_config.format = format;
                main_config.present_mode = present_mode;
                main_config.desired_maximum_frame_latency = 2;
                main_config.alpha_mode = wgpu::CompositeAlphaMode::Opaque;
                main_surface.configure(&gpu.device, &main_config);

                Ok(Self {
                    side_surface,
                    side_config,
                    main_surface,
                    main_config,
                    views,
                    last_w: w_px,
                    last_h: h_px,
                    last_side_px: side_px,
                    last_dark: dark,
                    side_drawn: false,
                    main_drawn: false,
                })
            }
        }

        pub fn sync(
            &mut self,
            window: &Window,
            device: &wgpu::Device,
            w_px: u32,
            h_px: u32,
            side_px: u32,
            dark: bool,
        ) -> bool {
            let mut changed = false;
            if dark != self.last_dark {
                self.last_dark = dark;
                unsafe { set_vfx_appearance(self.views.vfx, dark); }
            }
            let side_px = side_px.min(w_px.saturating_sub(1));
            let main_px = w_px.saturating_sub(side_px).max(1);
            let need_reconfig = (w_px, h_px, side_px) != (self.last_w, self.last_h, self.last_side_px)
                || self.main_config.width != main_px
                || self.main_config.height != h_px
                || (side_px > 0 && (self.side_config.width != side_px || self.side_config.height != h_px));
            if need_reconfig {
                self.last_w = w_px;
                self.last_h = h_px;
                self.last_side_px = side_px;
                let sf = window.scale_factor().max(1.0);
                let side_pt = side_px as f64 / sf;
                let main_pt = main_px as f64 / sf;
                let h_pt = h_px as f64 / sf;
                unsafe {
                    let tx = cls(b"CATransaction\0");
                    if !tx.is_null() {
                        msg0_void(tx, sel(b"begin\0"));
                        msg1_void_bool(tx, sel(b"setDisableActions:\0"), true);
                    }
                    let hide_side = side_px == 0;
                    msg1_void_bool(self.views.vfx, sel(b"setHidden:\0"), hide_side);
                    msg1_void_bool(self.views.side, sel(b"setHidden:\0"), hide_side);
                    if !hide_side {
                        let sr = CGRect {
                            origin: CGPoint { x: 0.0, y: 0.0 },
                            size: CGSize { width: side_pt, height: h_pt },
                        };
                        msg1_void_rect(self.views.vfx, sel(b"setFrame:\0"), sr);
                        msg1_void_rect(self.views.side, sel(b"setFrame:\0"), sr);
                    }
                    let mr = CGRect {
                        origin: CGPoint { x: side_pt, y: 0.0 },
                        size: CGSize { width: main_pt, height: h_pt },
                    };
                    msg1_void_rect(self.views.main, sel(b"setFrame:\0"), mr);
                    if !tx.is_null() {
                        msg0_void(tx, sel(b"commit\0"));
                    }
                }
                if side_px > 0 {
                    self.side_config.width = side_px;
                    self.side_config.height = h_px;
                } else {
                    self.side_config.width = 1;
                    self.side_config.height = 1;
                }
                self.side_surface.configure(device, &self.side_config);
                self.main_config.width = main_px;
                self.main_config.height = h_px;
                self.main_surface.configure(device, &self.main_config);
                self.side_drawn = false;
                self.main_drawn = false;
                changed = true;
            }
            changed
        }

        pub fn sleep(&mut self, device: &wgpu::Device) {
            (self.side_config.width, self.side_config.height) = (1, 1);
            self.side_surface.configure(device, &self.side_config);
            (self.main_config.width, self.main_config.height) = (1, 1);
            self.main_surface.configure(device, &self.main_config);
            self.side_drawn = false;
            self.main_drawn = false;
        }
    }
}
