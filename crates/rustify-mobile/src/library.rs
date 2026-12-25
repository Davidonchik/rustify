//! The music the app shows: what is on the device, or the made-up music of the preview.
//!
//! Tracks and collections are known by their position in here. Another [`Library`] numbers them
//! anew, so [`crate::state::Playback::set_library`] carries the listener's choices over.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::sample;

/// What is played by Symphonia.
const EXTENSIONS: [&str; 7] = ["mp3", "m4a", "aac", "flac", "ogg", "oga", "wav"];

pub struct Track {
    pub title: String,
    pub artist: String,
    /// The collection of the album, whose cover the track wears.
    pub album: usize,
    /// How long it is. 0 if the file does not say.
    pub seconds: f32,
    /// `None` for made-up music, which makes no sound.
    pub path: Option<PathBuf>,
    /// Empty if unknown.
    pub genre: &'static str,
    /// Spotify track URI for online tracks.
    pub uri: Option<String>,
    /// Cover art URL for online tracks.
    pub art_url: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Album,
    Playlist,
}

pub struct Collection {
    pub name: String,
    /// The artist of an album, a short description of a playlist.
    pub by: String,
    pub kind: Kind,
    pub tracks: Vec<usize>,
}

#[derive(Default)]
pub struct Library {
    pub tracks: Vec<Track>,
    pub collections: Vec<Collection>,
    /// Read from files, not made up.
    pub real: bool,
}

/// A file and what tells whether it changed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileStamp {
    pub path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

/// The audio files under `root`, sorted by path. Hidden files and links are left out.
pub fn list(root: &Path) -> Vec<FileStamp> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<FileStamp>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            // Of the link itself, so that no link is followed around in circles.
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            let path = entry.path();
            if meta.is_dir() && depth < 16 {
                walk(&path, depth + 1, out);
            } else if meta.is_file()
                && path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
            {
                out.push(FileStamp {
                    path,
                    len: meta.len(),
                    modified: meta.modified().ok(),
                });
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 0, &mut out);
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

const UNKNOWN_ARTIST: &str = "Unknown artist";
pub const UNKNOWN_ALBUM: &str = "Unknown album";

impl Library {
    /// Where the Liked Songs list is. It has no entry in `collections`: its tracks are what
    /// the listener liked.
    pub fn liked(&self) -> usize {
        self.collections.len()
    }

    /// The name of a collection, Liked Songs included.
    pub fn name(&self, n: usize) -> &str {
        self.collections.get(n).map_or("Liked Songs", |c| &c.name)
    }

    /// Reads the tags of `files`. A file that cannot be read is listed under its own name, so
    /// that playing it can say what is wrong. `everything` describes the list of all songs.
    pub fn read(files: &[FileStamp], everything: &str) -> Self {
        struct Read {
            tags: rustify_audio::Tags,
            title: String,
            path: PathBuf,
        }
        let mut read: Vec<Read> = files
            .iter()
            .map(|f| {
                // A damaged file must not end the scan.
                let tags = std::panic::catch_unwind(|| rustify_audio::probe_tags(&f.path))
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                let title = tags.title.clone().unwrap_or_else(|| {
                    f.path
                        .file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned()
                });
                Read {
                    tags,
                    title,
                    path: f.path.clone(),
                }
            })
            .collect();
        read.sort_by_cached_key(|r| (r.title.to_lowercase(), r.path.clone()));
        if read.is_empty() {
            return Self {
                real: true,
                ..Self::default()
            };
        }

        // By album and whose it is. Without an album artist, the folder keeps apart two
        // albums of one name.
        let mut albums: BTreeMap<(String, String), Vec<usize>> = BTreeMap::new();
        for (i, r) in read.iter().enumerate() {
            let key = match &r.tags.album {
                None => (String::new(), String::new()),
                Some(album) => (
                    album.to_lowercase(),
                    r.tags.album_artist.as_ref().map_or_else(
                        || r.path.parent().unwrap_or(&r.path).display().to_string(),
                        |a| a.to_lowercase(),
                    ),
                ),
            };
            albums.entry(key).or_default().push(i);
        }

        let mut collections = vec![Collection {
            name: "All songs".into(),
            by: everything.into(),
            kind: Kind::Playlist,
            tracks: (0..read.len()).collect(),
        }];
        let mut album_of = vec![0; read.len()];
        for (_, mut tracks) in albums {
            tracks.sort_by_key(|&i| {
                let r = &read[i];
                (
                    r.tags.disc,
                    r.tags.track.unwrap_or(u32::MAX),
                    r.path.clone(),
                )
            });
            let first = &read[tracks[0]].tags;
            let artist = |i: usize| read[i].tags.artist.as_deref().unwrap_or(UNKNOWN_ARTIST);
            let by = first.album_artist.clone().unwrap_or_else(|| {
                let one = artist(tracks[0]);
                if tracks.iter().all(|&i| artist(i) == one) {
                    one.into()
                } else {
                    "Various artists".into()
                }
            });
            for &i in &tracks {
                album_of[i] = collections.len();
            }
            collections.push(Collection {
                name: first.album.clone().unwrap_or_else(|| UNKNOWN_ALBUM.into()),
                by,
                kind: Kind::Album,
                tracks,
            });
        }

        let tracks = read
            .into_iter()
            .zip(album_of)
            .map(|(r, album)| Track {
                title: r.title,
                artist: r.tags.artist.unwrap_or_else(|| UNKNOWN_ARTIST.into()),
                album,
                seconds: r.tags.duration_ms.unwrap_or(0) as f32 / 1000.0,
                path: Some(r.path),
                genre: "",
                uri: None,
                art_url: None,
            })
            .collect();
        Self {
            tracks,
            collections,
            real: true,
        }
    }

    /// The made-up music.
    pub fn sample() -> Self {
        Self {
            tracks: sample::TRACKS
                .iter()
                .map(|t| Track {
                    title: t.title.into(),
                    artist: t.artist.into(),
                    album: t.album,
                    seconds: t.seconds as f32,
                    path: None,
                    genre: sample::genre(t.album),
                    uri: None,
                    art_url: None,
                })
                .collect(),
            collections: sample::COLLECTIONS
                .iter()
                .map(|c| Collection {
                    name: c.name.into(),
                    by: c.by.into(),
                    kind: c.kind,
                    tracks: c.tracks.to_vec(),
                })
                .collect(),
            real: false,
        }
    }
}
