use rust_glass::prelude::*;
use rustify_audio::eq::{EqEffect, EQ_MAX_DB};
use rustify_core::spclient::AudioQuality;

use crate::Rustify;
use crate::kit::*;
use crate::streaming::LoginState;

const EQ_PRESETS: &[(&str, [f32; 6])] = &[
    ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Acoustic", [4.0, 3.0, 1.0, 1.5, 2.5, 2.0]),
    ("Bass Booster", [5.0, 4.0, 3.0, 1.0, 0.0, 0.0]),
    ("Bass Reducer", [-3.0, -3.0, -1.0, 0.0, 0.0, 0.0]),
    ("Classical", [4.0, 3.0, 0.0, 0.0, 0.0, 3.0]),
    ("Dance", [5.0, 3.0, 0.0, 1.0, 3.0, 4.0]),
    ("Deep", [4.0, 2.0, 0.0, 1.0, 3.0, 2.0]),
    ("Electronic", [4.0, 2.0, 0.0, 0.0, 3.0, 5.0]),
    ("Hip-Hop", [5.0, 3.0, 0.0, 1.0, 2.0, 1.0]),
    ("Jazz", [3.0, 1.0, 0.0, 1.0, 2.0, 3.0]),
    ("Latin", [3.0, 0.0, 0.0, 1.0, 3.0, 4.0]),
    ("Loudness", [5.0, 3.0, 0.0, 0.0, 3.0, 4.0]),
    ("Lounge", [3.0, 0.0, 0.0, 0.0, 2.0, 3.0]),
    ("Piano", [3.0, 1.0, 0.0, 1.0, 2.0, 3.0]),
    ("Pop", [-1.0, -1.0, 2.0, 3.0, 2.0, 0.0]),
    ("R&B", [4.0, 2.0, 0.0, 1.0, 2.0, 1.0]),
    ("Rock", [4.0, 2.0, 0.0, 1.0, 3.0, 4.0]),
    ("Small Speakers", [4.0, 2.0, 0.0, -1.0, -2.0, -2.0]),
    ("Spoken Word", [-2.0, -1.0, 0.0, 2.0, 3.0, 1.0]),
    ("Treble Booster", [0.0, 0.0, 0.0, 1.0, 3.0, 5.0]),
    ("Treble Reducer", [0.0, 0.0, 0.0, -2.0, -3.0, -3.0]),
    ("Vocal Booster", [-1.0, -2.0, 0.0, 3.0, 3.0, 2.0]),
];

const EQ_CUSTOM: usize = EQ_PRESETS.len();
const BAND_LABELS: [&str; 6] = ["60", "150", "400", "1k", "2.4k", "15k"];

fn signed(v: f32) -> String {
    let v = (v * 10.0).round() / 10.0;
    if v == 0.0 {
        "0".into()
    } else {
        format!("{v:+}").replace('-', "\u{2212}")
    }
}

fn card_chips(
    ui: &mut Ui,
    key: &str,
    area: Rect,
    labels: &[&str],
    on: usize,
) -> Option<usize> {
    let mut x = 0.0;
    let mut tapped = None;
    for (i, label) in labels.iter().enumerate() {
        let w = ui.ctx.measure(label, 14.0, Weight::Semibold).x + 30.0;
        if chip(ui, (key, i), sub(area, x, 0.0, w, TOUCH), label, i == on) {
            tapped = Some(i);
        }
        x += w + 8.0;
    }
    tapped
}

impl Rustify {
    pub(crate) fn settings_screen(&mut self, ui: &mut Ui) {
        ui.space(10.0);
        let a = padded_row(ui, 44.0);
        text(ui, a, "Settings", 30.0, Weight::Bold, WHITE);

        ui.space(12.0);
        self.eq_card(ui);
        ui.space(12.0);
        self.playback_card(ui);
        ui.space(12.0);
        self.display_card(ui);
        ui.space(12.0);
        self.account_card(ui);
        ui.space(12.0);
        self.storage_card(ui);
        ui.space(40.0);
    }

    fn eq_card(&mut self, ui: &mut Ui) {
        let card_h = 16.0 + 36.0 + 8.0 + 36.0 + 8.0 + 208.0 + 8.0 + 36.0 + 16.0;
        let card = padded_row(ui, card_h);
        plate(ui, card, 16.0, 0.0);
        let inner = card.shrink2(vec2(PAD, 0.0));
        let w = inner.width();

        let head = sub(inner, 0.0, 12.0, w, 36.0);
        text(ui, head, "Equalizer", 20.0, Weight::Bold, WHITE);

        let toggle_area = sub(head, w - 52.0, 0.0, 52.0, 36.0);
        let before_enabled = self.eq_enabled;
        let toggle_r = ui.in_rect("eq-switch", toggle_area, |ui| {
            ui.add(Toggle::new(&mut self.eq_enabled).scale(0.86).tint(ACCENT))
        });
        let _ = toggle_r;

        let preset_y = 52.0;
        let combo_w = (w - 8.0).min(256.0);
        let mut options: Vec<&str> = EQ_PRESETS.iter().map(|p| p.0).collect();
        if self.eq_preset >= EQ_CUSTOM {
            options.push("Custom");
        }
        let mut selected = self.eq_preset.min(options.len() - 1);
        let changed_preset = ui.in_rect(
            "eq-presets",
            sub(inner, 0.0, preset_y, combo_w, 36.0),
            |ui| ComboBox::new(&mut selected, &options).width(combo_w).max_height(320.0).show(ui),
        );
        if changed_preset {
            self.eq_preset = selected;
            if let Some(&(_, gains)) = EQ_PRESETS.get(selected) {
                self.eq_gains = gains;
            }
            self.apply_eq();
        }

        let reset_label = "Reset";
        let reset_w = ui.ctx.measure(reset_label, 14.0, Weight::Semibold).x + 28.0;
        let reset_area = sub(inner, w - reset_w, preset_y, reset_w, 36.0);
        let (reset_tapped, reset_down) = tap(ui, "eq-reset", reset_area, reset_label);
        {
            let b = reset_area.shrink2(vec2(0.0, 3.0));
            ui.painter().fill(b, Corner::Capsule, Color::white(0.10 + 0.08 * reset_down));
            ui.painter().stroke(b, Corner::Capsule, 1.0, Color::white(0.12));
        }
        centered(ui, reset_area, reset_label, 14.0, Weight::Semibold, WHITE);
        if reset_tapped {
            self.eq_preset = 0;
            self.eq_gains = EQ_PRESETS[0].1;
            self.apply_eq();
        }

        let chart_y = preset_y + 44.0;
        let chart = sub(inner, 0.0, chart_y, w, 208.0);
        self.eq_chart(ui, chart);

        let fx_y = chart_y + 208.0 + 8.0;
        let fx_area = sub(inner, 0.0, fx_y, w, 36.0);
        text(ui, sub(fx_area, 0.0, 0.0, 52.0, 36.0), "Effect", 14.0, Weight::Semibold, WHITE);
        let effect_names: Vec<&str> = EqEffect::ALL.iter().map(|e| e.label()).collect();
        let mut effect = self.eq_effect;
        let fx_combo_w = 172.0_f32.min(w - 60.0);
        let fx_changed = ui.in_rect(
            "eq-effect",
            sub(fx_area, 60.0, 0.0, fx_combo_w, 36.0),
            |ui| ComboBox::new(&mut effect, &effect_names).width(fx_combo_w).max_height(320.0).show(ui),
        );
        if fx_changed {
            self.eq_effect = effect;
            self.apply_eq();
        }

        if self.eq_enabled != before_enabled {
            self.apply_eq();
        }
    }

    fn eq_chart(&mut self, ui: &mut Ui, a: Rect) {
        if !a.intersects(&ui.clip) {
            return;
        }

        let graph = rect(a.min.x + 32.0, a.min.y + 24.0, a.width() - 32.0, a.height() - 48.0);
        let mid_y = graph.center().y;
        let scale = (graph.height() * 0.5 - 6.0) / EQ_MAX_DB;
        let dx = graph.width() / 6.0;
        let on = ui.ctx.animate_bool(ui.make_id("eq-brightness"), self.eq_enabled, Tuning::SMOOTH);
        let dim = 0.48 + 0.52 * on;
        let floor = mid_y + EQ_MAX_DB * scale;

        {
            let mut p = ui.painter();
            for i in -2i32..=2 {
                let db = i as f32 * EQ_MAX_DB / 2.0;
                let y = mid_y - db * scale;
                let opacity = match i { -2 | 2 => 0.24, 0 => 0.17, _ => 0.065 };
                p.fill(rect(graph.left(), y.round(), graph.width(), 1.0), 0.0, Color::white(opacity));
            }
        }
        for i in [-2i32, 0, 2] {
            let db = i as f32 * EQ_MAX_DB / 2.0;
            let y = mid_y - db * scale;
            centered(ui, rect(a.min.x, y - 9.0, 30.0, 18.0), &signed(db), 11.0, Weight::Medium, MUTED);
        }
        text(ui, rect(a.min.x, graph.top() - 24.0, 30.0, 18.0), "dB", 11.0, Weight::Medium, MUTED);
        text(ui, rect(a.min.x, graph.bottom() + 6.0, 30.0, 18.0), "Hz", 11.0, Weight::Medium, MUTED);

        let mut changed = false;

        for i in 0..6 {
            let gain = self.eq_gains[i];
            let cx = graph.left() + (i as f32 + 0.5) * dx;
            let hit = Rect::from_center_size(vec2(cx, mid_y), vec2(dx - 1.0, graph.height() + 24.0));
            let id = ui.make_id(("eq-band", i));
            let r = ui.interact(id, hit, Sense::Drag);

            let mut v = gain;
            if r.held || r.pressed {
                if let Some(pointer) = r.pointer {
                    v = (mid_y - pointer.y) / scale;
                }
            }
            v = (v.clamp(-EQ_MAX_DB, EQ_MAX_DB) * 2.0).round() * 0.5;
            if v != gain {
                self.eq_gains[i] = v;
                self.eq_preset = EQ_CUSTOM;
                changed = true;
            }

            let hot = ui.ctx.animate_bool(id.with("hot"), r.held, Tuning::SNAP);
            let y = mid_y - v * scale;
            let rail = (dx * 0.38).min(9.0);
            let tint = ACCENT.lerp(WHITE, 0.32 + hot * 0.25);

            let mut p = ui.painter();
            p.fill(
                rect(cx - rail * 0.5, mid_y - EQ_MAX_DB * scale, rail, 2.0 * EQ_MAX_DB * scale),
                Corner::Capsule,
                Color::white(0.08 + 0.09 * hot),
            );
            if floor > y {
                p.gradient(
                    rect(cx - rail * 0.5, y, rail, floor - y),
                    Corner::Capsule,
                    tint.fade(dim),
                    ACCENT.fade(0.42 * dim),
                    vec2(0.0, 1.0),
                );
            }

            let thumb_w = (dx * 0.68).min(26.0 + 4.0 * hot);
            let thumb = Rect::from_center_size(vec2(cx, y), vec2(thumb_w, 7.0 + 2.0 * hot));
            p.shadow(thumb, Corner::Capsule, 4.0, Color::black(0.36 * dim));
            p.fill(thumb, Corner::Capsule, WHITE.fade(dim));
            drop(p);

            let label_color = if v == 0.0 || !self.eq_enabled { MUTED } else { WHITE };
            centered(
                ui,
                rect(cx - 24.0, graph.top() - 24.0, 48.0, 20.0),
                &signed(v),
                12.0,
                Weight::Semibold,
                label_color,
            );

            centered(
                ui,
                rect(cx - 24.0, graph.bottom() + 6.0, 48.0, 20.0),
                BAND_LABELS[i],
                12.0,
                Weight::Medium,
                MUTED.lerp(WHITE, hot),
            );
        }

        if changed {
            self.apply_eq();
            ui.ctx.request_repaint();
        }
    }

    fn playback_card(&mut self, ui: &mut Ui) {
        let card_h = 16.0 + 30.0 + 8.0 + 24.0 + TOUCH + 8.0 + 48.0 + 16.0;
        let card = padded_row(ui, card_h);
        plate(ui, card, 16.0, 0.0);
        let inner = card.shrink2(vec2(PAD, 0.0));
        let w = inner.width();

        text(ui, sub(inner, 0.0, 16.0, w, 30.0), "Playback", 18.0, Weight::Bold, WHITE);

        text(
            ui,
            sub(inner, 0.0, 54.0, w, 24.0),
            "Streaming quality",
            15.0,
            Weight::Regular,
            WHITE,
        );

        let chips_area = sub(inner, 0.0, 78.0, w, TOUCH);
        let labels = ["Auto", "Lossless", "High", "Normal", "Low"];
        if let Some(picked) = card_chips(ui, "quality", chips_area, &labels, self.audio_quality) {
            self.audio_quality = picked;
            rustify_core::spclient::set_audio_quality(AudioQuality::from_index(picked));
        }

        wrapped(
            ui,
            sub(inner, 0.0, 78.0 + TOUCH + 8.0, w, 48.0),
            "Auto picks the best quality available. Lossless prefers FLAC and falls back to 320 kbps.",
            13.0,
            Weight::Regular,
            MUTED,
        );
    }

    fn display_card(&mut self, ui: &mut Ui) {
        let card_h = 16.0 + 30.0 + 8.0 + 24.0 + 36.0 + 16.0;
        let card = padded_row(ui, card_h);
        plate(ui, card, 16.0, 0.0);
        let inner = card.shrink2(vec2(PAD, 0.0));
        let w = inner.width();

        text(ui, sub(inner, 0.0, 16.0, w, 30.0), "Display", 18.0, Weight::Bold, WHITE);
        text(ui, sub(inner, 0.0, 54.0, w, 24.0), "Frame rate", 15.0, Weight::Regular, WHITE);

        let combo_w = (w - 8.0).min(256.0);
        let options = ["Max", "120 Hz", "90 Hz", "60 Hz"];
        let mut selected = self.frame_rate;
        let changed = ui.in_rect(
            "fps-combo",
            sub(inner, 0.0, 78.0, combo_w, 36.0),
            |ui| ComboBox::new(&mut selected, &options).width(combo_w).show(ui),
        );
        if changed {
            self.frame_rate = selected;
        }
    }

    fn account_card(&mut self, ui: &mut Ui) {
        let has_profile = self.user_profile.is_some();
        let has_username = !has_profile
            && self
                .streaming
                .as_ref()
                .is_some_and(|s| matches!(s.login_state(), LoginState::LoggedIn { .. }));
        let profile_h = if has_profile {
            80.0
        } else if has_username {
            TOUCH
        } else {
            0.0
        };
        let card_h = 16.0 + 30.0 + 8.0 + profile_h + 8.0 + TOUCH + 16.0;
        let card = padded_row(ui, card_h);
        plate(ui, card, 16.0, 0.0);
        let inner = card.shrink2(vec2(PAD, 0.0));
        let w = inner.width();

        text(ui, sub(inner, 0.0, 16.0, w, 30.0), "Account", 18.0, Weight::Bold, WHITE);

        let mut y = 54.0;
        if let Some(profile) = &self.user_profile {
            let avatar_rect = sub(inner, 0.0, y + 10.0, 56.0, 56.0);
            if let Some(img) = self.profile_avatar {
                ui.painter().image(
                    avatar_rect,
                    Corner::Capsule,
                    img,
                    rect(0.0, 0.0, 1.0, 1.0),
                    Color::WHITE,
                );
            } else {
                ui.painter()
                    .fill(avatar_rect, Corner::Capsule, Color::white(0.1));
                ui.painter()
                    .icon(avatar_rect.center(), 28.0, Icon::User, MUTED);
            }
            text(
                ui,
                sub(inner, 70.0, y + 14.0, w - 74.0, 26.0),
                &profile.display_name,
                20.0,
                Weight::Bold,
                WHITE,
            );
            text(
                ui,
                sub(inner, 70.0, y + 42.0, w - 74.0, 20.0),
                &profile.username,
                14.0,
                Weight::Regular,
                MUTED,
            );
            y += 80.0 + 8.0;
        } else if let Some(streaming) = &self.streaming {
            if let LoginState::LoggedIn { username } = streaming.login_state() {
                let name = username.as_deref().unwrap_or("Spotify user");
                text(
                    ui,
                    sub(inner, 0.0, y, w, TOUCH),
                    name,
                    16.0,
                    Weight::Regular,
                    WHITE,
                );
                y += TOUCH + 8.0;
            }
        }

        let sign_out_area = sub(inner, 0.0, y, w, TOUCH);
        let (tapped, down) = tap(ui, "sign-out", sign_out_area, "Sign out");
        if down > 0.01 {
            ui.painter()
                .fill(sign_out_area, 12.0, Color::white(0.08 * down));
        }
        text(
            ui,
            sign_out_area,
            "Sign out",
            16.0,
            Weight::Semibold,
            Color::hex(0xff6b6b),
        );
        if tapped {
            if let Some(streaming) = &self.streaming {
                streaming.logout();
            }
            ui.ctx.request_relayout();
        }
    }

    fn storage_card(&mut self, ui: &mut Ui) {
        let card_h = 16.0 + 30.0 + 8.0 + 24.0 + TOUCH + 16.0;
        let card = padded_row(ui, card_h);
        plate(ui, card, 16.0, 0.0);
        let inner = card.shrink2(vec2(PAD, 0.0));
        let w = inner.width();

        text(ui, sub(inner, 0.0, 16.0, w, 30.0), "Storage", 18.0, Weight::Bold, WHITE);
        text(
            ui,
            sub(inner, 0.0, 54.0, w, 24.0),
            "Cache limit after restart",
            15.0,
            Weight::Regular,
            WHITE,
        );

        let limits: [u32; 5] = [128, 256, 512, 1024, 2048];
        let current = limits
            .iter()
            .position(|&v| v == self.cache_limit_mb)
            .unwrap_or(2);
        let cache_labels = ["128 MB", "256 MB", "512 MB", "1 GB", "2 GB"];
        let chips_area = sub(inner, 0.0, 78.0, w, TOUCH);
        if let Some(picked) = card_chips(ui, "cache", chips_area, &cache_labels, current) {
            self.cache_limit_mb = limits[picked];
        }
    }
}
