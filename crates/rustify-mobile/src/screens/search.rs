//! The search field, tiles to browse, and what the sample music has to offer for a query.

use rust_glass::prelude::*;

use rustify_core::catalog::EntityKind;

use super::{nothing, section, title};
use crate::Rustify;
use crate::kit::*;
use crate::library::Library;
use crate::sample::{GENRES, genre};
use crate::streaming::LoginState;

/// Tracks whose title, artist, album or genre contain `query`, and collections whose name or
/// artist do.
fn matches(library: &Library, query: &str) -> (Vec<usize>, Vec<usize>) {
    let q = query.trim().to_lowercase();
    let has = |s: &str| s.to_lowercase().contains(&q);
    let tracks = (0..library.tracks.len())
        .filter(|&t| {
            let t = &library.tracks[t];
            has(&t.title)
                || has(&t.artist)
                || has(t.genre)
                || (library.real && has(library.name(t.album)))
        })
        .collect();
    let collections = (0..library.collections.len())
        .filter(|&n| has(&library.collections[n].name) || has(&library.collections[n].by))
        .collect();
    (tracks, collections)
}

impl Rustify {
    pub(super) fn search(&mut self, ui: &mut Ui) {
        title(ui, "Search");
        ui.space(8.0);
        let a = padded_row(ui, 48.0);
        let typed = !self.query.is_empty();
        let field = ui.in_rect("field", a, |ui| {
            ui.search_field(&mut self.query, "Songs, artists, albums")
        });
        if field.changed() {
            self.online_changed = Some(ui.ctx.time);
            ui.ctx.request_relayout();
        }
        // The cross of the field is small: give it a target a finger can hit.
        if typed {
            let cross = sub(a, a.width() - 46.0, 2.0, TOUCH, TOUCH);
            if tap(ui, "clear", cross, "Clear search").0 {
                self.query.clear();
                self.online_results.clear();
                self.online_query.clear();
                self.online_changed = None;
                ui.ctx.request_relayout();
            }
        }
        let query = self.query.clone();
        let now = ui.ctx.time;
        self.maybe_online_search(&query, now);
        if self.online_searching || self.art_cache.has_pending() {
            ui.ctx
                .request_repaint_after(std::time::Duration::from_millis(100));
        }
        let library = self.playback.library.clone();
        let logged_in = self
            .streaming
            .as_ref()
            .is_some_and(|s| matches!(s.login_state(), LoginState::LoggedIn { .. }));
        if self.query.trim().is_empty() {
            if logged_in {
                self.search_landing(ui);
            } else if library.real {
                ui.space(24.0);
                nothing(
                    ui,
                    Icon::Search,
                    "Search your music",
                    "By title, artist or album.",
                );
            } else {
                section(ui, "Browse all");
                self.genre_tiles(ui);
            }
            return;
        }
        let (tracks, collections) = matches(&library, &self.query);
        let has_local = !tracks.is_empty() || !collections.is_empty();
        let has_online = !self.online_results.is_empty();
        if !has_local && !has_online && !self.online_searching {
            ui.space(24.0);
            nothing(
                ui,
                Icon::Search,
                "No results",
                "Try a song, an artist or a genre.",
            );
            return;
        }
        if !tracks.is_empty() {
            if has_online {
                section(ui, "On this device");
            } else {
                section(ui, "Songs");
            }
            for t in tracks {
                let album = library.tracks[t].album;
                let at = library.collections[album]
                    .tracks
                    .iter()
                    .position(|&n| n == t)
                    .unwrap_or(0);
                self.track_row(ui, album, at, t);
            }
        }
        if !collections.is_empty() {
            section(ui, "Albums and playlists");
            for n in collections {
                self.collection_row(ui, n);
            }
        }
        if has_online {
            section(ui, "Spotify");
            self.online_track_rows(ui);
        } else if self.online_searching {
            section(ui, "Spotify");
            ui.space(8.0);
            let a = padded_row(ui, 24.0);
            text(
                ui,
                a,
                "Searching\u{2026}",
                14.0,
                Weight::Regular,
                MUTED,
            );
        }
    }

    fn online_track_rows(&mut self, ui: &mut Ui) {
        let results: Vec<(usize, String, String, f32, Option<ImageId>)> = self
            .online_results
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let thumb = t.art_url.as_ref().and_then(|url| self.art_cache.get(url));
                (
                    i,
                    t.title.clone(),
                    t.artist.clone(),
                    t.seconds,
                    thumb,
                )
            })
            .collect();
        for (i, title, artist, seconds, thumb) in results {
            let a = row(ui, 62.0);
            if !a.intersects(&ui.clip) {
                continue;
            }
            let (tapped, down) = tap(ui, ("online", i), a, &title);
            if down > 0.01 {
                ui.painter()
                    .fill(a.shrink2(vec2(8.0, 2.0)), 14.0, Color::white(0.08 * down));
            }
            let x = if thumb.is_some() { PAD + 52.0 } else { PAD + 12.0 };
            if let Some(id) = thumb {
                let art = sub(a, PAD, 7.0, 46.0, 46.0);
                ui.painter().image(
                    art,
                    8.0,
                    id,
                    rect(0.0, 0.0, 1.0, 1.0),
                    Color::WHITE,
                );
            }
            let w = a.width() - x - 16.0;
            text(
                ui,
                sub(a, x, 10.0, w, 22.0),
                &title,
                16.0,
                Weight::Semibold,
                WHITE,
            );
            let line = format!("{} \u{b7} {}", artist, clock(seconds));
            text(
                ui,
                sub(a, x, 33.0, w, 19.0),
                &line,
                13.0,
                Weight::Regular,
                MUTED,
            );
            if tapped {
                let results: Vec<_> = self.online_results.drain(..).collect();
                self.play_online(ui.ctx, &results, i);
                self.online_results = results;
                ui.ctx.request_relayout();
            }
        }
    }

    fn search_landing(&mut self, ui: &mut Ui) {
        let has_recents = self
            .recent_items
            .as_ref()
            .is_some_and(|r| !r.items.is_empty());
        if has_recents {
            section(ui, "Recent");
            self.recent_rows(ui);
        }
        let has_browse = self
            .browse_cards
            .as_ref()
            .is_some_and(|c| !c.is_empty());
        if has_browse {
            section(ui, "Browse all");
            self.browse_tiles(ui);
        }
        if !has_recents && !has_browse {
            ui.space(24.0);
            nothing(ui, Icon::Search, "Search music", "Local and Spotify.");
        }
    }

    fn recent_rows(&mut self, ui: &mut Ui) {
        let recents = match &self.recent_items {
            Some(r) => r.items.clone(),
            None => return,
        };
        let limit = recents.len().min(10);
        for idx in 0..limit {
            let item = &recents[idx];
            let a = row(ui, 76.0);
            if !a.intersects(&ui.clip) {
                continue;
            }
            let (tapped, down) = tap(ui, ("recent", idx), a, &item.title);
            if down > 0.01 {
                ui.painter()
                    .fill(a.shrink2(vec2(8.0, 2.0)), 16.0, Color::white(0.09 * down));
            }
            let art_rect = sub(a, PAD, 8.0, 60.0, 60.0);
            let round = if item.kind == EntityKind::Artist {
                30.0
            } else {
                10.0
            };
            if let Some(img_id) = item.art.pick(640).and_then(|url| self.art_cache.get(&url)) {
                ui.painter().image(
                    art_rect,
                    round,
                    img_id,
                    rect(0.0, 0.0, 1.0, 1.0),
                    Color::WHITE,
                );
            } else {
                let icon = match item.kind {
                    EntityKind::Artist => Icon::User,
                    _ => Icon::Music,
                };
                ui.painter().fill(art_rect, round, Color::white(0.08));
                ui.painter().icon(art_rect.center(), 24.0, icon, MUTED);
            }
            let x = PAD + 74.0;
            let w = a.width() - x - 36.0;
            text(
                ui,
                sub(a, x, 15.0, w, 23.0),
                &item.title,
                16.5,
                Weight::Semibold,
                WHITE,
            );
            let kind_label = match item.kind {
                EntityKind::Album => "Album",
                EntityKind::Playlist => "Playlist",
                EntityKind::Artist => "Artist",
                EntityKind::Track => "Song",
                EntityKind::Other => "Item",
            };
            let subtitle = if item.subtitle.is_empty() {
                kind_label.to_string()
            } else {
                format!("{kind_label} \u{b7} {}", item.subtitle)
            };
            text(
                ui,
                sub(a, x, 40.0, w, 20.0),
                &subtitle,
                13.5,
                Weight::Regular,
                MUTED,
            );
            if tapped {
                let uri = item.uri.clone();
                match item.kind {
                    EntityKind::Track => {
                        self.query = item.title.clone();
                        ui.ctx.request_relayout();
                    }
                    _ => {
                        self.open_spotify_detail(&uri);
                    }
                }
            }
        }
    }

    fn browse_tiles(&mut self, ui: &mut Ui) {
        let cards = match &self.browse_cards {
            Some(c) => c.clone(),
            None => return,
        };
        const H: f32 = 96.0;
        const GAP: f32 = 10.0;
        let lines = cards.len().div_ceil(2) as f32;
        let a = padded_row(ui, lines * (H + GAP) - GAP);
        let w = (a.width() - GAP) * 0.5;
        for (i, card) in cards.iter().enumerate() {
            let b = sub(
                a,
                (i % 2) as f32 * (w + GAP),
                (i / 2) as f32 * (H + GAP),
                w,
                H,
            );
            let (tapped, down) = tap(ui, ("browse", i), b, &card.title);
            let color = Color::hex(card.color);
            let b = b.shrink(2.0 * down);
            ui.painter()
                .gradient(b, 18.0, color, color.lerp(INK, 0.6), vec2(0.6, 1.0));
            if let Some(img_id) = card.art.pick(640).and_then(|url| self.art_cache.get(&url)) {
                let art = Rect::from_min_size(b.max - vec2(62.0, 62.0), vec2(52.0, 52.0));
                ui.painter().shadow(art, 8.0, 10.0, Color::black(0.35));
                ui.painter().image(
                    art,
                    8.0,
                    img_id,
                    rect(0.0, 0.0, 1.0, 1.0),
                    Color::WHITE,
                );
            }
            text(
                ui,
                sub(b, 14.0, 10.0, b.width() - 24.0, 24.0),
                &card.title,
                17.0,
                Weight::Bold,
                WHITE,
            );
            if tapped {
                self.query = card.title.clone();
                ui.ctx.request_relayout();
            }
        }
    }

    fn genre_tiles(&mut self, ui: &mut Ui) {
        const H: f32 = 96.0;
        const GAP: f32 = 10.0;
        let lines = GENRES.len().div_ceil(2) as f32;
        let a = padded_row(ui, lines * (H + GAP) - GAP);
        let w = (a.width() - GAP) * 0.5;
        for (i, &(label, color)) in GENRES.iter().enumerate() {
            let b = sub(
                a,
                (i % 2) as f32 * (w + GAP),
                (i / 2) as f32 * (H + GAP),
                w,
                H,
            );
            let (tapped, down) = tap(ui, ("genre", label), b, label);
            let color = Color::hex(color);
            let b = b.shrink(2.0 * down);
            ui.painter()
                .gradient(b, 18.0, color, color.lerp(INK, 0.6), vec2(0.6, 1.0));
            // The cover of an album of this genre, in the corner.
            if let Some(n) = (0..6).find(|&n| genre(n) == label) {
                let art = Rect::from_min_size(b.max - vec2(62.0, 62.0), vec2(52.0, 52.0));
                ui.painter().shadow(art, 8.0, 10.0, Color::black(0.35));
                self.art.paint(ui, art, n, 8.0);
            }
            text(
                ui,
                sub(b, 14.0, 10.0, b.width() - 24.0, 24.0),
                label,
                17.0,
                Weight::Bold,
                WHITE,
            );
            if tapped {
                self.query = label.into();
                ui.ctx.request_relayout();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_query_finds_songs_and_collections_without_regard_to_case() {
        let library = Library::sample();
        let (tracks, collections) = matches(&library, "  NOVA ");
        assert_eq!(tracks, vec![0, 1, 2, 3]);
        assert_eq!(collections, vec![0]);
        assert!(!matches(&library, "jazz").0.is_empty());
        assert_eq!(matches(&library, "zzz"), (vec![], vec![]));
        assert_eq!(library.name(collections[0]), "Lighthouse Frequencies");
    }
}
