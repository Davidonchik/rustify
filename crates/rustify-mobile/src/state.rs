//! What the app knows: where the listener is and what plays. No drawing and no sound here:
//! [`crate::deck`] makes a real file heard, and moves made-up music on by the clock.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use crate::library::{Collection, Kind, Library, Track};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Home,
    Search,
    Library,
    Settings,
}

/// Each tab keeps the pages opened on it. The player lies over all of them.
#[derive(Default)]
pub struct Nav {
    pub tab: Tab,
    stacks: [Vec<usize>; 4],
    pub player: bool,
    pub queue: bool,
    pub lyrics: bool,
}

impl Nav {
    /// The collection shown on the current tab, `None` on the tab itself.
    pub fn page(&self) -> Option<usize> {
        self.stacks[self.tab as usize].last().copied()
    }
    pub fn open(&mut self, collection: usize) {
        if self.page() != Some(collection) {
            self.stacks[self.tab as usize].push(collection);
        }
    }
    /// Pressing the tab that is already shown returns to its first page.
    pub fn select(&mut self, tab: Tab) {
        if tab == self.tab {
            self.stacks[tab as usize].clear();
        }
        self.tab = tab;
    }
    /// Moves the open pages to their places in another library. Pages that are gone close.
    fn remap(&mut self, map: impl Fn(usize) -> Option<usize>) {
        for stack in &mut self.stacks {
            *stack = stack.iter().filter_map(|&n| map(n)).collect();
        }
    }
    /// One step back. Returns `false` when there is nowhere left to go.
    pub fn back(&mut self) -> bool {
        if self.queue {
            self.queue = false;
        } else if self.player {
            self.player = false;
        } else if self.stacks[self.tab as usize].pop().is_none() {
            if self.tab == Tab::Home {
                return false;
            }
            self.tab = Tab::Home;
        }
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

/// Past this many seconds, "previous" restarts the song instead of leaving it.
const RESTART_AFTER: f32 = 3.0;

pub struct Playback {
    /// What the numbers below count in.
    pub library: Arc<Library>,
    /// Track numbers in the order they play.
    pub queue: Vec<usize>,
    /// The same tracks in the order of their collection.
    pub(crate) source: Vec<usize>,
    pub index: usize,
    /// Seconds into the current track.
    pub position: f32,
    pub playing: bool,
    pub shuffle: bool,
    pub repeat: Repeat,
    /// The collection the queue came from.
    pub context: usize,
    pub liked: BTreeSet<usize>,
    /// Spotify URIs of liked tracks, survives library rebuilds.
    pub liked_uris: HashSet<String>,
    /// Liked files that are not in the library at the moment.
    pub(crate) absent: BTreeSet<PathBuf>,
    /// Collections played, newest first.
    pub recent: Vec<usize>,
    /// The position was set by the listener or by the queue, so that the sound has to follow.
    pub(crate) moved: bool,
    seed: u64,
}

impl Playback {
    pub fn new(library: Arc<Library>) -> Self {
        Self {
            library,
            queue: Vec::new(),
            source: Vec::new(),
            index: 0,
            position: 0.0,
            playing: false,
            shuffle: false,
            repeat: Repeat::Off,
            context: 0,
            liked: BTreeSet::new(),
            liked_uris: HashSet::new(),
            absent: BTreeSet::new(),
            recent: Vec::new(),
            moved: false,
            seed: 0,
        }
    }

    /// Takes another reading of the music. What is still there stays liked, queued and playing;
    /// files are matched by their path, collections by name and artist.
    pub fn set_library(&mut self, new: Arc<Library>, nav: &mut Nav) {
        let old = std::mem::replace(&mut self.library, new.clone());
        // Carry over online tracks that the new library doesn't have.
        let new_uris: HashSet<&str> = new
            .tracks
            .iter()
            .filter_map(|t| t.uri.as_deref())
            .collect();
        let online_to_keep: Vec<_> = old
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                t.path.is_none()
                    && t.uri
                        .as_deref()
                        .is_some_and(|u| !new_uris.contains(u))
            })
            .collect();
        let new = if online_to_keep.is_empty() {
            new
        } else {
            let base = new.tracks.len();
            let col_index = new.collections.len();
            let mut tracks: Vec<Track> = new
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
            for (_, t) in &online_to_keep {
                tracks.push(Track {
                    title: t.title.clone(),
                    artist: t.artist.clone(),
                    album: col_index,
                    seconds: t.seconds,
                    path: None,
                    genre: "",
                    uri: t.uri.clone(),
                    art_url: t.art_url.clone(),
                });
            }
            let mut collections: Vec<Collection> = new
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
                by: format!("{} songs", online_to_keep.len()),
                kind: Kind::Playlist,
                tracks: (base..base + online_to_keep.len()).collect(),
            });
            Arc::new(Library {
                tracks,
                collections,
                real: new.real,
            })
        };
        self.library = new.clone();
        let paths: HashMap<_, _> = new
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| Some((t.path.as_ref()?, i)))
            .collect();
        let uris: HashMap<&str, usize> = new
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| Some((t.uri.as_deref()?, i)))
            .collect();
        let track = |t: usize| {
            let ot = old.tracks.get(t)?;
            if let Some(p) = ot.path.as_ref() {
                paths.get(p).copied()
            } else {
                ot.uri.as_deref().and_then(|u| uris.get(u).copied())
            }
        };
        let collection = |n: usize| {
            if n == old.liked() {
                return Some(new.liked());
            }
            let c = old.collections.get(n)?;
            new.collections
                .iter()
                .position(|d| (d.kind, &d.name, &d.by) == (c.kind, &c.name, &c.by))
        };
        let current = self.current().and_then(track);
        self.queue = self.queue.iter().filter_map(|&t| track(t)).collect();
        self.source = self.source.iter().filter_map(|&t| track(t)).collect();
        // A like outlives its file going away for a while.
        let mut likes = std::mem::take(&mut self.absent);
        likes.extend(
            self.liked
                .iter()
                .filter_map(|&t| old.tracks.get(t)?.path.clone()),
        );
        self.liked.clear();
        for path in likes {
            match paths.get(&path) {
                Some(&t) => {
                    self.liked.insert(t);
                }
                None => {
                    self.absent.insert(path);
                }
            }
        }
        for (i, t) in self.library.tracks.iter().enumerate() {
            if let Some(uri) = &t.uri {
                if self.liked_uris.contains(uri) {
                    self.liked.insert(i);
                }
            }
        }
        self.recent = self.recent.iter().filter_map(|&n| collection(n)).collect();
        self.context = collection(self.context).unwrap_or(0);
        if let Some(at) = current.and_then(|c| self.queue.iter().position(|&t| t == c)) {
            self.index = at;
        } else {
            // The song is gone, and the queue with it.
            self.queue.clear();
            self.source.clear();
            self.index = 0;
            self.position = 0.0;
            self.playing = false;
            nav.player = false;
            nav.queue = false;
        }
        nav.remap(collection);
    }

    /// Takes up a queue of an earlier run, paused.
    pub(crate) fn restore(
        &mut self,
        queue: Vec<usize>,
        source: Vec<usize>,
        index: usize,
        position: f32,
    ) {
        self.queue = queue;
        self.source = source;
        self.index = index;
        self.playing = false;
        self.set_position(position);
    }

    pub fn current(&self) -> Option<usize> {
        self.queue.get(self.index).copied()
    }
    pub fn duration(&self) -> f32 {
        self.current()
            .map_or(0.0, |t| self.library.tracks[t].seconds)
    }

    /// The tracks of a collection, Liked Songs included.
    pub fn tracks(&self, collection: usize) -> Vec<usize> {
        match self.library.collections.get(collection) {
            Some(c) => c.tracks.clone(),
            None => self.liked.iter().copied().collect(),
        }
    }

    /// Starts `collection` at its `start`-th track.
    pub fn play(&mut self, collection: usize, start: usize) {
        let tracks = self.tracks(collection);
        if start >= tracks.len() {
            return;
        }
        self.context = collection;
        self.index = start;
        self.source.clone_from(&tracks);
        self.queue = tracks;
        if self.shuffle {
            self.mix();
        }
        self.set_position(0.0);
        self.playing = true;
        self.recent.retain(|&c| c != collection);
        self.recent.insert(0, collection);
        self.recent.truncate(8);
    }

    /// Starts `collection` in a random order.
    pub fn play_shuffled(&mut self, collection: usize) {
        let n = self.tracks(collection).len();
        if n > 0 {
            self.shuffle = true;
            let start = (self.random() % n as u64) as usize;
            self.play(collection, start);
        }
    }

    pub fn toggle(&mut self) {
        self.playing = !self.playing && self.current().is_some();
    }

    fn set_position(&mut self, seconds: f32) {
        self.position = seconds;
        self.moved = true;
    }

    fn jump(&mut self, index: usize) {
        self.index = index;
        self.set_position(0.0);
    }

    /// Plays the `index`-th entry of the queue.
    pub fn play_queued(&mut self, index: usize) {
        if index < self.queue.len() {
            self.jump(index);
            self.playing = true;
        }
    }

    pub fn next(&mut self) {
        if self.index + 1 < self.queue.len() {
            self.jump(self.index + 1);
        } else {
            // The end of the queue: around again, or rest at its start.
            self.jump(0);
            self.playing &= self.repeat != Repeat::Off;
        }
    }

    pub fn previous(&mut self) {
        if self.position > RESTART_AFTER {
            self.set_position(0.0);
        } else if self.index > 0 {
            self.jump(self.index - 1);
        } else if self.repeat == Repeat::All && !self.queue.is_empty() {
            self.jump(self.queue.len() - 1);
        } else {
            self.set_position(0.0);
        }
    }

    /// The current song played to its end.
    pub fn finished(&mut self) {
        if self.repeat == Repeat::One {
            self.set_position(0.0);
        } else {
            self.next();
        }
    }

    /// Stops where it is, as when the output is gone.
    pub fn pause(&mut self) {
        self.playing = false;
    }

    /// Moves to `fraction` of the current track.
    pub fn seek(&mut self, fraction: f32) {
        self.set_position(fraction.clamp(0.0, 1.0) * self.duration());
    }

    /// Lets `seconds` of simulated time pass.
    pub fn tick(&mut self, mut seconds: f32) {
        while self.playing && seconds > 0.0 {
            let left = self.duration() - self.position;
            if seconds < left {
                self.position += seconds;
                break;
            }
            seconds -= left.max(0.001);
            self.finished();
        }
    }

    /// Shuffle keeps the current song and mixes all others behind it.
    pub fn set_shuffle(&mut self, on: bool) {
        self.shuffle = on;
        if on {
            self.mix();
        } else if let Some(current) = self.current() {
            self.queue.clone_from(&self.source);
            self.index = self.queue.iter().position(|&t| t == current).unwrap_or(0);
        }
    }

    fn mix(&mut self) {
        if self.index >= self.queue.len() {
            return;
        }
        let current = self.queue.remove(self.index);
        for i in (1..self.queue.len()).rev() {
            let j = (self.random() % (i as u64 + 1)) as usize;
            self.queue.swap(i, j);
        }
        self.queue.insert(0, current);
        self.index = 0;
    }

    /// Xorshift. The order only has to look mixed.
    fn random(&mut self) -> u64 {
        let mut x = self.seed.wrapping_add(0x9e37_79b9_7f4a_7c15);
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.seed = x;
        x
    }

    pub fn cycle_repeat(&mut self) {
        self.repeat = match self.repeat {
            Repeat::Off => Repeat::All,
            Repeat::All => Repeat::One,
            Repeat::One => Repeat::Off,
        };
    }

    /// Toggles a track's liked state. Returns `Some((uri, now_liked))` when
    /// the track has a Spotify URI so the caller can sync with the API.
    pub fn toggle_like(&mut self, track: usize) -> Option<(String, bool)> {
        let now_liked = !self.liked.remove(&track);
        if now_liked {
            self.liked.insert(track);
        }
        if let Some(uri) = self.library.tracks.get(track).and_then(|t| t.uri.clone()) {
            if now_liked {
                self.liked_uris.insert(uri.clone());
            } else {
                self.liked_uris.remove(&uri);
            }
            Some((uri, now_liked))
        } else {
            None
        }
    }

    pub fn is_liked(&self, track: usize) -> bool {
        if self.liked.contains(&track) {
            return true;
        }
        self.library
            .tracks
            .get(track)
            .and_then(|t| t.uri.as_ref())
            .is_some_and(|uri| self.liked_uris.contains(uri))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Playback {
        Playback::new(Arc::new(Library::sample()))
    }

    fn playing() -> Playback {
        let mut p = sample();
        p.play(6, 0);
        p
    }

    #[test]
    fn back_leaves_the_queue_then_the_player_then_the_page_then_the_tab() {
        let mut n = Nav::default();
        n.select(Tab::Library);
        n.open(2);
        n.open(2);
        n.player = true;
        n.queue = true;
        assert!(n.back() && !n.queue && n.player);
        assert!(n.back() && !n.player && n.page() == Some(2));
        assert!(n.back() && n.page().is_none() && n.tab == Tab::Library);
        assert!(n.back() && n.tab == Tab::Home);
        assert!(!n.back());
    }

    #[test]
    fn each_tab_keeps_its_pages_and_a_second_press_clears_them() {
        let mut n = Nav::default();
        n.open(1);
        n.select(Tab::Search);
        assert_eq!(n.page(), None);
        n.select(Tab::Home);
        assert_eq!(n.page(), Some(1));
        n.select(Tab::Home);
        assert_eq!(n.page(), None);
    }

    #[test]
    fn the_queue_ends_or_wraps_as_repeat_says() {
        let mut p = playing();
        p.index = p.queue.len() - 1;
        p.next();
        assert!(!p.playing && p.index == 0);
        p.repeat = Repeat::All;
        p.playing = true;
        p.previous();
        assert_eq!(p.index, p.queue.len() - 1);
        p.next();
        assert!(p.playing && p.index == 0);
    }

    #[test]
    fn previous_restarts_a_song_that_is_under_way() {
        let mut p = playing();
        p.next();
        p.position = 20.0;
        p.previous();
        assert_eq!((p.index, p.position), (1, 0.0));
        p.previous();
        assert_eq!(p.index, 0);
    }

    #[test]
    fn the_clock_moves_on_to_the_next_song() {
        let mut p = playing();
        p.tick(p.duration() + 5.0);
        assert_eq!(p.index, 1);
        assert!((p.position - 5.0).abs() < 0.01);
        p.repeat = Repeat::One;
        p.tick(p.duration());
        assert_eq!(p.index, 1);
        p.toggle();
        let at = p.position;
        p.tick(10.0);
        assert_eq!(p.position, at);
    }

    #[test]
    fn shuffle_keeps_the_song_and_the_set_and_can_be_undone() {
        let mut p = playing();
        p.next();
        let song = p.current();
        let order = p.queue.clone();
        p.set_shuffle(true);
        assert_eq!((p.current(), p.index), (song, 0));
        let (mut a, mut b) = (p.queue.clone(), order.clone());
        a.sort_unstable();
        b.sort_unstable();
        assert_eq!(a, b);
        p.set_shuffle(false);
        assert_eq!((p.queue.clone(), p.current()), (order, song));
    }

    #[test]
    fn liked_songs_are_a_list_of_their_own() {
        let mut p = sample();
        let liked = p.library.liked();
        p.play(liked, 0);
        assert!(p.current().is_none());
        p.toggle_like(7);
        p.toggle_like(3);
        p.toggle_like(9);
        p.toggle_like(9);
        assert_eq!(p.tracks(liked), vec![3, 7]);
    }
}
