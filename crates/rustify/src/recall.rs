//! Playlists and Liked Songs as they were on the last visit. They are there at once the next time,
//! and the answer of Spotify takes their place when it comes. They are kept like the covers, one file
//! for each list, in a folder of their own.
use crate::cover_cache::{bytes_in, cache_root, clear_in, load_at, prune_at, store_at};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use rustify_core::catalog::PlaylistPage;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Enough for some hundred lists: a thousand songs take about 140 KB.
const DISK_BUDGET: u64 = 8 * 1024 * 1024;
/// Spotify puts other songs into its own lists, into many of them every day.
const MIX_LASTS: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Serialize, Deserialize)]
struct Remembered<T> {
    /// When Spotify sent it, in seconds.
    at: u64,
    list: T,
}

fn dir() -> PathBuf {
    cache_root().join("lists")
}

/// The texts are in the language of the app, and who owns a list depends on who looks at it.
fn reader(user: &str) -> String {
    format!("{user} {}", rustify_core::client::language_code().unwrap_or_default())
}

fn seconds(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

fn load_in(dir: &Path, reader: &str, uri: &str, now: SystemTime) -> Option<PlaylistPage> {
    let bytes = load_at(dir, &format!("{reader} {uri}"))?;
    let mut text = Vec::new();
    GzDecoder::new(&bytes[..]).read_to_end(&mut text).ok()?;
    let Remembered { at, list } = serde_json::from_slice::<Remembered<PlaylistPage>>(&text).ok()?;
    let over = list.owner == "Spotify" && seconds(now).saturating_sub(at) > MIX_LASTS.as_secs();
    (list.uri == uri && !over).then_some(PlaylistPage { recalled: true, ..list })
}

fn store_in(dir: &Path, reader: &str, list: &PlaylistPage, now: SystemTime) {
    let Ok(text) = serde_json::to_vec(&Remembered { at: seconds(now), list }) else { return };
    let mut zip = GzEncoder::new(Vec::new(), Compression::fast());
    if let Ok(bytes) = zip.write_all(&text).and_then(|()| zip.finish()) {
        store_at(dir, &format!("{reader} {}", list.uri), &bytes, false);
        prune_at(dir, DISK_BUDGET)
    }
}

pub fn load(user: &str, uri: &str) -> Option<PlaylistPage> {
    load_in(&dir(), &reader(user), uri, SystemTime::now())
}

pub fn store(user: &str, list: &PlaylistPage) {
    store_in(&dir(), &reader(user), list, SystemTime::now())
}

pub fn bytes() -> u64 {
    bytes_in(&dir()).unwrap_or(0)
}

pub fn clear() {
    let _ = clear_in(&dir());
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustify_core::catalog::{ImageSet, ImageSource, PlaylistMember, Track};
    use rustify_core::feed::FeedLink;

    const MIRA: &str = "mira en";

    /// A folder for one test, and nothing in it.
    fn folder() -> std::path::PathBuf {
        let name = std::thread::current().name().unwrap_or_default().replace("::", "-");
        let dir = std::env::temp_dir().join(format!("rustify-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn list(uri: &str, owner: &str) -> PlaylistPage {
        let person = |name: &str| PlaylistMember { name: name.into(), username: name.to_lowercase() };
        let art = ImageSet { sources: vec![ImageSource { url: "https://i.scdn.co/image/a".into(), width: Some(300), height: Some(300) }] };
        let song = |n: u32| Track {
            uri: format!("spotify:track:{n}"),
            title: format!("Ночь {n}"),
            added_at: "2026-12-31T20:00:00Z".into(),
            duration_ms: 1000,
            playable: true,
            art: art.clone(),
            ..Default::default()
        };
        PlaylistPage {
            uri: uri.into(),
            title: "Late".into(),
            description: "For the night".into(),
            owner: owner.into(),
            owner_id: owner.to_lowercase(),
            art: art.clone(),
            color: Some(0x8056fa),
            tracks: (0..3).map(song).collect(),
            uids: vec!["a".into(), "b".into(), "c".into()],
            members: vec![person("Mira")],
            added_by: vec![person("Mira"), person("Oda"), person("Mira")],
            total_tracks: 4,
            total_ms: 3000,
            feed: Some(FeedLink { uri: "spotify:watch-feed:p".into(), art }),
            made_for: "Mira".into(),
            public: Some(false),
            ..Default::default()
        }
    }

    #[test]
    fn a_list_is_remembered_as_it_was() {
        let (dir, now) = (&folder(), SystemTime::now());
        let page = list("spotify:playlist:p", "You");
        store_in(dir, MIRA, &page, now);

        let again = load_in(dir, MIRA, &page.uri, now).expect("the list of the last visit");
        assert!(again.recalled, "it is not the answer of Spotify");
        assert_eq!(format!("{:?}", PlaylistPage { recalled: false, ..again }), format!("{page:?}"));

        assert!(load_in(dir, "oda en", &page.uri, now).is_none(), "it belongs to somebody else");
        assert!(load_in(dir, "mira de", &page.uri, now).is_none(), "its texts are in another language");
        assert!(load_in(dir, MIRA, "spotify:playlist:q", now).is_none());

        // The next answer replaces it.
        store_in(dir, MIRA, &PlaylistPage { tracks: Vec::new(), ..page.clone() }, now);
        assert!(load_in(dir, MIRA, &page.uri, now).unwrap().tracks.is_empty());

        assert!(bytes_in(dir).unwrap() > 0);
        clear_in(dir).unwrap();
        assert!(load_in(dir, MIRA, &page.uri, now).is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_damaged_file_is_no_list() {
        let (dir, now) = (&folder(), SystemTime::now());
        let page = list("spotify:playlist:p", "You");
        store_in(dir, MIRA, &page, now);
        let file = std::fs::read_dir(dir).unwrap().next().expect("a file").unwrap().path();
        let whole = std::fs::read(&file).unwrap();
        for bytes in [&whole[..whole.len() / 2], b"{}"] {
            std::fs::write(&file, bytes).unwrap();
            assert!(load_in(dir, MIRA, &page.uri, now).is_none());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Yesterday's songs of a mix would only flash by.
    #[test]
    fn a_list_that_spotify_fills_is_remembered_for_some_hours() {
        let (dir, now) = (&folder(), SystemTime::now());
        let (mix, own) = (list("spotify:playlist:mix", "Spotify"), list("spotify:playlist:own", "You"));
        for page in [&mix, &own] {
            store_in(dir, MIRA, page, now);
        }
        let found = |hours: u64| [&mix, &own].map(|p| load_in(dir, MIRA, &p.uri, now + Duration::from_secs(hours * 3600)).is_some());
        assert_eq!(found(1), [true, true]);
        assert_eq!(found(12), [false, true]);
        assert_eq!(found(24 * 90), [false, true]);
        let _ = std::fs::remove_dir_all(dir);
    }
}
