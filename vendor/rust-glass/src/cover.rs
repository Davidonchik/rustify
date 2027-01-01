//! Tells whether other windows hide all of the window. macOS gives a hidden window nothing to draw on and
//! Wayland asks it for no frames, but Windows takes every frame and never says that nobody sees it.

use std::time::{Duration, Instant};

/// How soon a covered window is looked at again. Nothing tells when it comes back into view.
pub(crate) const SOON: Duration = Duration::from_millis(100);
/// The same for a window that is seen.
const LATER: Duration = Duration::from_millis(250);

/// Remembers for a moment whether the window is covered.
#[derive(Default)]
pub(crate) struct Cover {
    covered: bool,
    again: Option<Instant>,
}

impl Cover {
    /// `look` is only asked now and then.
    pub(crate) fn covered(&mut self, now: Instant, look: impl FnOnce() -> bool) -> bool {
        if self.again.is_none_or(|at| now >= at) {
            self.covered = look();
            self.again = Some(now + if self.covered { SOON } else { LATER });
        }
        self.covered
    }
    /// Something happened to the window, so a covered one may be seen again.
    pub(crate) fn stir(&mut self) {
        if self.covered {
            self.again = None
        }
    }
}

/// Whether other windows hide all of `window`.
#[cfg(windows)]
pub(crate) fn look(window: &winit::window::Window) -> bool {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match window.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Win32(w)) => screen::covered(w.hwnd.get()),
        _ => false,
    }
}
/// macOS and Wayland hold back the frames of such a window themselves, and X11 does not say.
#[cfg(not(windows))]
pub(crate) fn look(_: &winit::window::Window) -> bool {
    false
}

/// What the windows above leave to see. It asks nothing of the system, so the tests run everywhere.
#[cfg(any(windows, test))]
mod stack {
    /// Left, top, right and bottom in pixels of the screen.
    pub type Area = [i32; 4];

    pub const WS_POPUP: u32 = 0x8000_0000;
    pub const WS_CAPTION: u32 = 0xc0_0000;
    pub const WS_EX_TRANSPARENT: u32 = 0x20;
    pub const WS_EX_TOOLWINDOW: u32 = 0x80;
    pub const WS_EX_LAYERED: u32 = 0x8_0000;
    pub const WS_EX_NOACTIVATE: u32 = 0x800_0000;

    /// A window that lies above.
    #[derive(Clone, Copy, Default)]
    pub struct Above {
        pub area: Area,
        pub style: u32,
        pub extended: u32,
        /// There, but not shown, as on another virtual desktop.
        pub cloaked: bool,
        /// It has an outline of its own.
        pub shaped: bool,
        pub in_front: bool,
    }

    impl Above {
        /// Whether nothing shines through it. A wrong yes slows down a picture that is seen, and a wrong no only
        /// draws it for nobody, so everything unusual is a no.
        fn hides(&self) -> bool {
            const CLEAR: u32 = WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE;
            // Panels such as the one for emoji come with a clear window as large as the screen. A game without a
            // frame is made the same way, but it has the focus.
            let panel = self.style & (WS_POPUP | WS_CAPTION) == WS_POPUP && !self.in_front;
            !(self.cloaked || self.shaped || panel) && self.extended & CLEAR == 0
        }
    }

    /// Takes `hole` away from the rectangles in `rest`.
    fn cut(rest: &mut Vec<Area>, hole: Area) {
        let mut left = Vec::new();
        for a in rest.drain(..) {
            let (x0, y0) = (a[0].max(hole[0]), a[1].max(hole[1]));
            let (x1, y1) = (a[2].min(hole[2]), a[3].min(hole[3]));
            if x0 >= x1 || y0 >= y1 {
                left.push(a);
                continue;
            }
            // Above it, below it, and at its sides.
            let around = [[a[0], a[1], a[2], y0], [a[0], y1, a[2], a[3]], [a[0], y0, x0, y1], [x1, y0, a[2], y1]];
            left.extend(around.into_iter().filter(|r| r[0] < r[2] && r[1] < r[3]))
        }
        *rest = left
    }

    /// Whether the windows above leave nothing to see of `window`.
    pub fn hidden(window: Area, above: impl IntoIterator<Item = Above>) -> bool {
        let mut rest = vec![window];
        above.into_iter().filter(Above::hides).any(|w| {
            cut(&mut rest, w.area);
            rest.is_empty()
        })
    }
}

#[cfg(windows)]
mod screen {
    use super::stack::{Above, Area, hidden};

    const GWL_STYLE: i32 = -16;
    const GWL_EXSTYLE: i32 = -20;
    const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
    const DWMWA_CLOAKED: u32 = 14;
    /// Where all screens together begin, and how large they are.
    const SM_VIRTUALSCREEN: [i32; 4] = [76, 77, 78, 79];

    #[link(name = "user32")]
    unsafe extern "system" {
        safe fn GetForegroundWindow() -> isize;
        safe fn GetSystemMetrics(index: i32) -> i32;
        safe fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
        safe fn IsWindowVisible(hwnd: isize) -> i32;
        fn GetWindowRgnBox(hwnd: isize, area: *mut Area) -> i32;
        fn EnumWindows(each: unsafe extern "system" fn(isize, isize) -> i32, look: isize) -> i32;
    }
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmGetWindowAttribute(hwnd: isize, attribute: u32, value: *mut i32, size: u32) -> i32;
    }

    struct Look {
        own: isize,
        front: isize,
        above: Vec<Above>,
        found: bool,
    }

    /// An attribute that consists of `N` numbers.
    fn attribute<const N: usize>(hwnd: isize, which: u32) -> Option<[i32; N]> {
        let mut value = [0; N];
        // SAFETY: the size is the one of the buffer. A handle that is gone only gives an error.
        let result = unsafe { DwmGetWindowAttribute(hwnd, which, value.as_mut_ptr(), size_of_val(&value) as u32) };
        (result == 0).then_some(value)
    }
    fn cloaked(hwnd: isize) -> bool {
        attribute::<1>(hwnd, DWMWA_CLOAKED).is_some_and(|[why]| why != 0)
    }

    /// Windows come from the top down.
    unsafe extern "system" fn each(hwnd: isize, look: isize) -> i32 {
        // SAFETY: it is the `Look` of `covered`, which waits until the last window.
        let look = unsafe { &mut *(look as *mut Look) };
        if hwnd == look.own {
            look.found = true;
            return 0;
        }
        // Without the shadow and the clear edges that `GetWindowRect` counts as part of a window.
        if IsWindowVisible(hwnd) != 0
            && let Some(area) = attribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS)
        {
            look.above.push(Above {
                area,
                style: GetWindowLongW(hwnd, GWL_STYLE) as u32,
                extended: GetWindowLongW(hwnd, GWL_EXSTYLE) as u32,
                cloaked: cloaked(hwnd),
                // SAFETY: the buffer is a RECT. Without an outline of its own the result is 0.
                shaped: unsafe { GetWindowRgnBox(hwnd, &mut Area::default()) } != 0,
                in_front: hwnd == look.front,
            })
        }
        1
    }

    pub(super) fn covered(own: isize) -> bool {
        let front = GetForegroundWindow();
        if own == front {
            return false;
        }
        // On another virtual desktop.
        if cloaked(own) {
            return true;
        }
        let Some([x0, y0, x1, y1]) = attribute(own, DWMWA_EXTENDED_FRAME_BOUNDS) else { return false };
        let [x, y, w, h] = SM_VIRTUALSCREEN.map(|i| GetSystemMetrics(i));
        let mut look = Look { own, front, above: Vec::new(), found: false };
        // SAFETY: the callback runs before this returns, and only it uses `look` until then.
        unsafe { EnumWindows(each, &raw mut look as isize) };
        look.found && hidden([x0.max(x), y0.max(y), x1.min(x + w), y1.min(y + h)], look.above)
    }
}

#[cfg(test)]
mod tests {
    use super::{stack::*, *};

    const WINDOW: Area = [100, 100, 900, 700];

    fn plain(area: Area) -> Above {
        Above { area, ..Default::default() }
    }

    #[test]
    fn a_window_is_covered_when_nothing_of_it_is_left() {
        let covered = |above: &[Area]| hidden(WINDOW, above.iter().map(|a| plain(*a)));
        assert!(!covered(&[]));
        assert!(covered(&[WINDOW]));
        assert!(covered(&[[0, 0, 1920, 1152]]), "as below a browser that fills the screen");
        assert!(!covered(&[[0, 0, 1920, 699]]), "a line at the bottom is still seen");
        assert!(!covered(&[[101, 0, 1920, 1152]]), "and so is one at the left");
        // Two halves of the screen, in any order and with or without an overlap.
        assert!(covered(&[[0, 0, 500, 1152], [500, 0, 1920, 1152]]));
        assert!(covered(&[[480, 0, 1920, 1152], [0, 0, 520, 1152]]));
        assert!(!covered(&[[0, 0, 500, 1152], [501, 0, 1920, 1152]]), "a gap between them");
        // A hole in the middle that only the last one fills.
        let ring = [[0, 0, 1920, 300], [0, 500, 1920, 1152], [0, 0, 400, 1152], [600, 0, 1920, 1152]];
        assert!(!covered(&ring));
        assert!(covered(&[&ring[..], &[[400, 300, 600, 500]]].concat()));
        assert!(!covered(&[[2000, 0, 3920, 1080]]), "a window on another screen");
    }

    #[test]
    fn only_a_window_that_nothing_shines_through_covers_another() {
        let all = plain([0, 0, 1920, 1200]);
        let covers = |w: Above| hidden(WINDOW, [w]);
        assert!(covers(all));
        // Overlays of games and drivers, floating tools, and windows with a faded or an own outline.
        for extended in [WS_EX_TRANSPARENT, WS_EX_TOOLWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE] {
            assert!(!covers(Above { extended, ..all }), "{extended:#x}");
        }
        assert!(!covers(Above { shaped: true, ..all }));
        assert!(!covers(Above { cloaked: true, ..all }), "it is on another virtual desktop");
        // The emoji panel has a clear window as large as the screen. A game without a frame is in front.
        assert!(!covers(Above { style: WS_POPUP, ..all }));
        assert!(covers(Above { style: WS_POPUP, in_front: true, ..all }));
        // Steam and everything made with Qt.
        assert!(covers(Above { style: WS_POPUP | WS_CAPTION, ..all }));
        // What shines through does not take away what is below it.
        assert!(hidden(WINDOW, [Above { extended: WS_EX_LAYERED, ..all }, all]));
    }

    #[test]
    fn a_covered_window_is_looked_at_often_and_at_once_when_something_happens() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut cover = Cover::default();
        assert!(!cover.covered(at(0), || false));
        // It costs little, but not so little that every frame could ask.
        assert!(!cover.covered(at(100), || panic!("asked again too soon")));
        assert!(cover.covered(at(300), || true));
        assert!(cover.covered(at(350), || panic!("asked again too soon")));
        assert!(!cover.covered(at(400), || false), "seen again a moment later");
        assert!(cover.covered(at(700), || true));
        cover.stir();
        assert!(!cover.covered(at(701), || false), "the window got the focus");
        // A pointer that moves over a window in view sends an event for each step.
        cover.stir();
        assert!(!cover.covered(at(702), || panic!("asked again too soon")));
    }
}
