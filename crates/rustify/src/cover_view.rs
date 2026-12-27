//! The cover of a page, large over a dark window. It leans towards the pointer and has a light on it, with
//! the numbers of Spotify (`cover-art-modal` in its files).

use super::*;

/// How far it leans under the pointer, and while it is held, in degrees.
const LEAN: [f32; 2] = [5., 10.];
const SCALE: [f32; 2] = [1.01, 1.02];
const GLARE: [f32; 2] = [0.3, 0.5];
/// How far away the eye is.
const EYE: f32 = 1000.;
/// The largest size, and the part of the window it may take with the button.
const LARGE: f32 = 640.;
const PART: f32 = 0.8;
const GAP: f32 = 24.;
const BUTTON: f32 = 48.;
/// How long it comes and goes, and how small it is at first.
const COMES: f64 = 0.3;
const SMALL: f32 = 0.6;
/// It follows the pointer in about 0.3 seconds.
const FOLLOWS: Tuning = Tuning::new(0.3, 1.);

pub struct CoverView {
    art: ImageSet,
    fallback: Icon,
    opened: f64,
    closing: Option<f64>,
}

impl Desk {
    pub fn open_cover(&mut self, ctx: &mut Context, art: &ImageSet, fallback: Icon) {
        self.v.cover_view = Some(CoverView { art: art.clone(), fallback, opened: ctx.time, closing: None });
        ctx.request_repaint()
    }
    /// Lets it go away. Returns whether it was there.
    pub fn close_cover(&mut self, now: f64) -> bool {
        match &mut self.v.cover_view {
            Some(v) if v.closing.is_none() => {
                v.closing = Some(now);
                true
            }
            _ => false,
        }
    }
    pub fn cover_view(&mut self, ctx: &mut Context) {
        let Some(v) = &self.v.cover_view else { return };
        let (art, fallback, opened, closing) = (v.art.clone(), v.fallback, v.opened, v.closing);
        let reduce = self.extra.reduce;
        let length = COMES;
        let t = match closing {
            Some(_) if reduce => 0.,
            None if reduce => 1.,
            Some(at) => 1. - stage::phase(ctx.time, at, length),
            None => stage::phase(ctx.time, opened, length),
        }
        .clamp(0., 1.);
        if closing.is_some() && t <= 0.001 {
            self.v.cover_view = None;
            return ctx.request_repaint();
        }
        if t < 1. {
            ctx.request_repaint()
        }
        let light = ctx.set_negative(false);
        let screen = ctx.screen;
        let z = (screen.width() * PART).min(screen.height() * PART - GAP - BUTTON).clamp(80., LARGE);
        let whole = Rect::from_center_size(screen.center(), vec2(z, z + GAP + BUTTON));
        let cover = rect(whole.left(), whole.top(), z, z);
        // It comes up from below and grows.
        let grown = rust_glass::geometry::lerp(SMALL, 1., t);
        let at = |a: Rect| {
            let mid = whole.center() + (a.center() - whole.center()) * grown + vec2(0., whole.height() * 0.25 * (1. - t));
            Rect::from_center_size(mid, a.size() * grown)
        };

        let layer = ctx.layer(Id::new("cover-view"), Order::Modal);
        let behind = ctx.interact(Id::new("cover-view-behind"), screen, screen, layer, Sense::Click);
        ctx.clear_focus_list();
        let on = ctx.interact(Id::new("cover-view-cover"), cover, screen, layer, Sense::Click);
        let button = Rect::from_center_size(vec2(whole.center().x, whole.bottom() - BUTTON * 0.5), vec2(ctx.measure(tr("Close"), 16., Weight::Bold).x + 32., BUTTON));
        let close = ctx.interact(Id::new("cover-view-close"), button, screen, layer, Sense::Click);
        ctx.focusable(close.id);

        // Where the pointer is on it, from -1 to 1 on both sides.
        let still = reduce || closing.is_some();
        let place = on.pointer.or(ctx.input.pointer).filter(|_| !still && (on.hovered || on.held));
        let held = on.held as usize;
        let to = place.map_or(Vec2::ZERO, |p| {
            let d = (p - cover.center()) / (z * 0.5);
            vec2(-d.y.clamp(-1., 1.), d.x.clamp(-1., 1.)) * LEAN[held]
        });
        let mut follow = |key: &str, to: f32| ctx.animate(Id::new(("cover-view", key, opened.to_bits())), to, FOLLOWS);
        let lean = vec2(follow("x", to.x), follow("y", to.y));
        let scale = follow("scale", if place.is_some() { SCALE[held] } else { 1. });
        let glare = follow("glare", if place.is_some() { GLARE[held] } else { 0. }).max(0.);
        if place.is_some() {
            ctx.cursor = rust_glass::context::Cursor::Pointer
        }

        let picture = self.art.picture(ctx, &self.jobs, &art, z, self.extra.artwork);
        let mut p = ctx.painter(layer, screen);
        // The window behind it loses its colors.
        let gray = Material { saturation: 0., ..Material::blur(0.5) };
        p.glass(&Glass::new(screen, 0., gray).presence(t));
        p.fill(screen, 0., Color::black(0.7 * t));
        let a = at(cover);
        let a = Rect::from_center_size(a.center(), a.size() * scale);
        p.shadow(a.translate(vec2(0., 16.)), 0., 26., Color::black(0.3 * t));
        match picture {
            Some((id, _, aspect, _)) => {
                let aspect = aspect.max(0.01);
                let part = if aspect > 1. { rect((1. - 1. / aspect) * 0.5, 0., 1. / aspect, 1.) } else { rect(0., (1. - aspect) * 0.5, 1., aspect) };
                p.leaning(a, id, part, Color::white(t), lean * (std::f32::consts::PI / 180.), EYE, LEAN[0].to_radians(), glare)
            }
            None => {
                p.fill(a, 0., Color::hex(0x2a2a2a).fade(t));
                p.icon(a.center(), z * 0.3, fallback, Color::white(0.5 * t))
            }
        }
        let label = ctx.layout_text(tr("Close"), &TextStyle::new(16.).weight(Weight::Bold));
        for (id, a, name) in [(on.id, cover, tr("Open cover")), (close.id, button, tr("Close"))] {
            if let Some(n) = ctx.access_node(id, rust_glass::accessibility::Role::Button, a, layer) {
                n.label(name);
            }
        }
        let lit = ctx.animate_bool(close.id.with("hover"), close.hovered, Tuning::SNAP).clamp(0., 1.);
        if close.hovered {
            ctx.cursor = rust_glass::context::Cursor::Pointer
        }
        ctx.painter(layer, screen).text_centered(at(button), &label, Color::white((0.92 + 0.08 * lit) * t), grown * (1. + 0.04 * lit));
        ctx.set_negative(light);

        if closing.is_none() && (behind.clicked() || close.clicked()) {
            let now = ctx.time;
            self.close_cover(now);
            ctx.request_repaint()
        }
    }
}
