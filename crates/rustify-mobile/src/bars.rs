//! What floats over every page: the mini player and the tab bar under it.

use rust_glass::prelude::*;

use crate::Rustify;
use crate::kit::*;
use crate::state::Tab;

/// Height of the tab bar of rust-glass.
const TABS: f32 = 62.0;
/// Its width with four tabs.
const TABS_WIDE: f32 = 320.0;
const MINI: f32 = 64.0;
const GAP: f32 = 8.0;

impl Rustify {
    /// How much of the bottom of the screen the floating bars cover, and a breath above them.
    pub(crate) fn clearance(&self) -> f32 {
        let bars = match self.playback.current() {
            // On its side there is no height to stack them: they share one line.
            Some(_) if self.wide => MINI + 12.0,
            Some(_) => TABS + GAP + MINI + 12.0,
            None => TABS,
        };
        self.insets.bottom + GAP + bars
    }

    pub(crate) fn floating_bars(&mut self, ctx: &mut Context) {
        let screen = ctx.screen;
        let bottom = screen.max.y - self.insets.bottom - GAP;
        let left = screen.min.x + self.insets.left + 10.0;
        let right = screen.max.x - self.insets.right - 10.0;
        // Side by side, the tab bar stands at the right of the mini player.
        let beside = self.wide && self.playback.current().is_some();
        let center = if beside {
            vec2(right - TABS_WIDE * 0.5, bottom - MINI * 0.5)
        } else {
            vec2((left + right) * 0.5, bottom - TABS * 0.5)
        };
        let tabs = [
            (Icon::Home, "Home"),
            (Icon::Search, "Search"),
            (Icon::Library, "Library"),
            (Icon::Gear, "Settings"),
        ];
        let all = [Tab::Home, Tab::Search, Tab::Library, Tab::Settings];
        let mut chosen = self.nav.tab as usize;
        let changed = TabBar::new(&mut chosen, &tabs).show_at(ctx, Id::new("tabs"), center);
        // A second press on the tab that is shown goes back to its first page.
        let area = Rect::from_center_size(center, vec2(TABS_WIDE, TABS));
        let again = ctx.input.released && area.contains(ctx.input.press_origin);
        if changed || again {
            self.spotify_detail = None;
            self.nav.select(all[chosen]);
            if again {
                self.request_visible_images();
            }
            ctx.request_relayout();
        }
        if self.playback.current().is_some() {
            let at = if beside {
                rect(left, bottom - MINI, right - TABS_WIDE - GAP - left, MINI)
            } else {
                rect(left, bottom - TABS - GAP - MINI, right - left, MINI)
            };
            self.mini_player(ctx, at);
        }
    }

    fn mini_player(&mut self, ctx: &mut Context, at: Rect) {
        let Some(t) = self.playback.current() else {
            return;
        };

        // Swipe-to-dismiss: animate out then stop playback.
        if self.mini_dismissing {
            let target = at.width() + 40.0;
            self.mini_swipe_x += (target - self.mini_swipe_x) * 0.25;
            if self.mini_swipe_x.abs() > at.width() {
                self.mini_dismissing = false;
                self.mini_swipe_x = 0.0;
                self.playback.playing = false;
                self.playback.queue.clear();
                self.playback.index = 0;
                self.playback.position = 0.0;
                ctx.request_relayout();
                return;
            }
            ctx.request_relayout();
        }

        // Track horizontal swipe gestures on the mini player bar.
        let pressing = ctx.input.down && at.contains(ctx.input.press_origin);
        if pressing {
            if let Some(p) = ctx.input.pointer {
                let dx = p.x - ctx.input.press_origin.x;
                let dy = (p.y - ctx.input.press_origin.y).abs();
                if dx.abs() > 12.0 && dx.abs() > dy * 1.5 {
                    if dx > 0.0 {
                        self.mini_swipe_x = dx;
                    } else {
                        self.mini_swipe_x = dx * 0.25;
                    }
                    ctx.request_relayout();
                }
            }
        } else if !self.mini_dismissing {
            if self.mini_swipe_x > at.width() * 0.35 {
                self.mini_dismissing = true;
                ctx.request_relayout();
            } else if self.mini_swipe_x != 0.0 {
                self.mini_swipe_x *= 0.6;
                if self.mini_swipe_x.abs() < 1.0 {
                    self.mini_swipe_x = 0.0;
                }
                ctx.request_relayout();
            }
        }

        let swipe_offset = self.mini_swipe_x;
        let at = rect(at.min.x + swipe_offset, at.min.y, at.width(), at.height());
        let library = self.playback.library.clone();
        let track = &library.tracks[t];
        let material = ctx.theme.thick;
        Panel::new("mini", at)
            .corner(22.0)
            .material(material)
            .padding(0.0)
            .show(ctx, |ui| {
                let a = at;
                // The whole bar opens the player. The buttons are drawn later, so they come first.
                let (open, _) = tap(ui, "open", a, "Open player");
                self.art
                    .paint(ui, sub(a, 10.0, 9.0, 46.0, 46.0), self.art.of(t), 10.0);
                let w = a.width() - 68.0 - 156.0;
                text(
                    ui,
                    sub(a, 68.0, 11.0, w, 22.0),
                    &track.title,
                    15.0,
                    Weight::Semibold,
                    WHITE,
                );
                text(
                    ui,
                    sub(a, 68.0, 33.0, w, 19.0),
                    &track.artist,
                    13.0,
                    Weight::Regular,
                    MUTED,
                );
                let liked = self.playback.is_liked(t);
                let (color, label) = if liked {
                    (PINK, "Unlike")
                } else {
                    (MUTED, "Like")
                };
                let beat = ui.ctx.animate_bool(
                    Id::new("bar-heart-beat"),
                    liked,
                    Tuning::new(0.4, 0.55),
                );
                let heart_size = 22.0 * (1.0 + 0.25 * (beat - if liked { 1.0 } else { 0.0 }).abs());
                if icon_button(
                    ui,
                    "like",
                    sub(a, a.width() - 152.0, 10.0, TOUCH, TOUCH),
                    Icon::Heart,
                    heart_size,
                    color,
                    label,
                ) {
                    self.playback.toggle_like(t);
                    self.sync_like(t, ui.ctx.time);
                    ui.ctx.request_relayout();
                }
                let has_external = self.deck.output().is_some()
                    || self.audio_outputs.iter().any(|o| o.kind == crate::device::AudioOutputKind::Bluetooth);
                let dev_color = if has_external { ACCENT } else { MUTED };
                let dev_icon = if has_external { Icon::Headphones } else { Icon::Devices };
                if icon_button(
                    ui,
                    "bar-devices",
                    sub(a, a.width() - 104.0, 10.0, TOUCH, TOUCH),
                    dev_icon,
                    20.0,
                    dev_color,
                    "Audio output",
                ) {
                    self.refresh_audio_outputs();
                    self.show_audio_outputs = true;
                    ui.ctx.request_relayout();
                }
                let play = if self.playback.playing {
                    Icon::Pause
                } else {
                    Icon::Play
                };
                if icon_button(
                    ui,
                    "play",
                    sub(a, a.width() - 56.0, 8.0, 48.0, 48.0),
                    play,
                    26.0,
                    WHITE,
                    "Play or pause",
                ) {
                    self.playback.toggle();
                    ui.ctx.request_relayout();
                }
                let line = sub(a, 18.0, a.height() - 5.0, a.width() - 36.0, 2.0);
                let done = self.playback.position / self.playback.duration().max(1.0);
                let mut p = ui.painter();
                p.fill(line, Corner::Capsule, Color::white(0.18));
                p.fill(
                    sub(line, 0.0, 0.0, line.width() * done, 2.0),
                    Corner::Capsule,
                    ACCENT,
                );
                if open && self.mini_swipe_x.abs() < 2.0 {
                    if let Some(p) = ui.ctx.input.pointer {
                        let d = p - ui.ctx.input.press_origin;
                        if d.x.abs() < 10.0 && d.y.abs() < 10.0 {
                            self.nav.player = true;
                            ui.ctx.request_relayout();
                        }
                    }
                }
            });
    }
}
