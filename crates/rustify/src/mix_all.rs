//! Mix for every song: the transport button and what opens when it is pressed.
use super::*;
use rust_glass::widgets::popup::{popup_at, PopupFrom};
use rustify_core::mix::{Preset, Transition};

/// Mix settings that apply to every context, not only one playlist.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GlobalMix {
    pub on: bool,
    /// `None` is Auto.
    pub preset: Option<Preset>,
}

impl Desk {
    pub fn mix_menu_id() -> Id {
        Id::new("mix-menu")
    }
    pub fn global_mix(&self) -> bool {
        self.extra.global_mix.on
    }
    /// The transition every pair without one of its own uses, while Mix is on.
    pub(crate) fn global_mix_transition(&self) -> Option<Transition> {
        if !self.extra.global_mix.on {
            return None;
        }
        self.extra.global_mix.preset.map(|preset| Transition { bars: 4, ..preset.transition() })
    }
    pub fn change_global_mix(&mut self, on: bool, preset: Option<Preset>) {
        let was = self.extra.global_mix.on;
        if self.extra.global_mix.on == on && self.extra.global_mix.preset == preset {
            return;
        }
        self.extra.global_mix.on = on;
        self.extra.global_mix.preset = preset;
        if on && !was && self.audio.shuffle {
            // Mixed songs play in their own order.
            self.player.set_shuffle(false)
        }
        self.save();
        self.mix_tick()
    }
    /// The popup above the Mix button, like the tempo and key menus.
    pub fn mix_menu(&mut self, ctx: &mut Context) {
        let id = Self::mix_menu_id();
        let anchor = self.v.mix_button;
        const WIDTH: f32 = transpose::SongMenu::WIDTH;
        const HEIGHT: f32 = 344.;
        let at = vec2(anchor.center().x - WIDTH * 0.5, anchor.top() - HEIGHT - 8.);
        let from = PopupFrom::Fill { rect: anchor, corner: Corner::Capsule };
        let before = (self.extra.global_mix.on, self.extra.global_mix.preset);
        let (mut on, mut preset) = before;
        popup_at(ctx, id, from, Some(at), WIDTH, |ui| {
            let line = |ui: &mut Ui, h: f32| row(ui, h).shrink2(vec2(8., 0.));
            let a = line(ui, 48.);
            text(ui, sub(a, 0., 4., a.width() - 52., 24.), tr("Mix"), 17., Weight::Bold, WHITE);
            text_snug(ui, sub(a, 0., 26., a.width(), 18.), tr("All songs go over into each other"), 12.5, Weight::Regular, MUTED);
            let a = line(ui, 38.);
            text_snug(ui, sub(a, 0., 0., a.width() - 60., 38.), tr("Mix all songs"), 14., Weight::Medium, WHITE);
            let r = ui.in_rect("mix-all", sub(a, a.width() - 52., 5., 52., 28.), |ui| {
                ui.add(Toggle::new(&mut on).scale(0.86).tint(accent_color()))
            });
            ui.ctx.access_label(r.id, tr("Mix all songs"));
            let a = line(ui, 26.);
            text(ui, sub(a, 0., 2., a.width(), 18.), tr("Transition"), 12., Weight::Semibold, MUTED);
            let choices: Vec<Option<Preset>> = std::iter::once(None).chain(Preset::ALL.into_iter().map(Some)).collect();
            const COLS: usize = 2;
            const H: f32 = 30.;
            const GAP: f32 = 6.;
            let rows = choices.len().div_ceil(COLS);
            let grid = line(ui, rows as f32 * H + (rows - 1) as f32 * GAP);
            let w = (grid.width() - GAP) / COLS as f32;
            for (n, option) in choices.into_iter().enumerate() {
                let (col, row) = (n % COLS, n / COLS);
                let b = rect(grid.left() + col as f32 * (w + GAP), grid.top() + row as f32 * (H + GAP), w, H);
                let label = option.map_or("Auto", Preset::label);
                if chip(ui, ("mix-preset", n), b, tr(label), 12.5, preset == option) {
                    preset = option
                }
            }
        });
        if (on, preset) != before {
            self.change_global_mix(on, preset)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mix_for_all_songs_keeps_its_switch_and_transition() {
        let off = GlobalMix::default();
        assert!(!off.on && off.preset.is_none());
        let saved: GlobalMix = serde_json::from_str(r#"{"on":true,"preset":"wave"}"#).unwrap();
        assert!(saved.on);
        assert_eq!(saved.preset, Some(Preset::Wave));
        assert_eq!(serde_json::from_str::<GlobalMix>("{}").unwrap(), off);
    }
}
