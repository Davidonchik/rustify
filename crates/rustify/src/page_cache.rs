//! Stale-while-revalidate disk cache for UI pages so startup and navigation
//! render immediately while fresh data loads in the background.
//!
//! Stores only public/catalog page data under `<data_dir>/cache/pages/<account>/`.
//! Auth tokens, refresh tokens, `dbrts`, and session files are never written here.

use crate::model::{Page, Route};
use rustify_core::catalog::{
    AlbumPage, ArtistPage, BrowseCard, HomeData, LibraryV3, PlaylistPage, RecentsPage, Track,
    UserProfileView,
};
use rustify_core::{actions, user_data};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
enum CachedPage {
    Home(HomeData),
    Browse(Vec<BrowseCard>),
    Library(LibraryV3),
    List(PlaylistPage),
    Album(AlbumPage),
    Artist(ArtistPage),
    Track(Track),
    Recent(RecentsPage),
    Profile(actions::UserProfile),
    User(UserProfileView),
}

impl CachedPage {
    fn from_page(page: &Page) -> Option<Self> {
        Some(match page {
            Page::Home(h) => Self::Home(h.clone()),
            Page::Browse(b) => Self::Browse(b.clone()),
            Page::Library(l) => Self::Library(l.clone()),
            Page::List(l) => Self::List(l.clone()),
            Page::Album(a) => Self::Album(a.clone()),
            Page::Artist(a) => Self::Artist(a.clone()),
            Page::Track(t) => Self::Track(t.clone()),
            Page::Recent(r) => Self::Recent(r.clone()),
            Page::Profile(p) => Self::Profile(p.clone()),
            Page::User(u) => Self::User(u.clone()),
            Page::Search(_) | Page::Show(..) | Page::Episode(_) | Page::Files(_) | Page::Lyrics(_) | Page::Cards(_) => {
                return None;
            }
        })
    }

    fn into_page(self) -> Page {
        match self {
            Self::Home(h) => Page::Home(h),
            Self::Browse(b) => Page::Browse(b),
            Self::Library(l) => Page::Library(l),
            Self::List(l) => Page::List(l),
            Self::Album(a) => Page::Album(a),
            Self::Artist(a) => Page::Artist(a),
            Self::Track(t) => Page::Track(t),
            Self::Recent(r) => Page::Recent(r),
            Self::Profile(p) => Page::Profile(p),
            Self::User(u) => Page::User(u),
        }
    }
}

fn route_key(route: &Route) -> Option<String> {
    match route {
        Route::Home(facet) => Some(format!("home:{facet}")),
        Route::Search(q) if q.is_empty() => Some("browse".into()),
        Route::Library(folder) => Some(format!("library:{folder}")),
        Route::Item(uri, offset) => Some(format!("item:{}:{offset}", rustify_core::downloads::canonical_uri(uri))),
        Route::User(id) => Some(format!("user:{id}")),
        Route::Recents(offset) => Some(format!("recents:{offset}")),
        Route::Profile => Some("profile".into()),
        Route::Search(_) | Route::Files | Route::Downloads | Route::Settings | Route::Themes | Route::Theme(_) | Route::Lyrics(_) | Route::Cards(_) => None,
    }
}

fn fnv1a_hex(s: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn path_in(base: &Path, account: &str, route: &Route) -> Option<PathBuf> {
    if account.is_empty() {
        return None;
    }
    let key = route_key(route)?;
    Some(
        base.join(fnv1a_hex(account))
            .join(format!("{}.json", fnv1a_hex(&key))),
    )
}

fn base_dir() -> PathBuf {
    user_data::data_dir().join("cache").join("pages")
}

pub fn load(account: &str, route: &Route) -> Option<Page> {
    load_in(&base_dir(), account, route)
}

const MAX_CACHED_PAGES_PER_ACCOUNT: usize = 256;

pub fn save(account: &str, route: &Route, page: &Page) {
    let base = base_dir();
    save_in(&base, account, route, page);
    prune_account_in(&base, account, MAX_CACHED_PAGES_PER_ACCOUNT);
}

pub fn clear_all() -> std::io::Result<()> {
    clear_all_in(&base_dir())
}

fn clear_all_in(base: &Path) -> std::io::Result<()> {
    match fs::remove_dir_all(base) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn prune_account_in(base: &Path, account: &str, max_files: usize) {
    if account.is_empty() {
        return;
    }
    let dir = base.join(fnv1a_hex(account));
    let Ok(read) = fs::read_dir(&dir) else {
        return;
    };
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = read
        .filter_map(Result::ok)
        .filter_map(|e| {
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                return None;
            }
            let modified = e.metadata().ok()?.modified().ok()?;
            Some((modified, path))
        })
        .collect();
    if entries.len() <= max_files {
        return;
    }
    entries.sort_by_key(|(modified, _)| *modified);
    let remove = entries.len() - max_files;
    for (_, path) in entries.into_iter().take(remove) {
        let _ = fs::remove_file(path);
    }
}

fn load_in(base: &Path, account: &str, route: &Route) -> Option<Page> {
    let path = path_in(base, account, route)?;
    let bytes = fs::read(path).ok()?;
    let cached: CachedPage = serde_json::from_slice(&bytes).ok()?;
    Some(cached.into_page())
}

fn save_in(base: &Path, account: &str, route: &Route, page: &Page) {
    let Some(path) = path_in(base, account, route) else {
        return;
    };
    let Some(cached) = CachedPage::from_page(page) else {
        return;
    };
    let Ok(bytes) = serde_json::to_vec(&cached) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("json.tmp");
    if fs::write(&tmp, bytes).is_ok() {
        if fs::rename(&tmp, &path).is_err() {
            let _ = fs::remove_file(&tmp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustify_core::catalog::{LibraryItem, LibraryKind};

    #[test]
    fn roundtrip_is_account_scoped() {
        let dir = std::env::temp_dir().join(format!("rustify_page_cache_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let route = Route::library();
        let page = Page::Library(LibraryV3 {
            items: vec![LibraryItem {
                uri: "spotify:playlist:test".into(),
                kind: LibraryKind::Playlist,
                name: "Cached".into(),
                ..Default::default()
            }],
            total_count: 1,
        });
        save_in(&dir, "alice", &route, &page);
        match load_in(&dir, "alice", &route) {
            Some(Page::Library(lib)) => {
                assert_eq!(lib.items.len(), 1);
                assert_eq!(lib.items[0].name, "Cached");
            }
            _ => panic!("expected cached library page"),
        }
        assert!(load_in(&dir, "bob", &route).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn clear_and_prune_work() {
        let dir = std::env::temp_dir().join(format!("rustify_page_cache_prune_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let page = Page::Library(LibraryV3::default());
        for i in 0..5 {
            save_in(&dir, "alice", &Route::Item(format!("spotify:album:{i}"), 0), &page);
        }
        prune_account_in(&dir, "alice", 2);
        let remaining = fs::read_dir(dir.join(fnv1a_hex("alice")))
            .unwrap()
            .filter_map(Result::ok)
            .count();
        assert_eq!(remaining, 2);
        clear_all_in(&dir).unwrap();
        assert!(!dir.exists());
    }
}
