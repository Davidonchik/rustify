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

const BAND_LABELS: [&str; 6] = ["60", "150", "400", "1k", "2.4k", "15k"];

fn settings_group(ui: &mut Ui, label: &str) {
    ui.space(22.0);
    let a = padded_row(ui, 30.0);
    text(ui, a, label, 21.0, Weight::Bold, WHITE);
    ui.space(8.0);
}

fn signed(v: f32) -> String {
    let v = (v * 10.0).round() / 10.0;
    if v == 0.0 {
        "0".into()
    } else {
        format!("{v:+}")
    }
}

impl Rustify {
    pub(crate) fn settings_screen(&mut self, ui: &mut Ui) {
        ui.space(10.0);
        let a = padded_row(ui, 44.0);
        text(ui, a, "Settings", 30.0, Weight::Bold, WHITE);

        // ── Equalizer ──────────────────────────────────────────────
        settings_group(ui, "Equalizer");

        // On/off + title row
        let a = padded_row(ui, TOUCH);
        text(
            ui,
            sub(a, 0.0, 0.0, a.width() - TOUCH, TOUCH),
            if self.eq_enabled { "Enabled" } else { "Disabled" },
            16.0,
            Weight::Regular,
            if self.eq_enabled { WHITE } else { MUTED },
        );
        let toggle_icon = if self.eq_enabled { Icon::Check } else { Icon::Close };
        let toggle_color = if self.eq_enabled { ACCENT } else { MUTED };
        if icon_button(
            ui,
            "eq-toggle",
            sub(a, a.width() - TOUCH, 0.0, TOUCH, TOUCH),
            toggle_icon,
            22.0,
            toggle_color,
            "Toggle equalizer",
        ) {
            self.eq_enabled ^= true;
            self.apply_eq();
        }

        // Preset navigator: ‹ Name ›
        let a = padded_row(ui, TOUCH);
        let preset_name = EQ_PRESETS
            .get(self.eq_preset)
            .map_or("Custom", |p| p.0);
        if icon_button(
            ui,
            "eq-prev",
            sub(a, 0.0, 0.0, TOUCH, TOUCH),
            Icon::ChevronLeft,
            20.0,
            MUTED,
            "Previous preset",
        ) {
            self.eq_preset = if self.eq_preset > 0 {
                self.eq_preset - 1
            } else {
                EQ_PRESETS.len() - 1
            };
            if let Some(&(_, gains)) = EQ_PRESETS.get(self.eq_preset) {
                self.eq_gains = gains;
            }
            self.apply_eq();
            ui.ctx.request_repaint();
        }
        centered(
            ui,
            sub(a, TOUCH, 0.0, a.width() - TOUCH * 2.0, TOUCH),
            preset_name,
            16.0,
            Weight::Semibold,
            WHITE,
        );
        if icon_button(
            ui,
            "eq-next",
            sub(a, a.width() - TOUCH, 0.0, TOUCH, TOUCH),
            Icon::ChevronRight,
            20.0,
            MUTED,
            "Next preset",
        ) {
            self.eq_preset = (self.eq_preset + 1) % EQ_PRESETS.len();
            if let Some(&(_, gains)) = EQ_PRESETS.get(self.eq_preset) {
                self.eq_gains = gains;
            }
            self.apply_eq();
            ui.ctx.request_repaint();
        }

        // 6-band graphic EQ
        ui.space(8.0);
        self.eq_bands(ui);

        // Effect
        ui.space(8.0);
        let a = padded_row(ui, 24.0);
        text(ui, a, "Effect", 16.0, Weight::Regular, WHITE);
        ui.space(4.0);
        let effect_labels: Vec<&str> = EqEffect::ALL.iter().map(|e| e.label()).collect();
        let row_a = padded_row(ui, TOUCH);
        let w4 = row_a.width() / 4.0;
        let mut effect_tapped = None;
        for (i, label) in effect_labels.iter().take(4).enumerate() {
            if chip(
                ui,
                ("fx", i),
                sub(row_a, i as f32 * w4, 0.0, w4 - 4.0, TOUCH),
                label,
                i == self.eq_effect,
            ) {
                effect_tapped = Some(i);
            }
        }
        let row_b = padded_row(ui, TOUCH);
        for (i, label) in effect_labels.iter().skip(4).enumerate() {
            let idx = i + 4;
            if chip(
                ui,
                ("fx", idx),
                sub(row_b, i as f32 * w4, 0.0, w4 - 4.0, TOUCH),
                label,
                idx == self.eq_effect,
            ) {
                effect_tapped = Some(idx);
            }
        }
        if let Some(fx) = effect_tapped {
            self.eq_effect = fx;
            self.apply_eq();
        }

        // ── Playback ───────────────────────────────────────────────
        settings_group(ui, "Playback");
        let a = padded_row(ui, 24.0);
        text(ui, a, "Streaming quality", 16.0, Weight::Regular, WHITE);
        ui.space(4.0);
        let labels = ["Auto", "Lossless", "High", "Normal", "Low"];
        if let Some(picked) = chips(ui, &labels, self.audio_quality) {
            self.audio_quality = picked;
            rustify_core::spclient::set_audio_quality(AudioQuality::from_index(picked));
        }
        ui.space(4.0);
        let a = padded_row(ui, 48.0);
        wrapped(
            ui,
            a,
            "Auto picks the best quality available. Lossless prefers FLAC and falls back to 320 kbps.",
            13.0,
            Weight::Regular,
            MUTED,
        );

        // ── Account ────────────────────────────────────────────────
        settings_group(ui, "Account");
        if let Some(profile) = &self.user_profile {
            let a = padded_row(ui, 76.0);
            plate(ui, a, 16.0, 0.0);
            let inner = a.shrink2(vec2(14.0, 0.0));
            let avatar_rect = sub(inner, 0.0, 10.0, 56.0, 56.0);
            if let Some(img) = self.profile_avatar {
                ui.painter().image(
                    avatar_rect,
                    Corner::Capsule,
                    img,
                    rect(0.0, 0.0, 1.0, 1.0),
                    Color::WHITE,
                );
            } else {
                ui.painter().fill(avatar_rect, Corner::Capsule, Color::white(0.1));
                ui.painter().icon(avatar_rect.center(), 28.0, Icon::User, MUTED);
            }
            text(
                ui,
                sub(inner, 70.0, 14.0, inner.width() - 74.0, 26.0),
                &profile.display_name,
                20.0,
                Weight::Bold,
                WHITE,
            );
            text(
                ui,
                sub(inner, 70.0, 42.0, inner.width() - 74.0, 20.0),
                &profile.username,
                14.0,
                Weight::Regular,
                MUTED,
            );
            ui.space(8.0);
        } else if let Some(streaming) = &self.streaming {
            if let LoginState::LoggedIn { username } = streaming.login_state() {
                let name = username.as_deref().unwrap_or("Spotify user");
                let a = padded_row(ui, TOUCH);
                text(
                    ui,
                    sub(a, 0.0, 0.0, a.width(), TOUCH),
                    name,
                    16.0,
                    Weight::Regular,
                    WHITE,
                );
            }
        }
        let a = padded_row(ui, TOUCH);
        let (tapped, down) = tap(ui, "sign-out", a, "Sign out");
        if down > 0.01 {
            ui.painter().fill(a, 14.0, Color::white(0.08 * down));
        }
        text(
            ui,
            a,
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

        // ── Storage ────────────────────────────────────────────────
        settings_group(ui, "Storage");
        let a = padded_row(ui, 24.0);
        text(
            ui,
            a,
            "Cache limit after restart",
            16.0,
            Weight::Regular,
            WHITE,
        );
        ui.space(4.0);
        let limits: [u32; 5] = [128, 256, 512, 1024, 2048];
        let current = limits
            .iter()
            .position(|&v| v == self.cache_limit_mb)
            .unwrap_or(2);
        let cache_labels = ["128", "256", "512", "1G", "2G"];
        if let Some(picked) = chips(ui, &cache_labels, current) {
            self.cache_limit_mb = limits[picked];
        }

        ui.space(40.0);
    }

    fn eq_bands(&mut self, ui: &mut Ui) {
        let a = padded_row(ui, 200.0);
        if !a.intersects(&ui.clip) {
            return;
        }

        let band_w = a.width() / 6.0;
        let graph_top = a.min.y + 20.0;
        let graph_bottom = a.max.y - 24.0;
        let graph_h = graph_bottom - graph_top;
        let mid_y = graph_top + graph_h * 0.5;
        let scale = graph_h * 0.5 / EQ_MAX_DB;

        // Grid lines at ±6, ±3, 0 dB
        let mut p = ui.painter();
        for db in [-6.0_f32, -3.0, 0.0, 3.0, 6.0] {
            let y = mid_y - db * scale;
            let opacity = if db == 0.0 { 0.18 } else { 0.07 };
            p.fill(
                rect(a.min.x, y.round(), a.width(), 1.0),
                0.0,
                Color::white(opacity),
            );
        }
        drop(p);

        let dim = if self.eq_enabled { 1.0 } else { 0.4 };
        let mut changed = false;

        for i in 0..6 {
            let gain = self.eq_gains[i];
            let cx = a.min.x + (i as f32 + 0.5) * band_w;
            let hit = rect(
                cx - band_w * 0.5,
                graph_top - 10.0,
                band_w,
                graph_h + 44.0,
            );

            let id = ui.make_id(("eq-band", i));
            let r = ui.interact(id, hit, Sense::Drag);

            let mut v = gain;
            if r.held || r.pressed {
                if let Some(pointer) = r.pointer {
                    v = ((mid_y - pointer.y) / scale).clamp(-EQ_MAX_DB, EQ_MAX_DB);
                    v = (v * 2.0).round() * 0.5;
                }
            }
            if v != gain {
                self.eq_gains[i] = v;
                self.eq_preset = EQ_PRESETS.len();
                changed = true;
            }

            let hot = ui
                .ctx
                .animate_bool(id.with("hot"), r.held, Tuning::SNAP);
            let y = mid_y - v * scale;

            // Vertical rail
            let rail_w = 6.0 + 2.0 * hot;
            let mut p = ui.painter();
            p.fill(
                rect(cx - rail_w * 0.5, graph_top, rail_w, graph_h),
                Corner::Capsule,
                Color::white(0.08 + 0.06 * hot),
            );

            // Filled portion from centre to value
            if v.abs() > 0.01 {
                let fill_top = y.min(mid_y);
                let fill_h = (y - mid_y).abs();
                p.gradient(
                    rect(cx - rail_w * 0.5, fill_top, rail_w, fill_h),
                    Corner::Capsule,
                    ACCENT.fade(dim * 0.8),
                    ACCENT.fade(dim * 0.4),
                    vec2(0.0, 1.0),
                );
            }

            // Thumb
            let thumb_w = (band_w * 0.6).min(28.0 + 4.0 * hot);
            let thumb =
                Rect::from_center_size(vec2(cx, y), vec2(thumb_w, 8.0 + 2.0 * hot));
            p.shadow(thumb, Corner::Capsule, 4.0, Color::black(0.3 * dim));
            p.fill(thumb, Corner::Capsule, WHITE.fade(dim));
            drop(p);

            // dB readout above
            let label_color = if v == 0.0 || !self.eq_enabled {
                MUTED
            } else {
                WHITE
            };
            centered(
                ui,
                rect(cx - 24.0, graph_top - 20.0, 48.0, 18.0),
                &signed(v),
                12.0,
                Weight::Semibold,
                label_color,
            );

            // Hz label below
            centered(
                ui,
                rect(cx - 24.0, graph_bottom + 4.0, 48.0, 18.0),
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
}
