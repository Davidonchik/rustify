//! What is remembered between runs, in a file of the app's own: likes, the queue and where the
//! listener was in it. Tracks are known by path, as their numbers change with the library.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::library::{Collection, Kind, Library, Track};
use crate::state::{Playback, Repeat};

const HEADER: &str = "rustify 1";

/// A collection, by what stays the same from one reading of the music to the next.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Key {
    Liked,
    Named(Kind, String, String),
}

impl Key {
    fn of(library: &Library, n: usize) -> Self {
        library.collections.get(n).map_or(Self::Liked, |c| {
            Self::Named(c.kind, c.name.clone(), c.by.clone())
        })
    }

    fn find(&self, library: &Library) -> Option<usize> {
        match self {
            Self::Liked => Some(library.liked()),
            Self::Named(kind, name, by) => library
                .collections
                .iter()
                .position(|c| (&c.kind, &c.name, &c.by) == (kind, name, by)),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct OnlineEntry {
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub seconds: f32,
    pub art_url: Option<String>,
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Saved {
    pub shuffle: bool,
    pub repeat: Repeat,
    pub index: usize,
    pub position_ms: u64,
    pub context: Key,
    /// Newest first.
    pub recent: Vec<Key>,
    pub queue: Vec<String>,
    pub source: Vec<String>,
    pub liked: Vec<PathBuf>,
    pub liked_uris: Vec<String>,
    pub online: Vec<OnlineEntry>,
}

impl Saved {
    pub fn of(playback: &Playback) -> Self {
        let library = &playback.library;
        let idents = |tracks: &[usize]| -> Vec<String> {
            tracks
                .iter()
                .filter_map(|&t| {
                    let track = library.tracks.get(t)?;
                    if let Some(uri) = &track.uri {
                        Some(uri.clone())
                    } else {
                        track.path.as_ref().map(|p| p.to_string_lossy().into_owned())
                    }
                })
                .collect()
        };
        let liked_indices: Vec<usize> = playback.liked.iter().copied().collect();
        let path_liked = |tracks: &[usize]| -> Vec<PathBuf> {
            tracks
                .iter()
                .filter_map(|&t| library.tracks.get(t)?.path.clone())
                .collect()
        };
        let mut liked = path_liked(&liked_indices);
        liked.extend(playback.absent.iter().cloned());
        liked.sort();
        let liked_uris: Vec<String> = liked_indices
            .iter()
            .filter_map(|&t| library.tracks.get(t)?.uri.clone())
            .collect();
        Self {
            shuffle: playback.shuffle,
            repeat: playback.repeat,
            index: playback.index,
            position_ms: (playback.position * 1000.0) as u64,
            context: Key::of(library, playback.context),
            recent: playback
                .recent
                .iter()
                .map(|&n| Key::of(library, n))
                .collect(),
            queue: idents(&playback.queue),
            source: idents(&playback.source),
            liked,
            liked_uris,
            online: {
                let mut seen = std::collections::HashSet::new();
                playback
                    .queue
                    .iter()
                    .chain(playback.source.iter())
                    .chain(playback.liked.iter())
                    .filter_map(|&t| {
                        let track = library.tracks.get(t)?;
                        let uri = track.uri.as_ref()?;
                        if seen.insert(uri.clone()) {
                            Some(OnlineEntry {
                                uri: uri.clone(),
                                title: track.title.clone(),
                                artist: track.artist.clone(),
                                seconds: track.seconds,
                                art_url: track.art_url.clone(),
                            })
                        } else {
                            None
                        }
                    })
                    .collect()
            },
        }
    }

    /// Puts back what does not depend on the library, which is not read yet.
    pub fn apply_choices(&self, playback: &mut Playback) {
        playback.shuffle = self.shuffle;
        playback.repeat = self.repeat;
        playback.absent = self.liked.iter().cloned().collect();
        playback.liked_uris = self.liked_uris.iter().cloned().collect();
    }

    fn inject_online(&self, playback: &mut Playback) {
        let old = &playback.library;
        let existing_uris: HashSet<&str> = old
            .tracks
            .iter()
            .filter_map(|t| t.uri.as_deref())
            .collect();
        let missing: Vec<&OnlineEntry> = self
            .online
            .iter()
            .filter(|e| !existing_uris.contains(e.uri.as_str()))
            .collect();
        if missing.is_empty() {
            return;
        }
        let base = old.tracks.len();
        let col_index = old.collections.len();
        let mut tracks: Vec<Track> = old
            .tracks
            .iter()
            .map(|t| Track {
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album,
                seconds: t.seconds,
                path: t.path.clone(),
                genre: t.genre,
                uri: t.uri.clone(),
                art_url: t.art_url.clone(),
            })
            .collect();
        for e in &missing {
            tracks.push(Track {
                title: e.title.clone(),
                artist: e.artist.clone(),
                album: col_index,
                seconds: e.seconds,
                path: None,
                genre: "",
                uri: Some(e.uri.clone()),
                art_url: e.art_url.clone(),
            });
        }
        let mut collections: Vec<Collection> = old
            .collections
            .iter()
            .map(|c| Collection {
                name: c.name.clone(),
                by: c.by.clone(),
                kind: c.kind,
                tracks: c.tracks.clone(),
            })
            .collect();
        collections.push(Collection {
            name: "Restored".into(),
            by: format!("{} songs", missing.len()),
            kind: Kind::Playlist,
            tracks: (base..base + missing.len()).collect(),
        });
        let mut lib = Library {
            tracks,
            collections,
            real: old.real,
        };
        lib.real = old.real;
        playback.library = std::sync::Arc::new(lib);
    }

    /// Puts the queue back, paused, once [`Playback::library`] holds the music. If the song
    /// that was on is gone, there is no queue.
    pub fn apply_queue(&self, playback: &mut Playback) {
        if !self.online.is_empty() {
            self.inject_online(playback);
        }
        let library = playback.library.clone();
        let by_path: HashMap<&Path, usize> = library
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| Some((t.path.as_deref()?, i)))
            .collect();
        let by_uri: HashMap<&str, usize> = library
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| Some((t.uri.as_deref()?, i)))
            .collect();
        let resolve = |ident: &str| -> Option<usize> {
            if ident.starts_with("spotify:") {
                by_uri.get(ident).copied()
            } else {
                by_path.get(Path::new(ident)).copied()
            }
        };
        let found = |idents: &[String]| -> Vec<usize> {
            idents.iter().filter_map(|id| resolve(id)).collect()
        };
        playback.recent = self
            .recent
            .iter()
            .filter_map(|k| k.find(&library))
            .collect();
        playback.context = self.context.find(&library).unwrap_or(0);
        let current = self
            .queue
            .get(self.index)
            .and_then(|id| resolve(id));
        let Some(current) = current else {
            return;
        };
        let queue = found(&self.queue);
        let index = queue.iter().position(|&t| t == current).unwrap_or(0);
        let seconds = self.position_ms as f32 / 1000.0;
        let length = library.tracks[current].seconds;
        let position = if length > 0.0 {
            seconds.min(length)
        } else {
            seconds
        };
        playback.restore(queue, found(&self.source), index, position);
        for uri in &self.liked_uris {
            if let Some(&t) = by_uri.get(uri.as_str()) {
                playback.liked.insert(t);
            }
        }
    }

    pub fn encode(&self) -> String {
        fn escape(s: &str) -> String {
            s.replace('\\', "\\\\")
                .replace('\n', "\\n")
                .replace('\t', "\\t")
        }
        fn key(k: &Key) -> String {
            match k {
                Key::Liked => "liked".into(),
                Key::Named(kind, name, by) => {
                    let kind = match kind {
                        Kind::Album => "album",
                        Kind::Playlist => "playlist",
                    };
                    format!("{kind}\t{}\t{}", escape(name), escape(by))
                }
            }
        }
        let repeat = match self.repeat {
            Repeat::Off => "off",
            Repeat::All => "all",
            Repeat::One => "one",
        };
        let mut out = format!(
            "{HEADER}\nshuffle\t{}\nrepeat\t{repeat}\nindex\t{}\nposition\t{}\ncontext\t{}\n",
            self.shuffle,
            self.index,
            self.position_ms,
            key(&self.context)
        );
        for k in &self.recent {
            out += &format!("recent\t{}\n", key(k));
        }
        for (name, idents) in [("queue", &self.queue), ("source", &self.source)] {
            for id in idents {
                out += &format!("{name}\t{}\n", escape(id));
            }
        }
        for p in &self.liked {
            out += &format!("liked\t{}\n", escape(&p.to_string_lossy()));
        }
        for uri in &self.liked_uris {
            out += &format!("liked_uri\t{}\n", escape(uri));
        }
        for e in &self.online {
            out += &format!(
                "online\t{}\t{}\t{}\t{}\t{}\n",
                escape(&e.uri),
                escape(&e.title),
                escape(&e.artist),
                e.seconds,
                e.art_url.as_deref().unwrap_or(""),
            );
        }
        out + "end\n"
    }

    /// `None` for anything that is not a whole file of this form.
    pub fn decode(text: &str) -> Option<Self> {
        fn plain(s: &str) -> String {
            let mut out = String::with_capacity(s.len());
            let mut chars = s.chars();
            while let Some(c) = chars.next() {
                out.push(match c {
                    '\\' => match chars.next() {
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some(other) => other,
                        None => break,
                    },
                    c => c,
                });
            }
            out
        }
        fn key(s: &str) -> Option<Key> {
            if s == "liked" {
                return Some(Key::Liked);
            }
            let mut parts = s.split('\t');
            let kind = match parts.next()? {
                "album" => Kind::Album,
                "playlist" => Kind::Playlist,
                _ => return None,
            };
            Some(Key::Named(kind, plain(parts.next()?), plain(parts.next()?)))
        }
        let mut lines = text.strip_suffix("end\n")?.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let mut saved = Self {
            shuffle: false,
            repeat: Repeat::Off,
            index: 0,
            position_ms: 0,
            context: Key::Liked,
            recent: Vec::new(),
            queue: Vec::new(),
            source: Vec::new(),
            liked: Vec::new(),
            liked_uris: Vec::new(),
            online: Vec::new(),
        };
        for line in lines {
            let (name, value) = line.split_once('\t')?;
            match name {
                "shuffle" => saved.shuffle = value.parse().ok()?,
                "repeat" => {
                    saved.repeat = match value {
                        "off" => Repeat::Off,
                        "all" => Repeat::All,
                        "one" => Repeat::One,
                        _ => return None,
                    }
                }
                "index" => saved.index = value.parse().ok()?,
                "position" => saved.position_ms = value.parse().ok()?,
                "context" => saved.context = key(value)?,
                "recent" => saved.recent.push(key(value)?),
                "queue" => saved.queue.push(plain(value)),
                "source" => saved.source.push(plain(value)),
                "liked" => saved.liked.push(plain(value).into()),
                "liked_uri" => saved.liked_uris.push(plain(value)),
                "online" => {
                    let mut parts = value.split('\t');
                    let uri = plain(parts.next()?);
                    let title = plain(parts.next()?);
                    let artist = plain(parts.next()?);
                    let seconds: f32 = parts.next()?.parse().ok()?;
                    let art = parts.next().map(plain).filter(|s| !s.is_empty());
                    saved.online.push(OnlineEntry {
                        uri,
                        title,
                        artist,
                        seconds,
                        art_url: art,
                    });
                }
                _ => return None,
            }
        }
        Some(saved)
    }
}

/// Nothing if the file is missing or damaged.
pub(crate) fn read(path: &Path) -> Option<Saved> {
    Saved::decode(&std::fs::read_to_string(path).ok()?)
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
/// Replaces the file as a whole, so that a process that dies here leaves the old one.
pub(crate) fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let new = path.with_extension("new");
    let mut file = std::fs::File::create(&new)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(new, path)
}
