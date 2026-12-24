use super::{precision, LyricLine, Lyrics};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Source {
    Deezer,
    Lrclib,
    QqMusic,
    OtherRelease,
    Amll,
    Spotify,
    Apple,
}

impl Source {
    pub fn knows_the_release(self) -> bool {
        self >= Self::Spotify
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Quality {
    Nothing,
    Text,
    Lines,
    Words,
}

impl Quality {
    pub fn of(lyrics: &Lyrics) -> Self {
        match precision(lyrics) {
            0 => Self::Nothing,
            1 => Self::Text,
            3 if words_are_timed_by_hand(&lyrics.lines) => Self::Words,
            _ => Self::Lines,
        }
    }
}

fn words_are_timed_by_hand(lines: &[LyricLine]) -> bool {
    let knows_word_ends = |line: &&LyricLine| !line.syllables.is_empty() && line.syllables.iter().all(|cue| cue.end_ms.is_some());
    lines.iter().filter(knows_word_ends).count() * 2 > lines.len()
}

pub(super) fn rank(source: Source, lyrics: &Lyrics) -> (Quality, Source) {
    (Quality::of(lyrics), source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::Syllable;

    fn lyrics(sync_type: &str, word_ends: &[Option<u64>]) -> Lyrics {
        let line = |end_ms: &Option<u64>| LyricLine {
            words: "la".into(),
            syllables: vec![Syllable { start: 0, start_ms: 0, end_ms: *end_ms }],
            ..Default::default()
        };
        Lyrics { sync_type: sync_type.into(), lines: word_ends.iter().map(line).collect(), ..Default::default() }
    }

    #[test]
    fn words_without_ends_were_guessed_and_count_as_lines() {
        assert_eq!(Quality::of(&lyrics("LINE_SYNCED", &[Some(1), Some(1), None])), Quality::Words);
        assert_eq!(Quality::of(&lyrics("LINE_SYNCED", &[Some(1), None])), Quality::Lines);
        assert_eq!(Quality::of(&lyrics("UNSYNCED", &[Some(1)])), Quality::Text);
        assert_eq!(Quality::of(&Lyrics::default()), Quality::Nothing);
    }

    #[test]
    fn closer_times_win_over_a_trusted_source() {
        let (words, lines) = (lyrics("LINE_SYNCED", &[Some(1)]), lyrics("LINE_SYNCED", &[None]));
        assert!(rank(Source::Lrclib, &words) > rank(Source::Apple, &lines));
        assert!(rank(Source::Apple, &lines) > rank(Source::Spotify, &lines));
        assert!(rank(Source::Spotify, &lines) > rank(Source::Lrclib, &lines));
    }
}
