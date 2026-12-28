//! Animated window backdrop: a slow gradient in the colours of the cover, and
//! the track's Canvas on top of it.
use super::*;
use rust_glass::Painter;
use std::f64::consts::TAU;

pub type Palette = [Color; 4];

/// What the backdrop shows this frame, besides the cover.
#[derive(Clone, Copy, Default)]
pub struct Scene {
    pub mode: Backdrop,
    pub playing: bool,
    pub eco: bool,
}

/// The brightest a color of the gradient gets, so that white text stays readable on it.
pub const BRIGHTEST: f32 = 0.6;

/// What the listener chose in the settings of Liquid Glass.
pub fn mode(extra: &Extras) -> Backdrop {
    match extra.theme_choice("backdrop") {
        "Gradient" => Backdrop::Gradient,
        "Cover" => Backdrop::Cover,
        _ => Backdrop::Canvas,
    }
}

/// Whether the clip can appear behind the app, so it is worth loading.
pub fn wants_canvas(ctx: &Context, extra: &Extras) -> bool {
    extra.skin.unwrap_or_default() == Skin::Glass
        && mode(extra) == Backdrop::Canvas
        && extra.theme_switch("blurred-artwork")
        && !extra.reduce
        && !ctx.software_renderer()
        && css::active().wallpaper_alpha() > 0.001
}

/// Four distinct colours of an 80x80 blurred cover. Greyscale covers stay grey.
pub fn palette(rgba: &[u8]) -> Palette {
    const CELL: usize = 10;
    const GRID: usize = 8;
    let mut cells = [Color::BLACK; GRID * GRID];
    for (i, cell) in cells.iter_mut().enumerate() {
        let mut sum = [0u32; 3];
        for n in 0..CELL * CELL {
            let x = i % GRID * CELL + n % CELL;
            let y = i / GRID * CELL + n / CELL;
            let Some(px) = rgba.get((y * GRID * CELL + x) * 4..).filter(|p| p.len() > 3) else {
                continue;
            };
            for (s, c) in sum.iter_mut().zip(px) {
                *s += *c as u32
            }
        }
        let [r, g, b] = sum.map(|s| s as f32 / (CELL * CELL * 255) as f32);
        *cell = Color::rgb(r, g, b);
    }
    let chroma = |c: &Color| c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
    let apart = |a: &Color, b: &Color| {
        ((a.r - b.r).powi(2) + (a.g - b.g).powi(2) + (a.b - b.b).powi(2)).sqrt()
    };
    // Start from the most vivid cell, then keep adding the one least like the rest.
    let mut picks = [cells[0]; 4];
    for n in 0..4 {
        let score = |c: &Color| {
            let near = picks[..n].iter().map(|p| apart(p, c)).fold(1., f32::min);
            near * (0.2 + chroma(c))
        };
        let best = cells.iter().max_by(|a, b| score(a).total_cmp(&score(b)));
        picks[n] = *best.unwrap();
    }
    picks.map(|c| {
        let (h, s, v) = c.to_hsv();
        // The hue of a nearly grey pixel is only noise.
        let tone = ((chroma(&c) - 0.03) / 0.07).clamp(0., 1.);
        let s = if tone < 1. { s * tone } else { (s * 1.2).min(0.9) };
        let c = Color::from_hsv(h, s, 0.3 + 0.7 * v);
        // White text has to stay readable on pale covers.
        let dim = (BRIGHTEST / c.luma().max(0.01)).min(1.);
        Color::rgb(c.r * dim, c.g * dim, c.b * dim)
    })
}

/// Centre, reach, periods in seconds, start phases and size of a blob.
struct Blob([f64; 2], [f64; 2], [f64; 2], [f64; 2], [f32; 2]);
const BLOBS: [Blob; 5] = [
    Blob([0.22, 0.20], [0.24, 0.26], [31., 23.], [0.3, 1.9], [1.35, 1.75]),
    Blob([0.80, 0.26], [0.22, 0.28], [26., 37.], [2.4, 0.6], [1.25, 1.65]),
    Blob([0.72, 0.86], [0.28, 0.22], [34., 28.], [4.1, 3.2], [1.30, 1.70]),
    Blob([0.20, 0.84], [0.24, 0.24], [39., 25.], [5.5, 4.6], [1.20, 1.55]),
    Blob([0.50, 0.50], [0.34, 0.30], [22., 33.], [1.2, 5.3], [0.80, 1.10]),
];

/// State of the gradient.
#[derive(Default)]
pub struct Flow {
    colors: Option<Palette>,
    target: Option<Palette>,
    /// Seconds of music it has moved through.
    phase: f64,
    at: f64,
    /// 0 shows the cover, 1 the gradient. Unset before the first frame.
    mix: Option<f32>,
}
/// Each step redraws the whole window, and the blobs are too soft and slow to
/// gain anything from a higher rate.
fn pace(scene: Scene) -> f64 {
    if scene.eco {
        15.
    } else {
        20.
    }
}
impl Flow {
    /// Moves to this frame and returns how much of the gradient to show.
    pub fn step(&mut self, ctx: &mut Context, cover: Option<Palette>, scene: Scene) -> f32 {
        let still = ctx.theme.reduce_motion;
        let dt = (ctx.time - self.at).clamp(0., 0.1);
        self.at = ctx.time;
        let goal = if scene.mode == Backdrop::Cover || ctx.software_renderer() {
            0.
        } else {
            1.
        };
        let mix = match self.mix {
            Some(mix) if !still => {
                let step = dt as f32 * 2.;
                mix + (goal - mix).clamp(-step, step)
            }
            _ => goal,
        };
        self.mix = Some(mix);
        if cover.is_some() {
            self.target = cover
        }
        let fps = pace(scene);
        let mut wait = None;
        if mix != goal {
            wait = Some(1. / fps)
        }
        match &mut self.colors {
            Some(colors) if !still && mix > 0. => {
                let t = 1. - (-dt as f32 * 2.6).exp();
                let target = self.target.unwrap_or(*colors);
                for (c, to) in colors.iter_mut().zip(target) {
                    let off = (c.r - to.r).abs().max((c.g - to.g).abs()).max((c.b - to.b).abs());
                    if off < 0.004 {
                        *c = to
                    } else {
                        *c = c.lerp(to, t);
                        wait = Some(1. / fps)
                    }
                }
            }
            colors => {
                if cover.is_some() {
                    *colors = cover
                }
            }
        }
        if scene.playing && !still && goal > 0. && self.colors.is_some() {
            self.phase += dt;
            let left = (1. - (self.phase * fps).fract()) / fps;
            wait = Some(wait.unwrap_or(left).min(left).max(0.005))
        }
        if let Some(wait) = wait {
            ctx.request_repaint_after(Duration::from_secs_f64(wait))
        }
        mix * mix * (3. - 2. * mix)
    }
    pub fn draw(&self, p: &mut Painter, s: Rect, glow: ImageId, scene: Scene, alpha: f32) {
        let Some(colors) = self.colors.filter(|_| alpha > 0.001) else {
            return;
        };
        // Other animations may draw more often; moving in whole steps leaves
        // the window unchanged behind them.
        let fps = pace(scene);
        let time = (self.phase * fps + 1e-6).floor() / fps;
        let base = |c: Color, v: f32| Color::rgb(c.r * v, c.g * v, c.b * v).fade(alpha);
        p.gradient(s, 0., base(colors[0], 0.5), base(colors[2], 0.32), vec2(0.3, 1.));
        for (i, Blob(mid, reach, period, start, size)) in BLOBS.iter().enumerate() {
            let at = |k: usize| (mid[k] + reach[k] * (time / period[k] * TAU + start[k]).sin()) as f32;
            let area = Rect::from_center_size(
                s.min + vec2(s.width() * at(0), s.height() * at(1)),
                vec2(s.width() * size[0], s.height() * size[1]),
            );
            p.image(area, 0., glow, UV, colors[i % 4].fade(0.9 * alpha));
        }
    }
}

/// Fills `s` with a portrait clip, cropped at the top and bottom. `shade`
/// darkens it, because a clip is brighter and busier than a blurred cover.
pub fn clip(p: &mut Painter, s: Rect, id: ImageId, alpha: f32, shade: f32) {
    let (w, h) = (worker::VW as f32, worker::VH as f32);
    let z = (s.width() / w).max(s.height() / h);
    let old = p.opacity;
    p.opacity *= alpha;
    p.video_nv12(
        Rect::from_center_size(s.center(), vec2(w * z, h * z)),
        id,
        worker::VW,
        worker::VH,
    );
    p.fill(s, 0., Color::hex(0x080714).fade(shade));
    p.opacity = old
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cover(f: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        (0..6400)
            .flat_map(|i| {
                let [r, g, b] = f(i % 80, i / 80);
                [r, g, b, 255]
            })
            .collect()
    }

    #[test]
    fn palette_keeps_grey_covers_grey_and_finds_distinct_colours() {
        let grey = palette(&cover(|x, y| [(x + y) as u8 + 60, (x + y) as u8 + 61, (x + y) as u8 + 58]));
        assert!(grey.iter().all(|c| c.to_hsv().1 < 0.02));
        let four = palette(&cover(|x, y| match (x < 40, y < 40) {
            (true, true) => [220, 40, 40],
            (false, true) => [40, 200, 60],
            (true, false) => [40, 60, 220],
            _ => [230, 200, 40],
        }));
        for i in 0..4 {
            for j in 0..i {
                let (a, b) = (four[i].to_hsv().0, four[j].to_hsv().0);
                assert!((a - b).abs() > 0.05, "{i} {j}: {a} {b}");
            }
        }
        palette(&[]);
    }

    #[test]
    fn the_choice_is_kept_with_the_theme() {
        let mut e: Extras = serde_json::from_str(r#"{ "skin": "Glass" }"#).unwrap();
        assert_eq!(mode(&e), Backdrop::Canvas);
        let ctx = Context::new();
        assert!(wants_canvas(&ctx, &e));
        e.set_theme_setting("blurred-artwork", Some(false.into()));
        assert!(!wants_canvas(&ctx, &e), "nothing lies behind the app then");
        e.set_theme_setting("blurred-artwork", None);
        for (word, is) in [("Gradient", Backdrop::Gradient), ("Cover", Backdrop::Cover)] {
            e.set_theme_setting("backdrop", Some(word.into()));
            let kept: Extras = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
            assert_eq!(mode(&kept), is);
            assert!(!wants_canvas(&ctx, &kept));
        }
        e.set_theme_setting("backdrop", None);
        e.skin = Some(Skin::Spotify);
        assert!(!wants_canvas(&ctx, &e), "only Liquid Glass shows it");
    }

    #[test]
    fn gradient_moves_only_with_the_music() {
        let mut ctx = Context::new();
        let mut flow = Flow::default();
        let mut scene = Scene {
            mode: Backdrop::Gradient,
            playing: true,
            eco: false,
        };
        let colors = Some([WHITE; 4]);
        for i in 0..10 {
            ctx.time = i as f64 / 30.;
            assert_eq!(flow.step(&mut ctx, colors, scene), 1.);
        }
        assert!(ctx.repaint_deadline().unwrap() <= ctx.time + 1. / 20. + 1e-9);
        let phase = flow.phase;
        assert!((phase - 9. / 30.).abs() < 1e-9);
        let mut idle = Context::new();
        scene.playing = false;
        idle.time = 9.;
        flow.step(&mut idle, colors, scene);
        assert_eq!(flow.phase, phase);
        assert!(idle.repaint_deadline().is_none() && !idle.wants_repaint());
        // A long gap, like a minimized window, does not make it jump.
        scene.playing = true;
        idle.time = 90.;
        flow.step(&mut idle, colors, scene);
        assert!(flow.phase - phase <= 0.1 + 1e-9);
        // Reduced motion shows the gradient, but never moves it.
        idle = Context::new();
        idle.theme.reduce_motion = true;
        idle.time = 90.05;
        let phase = flow.phase;
        assert_eq!(flow.step(&mut idle, Some([PINK; 4]), scene), 1.);
        assert!(flow.phase == phase && flow.colors == Some([PINK; 4]));
        assert!(idle.repaint_deadline().is_none());
    }
}
