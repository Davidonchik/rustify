//! What is shown in place of the pages while there is no music to show.

use rust_glass::prelude::*;
use rust_glass::widgets::panel::region;

use crate::Rustify;
use crate::device::Gate;
use crate::kit::*;

/// A wide button in the middle of `a`, filled when it is the main one.
fn button(ui: &mut Ui, a: Rect, label: &str, main: bool) -> bool {
    let (tapped, down) = tap(ui, label, a, label);
    let b = a.shrink(2.0 * down);
    let fill = if main { WHITE } else { Color::white(0.13) };
    ui.painter().fill(b, Corner::Capsule, fill);
    let color = if main { INK } else { WHITE };
    centered(ui, b, label, 16.0, Weight::Semibold, color);
    tapped
}

impl Rustify {
    pub(super) fn gate_screen(&mut self, ctx: &mut Context, gate: Gate) {
        let liked = self.playback.library.liked();
        self.art.wallpaper(ctx, liked);
        let Some(device) = &self.device else { return };
        let folder = device.label.clone();
        let screen = ctx.screen;
        let area = Rect {
            min: screen.min + vec2(self.insets.left, self.insets.top),
            max: screen.max - vec2(self.insets.right, self.insets.bottom),
        };
        let (icon, title, lines, buttons): (_, _, [String; 2], &[&str]) = match gate {
            Gate::Ask => (
                Icon::Library,
                "Your music, on this phone",
                [
                    format!("Rustify plays the audio files in {folder}."),
                    "Android asks you to allow that first.".into(),
                ],
                &["Allow access"],
            ),
            Gate::Refused => (
                Icon::Library,
                "No access to your music",
                [
                    format!("Without it, {folder} cannot be read."),
                    "Allow audio under Permissions in settings.".into(),
                ],
                &["Open settings", "Try again"],
            ),
            Gate::Empty => (
                Icon::Library,
                "No music yet",
                [
                    format!("Copy audio files into {folder},"),
                    "then look again.".into(),
                ],
                &["Look again"],
            ),
            Gate::Scanning | Gate::Open => (
                Icon::Search,
                "Looking for music\u{2026}",
                [folder.clone(), String::new()],
                &[],
            ),
        };
        let mut pressed = None;
        region(ctx, "gate", area, |ui| {
            let h = 176.0 + buttons.len() as f32 * 56.0;
            let top = ((area.height() - h) * 0.45).max(0.0).round();
            let a = sub(area, 24.0, top, area.width() - 48.0, h);
            ui.painter()
                .icon(vec2(a.center().x, a.min.y + 28.0), 48.0, icon, ACCENT);
            let line = |y, h| sub(a, 0.0, y, a.width(), h);
            centered(ui, line(72.0, 30.0), title, 22.0, Weight::Bold, WHITE);
            for (i, s) in lines.iter().enumerate() {
                let at = line(114.0 + i as f32 * 22.0, 22.0);
                centered(ui, at, s, 14.0, Weight::Regular, MUTED);
            }
            let w = a.width().min(260.0);
            for (i, label) in buttons.iter().enumerate() {
                let y = 176.0 + i as f32 * 56.0;
                let at = sub(a, (a.width() - w) * 0.5, y, w, 48.0);
                if button(ui, at, label, i == 0) {
                    pressed = Some(*label);
                }
            }
        });
        let time = ctx.time;
        if let (Some(label), Some(device)) = (pressed, &mut self.device) {
            match label {
                "Allow access" | "Try again" => device.request(time),
                "Open settings" => device.open_settings(),
                _ => device.rescan(),
            }
            ctx.request_relayout();
        }
    }
}
