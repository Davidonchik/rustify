//! How the devices look in the Music version: every one on a plate of its own, and the one that is picked
//! goes to the top over the others. What they do is in `devices.rs`.
use super::*;
use connect::DeviceView;
use devices::icon_of;

/// Height of a device, and of an output.
pub const DEVICE: f32 = 58.;
const OUTPUT: f32 = 54.;

/// What a device or an output stands on. It gets as light as the one that is picked while the pointer is
/// on it.
pub fn plate(ui: &mut Ui, a: Rect, lit: f32) {
    ui.painter().fill(a, 15., Color::white(rust_glass::geometry::lerp(0.055, 0.16, lit.clamp(0., 1.))))
}
/// How a row goes to its new place when another one is picked, which comes to the top.
const MOVES: Tuning = Tuning::new(0.42, 1.);
fn moves(ui: &mut Ui, id: Id, y: f32) -> f32 {
    if ui.ctx.theme.reduce_motion { y } else { ui.ctx.animate(id.with("place"), y, MOVES) }
}
/// How much is seen of a row while the one that was picked goes over it.
fn passed(b: Rect, picked: Rect) -> f32 {
    let over = (b.bottom().min(picked.bottom()) - b.top().max(picked.top())) / b.height();
    1. - (over * 1.8).clamp(0., 1.)
}
/// The place of the device that plays, on its way to `top`.
fn picked(ui: &mut Ui, top: Rect, id: Id) -> Rect {
    top.translate(vec2(0., moves(ui, id, 0.)))
}

impl Desk {
    pub fn outputs_apple(&mut self, ui: &mut Ui) {
        let a = row(ui, OUTPUT);
        surface(ui, a, 16., 0.);
        ui.painter().icon(vec2(a.left() + 25., a.center().y), 23., Icon::Devices, accent_color());
        text_snug(ui, sub(a, 47., 0., a.width() - 96., OUTPUT), tr("This computer"), 16., Weight::Bold, WHITE);
        let Some(devices) = &self.v.outputs else {
            spinner(ui, ui.available().center(), 1.);
            return;
        };
        if self.extra.output.as_ref().is_some_and(|id| !devices.iter().any(|(d, _)| d == id)) {
            para(ui, tr("Output unavailable. Choose a connected device."))
        }
        let mut change = None;
        ScrollArea::new().id("outputs").fade(6., 20.).show(ui, |ui| {
            ui.spacing = 8.;
            let mut rows: Vec<_> = std::iter::once((None, tr("System default"))).chain(devices.iter().map(|(d, name)| (Some(d), name.as_str()))).collect();
            let mut places: Vec<Rect> = rows.iter().map(|_| row(ui, OUTPUT)).collect();
            // The one that is picked is at the top, and drawn over those it passes on its way.
            rows.sort_by_key(|(id, _)| self.extra.output.as_ref() != *id);
            let top = places[0].top();
            for ((id, _), b) in rows.iter().zip(&mut places) {
                let key = ui.make_id(("output", id));
                *b = rect(b.left(), top + moves(ui, key, b.top() - top), b.width(), b.height())
            }
            rows.reverse();
            places.reverse();
            let first = places[places.len() - 1];
            let seen = ui.opacity;
            for ((id, name), b) in rows.into_iter().zip(places) {
                let on = self.extra.output.as_ref() == id;
                ui.opacity = seen * if b != first { passed(b, first) } else { 1. };
                let (r, h) = hit(ui, id, b, name);
                let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SMOOTH).clamp(0., 1.);
                plate(ui, b, h.max(t));
                text(ui, sub(b, 16., 0., b.width() - 32., OUTPUT), name, 14., Weight::Semibold, WHITE.lerp(accent_color(), t));
                if r.hovered {
                    tooltip(ui.ctx, r.id, b, name)
                }
                if r.clicked() && !on {
                    change = Some(id.cloned())
                }
            }
            ui.opacity = seen
        });
        if let Some(output) = change {
            self.pick_output(output)
        }
    }
    /// The device that plays. It is drawn after the others, over those that it passes on its way to `top`.
    pub fn active_apple(&mut self, ui: &mut Ui, top: Rect, dev: &DeviceView) {
        let id = ui.make_id(("connect-row", &dev.id));
        let b = picked(ui, top, id);
        // It was as light already, below the pointer.
        ui.ctx.set(id.with("lit"), Spring::new(1.));
        plate(ui, b, 1.);
        // As large as the other devices below it.
        ui.painter().icon(vec2(b.left() + 33., b.center().y), 28., icon_of(dev.kind), WHITE);
        let w = b.width() - 80.;
        text(ui, sub(b, 64., 5., w, 24.), self.extra.device_name(dev), 15.5, Weight::Semibold, WHITE);
        text(ui, sub(b, 64., 29., w, 20.), &dev.subtitle(), 12.5, Weight::Regular, WHITE.fade(0.75))
    }
    /// The devices that do not play. Returns the one that was chosen to.
    pub fn others_apple(&mut self, ui: &mut Ui, snap: &connect::ConnectState, active: &DeviceView, top: Rect) -> Option<String> {
        let others = self.v.connect_others.clone();
        if others.is_empty() {
            return None;
        }
        let id = ui.make_id(("connect-row", &active.id));
        let first = picked(ui, top, id);
        let a = row(ui, 26.);
        text(ui, sub(a, 4., 4., a.width() - 8., 22.), tr("Other devices"), 12., Weight::Semibold, MUTED);
        let mut target = None;
        let seen = ui.opacity;
        for dev in &others {
            let b = row(ui, DEVICE);
            let pending = self.v.connect_pending.as_ref().is_some_and(|(id, _)| *id == dev.id);
            let ready = devices::ready(snap, dev);
            let id = ui.make_id(("connect-row", &dev.id));
            let b = rect(b.left(), top.top() + moves(ui, id, b.top() - top.top()), b.width(), b.height());
            ui.opacity = seen * passed(b, first);
            let sel = ui.ctx.animate_bool(id.with("sel"), pending, Tuning::new(0.34, 0.88)).clamp(0., 1.);
            let spin = ui.ctx.animate_bool(id.with("spin"), pending, Tuning::SMOOTH).clamp(0., 1.);
            let name = self.extra.device_name(dev).to_owned();
            let (r, h) = hit(ui, ("connect-device", &dev.id), b, &name);
            // Next to what is at the end of the line.
            let end = if dev.is_offline { 88. } else { 16. + 32. * spin };
            let aside = self.renaming(ui, b, dev, end);
            let words = b.width() - 64. - end - if dev.is_self { 0. } else { 36. };
            let h = if ready { h } else { h * 0.35 };
            // One that played until now gets darker on its way down.
            let lit = ui.ctx.animate(id.with("lit"), 0., MOVES);
            plate(ui, b, h.max(sel).max(lit));
            aside.draw(ui, b, |ui, b| {
                let c = if dev.is_offline { FAINT } else { muted_color().lerp(WHITE, h) };
                ui.painter().icon(vec2(b.left() + 33., b.center().y), 28., icon_of(dev.kind), c.lerp(WHITE, sel));
                let c = if dev.is_offline { MUTED } else { WHITE };
                text(ui, sub(b, 64., 5., words, 24.), &name, 15.5, Weight::Semibold, c.lerp(WHITE, sel));
                text(ui, sub(b, 64., 29., words, 20.), &dev.subtitle(), 12.5, Weight::Regular, muted_color().lerp(WHITE, sel * 0.75))
            });
            if !dev.is_self {
                self.rename_device(ui, b, dev, end, aside)
            }
            if spin > 0.01 {
                spinner(ui, vec2(b.right() - 28., b.center().y), 0.9 * spin)
            }
            if dev.is_offline && spin < 0.99 {
                let old = ui.opacity;
                ui.opacity *= (1. - spin) * aside.shown;
                center(ui, sub(b, b.width() - 86., 0., 74., DEVICE), tr("Offline"), 12., Weight::Medium, FAINT);
                ui.opacity = old
            }
            if r.clicked() && !pending && aside.t < 0.01 && devices::can_go(ui, snap, dev) {
                target = Some(dev.id.clone())
            }
        }
        ui.opacity = seen;
        target
    }
}
