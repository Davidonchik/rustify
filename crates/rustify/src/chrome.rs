use super::*;
use rust_glass::{geometry::lerp, winit::window::ResizeDirection};
use std::cell::{Cell, RefCell};

/// Height of the strip that moves the window, in points.
const STRIP: f32 = 36.;
/// Width kept free for the window controls at the right end of the strip.
const CONTROLS: f32 = 105.;
/// The same for the traffic lights: their diameter, from the middle of one to the middle of the next, the
/// room on both sides of the three, all as on macOS, and how wide that makes them.
const LIGHT: f32 = 12.;
const APART: f32 = 20.;
const MARGIN: f32 = 12.;
const LIGHTS: f32 = 3. * APART + 2. * MARGIN;
pub const OWN_FRAME: bool = !cfg!(target_os = "macos");
/// Size of a window button in the Apple Music version: as wide as in Windows 11, and as tall as the line with
/// the buttons of the page, so that all of their signs are in one row. The Spotify version has them in the
/// line with its search, see [`set_line`].
const BUTTON: Vec2 = vec2(46., 52.);

#[cfg(any(windows, target_os = "macos"))]
use rust_glass::winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
#[cfg(windows)]
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{PtInRect, ScreenToClient},
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

#[cfg(windows)]
#[link(name = "dwmapi")]
extern "system" {
    fn DwmSetWindowAttribute(
        hwnd: isize,
        attr: u32,
        value: *const core::ffi::c_void,
        size: u32,
    ) -> i32;
}

#[cfg(windows)]
pub fn show_minimized(w: &Window) {
    if let Ok(handle) = w.window_handle() {
        if let RawWindowHandle::Win32(raw) = handle.as_raw() {
            unsafe {
                let _ = ShowWindow(HWND(raw.hwnd.get() as _), SW_SHOWMINNOACTIVE);
            }
            // The window is as it should be, and winit has to know: it hides a window that it takes
            // for a hidden one with every change, and does not hide it when asked to.
            w.set_minimized(true);
            w.set_visible(true);
            return;
        }
    }
    w.set_visible(true);
    w.set_minimized(true);
}

/// Zoom of the interface in percent. On Windows the title strip grows with it, and the hit test
/// below learns it from here. On macOS the title bar does not.
static ZOOM: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(100);

#[cfg(test)]
thread_local! {
    /// Lets a Mac draw the window as it is on Windows and Linux.
    pub static AS_ELSEWHERE: Cell<bool> = const { Cell::new(false) };
}
thread_local! {
    /// How tall the first line of the Spotify version is.
    static TALL: Cell<f32> = const { Cell::new(spotify::TOP) };
    /// The listener wants traffic lights for window buttons, and these at the left end.
    static TRAFFIC: Cell<(bool, bool)> = const { Cell::new((false, false)) };
}
/// Takes over which window buttons the listener wants, before a frame is laid out: traffic lights or
/// those of before, and the lights at the `left` end.
pub fn set_style(lights: bool, left: bool) {
    TRAFFIC.set((lights, left))
}
fn traffic() -> bool {
    TRAFFIC.get().0
}
/// Whether Rustify draws window buttons at the left end, which it does with traffic lights only. Those of
/// macOS are there anyway.
pub fn left() -> bool {
    own_frame() && TRAFFIC.get() == (true, true)
}
/// The width the buttons keep free in the strip.
fn reserved() -> f32 {
    if traffic() { LIGHTS } else { CONTROLS }
}
/// Tells how tall the line is that the Spotify version has at the top of the window now. The buttons are in
/// the middle of it.
pub fn set_line(tall: f32) {
    TALL.set(tall)
}
/// Whether the window buttons are in one line with those of the page.
fn in_line() -> bool {
    css::apple() || css::spotify()
}
/// Whether Rustify draws the window buttons.
pub fn own_frame() -> bool {
    #[cfg(test)]
    if AS_ELSEWHERE.get() {
        return true;
    }
    OWN_FRAME
}
/// Where the Apple Music and the Spotify version have the window buttons: in the upper right corner, or in the left one
/// if the listener puts the traffic lights there, equally wide at any zoom. Without a size where there are none, on macOS and on a `whole` screen.
pub fn buttons(ctx: &Context, whole: bool) -> Rect {
    let a = ctx.screen;
    let zoom = ZOOM.load(std::sync::atomic::Ordering::Relaxed).max(1) as f32 / 100.;
    let wide = if traffic() { LIGHTS } else { 3. * BUTTON.x };
    let size = if own_frame() && !whole { vec2(wide / zoom, if css::spotify() { TALL.get() } else { BUTTON.y }) } else { Vec2::ZERO };
    let x = if left() { a.left() } else { a.right() - size.x };
    rect(x, a.top(), size.x, size.y)
}
/// How much of the left end of the first line the window buttons take.
pub fn taken_left(ctx: &Context, whole: bool) -> f32 {
    if left() { buttons(ctx, whole).width() } else { 0. }
}
/// How much of the right end of the first line the window buttons take.
pub fn taken_right(ctx: &Context, whole: bool) -> f32 {
    if left() { 0. } else { buttons(ctx, whole).width() }
}

/// Where the three buttons in `block` take the pointer, from the left. Traffic lights are as on a Mac at the
/// left end, and have the close button in the corner at the right end, where Windows has it. The outer one
/// reaches the edge of the window, so that a pointer thrown into the corner is on it.
fn places(block: Rect) -> [(Action, Rect); 3] {
    use Action::{Close, Maximize, Minimize};
    if !traffic() {
        let wide = block.width() / 3.;
        let order = [Minimize, Maximize, Close];
        return std::array::from_fn(|n| (order[n], rect(block.left() + n as f32 * wide, block.top(), wide, block.height())));
    }
    let unit = block.width() / LIGHTS;
    let order = if left() { [Close, Minimize, Maximize] } else { [Minimize, Maximize, Close] };
    let edge = if left() { 0 } else { 2 };
    std::array::from_fn(|n| {
        let (mut from, mut to) = (middle(block, n) - APART * 0.5 * unit, middle(block, n) + APART * 0.5 * unit);
        if n == edge {
            (from, to) = (if left() { block.left() } else { from }, if left() { to } else { block.right() });
        }
        (order[n], rect(from, block.top(), to - from, block.height()))
    })
}
/// The middle of the `n`th traffic light from the left.
fn middle(block: Rect, n: usize) -> f32 {
    block.left() + (MARGIN + (n as f32 + 0.5) * APART) * block.width() / LIGHTS
}
/// The place of one of them.
#[cfg(any(windows, test))]
fn place_of(block: Rect, kind: Action) -> Rect {
    places(block).into_iter().find(|p| p.0 == kind).map_or(block, |p| p.1)
}
/// Where the traffic lights are in the strip of the Liquid Glass version.
fn strip_lights(screen: Rect) -> Rect {
    let x = if left() { screen.left() } else { screen.right() - LIGHTS };
    rect(x, 8., LIGHTS, 26.)
}
/// Where one of the buttons is in that strip.
#[cfg(any(windows, test))]
fn strip_place(screen: Rect, kind: Action) -> Rect {
    let n = match kind {
        Action::Minimize => 0,
        Action::Maximize => 1,
        _ => 2,
    };
    if traffic() { place_of(strip_lights(screen), kind) } else { button(screen, n) }
}

/// What a point on the first line of the Apple Music or the Spotify version is on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// Moves the window.
    Caption,
    /// The button that fills the screen. Windows 11 shows its layouts next to it.
    Maximize,
    /// Takes the pointer itself.
    Taken,
}
/// The first line of one of these versions: its buttons and those of the window, and what is left to move
/// the window with. In points.
struct Line {
    /// The uppermost first, see [`Context::widgets_in`].
    widgets: Vec<(Rect, Sense, Order)>,
    buttons: Rect,
    all: Rect,
    /// Pages scroll below it, and what is on them does not count.
    over_page: bool,
    #[cfg_attr(not(windows), allow(dead_code))]
    pixels_per_point: f32,
}
impl Line {
    fn of(ctx: &Context) -> Self {
        let over_page = !css::spotify();
        let all = rect(ctx.screen.left(), ctx.screen.top(), ctx.screen.width(), if over_page { apple::TOP } else { TALL.get() });
        Self { widgets: ctx.widgets_in(all), buttons: buttons(ctx, false), all, over_page, pixels_per_point: ctx.pixels_per_point }
    }
    fn part(&self, p: Vec2) -> Part {
        // Around the traffic lights the window can still be moved.
        if let Some((kind, _)) = places(self.buttons).into_iter().find(|b| b.1.contains(p)) {
            return if kind == Action::Maximize { Part::Maximize } else { Part::Taken };
        }
        // The shade behind a dialog does not count either.
        let takes = |&(r, sense, order): &(Rect, Sense, Order)| sense != Sense::Hover && (order > Order::Content || !self.over_page) && r.width() < self.all.width();
        let taken = self.widgets.iter().find(|w| w.0.contains(p)).is_some_and(takes);
        if self.all.contains(p) && !taken { Part::Caption } else { Part::Taken }
    }
}
thread_local! {
    /// That line as the last frame has drawn it, for the hit test of Windows, which comes between frames.
    /// Nothing in the other versions and in the mini player.
    static LINE: RefCell<Option<Line>> = const { RefCell::new(None) };
}

/// How far a page stays below the top of the window. `own` is the room for the controls Rustify
/// draws itself. macOS lays its title bar over the page instead, equally tall at any zoom.
#[cfg(not(target_os = "macos"))]
pub fn top_inset(own: f32) -> f32 {
    own
}
#[cfg(target_os = "macos")]
pub fn top_inset(_own: f32) -> f32 {
    const TITLE_BAR: f32 = 38.;
    TITLE_BAR * 100. / ZOOM.load(std::sync::atomic::Ordering::Relaxed) as f32
}

// Native non-client hit tests run before press/move events can be batched
// by the frame limiter. No Rust pointers are retained by the window.
#[cfg(windows)]
pub fn native_frame(w: &Window, enabled: bool) {
    if let Ok(handle) = w.window_handle() {
        if let RawWindowHandle::Win32(raw) = handle.as_raw() {
            let hwnd = HWND(raw.hwnd.get() as _);
            unsafe {
                if enabled {
                    let _ = RemoveWindowSubclass(hwnd, Some(full_frame), 2);
                    let _ = SetWindowSubclass(hwnd, Some(test_frame), 1, 0);
                    // Windows 11 DWM rounds the borderless window corners.
                    let corner: i32 = 2; // DWMWCP_ROUND
                    let _ = DwmSetWindowAttribute(
                        hwnd.0 as isize,
                        33, // DWMWA_WINDOW_CORNER_PREFERENCE
                        (&corner as *const i32).cast(),
                        std::mem::size_of::<i32>() as u32,
                    );
                } else {
                    let _ = RemoveWindowSubclass(hwnd, Some(test_frame), 1);
                    let _ = SetWindowSubclass(hwnd, Some(full_frame), 2, 0);
                }
            }
        }
    }
}

/// The page reaches under a clear title bar, which the traffic lights share with an empty toolbar.
/// Full screen goes without the toolbar: there it would lie over the page.
#[cfg(target_os = "macos")]
pub fn native_frame(w: &Window, enabled: bool) {
    title_bar(w, true, enabled)
}

/// Follows the window to the whole screen and back, whoever sends it there: the player or its green
/// button. The toolbar would lie over the page there, so it is only on the window. macOS draws the title
/// bar gray on the way, so nobody sees it until the window is there.
#[cfg(target_os = "macos")]
pub fn follow_screen(w: &Window) {
    use block2::RcBlock;
    use objc2::{class, msg_send, runtime::AnyObject, MainThreadMarker};
    use objc2_app_kit::{NSToolbar, NSWindowButton};
    use objc2_foundation::NSString;

    let Some(window) = ns_window(w) else {
        return;
    };
    // The buttons are in the title bar, and that is in what holds it together with the toolbar.
    let button = window.standardWindowButton(NSWindowButton::CloseButton);
    // SAFETY: the window keeps these views, and it is there for as long as the app is.
    let bar = button.and_then(|b| unsafe { b.superview() }).and_then(|b| unsafe { b.superview() });
    for (name, whole, there) in [("WillEnter", true, false), ("DidEnter", true, true), ("WillExit", false, false), ("DidExit", false, true)] {
        let (window_, bar) = (window.clone(), bar.clone());
        let step: RcBlock<dyn Fn(*mut AnyObject)> = RcBlock::new(move |_| {
            if let Some(bar) = &bar {
                bar.setAlphaValue(there as u8 as f64)
            }
            let Some(mtm) = MainThreadMarker::new() else { return };
            if whole && !there {
                window_.setToolbar(None)
            } else if !whole && there && window_.toolbar().is_none() && !COMPACT.load(std::sync::atomic::Ordering::Relaxed) {
                window_.setToolbar(Some(&NSToolbar::new(mtm)))
            }
        });
        let (name, nobody) = (NSString::from_str(&format!("NSWindow{name}FullScreenNotification")), std::ptr::null_mut::<AnyObject>());
        // SAFETY: the arguments are those that AppKit wants, and the center copies the block. The window lives
        // as long as the app does, and so do these observers.
        unsafe {
            let center: *mut AnyObject = msg_send![class!(NSNotificationCenter), defaultCenter];
            let _: *mut AnyObject = msg_send![center, addObserverForName: &*name, object: &*window, queue: nobody, usingBlock: &*step];
        }
    }
}
#[cfg(not(target_os = "macos"))]
pub fn follow_screen(_w: &Window) {}
/// Whether the window is the mini player.
#[cfg(target_os = "macos")]
static COMPACT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The mini player reaches up to the edge too, but has no room for a toolbar.
#[cfg(target_os = "macos")]
pub fn compact(w: &Window, on: bool) {
    COMPACT.store(on, std::sync::atomic::Ordering::Relaxed);
    // Nothing but its corners changes its size, see `mini::MiniWindow::pull`.
    w.set_resizable(!on);
    title_bar(w, true, !on);
    hide_zoom(w, on)
}

#[cfg(target_os = "macos")]
fn ns_window(w: &Window) -> Option<objc2::rc::Retained<objc2_app_kit::NSWindow>> {
    let RawWindowHandle::AppKit(raw) = w.window_handle().ok()?.as_raw() else {
        return None;
    };
    // SAFETY: winit hands out the view of a window that is alive, and `w` keeps it so.
    unsafe { &*raw.ns_view.as_ptr().cast::<objc2_app_kit::NSView>() }.window()
}

/// The green button has nothing to do on a window that stays small.
#[cfg(target_os = "macos")]
fn hide_zoom(w: &Window, hide: bool) {
    let button = ns_window(w).and_then(|w| w.standardWindowButton(objc2_app_kit::NSWindowButton::ZoomButton));
    if let Some(b) = button.filter(|b| b.isHidden() != hide) {
        b.setHidden(hide)
    }
}

/// The frame of the window as x, y, width and height, and the pointer. Both in points of the desktop,
/// which has its origin at the bottom.
#[cfg(target_os = "macos")]
pub fn frame_and_pointer(w: &Window) -> Option<([f64; 4], [f64; 2])> {
    let f = ns_window(w)?.frame();
    let p = objc2_app_kit::NSEvent::mouseLocation();
    Some(([f.origin.x, f.origin.y, f.size.width, f.size.height], [p.x, p.y]))
}

/// Moves and resizes the window in one step.
#[cfg(target_os = "macos")]
pub fn set_frame(w: &Window, [x, y, width, height]: [f64; 4]) {
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    if let Some(w) = ns_window(w) {
        w.setFrame_display(NSRect::new(NSPoint::new(x, y), NSSize::new(width, height)), true)
    }
}

#[cfg(not(target_os = "macos"))]
pub fn frame_and_pointer(_w: &Window) -> Option<([f64; 4], [f64; 2])> {
    None
}

#[cfg(not(target_os = "macos"))]
pub fn set_frame(_w: &Window, _frame: [f64; 4]) {}

#[cfg(not(target_os = "macos"))]
pub fn compact(_w: &Window, _on: bool) {}

/// The mini player can always be moved, whatever the pointer was on when it opened. A double click on its
/// upper edge does not fill the screen with it. `pulls` is when the pointer is on a corner, which does not
/// move it.
#[cfg(target_os = "macos")]
pub fn compact_controls(w: &Window, pulls: bool) {
    title_bar_free(w, !pulls, false);
    hide_zoom(w, true)
}

#[cfg(not(target_os = "macos"))]
pub fn compact_controls(_w: &Window, _pulls: bool) {
    LINE.set(None)
}

#[cfg(target_os = "macos")]
fn title_bar(w: &Window, clear: bool, toolbar: bool) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSTitlebarSeparatorStyle, NSToolbar, NSView, NSWindowStyleMask, NSWindowTitleVisibility,
        NSWindowToolbarStyle,
    };

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(handle) = w.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(raw) = handle.as_raw() else {
        return;
    };
    let view = unsafe { &*raw.ns_view.as_ptr().cast::<NSView>() };
    let Some(window) = view.window() else {
        return;
    };
    let mask = window.styleMask();
    if mask.contains(NSWindowStyleMask::FullSizeContentView) != clear {
        window.setStyleMask(mask ^ NSWindowStyleMask::FullSizeContentView);
        // Without this the keyboard is dead until the next click.
        window.makeFirstResponder(Some(view));
    }
    window.setTitlebarAppearsTransparent(clear);
    let (title, line) = if clear {
        (NSWindowTitleVisibility::Hidden, NSTitlebarSeparatorStyle::None)
    } else {
        (NSWindowTitleVisibility::Visible, NSTitlebarSeparatorStyle::Automatic)
    };
    window.setTitleVisibility(title);
    window.setTitlebarSeparatorStyle(line);
    if window.toolbar().is_some() != toolbar {
        let empty = toolbar.then(|| NSToolbar::new(mtm));
        window.setToolbar(empty.as_deref());
    }
    window.setToolbarStyle(if css::apple() { NSWindowToolbarStyle::Unified } else { NSWindowToolbarStyle::UnifiedCompact });
}

/// The menu of windows. macOS adds its own entries to it, and their shortcuts work only from there:
/// Fill, Center and the halves of the screen.
#[cfg(target_os = "macos")]
pub fn window_menu() {
    use objc2::{sel, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSMenu, NSMenuItem};
    use objc2_foundation::NSString;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let Some(bar) = app.mainMenu().filter(|_| app.windowsMenu().is_none()) else {
        return;
    };
    let title = NSString::from_str(tr("Window"));
    let menu = NSMenu::initWithTitle(mtm.alloc(), &title);
    for (name, action, key) in [(tr("Minimize window"), sel!(performMiniaturize:), "m"), (tr("Zoom"), sel!(performZoom:), "")] {
        let item = NSMenuItem::new(mtm);
        item.setTitle(&NSString::from_str(name));
        item.setKeyEquivalent(&NSString::from_str(key));
        // Without a target it goes to the window that has the keyboard.
        // SAFETY: every window has both of these actions, which take only the sender.
        unsafe { item.setAction(Some(action)) }
        menu.addItem(&item)
    }
    let entry = NSMenuItem::new(mtm);
    entry.setTitle(&title);
    entry.setSubmenu(Some(&menu));
    bar.addItem(&entry);
    app.setWindowsMenu(Some(&menu))
}

#[cfg(not(target_os = "macos"))]
pub fn window_menu() {}

/// What the sharing menu is asked for: a page of Spotify, and the button that was pressed.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub struct Share {
    pub uri: String,
    pub name: String,
    pub art: ImageSet,
    pub from: Rect,
}

#[cfg(target_os = "macos")]
mod sharing {
    use block2::RcBlock;
    use objc2::{class, define_class, msg_send, rc::{Allocated, Retained}, runtime::AnyObject, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::NSImage;
    use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString};

    pub struct Links {
        link: String,
        embed: String,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = Links]
        pub struct ShareExtras;

        unsafe impl NSObjectProtocol for ShareExtras {}

        impl ShareExtras {
            #[unsafe(method_id(sharingServicePicker:sharingServicesForItems:proposedSharingServices:))]
            fn services(&self, _picker: &AnyObject, _items: &NSArray, proposed: &NSArray) -> Retained<NSArray> {
                let mut all = proposed.to_vec();
                let links = self.ivars();
                all.extend(copies(crate::i18n::tr("Copy link"), "link", links.link.clone()));
                all.extend(copies(crate::i18n::tr("Copy embed code"), "chevron.left.forwardslash.chevron.right", links.embed.clone()));
                NSArray::from_retained_slice(&all)
            }
        }
    );

    impl ShareExtras {
        /// Adds the entries of Music below the apps that macOS offers for `link`.
        pub fn new(mtm: MainThreadMarker, link: String) -> Retained<Self> {
            let source = link.replacen("open.spotify.com/", "open.spotify.com/embed/", 1);
            let embed = format!(r#"<iframe src="{source}" width="100%" height="352" frameborder="0" allow="autoplay; clipboard-write; encrypted-media; fullscreen; picture-in-picture" loading="lazy"></iframe>"#);
            let this = Self::alloc(mtm).set_ivars(Links { link, embed });
            // SAFETY: `init` of NSObject takes nothing and returns the object.
            unsafe { msg_send![super(this), init] }
        }
    }

    /// An entry that puts `text` on the clipboard.
    fn copies(title: &str, symbol: &str, text: String) -> Option<Retained<AnyObject>> {
        let image = NSImage::imageWithSystemSymbolName_accessibilityDescription(&NSString::from_str(symbol), None)?;
        let title = NSString::from_str(title);
        let action: RcBlock<dyn Fn()> = RcBlock::new(move || {
            let (text, kind) = (NSString::from_str(&text), NSString::from_str("public.utf8-plain-text"));
            // SAFETY: Documented methods of NSPasteboard with the types they take. AppKit calls this
            // on the main thread.
            unsafe {
                let board: Retained<AnyObject> = msg_send![class!(NSPasteboard), generalPasteboard];
                let _: isize = msg_send![&*board, clearContents];
                let _: bool = msg_send![&*board, setString: &*text, forType: &*kind];
            }
        });
        // SAFETY: The designated initializer of NSSharingService, which copies the block.
        unsafe {
            let new: Allocated<AnyObject> = msg_send![class!(NSSharingService), alloc];
            msg_send![new, initWithTitle: &*title, image: &*image, alternateImage: None::<&NSImage>, handler: &*action]
        }
    }
}

/// Opens the sharing menu of macOS below the button. Returns whether it did.
#[cfg(target_os = "macos")]
pub fn share(w: &Window, s: &Share) -> bool {
    use block2::RcBlock;
    use objc2::{class, msg_send, rc::{Allocated, Retained}, runtime::{AnyClass, AnyObject}, AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSImage, NSView};
    use objc2_foundation::{NSArray, NSData, NSPoint, NSRect, NSSize, NSString};
    use std::cell::RefCell;

    /// `NSRectEdgeMaxY`: below, in a view that counts from the top.
    const BELOW: usize = 3;
    thread_local! {
        /// The picker does not keep its delegate, and is itself only kept while it is used.
        static OPEN: RefCell<Option<(Retained<AnyObject>, Retained<sharing::ShareExtras>)>> = const { RefCell::new(None) };
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return false;
    };
    let Ok(handle) = w.window_handle() else {
        return false;
    };
    let RawWindowHandle::AppKit(raw) = handle.as_raw() else {
        return false;
    };
    // SAFETY: The handle of a window that is there points to its view.
    let Some(view) = (unsafe { Retained::retain(raw.ns_view.as_ptr().cast::<NSView>()) }) else {
        return false;
    };
    let link = menus::web_link(&s.uri);
    let address = NSString::from_str(&link);
    // SAFETY: Documented methods of AppKit and Foundation with the types they take, on the main thread.
    let picker = unsafe {
        let url: Option<Retained<AnyObject>> = msg_send![class!(NSURL), URLWithString: &*address];
        let Some(url) = url else {
            return false;
        };
        let cover = s.art.sources.iter().find_map(|x| cover_cache::load(&x.url)).and_then(|bytes| NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&bytes)));
        // With its name and cover, which macOS shows on top of the menu since version 13.
        let named = AnyClass::get(c"NSPreviewRepresentingActivityItem").and_then(|class| {
            let title = NSString::from_str(&s.name);
            let new: Allocated<AnyObject> = msg_send![class, alloc];
            let item: Option<Retained<AnyObject>> = msg_send![new, initWithItem: &*url, title: &*title, image: cover.as_deref(), icon: None::<&NSImage>];
            item
        });
        let items = NSArray::from_retained_slice(&[named.unwrap_or(url)]);
        let new: Allocated<AnyObject> = msg_send![class!(NSSharingServicePicker), alloc];
        let picker: Option<Retained<AnyObject>> = msg_send![new, initWithItems: &*items];
        picker
    };
    let Some(picker) = picker else {
        return false;
    };
    let extras = sharing::ShareExtras::new(mtm, link);
    let zoom = f64::from(ZOOM.load(std::sync::atomic::Ordering::Relaxed)) / 100.;
    let at = |v: f32| f64::from(v) * zoom;
    let from = NSRect::new(NSPoint::new(at(s.from.left()), at(s.from.top())), NSSize::new(at(s.from.width()), at(s.from.height())));
    // SAFETY: As above. The delegate and the picker are kept in `OPEN`.
    unsafe {
        let _: () = msg_send![&*picker, setDelegate: &*extras];
    }
    OPEN.set(Some((picker.clone(), extras)));
    // After this event: the menu may run a loop of its own, and winit does not expect that inside one.
    let show: RcBlock<dyn Fn()> = RcBlock::new(move || {
        // SAFETY: As above, and the block holds on to the picker and the view.
        unsafe {
            let _: () = msg_send![&*picker, showRelativeToRect: from, ofView: &*view, preferredEdge: BELOW];
        }
    });
    // SAFETY: The run loop copies the block and calls it on this thread.
    unsafe {
        let main: Retained<AnyObject> = msg_send![class!(NSRunLoop), mainRunLoop];
        let _: () = msg_send![&*main, performBlock: &*show];
    }
    true
}

#[cfg(not(target_os = "macos"))]
pub fn share(_w: &Window, _s: &Share) -> bool {
    false
}

/// Whether the clear title bar moves the window, and whether a double click there does what the
/// listener has set in macOS, as on an ordinary one. They are off over what Rustify has there, such
/// as a slider that is dragged itself.
#[cfg(target_os = "macos")]
fn title_bar_free(w: &Window, free: bool, double: bool) {
    use objc2::{msg_send, runtime::NSObjectProtocol, sel};
    use objc2_app_kit::NSView;

    let Ok(handle) = w.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(raw) = handle.as_raw() else {
        return;
    };
    // SAFETY: winit hands out the view of a window that is alive, and `w` keeps it so.
    let view = unsafe { &*raw.ns_view.as_ptr().cast::<NSView>() };
    let Some(window) = view.window() else {
        return;
    };
    if window.isMovable() != free {
        window.setMovable(free)
    }
    // Not in the headers of AppKit, so a later macOS may be without it.
    if !window.respondsToSelector(sel!(setTitlebarHandlesDoubleClickWhenTransparent:)) || !window.respondsToSelector(sel!(titlebarHandlesDoubleClickWhenTransparent)) {
        return;
    }
    // SAFETY: the window has just said that it knows both. They return and take a BOOL.
    let was: bool = unsafe { msg_send![&*window, titlebarHandlesDoubleClickWhenTransparent] };
    if was != double {
        // SAFETY: as above.
        let _: () = unsafe { msg_send![&*window, setTitlebarHandlesDoubleClickWhenTransparent: double] };
    }
}

/// Keeps clicks on the clear title bar of macOS from what the page has scrolled below it. The wheel
/// still reaches the page.
pub fn cover_title_bar(ui: &mut Ui, tall: f32) {
    if !OWN_FRAME || css::apple() {
        let a = ui.ctx.screen;
        ui.clip = a;
        ui.interact(ui.make_id("title bar"), rect(a.left(), a.top(), a.width(), tall), Sense::Click);
    }
}

/// The Apple Music version has the traffic lights lower, in a bar as tall as that of Music.
#[cfg(target_os = "macos")]
pub fn match_skin(w: &Window) {
    static TALL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if TALL.swap(css::apple(), std::sync::atomic::Ordering::Relaxed) != css::apple() {
        native_frame(w, w.fullscreen().is_none())
    }
}

#[cfg(not(target_os = "macos"))]
pub fn match_skin(_w: &Window) {}

#[cfg(not(any(windows, target_os = "macos")))]
pub fn native_frame(_w: &Window, _enabled: bool) {}

/// winit keeps a maximized window inside the work area even in full screen, which leaves a black
/// strip as tall as the taskbar. In full screen the page takes the whole window.
#[cfg(windows)]
unsafe extern "system" fn full_frame(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(full_frame), id);
    }
    if msg == WM_NCCALCSIZE && wp.0 != 0 {
        return LRESULT(0);
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// Where the maximize button is, in pixels of the page.
#[cfg(windows)]
static MAXIMIZE: std::sync::Mutex<RECT> = std::sync::Mutex::new(RECT { left: 0, top: 0, right: 0, bottom: 0 });

/// The pointer is on that button.
#[cfg(windows)]
static ON_MAXIMIZE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Windows 11 offers its snap layouts over what the hit test calls the maximize button. The pointer
/// is outside of the page there for Windows, so the page gets what happens on the button from here.
/// Returns the answer to a message that goes no further.
#[cfg(windows)]
unsafe fn maximize_button(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    use std::sync::atomic::Ordering::Relaxed;
    const WM_MOUSELEAVE: u32 = 0x2a3;
    let mut p = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
    let on = wp.0 == HTMAXBUTTON as usize;
    let leave = || {
        if ON_MAXIMIZE.swap(false, Relaxed) {
            DefSubclassProc(hwnd, WM_MOUSELEAVE, WPARAM(0), LPARAM(0));
        }
    };
    match msg {
        WM_NCHITTEST => {
            let button = *MAXIMIZE.lock().unwrap_or_else(|e| e.into_inner());
            let hit = ScreenToClient(hwnd, &mut p).as_bool() && PtInRect(&button, p).as_bool();
            return hit.then_some(LRESULT(HTMAXBUTTON as isize));
        }
        WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK | WM_NCLBUTTONUP if on => {
            let _ = ScreenToClient(hwnd, &mut p);
            let at = LPARAM((p.y << 16 | p.x & 0xffff) as isize);
            // The left button is down in the message of a press.
            let (inner, keys) = match msg {
                WM_NCMOUSEMOVE => (WM_MOUSEMOVE, 0),
                WM_NCLBUTTONUP => (WM_LBUTTONUP, 0),
                _ => (WM_LBUTTONDOWN, 1),
            };
            let was = ON_MAXIMIZE.swap(true, Relaxed);
            DefSubclassProc(hwnd, inner, WPARAM(keys), at);
            if !was {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE | TME_NONCLIENT,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut track);
            }
            // Windows would draw a button of its own for a press.
            return (msg != WM_NCMOUSEMOVE).then_some(LRESULT(0));
        }
        WM_NCMOUSEMOVE | WM_NCMOUSELEAVE => leave(),
        // The pointer has left the page for the button on it.
        WM_MOUSELEAVE if ON_MAXIMIZE.load(Relaxed) => return Some(LRESULT(0)),
        _ => {}
    }
    None
}

#[cfg(windows)]
unsafe extern "system" fn test_frame(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        let _ = RemoveWindowSubclass(hwnd, Some(test_frame), id);
    }
    if let Some(answer) = maximize_button(hwnd, msg, wp, lp) {
        return answer;
    }
    if msg == WM_NCHITTEST {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_ok() {
            let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
            let x = (lp.0 as i16 as i32 - r.left) as f32 / scale;
            let y = ((lp.0 >> 16) as i16 as i32 - r.top) as f32 / scale;
            let w = (r.right - r.left) as f32 / scale;
            let h = (r.bottom - r.top) as f32 / scale;
            if let Zone::Edge(d) = zone(vec2(x, y), vec2(w, h), IsZoomed(hwnd).as_bool()) {
                use ResizeDirection::*;
                return LRESULT(match d {
                    North => HTTOP,
                    South => HTBOTTOM,
                    West => HTLEFT,
                    East => HTRIGHT,
                    NorthWest => HTTOPLEFT,
                    NorthEast => HTTOPRIGHT,
                    SouthWest => HTBOTTOMLEFT,
                    SouthEast => HTBOTTOMRIGHT,
                } as isize);
            }
            // By the page itself: a window that fills the screen reaches beyond it.
            let mut at = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
            let _ = ScreenToClient(hwnd, &mut at);
            let part = LINE.with_borrow(|l| l.as_ref().map(|l| l.part(vec2(at.x as f32, at.y as f32) / l.pixels_per_point)));
            match part {
                Some(Part::Caption) => return LRESULT(HTCAPTION as isize),
                Some(Part::Maximize) => return LRESULT(HTMAXBUTTON as isize),
                Some(Part::Taken) => return DefSubclassProc(hwnd, msg, wp, lp),
                None => {}
            }
            let zoom = ZOOM.load(std::sync::atomic::Ordering::Relaxed) as f32 / 100.;
            let clear = if left() { x > reserved() * zoom } else { x < w - reserved() * zoom };
            if y < STRIP * zoom && clear {
                return LRESULT(HTCAPTION as isize);
            }
        }
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}

/// What the user asked the window to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Minimize,
    /// Maximize, or restore a maximized window.
    Maximize,
    Close,
    Move,
    Resize(ResizeDirection),
    Menu(Vec2),
}

/// What part of the window frame a point is on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Zone {
    Edge(ResizeDirection),
    Caption,
    Controls,
    Client,
}

/// Thickness of the edges that resize the window, and how far a corner
/// reaches along them.
const EDGE: f32 = 7.;
const CORNER: f32 = 16.;

fn zone(p: Vec2, size: Vec2, maximized: bool) -> Zone {
    use ResizeDirection::*;
    let (right, bottom) = (size.x - p.x, size.y - p.y);
    if !maximized && p.x.min(p.y).min(right).min(bottom) < EDGE {
        let (n, s) = (p.y < CORNER, bottom < CORNER);
        let (w, e) = (p.x < CORNER, right < CORNER);
        return Zone::Edge(match (n, s, w, e) {
            (true, _, true, _) => NorthWest,
            (true, _, _, true) => NorthEast,
            (_, true, true, _) => SouthWest,
            (_, true, _, true) => SouthEast,
            (true, ..) => North,
            (_, true, ..) => South,
            (_, _, true, _) => West,
            _ => East,
        });
    }
    match p.y < STRIP {
        true if (if left() { p.x } else { right }) > reserved() => Zone::Caption,
        true => Zone::Controls,
        false => Zone::Client,
    }
}

fn resize_cursor(d: ResizeDirection) -> rust_glass::context::Cursor {
    use rust_glass::context::Cursor::*;
    use ResizeDirection::*;
    match d {
        East | West => ResizeHorizontal,
        North | South => ResizeVertical,
        NorthWest | SouthEast => ResizeNwSe,
        NorthEast | SouthWest => ResizeNeSw,
    }
}

/// Moving and resizing for a window without native hit tests. `bar` is what moves it.
fn frame(ui: &mut Ui, maximized: bool, bar: Rect) -> Option<Action> {
    let a = ui.ctx.screen;
    let size = vec2(a.width(), a.height());
    let id = ui.make_id("caption");
    let bar = ui.interact(id, bar, Sense::Drag);
    if bar.secondary_clicked {
        return bar.pointer.map(Action::Menu);
    }
    // The compositor takes the pointer once a move starts, so wait for the
    // pointer to leave the spot. That keeps double clicks working.
    let armed = id.with("armed");
    if bar.pressed {
        ui.ctx.set(armed, !bar.double_clicked);
        if bar.double_clicked {
            return Some(Action::Maximize);
        }
    }
    let from = ui.ctx.input.press_origin;
    if bar.held && bar.pointer.is_some_and(|p| (p - from).length() > 3.) && ui.ctx.get(armed) {
        ui.ctx.set(armed, false);
        return Some(Action::Move);
    }
    if maximized {
        return None;
    }
    let id = ui.make_id("edge");
    let mut action = None;
    for r in [
        rect(0., 0., size.x, EDGE),
        rect(0., size.y - EDGE, size.x, EDGE),
        rect(0., 0., EDGE, size.y),
        rect(size.x - EDGE, 0., EDGE, size.y),
    ] {
        let r = ui.interact(id, r, Sense::Drag);
        let Some(p) = r.pointer.filter(|_| r.hovered || r.pressed) else {
            continue;
        };
        if let Zone::Edge(d) = zone(if r.pressed { from } else { p }, size, false) {
            ui.ctx.cursor = resize_cursor(d);
            if r.pressed {
                action = Some(Action::Resize(d));
            }
        }
    }
    action
}

/// The place of a window button, from the left.
fn button(screen: Rect, n: usize) -> Rect {
    rect(screen.right() - 101. + n as f32 * 30., 8., 30., 26.)
}

/// Title and window buttons. `native` leaves moving and resizing to the
/// system. `active` is whether the window has the keyboard.
pub fn strip(ctx: &mut Context, maximized: bool, native: bool, active: bool) -> Option<Action> {
    let a = ctx.screen;
    let id = Id::new("chrome");
    // Above modal scrims, so an open dialog never traps the window.
    let layer = ctx.layer(id, Order::Popup);
    let mut ui = Ui::new(ctx, layer, id, a);
    let mut action = if native {
        None
    } else {
        frame(&mut ui, maximized, rect(if left() { reserved() } else { 0. }, 0., a.width() - reserved(), STRIP))
    };
    // The name of the app stays clear of the buttons.
    text(
        &mut ui,
        rect(if left() { reserved() } else { 24. }, 7., 100., 26.),
        "Rustify",
        13.,
        Weight::Bold,
        text_color(),
    );
    if traffic() {
        return traffic_lights(&mut ui, strip_lights(a), maximized, active, true).or(action);
    }
    let bar = rect(a.right() - 102., 8., 92., 26.);
    let over = ui.interact(ui.make_id("bar"), bar, Sense::Hover).hovered;
    let theme = css::active();
    let idle = theme.icon_color.unwrap_or_else(muted_color);
    let mut cells = Vec::with_capacity(3);
    for (n, (label, kind)) in [
        (tr("Minimize window"), Action::Minimize),
        (
            if maximized {
                tr("Restore window")
            } else {
                tr("Maximize window")
            },
            Action::Maximize,
        ),
        (tr("Close window"), Action::Close),
    ]
    .into_iter()
    .enumerate()
    {
        let b = button(a, n);
        let (r, h) = hit(&mut ui, n, b, label);
        let d = press(&mut ui, &r);
        if r.hovered {
            tooltip(ui.ctx, r.id, r.rect, label)
        }
        if r.clicked() {
            action = Some(kind)
        }
        cells.push((b, h, d, kind, r.hovered));
    }
    let lit = over || cells.iter().any(|c| c.4);
    let lit = ui
        .ctx
        .animate_bool(id.with("lit"), lit, Tuning::SNAP)
        .clamp(0., 1.);
    let square = ui
        .ctx
        .animate_bool(id.with("max"), maximized, Tuning::SNAP)
        .clamp(0., 1.);
    surface(&mut ui, bar, 13., lit);
    for (b, h, d, kind, _) in cells {
        let close = kind == Action::Close;
        let back = if close {
            Color::hex(0xff6b7d).fade(0.62)
        } else {
            theme
                .icon_hover_bg
                .unwrap_or_else(|| accent_color().fade(0.26))
        };
        let c = idle.lerp(text_color(), h.max(lit * 0.4));
        let m = b.center();
        ui.painter().fill(
            b.shrink2(vec2(2., 3.)).shrink(1.5 * d),
            Corner::Capsule,
            back.fade((h * (1. + 0.3 * d)).min(1.)),
        );
        sign(&mut ui, kind, m, 4.5 - 0.5 * d, square, 1.4, c);
    }
    action
}
/// The sign on a window button around `m`, `z` to each side. `square` is how far the window is maximized.
fn sign(ui: &mut Ui, kind: Action, m: Vec2, z: f32, square: f32, line: f32, c: Color) {
    let mut p = ui.painter();
    match kind {
        Action::Minimize => p.line(m - vec2(z, 0.), m + vec2(z, 0.), line, c),
        Action::Maximize => {
            // Restoring brings a second window out from behind.
            let z = z + 0.5 * square;
            let k = square * 1.3;
            let front = Rect::from_center_size(m + vec2(-k, k), Vec2::splat((z - k) * 2.));
            p.stroke(front, 2.4 - 0.6 * square, line, c);
            if square > 0.01 {
                let c = c.fade(square);
                let (r, t) = (m.x + z, m.y - z);
                let turn = std::f32::consts::FRAC_PI_2;
                p.line(vec2(m.x - z + 3.4, t), vec2(r - 2.2, t), line, c);
                p.arc(vec2(r - 2.2, t + 2.2), 2.2, line, -turn, turn, c, c);
                p.line(vec2(r, t + 2.2), vec2(r, m.y + z - 3.4), line, c);
            }
        }
        _ => {
            let z = z - 0.4;
            p.line(m - vec2(z, z), m + vec2(z, z), line, c);
            p.line(m + vec2(-z, z), m + vec2(z, -z), line, c);
        }
    }
}
/// The three traffic lights in `block`. Their signs show while the pointer or the keyboard is at them.
fn traffic_lights(ui: &mut Ui, block: Rect, maximized: bool, active: bool, tips: bool) -> Option<Action> {
    let id = Id::new("lights");
    let unit = block.width() / LIGHTS;
    let over = ui.ctx.input.pointer.is_some_and(|p| block.contains(p));
    let square = ui.ctx.animate_bool(id.with("max"), maximized, Tuning::SNAP).clamp(0., 1.);
    let mut action = None;
    let mut cells = Vec::with_capacity(3);
    let mut focused = false;
    for (n, (kind, b)) in places(block).into_iter().enumerate() {
        let label = match kind {
            Action::Minimize => tr("Minimize window"),
            Action::Close => tr("Close window"),
            _ if maximized => tr("Restore window"),
            _ => tr("Maximize window"),
        };
        let (r, _) = hit(ui, ("light", n), b, label);
        let d = press(ui, &r);
        // Neither Windows nor macOS has a hand there.
        if r.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Default;
            if tips {
                tooltip(ui.ctx, r.id, r.rect, label)
            }
        }
        focused |= ui.ctx.shows_focus(r.id);
        if r.clicked() {
            action = Some(kind)
        }
        cells.push((kind, vec2(middle(block, n), b.center().y), d));
    }
    let signs = ui.ctx.animate_bool(id.with("signs"), over || focused, Tuning::SNAP).clamp(0., 1.);
    let dim = if ui.ctx.theme.dark || !css::spotify() { Color::white(0.22) } else { Color::black(0.16) };
    for (kind, m, d) in cells {
        let (face, ink) = match kind {
            Action::Close => (Color::hex(0xff5f57), Color::hex(0x6e0a05)),
            Action::Minimize => (Color::hex(0xfebc2e), Color::hex(0x8a5300)),
            _ => (Color::hex(0x28c840), Color::hex(0x005a0c)),
        };
        // Gray in a window in the back, until one comes to use them.
        let face = if active || over || focused { face.lerp(Color::BLACK, 0.2 * d) } else { dim };
        let r = LIGHT * 0.5 * unit;
        ui.painter().fill(Rect::from_center_size(m, Vec2::splat(2. * r)), Corner::Circular(r), face);
        if signs > 0.01 {
            light_sign(ui, kind, m, unit, square, ink.fade(signs));
        }
    }
    action
}
/// The sign on a light around `m`, `u` points to one of its design. `square` is how far the window is maximized.
fn light_sign(ui: &mut Ui, kind: Action, m: Vec2, u: f32, square: f32, c: Color) {
    let mut p = ui.painter();
    let line = 1.4 * u;
    match kind {
        Action::Minimize => p.line(m - vec2(3.5 * u, 0.), m + vec2(3.5 * u, 0.), line, c),
        // Two corners that point outwards, and inwards on the button that restores.
        Action::Maximize => {
            for way in [-1., 1.] {
                let (outer, inner) = (vec2(3. * way, 3. * way) * u, vec2(0.6 * way, 0.6 * way) * u);
                let (tip, leg) = (outer.lerp(inner, square), 3.8 * u * way * (1. - 2. * square));
                for n in 0..6 {
                    let t = leg * (1. - n as f32 / 6.);
                    p.line(m + tip - vec2(t, 0.), m + tip - vec2(0., t), 0.9 * u, c)
                }
            }
        }
        _ => {
            let z = 2.8 * u;
            p.line(m - vec2(z, z), m + vec2(z, z), line, c);
            p.line(m + vec2(-z, z), m + vec2(z, -z), line, c);
        }
    }
}
/// The window buttons of the Apple Music and the Spotify version, which look like those of Windows 11. They are in one line
/// with the buttons of the page, and whatever that line has free moves the window. `active` is whether the
/// window has the keyboard.
pub fn strip_in_line(ctx: &mut Context, maximized: bool, native: bool, active: bool) -> Option<Action> {
    /// Red below the pointer, as Windows has it.
    const CLOSE: Color = Color::hex(0xc42b1c);
    let (a, id) = (ctx.screen, Id::new("chrome-apple"));
    let line = Line::of(ctx);
    let (place, tall) = (line.buttons, line.all.height());
    let free = ctx.input.pointer.is_some_and(|p| line.part(p) == Part::Caption);
    LINE.set(Some(line));
    // Dialogs of a small window would lie on the buttons otherwise.
    let layer = ctx.layer(id, Order::Toast);
    let mut ui = Ui::new(ctx, layer, id, a);
    let mut action = None;
    if !native {
        // Over what takes the pointer itself nothing moves the window.
        let held = ui.make_id("caption");
        let moves = free || ui.ctx.is_active(held);
        if ui.ctx.get::<bool>(held.with("moves")) != moves {
            ui.ctx.set(held.with("moves"), moves);
            ui.ctx.request_repaint()
        }
        let from = if left() { place.right() } else { a.left() };
        let bar = if moves { rect(from, a.top(), a.width() - place.width(), tall) } else { Rect::default() };
        action = frame(&mut ui, maximized, bar)
    }
    if traffic() {
        return traffic_lights(&mut ui, place, maximized, active, false).or(action);
    }
    let square = ui.ctx.animate_bool(id.with("max"), maximized, Tuning::SNAP).clamp(0., 1.);
    let unit = place.width() / (3. * BUTTON.x);
    let ink = if css::spotify() { text_color() } else { Color::WHITE }.fade(if active { 1. } else { 0.4 });
    let lit = if css::spotify() { text_color() } else { Color::WHITE };
    let largest = if maximized { tr("Restore window") } else { tr("Maximize window") };
    for (n, (label, kind)) in [(tr("Minimize window"), Action::Minimize), (largest, Action::Maximize), (tr("Close window"), Action::Close)].into_iter().enumerate() {
        let wide = place.width() / 3.;
        let b = rect(place.left() + n as f32 * wide, place.top(), wide, place.height());
        let (r, h) = hit(&mut ui, n, b, label);
        let d = press(&mut ui, &r);
        // Windows has no hand there.
        if r.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::Default
        }
        let (back, c) = if kind == Action::Close {
            (CLOSE.fade(h * (1. - 0.1 * d)), ink.lerp(always_white(ui.ctx), h))
        } else {
            (lit.fade(lerp(0.075, 0.045, d) * h), ink.lerp(lit, h))
        };
        ui.painter().fill(b, 0., back);
        sign(&mut ui, kind, b.center(), 5. * unit, square, unit, c);
        if r.clicked() {
            action = Some(kind)
        }
    }
    action
}

/// The page has the place of the window controls to itself, as in the mini player.
pub fn no_controls() {
    #[cfg(windows)]
    {
        *MAXIMIZE.lock().unwrap_or_else(|e| e.into_inner()) = RECT::default();
    }
    LINE.set(None)
}

/// Draws the window controls and carries out what they ask for.
pub fn controls(ctx: &mut Context, w: &Window) {
    let zoom = ctx.pixels_per_point / w.scale_factor() as f32;
    ZOOM.store((zoom * 100.).round() as u32, std::sync::atomic::Ordering::Relaxed);
    #[cfg(target_os = "macos")]
    if !ctx.input.down {
        // Below the title bar the window cannot be dragged anyway, and macOS fills the screen only with
        // one that can be moved. What is dragged keeps what it began with.
        const TITLE_BAR: f32 = 70.;
        let points = ctx.pixels_per_point / w.scale_factor() as f32;
        let above = ctx.input.pointer.is_some_and(|p| p.y * points < TITLE_BAR);
        let free = !above || ctx.pressable_at_pointer().is_none_or(|o| o <= Order::Content);
        title_bar_free(w, free, free);
    }
    if !OWN_FRAME || w.fullscreen().is_some() {
        no_controls();
        return;
    }
    #[cfg(windows)]
    {
        let b = if in_line() { place_of(buttons(ctx, false), Action::Maximize) } else { strip_place(ctx.screen, Action::Maximize) };
        let k = ctx.pixels_per_point;
        let px = |v: f32| (v * k).round() as i32;
        *MAXIMIZE.lock().unwrap_or_else(|e| e.into_inner()) =
            RECT { left: px(b.left()), top: px(b.top()), right: px(b.right()), bottom: px(b.bottom()) };
    }
    let action = if in_line() {
        strip_in_line(ctx, w.is_maximized(), cfg!(windows), w.has_focus())
    } else {
        LINE.set(None);
        strip(ctx, w.is_maximized(), cfg!(windows), w.has_focus())
    };
    let Some(action) = action else {
        return;
    };
    let result = match action {
        Action::Minimize => {
            w.set_minimized(true);
            Ok(())
        }
        Action::Maximize => {
            w.set_maximized(!w.is_maximized());
            Ok(())
        }
        Action::Close => {
            ctx.host_commands
                .push(rust_glass::context::HostCommand::Close);
            Ok(())
        }
        // The compositor keeps the release of a press that moves or resizes.
        Action::Move if ctx.hand_off_press() => w.drag_window(),
        Action::Resize(d) if ctx.hand_off_press() => w.drag_resize_window(d),
        Action::Move | Action::Resize(_) => Ok(()),
        Action::Menu(p) => {
            let p = p * ctx.pixels_per_point;
            w.show_window_menu(rust_glass::winit::dpi::PhysicalPosition::new(p.x, p.y));
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("window: {e}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_glass::{context::Cursor, headless::Headless, input::Event as E};
    use ResizeDirection::*;

    #[test]
    fn zones_cover_edges_corners_caption_and_controls() {
        let size = vec2(800., 600.);
        let at = |x, y| zone(vec2(x, y), size, false);
        for (x, y, d) in [
            (2., 300., West),
            (798., 300., East),
            (400., 3., North),
            (400., 598., South),
            (1., 1., NorthWest),
            // Corners reach along both edges.
            (12., 2., NorthWest),
            (2., 12., NorthWest),
            (799., 1., NorthEast),
            (3., 590., SouthWest),
            (795., 595., SouthEast),
            // Above the controls the edge still resizes.
            (750., 4., North),
        ] {
            assert_eq!(at(x, y), Zone::Edge(d), "{x} {y}");
        }
        assert_eq!(at(400., 20.), Zone::Caption);
        assert_eq!(at(694., 20.), Zone::Caption);
        assert_eq!(at(696., 20.), Zone::Controls);
        assert_eq!(at(785., 20.), Zone::Controls);
        assert_eq!(at(400., 36.), Zone::Client);
        assert_eq!(at(8., 300.), Zone::Client);
    }

    #[test]
    fn a_maximized_window_has_no_edges() {
        let size = vec2(800., 600.);
        assert_eq!(zone(vec2(0., 0.), size, true), Zone::Caption);
        assert_eq!(zone(vec2(799., 0.), size, true), Zone::Controls);
        assert_eq!(zone(vec2(0., 599.), size, true), Zone::Client);
    }

    /// Runs one frame of the strip without a GPU.
    fn frame_at(ctx: &mut Context, time: f64, maximized: bool, ev: &[E]) -> Option<Action> {
        ctx.begin_frame(vec2(800., 600.), 1., time, ev);
        let action = strip(ctx, maximized, false, true);
        if matches!(action, Some(Action::Move | Action::Resize(_))) {
            assert!(ctx.hand_off_press());
        }
        ctx.end_frame();
        action
    }

    #[test]
    fn caption_moves_once_and_leaves_no_press_behind() {
        let mut c = Context::new();
        let at = |x, y| E::PointerMoved(vec2(x, y));
        frame_at(&mut c, 0., false, &[]);
        assert_eq!(frame_at(&mut c, 1., false, &[at(300., 20.), E::PointerDown]), None);
        assert_eq!(frame_at(&mut c, 1.1, false, &[at(302., 20.)]), None);
        assert_eq!(frame_at(&mut c, 1.2, false, &[at(309., 22.)]), Some(Action::Move));
        // No release arrives: the compositor has it.
        assert!(!c.input.down && !c.any_active());
        assert_eq!(frame_at(&mut c, 1.3, false, &[at(330., 25.)]), None);
        frame_at(&mut c, 1.4, false, &[E::PointerLeft]);
        assert!(c.input.pointer.is_none());
        // The next click works as usual.
        frame_at(&mut c, 2., false, &[at(713., 20.)]);
        frame_at(&mut c, 2.1, false, &[E::PointerDown]);
        assert_eq!(frame_at(&mut c, 2.2, false, &[E::PointerUp]), Some(Action::Minimize));
    }

    #[test]
    fn caption_double_click_maximizes_without_a_move() {
        let mut c = Context::new();
        let at = |x, y| E::PointerMoved(vec2(x, y));
        frame_at(&mut c, 0., false, &[]);
        assert_eq!(frame_at(&mut c, 1., false, &[at(300., 20.), E::PointerDown]), None);
        frame_at(&mut c, 1.05, false, &[E::PointerUp]);
        assert_eq!(frame_at(&mut c, 1.2, false, &[E::PointerDown]), Some(Action::Maximize));
        assert_eq!(frame_at(&mut c, 1.25, true, &[at(320., 30.)]), None);
        frame_at(&mut c, 1.3, true, &[E::PointerUp]);
        assert_eq!(
            frame_at(&mut c, 2., true, &[E::SecondaryDown]),
            Some(Action::Menu(vec2(320., 30.)))
        );
    }

    #[test]
    fn edges_resize_on_press_unless_maximized() {
        let mut c = Context::new();
        let press = [E::PointerMoved(vec2(798., 598.)), E::PointerDown];
        frame_at(&mut c, 0., false, &[]);
        frame_at(&mut c, 0.5, false, &press[..1]);
        assert_eq!(c.cursor, Cursor::ResizeNwSe);
        assert_eq!(frame_at(&mut c, 1., false, &press), Some(Action::Resize(SouthEast)));
        assert!(!c.input.down && !c.any_active());
        let mut c = Context::new();
        frame_at(&mut c, 0., true, &[]);
        assert_eq!(frame_at(&mut c, 1., true, &press), None);
        assert_eq!(c.cursor, Cursor::Default);
    }

    #[test]
    fn spotify_line_moves_the_window_where_it_is_free() {
        AS_ELSEWHERE.set(true);
        css::set_skin(Skin::Spotify);
        let mut c = Context::new();
        for time in [0., 1.] {
            c.begin_frame(vec2(800., 600.), 1., time, &[]);
            let layer = c.layer(Id::new("top-bar"), Order::Content);
            let home = rect(300., 8., 48., 48.);
            c.interact(Id::new("home"), home, home, layer, Sense::Click);
            strip_in_line(&mut c, false, false, true);
            c.end_frame();
        }
        let part = |x, y| LINE.with_borrow(|l| l.as_ref().map(|l| l.part(vec2(x, y))));
        for (x, y, want) in [
            (200., 20., Part::Caption),
            (200., 60., Part::Caption),
            (320., 30., Part::Taken),
            (200., 66., Part::Taken),
            (670., 60., Part::Taken),
            (731., 60., Part::Maximize),
            (780., 20., Part::Taken),
        ] {
            assert_eq!(part(x, y), Some(want), "{x} {y}");
        }
        // The big player has its own buttons right below them.
        set_line(34.);
        c.begin_frame(vec2(800., 600.), 1., 2., &[]);
        assert_eq!(buttons(&c, false).height(), 34.);
        c.end_frame();
        set_line(spotify::TOP);
        css::set_skin(Skin::Glass);
        AS_ELSEWHERE.set(false);
    }

    /// One frame of the Apple Music version as it is on Linux: a button and a dialog's shade on the first
    /// line, and a song that has scrolled below it.
    fn apple_frame(ctx: &mut Context, time: f64, ev: &[E]) -> (Option<Action>, bool) {
        AS_ELSEWHERE.set(true);
        ctx.begin_frame(vec2(800., 600.), 1., time, ev);
        let mut on = |name: &str, order, a: Rect| {
            let layer = ctx.layer(Id::new(name), order);
            ctx.interact(Id::new((name, 1)), a, a, layer, Sense::Click).clicked
        };
        on("song", Order::Content, rect(300., 30., 200., 40.));
        let tool = on("tool", Order::Bar, rect(560., 8., 36., 36.));
        let action = strip_in_line(ctx, false, false, true);
        if matches!(action, Some(Action::Move | Action::Resize(_))) {
            assert!(ctx.hand_off_press());
        }
        ctx.end_frame();
        (action, tool)
    }

    #[test]
    fn apple_line_moves_the_window_where_it_is_free() {
        let mut c = Context::new();
        let at = |x, y| E::PointerMoved(vec2(x, y));
        apple_frame(&mut c, 0., &[]);
        let part = |x, y| LINE.with_borrow(|l| l.as_ref().map(|l| l.part(vec2(x, y))));
        for (x, y, want) in [
            (100., 20., Part::Caption),
            // The song is below the line.
            (400., 40., Part::Caption),
            (578., 26., Part::Taken),
            (600., 26., Part::Caption),
            (400., 60., Part::Taken),
            (670., 20., Part::Taken),
            (731., 20., Part::Maximize),
            (780., 20., Part::Taken),
        ] {
            assert_eq!(part(x, y), Some(want), "{x} {y}");
        }
        // A press on the tool is one, over all of its height.
        apple_frame(&mut c, 0.9, &[at(578., 12.)]);
        apple_frame(&mut c, 1., &[]);
        apple_frame(&mut c, 1.1, &[E::PointerDown]);
        assert_eq!(apple_frame(&mut c, 1.2, &[E::PointerUp]), (None, true));
        // Next to it the window moves.
        apple_frame(&mut c, 2., &[at(450., 40.)]);
        apple_frame(&mut c, 2.1, &[]);
        apple_frame(&mut c, 2.2, &[E::PointerDown]);
        assert_eq!(apple_frame(&mut c, 2.3, &[at(460., 40.)]).0, Some(Action::Move));
        for (n, (x, want)) in [(685., Action::Minimize), (731., Action::Maximize), (777., Action::Close)].into_iter().enumerate() {
            let t = 3. + n as f64;
            apple_frame(&mut c, t, &[at(x, 24.)]);
            apple_frame(&mut c, t + 0.1, &[E::PointerDown]);
            assert_eq!(apple_frame(&mut c, t + 0.2, &[E::PointerUp]).0, Some(want));
        }
    }

    #[test]
    fn traffic_lights_work_at_either_end() {
        for (left, order, xs) in [
            (false, [Action::Minimize, Action::Maximize, Action::Close], [738., 758., 778.]),
            (true, [Action::Close, Action::Minimize, Action::Maximize], [22., 42., 62.]),
        ] {
            set_style(true, left);
            let mut c = Context::new();
            frame_at(&mut c, 0., false, &[]);
            for (n, (x, want)) in xs.into_iter().zip(order).enumerate() {
                let t = 1. + n as f64;
                frame_at(&mut c, t, false, &[E::PointerMoved(vec2(x, 20.))]);
                frame_at(&mut c, t + 0.1, false, &[E::PointerDown]);
                assert_eq!(frame_at(&mut c, t + 0.2, false, &[E::PointerUp]), Some(want), "left {left}");
            }
            // The rest of the strip moves the window, at the other end too.
            let (lights, free) = if left { (40., 780.) } else { (780., 40.) };
            assert_eq!(zone(vec2(lights, 20.), vec2(800., 600.), false), Zone::Controls);
            assert_eq!(zone(vec2(free, 20.), vec2(800., 600.), false), Zone::Caption);
        }
        set_style(false, false);
    }

    #[test]
    fn traffic_lights_in_the_line_reach_the_corner() {
        AS_ELSEWHERE.set(true);
        css::set_skin(Skin::Spotify);
        for (left, corner, maximize, beside) in [(false, 799., 758., 722.), (true, 1., 62., 78.)] {
            set_style(true, left);
            let mut c = Context::new();
            for time in [0., 1.] {
                c.begin_frame(vec2(800., 600.), 1., time, &[]);
                strip_in_line(&mut c, false, false, true);
                c.end_frame();
            }
            let part = |x, y| LINE.with_borrow(|l| l.as_ref().map(|l| l.part(vec2(x, y))));
            assert_eq!(part(corner, 1.), Some(Part::Taken));
            assert_eq!(part(maximize, 30.), Some(Part::Maximize));
            assert_eq!(part(beside, 30.), Some(Part::Caption));
            let taken = if left { (LIGHTS, 0.) } else { (0., LIGHTS) };
            assert_eq!((taken_left(&c, false), taken_right(&c, false)), taken);
        }
        set_style(false, false);
        css::set_skin(Skin::Glass);
        AS_ELSEWHERE.set(false);
    }

    #[test]
    fn a_widget_over_the_strip_wins() {
        let mut c = Context::new();
        for (t, ev) in [
            (0., vec![]),
            (1., vec![E::PointerMoved(vec2(300., 20.)), E::PointerDown]),
            (1.1, vec![E::PointerMoved(vec2(320., 20.))]),
        ] {
            c.begin_frame(vec2(800., 600.), 1., t, &ev);
            assert_eq!(strip(&mut c, false, false, true), None);
            let layer = c.layer(Id::new("menu"), Order::Popup);
            let r = rect(200., 10., 200., 200.);
            c.interact(Id::new("menu-item"), r, r, layer, Sense::Click);
            c.end_frame();
        }
        assert!(c.is_active(Id::new("menu-item")));
    }

    /// Only fails where a taskbar or a dock takes room from the work area.
    #[cfg(windows)]
    #[test]
    #[ignore = "opens a temporary full screen Windows window, needs a run of its own"]
    fn full_screen_covers_the_monitor_from_a_maximized_window() {
        use rust_glass::winit::{
            event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows,
        };
        let event_loop = EventLoop::builder().with_any_thread(true).build().unwrap();
        let attrs = Window::default_attributes()
            .with_title("Rustify full screen test")
            .with_decorations(false);
        #[allow(deprecated)]
        let w = event_loop.create_window(attrs).unwrap();
        native_frame(&w, true);
        for maximized in [false, true] {
            w.set_maximized(maximized);
            let before = w.inner_size();
            native_frame(&w, false);
            w.set_fullscreen(Some(Fullscreen::Borderless(None)));
            assert_eq!(w.inner_size(), w.current_monitor().unwrap().size(), "maximized: {maximized}");
            native_frame(&w, true);
            w.set_fullscreen(None);
            assert_eq!((w.inner_size(), w.is_maximized()), (before, maximized));
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "opens a temporary Windows window, needs a run of its own"]
    fn a_window_started_minimized_can_be_restored_maximized_and_hidden() {
        use rust_glass::winit::{
            event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows,
        };
        use windows::Win32::UI::WindowsAndMessaging::{
            GetForegroundWindow, IsIconic, IsWindowVisible, SendMessageW, SC_RESTORE, WM_SYSCOMMAND,
        };
        let event_loop = EventLoop::builder().with_any_thread(true).build().unwrap();
        let attrs = Window::default_attributes()
            .with_title("Rustify start test")
            .with_visible(false)
            .with_decorations(false);
        #[allow(deprecated)]
        let w = event_loop.create_window(attrs).unwrap();
        native_frame(&w, true);
        let RawWindowHandle::Win32(raw) = w.window_handle().unwrap().as_raw() else { unreachable!() };
        let hwnd = HWND(raw.hwnd.get() as _);
        let state = || unsafe { (IsWindowVisible(hwnd).as_bool(), IsIconic(hwnd).as_bool(), IsZoomed(hwnd).as_bool()) };

        show_minimized(&w);
        assert_eq!(state(), (true, true, false));
        assert_ne!(unsafe { GetForegroundWindow() }, hwnd, "it does not take the focus");
        // As a click on the taskbar does.
        unsafe { SendMessageW(hwnd, WM_SYSCOMMAND, Some(WPARAM(SC_RESTORE as usize)), None) };
        assert_eq!(state(), (true, false, false));
        w.set_maximized(true);
        assert_eq!(state(), (true, false, true));
        w.set_visible(false);
        assert!(!state().0, "closed to the tray");
        w.set_visible(true);
        assert_eq!(state(), (true, false, true));
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "opens a temporary Windows window, needs a run of its own"]
    fn windows_knows_the_maximize_button() {
        use rust_glass::winit::{
            event_loop::EventLoop, platform::windows::EventLoopBuilderExtWindows,
        };
        use windows::Win32::Graphics::Gdi::ClientToScreen;
        let event_loop = EventLoop::builder().with_any_thread(true).build().unwrap();
        #[allow(deprecated)]
        let w = event_loop
            .create_window(Window::default_attributes().with_title("Rustify button test").with_decorations(false))
            .unwrap();
        native_frame(&w, true);
        let RawWindowHandle::Win32(raw) = w.window_handle().unwrap().as_raw() else { unreachable!() };
        let hwnd = HWND(raw.hwnd.get() as _);
        let mut ctx = Context::new();
        for (skin, maximized) in [(Skin::Glass, false), (Skin::Glass, true), (Skin::Apple, true), (Skin::Apple, false), (Skin::Spotify, false), (Skin::Spotify, true)] {
            css::set_skin(skin);
            w.set_maximized(maximized);
            let (size, scale) = (w.inner_size(), w.scale_factor() as f32);
            ctx.begin_frame(vec2(size.width as f32 / scale, size.height as f32 / scale), scale, 0., &[]);
            controls(&mut ctx, &w);
            ctx.end_frame();
            let hit = |n: usize| unsafe {
                let kind = [Action::Minimize, Action::Maximize, Action::Close][n];
                let c = if in_line() { place_of(buttons(&ctx, false), kind) } else { strip_place(ctx.screen, kind) }.center() * scale;
                let mut p = POINT { x: c.x as i32, y: c.y as i32 };
                assert!(ClientToScreen(hwnd, &mut p).as_bool());
                let at = LPARAM((p.y << 16 | p.x & 0xffff) as isize);
                SendMessageW(hwnd, WM_NCHITTEST, None, Some(at)).0 as u32
            };
            assert_eq!([hit(0), hit(1), hit(2)], [HTCLIENT, HTMAXBUTTON, HTCLIENT], "{skin:?}, maximized: {maximized}");
            no_controls();
            assert_eq!(hit(1), HTCLIENT);
        }
        css::set_skin(Skin::Glass);
    }

    struct Demo(ImageId, bool);
    impl App for Demo {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            background(ctx, self.0, 0x8056fa);
            strip(ctx, self.1, false, true);
        }
    }

    #[test]
    #[ignore = "renders the window controls on a GPU"]
    fn control_shots() {
        let Some(dir) = std::env::var_os("RUSTIFY_SETUP_SHOTS").map(PathBuf::from) else {
            return;
        };
        let mut host = Headless::new(1520, 240, 2.).unwrap();
        host.ctx.theme.dark = true;
        host.ctx.theme.focus_ring = false;
        let mut app = Demo(glow(&mut host.ctx), false);
        let mut shot = |maximized: bool, at: Option<Vec2>, down: bool, name: &str| {
            app.1 = maximized;
            host.step(&mut app, 0.02, &[E::PointerUp, at.map_or(E::PointerLeft, E::PointerMoved)]);
            host.settle(&mut app, 1.);
            if down {
                host.step(&mut app, 0.02, &[E::PointerDown]);
                host.settle(&mut app, 0.5);
            }
            let img = image::RgbaImage::from_raw(1520, 240, host.pixels()).unwrap();
            if name == "normal" {
                img.save(dir.join("strip.png")).unwrap();
            }
            image::imageops::crop_imm(&img, 1220, 0, 300, 150)
                .to_image()
                .save(dir.join(format!("{name}.png")))
                .unwrap();
        };
        shot(false, None, false, "normal");
        shot(true, None, false, "maximized");
        shot(false, Some(vec2(674., 21.)), false, "hover-minimize");
        shot(false, Some(vec2(704., 21.)), false, "hover-maximize");
        shot(true, Some(vec2(704., 21.)), false, "hover-restore");
        shot(false, Some(vec2(734., 21.)), false, "hover-close");
        shot(false, Some(vec2(734., 21.)), true, "press-close");
    }
}
