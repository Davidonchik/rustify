//! Popups and tooltips. A popup grows out of the control that opened it.

use crate::animation::{Flow, Liquid, POINTS, Spring, Tuning};
use crate::context::{Context, Id, Order, Response, Sense};
use crate::geometry::{Rect, Vec2, lerp, smoothstep, vec2};
use crate::input::Key;
use crate::material::{Corner, Glass, Material};
use crate::paint::{FLAT_RADIUS, Feather, Painter};
use crate::text::{TextStyle, Weight};
use crate::ui::Ui;

#[derive(Clone, Copy, Default)]
struct PopupState {
    shape: Liquid,
    t: Spring,
    live: bool,
    anchor: Vec2,
    /// Frame in which it opened, so the opening click does not close it.
    born: u64,
    /// The last frame that drew it, and whether it was open there.
    seen: (u64, bool),
    /// How much of the control the glass of the popup covers, 0 to 1.
    cover: f32,
    /// The glass of the control is pinching into the drop the popup grows
    /// out of.
    pinching: bool,
    /// The drop the popup grows out of, placed as it sets off. It stays put
    /// while the press of the control still moves.
    drop: Rect,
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
            PopupFrom::Point(p) => Rect::from_center_size(p, Vec2::ZERO),
        }
    }
    fn corner(&self) -> Corner {
        match *self {
            PopupFrom::Glass { corner, .. } | PopupFrom::Fill { corner, .. } => corner,
            PopupFrom::Point(_) => Corner::Capsule,
        }
    }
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
/// popup, and `f` draws its content.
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
    let moved = matches!(from, PopupFrom::Point(p) if p != s.anchor);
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
    let shape = Bubble { id: key, from, full, open, pad: 8.0 }.show(ctx, |ui| {
        ui.max_rect.max.y = 1.0e5;
        ui.spacing = 2.0;
        f(ui);
        used = vec2(width, ui.used().height() + 16.0);
    });
    let Some(shape) = shape else { return };
    if (used - known).length() > 0.5 {
        ctx.set(key.with("size"), used);
        ctx.request_repaint();
    }
    let s: PopupState = ctx.get(key);
    let young = ctx.frame <= s.born + 1;
    if open && !young {
        let outside = ctx.pressed_outside(shape.union(from.rect()));
        if outside || ctx.input.take_key(Key::Escape) {
            ctx.set_popup(id, false);
        }
    }
}

/// Glass that grows out of a control or a point to `full` while it is `open`, and flows back when it
/// closes. Every popup is one, and so can be a menu that knows its size.
///
/// The glass of the control first pinches into a small round drop, and the bubble grows out of that
/// drop, as menus do on iOS 27.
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
        if !s.live {
            s = PopupState {
                shape: Liquid::new(from.rect()),
                t: Spring::new(0.0),
                live: true,
                anchor: from.rect().min,
                born: ctx.frame,
                drop: seed(from, full),
                ..PopupState::default()
            };
            if let PopupFrom::Point(_) = from {
                s.shape.set(s.drop);
            }
        }
        s.seen = (ctx.frame, open);
        let flat = ctx.theme.flat.is_some();
        // Stay glued to an anchor that scrolls or moves with its window.
        let carried = from.rect().min - s.anchor;
        s.anchor = from.rect().min;
        if carried != Vec2::ZERO {
            s.shape.translate(carried);
            s.drop = s.drop.translate(carried);
        }
        let dt = ctx.dt;
        // In the frame it opens the popup measures its content and the glass
        // stays as the control, pressed. It sets off in the next frame towards
        // its real size, so it never turns towards a new shape halfway.
        let measuring = open && ctx.frame == s.born;
        if open && ctx.frame == s.born + 1 {
            // The size of the popup is known now, and so where its drop sits.
            s.drop = seed(from, full);
            match from {
                // A point has no glass to pour from: the drop appears there and
                // fades in.
                PopupFrom::Point(_) => s.shape.set(s.drop),
                // The glass of the control pinches into the drop first. A plain
                // surface just unfolds.
                _ => s.pinching = !flat,
            }
        }
        s.pinching &= open;
        // A popup from a point closes back into its drop, and one from a
        // control flows back into the control.
        let anchor = match from {
            PopupFrom::Point(_) => s.drop,
            _ => from.rect(),
        };
        let mut moving = measuring;
        if measuring {
        } else if s.pinching {
            // Once the drop is formed, it swells round and stretches into the
            // popup.
            s.pinching = s.shape.step_within(s.drop, Flow::GROW, ctx.flow(Flow::PINCH), dt, 0.5);
            moving = true;
        } else {
            let target = if open { full } else { anchor };
            // On the way home it rounds up, drains and lands with a small give.
            let (grow, shrink) = if flat { (UNFOLD, UNFOLD) } else { (Flow::GROW, Flow::SHRINK) };
            moving |= s.shape.step_within(target, ctx.flow(grow), ctx.flow(shrink), dt, POINTS);
        }
        // The popup only starts to form once its drop is there: while the glass
        // pinches, the label of the control fades but no content shows yet.
        let goal = if s.pinching { PINCHED } else { open as u32 as f32 };
        moving |= s.t.step(goal, ctx.tuning(Tuning::new(if open { 0.30 } else { 0.24 }, 1.0)), dt);
        let shape = s.shape.rect();
        // A closing popup is gone once it is back. Glass that took over a
        // control is handed back once it has the shape of the control again, so
        // the control's own glass or fill takes its place without a jump. Glass
        // from a point is gone once it has faded out, even if its shape is still
        // a fraction of a point from it.
        let home = (shape.min - anchor.min).abs().max((shape.max - anchor.max).abs());
        let home = home.x.max(home.y);
        let takes_over = !matches!(from, PopupFrom::Point(_));
        let back =
            if takes_over { home < 1.0 && s.shape.speed() < 20.0 && s.t.value < 0.05 } else { s.t.value < 0.01 };
        if !open && (!moving || back) {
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
        // rounded corners of a menu. While the glass flows it is a capsule: round
        // ends and straight sides, never an oval, as iOS menus are on their way.
        // It takes on its corners as it settles.
        let k = smoothstep(0.0, 1.0, t);
        let corner = if flat {
            // A plain surface goes from the corners of the control straight to its own.
            let (radius, power) = from.corner().resolve(from.rect().size());
            Corner::Exact { radius, power }.blend(Corner::Radius(FLAT_RADIUS), k, shape.size())
        } else {
            let settled = from.corner().blend(Corner::Radius(22.0), k, shape.size());
            settled.blend(Corner::Capsule, s.shape.unsettled(), shape.size())
        };
        // Glass from a control covers it at once and leaves it only as it lands,
        // so control and popup never show as two pieces. A fill is lifted into
        // glass in the first frames, and comes back over the last points.
        s.cover = match from {
            PopupFrom::Glass { .. } => 1.0,
            PopupFrom::Fill { .. } if open => s.cover.max(smoothstep(0.0, 0.12, t)),
            PopupFrom::Fill { .. } => s.cover.min(smoothstep(1.0, 8.0, home)),
            PopupFrom::Point(_) => popup_presence(t),
        };
        ctx.set(key, s);
        let presence = s.cover;
        let (from_material, lent) = match from {
            PopupFrom::Glass { material, darkness, glow, .. } => (material, Some((darkness, glow))),
            _ => (ctx.theme.regular, None),
        };
        let mut g = Glass::new(shape, corner, from_material.lerp(&ctx.theme.thick, k)).presence(presence);
        let mut a = ctx.prepare_glass(key, &mut g, false);
        if let Some((darkness, glow)) = lent {
            a.darkness = lerp(darkness, a.darkness, k);
            g.darkness = a.darkness;
            g.glow = glow;
        }
        ctx.painter(layer, Rect::EVERYTHING).glass(&g);

        // Content is laid out at full size and revealed as the bubble opens,
        // inside the rounded shape of the bubble.
        let show = smoothstep(0.30, 0.85, t);
        let (radius, power) = corner.resolve(shape.size());
        let inside = Corner::Exact { radius: (radius - Vec2::splat(1.0)).max(Vec2::ZERO), power };
        if open || show > 0.01 {
            let clip = shape.shrink(1.0);
            let mask = ctx.painter(layer, Rect::EVERYTHING).add_mask(clip, inside, false, Feather::default());
            // The content waits at its place and shows through the glass as the
            // glass reaches it, drifting only a little with the drop.
            let offset = (shape.center() - full.center()) * 0.2;
            let mut ui = Ui::new(ctx, layer, key, full.translate(offset).shrink(pad));
            ui.clip = clip;
            ui.mask = mask;
            ui.opacity = show;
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
        let blur = BLUR_WHILE_FORMING * smoothstep(0.0, 0.25, t) * (1.0 - smoothstep(0.30, 0.95, t));
        forming_blur(&mut ctx.painter(layer, Rect::EVERYTHING), shape.shrink(1.0), inside, blur, presence);
        Some(shape)
    }
}

/// The round drop a popup grows out of. The glass of a control pinches into
/// a drop a little smaller than its short side, moved a little towards the
/// popup, so a long control never stretches into an oval on the way. At a
/// point, a small drop appears just inside the corner of the popup there.
fn seed(from: PopupFrom, popup: Rect) -> Rect {
    let (center, d) = match from {
        PopupFrom::Point(p) => {
            let toward = (popup.center() - p).normalized();
            (p + toward * POINT_DROP * 0.5, POINT_DROP)
        }
        _ => {
            let r = from.rect();
            let short = r.width().min(r.height());
            let toward = (popup.center() - r.center()).normalized();
            (r.center() + toward * short * SEED_SHIFT, short * SEED_SIZE)
        }
    };
    Rect::from_center_size(center, Vec2::splat(d))
}

/// How a popup moves in a theme without glass.
const UNFOLD: Flow =
    Flow { stretch: Tuning::new(0.30, 0.95), volume: Tuning::new(0.30, 0.95), drain: 0.0, kick: 0.0 };

/// How far a popup has formed, see [`popup_progress`], while the glass of
/// its control pinches into the drop it grows out of.
const PINCHED: f32 = 0.2;

/// Size of the drop a control pinches into, as a part of its short side.
const SEED_SIZE: f32 = 0.85;

/// How far the drop moves towards the popup, as a part of the short side.
const SEED_SHIFT: f32 = 0.2;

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
