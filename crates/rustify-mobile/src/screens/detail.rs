//! One album or playlist.

use rust_glass::prelude::*;
use rustify_core::catalog;

use super::{kind, nothing, section, songs};
use crate::streaming::OnlineTrack;
use crate::{Rustify, SpotifyDetail};
use crate::kit::*;

impl Rustify {
    pub(super) fn detail(&mut self, ui: &mut Ui, n: usize) {
        let library = self.playback.library.clone();
        let tracks = self.playback.tracks(n);
        // Upright, the cover sits over the name and the buttons. On its side they stand beside
        // it, so that the cover does not fill the screen.
        ui.space(12.0);
        let (art, name_at, by_at, actions) = if self.wide {
            let a = padded_row(ui, 152.0);
            // Past the back button, which floats at the left.
            let art = sub(a, 52.0, 0.0, 152.0, 152.0);
            let x = art.max.x + 20.0 - a.min.x;
            let line = |y, h| sub(a, x, y, a.width() - x, h);
            (art, line(16.0, 34.0), line(50.0, 22.0), line(80.0, 64.0))
        } else {
            let z = (ui.available_width() * 0.56).min(232.0).round();
            let a = row(ui, z);
            let art = Rect::from_center_size(a.center(), Vec2::splat(z));
            ui.space(16.0);
            (
                art,
                padded_row(ui, 34.0),
                padded_row(ui, 22.0),
                padded_row(ui, 64.0),
            )
        };
        ui.painter().shadow(art, 18.0, 30.0, Color::black(0.45));
        self.art.paint(ui, art, n, 18.0);

        text(ui, name_at, library.name(n), 26.0, Weight::Bold, WHITE);
        let by = library
            .collections
            .get(n)
            .map_or("The songs you liked", |c| &c.by);
        text(ui, by_at, by, 15.0, Weight::Semibold, WHITE);

        // Facts on the left, shuffle and play on the right.
        let a = actions;
        let seconds: f32 = tracks.iter().map(|&t| library.tracks[t].seconds).sum();
        let minutes = (seconds / 60.0).ceil() as u32;
        let count = songs(tracks.len());
        let facts = format!("{} · {count} · {minutes} min", kind(&library, n));
        text(
            ui,
            sub(a, 0.0, 0.0, a.width() - 130.0, 64.0),
            &facts,
            13.5,
            Weight::Regular,
            MUTED,
        );
        if tracks.is_empty() {
            ui.space(12.0);
            nothing(
                ui,
                Icon::Heart,
                "No liked songs yet",
                "Tap the heart next to a song.",
            );
            return;
        }
        let here = self.playback.context == n && self.playback.current().is_some();
        let playing = here && self.playback.playing;
        let shuffle = sub(a, a.width() - 120.0, 8.0, 48.0, 48.0);
        if mode_button(
            ui,
            "shuffle",
            shuffle,
            Icon::Shuffle,
            here && self.playback.shuffle,
            "Shuffle",
        ) {
            if here {
                let on = !self.playback.shuffle;
                self.playback.set_shuffle(on);
            } else {
                self.playback.play_shuffled(n);
            }
            ui.ctx.request_relayout();
        }
        if play_button(
            ui,
            "play",
            sub(a, a.width() - 60.0, 2.0, 60.0, 60.0),
            playing,
        ) {
            if here {
                self.playback.toggle();
            } else {
                self.playback.play(n, 0);
            }
            ui.ctx.request_relayout();
        }
        ui.space(4.0);
        for (at, t) in tracks.into_iter().enumerate() {
            self.track_row(ui, n, at, t);
        }
    }

    /// Floats over the page, so that it stays at hand while the list scrolls.
    pub(super) fn back_button(&mut self, ctx: &mut Context, n: usize) {
        let at = rect(
            ctx.screen.min.x + self.insets.left + 12.0,
            self.insets.top + 6.0,
            TOUCH,
            TOUCH,
        );
        let material = ctx.theme.regular;
        Panel::new(("back", n), at)
            .corner(Corner::Capsule)
            .material(material)
            .padding(0.0)
            .show(ctx, |ui| {
                if icon_button(ui, "back", at, Icon::ChevronLeft, 24.0, WHITE, "Back") {
                    self.back(ui.ctx);
                }
            });
    }

    pub(super) fn spotify_detail_back_button(&mut self, ctx: &mut Context) {
        let at = rect(
            ctx.screen.min.x + self.insets.left + 12.0,
            self.insets.top + 6.0,
            TOUCH,
            TOUCH,
        );
        let material = ctx.theme.regular;
        Panel::new("sp-back", at)
            .corner(Corner::Capsule)
            .material(material)
            .padding(0.0)
            .show(ctx, |ui| {
                if icon_button(ui, "sp-back", at, Icon::ChevronLeft, 24.0, WHITE, "Back") {
                    self.back(ui.ctx);
                }
            });
    }

    pub(super) fn spotify_detail_screen(&mut self, ui: &mut Ui) {
        let detail = match &self.spotify_detail {
            Some(d) => d,
            None => return,
        };
        match detail {
            SpotifyDetail::Album(_) => self.spotify_album_detail(ui),
            SpotifyDetail::Playlist(_) => self.spotify_playlist_detail(ui),
            SpotifyDetail::Artist(_) => self.spotify_artist_detail(ui),
        }
    }

    fn spotify_album_detail(&mut self, ui: &mut Ui) {
        let page = match &self.spotify_detail {
            Some(SpotifyDetail::Album(p)) => p.clone(),
            _ => return,
        };
        ui.space(12.0);
        let (art_rect, name_at, by_at, actions) = if self.wide {
            let a = padded_row(ui, 152.0);
            let art = sub(a, 52.0, 0.0, 152.0, 152.0);
            let x = art.max.x + 20.0 - a.min.x;
            let line = |y, h| sub(a, x, y, a.width() - x, h);
            (art, line(16.0, 34.0), line(50.0, 22.0), line(80.0, 64.0))
        } else {
            let z = (ui.available_width() * 0.56).min(232.0).round();
            let a = row(ui, z);
            let art = Rect::from_center_size(a.center(), Vec2::splat(z));
            ui.space(16.0);
            (art, padded_row(ui, 34.0), padded_row(ui, 22.0), padded_row(ui, 64.0))
        };
        ui.painter().shadow(art_rect, 18.0, 30.0, Color::black(0.45));
        if let Some(id) = self.spotify_detail_cover {
            ui.painter().image(art_rect, 18.0, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
        } else {
            let c = page.color.map_or(Color::white(0.10), |hex| Color::hex(hex));
            ui.painter().fill(art_rect, 18.0, c);
        }

        text(ui, name_at, &page.title, 26.0, Weight::Bold, WHITE);
        let by = if page.year.is_empty() {
            page.artist_names.clone()
        } else {
            format!("{} \u{b7} {}", page.artist_names, page.year)
        };
        text(ui, by_at, &by, 15.0, Weight::Semibold, WHITE);

        let a = actions;
        let minutes = (page.total_ms as f32 / 60000.0).ceil() as u32;
        let count = songs(page.tracks.len());
        let facts = format!("{} \u{b7} {count} \u{b7} {minutes} min", page.album_type);
        text(ui, sub(a, 0.0, 0.0, a.width() - 130.0, 64.0), &facts, 13.5, Weight::Regular, MUTED);

        if play_button(ui, "sp-play", sub(a, a.width() - 60.0, 2.0, 60.0, 60.0), false) {
            let tracks = self.detail_tracks_with_covers(&page.tracks);
            if !tracks.is_empty() { self.play_online(ui.ctx, &tracks, 0); }
            ui.ctx.request_relayout();
        }
        if mode_button(ui, "sp-shuffle", sub(a, a.width() - 120.0, 8.0, 48.0, 48.0), Icon::Shuffle, false, "Shuffle") {
            let tracks = self.detail_tracks_with_covers(&page.tracks);
            if !tracks.is_empty() {
                self.play_online(ui.ctx, &tracks, 0);
                self.playback.set_shuffle(true);
            }
            ui.ctx.request_relayout();
        }

        ui.space(4.0);
        let tracks = page.tracks.clone();
        for (at, track) in tracks.iter().enumerate() {
            self.spotify_track_row(ui, &tracks, at, track, true);
        }
    }

    fn spotify_playlist_detail(&mut self, ui: &mut Ui) {
        let page = match &self.spotify_detail {
            Some(SpotifyDetail::Playlist(p)) => p.clone(),
            _ => return,
        };
        ui.space(12.0);
        let (art_rect, name_at, by_at, actions) = if self.wide {
            let a = padded_row(ui, 152.0);
            let art = sub(a, 52.0, 0.0, 152.0, 152.0);
            let x = art.max.x + 20.0 - a.min.x;
            let line = |y, h| sub(a, x, y, a.width() - x, h);
            (art, line(16.0, 34.0), line(50.0, 22.0), line(80.0, 64.0))
        } else {
            let z = (ui.available_width() * 0.56).min(232.0).round();
            let a = row(ui, z);
            let art = Rect::from_center_size(a.center(), Vec2::splat(z));
            ui.space(16.0);
            (art, padded_row(ui, 34.0), padded_row(ui, 22.0), padded_row(ui, 64.0))
        };
        ui.painter().shadow(art_rect, 18.0, 30.0, Color::black(0.45));
        if let Some(id) = self.spotify_detail_cover {
            ui.painter().image(art_rect, 18.0, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
        } else {
            let c = page.color.map_or(Color::white(0.10), |hex| Color::hex(hex));
            ui.painter().fill(art_rect, 18.0, c);
        }

        text(ui, name_at, &page.title, 26.0, Weight::Bold, WHITE);
        text(ui, by_at, &page.owner, 15.0, Weight::Semibold, WHITE);

        let a = actions;
        let minutes = (page.total_ms as f32 / 60000.0).ceil() as u32;
        let count = songs(page.tracks.len());
        let facts = format!("Playlist \u{b7} {count} \u{b7} {minutes} min");
        text(ui, sub(a, 0.0, 0.0, a.width() - 130.0, 64.0), &facts, 13.5, Weight::Regular, MUTED);

        if play_button(ui, "sp-play", sub(a, a.width() - 60.0, 2.0, 60.0, 60.0), false) {
            let tracks = self.detail_tracks_with_covers(&page.tracks);
            if !tracks.is_empty() { self.play_online(ui.ctx, &tracks, 0); }
            ui.ctx.request_relayout();
        }
        if mode_button(ui, "sp-shuffle", sub(a, a.width() - 120.0, 8.0, 48.0, 48.0), Icon::Shuffle, false, "Shuffle") {
            let tracks = self.detail_tracks_with_covers(&page.tracks);
            if !tracks.is_empty() {
                self.play_online(ui.ctx, &tracks, 0);
                self.playback.set_shuffle(true);
            }
            ui.ctx.request_relayout();
        }

        ui.space(4.0);
        let tracks = page.tracks.clone();
        for (at, track) in tracks.iter().enumerate() {
            self.spotify_track_row(ui, &tracks, at, track, false);
        }
        if self.art_cache.has_pending() || self.spotify_detail_cover_receiver.is_some() {
            ui.ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn spotify_artist_detail(&mut self, ui: &mut Ui) {
        let page = match &self.spotify_detail {
            Some(SpotifyDetail::Artist(p)) => p.clone(),
            _ => return,
        };
        ui.space(12.0);
        // Header image.
        let z = if self.wide { 140.0 } else { (ui.available_width() * 0.56).min(200.0).round() };
        let a = row(ui, z);
        let art = Rect::from_center_size(a.center(), Vec2::splat(z));
        if let Some(id) = self.spotify_detail_cover {
            ui.painter().image(art, Corner::Capsule, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
        } else {
            let c = page.color.map_or(Color::white(0.10), |hex| Color::hex(hex));
            ui.painter().fill(art, Corner::Capsule, c);
        }
        ui.space(16.0);

        let name_at = padded_row(ui, 38.0);
        let name_w = ui.ctx.measure(&page.name, 28.0, Weight::Bold).x;
        text(ui, name_at, &page.name, 28.0, Weight::Bold, WHITE);
        if page.verified {
            let badge_x = name_at.left() + name_w + 10.0;
            let badge_y = name_at.top() + 19.0;
            ui.painter().icon(vec2(badge_x, badge_y), 20.0, Icon::VerifiedBadge, Color::hex(0xc5f0c9));
        }
        let stats = format!(
            "{} monthly listeners \u{b7} {} followers",
            format_number(page.monthly_listeners),
            format_number(page.followers),
        );
        let listen_at = padded_row(ui, 22.0);
        text(ui, listen_at, &stats, 14.0, Weight::Regular, MUTED);

        let following = self.is_following_artist(&page.uri);
        let label = if following { "Following" } else { "Follow" };
        let btn = padded_row(ui, TOUCH);
        let w = ui.ctx.measure(label, 14.0, Weight::Semibold).x + 30.0;
        let btn_rect = sub(btn, 0.0, 0.0, w, TOUCH);
        if chip(ui, "artist-follow", btn_rect, label, following) {
            self.toggle_follow_artist(&page.uri, &page.name, following, ui.ctx.time);
        }

        // Top tracks.
        if !page.top_tracks.is_empty() {
            section(ui, "Popular");
            let top = page.top_tracks.iter().take(5).cloned().collect::<Vec<_>>();
            for (at, track) in top.iter().enumerate() {
                self.spotify_track_row(ui, &page.top_tracks, at, track, false);
            }
        }

        // Albums shelf.
        if !page.albums.is_empty() {
            section(ui, "Albums");
            self.artist_detail_shelf(ui, 0, &page.albums);
        }

        // Singles & EPs shelf.
        if !page.singles.is_empty() {
            section(ui, "Singles & EPs");
            self.artist_detail_shelf(ui, 1, &page.singles);
        }

        if self.art_cache.has_pending() || self.spotify_detail_cover_receiver.is_some() {
            ui.ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    fn artist_detail_shelf(&mut self, ui: &mut Ui, si: usize, cards: &[catalog::Card]) {
        let w = ((ui.available_width() - PAD - 24.0) / 2.35)
            .clamp(124.0, 168.0)
            .round();
        let a = row(ui, w + 50.0);
        if !a.intersects(&ui.clip) {
            return;
        }
        ui.in_rect(("artist-shelf", si), a, |ui| {
            ScrollArea::horizontal().height(a.height()).show(ui, |ui| {
                ui.spacing = 0.0;
                ui.allocate(vec2(PAD, 1.0));
                for ci in 0..cards.len() {
                    if ci > 0 {
                        ui.allocate(vec2(12.0, 1.0));
                    }
                    self.artist_detail_card(ui, si, ci, &cards[ci], w);
                }
                ui.allocate(vec2(PAD, 1.0));
            });
        });
    }

    fn artist_detail_card(
        &mut self,
        ui: &mut Ui,
        si: usize,
        ci: usize,
        card: &catalog::Card,
        w: f32,
    ) {
        let a = ui.allocate(vec2(w, w + 50.0));
        if !a.intersects(&ui.clip) {
            return;
        }
        let (tapped, down) = tap(ui, ("artist-card", si, ci), a, &card.title);
        let art_rect = sub(a, 0.0, 0.0, w, w).shrink(3.0 * down);
        let radius = if card.round { w * 0.5 } else { 14.0 };
        if let Some(id) = card.art.pick(640).and_then(|url| self.art_cache.get(&url)) {
            ui.painter().image(art_rect, radius, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
        } else {
            let c = card.color.map_or(Color::white(0.10), |hex| Color::hex(hex));
            ui.painter().fill(art_rect, radius, c);
        }
        text(ui, sub(a, 2.0, w + 7.0, w - 4.0, 21.0), &card.title, 14.5, Weight::Semibold, WHITE);
        text(ui, sub(a, 2.0, w + 29.0, w - 4.0, 19.0), &card.subtitle, 13.0, Weight::Regular, MUTED);
        if tapped {
            self.open_spotify_detail(&card.uri);
            ui.ctx.request_relayout();
        }
    }

    fn spotify_track_row(&mut self, ui: &mut Ui, all_tracks: &[catalog::Track], at: usize, track: &catalog::Track, is_album: bool) {
        let a = row(ui, if is_album { 52.0 } else { 62.0 });
        if !a.intersects(&ui.clip) {
            return;
        }
        let (tapped, down) = tap(ui, ("sp-track", at), a, &track.title);
        if down > 0.01 {
            ui.painter().fill(a.shrink2(vec2(8.0, 2.0)), 14.0, Color::white(0.08 * down));
        }
        let x = if is_album {
            let num = format!("{}", at + 1);
            text(ui, sub(a, PAD, 10.0, 28.0, 22.0), &num, 15.0, Weight::Regular, MUTED);
            PAD + 34.0
        } else {
            let art = sub(a, PAD, 8.0, 46.0, 46.0);
            if let Some(id) = track.art.pick(640).and_then(|url| self.art_cache.get(&url)) {
                ui.painter().image(art, 8.0, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
            } else if let Some(id) = self.spotify_detail_cover {
                ui.painter().image(art, 8.0, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
            } else {
                ui.painter().fill(art, 8.0, Color::white(0.10));
            }
            PAD + 58.0
        };
        let w = a.width() - x - 60.0;
        text(ui, sub(a, x, 10.0, w, 22.0), &track.title, 16.0, Weight::Semibold, WHITE);
        let line = format!("{} \u{b7} {}", track.artist_names, clock(track.duration_ms as f32 / 1000.0));
        text(ui, sub(a, x, 33.0, w, 19.0), &line, 13.0, Weight::Regular, MUTED);
        if tapped {
            let tracks = self.detail_tracks_with_covers(all_tracks);
            if !tracks.is_empty() {
                self.play_online(ui.ctx, &tracks, at);
            }
            ui.ctx.request_relayout();
        }
    }

    fn detail_tracks_with_covers(&self, tracks: &[catalog::Track]) -> Vec<OnlineTrack> {
        let mut out = Self::catalog_to_online(tracks);
        for t in out.iter_mut() {
            t.cover = t.art_url.as_ref()
                .and_then(|url| self.art_cache.get_bytes(url))
                .cloned()
                .or_else(|| self.spotify_detail_cover_bytes.clone());
        }
        out
    }

    fn catalog_to_online(tracks: &[catalog::Track]) -> Vec<OnlineTrack> {
        tracks
            .iter()
            .filter(|t| t.playable)
            .map(|t| OnlineTrack {
                title: t.title.clone(),
                artist: t.artist_names.clone(),
                album: t.album.as_ref().map_or_else(String::new, |a| a.name.clone()),
                seconds: t.duration_ms as f32 / 1000.0,
                uri: t.uri.clone(),
                art_url: t.art.pick(640),
                cover: None,
            })
            .collect()
    }
}

fn format_number(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.0}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}
