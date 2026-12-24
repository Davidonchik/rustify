use super::{is_rtl, pacing, LyricLine, Lyrics, Syllable};

#[derive(Debug)]
pub(super) struct Verse {
    pub lead: LyricLine,
    pub backing: Option<LyricLine>,
}

#[derive(Default)]
pub(super) struct LineDraft {
    words: String,
    syllables: Vec<Syllable>,
}

impl LineDraft {
    pub fn push(&mut self, text: &str, sung: Option<(u64, u64)>) {
        let mut first_letter = None;
        for letter in text.chars() {
            if !letter.is_whitespace() {
                first_letter.get_or_insert(self.words.len());
                self.words.push(letter);
            } else if !self.words.is_empty() && !self.words.ends_with(' ') {
                self.words.push(' ');
            }
        }
        if let (Some(start), Some((start_ms, end_ms))) = (first_letter, sung) {
            self.syllables.push(Syllable { start, start_ms, end_ms: Some(end_ms).filter(|end| *end > start_ms) });
        }
    }

    pub fn finish(self, start_ms: u64, end_ms: Option<u64>) -> Option<LyricLine> {
        let words = self.words.trim_end().to_owned();
        if words.is_empty() {
            return None;
        }
        let singable = pacing::is_singable(&words, &self.syllables);
        let syllables = if singable { self.syllables } else { Vec::new() };
        let first_ms = syllables.first().map_or(start_ms, |first| first.start_ms);
        let last_ms = syllables.last().and_then(|last| last.end_ms).or(end_ms);
        Some(LyricLine {
            start_ms: start_ms.min(first_ms),
            end_ms: last_ms.filter(|end| *end > start_ms),
            words,
            syllables,
            backing: false,
        })
    }
}

impl Verse {
    pub fn new(lead: LineDraft, backing: LineDraft, start_ms: u64, end_ms: Option<u64>) -> Option<Self> {
        let backing = backing.finish(start_ms, end_ms);
        let Some(lead) = lead.finish(start_ms, end_ms) else {
            return backing.map(|lead| Self { lead, backing: None });
        };
        let backing = backing.map(|line| LyricLine { backing: true, ..line });
        Some(Self { lead, backing })
    }

    fn hand_over_to(&mut self, next_start_ms: u64) {
        let Some(end_ms) = self.lead.end_ms else { return };
        let middle_ms = self.lead.start_ms.midpoint(end_ms);
        if next_start_ms > middle_ms {
            self.lead.end_ms = Some(end_ms.min(next_start_ms));
        }
    }
}

pub(super) fn timed(mut verses: Vec<Verse>, provider: &str) -> Option<Lyrics> {
    verses.sort_by_key(|verse| verse.lead.start_ms);
    for next in 1..verses.len() {
        let next_start_ms = verses[next].lead.start_ms;
        verses[next - 1].hand_over_to(next_start_ms);
    }
    let lines: Vec<LyricLine> = verses.into_iter().flat_map(|verse| [Some(verse.lead), verse.backing]).flatten().collect();
    (!lines.is_empty()).then(|| Lyrics {
        sync_type: "LINE_SYNCED".into(),
        is_rtl: is_rtl(&lines),
        lines,
        provider_display_name: Some(provider.to_owned()),
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn draft(parts: &[(&str, u64, u64)]) -> LineDraft {
        let mut draft = LineDraft::default();
        for &(text, start_ms, end_ms) in parts {
            draft.push(text, Some((start_ms, end_ms)));
        }
        draft
    }

    fn verse(parts: &[(&str, u64, u64)]) -> Verse {
        let (start_ms, end_ms) = (parts[0].1, parts[parts.len() - 1].2);
        Verse::new(draft(parts), LineDraft::default(), start_ms, Some(end_ms)).unwrap()
    }

    #[test]
    fn pieces_join_with_single_spaces_and_cues_point_at_letters() {
        let mut line = draft(&[("Новая ", 1_000, 1_400), (" ", 1_400, 1_500), (" лод", 1_500, 1_700), ("ка ", 1_700, 1_700)]);
        line.push("\n  !", None);
        let line = line.finish(1_000, Some(2_000)).unwrap();
        assert_eq!(line.words, "Новая лодка !");
        let cues: Vec<_> = line.syllables.iter().map(|cue| (&line.words[cue.start..], cue.start_ms, cue.end_ms)).collect();
        assert_eq!(cues, [("Новая лодка !", 1_000, Some(1_400)), ("лодка !", 1_500, Some(1_700)), ("ка !", 1_700, None)]);
    }

    #[test]
    fn a_long_last_note_ends_when_the_next_line_begins() {
        let lyrics = timed(vec![verse(&[("next", 3_000, 4_000)]), verse(&[("one ", 1_000, 1_500), ("twooo", 1_500, 3_400)])], "Test").unwrap();
        let times: Vec<_> = lyrics.lines.iter().map(|line| (line.words.as_str(), line.start_ms, line.end_ms)).collect();
        assert_eq!(times, [("one twooo", 1_000, Some(3_000)), ("next", 3_000, Some(4_000))]);
    }

    #[test]
    fn two_singers_at_once_both_keep_their_time() {
        let lyrics = timed(vec![verse(&[("lead", 1_000, 5_000)]), verse(&[("second", 2_000, 6_000)])], "Test").unwrap();
        assert_eq!(lyrics.lines[0].end_ms, Some(5_000));
    }

    #[test]
    fn backing_vocals_follow_their_line_and_stand_alone_without_one() {
        let sung = Verse::new(draft(&[("home", 1_000, 2_000)]), draft(&[("(home)", 1_800, 2_600)]), 1_000, Some(2_600)).unwrap();
        assert_eq!((sung.lead.end_ms, sung.backing.as_ref().unwrap().end_ms), (Some(2_000), Some(2_600)));
        let lines = timed(vec![sung], "Test").unwrap().lines;
        assert_eq!(lines.iter().map(|line| line.backing).collect::<Vec<_>>(), [false, true]);
        let alone = Verse::new(LineDraft::default(), draft(&[("(ooh)", 500, 900)]), 500, Some(900)).unwrap();
        assert!(!alone.lead.backing && alone.backing.is_none());
    }
}
