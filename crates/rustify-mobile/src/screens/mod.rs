//! The pages, and the rows they share.

mod detail;
mod gate;
mod home;
mod library;
mod player;
mod search;
mod settings;

use rust_glass::context::Order;
use rust_glass::prelude::*;
use rust_glass::widgets::panel::region;
use rust_glass::widgets::scroll::scroll_position;

use crate::Rustify;
use crate::device::Gate;
use crate::kit::*;
use crate::library::{Kind, Library};
use crate::state::Tab;

fn kind(library: &Library, n: usize) -> &'static str {
    match library.collections.get(n).map(|c| c.kind) {
        Some(Kind::Album) => "Album",
        _ => "Playlist",
    }
}

fn songs(n: usize) -> String {
    if n == 1 {
        "1 song".into()
    } else {
        format!("{n} songs")
    }
}

impl Rustify {
    pub(crate) fn screens(&mut self, ctx: &mut Context) {
        let slide = match self.player_drag {
            Some(progress) => progress,
            None => ctx.animate(
                Id::new("player slide"),
                self.nav.player as u8 as f32,
                Tuning::SMOOTH,
            ),
        };
        self.wide = ctx.screen.width() > ctx.screen.height();
        let gate = Rustify::gate(self);
        if gate != Gate::Open {
            self.gate_screen(ctx, gate);
            return;
        }
        // Pages hidden behind the whole player are not worth drawing.
        if slide < 0.999 || !self.nav.player {
            self.pages(ctx);
            self.floating_bars(ctx);
        }
        if slide > 0.001 {
            self.player_screen(ctx, slide);
        }
        self.audio_output_sheet(ctx);
    }

    /// What went wrong, for a few seconds under the status bar. The toasts of `rust-glass`
    /// would lie behind that bar.
    pub(crate) fn show_notice(&mut self, ctx: &mut Context) {
        if std::mem::take(&mut self.unsaid) {
            self.said = Some(ctx.time);
        }
        let (Some(since), Some(notice)) = (self.said, self.notice.clone()) else {
            return;
        };
        let left = 4.0 - (ctx.time - since);
        if left <= 0.0 {
            self.said = None;
            ctx.request_repaint();
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        let screen = ctx.screen;
        let wide = ctx.measure(&notice, 14.0, Weight::Semibold).x + 32.0;
        let w = (wide + 2.0).ceil().min(screen.width() - 32.0);
        let x = (screen.center().x - w * 0.5).round();
        let a = rect(x, self.insets.top + 8.0, w, 44.0);
        let id = Id::new("notice");
        let layer = ctx.layer(id, Order::Toast);
        let mut ui = Ui::new(ctx, layer, id, a);
        ui.painter()
            .shadow(a, Corner::Capsule, 18.0, Color::black(0.5));
        ui.painter().fill(a, Corner::Capsule, Color::hex(0x3a3158));
        let line = a.shrink2(vec2(16.0, 0.0));
        centered(&mut ui, line, &notice, 14.0, Weight::Semibold, WHITE);
    }

    pub(crate) fn show_like_toast(&mut self, ctx: &mut Context) {
        let Some(since) = self.like_toast_at else { return };
        let age = (ctx.time - since) as f32;
        let duration = 2.0_f32;
        if age > duration {
            self.like_toast_at = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(16));
        let enter = (age / 0.25).min(1.0);
        let exit = ((duration - age) / 0.3).min(1.0);
        let alpha = enter * exit;
        let slide = (1.0 - enter) * 20.0;
        let screen = ctx.screen;
        let text = &self.like_toast_text;
        let liked = text.starts_with("Added");
        let tw = ctx.measure(text, 14.0, Weight::Semibold).x;
        let w = tw + 56.0;
        let x = (screen.center().x - w * 0.5).round();
        let bottom = screen.max.y - self.insets.bottom - 130.0;
        let y = bottom + slide;
        let a = rect(x, y, w, 44.0);
        let id = Id::new("like-toast");
        let layer = ctx.layer(id, Order::Toast);
        let mut ui = Ui::new(ctx, layer, id, a);
        ui.painter()
            .shadow(a, Corner::Capsule, 14.0, Color::black(0.4 * alpha));
        let bg = if liked {
            Color::rgba(0.22, 0.09, 0.30, alpha)
        } else {
            Color::rgba(0.18, 0.16, 0.22, alpha)
        };
        ui.painter().fill(a, Corner::Capsule, bg);
        let heart_color = if liked {
            Color::rgba(0.96, 0.33, 0.56, alpha)
        } else {
            Color::rgba(0.6, 0.6, 0.6, alpha)
        };
        let icon_x = a.min.x + 18.0;
        let icon_y = a.center().y;
        let beat = if liked && age < 0.5 {
            let t = age / 0.5;
            let scale = 1.0 + 0.3 * (1.0 - (t * std::f32::consts::PI * 2.0).cos()) * (1.0 - t);
            scale
        } else {
            1.0
        };
        ui.painter()
            .icon(vec2(icon_x, icon_y), 18.0 * beat, Icon::Heart, heart_color);
        let text_color = Color::rgba(1.0, 1.0, 1.0, alpha);
        let line = Rect {
            min: vec2(a.min.x + 40.0, a.min.y),
            max: vec2(a.max.x - 16.0, a.max.y),
        };
        centered(&mut ui, line, text, 14.0, Weight::Semibold, text_color);
    }

    fn pages(&mut self, ctx: &mut Context) {
        let page = self.nav.page();
        // The wallpaper is the artwork of what plays; a detail page brings its own.
        let library = self.playback.library.clone();
        let song = self.playback.current().map(|t| self.art.of(t));
        self.art
            .wallpaper(ctx, page.or(song).unwrap_or(library.liked()));

        let tab = self.nav.tab;
        let screen = ctx.screen;
        let area = Rect {
            min: vec2(screen.min.x + self.insets.left, screen.min.y),
            max: vec2(screen.max.x - self.insets.right, screen.max.y),
        };
        let (top, bottom) = (self.insets.top, self.clearance());
        let sp_detail = self.spotify_detail.is_some();
        region(ctx, ("page", tab as u8, page, sp_detail), area, |ui| {
            // How far a detail page has scrolled its cover and name out of sight, from 0 to 1.
            // On its side the name starts near the top, beside the cover.
            let from = if self.wide { 20.0 } else { 230.0 };
            let gone = ((scroll_position(ui, "scroll").y - from) / 60.0).clamp(0.0, 1.0);
            ScrollArea::new()
                .insets(top, bottom)
                .fade(top + 14.0, 110.0)
                .show(ui, |ui| {
                    ui.spacing = 0.0;
                    match (page, tab) {
                        _ if self.spotify_detail.is_some() => self.spotify_detail_screen(ui),
                        (Some(n), _) => self.detail(ui, n),
                        (None, Tab::Home) => self.home(ui),
                        (None, Tab::Search) => self.search(ui),
                        (None, Tab::Library) => self.library(ui),
                        (None, Tab::Settings) => self.settings_screen(ui),
                    }
                });
            // Night under the floating bars and the status bar, so that what scrolls past does
            // not fight with them.
            let night = Color::hex(0x090911);
            let down = vec2(0.0, 1.0);
            let under = Rect {
                min: vec2(screen.min.x, screen.max.y - bottom - 12.0),
                max: screen.max,
            };
            ui.painter()
                .gradient(under, 0.0, night.fade(0.0), night.fade(0.9), down);
            let over = Rect {
                min: screen.min,
                max: vec2(screen.max.x, screen.min.y + top + 16.0),
            };
            ui.painter()
                .gradient(over, 0.0, night.fade(0.85), night.fade(0.0), down);
            // Then a bar with the name comes in behind the back button, so that rows pass under it.
            let detail_name: Option<String> = if self.spotify_detail.is_some() && gone > 0.0 {
                match &self.spotify_detail {
                    Some(crate::SpotifyDetail::Album(p)) => Some(p.title.clone()),
                    Some(crate::SpotifyDetail::Playlist(p)) => Some(p.title.clone()),
                    Some(crate::SpotifyDetail::Artist(p)) => Some(p.name.clone()),
                    None => None,
                }
            } else {
                None
            };
            let bar_name: Option<&str> = detail_name.as_deref().or_else(|| {
                page.filter(|_| gone > 0.0).map(|n| library.name(n))
            });
            if let Some(name) = bar_name {
                let bar = Rect {
                    min: screen.min,
                    max: vec2(screen.max.x, screen.min.y + top + 56.0),
                };
                ui.painter().fill(bar, 0.0, night.fade(0.96 * gone));
                let soft = Rect {
                    min: vec2(bar.min.x, bar.max.y),
                    max: vec2(bar.max.x, bar.max.y + 18.0),
                };
                ui.painter()
                    .gradient(soft, 0.0, night.fade(0.96 * gone), night.fade(0.0), down);
                let at = rect(
                    screen.min.x + 64.0,
                    screen.min.y + top + 6.0,
                    screen.width() - 128.0,
                    TOUCH,
                );
                centered(
                    ui,
                    at,
                    name,
                    17.0,
                    Weight::Semibold,
                    WHITE.fade(gone),
                );
            }
        });
        if self.spotify_detail.is_some() {
            self.spotify_detail_back_button(ctx);
        } else if let Some(n) = page {
            self.back_button(ctx, n);
        }
    }

    fn open(&mut self, ui: &mut Ui, collection: usize) {
        self.nav.open(collection);
        ui.ctx.request_relayout();
    }

    /// A song of `collection`, its `at`-th: cover, title, artist and a heart. A tap plays it.
    fn track_row(&mut self, ui: &mut Ui, collection: usize, at: usize, t: usize) {
        let library = self.playback.library.clone();
        let track = &library.tracks[t];
        let a = row(ui, 62.0);
        if !a.intersects(&ui.clip) {
            return;
        }
        let (tapped, down) = tap(ui, ("track", collection, t), a, &track.title);
        let on = self.playback.current() == Some(t);
        if on || down > 0.01 {
            let k = if on { 0.10 } else { 0.0 } + 0.08 * down;
            ui.painter()
                .fill(a.shrink2(vec2(8.0, 2.0)), 14.0, Color::white(k));
        }
        let art = sub(a, PAD, 8.0, 46.0, 46.0);
        self.art.paint(ui, art, self.art.of(t), 8.0);
        if on {
            ui.painter().fill(art, 8.0, Color::black(0.55));
            bars(ui, art.center(), 22.0, self.playback.playing);
        }
        let x = PAD + 58.0;
        let w = a.width() - x - TOUCH - 10.0;
        text(
            ui,
            sub(a, x, 10.0, w, 22.0),
            &track.title,
            16.0,
            Weight::Semibold,
            if on { ACCENT } else { WHITE },
        );
        let line = format!("{} · {}", track.artist, clock(track.seconds));
        text(
            ui,
            sub(a, x, 33.0, w, 19.0),
            &line,
            13.0,
            Weight::Regular,
            MUTED,
        );
        let liked = self.playback.is_liked(t);
        let (color, label) = if liked {
            (PINK, "Unlike")
        } else {
            (Color::white(0.34), "Like")
        };
        let heart = sub(a, a.width() - TOUCH - 6.0, 9.0, TOUCH, TOUCH);
        if icon_button(
            ui,
            ("like", collection, t),
            heart,
            Icon::Heart,
            21.0,
            color,
            label,
        ) {
            self.playback.toggle_like(t);
            self.sync_like(t, ui.ctx.time);
            ui.ctx.request_relayout();
        } else if tapped {
            self.playback.play(collection, at);
            ui.ctx.request_relayout();
        }
    }

    /// A collection as a row of a list. A tap opens it.
    fn collection_row(&mut self, ui: &mut Ui, n: usize) {
        let library = self.playback.library.clone();
        let a = row(ui, 76.0);
        if !a.intersects(&ui.clip) {
            return;
        }
        let (tapped, down) = tap(ui, ("collection", n), a, library.name(n));
        if down > 0.01 {
            ui.painter()
                .fill(a.shrink2(vec2(8.0, 2.0)), 16.0, Color::white(0.09 * down));
        }
        self.art.paint(ui, sub(a, PAD, 8.0, 60.0, 60.0), n, 10.0);
        let x = PAD + 74.0;
        let w = a.width() - x - 36.0;
        let on = self.playback.current().is_some() && self.playback.context == n;
        text(
            ui,
            sub(a, x, 15.0, w, 23.0),
            library.name(n),
            16.5,
            Weight::Semibold,
            if on { ACCENT } else { WHITE },
        );
        let line = match library.collections.get(n) {
            Some(c) if c.kind == Kind::Album => format!("Album · {}", c.by),
            _ => format!("Playlist · {}", songs(self.playback.tracks(n).len())),
        };
        text(
            ui,
            sub(a, x, 40.0, w, 20.0),
            &line,
            13.5,
            Weight::Regular,
            MUTED,
        );
        if on {
            bars(
                ui,
                vec2(a.max.x - PAD - 10.0, a.center().y),
                18.0,
                self.playback.playing,
            );
        }
        if tapped {
            self.open(ui, n);
        }
    }
}

/// The title of a page.
fn title(ui: &mut Ui, s: &str) {
    ui.space(10.0);
    let a = padded_row(ui, 44.0);
    text(ui, a, s, 30.0, Weight::Bold, WHITE);
}

fn section(ui: &mut Ui, s: &str) {
    ui.space(22.0);
    let a = padded_row(ui, 30.0);
    text(ui, a, s, 21.0, Weight::Bold, WHITE);
    ui.space(8.0);
}

/// A message where a list would be.
fn nothing(ui: &mut Ui, icon: Icon, heading: &str, detail: &str) {
    let a = padded_row(ui, 170.0);
    ui.painter()
        .icon(vec2(a.center().x, a.min.y + 56.0), 38.0, icon, MUTED);
    centered(
        ui,
        sub(a, 0.0, 90.0, a.width(), 28.0),
        heading,
        19.0,
        Weight::Semibold,
        WHITE,
    );
    centered(
        ui,
        sub(a, 0.0, 120.0, a.width(), 24.0),
        detail,
        14.0,
        Weight::Regular,
        MUTED,
    );
}
