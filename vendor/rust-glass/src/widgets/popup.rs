//! Popups and tooltips. A popup grows out of the control that opened it.

use crate::animation::{POINTS, Spring, SpringRect, Tuning};
use crate::context::{Context, Id, Order, Response, Sense};
use crate::geometry::{Rect, Vec2, lerp, smoothstep, vec2};
use crate::input::Key;
use crate::material::{Corner, Glass, Material};
use crate::paint::{FLAT_RADIUS, Feather, Painter};
use crate::text::{TextStyle, Weight};
use crate::ui::Ui;

#[derive(Clone, Copy, Default)]
struct PopupState {
    shape: SpringRect,
    t: Spring,
    live: bool,
    anchor: Vec2,
    /// Where it goes when it is open.
    place: Vec2,
    /// Frame in which it opened, so the opening click does not close it.
    born: u64,
    /// The last frame that drew it, and whether it was open there.
    seen: (u64, bool),
    /// How far the glass has formed, 0 to 1. It stays formed until it is gone.
    formed: f32,
    /// How much of the control the glass of the popup covers, 0 to 1.
    cover: f32,
    /// How much of the content shows.
    show: f32,
    /// What keeps the first words of a closing popup at the edge of its glass.
    slack: Vec2,
}

/// What a popup grows out of. A rectangle is a [`PopupFrom::Fill`] with the
/// corners of a capsule.
#[derive(Clone, Copy, Debug)]
pub enum PopupFrom {
    /// The glass of the control that opened it. The popup takes that glass
    /// over: it starts with the shape, corners, material, light and press
    /// glow of the control and turns into the menu, then flows back into it
    /// when it closes. The control hides its own glass while
    /// [`popup_shown`] is `true`, so there is only ever one piece of glass.
    Glass {
        /// Shape of the control in this frame.
        rect: Rect,
        /// Corners of the control.
        corner: Corner,
        /// Material of the control's glass.
        material: Material,
        /// Darkness of the control's glass, from its
        /// [`Backdrop`](crate::context::Backdrop).
        darkness: f32,
        /// Press glow of the control, see
        /// [`PressEffect::glow`](crate::widgets::press::PressEffect::glow).
        glow: Option<(Vec2, f32)>,
    },
    /// A control drawn as a fill, such as a button on a glass panel. The popup
    /// lifts the fill into glass as it sets off and flows back into it, and
    /// the control can fade its fill by [`popup_cover`] meanwhile.
    Fill {
        /// Shape of the control in this frame.
        rect: Rect,
        /// Corners of the control.
        corner: Corner,
    },
    /// A point, such as where a context menu was asked for. The popup grows
    /// out of nothing there and shrinks back into it.
    Point(Vec2),
}

impl From<Rect> for PopupFrom {
    fn from(rect: Rect) -> Self {
        PopupFrom::Fill { rect, corner: Corner::Capsule }
    }
}

impl PopupFrom {
    fn rect(&self) -> Rect {
        match *self {
            PopupFrom::Glass { rect, .. } | PopupFrom::Fill { rect, .. } => rect,
            PopupFrom::Point(p) => Rect::from_center_size(p, Vec2::splat(POINT_DROP)),
        }
    }
    fn corner(&self) -> Corner {
        match *self {
            PopupFrom::Glass { corner, .. } | PopupFrom::Fill { corner, .. } => corner,
            PopupFrom::Point(_) => Corner::Capsule,
        }
    }
}

/// The width that the items of the popup being drawn ask for.
pub(crate) fn widest() -> Id {
    Id::new("popup-widest")
}

/// How far a popup has formed, 0 to 1. The anchor fades out with it.
pub fn popup_progress(ctx: &mut Context, id: Id) -> f32 {
    let s: PopupState = ctx.get(id.with("popup"));
    if s.live { s.t.value.clamp(0.0, 1.0) } else { 0.0 }
}

/// How much of the control that opened the popup `id` its glass covers,
/// from 0 to 1. A control drawn as a fill fades its fill by one minus this,
/// so the fill lifts into the glass of the popup and comes back as it lands.
pub fn popup_cover(ctx: &mut Context, id: Id) -> f32 {
    let s: PopupState = ctx.get(id.with("popup"));
    if s.live { s.cover } else { 0.0 }
}

/// Returns `true` while the popup `id` is open or still on its way back.
/// A control whose glass the popup took over with [`PopupFrom::Glass`] hides
/// its own glass while this is `true`.
pub fn popup_shown(ctx: &mut Context, id: Id) -> bool {
    ctx.popup_open(id) || ctx.get::<PopupState>(id.with("popup")).live
}

/// Glass bubble that grows out of `from` while [`Context::popup_open`] is set
/// for `id`, and flows back when it closes. `width` is the width of the open
/// popup, which grows for a longer [`MenuItem`](crate::widgets::menu::MenuItem),
/// and `f` draws its content.
pub fn popup(ctx: &mut Context, id: Id, from: impl Into<PopupFrom>, width: f32, f: impl FnOnce(&mut Ui)) {
    popup_at(ctx, id, from, None, width, f)
}

/// Like [`popup`], but its top left corner goes to `at`. Use it where the bubble would cover what
/// its choices change.
pub fn popup_at(
    ctx: &mut Context,
    id: Id,
    from: impl Into<PopupFrom>,
    at: Option<Vec2>,
    width: f32,
    f: impl FnOnce(&mut Ui),
) {
    let from = from.into();
    let key = id.with("popup");
    let s: PopupState = ctx.get(key);
    // One that was left open on a page that is gone starts over, and so does one from a point that
    // was asked for again elsewhere.
    let moved = matches!(from, PopupFrom::Point(_)) && from.rect().min != s.anchor;
    if s.live && (ctx.popup_left(id, s.seen) || moved) {
        ctx.set(key, PopupState::default());
    }
    let open = ctx.popup_open(id);
    let known: Vec2 = ctx.get(key.with("size"));
    let size = if known == Vec2::ZERO { vec2(width, 60.0) } else { known };
    let full = match at {
        Some(at) => Rect::from_min_size(at, size).clamp_inside(ctx.screen.shrink(8.0)),
        None => place(from.rect(), size, ctx.screen),
    };
    let mut used = size;
    ctx.set(widest(), 0.0f32);
    let shape = Bubble { id: key, from, full, open, pad: PAD }.show(ctx, |ui| {
        ui.max_rect.max.y = 1.0e5;
        ui.spacing = GAP;
        f(ui);
        let width = width.max(ui.ctx.get::<f32>(widest()) + 2.0 * PAD).min(ui.ctx.screen.width() - 16.0);
        used = vec2(width, ui.used().height() + 2.0 * PAD);
    });
    let Some(shape) = shape else { return };
    if (used - known).length() > 0.5 {
        ctx.set(key.with("size"), used);
        ctx.request_repaint();
    }
    let s: PopupState = ctx.get(key);
    let young = ctx.frame <= s.born + 1;
    if open && !young {
        // The control may be at some distance. What lies between them belongs to neither.
        if ctx.pressed_outside(shape) && ctx.pressed_outside(from.rect()) {
            ctx.dismiss_popup(id);
        } else if ctx.input.take_key(Key::Escape) {
            ctx.set_popup(id, false);
        }
    }
}

/// Glass that grows out of a control or a point to `full` while it is `open`, and flows back when it
/// closes. Every popup is one, and so can be a menu that knows its size.
///
/// All its edges move together, so a corner that it shares with the control stays where it is.
pub struct Bubble {
    /// Keeps its motion. A new one starts at the control.
    pub id: Id,
    /// The control or the point it comes from.
    pub from: PopupFrom,
    /// Where it ends up.
    pub full: Rect,
    /// Whether it grows and stays, or goes.
    pub open: bool,
    /// Room between the edge and the content.
    pub pad: f32,
}

impl Bubble {
    /// Lays `f` out in `full`. One that closes is only a picture and takes no input. Returns where
    /// the glass is by now, or `None` once it is gone.
    pub fn show(self, ctx: &mut Context, f: impl FnOnce(&mut Ui)) -> Option<Rect> {
        let Bubble { id: key, from, full, open, pad } = self;
        let mut s: PopupState = ctx.get(key);
        if !open && !s.live {
            return None;
        }
        let anchor = from.rect();
        if !s.live {
            s = PopupState {
                shape: SpringRect::new(anchor),
                t: Spring::new(0.0),
                live: true,
                anchor: anchor.min,
                place: full.min,
                born: ctx.frame,
                ..PopupState::default()
            };
        }
        s.seen = (ctx.frame, open);
        let flat = ctx.theme.flat.is_some();
        // Stay glued to an anchor that scrolls or moves with its window. An open popup goes along
        // only as far as its place does, so one that keeps to its place stands still.
        let (mut carried, went) = (anchor.min - s.anchor, full.min - s.place);
        (s.anchor, s.place) = (anchor.min, full.min);
        if open {
            carried = vec2(along(carried.x, went.x), along(carried.y, went.y))
        }
        s.shape.center.x.value += carried.x;
        s.shape.center.y.value += carried.y;
        let before = s.shape.rect();
        let dt = ctx.dt;
        // In the frame it opens the popup measures its content and the glass
        // stays as the control, pressed. It sets off in the next frame towards
        // its real size, so it never turns towards a new shape halfway.
        let mut moving = open && ctx.frame == s.born;
        if !moving {
            let way = ctx.tuning(match (open, flat) {
                (true, false) => GROW,
                (true, true) => UNFOLD,
                (false, _) => SHRINK,
            });
            moving = s.shape.step_within(if open { full } else { anchor }, way, way, dt, POINTS);
        }
        moving |= s.t.step(open as u32 as f32, ctx.tuning(Tuning::new(if open { 0.30 } else { 0.24 }, 1.0)), dt);
        let shape = s.shape.rect();
        s.slack = if open {
            s.slack * (-dt / 0.05).exp()
        } else {
            s.slack + (shape.min - before.min) - (shape.center() - before.center()) * FOLLOW
        };
        // A closing popup is gone once it is back in the shape of the control,
        // so the control's own glass or fill takes its place without a jump.
        let home = apart(shape, anchor);
        let takes_over = !matches!(from, PopupFrom::Point(_));
        if !open && (!moving || home < 0.5) {
            s.live = false;
            ctx.request_repaint();
            // The control decided earlier in this frame to leave its glass to the
            // popup, so glass taken over from it is drawn once more. It takes the
            // glass back from the next frame on.
            if !takes_over {
                ctx.set(key, s);
                return None;
            }
        }
        if moving {
            ctx.request_repaint();
        }
        let t = s.t.value.clamp(0.0, 1.0);
        let layer = ctx.layer(key, Order::Popup);
        // While it flows back, the control it lands on can be pressed again.
        if open || !anchor.contains(ctx.pointer_or(anchor.min - Vec2::splat(1.0))) {
            ctx.interact(key.with("block"), shape, Rect::EVERYTHING, layer, Sense::Hover);
        }

        // The corners turn from those of the control, at its size, into the
        // rounded corners of a menu, and the material with them. Both go by the
        // way the glass has come, so it has the look of the control again
        // exactly when it is back.
        let all = apart(full, anchor).max(1.0);
        let way = (home / all).min(1.0);
        let k = smoothstep(0.0, 1.0, way);
        let (radius, power) = from.corner().resolve(anchor.size());
        let settled = Corner::Radius(if flat { FLAT_RADIUS } else { 22.0 });
        let corner = Corner::Exact { radius, power }.blend(settled, k, shape.size());
        // Glass from a control covers it at once and leaves it only as it lands,
        // so control and popup never show as two pieces. A fill is lifted into
        // glass in the first frames. Going back, the glass dissolves on the last
        // stretch while it still moves, and the control comes through it sharp.
        if open {
            let formed = s.formed.max(match from {
                PopupFrom::Glass { .. } => 1.0,
                PopupFrom::Fill { .. } => smoothstep(0.0, 0.12, t),
                PopupFrom::Point(_) => popup_presence(t),
            });
            // One that opens again on its way back takes a moment to cover the control.
            s.cover = if s.cover < s.formed { (s.cover + dt / 0.08).min(formed) } else { formed };
            s.formed = formed;
        } else if !matches!(from, PopupFrom::Glass { .. }) {
            s.cover = s.cover.min(smoothstep(0.5, LANDING.min(all * 0.5), home));
        }
        // The content comes with the glass, and goes with it.
        s.show = if open { s.show.max(smoothstep(0.30, 0.85, t)) } else { s.show.min(smoothstep(0.08, 0.60, way)) };
        ctx.set(key, s);
        let opacity = if s.formed > 0.0 { s.cover / s.formed } else { 0.0 };
        let (from_material, lent) = match from {
            PopupFrom::Glass { material, darkness, glow, .. } => (material, Some((darkness, glow))),
            _ => (ctx.theme.regular, None),
        };
        let mut g = Glass::new(shape, corner, from_material.lerp(&ctx.theme.thick.over_text(), k)).presence(s.formed).opacity(opacity);
        let mut a = ctx.prepare_glass(key, &mut g, false);
        if let Some((darkness, glow)) = lent {
            a.darkness = lerp(darkness, a.darkness, k);
            g.darkness = a.darkness;
            g.glow = glow;
        }
        ctx.painter(layer, Rect::EVERYTHING).glass(&g);

        // Content is laid out at full size and revealed as the bubble opens,
        // inside the rounded shape of the bubble.
        let (radius, power) = corner.resolve(shape.size());
        let inside = Corner::Exact { radius: (radius - Vec2::splat(1.0)).max(Vec2::ZERO), power };
        if open || s.show > 0.01 {
            let clip = shape.shrink(1.0);
            let mask = ctx.painter(layer, Rect::EVERYTHING).add_mask(clip, inside, false, Feather::default());
            // The content waits near its place and comes along with the glass. On the way
            // back it goes with the corner it starts at, so no word loses its beginning.
            let offset = (shape.center() - full.center()) * FOLLOW + s.slack;
            let mut ui = Ui::new(ctx, layer, key, full.translate(offset).shrink(pad));
            ui.clip = clip;
            ui.mask = mask;
            ui.opacity = s.show;
            ui.surface = a.surface();
            let ghost = ui.ctx.ghost;
            ui.ctx.ghost |= !open;
            f(&mut ui);
            ui.ctx.ghost = ghost;
        }
        // What is under the bubble melts into it as it starts to form, and the
        // content comes into focus as it opens. There is no blur at either end,
        // so the label of the control is sharp in the first frame and again in
        // the frame the control takes its glass back.
        let t = if open { t } else { way };
        let blur = BLUR_WHILE_FORMING * smoothstep(0.0, 0.25, t) * (1.0 - smoothstep(0.30, 0.95, t));
        forming_blur(&mut ctx.painter(layer, Rect::EVERYTHING), shape.shrink(1.0), inside, blur, s.cover);
        Some(shape)
    }
}

/// The part of the way `a` that `b` goes as well.
fn along(a: f32, b: f32) -> f32 {
    if a * b <= 0.0 { 0.0 } else { a.abs().min(b.abs()).copysign(a) }
}

/// How far the edge that has the longest way from `a` to `b` has to go.
fn apart(a: Rect, b: Rect) -> f32 {
    let d = (a.min - b.min).abs().max((a.max - b.max).abs());
    d.x.max(d.y)
}

/// Room between the edge of a popup and its content, and between the lines in it.
pub(crate) const PAD: f32 = 8.0;
pub(crate) const GAP: f32 = 2.0;

/// How the glass of a popup opens, with a give of about a hundredth of the way.
const GROW: Tuning = Tuning::new(0.38, 0.82);

/// How a popup opens in a theme without glass.
const UNFOLD: Tuning = Tuning::new(0.30, 0.95);

/// How a popup goes back. It arrives without a bounce, or the control would give it.
const SHRINK: Tuning = Tuning::new(0.32, 1.0);

/// The share of the way of the glass that its content goes along.
const FOLLOW: f32 = 0.4;

/// The last stretch of a popup that goes back, in points. The control takes over there.
const LANDING: f32 = 40.0;

/// Size of the drop a popup from a point grows out of, in points.
const POINT_DROP: f32 = 22.0;

/// Blur radius of the content of an overlay that has just started to form.
pub(crate) const BLUR_WHILE_FORMING: f32 = 10.0;

/// How present the glass of a popup is at progress `t`. A menu button fades
/// its own glass with `1 - popup_presence(t)`.
pub(crate) fn popup_presence(t: f32) -> f32 {
    smoothstep(0.0, 0.4, t)
}

/// Blurs what is under `rect` by `radius`, mixed in at `presence`, so the
/// blur of an overlay fades out together with the overlay.
pub(crate) fn forming_blur(p: &mut Painter, rect: Rect, corner: Corner, radius: f32, presence: f32) {
    if radius < 0.5 || presence <= 0.001 {
        return;
    }
    let opacity = std::mem::replace(&mut p.opacity, 1.0);
    p.glass(&Glass::new(rect, corner, Material::blur(radius)).presence(presence));
    p.opacity = opacity;
}

/// Below the anchor if it fits, otherwise above, always inside the screen.
pub fn place(anchor: Rect, size: Vec2, screen: Rect) -> Rect {
    let below = anchor.max.y + 6.0 + size.y <= screen.max.y - 8.0;
    let y = if below || anchor.min.y - size.y < 8.0 { anchor.min.y } else { anchor.max.y - size.y };
    let x = if anchor.center().x > screen.center().x { anchor.max.x - size.x } else { anchor.min.x };
    Rect::from_min_size(vec2(x, y), size).clamp_inside(screen.shrink(8.0))
}

/// Shows `text` in a small bubble above `anchor` after the pointer rests on
/// it. Call it every frame the anchor is hovered.
pub fn tooltip(ctx: &mut Context, id: Id, anchor: Rect, text: &str) {
    if text.is_empty() {
        return;
    }
    let key = id.with("tooltip");
    #[derive(Clone, Copy, Default)]
    struct Since {
        t: f64,
        frame: u64,
    }
    let mut s: Since = ctx.get(key);
    if s.frame + 1 < ctx.frame {
        s.t = ctx.time;
    }
    s.frame = ctx.frame;
    if ctx.input.down {
        // A press dismisses the hint and restarts its delay once released.
        s.t = ctx.time;
        ctx.set(key, s);
        return;
    }
    ctx.set(key, s);
    let since = ctx.time - s.t - 0.45;
    if since <= 0.0 {
        // Nothing moves until the wait is over.
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(0.001 - since));
        return;
    }
    let t = (since / 0.16).min(1.0) as f32;
    if t < 1.0 {
        ctx.request_repaint();
    }
    let l = ctx.text.layout(text, &TextStyle::new(12.0).weight(Weight::Medium));
    let size = l.size + vec2(22.0, 13.0);
    let mut c = vec2(anchor.center().x, anchor.min.y - 8.0 - size.y * 0.5);
    if c.y - size.y * 0.5 < 6.0 {
        c.y = anchor.max.y + 8.0 + size.y * 0.5;
    }
    let r = Rect::from_center_size(c, size).clamp_inside(ctx.screen.shrink(6.0));
    let e = smoothstep(0.0, 1.0, t);
    let r = r.scale_from_center(0.9 + 0.1 * e, 0.9 + 0.1 * e);
    let layer = ctx.layer(Id::new("tooltip"), Order::Tooltip);
    let mut g = Glass::new(r, Corner::Capsule, ctx.theme.thick).presence(e);
    g.material.shadow_radius = 14.0;
    g.material.shadow_y = 5.0;
    let a = ctx.prepare_glass(key, &mut g, false);
    let mut p = ctx.painter(layer, Rect::EVERYTHING);
    p.glass(&g);
    p.text_centered(r, &l, a.surface().text_color().fade(e), 1.0);
}

impl Response {
    /// Show a tooltip while hovered.
    pub fn on_hover_text(self, ui: &mut Ui, text: &str) -> Response {
        if self.hovered {
            tooltip(ui.ctx, self.id, self.rect, text);
        }
        self
    }
}
