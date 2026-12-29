//! Songs at another tempo: all of them, or each at its own.

use rustify_core::catalog::Track;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub use rustify_audio::SONG_PACE;

/// How many times as fast as they were recorded songs are played. They keep their key unless `vinyl`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Paces {
    pub all: f32,
    /// Songs with a pace of their own, by uri. 1 keeps one as it is while the others are changed.
    pub songs: BTreeMap<String, f32>,
    /// The pitch moves with the speed, like on a record.
    pub vinyl: bool,
}
impl Default for Paces {
    fn default() -> Self {
        Self { all: 1., songs: BTreeMap::new(), vinyl: true }
    }
}
impl Paces {
    pub fn of(&self, uri: &str) -> f32 {
        let pace = self.songs.get(uri).copied().unwrap_or(self.all);
        if pace.is_finite() { pace.clamp(*SONG_PACE.start(), *SONG_PACE.end()) } else { 1. }
    }
    /// Gives one song its own pace.
    pub fn set(&mut self, uri: &str, pace: f32) {
        if pace == self.all {
            self.songs.remove(uri);
        } else {
            self.songs.insert(uri.into(), pace);
        }
    }
    /// Podcasts have a speed of their own, and the DJ speaks as it is.
    pub(crate) fn pace(&self, track: &Track) -> f32 {
        if crate::Transpose::moves(&track.uri) && track.narration.is_none() { self.of(&track.uri) } else { 1. }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_can_differ_from_the_others() {
        let mut p = Paces::default();
        p.set("spotify:track:a", 1.25);
        assert_eq!((p.of("spotify:track:a"), p.of("spotify:track:b")), (1.25, 1.));
        p.all = 0.9;
        p.set("spotify:track:b", 1.);
        assert_eq!((p.of("spotify:track:b"), p.of("spotify:track:c")), (1., 0.9));
        p.set("spotify:track:a", 0.9);
        assert_eq!(p.songs.len(), 1, "the same as the others is nothing of its own");
        let track = |uri: &str| Track { uri: uri.into(), ..Default::default() };
        assert_eq!((p.pace(&track("spotify:episode:e")), p.pace(&track("spotify:track:c"))), (1., 0.9));
        for (wrong, right) in [(9., 1.5), (0., 0.5), (f32::NAN, 1.)] {
            p.all = wrong;
            assert_eq!(p.of("spotify:track:c"), right);
        }
        assert!(Paces::default().vinyl, "vinyl is on until it is turned off");
        assert_eq!(serde_json::from_str::<Paces>("{}").unwrap(), Paces::default());
        let saved: Paces = serde_json::from_str(r#"{"all":0.8,"songs":{},"vinyl":false}"#).unwrap();
        assert_eq!((saved.all, saved.vinyl, saved.songs.len()), (0.8, false, 0));
    }
}
