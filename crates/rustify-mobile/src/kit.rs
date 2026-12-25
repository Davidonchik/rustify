//! The look of the desktop app, in pieces a finger can use. Nothing here reacts to hover.

use std::hash::Hash;
use std::rc::Rc;

use rust_glass::accessibility::Role;
use rust_glass::prelude::*;

pub const WHITE: Color = Color::hex(0xfaf9ff);
pub const MUTED: Color = Color::hex(0xc4c2d6);
pub const ACCENT: Color = Color::hex(0xc0adff);
pub const INK: Color = Color::hex(0x1b1033);
pub const PINK: Color = Color::hex(0xff83ac);

/// The smallest thing a finger can be asked to hit.
pub const TOUCH: f32 = 44.0;
/// Space between the screen edge and the content.
pub const PAD: f32 = 16.0;

/// The part of `a` at `(x, y)` from its top left.
pub fn sub(a: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect {
    rect(a.min.x + x, a.min.y + y, w, h)
}

/// Takes a row of the full width.
pub fn row(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate(vec2(ui.available_width(), h))
}

/// Takes a row and leaves the margins of the page free.
pub fn padded_row(ui: &mut Ui, h: f32) -> Rect {
    let a = row(ui, h);
    a.shrink2(vec2(PAD, 0.0))
}

/// One line of text, centred on the height of `a` and cut with an ellipsis where it ends.
fn fitted(
    ui: &mut Ui,
    a: Rect,
    s: &str,
    size: f32,
    weight: Weight,
) -> Rc<rust_glass::text::TextLayout> {
    let style = TextStyle::new(size).weight(weight);
    let whole = ui.layout_text(s, &style);
    if whole.size.x <= a.width() + 0.05 {
        return whole;
    }
    let id = Id::new(("fit", s, size.to_bits(), weight, a.width().to_bits()));
    let short = ui.ctx.try_get::<Rc<String>>(id).unwrap_or_else(|| {
        let cut = |n: usize| format!("{}…", s.chars().take(n).collect::<String>().trim_end());
        let (mut low, mut high) = (0, s.chars().count());
        while low < high {
            let n = (low + high).div_ceil(2);
            if ui.layout_text(&cut(n), &style).size.x <= a.width() {
                low = n;
            } else {
                high = n - 1;
            }
        }
        let t = Rc::new(cut(low));
        ui.ctx.set(id, t.clone());
        t
    });
    ui.layout_text(&short, &style)
}

fn draw(ui: &mut Ui, a: Rect, s: &str, size: f32, weight: Weight, c: Color, at: f32) {
    if s.is_empty() || a.width() < 4.0 || !a.intersects(&ui.clip) {
        return;
    }
    let l = fitted(ui, a, s, size, weight);
    let x = a.min.x + (a.width() - l.size.x) * at;
    ui.painter().text(
        vec2(x.round(), (a.center().y - l.size.y * 0.5).round()),
        &l,
        c,
    );
}

pub fn text(ui: &mut Ui, a: Rect, s: &str, size: f32, weight: Weight, c: Color) {
    draw(ui, a, s, size, weight, c, 0.0);
}

pub fn centered(ui: &mut Ui, a: Rect, s: &str, size: f32, weight: Weight, c: Color) {
    draw(ui, a, s, size, weight, c, 0.5);
}

/// A tap target. Returns whether it was tapped and how far it is pressed, from 0 to 1.
pub fn tap(ui: &mut Ui, key: impl Hash, a: Rect, label: &str) -> (bool, f32) {
    let id = ui.make_id(key);
    let r = ui.interact(id, a, Sense::Click);
    ui.ctx.focusable(id);
    if let Some(n) = ui.access(id, Role::Button, a) {
        n.label(label);
    }
    let down = ui.ctx.animate_bool(id.with("down"), r.held, Tuning::PRESS);
    ui.focus_ring(id, a, 12.0);
    (r.clicked(), down)
}

/// A bare icon in a target of at least [`TOUCH`].
pub fn icon_button(
    ui: &mut Ui,
    key: impl Hash,
    a: Rect,
    icon: Icon,
    size: f32,
    color: Color,
    label: &str,
) -> bool {
    let (tapped, down) = tap(ui, key, a, label);
    let mut p = ui.painter();
    if down > 0.01 {
        p.fill(
            Rect::from_center_size(a.center(), Vec2::splat(a.width().min(a.height()))),
            Corner::Capsule,
            Color::white(0.12 * down),
        );
    }
    p.icon(a.center(), size * (1.0 - 0.1 * down), icon, color);
    tapped
}

/// A switch such as shuffle: tinted, with a dot under it, when on.
pub fn mode_button(
    ui: &mut Ui,
    key: impl Hash,
    a: Rect,
    icon: Icon,
    on: bool,
    label: &str,
) -> bool {
    let tapped = icon_button(
        ui,
        key,
        a,
        icon,
        26.0,
        if on { ACCENT } else { MUTED },
        label,
    );
    if on {
        let dot = Rect::from_center_size(vec2(a.center().x, a.center().y + 19.0), Vec2::splat(4.0));
        ui.painter().fill(dot, Corner::Capsule, ACCENT);
    }
    tapped
}

/// The round light button that plays and pauses.
pub fn play_button(ui: &mut Ui, key: impl Hash, a: Rect, playing: bool) -> bool {
    let (tapped, down) = tap(ui, key, a, if playing { "Pause" } else { "Play" });
    let b = a.shrink(3.0 * down);
    let mut p = ui.painter();
    p.shadow(b, Corner::Capsule, 14.0, Color::black(0.3));
    p.gradient(
        b,
        Corner::Capsule,
        WHITE,
        Color::hex(0xdacfff),
        vec2(0.25, 1.0),
    );
    p.icon(
        a.center(),
        b.width() * 0.46,
        if playing { Icon::Pause } else { Icon::Play },
        INK,
    );
    tapped
}

/// One choice in a line of choices, as wide as `a`. The chosen one is filled.
pub fn chip(ui: &mut Ui, key: impl Hash, a: Rect, label: &str, on: bool) -> bool {
    let (tapped, down) = tap(ui, key, a, label);
    // The target is taller than the pill that is drawn.
    let b = a.shrink2(vec2(0.0, 4.0)).shrink(1.5 * down);
    let t = ui
        .ctx
        .animate_bool(ui.make_id(("chip", label)), on, Tuning::SNAP);
    ui.painter()
        .fill(b, Corner::Capsule, Color::white(0.11).lerp(WHITE, t));
    ui.painter()
        .stroke(b, Corner::Capsule, 1.0, Color::white(0.12 * (1.0 - t)));
    centered(ui, b, label, 14.0, Weight::Semibold, WHITE.lerp(INK, t));
    tapped
}

/// A row of chips that starts at the margin. Returns the one tapped.
pub fn chips(ui: &mut Ui, labels: &[&str], on: usize) -> Option<usize> {
    let a = padded_row(ui, TOUCH);
    let mut x = 0.0;
    let mut tapped = None;
    for (i, label) in labels.iter().enumerate() {
        let w = ui.ctx.measure(label, 14.0, Weight::Semibold).x + 30.0;
        if chip(ui, ("chips", i), sub(a, x, 0.0, w, TOUCH), label, i == on) {
            tapped = Some(i);
        }
        x += w + 8.0;
    }
    tapped
}

/// The flat plate under cards and rows, as on desktop.
pub fn plate(ui: &mut Ui, a: Rect, radius: f32, down: f32) {
    let mut p = ui.painter();
    p.gradient(
        a,
        radius,
        Color::white(0.11 + 0.08 * down),
        Color::white(0.06 + 0.07 * down),
        vec2(0.4, 1.0),
    );
    p.stroke(a, radius, 1.0, Color::white(0.10));
}

/// The five bars that mark what plays. They stand still while paused.
pub fn bars(ui: &mut Ui, mid: Vec2, size: f32, playing: bool) {
    if playing {
        ui.ctx
            .request_repaint_after(std::time::Duration::from_millis(66));
    }
    let time = (ui.ctx.time % 3600.0) as f32;
    let mut p = ui.painter();
    for (i, rest) in [0.35, 0.73, 1.0, 0.62, 0.34].into_iter().enumerate() {
        let k = if playing {
            rest * (0.62 + 0.38 * (time * 5.2 + i as f32 * 1.7).sin())
        } else {
            rest * 0.8
        };
        let b = Rect::from_center_size(
            mid + vec2((i as f32 - 2.0) * size * 0.2, 0.0),
            vec2(size * 0.12, size * k),
        );
        p.fill(b, Corner::Capsule, ACCENT);
    }
}

/// `m:ss`
pub fn clock(seconds: f32) -> String {
    let s = seconds.max(0.0) as u32;
    format!("{}:{:02}", s / 60, s % 60)
}

/// Wrapped text from the top of `a`, cut to as many lines as fit in it.
pub fn wrapped(ui: &mut Ui, a: Rect, s: &str, size: f32, weight: Weight, c: Color) {
    if !a.intersects(&ui.clip) {
        return;
    }
    let style = TextStyle::new(size).weight(weight).wrap(a.width());
    let mut l = ui.layout_text(s, &style);
    let mut n = s.chars().count();
    while l.size.y > a.height() + 0.5 && n > 1 {
        n -= 1;
        l = ui.layout_text(
            &format!("{}…", s.chars().take(n).collect::<String>().trim_end()),
            &style,
        );
    }
    let y = (a.center().y - l.size.y * 0.5).round();
    ui.painter().text(vec2(a.min.x.round(), y), &l, c);
}
