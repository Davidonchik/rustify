//! Scroll areas: vertical, horizontal, both, and long lists that lay out
//! only the visible rows.

use std::ops::Range;

use crate::animation::{POINTS, Spring, Tuning};
use crate::color::Color;
use crate::context::{Id, Sense};
use crate::geometry::{Rect, Vec2, vec2};
use crate::material::Corner;
use crate::paint::Feather;
use crate::ui::Ui;

/// Scrolling with smooth wheel steps, elastic trackpad gestures and overlay scroll bars.
/// Vertical by default; [`Self::horizontal`] lays the content out in a row
/// and [`Self::both`] scrolls on two axes. `fade` dissolves content at the
/// edges, which keeps floating glass legible without a solid bar behind it.
///
/// Long lists draw only what is visible with [`Self::show_rows`].
pub struct ScrollArea {
    height: Option<f32>,
    width: Option<f32>,
    x: bool,
    y: bool,
    content_width: Option<f32>,
    fade: Feather,
    inset_top: f32,
    inset_bottom: f32,
    bar_inset: f32,
    bars: bool,
    follow: Option<(f32, bool)>,
    speed: f32,
    id: &'static str,
}

/// How fast content pulled past an end returns, as the rate of its decay per
/// second.
const RETURN: f32 = 47.0;

#[derive(Clone, Copy, Default)]
struct Axis {
    offset: Spring,
    target: f32,
    content: f32,
    grab: f32,
}

#[derive(Clone, Copy, Default)]
struct State {
    axes: [Axis; 2],
    bar: Spring,
    last_move: f64,
    last_pointer: Option<Vec2>,
    view_height: f32,
    /// The offset was set for a layout that is yet to be measured.
    restored: bool,
}

impl Default for ScrollArea {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollArea {
    /// Vertical scrolling.
    pub fn new() -> Self {
        Self {
            height: None,
            width: None,
            x: false,
            y: true,
            content_width: None,
            fade: Feather::default(),
            inset_top: 0.0,
            inset_bottom: 0.0,
            bar_inset: 0.0,
            bars: true,
            follow: None,
            speed: 1.0,
            id: "scroll",
        }
    }
    /// Horizontal scrolling. Children are placed side by side and centered
    /// on the height of the area. Vertical wheel movement passes to the area
    /// around it; shift with the wheel or a sideways swipe scrolls this one.
    pub fn horizontal() -> Self {
        Self { x: true, y: false, ..Self::new() }
    }
    /// Scrolling on both axes, for content larger than the view both ways.
    /// Children are stacked vertically in a column [`Self::content_width`]
    /// wide, or as wide as they need when that is not set.
    pub fn both() -> Self {
        Self { x: true, ..Self::new() }
    }
    /// Names the area. Needed when one `Ui` holds more than one scroll area.
    pub fn id(mut self, id: &'static str) -> Self {
        self.id = id;
        self
    }
    /// Sets the height. The default is the height left in the layout.
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
    /// Follow the bottom of a premeasured vertical log while the reader is
    /// already there. Pass the current content height including insets and
    /// set `jump` for the first history snapshot or an explicit return to end.
    pub fn follow_bottom(mut self, content_height: f32, jump: bool) -> Self {
        self.follow = Some((content_height, jump));
        self
    }
    /// Sets the width. The default is the width left in the layout.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    /// Width of the column the content is laid out in. A vertical area
    /// centers a narrower column and keeps the scroll bar at its own edge, so
    /// a readable column in a wide window still scrolls from the window edge.
    /// For [`Self::both`] it is the width of the content.
    pub fn content_width(mut self, w: f32) -> Self {
        self.content_width = Some(w);
        self
    }
    /// Distance of the scroll bars from the edges of the area, in points.
    /// The default is 0. Below that they lie outside of it, as far as the clip of the `Ui` goes.
    pub fn bar_inset(mut self, inset: f32) -> Self {
        self.bar_inset = inset;
        self
    }
    /// How many times as fast as usual it goes to where it was scrolled.
    pub fn speed(mut self, speed: f32) -> Self {
        self.speed = speed;
        self
    }
    /// Whether the area has scroll bars at all.
    pub fn bars(mut self, on: bool) -> Self {
        self.bars = on;
        self
    }
    /// Dissolve content over this distance at the top and bottom.
    pub fn fade(mut self, top: f32, bottom: f32) -> Self {
        self.fade.top = top;
        self.fade.bottom = bottom;
        self
    }
    /// Dissolve content over this distance at the left and right.
    pub fn fade_sides(mut self, left: f32, right: f32) -> Self {
        self.fade.left = left;
        self.fade.right = right;
        self
    }
    /// Space kept free for floating bars. Content scrolls below them.
    pub fn insets(mut self, top: f32, bottom: f32) -> Self {
        self.inset_top = top;
        self.inset_bottom = bottom;
        self
    }

    /// Shows the area with the content drawn by `f`.
    pub fn show<R>(self, ui: &mut Ui, f: impl FnOnce(&mut Ui) -> R) -> R {
        self.show_inner(ui, |ui, _| f(ui))
    }

    /// A vertical list of `count` rows, each `row_height` tall, of which only
    /// the visible ones are laid out. `f` gets the range of rows to draw and
    /// must give each row exactly `row_height`.
    ///
    /// ```
    /// # use rust_glass::prelude::*;
    /// # fn f(ui: &mut Ui, names: &[String]) {
    /// ScrollArea::new().height(300.0).show_rows(ui, 28.0, names.len(), |ui, rows| {
    ///     for i in rows {
    ///         ui.label(&names[i]);
    ///     }
    /// });
    /// # }
    /// ```
    pub fn show_rows<R>(
        self,
        ui: &mut Ui,
        row_height: f32,
        count: usize,
        f: impl FnOnce(&mut Ui, Range<usize>) -> R,
    ) -> R {
        let inset = self.inset_top;
        self.show_inner(ui, |ui, visible| {
            let stride = row_height + ui.spacing;
            let top = (visible.min.y - inset).max(0.0);
            // One more on each side, so that Tab finds the row it scrolls to.
            let first = ((top / stride).floor() as usize).saturating_sub(1).min(count);
            let n = (visible.height() / stride).ceil() as usize + 3;
            let last = (first + n).min(count);
            ui.space(first as f32 * stride);
            let out = f(ui, first..last);
            let total = (count as f32 * stride - ui.spacing).max(0.0);
            ui.reserve(vec2(0.0, total));
            out
        })
    }

    /// `f` gets the visible part of the content, relative to its top left.
    fn show_inner<R>(self, ui: &mut Ui, f: impl FnOnce(&mut Ui, Rect) -> R) -> R {
        let id = ui.make_id(self.id);
        let h = self.height.unwrap_or_else(|| ui.available_height());
        let w = self.width.unwrap_or_else(|| ui.available_width());
        let view = ui.allocate(vec2(w, h));
        let mut s: State = ui.ctx.get(id);
        let dt = ui.ctx.dt;
        let on = [self.x, self.y];
        let size = [w, h];
        if let Some((height, jump)) = self.follow {
            let axis = &mut s.axes[1];
            let old_end = (axis.content - s.view_height).max(0.0);
            let end = (height - h).max(0.0);
            // Set the real bounds before wheel processing. A synthetic large
            // offset would trigger elastic overscroll for the entire log.
            if jump || s.view_height == 0.0
                || (end != old_end && axis.target >= old_end - 1.0)
            {
                axis.offset.set(end);
                axis.target = end;
            }
            axis.content = height;
            s.view_height = h;
        }
        let restored = std::mem::take(&mut s.restored);
        let max = [0, 1].map(|a| {
            let max = (s.axes[a].content - size[a]).max(0.0);
            if restored { max.max(s.axes[a].target) } else { max }
        });
        let wheel = ui.scroll_wheel(id, view, self.x, self.y);
        let wheel = [wheel.x, wheel.y];
        let precise = ui.ctx.input.scroll_precise;
        let limit = if ui.ctx.theme.reduce_motion { 0.5 } else { 46.0 };
        let mut shown = [0.0; 2];
        for a in 0..2 {
            let ax = &mut s.axes[a];
            if !on[a] {
                *ax = Axis::default();
                continue;
            }
            if wheel[a] != 0.0 {
                let before = ax.target;
                if precise {
                    // It carries the smoothing and inertia of the system, so the page follows it 1:1
                    // from the visible offset, with smooth resistance at the edges.
                    let cur = ax.offset.value;
                    let step = -wheel[a];
                    let next = cur + step;
                    let edge = next.clamp(0.0, max[a]);
                    if next == edge {
                        ax.target = next;
                    } else {
                        let prev_over = cur - cur.clamp(0.0, max[a]);
                        if prev_over != 0.0 && prev_over.signum() != step.signum() {
                            ax.target = next;
                        } else {
                            let past = if prev_over != 0.0 { step } else { next - edge };
                            let resist = (1.0 - (prev_over.abs() / limit).min(1.0)).powi(2);
                            let over = (prev_over + past * resist * 0.5).clamp(-limit, limit);
                            ax.target = edge + over;
                        }
                    }
                } else {
                    // A wheel sends separate notches. Pulling past the end would
                    // start a new bounce between every two notches.
                    ax.target = (ax.target - wheel[a]).clamp(0.0, max[a]);
                }
                if ax.target != before {
                    s.last_move = ui.ctx.time;
                    ui.ctx.add_scroll_energy((before - ax.target) * 0.004);
                }
            }
            // Return after a trackpad gesture or a change in content size.
            let end = ax.target.clamp(0.0, max[a]);
            let over = ax.target - end;
            if over != 0.0 {
                let over = if precise && wheel[a] != 0.0 {
                    over
                } else {
                    over * (-dt * RETURN * self.speed).exp()
                };
                ax.target = end + if over.abs() < 0.4 { 0.0 } else { over };
                ui.ctx.request_repaint();
            }
            if precise && wheel[a] != 0.0 {
                ax.offset.set(ax.target);
            } else if ax.offset.step_within(ax.target, Tuning::new(0.17, 1.0).paced(self.speed), dt, POINTS) {
                s.last_move = ui.ctx.time;
                ui.ctx.request_repaint();
            }
            shown[a] = (ax.offset.value * ui.ctx.pixels_per_point).round() / ui.ctx.pixels_per_point;
        }
        let off = [s.axes[0].offset.value, s.axes[1].offset.value];

        let (old_clip, old_mask) = (ui.clip, ui.mask);
        // Room for shadows and for glass that swells under a press, on the
        // sides that do not scroll.
        let room = vec2(if self.x { 0.0 } else { 30.0 }, if self.y { 0.0 } else { 30.0 });
        let sides = view.expand2(room);
        ui.clip = ui.clip.intersect(sides);
        let edge = |o: f32, m: f32| (o / 24.0).clamp(0.0, 1.0) * (m > 0.5) as u32 as f32;
        let feather = Feather {
            left: self.fade.left * edge(off[0], max[0]),
            right: self.fade.right * edge(max[0] - off[0], max[0]),
            top: self.fade.top * edge(off[1], max[1]),
            bottom: self.fade.bottom * edge(max[1] - off[1], max[1]),
        };
        if self.fade.left + self.fade.right + self.fade.top + self.fade.bottom > 0.0 {
            ui.mask = ui.painter().add_mask(sides, 0.0, false, feather);
        }
        // A vertical area centers a column narrower than itself.
        let column = match self.content_width {
            Some(cw) if !self.x => cw.min(view.width()),
            _ => view.width(),
        };
        // Whole pixels, a hair up: rounding must not send it another way for every width.
        let ppp = ui.ctx.pixels_per_point;
        let indent = (((view.width() - column) * 0.5).max(0.0) * ppp + 0.01).round() / ppp;
        let min = vec2(view.min.x - shown[0] + indent, view.min.y - shown[1] + self.inset_top);
        let visible = Rect::from_min_size(vec2(off[0], off[1]), view.size());
        let revealing = ui.ctx.reveal.is_some() && ui.ctx.reveal_rect.is_none();
        let (out, used) = if self.x && !self.y {
            let body = Rect { min, max: vec2(min.x + 1.0e5, view.max.y - self.inset_bottom) };
            ui.row_sized(id, body, |ui| f(ui, visible))
        } else {
            let width = if self.x { self.content_width.unwrap_or(1.0e5) } else { column };
            let body = Rect { min, max: vec2(min.x + width, min.y + 1.0e5) };
            ui.in_rect_sized(id, body, |ui| f(ui, visible))
        };
        ui.clip = old_clip;
        ui.mask = old_mask;
        // A widget inside got focus from the keyboard or a screen reader:
        // scroll just far enough to show it.
        if revealing && let Some(target) = ui.ctx.reveal_rect {
            const MARGIN: f32 = 12.0;
            let shown = [
                (view.min.x + MARGIN, view.max.x - MARGIN),
                (view.min.y + self.inset_top + MARGIN, view.max.y - self.inset_bottom - MARGIN),
            ];
            let wanted = [(target.min.x, target.max.x), (target.min.y, target.max.y)];
            for a in 0..2 {
                let ((start, end), (low, high)) = (shown[a], wanted[a]);
                let shift = if low < start {
                    low - start
                } else if high > end {
                    (high - end).min(low - start)
                } else {
                    0.0
                };
                if on[a] && shift != 0.0 {
                    s.axes[a].target = (s.axes[a].target + shift).clamp(0.0, max[a]);
                    s.last_move = ui.ctx.time;
                    ui.ctx.request_repaint();
                }
            }
        }
        let content = [used.x, used.y + self.inset_top + self.inset_bottom];
        for a in 0..2 {
            if on[a] && (content[a] - s.axes[a].content).abs() > 0.5 {
                s.axes[a].content = content[a];
                ui.ctx.request_repaint();
            }
        }

        // Scroll bars.
        let shown = ui.ctx.theme.scroll_bars && self.y && self.bars;
        let pointer = ui.ctx.input.pointer;
        if pointer != s.last_pointer {
            s.last_pointer = pointer;
            if shown && !ui.ctx.theme.quiet_scroll_bars && pointer.is_some_and(|p| view.intersect(ui.clip).contains(p)) {
                s.last_move = ui.ctx.time;
                ui.ctx.request_repaint();
            }
        }
        let recent = shown && ui.ctx.time - s.last_move < 0.9;
        let mut engaged = false;
        let mut bars = Vec::new();
        for a in 0..2 {
            if !shown || !on[a] || max[a] <= 1.0 {
                continue;
            }
            let (t0, t1) = if a == 1 {
                (view.min.y + self.inset_top.max(6.0), view.max.y - self.inset_bottom.max(6.0))
            } else {
                (view.min.x + 6.0, view.max.x - if on[1] && max[1] > 1.0 { 14.0 } else { 6.0 })
            };
            let ax = &mut s.axes[a];
            let track = t1 - t0;
            // An area too short for a bar shows none.
            if track < 8.0 {
                continue;
            }
            let len = (size[a] / ax.content * track).clamp(28.0f32.min(track), track);
            let over = (off[a] - off[a].clamp(0.0, max[a])).abs();
            let len = (len - over * 0.6).max(12.0);
            let start = t0 + (track - len) * (off[a] / max[a]).clamp(0.0, 1.0);
            let reach = 10.0 + self.bar_inset;
            let edge = view.max - Vec2::splat(self.bar_inset.min(0.0));
            let hit = if a == 1 {
                Rect { min: vec2(view.max.x - reach, start), max: vec2(edge.x, start + len) }
            } else {
                Rect { min: vec2(start, view.max.y - reach), max: vec2(start + len, edge.y) }
            };
            let r = ui.interact(id.with(("bar", a)), hit, Sense::Drag);
            let p0 = if a == 1 { ui.ctx.input.press_origin.y } else { ui.ctx.input.press_origin.x };
            if r.pressed {
                ax.grab = p0 - start;
            }
            if r.held
                && let Some(p) = r.pointer
            {
                let p = if a == 1 { p.y } else { p.x };
                ax.target = ((p - ax.grab - t0) / (track - len).max(1.0)).clamp(0.0, 1.0) * max[a];
                ax.offset.set(ax.target);
            }
            engaged |= r.hovered || r.held;
            bars.push((a, r.id, r.hovered || r.held, start, len));
        }
        if s.bar.step((recent || engaged) as u32 as f32, Tuning::new(0.3, 1.0), dt) {
            ui.ctx.request_repaint();
        } else if recent {
            // The bars rest until they start to fade.
            let left = 0.9 - (ui.ctx.time - s.last_move);
            ui.ctx.request_repaint_after(std::time::Duration::from_secs_f64(left.max(0.001)));
        }
        let dark = ui.surface.darkness();
        let base = Color::black(0.38).lerp(Color::white(0.30), dark);
        let lit = Color::black(0.55).lerp(Color::white(0.52), dark);
        let alpha = s.bar.value;
        for (a, bar_id, hot, start, len) in bars {
            let glow = ui.ctx.animate_bool(bar_id.with("glow"), hot, Tuning::SNAP);
            let bw = 7.2;
            let i = self.bar_inset;
            let r = if a == 1 {
                Rect { min: vec2(view.max.x - i - bw, start), max: vec2(view.max.x - i, start + len) }
            } else {
                Rect { min: vec2(start, view.max.y - i - bw), max: vec2(start + len, view.max.y - i) }
            };
            ui.painter().fill(r, Corner::Capsule, base.lerp(lit, glow).fade(alpha));
        }
        ui.ctx.set(id, s);
        out
    }
}

/// Scroll position of the area `id` inside `ui`, for saving and restoring.
pub fn scroll_offset(ui: &mut Ui, id: &'static str) -> Vec2 {
    let id: Id = ui.make_id(id);
    let s: State = ui.ctx.get(id);
    vec2(s.axes[0].target, s.axes[1].target)
}

/// Current on-screen scroll offset of the area `id` inside `ui`.
pub fn scroll_position(ui: &mut Ui, id: &'static str) -> Vec2 {
    let id: Id = ui.make_id(id);
    let s: State = ui.ctx.get(id);
    vec2(s.axes[0].offset.value, s.axes[1].offset.value)
}

/// Jump the area `id` inside `ui` to `offset`. Call before the area is shown.
pub fn set_scroll_offset(ui: &mut Ui, id: &'static str, offset: Vec2) {
    let id: Id = ui.make_id(id);
    let mut s: State = ui.ctx.get(id);
    for (a, v) in [offset.x, offset.y].into_iter().enumerate() {
        s.axes[a].target = v.max(0.0);
        s.axes[a].offset.set(v.max(0.0));
    }
    ui.ctx.set(id, s);
}

/// Jump the area `id` inside `ui` to `offset`, which may lie past the end of
/// the content as it was last laid out. Use it before the first layout, or
/// when the content is about to change its length.
pub fn restore_scroll_offset(ui: &mut Ui, id: &'static str, offset: Vec2) {
    set_scroll_offset(ui, id, offset);
    let id = ui.make_id(id);
    let mut s: State = ui.ctx.get(id);
    s.restored = true;
    ui.ctx.set(id, s);
}

/// Move to an offset using the same spring as wheel scrolling.
pub fn scroll_to(ui: &mut Ui, id: &'static str, offset: Vec2) {
    if ui.ctx.theme.reduce_motion {
        return set_scroll_offset(ui, id, offset);
    }
    let id = ui.make_id(id);
    let mut s: State = ui.ctx.get(id);
    for (axis, v) in s.axes.iter_mut().zip([offset.x, offset.y]) {
        axis.target = v.max(0.0);
    }
    ui.ctx.set(id, s);
    ui.ctx.request_repaint();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::Context;
    use crate::geometry::rect;
    use crate::input::Event;
    use crate::widgets::panel::region;

    #[test]
    fn an_area_shorter_than_its_bar_does_not_panic() {
        let mut ctx = Context::new();
        for t in 0..3 {
            ctx.begin_frame(vec2(400.0, 300.0), 1.0, t as f64 / 60.0, &[]);
            region(&mut ctx, "page", rect(0.0, 0.0, 400.0, 300.0), |ui| {
                ScrollArea::new().height(20.0).show(ui, |ui| {
                    for _ in 0..20 {
                        ui.label("Row");
                    }
                });
            });
            ctx.end_frame();
        }
    }

    #[test]
    fn repeated_wheel_steps_stop_at_both_ends() {
        for (height, end, delta) in [(2000.0, 1700.0, -56.0), (2000.0, 0.0, 56.0), (100.0, 0.0, -56.0)] {
            let mut ctx = Context::new();
            for frame in 0..90 {
                let mut events = vec![Event::PointerMoved(vec2(50.0, 50.0))];
                // A few frames between notches used to restart the bounce each time.
                if frame >= 2 && frame % 6 == 2 {
                    events.push(Event::Scroll(vec2(0.0, delta)));
                }
                ctx.begin_frame(vec2(400.0, 300.0), 1.0, frame as f64 / 60.0, &events);
                region(&mut ctx, "page", rect(0.0, 0.0, 400.0, 300.0), |ui| {
                    if frame == 1 {
                        set_scroll_offset(ui, "scroll", vec2(0.0, end));
                    }
                    ScrollArea::new().show(ui, |ui| ui.space(height));
                    if frame >= 2 {
                        assert_eq!(scroll_position(ui, "scroll").y, end, "frame {frame}");
                        assert_eq!(scroll_offset(ui, "scroll").y, end, "frame {frame}");
                    }
                });
                ctx.end_frame();
            }
        }
    }

    #[test]
    fn trackpad_pull_returns_as_fast_at_any_frame_rate() {
        let gives = [60.0, 540.0].map(|rate: f64| {
            let mut ctx = Context::new();
            let mut most: f32 = 0.0;
            let mut at = [0.0; 2];
            for t in 0..(rate as usize / 2) {
                let pull = [Event::PointerMoved(vec2(50.0, 50.0)), Event::ScrollPrecise(vec2(0.0, 80.0))];
                ctx.begin_frame(vec2(400.0, 300.0), 1.0, t as f64 / rate, if t == 2 { &pull } else { &[] });
                region(&mut ctx, "page", rect(0.0, 0.0, 400.0, 300.0), |ui| {
                    ScrollArea::new().show(ui, |ui| ui.space(2000.0));
                    at[0] = scroll_position(ui, "scroll").y;
                });
                ctx.end_frame();
                most = most.max(-at[0]);
            }
            assert_eq!(at[0], 0.0, "it is back");
            most
        });
        assert!(gives[0] > 2.0 && (gives[0] - gives[1]).abs() < gives[0] * 0.35, "{gives:?}");
    }

    #[test]
    fn only_an_enabled_area_takes_the_wheel() {
        for enabled in [true, false] {
            let mut ctx = Context::new();
            let mut offset = 0.0;
            for t in 0..30 {
                let ev = [Event::PointerMoved(vec2(50.0, 50.0)), Event::Scroll(vec2(0.0, -20.0))];
                ctx.begin_frame(vec2(400.0, 300.0), 1.0, t as f64 / 60.0, &ev);
                region(&mut ctx, "page", rect(0.0, 0.0, 400.0, 300.0), |ui| {
                    ui.enabled = enabled;
                    ScrollArea::new().show(ui, |ui| ui.space(2000.0));
                    offset = scroll_offset(ui, "scroll").y;
                });
                ctx.end_frame();
            }
            assert_eq!(offset > 0.0, enabled, "{offset}");
        }
    }

    #[test]
    fn a_restored_offset_is_kept_for_content_of_a_new_length() {
        let mut ctx = Context::new();
        let (mut top, mut offset) = (0.0, 0.0);
        for t in 0..8 {
            // The first layout, and a later one that gets longer.
            let (wanted, length) = if t < 4 { (500.0, 1000.0) } else { (1500.0, 2000.0) };
            ctx.begin_frame(vec2(400.0, 300.0), 1.0, t as f64 / 60.0, &[]);
            region(&mut ctx, "page", rect(0.0, 0.0, 400.0, 300.0), |ui| {
                if t % 4 == 0 {
                    restore_scroll_offset(ui, "scroll", vec2(0.0, wanted));
                }
                ScrollArea::new().show(ui, |ui| {
                    top = ui.next_pos().y;
                    ui.space(length);
                });
                offset = scroll_offset(ui, "scroll").y;
            });
            ctx.end_frame();
            assert_eq!((top, offset), (-wanted, wanted), "frame {t}");
        }
    }

    #[test]
    fn a_narrow_column_is_centered_with_the_bar_at_the_edge() {
        let mut ctx = Context::new();
        let mut at = Rect::default();
        for t in 0..3 {
            ctx.begin_frame(vec2(1000.0, 300.0), 1.0, t as f64 / 60.0, &[]);
            region(&mut ctx, "page", rect(0.0, 0.0, 1000.0, 300.0), |ui| {
                ScrollArea::new().content_width(400.0).show(ui, |ui| {
                    at = ui.label("Row").rect;
                });
            });
            ctx.end_frame();
        }
        assert_eq!(at.min.x, 300.0);
    }

    #[test]
    fn precise_scroll_tracks_without_spring_lag_and_rebounds_at_ends() {
        let mut ctx = Context::new();
        let step = |ctx: &mut Context, t: f64, ev: &[Event]| -> f32 {
            let mut y = 0.0;
            ctx.begin_frame(vec2(400.0, 300.0), 1.0, t, ev);
            region(ctx, "page", rect(0.0, 0.0, 400.0, 300.0), |ui| {
                ScrollArea::new().show(ui, |ui| ui.space(2000.0));
                y = scroll_position(ui, "scroll").y;
            });
            ctx.end_frame();
            y
        };
        // Prime hit targets and content height.
        step(&mut ctx, 0.0, &[Event::PointerMoved(vec2(50.0, 50.0))]);
        step(&mut ctx, 0.016, &[Event::PointerMoved(vec2(50.0, 50.0))]);
        // Continuous trackpad delta applies 1:1 on the very same frame.
        let mut pos = step(&mut ctx, 0.032, &[Event::ScrollPrecise(vec2(0.0, -42.0))]);
        assert!((pos - 42.0).abs() < 0.01, "expected immediate 42.0, got {pos}");
        pos = step(&mut ctx, 0.048, &[Event::ScrollPrecise(vec2(0.0, -18.0))]);
        assert!((pos - 60.0).abs() < 0.01, "expected immediate 60.0, got {pos}");
        // Pulling past the top resists monotonically and springs back once released.
        pos = step(&mut ctx, 0.064, &[Event::ScrollPrecise(vec2(0.0, 90.0))]);
        assert!(pos < 0.0, "pulled past top: {pos}");
        let further = step(&mut ctx, 0.080, &[Event::ScrollPrecise(vec2(0.0, 10.0))]);
        assert!(further < pos, "pulling further must not jump backward: {pos} -> {further}");
        for i in 1..40 {
            pos = step(&mut ctx, 0.080 + i as f64 / 60.0, &[]);
        }
        assert_eq!(pos, 0.0, "rebounded cleanly to top");
    }

    #[test]
    fn masks_inside_a_fading_area_keep_its_fade() {
        let mut ctx = Context::new();
        let mut selected = 0;
        ctx.begin_frame(vec2(400.0, 300.0), 1.0, 0.0, &[]);
        region(&mut ctx, "page", rect(0.0, 0.0, 400.0, 300.0), |ui| {
            ScrollArea::new().fade(20.0, 20.0).height(100.0).show(ui, |ui| {
                for _ in 0..10 {
                    ui.segmented(&mut selected, &["One", "Two"]);
                }
            });
        });
        ctx.end_frame();
        let masks = &ctx.paint.data.masks;
        // The first mask is the fade of the area, the rest belong to the
        // segmented controls and must be combined with it.
        assert!(masks.len() > 1);
        assert_eq!(masks[0].parent, 0);
        assert!(masks[1..].iter().all(|m| m.parent == 1));
    }
}
