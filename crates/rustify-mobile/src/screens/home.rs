//! Greeting, facets, shortcuts and shelves.

use rust_glass::prelude::*;
use rustify_core::catalog;

use super::{section, title};
use crate::Rustify;
use crate::kit::*;
use crate::library::Kind;
use crate::streaming::LoginState;

const FACETS: [&str; 3] = ["All", "Playlists", "Albums"];

impl Rustify {
    pub(super) fn home(&mut self, ui: &mut Ui) {
        if self.spotify_home.is_some() {
            self.spotify_home_screen(ui);
        } else {
            self.local_home(ui);
        }
    }

    /// The Spotify-powered home screen: greeting, chips, shortcuts grid and shelves.
    fn spotify_home_screen(&mut self, ui: &mut Ui) {
        let data = self.spotify_home.as_ref().unwrap().clone();
        let greeting = if data.greeting.is_empty() {
            "Good evening".to_owned()
        } else {
            data.greeting.clone()
        };
        title(ui, &greeting);
        self.login_banner(ui);
        ui.space(4.0);

        // Spotify chips for filtering.
        if !data.chips.is_empty() {
            let labels: Vec<&str> = std::iter::once("All")
                .chain(data.chips.iter().map(|c| c.label.as_str()))
                .collect();
            if let Some(n) = chips(ui, &labels, self.facet) {
                self.facet = n;
                let facet_id = if n == 0 {
                    ""
                } else {
                    &data.chips[n - 1].id
                };
                self.load_spotify_home(facet_id);
                ui.ctx.request_relayout();
            }
        }

        if self.home_loading && !data.sections.iter().any(|s| s.cards.iter().any(|c| c.art.pick(640).and_then(|url| self.art_cache.get(&url)).is_some())) {
            ui.space(24.0);
            let a = padded_row(ui, 24.0);
            text(ui, a, "Loading\u{2026}", 14.0, Weight::Regular, MUTED);
            ui.ctx
                .request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }

        // First section as 2-column shortcuts grid.
        if let Some(first) = data.sections.first() {
            if !first.cards.is_empty() {
                ui.space(12.0);
                self.spotify_shortcuts(ui, 0, first);
            }
        }

        // Remaining sections as horizontal shelves.
        for si in 1..data.sections.len() {
            let sec = &data.sections[si];
            if !sec.cards.is_empty() {
                section(ui, &sec.title);
                self.spotify_shelf(ui, si, sec);
            }
        }

        if self.art_cache.has_pending() {
            ui.ctx
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    /// The local library home, used when not logged in to Spotify.
    fn local_home(&mut self, ui: &mut Ui) {
        title(ui, "Good evening");
        self.login_banner(ui);
        ui.space(4.0);
        if let Some(n) = chips(ui, &FACETS, self.facet) {
            self.facet = n;
            ui.ctx.request_relayout();
        }
        let facet = self.facet;
        let library = self.playback.library.clone();
        let is = |n: usize, kind| library.collections.get(n).is_some_and(|c| c.kind == kind);
        let wanted = |n: usize| match facet {
            1 => !is(n, Kind::Album),
            2 => is(n, Kind::Album),
            _ => true,
        };
        ui.space(12.0);
        let (liked, all) = (library.liked(), 0..library.collections.len());
        let shortcuts: Vec<usize> = if library.real {
            std::iter::once(liked).chain(all.clone()).collect()
        } else {
            vec![liked, 6, 2, 7, 5, 8, 0, 9, 3, 10, 1, 4]
        };
        let shortcuts: Vec<usize> = shortcuts
            .into_iter()
            .filter(|&n| wanted(n))
            .take(6)
            .collect();
        self.shortcuts(ui, &shortcuts);

        let albums: Vec<usize> = all.clone().filter(|&n| is(n, Kind::Album)).collect();
        // Nobody picks music out of the listener's own files.
        let shelves = if library.real {
            [("Albums", albums), ("", Vec::new())]
        } else {
            let playlists = all.filter(|&n| is(n, Kind::Playlist)).collect();
            [("Made for you", playlists), ("New releases", albums)]
        };
        let recent = ("Recently played", self.playback.recent.clone());
        for (heading, cards) in shelves.into_iter().chain([recent]) {
            let cards: Vec<usize> = cards.into_iter().filter(|&n| wanted(n)).collect();
            if !cards.is_empty() {
                section(ui, heading);
                self.shelf(ui, heading, &cards);
            }
        }
    }

    /// Two columns of small plates from Spotify home data.
    fn spotify_shortcuts(&mut self, ui: &mut Ui, si: usize, sec: &catalog::HomeSection) {
        const H: f32 = 58.0;
        const GAP: f32 = 8.0;
        let count = sec.cards.len().min(6);
        let lines = count.div_ceil(2) as f32;
        let a = padded_row(ui, lines * (H + GAP) - GAP);
        let w = (a.width() - GAP) * 0.5;
        for ci in 0..count {
            let card = &sec.cards[ci];
            let b = sub(
                a,
                (ci % 2) as f32 * (w + GAP),
                (ci / 2) as f32 * (H + GAP),
                w,
                H,
            );
            let (tapped, down) = tap(ui, ("sp-shortcut", si, ci), b, &card.title);
            plate(ui, b, 12.0, down);
            // Cover art or color placeholder.
            let art_rect = sub(b, 5.0, 5.0, H - 10.0, H - 10.0);
            if let Some(id) = card.art.pick(640).and_then(|url| self.art_cache.get(&url))
            {
                if card.round {
                    ui.painter()
                        .image(art_rect, Corner::Capsule, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
                } else {
                    ui.painter()
                        .image(art_rect, 8.0, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
                }
            } else {
                let c = card
                    .color
                    .map_or(Color::white(0.15), |hex| Color::hex(hex));
                if card.round {
                    ui.painter().fill(art_rect, Corner::Capsule, c);
                } else {
                    ui.painter().fill(art_rect, 8.0, c);
                }
            }
            let label_rect = sub(b, H + 3.0, 4.0, b.width() - H - 10.0, H - 8.0);
            wrapped(
                ui,
                label_rect,
                &card.title,
                13.5,
                Weight::Semibold,
                WHITE,
            );
            if tapped {
                self.tap_spotify_card(ui, card);
            }
        }
    }

    /// A horizontal shelf of Spotify home cards.
    fn spotify_shelf(&mut self, ui: &mut Ui, si: usize, sec: &catalog::HomeSection) {
        let w = ((ui.available_width() - PAD - 24.0) / 2.35)
            .clamp(124.0, 168.0)
            .round();
        let a = row(ui, w + 50.0);
        if !a.intersects(&ui.clip) {
            return;
        }
        ui.in_rect(("sp-shelf", si), a, |ui| {
            ScrollArea::horizontal().height(a.height()).show(ui, |ui| {
                ui.spacing = 0.0;
                ui.allocate(vec2(PAD, 1.0));
                for ci in 0..sec.cards.len() {
                    if ci > 0 {
                        ui.allocate(vec2(12.0, 1.0));
                    }
                    self.spotify_card(ui, si, ci, &sec.cards[ci], w);
                }
                ui.allocate(vec2(PAD, 1.0));
            });
        });
    }

    /// A single Spotify home card in a shelf.
    fn spotify_card(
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
        let (tapped, down) = tap(ui, ("sp-card", si, ci), a, &card.title);
        let art_rect = sub(a, 0.0, 0.0, w, w).shrink(3.0 * down);
        let radius = if card.round { w * 0.5 } else { 14.0 };
        if let Some(id) = card.art.pick(640).and_then(|url| self.art_cache.get(&url)) {
            ui.painter()
                .image(art_rect, radius, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
        } else {
            let c = card
                .color
                .map_or(Color::white(0.10), |hex| Color::hex(hex));
            ui.painter().fill(art_rect, radius, c);
        }

        text(
            ui,
            sub(a, 2.0, w + 7.0, w - 4.0, 21.0),
            &card.title,
            14.5,
            Weight::Semibold,
            WHITE,
        );
        text(
            ui,
            sub(a, 2.0, w + 29.0, w - 4.0, 19.0),
            &card.subtitle,
            13.0,
            Weight::Regular,
            MUTED,
        );
        if tapped {
            self.tap_spotify_card(ui, card);
        }
    }

    fn tap_spotify_card(&mut self, ui: &mut Ui, card: &catalog::Card) {
        if let Some(ref track) = card.track {
            let ot = crate::streaming::OnlineTrack {
                title: track.title.clone(),
                artist: track.artist_names.clone(),
                album: track
                    .album
                    .as_ref()
                    .map_or_else(String::new, |a| a.name.clone()),
                seconds: track.duration_ms as f32 / 1000.0,
                uri: track.uri.clone(),
                art_url: track.art.pick(640),
                cover: None,
            };
            self.play_online(ui.ctx, &[ot], 0);
            ui.ctx.request_relayout();
        } else if card.uri.contains(":playlist:")
            || card.uri.contains(":album:")
            || card.uri.contains(":artist:")
        {
            self.open_spotify_detail(&card.uri);
            ui.ctx.request_relayout();
        }
    }

    /// Two columns of small plates from local library.
    fn shortcuts(&mut self, ui: &mut Ui, list: &[usize]) {
        const H: f32 = 58.0;
        const GAP: f32 = 8.0;
        let lines = list.len().div_ceil(2) as f32;
        let a = padded_row(ui, lines * (H + GAP) - GAP);
        let w = (a.width() - GAP) * 0.5;
        let library = self.playback.library.clone();
        for (i, &n) in list.iter().enumerate() {
            let b = sub(
                a,
                (i % 2) as f32 * (w + GAP),
                (i / 2) as f32 * (H + GAP),
                w,
                H,
            );
            let (tapped, down) = tap(ui, ("shortcut", n), b, library.name(n));
            plate(ui, b, 12.0, down);
            self.art
                .paint(ui, sub(b, 5.0, 5.0, H - 10.0, H - 10.0), n, 8.0);
            let on = self.playback.current().is_some() && self.playback.context == n;
            let label = sub(b, H + 3.0, 4.0, b.width() - H - 10.0, H - 8.0);
            wrapped(
                ui,
                label,
                library.name(n),
                13.5,
                Weight::Semibold,
                if on { ACCENT } else { WHITE },
            );
            if tapped {
                self.open(ui, n);
            }
        }
    }

    /// A row of covers that scrolls sideways, from edge to edge.
    fn shelf(&mut self, ui: &mut Ui, key: &str, cards: &[usize]) {
        // The third card peeks in, which says that there is more.
        let w = ((ui.available_width() - PAD - 24.0) / 2.35)
            .clamp(124.0, 168.0)
            .round();
        let a = row(ui, w + 50.0);
        if !a.intersects(&ui.clip) {
            return;
        }
        ui.in_rect(("shelf", key), a, |ui| {
            ScrollArea::horizontal().height(a.height()).show(ui, |ui| {
                ui.spacing = 0.0;
                ui.allocate(vec2(PAD, 1.0));
                for (i, &n) in cards.iter().enumerate() {
                    if i > 0 {
                        ui.allocate(vec2(12.0, 1.0));
                    }
                    self.card(ui, n, w);
                }
                ui.allocate(vec2(PAD, 1.0));
            });
        });
    }

    fn login_banner(&mut self, ui: &mut Ui) {
        let Some(streaming) = &self.streaming else {
            return;
        };
        let state = streaming.login_state();
        match state {
            LoginState::LoggedIn { .. } => {}
            LoginState::LoggedOut => {
                ui.space(12.0);
                let a = padded_row(ui, 64.0);
                plate(ui, a, 16.0, 0.0);
                let inner = a.shrink2(vec2(16.0, 0.0));
                text(
                    ui,
                    sub(inner, 0.0, 10.0, inner.width() - 110.0, 22.0),
                    "Stream from Spotify",
                    16.0,
                    Weight::Semibold,
                    WHITE,
                );
                text(
                    ui,
                    sub(inner, 0.0, 34.0, inner.width() - 110.0, 19.0),
                    "Sign in to search and play online.",
                    13.0,
                    Weight::Regular,
                    MUTED,
                );
                let btn = sub(inner, inner.width() - 100.0, 12.0, 100.0, 40.0);
                let (tapped, down) = tap(ui, "login-btn", btn, "Connect");
                let b = btn.shrink(2.0 * down);
                ui.painter().fill(b, Corner::Capsule, ACCENT);
                centered(ui, b, "Connect", 14.0, Weight::Semibold, INK);
                if tapped {
                    if let Some(s) = &self.streaming {
                        s.start_login();
                    }
                    ui.ctx.request_relayout();
                }
            }
            LoginState::Pending { user_code, uri } => {
                let pair_uri = uri.clone();
                if !std::mem::replace(&mut self.login_opened, true) {
                    if let Some(device) = &self.device {
                        device.open_url(&pair_uri);
                    }
                }
                ui.space(12.0);
                let a = padded_row(ui, 110.0);
                plate(ui, a, 16.0, 0.0);
                let inner = a.shrink2(vec2(16.0, 0.0));
                text(
                    ui,
                    sub(inner, 0.0, 10.0, inner.width(), 22.0),
                    "Enter this code in the browser",
                    14.0,
                    Weight::Regular,
                    MUTED,
                );
                centered(
                    ui,
                    sub(inner, 0.0, 34.0, inner.width(), 36.0),
                    &user_code,
                    28.0,
                    Weight::Bold,
                    ACCENT,
                );
                let btn = sub(inner, (inner.width() - 160.0) * 0.5, 74.0, 160.0, 32.0);
                let (tapped, down) = tap(ui, "open-pair", btn, "Open browser");
                let b = btn.shrink(2.0 * down);
                ui.painter().fill(b, Corner::Capsule, Color::white(0.13));
                centered(ui, b, "Open browser", 13.0, Weight::Semibold, ACCENT);
                if tapped {
                    if let Some(device) = &self.device {
                        device.open_url(&pair_uri);
                    }
                }
                ui.ctx
                    .request_repaint_after(std::time::Duration::from_secs(2));
            }
            LoginState::Failed(ref msg) => {
                ui.space(12.0);
                let a = padded_row(ui, 64.0);
                plate(ui, a, 16.0, 0.0);
                let inner = a.shrink2(vec2(16.0, 0.0));
                text(
                    ui,
                    sub(inner, 0.0, 10.0, inner.width() - 90.0, 22.0),
                    msg,
                    14.0,
                    Weight::Regular,
                    PINK,
                );
                let btn = sub(inner, inner.width() - 80.0, 12.0, 80.0, 40.0);
                let (tapped, down) = tap(ui, "retry-btn", btn, "Retry");
                let b = btn.shrink(2.0 * down);
                ui.painter().fill(b, Corner::Capsule, Color::white(0.13));
                centered(ui, b, "Retry", 14.0, Weight::Semibold, WHITE);
                if tapped {
                    if let Some(s) = &self.streaming {
                        s.start_login();
                    }
                    ui.ctx.request_relayout();
                }
            }
        }
    }

    fn card(&mut self, ui: &mut Ui, n: usize, w: f32) {
        let library = self.playback.library.clone();
        let a = ui.allocate(vec2(w, w + 50.0));
        if !a.intersects(&ui.clip) {
            return;
        }
        let (tapped, down) = tap(ui, ("card", n), a, library.name(n));
        let art = sub(a, 0.0, 0.0, w, w);
        self.art.paint(ui, art.shrink(3.0 * down), n, 14.0);
        let on = self.playback.current().is_some() && self.playback.context == n;
        text(
            ui,
            sub(a, 2.0, w + 7.0, w - 4.0, 21.0),
            library.name(n),
            14.5,
            Weight::Semibold,
            if on { ACCENT } else { WHITE },
        );
        let by = library
            .collections
            .get(n)
            .map_or("Your favourites", |c| &c.by);
        text(
            ui,
            sub(a, 2.0, w + 29.0, w - 4.0, 19.0),
            by,
            13.0,
            Weight::Regular,
            MUTED,
        );
        if tapped {
            self.open(ui, n);
        }
    }
}
