//! Names the listener gives the devices of Connect. They stay on this computer: Spotify and the
//! devices themselves know nothing of them.
use super::*;
use connect::DeviceView;
use rust_glass::{geometry::smoothstep, paint::Feather};

/// Longer names fit nowhere.
const LONGEST: usize = 60;
/// Side of the pencil, and of the cross it becomes.
const PENCIL: f32 = 30.;

/// The device that gets a name right now.
#[derive(Default)]
pub struct Renaming {
    id: String,
    text: String,
    /// The field gets the keyboard in the next frame.
    focus: bool,
    /// The field had the keyboard in the last frame.
    typing: bool,
    /// Off while the field goes away.
    open: bool,
    /// The last frame that showed it.
    seen: u64,
}

impl Extras {
    pub fn device_name<'a>(&'a self, device: &'a DeviceView) -> &'a str {
        self.device_names.get(&device.id).unwrap_or(&device.name)
    }
    /// An empty name, or the one the device has anyway, takes the listener's own away.
    fn name_device(&mut self, device: &DeviceView, name: &str) {
        let name: String = name.trim().chars().take(LONGEST).collect();
        if name.is_empty() || name == device.name {
            self.device_names.remove(&device.id);
        } else {
            self.device_names.insert(device.id.clone(), name);
        }
    }
}

/// Where the words of a device are while its field opens: how far to the left they have gone, and
/// how much of them can still be seen.
#[derive(Clone, Copy)]
pub struct Aside {
    pub t: f32,
    gone: f32,
    pub shown: f32,
}
impl Aside {
    /// Draws the words of the line `a` where they are now. `draw` gets the line.
    pub fn draw(self, ui: &mut Ui, a: Rect, draw: impl FnOnce(&mut Ui, Rect)) {
        if self.shown <= 0.001 {
            return;
        }
        let (opacity, mask) = (ui.opacity, ui.mask);
        if self.gone > 0. {
            ui.opacity = opacity * self.shown;
            ui.mask = ui.painter().add_mask(a, 12., false, Feather { left: 12., ..Default::default() })
        }
        draw(ui, a.translate(vec2(-self.gone, 0.)));
        (ui.opacity, ui.mask) = (opacity, mask)
    }
}

impl Desk {
    /// Forgets a name that was being written when the devices were left.
    pub fn renaming_began(&mut self, ctx: &Context) {
        if self.v.renaming.as_ref().is_some_and(|r| r.seen + 2 < ctx.frame) {
            self.v.renaming = None
        }
    }
    /// Leaves the names as they are. Returns whether one was being written.
    pub fn stop_renaming(&mut self, ctx: &mut Context) -> bool {
        let Some(r) = self.v.renaming.as_mut().filter(|r| r.open) else { return false };
        r.open = false;
        ctx.set_focus(None);
        true
    }
    /// How far the field of a device is open in its line `a`, whose pencil is `end` from the right.
    pub fn renaming(&self, ui: &mut Ui, a: Rect, device: &DeviceView, end: f32) -> Aside {
        let open = self.v.renaming.as_ref().is_some_and(|r| r.open && r.id == device.id);
        let t = ui.ctx.animate_bool(ui.make_id(("rename", &device.id)), open, Tuning::new(0.36, 1.)).clamp(0., 1.);
        let ppp = ui.ctx.pixels_per_point;
        let gone = ((a.width() - end - PENCIL - 10.) * t * ppp).round() / ppp;
        Aside { t, gone, shown: 1. - smoothstep(0.1, 0.75, t) }
    }
    /// The pencil of a device. Pressed, it goes to the left after the name and becomes the cross that
    /// keeps the old one, and behind it grow the field and the button that saves.
    pub fn rename_device(&mut self, ui: &mut Ui, a: Rect, device: &DeviceView, end: f32, aside: Aside) {
        let Aside { t, gone, .. } = aside;
        let open = self.v.renaming.as_ref().is_some_and(|r| r.open && r.id == device.id);
        let pencil = sub(a, a.width() - end - PENCIL - gone, (a.height() - PENCIL) * 0.5, PENCIL, PENCIL);
        let near = self.over(ui, a) || ui.ctx.shows_focus(ui.make_id(("pencil", &device.id)));
        let near = ui.ctx.animate_bool(ui.make_id(("near", &device.id)), near, Tuning::SNAP).clamp(0., 1.);
        let opacity = ui.opacity;
        if near.max(t) > 0.01 {
            // One goes before the other comes.
            let half = t < 0.5;
            ui.opacity = opacity * near.max(smoothstep(0., 0.2, t)) * (2. * t - 1.).abs();
            let (i, label) = if half { (Icon::Pencil, tr("Rename")) } else { (Icon::Close, tr("Cancel")) };
            if icon(ui, ("pencil", &device.id), pencil, i, label, false) {
                if open {
                    self.stop_renaming(ui.ctx);
                } else {
                    let text = self.extra.device_name(device).to_owned();
                    self.v.renaming = Some(Renaming { id: device.id.clone(), text, focus: true, open: true, seen: ui.ctx.frame, ..Default::default() })
                }
            }
            ui.opacity = opacity
        }
        let Some(r) = self.v.renaming.as_mut().filter(|r| r.id == device.id) else { return };
        r.seen = ui.ctx.frame;
        if t <= 0.001 {
            if !r.open {
                self.v.renaming = None
            }
            return;
        }
        let height = 34.;
        let save = button_width(ui, tr("Save"), 13., 26., 0.);
        let save = sub(a, a.width() - 10. - save, (a.height() - height) * 0.5, save, height);
        let left = pencil.right() + 6.;
        let field = rect(left, save.top(), (save.left() - 8. - left).max(30.), height);
        ui.opacity = opacity * smoothstep(0.2, 0.7, t);
        let theme = &mut ui.ctx.theme;
        let usual = (std::mem::replace(&mut theme.control_height, height), std::mem::replace(&mut theme.body_size, 14.));
        let (hint, live) = (device.name.as_str(), r.open);
        let typed = ui.in_rect(("device-name", &device.id), field, |ui| ui.add(TextEdit::new(&mut r.text).hint(hint).width(field.width())));
        (ui.ctx.theme.control_height, ui.ctx.theme.body_size) = usual;
        ui.ctx.access_label(typed.id, tr("Name"));
        if std::mem::take(&mut r.focus) {
            ui.ctx.set_focus(Some(typed.id));
            rust_glass::widgets::text_edit::select_all(ui.ctx, typed.id)
        }
        // Enter takes the keyboard from the field before it gets here.
        let entered = std::mem::replace(&mut r.typing, typed.focused) && ui.ctx.input.take_key(Key::Enter);
        ui.opacity = opacity * smoothstep(0.45, 0.95, t);
        let saved = button(ui, ("save-name", &device.id), save, tr("Save"), None, 13., Tone::Main, true);
        ui.opacity = opacity;
        // On its way out it takes nothing in.
        if !live {
            return;
        }
        self.v.editing |= typed.focused;
        if saved || entered {
            let text = std::mem::take(&mut self.v.renaming.as_mut().unwrap().text);
            self.extra.name_device(device, &text);
            // The words that leave are those that were saved.
            self.v.renaming.as_mut().unwrap().text = self.extra.device_name(device).to_owned();
            self.stop_renaming(ui.ctx);
            self.save();
            ui.ctx.request_repaint()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_goes_by_the_name_it_was_given() {
        let device = DeviceView { id: "0123abcd".into(), name: "Speaker".into(), ..Default::default() };
        let mut extra = Extras::default();
        assert_eq!(extra.device_name(&device), "Speaker");
        extra.name_device(&device, "  Кухня ");
        assert_eq!(extra.device_name(&device), "Кухня");
        let stored = serde_json::to_string(&extra).unwrap();
        let extra: Extras = serde_json::from_str(&stored).unwrap();
        for usual in ["", "  ", "Speaker"] {
            let mut extra = extra.clone();
            extra.name_device(&device, usual);
            assert!(extra.device_names.is_empty() && extra.device_name(&device) == "Speaker");
        }
        let mut extra = extra;
        extra.name_device(&device, &"я".repeat(200));
        assert_eq!(extra.device_name(&device).chars().count(), LONGEST);
    }
}
