//! What a button does once after it is pressed: the arrows of shuffle go forward, and what is saved
//! pops into place with a ring and some confetti around it. The times are those of Spotify, counted
//! in frames of a 60th of a second.
use super::*;
use rust_glass::geometry::lerp;
use std::f32::consts::{FRAC_1_SQRT_2, PI};

#[derive(Clone, Copy)]
struct Pressed {
    at: f64,
    /// The symbol that was pressed.
    from: Icon,
}

/// The arrows take this many seconds.
const ARROWS: f64 = 0.6;
/// The old symbol is gone, and the new one is there. It starts a little before, so that there is always
/// something to see.
const GONE: f32 = 8.2;
const COMES: f32 = 6.;
const THERE: f32 = 19.;
/// The last confetti is gone.
const END: f32 = 39.;
/// Each piece: where it flies, in turns clockwise from the right, how far, its size and how much it
/// turns. Far and size are in radii of the symbol.
const CONFETTI: [[f32; 4]; 10] = [
    [0.03, 2.35, 0.17, 0.2],
    [0.93, 2.2, 0.15, -0.3],
    [0.86, 2.0, 0.2, 0.35],
    [0.78, 1.55, 0.14, -0.4],
    [0.69, 1.85, 0.18, 0.15],
    [0.62, 2.5, 0.2, -0.5],
    [0.56, 1.75, 0.13, 0.1],
    [0.5, 2.1, 0.16, -0.25],
    [0.44, 2.25, 0.14, 0.3],
    [0.09, 2.45, 0.13, 0.5],
];

/// What a saved thing shows in place of this symbol, and the other way.
fn other(i: Icon) -> Option<(Icon, bool)> {
    Some(match i {
        Icon::HeartOutline => (Icon::Heart, true),
        Icon::Heart => (Icon::HeartOutline, false),
        Icon::Plus => (Icon::Check, true),
        Icon::Check => (Icon::Plus, false),
        Icon::PlusCircle => (Icon::CheckCircle, true),
        Icon::CheckCircle => (Icon::PlusCircle, false),
        Icon::Shuffle => (Icon::Shuffle, true),
        Icon::SmartShuffle => (Icon::Shuffle, false),
        _ => return None,
    })
}

/// Begins, if this symbol does anything when it is pressed.
pub fn start(ctx: &mut Context, id: Id, from: Icon) {
    if other(from).is_some() && !ctx.theme.reduce_motion {
        let at = ctx.time;
        ctx.set(id.with("sparks"), Pressed { at, from });
        ctx.request_repaint()
    }
}
/// The same for a switch that is also changed from elsewhere, with the symbol it has `now`.
pub fn when_changed(ctx: &mut Context, id: Id, now: Icon, on: bool) {
    let was = id.with("sparks-was");
    if let Some((from, _)) = ctx.try_get::<(Icon, bool)>(was).filter(|w| *w != (now, on)) {
        start(ctx, id, from)
    }
    ctx.set(was, (now, on))
}

/// A curve of CSS.
fn bezier([x1, y1, x2, y2]: [f32; 4], x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    let at = |a: f32, b: f32, t: f32| 3. * (1. - t) * (1. - t) * t * a + 3. * (1. - t) * t * t * b + t * t * t;
    let (mut low, mut high) = (0., 1.);
    for _ in 0..18 {
        let mid = (low + high) * 0.5;
        if at(x1, x2, mid) < x { low = mid } else { high = mid }
    }
    at(y1, y2, (low + high) * 0.5)
}
/// How far `f` is between two frames.
fn part(f: f32, from: f32, to: f32) -> f32 {
    ((f - from) / (to - from)).clamp(0., 1.)
}

/// Draws the symbol while something goes on, and returns whether it did. `now` is the one that is there
/// at rest and `c` its color, `lit` that of the ring.
pub fn draw(ui: &mut Ui, id: Id, at: Vec2, size: f32, now: Icon, c: Color, lit: Color) -> bool {
    let Some(p) = ui.ctx.try_get::<Pressed>(id.with("sparks")) else { return false };
    // Shuffle goes on to Smart Shuffle or off.
    let smart = (p.from, now) == (Icon::Shuffle, Icon::SmartShuffle);
    let next = if smart { Some((now, false)) } else { other(p.from) };
    let Some((to, adds)) = next else { return false };
    let since = (ui.ctx.time - p.at).max(0.);
    // Until the change is there, or after it was taken back, there is nothing to show.
    if to != now || ui.ctx.theme.reduce_motion {
        return false;
    }
    if (p.from, now) == (Icon::Shuffle, Icon::Shuffle) {
        let t = (since / ARROWS) as f32;
        if t < 1. {
            ui.ctx.request_repaint();
            ui.painter().shuffle(at, size, bezier([0.3, 0.1, 0.25, 1.], t), c)
        }
        return t < 1.;
    }
    let f = (since * 60.) as f32;
    if f >= if adds { END } else { THERE } {
        return false;
    }
    ui.ctx.request_repaint();
    let away = 1. - bezier([0.987, 0.652, 0.667, 1.], part(f, 0., GONE));
    // It comes a little too large and goes back, as there. Taking away is quieter.
    let pop = bezier([0.333, 0., 0.207, if adds { 1.94 } else { 1.3 }], part(f, COMES, THERE - 2.));
    let r = size * 0.41;
    let mut paint = ui.painter();
    if now == Icon::CheckCircle {
        // The ring gets thicker until it is a disc, and the check comes on it.
        let ink = if text_color().r > 0.5 { Color::BLACK } else { Color::WHITE };
        let thick = lerp(0.19, 1., part(f, 0., GONE)) * r;
        let tone = c.lerp(lit, part(f, 0., GONE));
        // The check is a hole in the symbol. That covers the disc first, which then goes away below it.
        let (still, below) = (part(f, THERE, THERE + 3.), 1. - part(f, THERE + 3., THERE + 7.));
        paint.stroke(Rect::from_center_size(at, Vec2::splat(2. * r)), Corner::Capsule, thick, tone.fade(below));
        if away > 0. {
            paint.icon(at, size * 0.58 * away, Icon::Plus, Color::WHITE.fade(0.7))
        }
        if pop > 0. {
            paint.icon(at, size * 0.52 * pop, Icon::Check, ink.fade(below))
        }
        if still > 0. {
            paint.icon(at, size, now, c.fade(still))
        }
    } else {
        if away > 0. && pop < 0.2 {
            paint.icon(at, size * away, p.from, c)
        }
        if pop > 0. {
            paint.icon(at, size * pop, now, c)
        }
    }
    if !adds {
        return true;
    }
    // A ring that gets wider and thinner.
    if (9. ..31.).contains(&f) {
        let s = if f < 15. { 0.77 * bezier([1., 0., 0., 1.], part(f, 9., 15.)) } else { lerp(0.77, 1.48, bezier([0.66, 0., 0.667, 1.], part(f, 15., 31.))) };
        let seen = 0.5 * part(f, 9., 13.) * (1. - part(f, 13., 31.));
        // The outline goes inwards.
        let thick = 0.5 * s * (1. - bezier([0.333, 0., 0.667, 1.], part(f, 15., 31.))) * r;
        if thick > 0.05 {
            paint.stroke(Rect::from_center_size(at, Vec2::splat(3.28 * s * r)), Corner::Capsule, thick, lit.fade(seen))
        }
    }
    if f > 10. {
        let far = 1. - (1. - part(f, 5., 38.)).powf(2.2);
        let seen = 1. - part(f, 23., END);
        for (n, [way, reach, z, turns]) in CONFETTI.into_iter().enumerate() {
            let (sin, cos) = (way * 2. * PI).sin_cos();
            let at = at + vec2(cos, sin) * (reach * far * r);
            let tone = [lit, lit.lerp(Color::WHITE, 0.6), lit.lerp(Color::WHITE, 0.25)][n % 3];
            // Squares that stand on a corner.
            let z = (z * r * 2.).max(1.6) * FRAC_1_SQRT_2;
            paint.turned(PI * (0.25 + turns * far), |p| p.fill(Rect::from_center_size(at, Vec2::splat(z)), 0., tone.fade(seen)))
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_symbol_pops_into_place() {
        let pop = |x| bezier([0.333, 0., 0.207, 1.94], x);
        assert!(pop(0.) < 0.001 && (pop(1.) - 1.).abs() < 0.001);
        assert!((1..100).any(|n| pop(n as f32 / 100.) > 1.1), "a little too large on the way");
        for i in [Icon::Heart, Icon::Check, Icon::CheckCircle] {
            let (back, adds) = other(i).unwrap();
            assert!(!adds && other(back) == Some((i, true)));
        }
        assert!(other(Icon::Play).is_none());
    }
}
