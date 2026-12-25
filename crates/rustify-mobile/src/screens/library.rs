//! Everything the listener keeps, as a list.

use rust_glass::prelude::*;
use rustify_core::catalog::LibraryKind;

use super::{nothing, title};
use crate::Rustify;
use crate::kit::*;
use crate::library::Kind;
use crate::streaming::LoginState;

impl Rustify {
    pub(super) fn library(&mut self, ui: &mut Ui) {
        title(ui, "Your Library");
        ui.space(4.0);

        let logged_in = self
            .streaming
            .as_ref()
            .is_some_and(|s| matches!(s.login_state(), LoginState::LoggedIn { .. }));

        if logged_in {
            self.spotify_library_screen(ui);
        } else {
            self.local_library_screen(ui);
        }
    }

    fn spotify_library_screen(&mut self, ui: &mut Ui) {
        if let Some(n) = chips(ui, &["All", "Playlists", "Albums", "Artists"], self.library_filter) {
            self.library_filter = n;
            ui.ctx.request_relayout();
        }
        ui.space(10.0);

        let Some(lib) = &self.spotify_library else {
            if self.library_loading {
                ui.space(40.0);
                let a = padded_row(ui, 24.0);
                centered(ui, a, "Loading\u{2026}", 15.0, Weight::Regular, MUTED);
            } else {
                nothing(ui, Icon::Library, "Your library is empty", "Save some music on Spotify");
            }
            return;
        };

        let filter = self.library_filter;
        let items: Vec<usize> = lib
            .items
            .iter()
            .enumerate()
            .filter(|(_, item)| match filter {
                1 => matches!(item.kind, LibraryKind::Playlist | LibraryKind::LikedSongs),
                2 => item.kind == LibraryKind::Album,
                3 => item.kind == LibraryKind::Artist,
                _ => true,
            })
            .map(|(i, _)| i)
            .collect();

        if items.is_empty() {
            nothing(ui, Icon::Library, "Nothing here", "Choose another filter");
            return;
        }

        let lib = self.spotify_library.clone().unwrap();
        for idx in items {
            let item = &lib.items[idx];
            let a = row(ui, 76.0);
            if !a.intersects(&ui.clip) {
                continue;
            }
            let (tapped, down) = tap(ui, ("lib-item", idx), a, &item.name);
            if down > 0.01 {
                ui.painter()
                    .fill(a.shrink2(vec2(8.0, 2.0)), 16.0, Color::white(0.09 * down));
            }

            let art_rect = sub(a, PAD, 8.0, 60.0, 60.0);
            let round = if item.kind == LibraryKind::Artist { 30.0 } else { 10.0 };
            if let Some(img_id) = item.art.pick(640).and_then(|url| self.art_cache.get(&url)) {
                ui.painter().image(art_rect, round, img_id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
            } else {
                let placeholder_icon = match item.kind {
                    LibraryKind::Artist => Icon::User,
                    _ => Icon::Music,
                };
                ui.painter().fill(art_rect, round, Color::white(0.08));
                ui.painter().icon(art_rect.center(), 24.0, placeholder_icon, MUTED);
            }

            let x = PAD + 74.0;
            let w = a.width() - x - 36.0;
            text(
                ui,
                sub(a, x, 15.0, w, 23.0),
                &item.name,
                16.5,
                Weight::Semibold,
                WHITE,
            );

            let subtitle = match item.kind {
                LibraryKind::Playlist => format!("Playlist · {}", item.subtitle),
                LibraryKind::LikedSongs => "Playlist · Liked Songs".into(),
                LibraryKind::Album => format!("Album · {}", item.subtitle),
                LibraryKind::Artist => "Artist".into(),
                LibraryKind::Folder => format!("Folder · {}", item.subtitle),
                LibraryKind::Show => format!("Podcast · {}", item.subtitle),
                _ => item.subtitle.clone(),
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
                self.open_spotify_detail(&item.uri);
            }
        }
    }

    fn local_library_screen(&mut self, ui: &mut Ui) {
        if let Some(n) = chips(ui, &["All", "Playlists", "Albums"], self.filter) {
            self.filter = n;
            ui.ctx.request_relayout();
        }
        ui.space(10.0);
        let filter = self.filter;
        let library = self.playback.library.clone();
        let collections = &library.collections;
        let of = |kind| (0..collections.len()).filter(move |&n| collections[n].kind == kind);
        let playlists = of(Kind::Playlist).filter(|_| filter != 2);
        let albums = of(Kind::Album).filter(|_| filter != 1);
        let liked = (filter != 2).then_some(library.liked());
        let list: Vec<usize> = liked.into_iter().chain(playlists).chain(albums).collect();
        for n in list {
            self.collection_row(ui, n);
        }
    }
}
