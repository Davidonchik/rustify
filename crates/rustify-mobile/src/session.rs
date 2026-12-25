//! The playing app as the world outside its window sees it: the commands of the lock screen,
//! headsets and the system, what to show there, and what to keep for the next run.
//!
//! All of it acts on the one [`Rustify`], so there is no second queue to keep in step.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::Rustify;
use crate::saved::{self, Saved};

/// How much playback may have moved since the file was last written.
const SAVE_EVERY: Duration = Duration::from_secs(10);

/// A position this far from where steady playback would be was jumped to.
const JUMPED: u64 = 1500;

/// What Android asks of the player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    /// Milliseconds into the song.
    Seek(u64),
    /// The listener sent the app away.
    Stop,
    /// Audio focus: another app is done, or took it for good, or for a while, or wants the
    /// music quieter for a moment, or did not give it.
    FocusGain,
    FocusLoss,
    FocusLossTransient,
    FocusDuck,
    FocusDenied,
    /// The sound is about to move to the loudspeaker, as when headphones are pulled.
    Noisy,
}

impl Command {
    /// The numbers `PlayerService.java` sends.
    pub fn from_code(code: i32, argument: i64) -> Option<Self> {
        Some(match code {
            0 => Self::Play,
            1 => Self::Pause,
            2 => Self::Toggle,
            3 => Self::Next,
            4 => Self::Previous,
            5 => Self::Seek(argument.max(0) as u64),
            6 => Self::Stop,
            7 => Self::FocusGain,
            8 => Self::FocusLoss,
            9 => Self::FocusLossTransient,
            10 => Self::FocusDuck,
            11 => Self::FocusDenied,
            12 => Self::Noisy,
            _ => return None,
        })
    }
}

/// What is shown outside the app.
#[derive(Clone, Debug, Default)]
pub struct Status {
    /// The file that is loaded. `None` when nothing is, and then the rest means nothing.
    pub track: Option<PathBuf>,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// The collection of the album, for its drawn cover.
    pub cover: usize,
    /// Pre-rendered RGBA cover for online tracks (COVER×COVER pixels).
    pub online_cover: Option<Vec<u8>>,
    pub duration_ms: u64,
    pub position_ms: u64,
    pub playing: bool,
    /// Paused by another app for a while: playback comes back by itself.
    pub interrupted: bool,
}

impl PartialEq for Status {
    fn eq(&self, other: &Self) -> bool {
        self.track == other.track
            && self.title == other.title
            && self.artist == other.artist
            && self.album == other.album
            && self.cover == other.cover
            && self.duration_ms == other.duration_ms
            && self.position_ms == other.position_ms
            && self.playing == other.playing
            && self.interrupted == other.interrupted
    }
}

impl Eq for Status {}

impl Status {
    /// Whether `new`, seen `elapsed` after this one, has something to tell. A position that
    /// only moved on with time does not.
    pub fn differs(&self, new: &Status, elapsed: Duration) -> bool {
        let expected = self.position_ms
            + if self.playing {
                elapsed.as_millis() as u64
            } else {
                0
            };
        let same = Status {
            position_ms: new.position_ms,
            ..self.clone()
        };
        same != *new || expected.abs_diff(new.position_ms) > JUMPED
    }
}

/// The file of the remembered state, and what is in it.
pub(crate) struct Keeper {
    pub file: PathBuf,
    /// What was read at the start and waits for the library.
    pub waiting: Option<Saved>,
    written: Option<(Saved, Instant)>,
}

impl Rustify {
    /// Takes up what `file` remembers and keeps it up to date from now on.
    pub fn remember_in(&mut self, file: &Path) {
        let waiting = saved::read(file);
        if let Some(saved) = &waiting {
            saved.apply_choices(&mut self.playback);
        }
        self.keeper = Some(Keeper {
            file: file.to_owned(),
            waiting,
            written: None,
        });
    }

    /// The library that was waited for is here.
    pub(crate) fn restore_queue(&mut self) {
        let has_online = self
            .keeper
            .as_ref()
            .and_then(|k| k.waiting.as_ref())
            .is_some_and(|s| !s.online.is_empty());
        if self.playback.library.tracks.is_empty() && !has_online {
            return;
        }
        if let Some(saved) = self.keeper.as_mut().and_then(|k| k.waiting.take()) {
            saved.apply_queue(&mut self.playback);
        }
    }

    /// What has to be written, if anything does: at once when the listener changed something
    /// or playback stopped, and only now and then while it runs.
    pub fn save_due(&mut self, now: Instant) -> Option<(PathBuf, String)> {
        let keeper = self.keeper.as_mut()?;
        // Without the music, as before the first scan, there is nothing true to write.
        if keeper.waiting.is_some() || self.playback.library.tracks.is_empty() {
            return None;
        }
        let new = Saved::of(&self.playback);
        if let Some((old, at)) = &keeper.written {
            let moved_only = Saved {
                position_ms: new.position_ms,
                ..old.clone()
            } == new;
            let early = self.playback.playing && now.duration_since(*at) < SAVE_EVERY;
            if *old == new || (moved_only && early) {
                return None;
            }
        }
        let text = new.encode();
        keeper.written = Some((new, now));
        Some((keeper.file.clone(), text))
    }

    pub fn command(&mut self, command: Command) {
        use Command as C;
        let playback = &mut self.playback;
        match command {
            C::Play => playback.playing = playback.current().is_some(),
            C::Pause | C::Stop | C::Noisy | C::FocusDenied => playback.pause(),
            C::Toggle => playback.toggle(),
            C::Next => playback.next(),
            C::Previous => playback.previous(),
            C::Seek(ms) => {
                let length = playback.duration();
                if length > 0.0 {
                    playback.seek(ms as f32 / 1000.0 / length);
                }
            }
            C::FocusGain => {
                self.deck.duck = false;
                if std::mem::take(&mut self.interrupted) {
                    playback.playing = playback.current().is_some();
                }
            }
            C::FocusLoss => playback.pause(),
            C::FocusLossTransient => {
                // Only what was playing comes back.
                self.interrupted |= playback.playing;
                playback.pause();
            }
            C::FocusDuck => self.deck.duck = true,
        }
        // Whatever the listener or the system says after an interruption settles it.
        if !matches!(
            command,
            C::FocusLossTransient | C::FocusDuck | C::Next | C::Previous | C::Seek(_)
        ) {
            self.interrupted = false;
        }
    }

    pub fn status(&self) -> Status {
        let playback = &self.playback;
        let library = Arc::clone(&playback.library);
        let Some(track) = playback
            .current()
            .and_then(|t| library.tracks.get(t))
        else {
            return Status::default();
        };
        let has_source = track.path.is_some() || track.uri.is_some();
        if !has_source {
            return Status::default();
        }
        let is_online = track.path.is_none() && track.uri.is_some();
        let track_id = track.path.clone().or_else(|| {
            track.uri.as_ref().map(|u| PathBuf::from(u.as_str()))
        });
        let online_cover = if is_online {
            track.uri.as_ref().and_then(|u| self.online_cover_bytes.get(u).cloned())
        } else {
            None
        };
        Status {
            track: track_id,
            title: track.title.clone(),
            artist: track.artist.clone(),
            album: library.name(track.album).to_owned(),
            cover: track.album,
            online_cover,
            duration_ms: (track.seconds * 1000.0) as u64,
            position_ms: (playback.position * 1000.0) as u64,
            playing: playback.playing,
            interrupted: self.interrupted,
        }
    }
}
