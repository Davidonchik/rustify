//! The picture that a color theme puts behind the whole window. It lies next to the theme's file, and
//! its place is `--bg-image: url("name.jpg")`. The Spotify version becomes clear glass over it.
use super::*;
use rust_glass::paint::Painter;
use std::path::Path;

/// Larger ones are made smaller, which nobody sees behind a window.
const MOST: u32 = 2560;
const MOST_BYTES: u64 = 32 << 20;
/// How much black lies over a picture whose theme does not say it.
const VEIL: f32 = 0.55;

type Pixels = (u32, u32, Vec<u8>);
#[derive(Default)]
pub struct Picture {
    name: Option<&'static str>,
    coming: Option<mpsc::Receiver<Option<Pixels>>>,
    /// The picture, its width for its height, and when it came.
    here: Option<(ImageId, f32, f64)>,
}

/// Whether this can be the name of a picture next to the theme, and nothing elsewhere.
pub fn is_name(s: &str) -> bool {
    let plain = s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b));
    let kind = s.rsplit_once('.').is_some_and(|(name, end)| !name.is_empty() && ["jpg", "jpeg", "png", "webp"].iter().any(|k| end.eq_ignore_ascii_case(k)));
    plain && kind && s.len() <= 80 && !s.starts_with('.')
}
fn read(path: &Path) -> Option<Pixels> {
    std::fs::metadata(path).ok().filter(|m| m.is_file() && m.len() <= MOST_BYTES)?;
    let image = image::load_from_memory(&std::fs::read(path).ok()?).ok()?;
    let image = if image.width().max(image.height()) > MOST { image.resize(MOST, MOST, image::imageops::FilterType::Triangle) } else { image };
    let image = image.into_rgba8();
    Some((image.width(), image.height(), image.into_raw()))
}
/// The part of a picture that fills `a` without changing its shape.
fn cover(aspect: f32, a: Rect) -> Rect {
    let k = a.width() / a.height().max(1.) / aspect.max(0.01);
    let (w, h) = if k < 1. { (k, 1.) } else { (1., 1. / k) };
    rect((1. - w) * 0.5, (1. - h) * 0.5, w, h)
}

impl Desk {
    /// Draws the picture of the theme over the whole window, if it has one.
    pub fn theme_picture(&mut self, ctx: &mut Context) {
        let name = css::active().bg_image;
        let p = &mut self.picture;
        if p.name != name {
            p.name = name;
            if let Some((old, ..)) = p.here.take() {
                ctx.remove_image(old)
            }
            css::set_picture_missing(false);
            p.coming = name.map(|name| {
                let (tx, rx) = mpsc::channel();
                let path = themes::folder().join(name);
                std::thread::spawn(move || tx.send(read(&path)));
                rx
            });
        }
        if let Some(rx) = &p.coming {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => ctx.request_repaint_after(Duration::from_millis(16)),
                Ok(Some((w, h, pixels))) => {
                    p.here = Some((ctx.add_image(w, h, pixels), w as f32 / h as f32, ctx.time));
                    p.coming = None
                }
                _ => {
                    // Without it the panels are as solid as always.
                    css::set_picture_missing(true);
                    p.coming = None;
                    ctx.request_repaint()
                }
            }
        }
        let Some((id, aspect, since)) = p.here else { return };
        let t = if ctx.theme.reduce_motion { 1. } else { ((ctx.time - since) * 3.).clamp(0., 1.) as f32 };
        if t < 1. {
            ctx.request_repaint()
        }
        let s = ctx.screen;
        let veil = css::active().bg_overlay_opacity.unwrap_or(VEIL);
        let mut p = ctx.background();
        p.image(s, 0., id, cover(aspect, s), Color::white(t));
        p.fill(s, 0., Color::black(veil * t))
    }
}

/// The light line around what lies on the picture.
pub fn rim(p: &mut Painter<'_>, a: Rect, corner: impl Into<Corner>) {
    if css::see_through() {
        p.stroke(a, corner, 1., css::active().surface_border.unwrap_or(Color::white(0.2)))
    }
}
/// Clear glass over the picture, that bends it at its edge.
pub fn lens() -> Material {
    Material {
        refraction: 46.,
        depth: 30.,
        outer_refraction: 0.,
        dispersion: 0.04,
        blur: 5.,
        dark_range: (0.035, 0.92),
        saturation: 1.,
        shadow: 0.,
        glass_tint_response: 0.,
        ..Material::THICK
    }
}
/// Glass that hides what is behind it, for panels full of small things.
pub fn frost() -> Material {
    Material { refraction: 20., blur: 30., dark_range: (0.08, 0.7), tint: Some(Color::hex(0x5a6488).fade(0.22)), ..lens() }
}
/// A part of a page that is a piece of glass of its own.
pub fn plate(ui: &mut Ui, key: &'static str, a: Rect, r: f32) {
    if css::see_through() && a.intersects(&ui.clip) {
        let id = ui.make_id(key);
        ui.glass(id, a, Corner::Radius(r), lens(), false);
        rim(&mut ui.painter(), a, r)
    }
}

#[test]
fn a_picture_fills_the_window_in_its_own_shape() {
    let wide = cover(2., rect(0., 0., 100., 100.));
    assert_eq!((wide.width(), wide.height(), wide.left()), (0.5, 1., 0.25));
    let tall = cover(0.5, rect(0., 0., 100., 100.));
    assert_eq!((tall.width(), tall.height(), tall.top()), (1., 0.5, 0.25));
}
#[test]
fn a_picture_lies_next_to_its_theme() {
    for good in ["2b.jpg", "my-wall_2.PNG", "a.webp"] {
        assert!(is_name(good), "{good}")
    }
    for bad in ["", ".jpg", "../a.jpg", "a/b.jpg", "c:\\a.jpg", "https://x.org/a.jpg", "a.svg", "session.json"] {
        assert!(!is_name(bad), "{bad}")
    }
}
#[test]
fn a_theme_with_a_picture_is_see_through() {
    let read = |css: &str| css::parse_css_with_stats(css).0;
    let t = read(":root { --bg-image: url(\"wall.jpg\"); --surface-bg: rgba(255, 255, 255, 0.02) }");
    assert_eq!(t.bg_image, Some("wall.jpg"));
    assert_eq!(read(":root { --bg-image: url(\"https://x.org/wall.jpg\") }").bg_image, None);
    let shown = css::resolve_in(t, Skin::Spotify);
    assert!(shown.panel.unwrap().a < 0.1 && shown.surface_bg.unwrap().a < 0.2);
    let solid = css::resolve_in(css::CustomTheme { bg_image: None, ..t }, Skin::Spotify);
    assert!(solid.panel.unwrap().a > 0.99, "without one the panels stay as they were");
}
