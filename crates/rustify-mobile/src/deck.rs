//! The sound of real files and streams: one [`Player`] that follows what [`Playback`] says.
//!
//! Files are opened on a thread of their own. While paused there is no player and no audio
//! stream: playing again opens the file where it stopped.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use rustify_audio::{EqShared, Player, StreamDecoder};

use crate::state::Playback;
use crate::streaming::Streaming;

#[derive(Clone, PartialEq, Eq)]
enum TrackId {
    Path(PathBuf),
    Uri(String),
}

enum State {
    Opening(Receiver<Result<Player, String>>),
    Ready(Box<Player>),
}

struct Slot {
    id: TrackId,
    state: State,
}

pub struct Deck {
    slot: Option<Slot>,
    eq: Arc<EqShared>,
    failures: usize,
    pub duck: bool,
    moving: Option<Instant>,
    pub streaming: Option<Arc<Streaming>>,
}

impl Default for Deck {
    fn default() -> Self {
        Self {
            slot: None,
            eq: Arc::default(),
            failures: 0,
            duck: false,
            moving: None,
            streaming: None,
        }
    }
}

const SETTLE: Duration = Duration::from_millis(700);
const DUCKED: f32 = 0.25;

fn open(path: &Path, seconds: f32, eq: Arc<EqShared>) -> Receiver<Result<Player, String>> {
    let (send, receive) = channel();
    let path = path.to_owned();
    std::thread::spawn(move || {
        let made = StreamDecoder::file(&path).and_then(|reader| {
            let player = Player::play_decoder(reader, 0, None, eq, 1.0, "Rustify")?;
            player.pause();
            if seconds > 0.0 {
                player.seek_ms((seconds * 1000.0) as u64)?;
            }
            Ok(player)
        });
        let _ = send.send(made);
    });
    receive
}

fn open_streaming(
    uri: &str,
    seconds: f32,
    eq: Arc<EqShared>,
    streaming: Arc<Streaming>,
) -> Receiver<Result<Player, String>> {
    let (send, receive) = channel();
    let uri = uri.to_owned();
    std::thread::spawn(move || {
        let made = streaming.fetch(&uri).and_then(|data| {
            StreamDecoder::audio(data)
                .and_then(|reader| {
                    let player = Player::play_decoder(reader, 0, None, eq, 1.0, "Rustify")?;
                    player.pause();
                    if seconds > 0.0 {
                        player.seek_ms((seconds * 1000.0) as u64).map_err(|e| e)?;
                    }
                    Ok(player)
                })
        });
        let _ = send.send(made);
    });
    receive
}

impl Deck {
    pub fn eq(&self) -> &Arc<EqShared> {
        &self.eq
    }

    pub fn is_open(&self) -> bool {
        self.slot.is_some()
    }

    #[cfg_attr(not(target_os = "android"), allow(dead_code))]
    pub fn is_opening(&self) -> bool {
        self.moving.is_some()
            || matches!(
                self.slot,
                Some(Slot {
                    state: State::Opening(_),
                    ..
                })
            )
    }

    fn release(&mut self) {
        if let Some(Slot {
            state: State::Ready(player),
            ..
        }) = self.slot.take()
        {
            std::thread::spawn(move || player.fade_out(Duration::from_millis(200)));
        }
    }

    pub fn sync(&mut self, playback: &mut Playback) -> Option<String> {
        let mut trouble = None;
        loop {
            let moved = std::mem::take(&mut playback.moved);
            let library = playback.library.clone();
            let track = playback.current().map(|t| &library.tracks[t]);
            let wanted = track.and_then(|t| {
                if let Some(path) = &t.path {
                    Some((t, TrackId::Path(path.clone())))
                } else if let Some(uri) = &t.uri {
                    Some((t, TrackId::Uri(uri.clone())))
                } else {
                    None
                }
            });
            let Some((track, track_id)) = wanted else {
                self.release();
                return trouble;
            };
            if self.slot.as_ref().is_some_and(|s| s.id != track_id) {
                self.release();
            }
            if !playback.playing {
                if let Some(Slot {
                    state: State::Ready(player),
                    ..
                }) = &self.slot
                    && !moved
                {
                    playback.position = player.position_ms() as f32 / 1000.0;
                }
                self.release();
                self.failures = 0;
                self.moving = None;
                return trouble;
            }
            let failed = match self.slot.as_mut().map(|s| &mut s.state) {
                None => {
                    if self.moving.is_some_and(|at| Instant::now() < at) {
                        return trouble;
                    }
                    self.start_track(&track_id, playback.position);
                    return trouble;
                }
                Some(State::Opening(_)) if moved => {
                    self.start_track(&track_id, playback.position);
                    return trouble;
                }
                Some(State::Opening(receive)) => match receive.try_recv() {
                    Err(TryRecvError::Empty) => return trouble,
                    Ok(Ok(player)) => {
                        player.set_volume(if self.duck { DUCKED } else { 1.0 });
                        player.resume();
                        self.moving = None;
                        self.failures = 0;
                        self.slot = Some(Slot {
                            id: track_id,
                            state: State::Ready(Box::new(player)),
                        });
                        return trouble;
                    }
                    Ok(Err(e)) => e,
                    Err(TryRecvError::Disconnected) => "the decoder stopped".into(),
                },
                Some(State::Ready(player)) => {
                    if moved {
                        match player.seek_ms((playback.position * 1000.0) as u64) {
                            Ok(()) => return trouble,
                            Err(e) => e,
                        }
                    } else if player.is_lost() {
                        playback.position = player.position_ms() as f32 / 1000.0;
                        self.slot = None;
                        self.moving = Some(Instant::now() + SETTLE);
                        return trouble;
                    } else if player.is_finished() {
                        match player.stream_error() {
                            Some(e) => e,
                            None => {
                                playback.finished();
                                continue;
                            }
                        }
                    } else {
                        player.set_volume(if self.duck { DUCKED } else { 1.0 });
                        let at = player.position_ms() as f32 / 1000.0;
                        playback.position = if track.seconds > 0.0 {
                            at.min(track.seconds)
                        } else {
                            at
                        };
                        return trouble;
                    }
                }
            };
            let label = match &track_id {
                TrackId::Path(p) => p.display().to_string(),
                TrackId::Uri(u) => u.clone(),
            };
            eprintln!("rustify: {label}: {failed}");
            if self.moving.take().is_some() {
                self.release();
                playback.pause();
                return Some("The audio output is not available. Playback is paused.".into());
            }
            trouble = Some(format!("Can\u{2019}t play \u{201c}{}\u{201d}", track.title));
            self.release();
            self.failures += 1;
            if self.failures >= playback.queue.len() {
                playback.pause();
            } else {
                playback.next();
            }
        }
    }

    fn start_track(&mut self, id: &TrackId, seconds: f32) {
        let receiver = match id {
            TrackId::Path(path) => open(path, seconds, self.eq.clone()),
            TrackId::Uri(uri) => {
                if let Some(streaming) = &self.streaming {
                    open_streaming(uri, seconds, self.eq.clone(), streaming.clone())
                } else {
                    return;
                }
            }
        };
        self.slot = Some(Slot {
            id: id.clone(),
            state: State::Opening(receiver),
        });
    }
}
