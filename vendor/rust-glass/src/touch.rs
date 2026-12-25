//! Finger scrolling: tells a tap from a drag, locks a drag to one scroll area
//! and axis, and keeps the area moving after a flick. The
//! [`Context`](crate::Context) finds the areas.

use std::collections::VecDeque;

use crate::context::Id;
use crate::geometry::Vec2;

/// How far a finger moves, in points, before a press becomes a drag.
pub(crate) const SLOP: f32 = 8.0;
/// The speed of a flick is measured over this many seconds before the lift.
const WINDOW: f64 = 0.1;
/// Share of its speed a flick loses per second, as an exponent.
const FRICTION: f32 = 2.5;
/// A flick slower than this, in points per second, does not start.
const START: f32 = 80.0;
/// A fling slower than this stops.
const STOP: f32 = 20.0;
const MAX_SPEED: f32 = 8000.0;

/// An area moving on its own after a flick.
#[derive(Clone, Copy)]
pub(crate) struct Fling {
    pub area: Id,
    pub axis: usize,
    speed: f32,
}

impl Fling {
    /// Returns how far it moves in `dt` seconds, and slows down.
    pub fn step(&mut self, dt: f32) -> f32 {
        let d = self.speed * dt;
        self.speed *= (-dt * FRICTION).exp();
        d
    }
    pub fn moving(&self) -> bool {
        self.speed.abs() >= STOP
    }
}

#[derive(Default)]
pub(crate) struct Touch {
    /// The finger is down and has not moved far enough to tell a tap from a drag.
    pub undecided: bool,
    /// The area and axis the finger scrolls.
    pub pan: Option<(Id, usize)>,
    pub fling: Option<Fling>,
    /// Recent finger positions along the axis, with their time.
    samples: VecDeque<(f64, f32)>,
}

impl Touch {
    /// A new press, or a cancelled one: nothing of the last gesture goes on.
    pub fn reset(&mut self) {
        self.undecided = false;
        self.pan = None;
        self.fling = None;
        self.samples.clear();
    }

    /// Records where the finger is along the scrolled axis.
    pub fn sample(&mut self, time: f64, at: f32) {
        self.samples.push_back((time, at));
        while self.samples.front().is_some_and(|s| time - s.0 > WINDOW) {
            self.samples.pop_front();
        }
    }

    /// The finger lifted while scrolling: fling the area if it was still moving.
    pub fn lift(&mut self) {
        let pan = self.pan.take();
        let (Some((area, axis)), Some(&(t0, a)), Some(&(t1, b))) =
            (pan, self.samples.front(), self.samples.back())
        else {
            return;
        };
        let dt = (t1 - t0) as f32;
        if dt > 0.004 {
            let speed = ((b - a) / dt).clamp(-MAX_SPEED, MAX_SPEED);
            self.fling = (speed.abs() >= START).then_some(Fling { area, axis, speed });
        }
    }
}

/// The part of `v` along `axis`, 0 for x and 1 for y.
pub(crate) fn along(v: Vec2, axis: usize) -> f32 {
    if axis == 0 { v.x } else { v.y }
}

#[cfg(test)]
mod tests {
    use crate::headless::Headless;
    use crate::input::{Event, TouchPhase};
    use crate::prelude::*;
    use crate::widgets::scroll::scroll_offset;

    /// A page of 40 buttons, with a shelf and a slider at the top.
    #[derive(Default)]
    struct Page {
        value: f32,
        clicks: u32,
        pressed_rows: u32,
        page: f32,
        row: Rect,
        shelf_at: Rect,
        slider: Rect,
        short: bool,
    }

    impl App for Page {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            region(ctx, "page", rect(0.0, 0.0, 300.0, 400.0), |ui| {
                ScrollArea::new().show(ui, |ui| {
                    ScrollArea::horizontal().id("shelf").height(60.0).show(ui, |ui| {
                        for i in 0..12 {
                            let r = ui.button(&format!("Album {i}"));
                            if i == 0 {
                                self.shelf_at = r.rect;
                            }
                            self.clicks += r.clicked() as u32;
                        }
                    });
                    self.slider = ui.add(Slider::new(&mut self.value, 0.0..=1.0).width(200.0)).rect;
                    // A row that selects on press with a mouse.
                    let r = ui.allocate_response(vec2(260.0, 40.0), Sense::Press);
                    self.pressed_rows += r.clicked as u32;
                    for i in 0..if self.short { 2 } else { 40 } {
                        let r = ui.button(&format!("Row {i}"));
                        if i == 1 {
                            self.row = r.rect;
                        }
                        self.clicks += r.clicked() as u32;
                    }
                });
                self.page = scroll_offset(ui, "scroll").y;
            });
        }
    }

    struct Finger {
        host: Headless,
        page: Page,
    }

    impl Finger {
        fn new() -> Self {
            let mut f = Self { host: Headless::new(300, 400, 1.0).unwrap(), page: Page::default() };
            f.host.settle(&mut f.page, 1.0);
            f
        }
        fn touch(&mut self, finger: u64, phase: TouchPhase, pos: Vec2) {
            self.host.step(&mut self.page, 1.0 / 60.0, &[Event::Touch { finger, phase, pos }]);
        }
        fn tap(&mut self, at: Vec2) {
            self.touch(0, TouchPhase::Started, at);
            self.touch(0, TouchPhase::Ended, at);
            self.wait(3);
        }
        /// Puts a finger down at `from` and moves it by `by`, without lifting.
        fn drag(&mut self, from: Vec2, by: Vec2, steps: u32) {
            self.touch(0, TouchPhase::Started, from);
            for i in 1..=steps {
                self.touch(0, TouchPhase::Moved, from + by * (i as f32 / steps as f32));
            }
        }
        fn wait(&mut self, frames: u32) {
            for _ in 0..frames {
                self.host.step(&mut self.page, 1.0 / 60.0, &[]);
            }
        }
        /// How far left the first album has gone. Only its change means something.
        fn shelf_offset(&self) -> f32 {
            -self.page.shelf_at.min.x
        }
    }

    #[test]
    fn a_tap_clicks_and_leaves_no_hover() {
        let mut f = Finger::new();
        f.tap(f.page.row.center());
        assert_eq!(f.page.clicks, 1);
        assert_eq!(f.page.page, 0.0);
        assert!(f.host.ctx.input.pointer.is_none() && !f.host.ctx.input.down);
        assert!(f.host.ctx.hovered.is_none(), "nothing stays hovered after the lift");
        // Held for a while, and with the jitter of a finger.
        let at = f.page.row.center();
        f.drag(at, vec2(3.0, 4.0), 5);
        f.touch(0, TouchPhase::Ended, at + vec2(3.0, 4.0));
        f.wait(3);
        assert_eq!(f.page.clicks, 2);
    }

    #[test]
    fn a_drag_scrolls_without_clicking() {
        let mut f = Finger::new();
        let at = f.page.row.center();
        f.drag(at, vec2(0.0, -100.0), 10);
        // The content follows the finger, less the distance that told a drag from a tap.
        assert!((f.page.page - 92.0).abs() < 0.5, "{}", f.page.page);
        // Back on the button it started on: still no click.
        for y in [-60.0, -20.0, 0.0] {
            f.touch(0, TouchPhase::Moved, at + vec2(0.0, y));
        }
        f.wait(10);
        f.touch(0, TouchPhase::Ended, at);
        f.wait(3);
        assert_eq!(f.page.clicks, 0);
    }

    #[test]
    fn a_flick_flings_and_settles_and_a_tap_stops_it() {
        let mut f = Finger::new();
        let at = vec2(150.0, 350.0);
        f.drag(at, vec2(0.0, -100.0), 5);
        f.touch(0, TouchPhase::Ended, at + vec2(0.0, -100.0));
        let lifted = f.page.page;
        f.wait(10);
        assert!(f.page.page > lifted + 50.0, "{lifted} {}", f.page.page);
        // A finger on the moving list stops it and clicks nothing.
        f.tap(vec2(f.page.row.center().x, 300.0));
        let stopped = f.page.page;
        f.wait(30);
        assert!((f.page.page - stopped).abs() < 2.0, "{stopped} {}", f.page.page);
        assert_eq!(f.page.clicks, 0);

        f.drag(at, vec2(0.0, -100.0), 5);
        f.touch(0, TouchPhase::Ended, at + vec2(0.0, -100.0));
        f.host.settle(&mut f.page, 10.0);
        let end = f.page.page;
        f.wait(30);
        assert_eq!(f.page.page, end);
        assert!(!f.host.ctx.wants_repaint(), "a fling that is over asks for no frames");
    }

    #[test]
    fn a_finger_that_rested_does_not_fling() {
        let mut f = Finger::new();
        let at = vec2(150.0, 350.0);
        f.drag(at, vec2(0.0, -100.0), 5);
        f.wait(12);
        let held = f.page.page;
        f.touch(0, TouchPhase::Ended, at + vec2(0.0, -100.0));
        f.wait(20);
        assert!((f.page.page - held).abs() < 0.5);
    }

    #[test]
    fn a_shelf_locks_to_its_axis() {
        let mut f = Finger::new();
        let at = f.page.shelf_at.center();
        let start = f.shelf_offset();
        // Mostly sideways: the shelf moves, the page does not.
        f.drag(at, vec2(-100.0, -30.0), 10);
        assert!(f.shelf_offset() - start > 80.0);
        assert_eq!(f.page.page, 0.0);
        // The lock holds when the finger turns.
        f.touch(0, TouchPhase::Moved, at + vec2(-100.0, -200.0));
        assert_eq!(f.page.page, 0.0);
        f.touch(0, TouchPhase::Cancelled, at);
        f.wait(3);
        // Mostly up, starting on the shelf: the page moves, the shelf does not.
        let at = f.page.shelf_at.center();
        let at = vec2(150.0, at.y);
        let before = f.shelf_offset();
        f.drag(at, vec2(-20.0, -40.0), 10);
        assert!(f.page.page > 25.0);
        assert!((f.shelf_offset() - before).abs() < 0.5);
        assert_eq!(f.page.clicks, 0);
    }

    #[test]
    fn a_slider_keeps_the_finger() {
        let mut f = Finger::new();
        let from = vec2(f.page.slider.min.x + 20.0, f.page.slider.center().y);
        f.drag(from, vec2(120.0, -80.0), 10);
        assert!(f.page.value > 0.6, "{}", f.page.value);
        assert_eq!(f.page.page, 0.0);
    }

    #[test]
    fn a_cancelled_touch_does_not_click() {
        let mut f = Finger::new();
        let at = f.page.row.center();
        f.touch(0, TouchPhase::Started, at);
        f.wait(2);
        f.touch(0, TouchPhase::Cancelled, at);
        f.wait(3);
        assert_eq!(f.page.clicks, 0);
        assert!(!f.host.ctx.any_active() && f.host.ctx.input.pointer.is_none());
        // Nor does a window that goes away under the finger.
        f.touch(0, TouchPhase::Started, at);
        f.host.step(&mut f.page, 1.0 / 60.0, &[Event::Focus(false), Event::PointerLeft]);
        f.wait(3);
        assert_eq!(f.page.clicks, 0);
    }

    #[test]
    fn other_fingers_are_ignored() {
        let mut f = Finger::new();
        let at = f.page.row.center();
        f.touch(3, TouchPhase::Started, at);
        f.touch(4, TouchPhase::Started, vec2(150.0, 350.0));
        f.touch(4, TouchPhase::Moved, vec2(150.0, 100.0));
        f.touch(4, TouchPhase::Ended, vec2(150.0, 100.0));
        assert_eq!(f.page.page, 0.0);
        f.touch(3, TouchPhase::Ended, at);
        f.wait(3);
        assert_eq!(f.page.clicks, 1);
    }

    #[test]
    fn a_row_that_selects_on_press_waits_for_the_finger_to_lift() {
        let mut f = Finger::new();
        // The row under the slider.
        let at = vec2(100.0, f.page.slider.max.y + f.host.ctx.theme.spacing + 20.0);
        f.touch(0, TouchPhase::Started, at);
        assert_eq!(f.page.pressed_rows, 0);
        f.touch(0, TouchPhase::Ended, at);
        f.wait(3);
        assert_eq!(f.page.pressed_rows, 1);
        f.drag(at, vec2(0.0, -80.0), 8);
        f.touch(0, TouchPhase::Ended, at + vec2(0.0, -80.0));
        assert_eq!(f.page.pressed_rows, 1);
        // A mouse still selects as the button goes down.
        let mut f = Finger::new();
        for e in [Event::PointerMoved(at), Event::PointerDown] {
            f.host.step(&mut f.page, 1.0 / 60.0, &[e]);
        }
        assert_eq!(f.page.pressed_rows, 1);
    }

    #[test]
    fn a_page_with_nothing_to_scroll_keeps_the_press() {
        let mut f = Finger::new();
        f.page.short = true;
        f.host.settle(&mut f.page, 1.0);
        let at = f.page.row.center();
        let r = f.page.row;
        f.drag(vec2(r.min.x + 4.0, at.y), vec2(20.0, 0.0), 4);
        f.touch(0, TouchPhase::Ended, vec2(r.min.x + 24.0, at.y));
        f.wait(3);
        assert_eq!(f.page.clicks, 1);
    }
}
