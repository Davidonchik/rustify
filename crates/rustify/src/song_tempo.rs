//! Songs at another tempo: the BPM of a song, and what opens when they are pressed.
use super::*;
use crate::transpose::{steps, SongMenu};
use rust_glass::widgets::popup::popup_at;
use rustify_player::{Paces, SONG_PACE, TempoUnit};

/// How much faster or slower, in percent.
pub fn percent(pace: f32) -> String {
    match (pace * 100.).round() as i32 - 100 {
        0 => "0%".into(),
        n if n < 0 => format!("−{}%", -n),
        n => format!("+{n}%"),
    }
}
/// The whole numbers a song of this tempo can be played at.
fn span(own: f32) -> std::ops::RangeInclusive<f32> {
    (own * SONG_PACE.start()).ceil()..=(own * SONG_PACE.end()).floor()
}
/// The pace that makes `bpm` of a song. Its own tempo is not a whole number, and has to be found again.
fn pace_for(own: f32, bpm: f32) -> f32 {
    if bpm.round() == own.round() { 1. } else { (bpm / own).clamp(*SONG_PACE.start(), *SONG_PACE.end()) }
}

impl Desk {
    pub fn tempo_menu_id() -> Id {
        Id::new("tempo-menu")
    }
    /// How many times as fast as it was recorded the song that plays here goes.
    pub fn paced(&self, uri: &str) -> f32 {
        self.movable().filter(|t| t.uri == uri).map_or(1., |t| self.extra.paces.of(&t.uri))
    }
    pub fn change_paces(&mut self, change: impl FnOnce(&mut Paces)) {
        change(&mut self.extra.paces);
        self.player.set_paces(self.extra.paces.clone())
    }
    /// The tempo of what plays, next to what opened it: the BPM on the bar or the menu of the player.
    pub fn tempo_menu(&mut self, ctx: &mut Context) {
        let id = Self::tempo_menu_id();
        const HEIGHT: f32 = 286.;
        let Some((song, from, at)) = self.song_menu_at(ctx, id, HEIGHT, |v| &mut v.tempo_menu) else { return };
        let own = self.tempo(&song.uri).map(|t| t.bpm).filter(|bpm| bpm.is_finite() && *bpm > 0.);
        let pace = self.extra.paces.of(&song.uri);
        let global = match self.extra.paces.unit {
            TempoUnit::Bpm => self.extra.paces.all_bpm.is_some() || self.extra.paces.all != 1.,
            TempoUnit::Percent => self.extra.paces.all != 1.,
        };
        let every = global && !self.extra.paces.songs.contains_key(&song.uri);
        let bpm_mode = self.extra.paces.unit == TempoUnit::Bpm && own.is_some();
        // Without a tempo it goes by percent.
        let base = if bpm_mode { own.unwrap() } else { 100. };
        let now = (base * pace).round();
        let (mut value, mut all, mut vinyl, mut unit, mut done, mut auto) = (now, every, self.extra.paces.vinyl, self.extra.paces.unit, false, false);
        popup_at(ctx, id, from, Some(at), SongMenu::WIDTH, |ui| {
            let bpm_now = unit == TempoUnit::Bpm && own.is_some();
            let base = if bpm_now { own.unwrap() } else { 100. };
            let range = span(base);
            let line = |ui: &mut Ui, h: f32| row(ui, h).shrink2(vec2(8., 0.));
            let a = line(ui, 48.);
            let title = if bpm_now { format!("{now:.0} {}", tr("BPM")) } else { tr("Tempo").to_string() };
            text(ui, sub(a, 0., 4., a.width() - 70., 24.), &title, 17., Weight::Bold, WHITE);
            let about = match own {
                Some(own) if pace != 1. => tf("Recorded at {bpm} BPM", &[("bpm", &format!("{own:.0}"))]),
                Some(_) => tr("As recorded").to_string(),
                None => tr("The tempo of this song is not known").to_string(),
            };
            text(ui, sub(a, 0., 26., a.width(), 18.), &about, 12.5, Weight::Regular, MUTED);
            if pace != 1. {
                right(ui, sub(a, a.width() - 70., 4., 70., 24.), &percent(pace), 14., Weight::Semibold, accent_color())
            }
            let a = line(ui, 54.);
            let r = ui.in_rect("tempo", sub(a, 0., 2., a.width(), 34.), |ui| {
                ui.add(Slider::new(&mut value, range.clone()).step(1.).scale(0.62).width(ui.available_width()).tint(accent_color()).track_color(Color::white(0.18)))
            });
            ui.ctx.access_label(r.id, tr("Tempo"));
            done = r.released || r.changed() && !r.held;
            // The ends, and between them the tempo it was recorded at.
            let marks = sub(a, 0., 36., a.width(), 16.);
            let suffix = if bpm_now { "" } else { "%" };
            text(ui, marks, &format!("{:.0}{suffix}", range.start()), 11., Weight::Regular, MUTED);
            center(ui, marks, &format!("{base:.0}{suffix}"), 11., Weight::Regular, MUTED);
            right(ui, marks, &format!("{:.0}{suffix}", range.end()), 11., Weight::Regular, MUTED);
            let a = line(ui, 44.);
            let auto_label = tr("Auto");
            let w = button_width(ui, auto_label, 13., 15., 72.);
            if chip(ui, "auto", sub(a, 0., 6., w, 32.), auto_label, 13., pace == 1.) {
                (value, auto, done) = (base.round(), true, true)
            }
            let shown = if bpm_now { format!("{value:.0}") } else { percent(value / 100.) };
            let names = [tr("A little slower"), tr("A little faster")];
            if let Some(by) = steps(ui, sub(a, a.width() - 116., 5., 116., 34.), &shown, pace != 1., names, [value > *range.start(), value < *range.end()]) {
                (value, done) = (value + by as f32, true)
            }
            let a = line(ui, 34.);
            let half = (a.width() - 6.) * 0.5;
            if chip(ui, "unit-percent", sub(a, 0., 0., half, 32.), "%", 12.5, unit == TempoUnit::Percent) {
                unit = TempoUnit::Percent;
            }
            if chip(ui, "unit-bpm", sub(a, half + 6., 0., half, 32.), "BPM", 12.5, unit == TempoUnit::Bpm) {
                unit = TempoUnit::Bpm;
            }
            let a = line(ui, 40.);
            text(ui, sub(a, 0., 0., a.width() - 60., 40.), tr("For all songs"), 14., Weight::Medium, WHITE);
            let r = ui.in_rect("all", sub(a, a.width() - 52., 6., 52., 28.), |ui| {
                ui.enabled &= (unit == TempoUnit::Percent || bpm_now || every) && (pace != 1. || every || bpm_now);
                ui.add(Toggle::new(&mut all).scale(0.86).tint(accent_color()))
            });
            ui.ctx.access_label(r.id, tr("For all songs"));
            let a = line(ui, 40.);
            text(ui, sub(a, 0., 0., a.width() - 60., 40.), tr("Vinyl"), 14., Weight::Medium, WHITE);
            let r = ui.in_rect("vinyl", sub(a, a.width() - 52., 6., 52., 28.), |ui| {
                ui.add(Toggle::new(&mut vinyl).scale(0.86).tint(accent_color()))
            });
            ui.ctx.access_label(r.id, tr("Pitch follows speed"))
        });
        let uri = song.uri.as_str();
        if unit != self.extra.paces.unit {
            done = true;
            self.change_paces(|p| p.switch_unit(unit, own));
        } else if auto {
            done = true;
            if every {
                self.change_paces(|p| {
                    if p.unit == TempoUnit::Bpm && own.is_some() {
                        p.all_bpm = None;
                        p.all = 1.;
                    } else {
                        p.all = 1.;
                    }
                    p.songs.remove(uri);
                });
            } else {
                self.change_paces(|p| p.set(uri, 1.));
            }
        } else if value != now {
            let pace = if bpm_mode { pace_for(base, value) } else { (value / 100.).clamp(*SONG_PACE.start(), *SONG_PACE.end()) };
            // What holds for all songs is changed for all of them.
            if every {
                self.change_paces(|p| {
                    if p.unit == TempoUnit::Bpm && own.is_some() {
                        p.all_bpm = Some(value);
                        p.all = 1.;
                    } else {
                        p.all = pace;
                    }
                    p.songs.remove(uri);
                })
            } else {
                self.change_paces(|p| p.set(uri, pace))
            }
        } else if all != every {
            done = true;
            self.change_paces(|p| {
                if all {
                    if p.unit == TempoUnit::Bpm && own.is_some() {
                        p.all_bpm = Some(value);
                        p.all = 1.;
                    } else {
                        p.all = pace;
                    }
                    p.songs.remove(uri);
                } else if p.unit == TempoUnit::Bpm && own.is_none() {
                    p.all = 1.;
                    p.songs.remove(uri);
                    p.set(uri, pace);
                } else {
                    p.all = 1.;
                    p.all_bpm = None;
                    p.songs.remove(uri);
                    p.set(uri, pace);
                }
            });
        } else if vinyl != self.extra.paces.vinyl {
            done = true;
            self.change_paces(|p| p.vinyl = vinyl)
        }
        // A drag is written down when it ends.
        if done {
            self.save()
        }
    }
    /// A tempo for all songs, and a way back for those with one of their own.
    pub fn tempo_settings(&mut self, ui: &mut Ui) {
        if let Some(b) = self.setting(ui, tr("Tempo of all songs")) {
            match self.extra.paces.unit {
                TempoUnit::Percent => {
                    let all = self.extra.paces.all;
                    let range = SONG_PACE.start() * 100.0..=SONG_PACE.end() * 100.;
                    let (picked, done) = library::slider_in(ui, b, "paces", tr("Tempo of all songs"), all * 100., range, "%", all != 1.);
                    if let Some(n) = picked {
                        self.change_paces(|p| p.all = n.unwrap_or(100.) / 100.)
                    }
                    if done {
                        self.save()
                    }
                }
                TempoUnit::Bpm => {
                    let target = self.extra.paces.all_bpm;
                    let (picked, done) = library::slider_in(ui, b, "paces", tr("Tempo of all songs"), target.unwrap_or(120.), 40.0..=220.0, " BPM", target.is_some());
                    if let Some(n) = picked {
                        self.change_paces(|p| {
                            p.all = 1.;
                            p.all_bpm = n;
                        })
                    }
                    if done {
                        self.save()
                    }
                }
            }
            if self.v.settings_query.trim().is_empty() {
                para(ui, tr(if self.extra.paces.vinyl {
                    "Pitch follows speed. Press the BPM next to a song on the player to change only that one."
                } else {
                    "The key stays the same. Press the BPM next to a song on the player to change only that one."
                }))
            }
        }
        if self.setting_switch(ui, tr("Vinyl"), self.extra.paces.vinyl) {
            self.change_paces(|p| p.vinyl = !p.vinyl);
            self.save()
        }
        let own = self.extra.paces.songs.len();
        if own == 0 {
            return;
        }
        if let Some(b) = self.setting(ui, tr("Songs with a tempo of their own")) {
            let label = format!("{} ({own})", tr("Reset"));
            if pill(ui, "paces-reset", b, &label, Some(Icon::Undo), false) {
                self.change_paces(|p| p.songs.clear());
                self.save()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whole_numbers_lead_to_a_pace_and_back() {
        for own in [61.4, 99.5, 129.98, 143., 218.7] {
            let range = span(own);
            assert_eq!(pace_for(own, own.round()), 1.);
            for bpm in *range.start() as i32..=*range.end() as i32 {
                let pace = pace_for(own, bpm as f32);
                assert!(SONG_PACE.contains(&pace) && (own * pace).round() as i32 == bpm, "{bpm} of {own}: {pace}");
            }
        }
        assert_eq!([0.8, 1., 1.004, 1.25].map(percent), ["−20%", "0%", "0%", "+25%"]);
    }
}
