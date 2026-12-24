use super::pacing::{is_singable, is_whole_syllable};
use super::quality::{Quality, Source};
use super::{LyricLine, Lyrics, Syllable};

const OPENING_WORDS: usize = 3;
const FARTHEST_GAP_MS: i64 = 30_000;
const AGREEING_GAPS_SPREAD_MS: i64 = 1_000;
const AGREEING_LINES_SHARE: usize = 3;
const INEXACT_LINES_ERROR_MS: i64 = 700;
const QQ_MUSIC_LAG_OF_FIRST_WORDS_MS: i64 = 60;
const LINE_REACH_MS: u64 = 1_000;

struct Word {
    start: usize,
    letters: String,
}

struct SungWord {
    letters: String,
    start_ms: u64,
    end_ms: u64,
}

pub(super) fn fit_to_release(release: &(Source, Lyrics), source: Source, sung: Lyrics) -> Option<Lyrics> {
    let (lines_source, lines) = release;
    let gap_ms = gap_to_lines(lines, &sung_words(&sung))?;
    let gap_ms = if source == Source::QqMusic { gap_ms + QQ_MUSIC_LAG_OF_FIRST_WORDS_MS } else { gap_ms };
    let lines_are_exact = *lines_source == Source::Apple;
    let own_time_is_closer = !lines_are_exact && gap_ms.abs() <= INEXACT_LINES_ERROR_MS;
    let fitted = moved(sung, if own_time_is_closer { 0 } else { gap_ms });
    if source == Source::QqMusic { with_words_of(lines, &fitted) } else { Some(fitted) }
}

pub(super) fn moved(mut lyrics: Lyrics, by_ms: i64) -> Lyrics {
    let shift = |time: &mut u64| *time = time.saturating_add_signed(by_ms);
    for line in &mut lyrics.lines {
        shift(&mut line.start_ms);
        line.end_ms.iter_mut().for_each(shift);
        for cue in &mut line.syllables {
            shift(&mut cue.start_ms);
            cue.end_ms.iter_mut().for_each(shift);
        }
    }
    lyrics
}

fn with_words_of(release: &Lyrics, sung: &Lyrics) -> Option<Lyrics> {
    let sung_words = sung_words(sung);
    let mut timed = release.clone();
    for index in 0..timed.lines.len() {
        let end_ms = line_end_ms(&timed.lines, index);
        let line = &mut timed.lines[index];
        let window = line.start_ms.saturating_sub(LINE_REACH_MS)..end_ms.saturating_add(LINE_REACH_MS);
        let nearby: Vec<&SungWord> = sung_words.iter().filter(|word| window.contains(&word.start_ms)).collect();
        line.syllables = cues(line, &nearby);
    }
    let word_provider = provider(sung).rsplit(" · ").next().unwrap_or_default();
    timed.provider_display_name = Some(format!("{} + {word_provider}", provider(release)));
    (Quality::of(&timed) == Quality::Words).then_some(timed)
}

fn provider(lyrics: &Lyrics) -> &str {
    lyrics.provider_display_name.as_deref().or(lyrics.provider.as_deref()).unwrap_or("Spotify")
}

fn line_end_ms(lines: &[LyricLine], index: usize) -> u64 {
    let next_ms = lines[index + 1..].iter().map(|line| line.start_ms).find(|start| *start > lines[index].start_ms);
    lines[index].end_ms.or(next_ms).unwrap_or(u64::MAX)
}

fn words(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut open = false;
    for (at, letter) in text.char_indices() {
        let stands_alone = is_whole_syllable(letter);
        if letter.is_whitespace() {
            open = false;
            continue;
        }
        if !open || stands_alone {
            words.push(Word { start: at, letters: String::new() });
        }
        open = !stands_alone;
        if let Some(word) = words.last_mut().filter(|_| letter.is_alphanumeric()) {
            word.letters.extend(letter.to_lowercase().map(|letter| if letter == 'ё' { 'е' } else { letter }));
        }
    }
    words.retain(|word| !word.letters.is_empty());
    words
}

fn sung_words(lyrics: &Lyrics) -> Vec<SungWord> {
    let mut sung = Vec::new();
    for line in &lyrics.lines {
        let words = words(&line.words);
        for (index, word) in words.iter().enumerate() {
            let next_start = words.get(index + 1).map_or(line.words.len(), |next| next.start);
            let cue_before = |byte: usize| line.syllables.iter().rev().find(|cue| cue.start < byte);
            let (Some(first), Some(last)) = (cue_before(word.start + 1), cue_before(next_start)) else { continue };
            let end_ms = last.end_ms.unwrap_or(last.start_ms);
            sung.push(SungWord { letters: word.letters.clone(), start_ms: first.start_ms, end_ms });
        }
    }
    sung
}

fn gap_to_lines(release: &Lyrics, sung: &[SungWord]) -> Option<i64> {
    let mut gaps: Vec<i64> = release.lines.iter().flat_map(|line| gaps_to_line(line, sung)).collect();
    gaps.sort_unstable();
    let agreeing_with = |first: usize| &gaps[first..gaps.partition_point(|gap| *gap <= gaps[first] + AGREEING_GAPS_SPREAD_MS)];
    let agreeing = (0..gaps.len()).map(agreeing_with).max_by_key(|gaps| gaps.len())?;
    let enough_lines_agree = agreeing.len() * AGREEING_LINES_SHARE >= release.lines.len();
    enough_lines_agree.then(|| agreeing[agreeing.len() / 2])
}

fn gaps_to_line(line: &LyricLine, sung: &[SungWord]) -> Vec<i64> {
    let opening: Vec<String> = words(&line.words).into_iter().take(OPENING_WORDS).map(|word| word.letters).collect();
    sung.windows(opening.len().max(1))
        .filter(|candidate| candidate.iter().map(|word| &word.letters).eq(&opening))
        .map(|candidate| line.start_ms as i64 - candidate[0].start_ms as i64)
        .filter(|gap| gap.abs() < FARTHEST_GAP_MS)
        .collect()
}

fn cues(line: &LyricLine, sung: &[&SungWord]) -> Vec<Syllable> {
    let words = words(&line.words);
    let pairs = longest_common(&words, sung);
    let most_words_match = pairs.len() * 3 >= words.len() * 2;
    if pairs.is_empty() || !most_words_match {
        return Vec::new();
    }
    let cue = |start: usize, start_ms: u64, end_ms: u64| Syllable { start, start_ms, end_ms: Some(end_ms.max(start_ms + 1)) };
    let (first_word, first_sung) = pairs[0];
    let found_first = first_word.start == words[0].start;
    let first_end_ms = if found_first { first_sung.end_ms } else { first_sung.start_ms };
    let mut cues = vec![cue(words[0].start, line.start_ms, first_end_ms)];
    for (word, sung) in &pairs[usize::from(found_first)..] {
        cues.push(cue(word.start, sung.start_ms.max(line.start_ms), sung.end_ms));
    }
    if is_singable(&line.words, &cues) { cues } else { Vec::new() }
}

fn longest_common<'a>(words: &'a [Word], sung: &[&'a SungWord]) -> Vec<(&'a Word, &'a SungWord)> {
    let mut length = vec![vec![0_usize; sung.len() + 1]; words.len() + 1];
    for w in (0..words.len()).rev() {
        for s in (0..sung.len()).rev() {
            length[w][s] = if words[w].letters == sung[s].letters {
                length[w + 1][s + 1] + 1
            } else {
                length[w + 1][s].max(length[w][s + 1])
            };
        }
    }
    let (mut w, mut s) = (0, 0);
    let mut pairs = Vec::with_capacity(length[0][0]);
    while w < words.len() && s < sung.len() {
        if words[w].letters == sung[s].letters {
            pairs.push((&words[w], sung[s]));
            (w, s) = (w + 1, s + 1);
        } else if length[w + 1][s] >= length[w][s + 1] {
            w += 1;
        } else {
            s += 1;
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lyrics(lines: &[(u64, u64, &str)], syllables: fn(&(u64, u64, &str)) -> Vec<Syllable>) -> Lyrics {
        let line = |line: &(u64, u64, &str)| LyricLine {
            start_ms: line.0,
            end_ms: Some(line.1),
            words: line.2.into(),
            syllables: syllables(line),
            ..Default::default()
        };
        Lyrics { sync_type: "LINE_SYNCED".into(), lines: lines.iter().map(line).collect(), ..Default::default() }
    }

    fn release(lines: &[(u64, u64, &str)]) -> Lyrics {
        lyrics(lines, |_| Vec::new())
    }

    fn on_apple_lines(lines: &[(u64, u64, &str)], sung: Lyrics) -> Option<Lyrics> {
        fit_to_release(&(Source::Apple, release(lines)), Source::QqMusic, sung)
    }

    fn evenly_sung(lines: &[(u64, u64, &str)]) -> Lyrics {
        lyrics(lines, |&(start_ms, end_ms, text)| {
            let words = words(text);
            let step = (end_ms - start_ms) / words.len() as u64;
            let cue = |(n, word): (usize, &Word)| Syllable {
                start: word.start,
                start_ms: start_ms + step * n as u64,
                end_ms: Some(start_ms + step * (n as u64 + 1)),
            };
            words.iter().enumerate().map(cue).collect()
        })
    }

    fn starts(line: &LyricLine) -> Vec<(&str, u64)> {
        line.syllables.iter().map(|cue| (&line.words[cue.start..], cue.start_ms)).collect()
    }

    #[test]
    fn words_move_to_the_lines_and_spelling_of_the_release() {
        let lines = [(10_000, 12_000, "Тёмное море, но волны молчат"), (13_000, 14_000, "Провожают наши дни")];
        let sung = evenly_sung(&[
            (0, 9_000, "Название песни и автор"),
            (10_300, 12_300, "Темное море но волны молчат"),
            (13_300, 13_600, "провожают"),
            (13_640, 14_300, "наши дни"),
        ]);
        let timed = on_apple_lines(&lines, sung).unwrap();
        assert_eq!(timed.lines.len(), 2);
        assert_eq!(timed.lines[0].words, "Тёмное море, но волны молчат");
        assert_eq!(starts(&timed.lines[0]).iter().map(|cue| cue.1).collect::<Vec<_>>(), [10_000, 10_460, 10_860, 11_260, 11_660]);
        assert_eq!(starts(&timed.lines[1]), [("Провожают наши дни", 13_000), ("наши дни", 13_400), ("дни", 13_730)]);
    }

    #[test]
    fn another_text_gives_no_words() {
        let lines = [(1_000, 2_000, "one two three"), (3_000, 4_000, "four five six"), (5_000, 6_000, "seven eight nine")];
        let sung = evenly_sung(&[(1_000, 2_000, "completely other words"), (3_000, 4_000, "of another song")]);
        assert!(on_apple_lines(&lines, sung).is_none());
    }

    #[test]
    fn another_recording_moves_to_the_lines_unless_its_tempo_differs() {
        let recording = |start_ms: u64, step_ms: u64| {
            let texts = ["one two three", "four five six", "seven eight nine", "ten eleven twelve", "north east south", "red green blue"];
            let line = |(n, text)| (start_ms + step_ms * n as u64, start_ms + step_ms * n as u64 + 900, text);
            texts.into_iter().enumerate().map(line).collect::<Vec<_>>()
        };
        let first_line_ms = |lines_source, start_ms, step_ms| {
            let played = (lines_source, release(&recording(45_000, 3_000)));
            let found = evenly_sung(&recording(start_ms, step_ms));
            fit_to_release(&played, Source::OtherRelease, found).map(|fitted| fitted.lines[0].start_ms)
        };
        assert_eq!(first_line_ms(Source::Apple, 45_400, 3_000), Some(45_000));
        assert_eq!(first_line_ms(Source::Spotify, 45_400, 3_000), Some(45_400), "timed words are more exact than lines");
        assert_eq!(first_line_ms(Source::Spotify, 33_000, 3_000), Some(45_000), "the intro is longer");
        assert_eq!(first_line_ms(Source::Spotify, 45_000, 5_000), None);
    }

    #[test]
    fn text_without_spaces_is_matched_letter_by_letter() {
        let text = [(1_000, 3_000, "静かな海、青い空と白い雲")];
        let sung = evenly_sung(&[(1_900, 3_900, "静かな海青い空と白い雲")]);
        let timed = on_apple_lines(&text, sung).unwrap();
        assert_eq!(timed.lines[0].syllables.len(), 11);
        assert!(timed.lines[0].syllables[1].start_ms < 1_300);
    }
}
