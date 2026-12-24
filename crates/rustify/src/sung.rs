//! When every word of a line is sung, and how it moves meanwhile.
use super::*;
use rust_glass::{
    geometry::lerp,
    paint::{Lit, Sung},
    text::TextLayout,
};
use rustify_core::lyrics::pacing;

/// How fast a word lights up where that happens at once.
const RISE: u64 = 140;
pub const SOFT_EDGE_EM: f32 = 0.78;
pub const SHARP_EDGE_EM: f32 = 0.3;
const WORD_GAP_EM: f32 = 0.25;
const EDGE_LEAVES_WORD_MS: u64 = 160;
const SUNG_STRETCH: f64 = 1.1;
const LAST_WORD_EXTRA_SYLLABLES: usize = 1;
const SHORTEST_INTRO_MS: u64 = 2000;
const SHORTEST_PAUSE_MS: u64 = 6000;
const UNTIMED_INTRO_SHARE: f32 = 0.06;
const UNTIMED_SUNG_SHARE: f32 = 0.88;
const UNTIMED_PAUSE_LETTERS: usize = 12;

/// A word, or a cue in languages without spaces.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub start: usize,
    pub end: usize,
    pub from: u64,
    pub until: u64,
    /// First byte and time of its syllables.
    cues: Vec<(usize, u64)>,
    letters: usize,
}

/// How long line `n` lasts. A line's own end can pass the next line, when two are sung at once.
pub fn interval(l: &lyrics::Lyrics, n: usize, duration: u64) -> u64 {
    let x = &l.lines[n];
    let next = l.lines[n + 1..]
        .iter()
        .map(|p| p.start_ms)
        .find(|ms| *ms > x.start_ms)
        .unwrap_or(duration);
    x.end_ms
        .filter(|ms| *ms > x.start_ms)
        .unwrap_or(next)
        .saturating_sub(x.start_ms)
        .max(1)
}
/// Chinese and Japanese are written without spaces. There every letter stands on its own.
fn dense(c: char) -> bool {
    c.is_alphanumeric() && matches!(c, '\u{2e80}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{ff66}'..='\u{ff9f}' | '\u{20000}'..)
}
fn begins_word(text: &str, at: usize) -> bool {
    text[..at].chars().next_back().is_none_or(char::is_whitespace)
}
fn guessed_starts(line: &lyrics::LyricLine, length: u64, syllable_ms: u64) -> (Vec<(usize, u64)>, u64) {
    let text = &line.words;
    let mut before = ' ';
    let mut starts = Vec::new();
    for (at, c) in text.char_indices() {
        if !c.is_whitespace() && (begins_word(text, at) || dense(c) || dense(before) && c.is_alphanumeric()) {
            starts.push(at)
        }
        before = c
    }
    let end = |n: usize| starts.get(n + 1).copied().unwrap_or(text.len());
    let syllables: Vec<usize> = starts.iter().enumerate().map(|(n, &at)| pacing::syllables(&text[at..end(n)])).collect();
    let total = syllables.iter().sum::<usize>() + LAST_WORD_EXTRA_SYLLABLES;
    let sung = (total as f64 * syllable_ms as f64 * SUNG_STRETCH).min(length as f64);
    let mut passed = 0;
    let timed = starts.into_iter().zip(syllables).map(|(at, count)| {
        let from = line.start_ms + (sung * passed as f64 / total as f64) as u64;
        passed += count;
        (at, from)
    });
    (timed.collect(), line.start_ms + sung as u64)
}
/// The words of a line that lasts `length`. Without timings they share it by their syllables.
pub fn words(line: &lyrics::LyricLine, length: u64, syllable_ms: u64) -> Vec<Word> {
    let text = &line.words;
    let mut out: Vec<Word> = Vec::new();
    let word = |start, from| Word { start, end: 0, from, until: 0, cues: vec![(start, from)], letters: 0 };
    let mut last = line.start_ms + length;
    if line.syllables.is_empty() {
        let (starts, sung_until) = guessed_starts(line, length, syllable_ms);
        out.extend(starts.into_iter().map(|(at, from)| word(at, from)));
        last = sung_until
    } else {
        // Japanese and Chinese have no spaces, so there every cue counts.
        let spaced = text.trim().contains(char::is_whitespace);
        for c in &line.syllables {
            match out.last_mut() {
                Some(w) if spaced && !begins_word(text, c.start) => w.cues.push((c.start, c.start_ms)),
                _ => out.push(word(c.start, c.start_ms)),
            }
        }
    }
    for i in 0..out.len() {
        let (next, limit) = out.get(i + 1).map_or((text.len(), last), |w| (w.start, w.from));
        let w = &mut out[i];
        w.end = w.start + text[w.start..next].trim_end().len();
        w.letters = text[w.start..w.end].chars().filter(|c| c.is_alphanumeric()).count();
        let cue = w.cues.last().map_or(w.from, |c| c.1);
        // Without an end the word may be followed by a pause that is not part of it.
        let guess = cue + 500 + 350 * w.letters as u64;
        let end = line.syllables.iter().find(|s| s.start_ms == cue).and_then(|s| s.end_ms).filter(|e| *e > cue);
        w.until = if line.syllables.is_empty() { limit } else { end.unwrap_or(guess).min(limit) }.max(cue + 1)
    }
    out
}
/// How long this look lasts. 0 while something moves, nothing once all of it is over.
pub fn rest(words: &[Word], now: u64) -> Option<u64> {
    if words.iter().any(|w| w.from <= now && now < w.until + EDGE_LEAVES_WORD_MS) {
        return Some(0);
    }
    words.iter().find(|w| w.from > now).map(|w| w.from - now)
}

/// Where the light has come within a word, going through its syllables.
fn progress(w: &Word, now: u64, place: impl Fn(usize) -> f32) -> f32 {
    let n = w.cues.partition_point(|c| c.1 <= now);
    let Some(&(at, from)) = n.checked_sub(1).and_then(|n| w.cues.get(n)) else { return place(w.start) };
    let (next, until) = w.cues.get(n).copied().unwrap_or((w.end, w.until));
    let t = (now - from) as f32 / until.saturating_sub(from).max(1) as f32;
    lerp(place(at), place(next), t.min(1.))
}
/// How the words of a line look at `now` when each lights at once, by the byte they begin with.
pub fn lit_by_word(words: &[Word], l: &TextLayout, now: u64) -> Vec<(usize, Sung)> {
    let look = |w: &Word| {
        if now < w.from || now >= w.until {
            return Some(Sung { lit: Lit::Part(if now < w.from { 0. } else { 1. }), ..Default::default() });
        }
        let (left, right) = l.span(w.start, w.end)?;
        let (since, time) = ((now - w.from) as f32, (w.until - w.from) as f32);
        // Words that fly by would only tremble.
        let up = (since / time * std::f32::consts::PI).sin().max(0.) * (time / 260.).min(1.);
        Some(Sung { lit: Lit::Part(since / RISE as f32), lift: 0.1 * up, grow: 0.018 * up, center: (left + right) * 0.5 })
    };
    words.iter().filter_map(|w| Some((w.start, look(w)?))).collect()
}
struct RowPart {
    start: usize,
    left: f32,
    right: f32,
}
impl RowPart {
    fn width(&self) -> f32 {
        self.right - self.left
    }
}
fn row_parts(l: &TextLayout, mut start: usize, end: usize) -> Vec<RowPart> {
    let mut parts = Vec::with_capacity(1);
    while start < end {
        let row_end = l.line_end(start).min(end);
        parts.extend(l.span(start, row_end).map(|(left, right)| RowPart { start, left, right }));
        start = row_end
    }
    parts
}
pub fn lit_by_letter(words: &[Word], l: &TextLayout, now: u64, rtl: bool, edge_em: f32) -> Vec<(usize, Sung)> {
    let (soft, gap) = (l.font_size * edge_em * 0.5, l.font_size * WORD_GAP_EM);
    let mut looks = Vec::with_capacity(words.len());
    for w in words {
        let width_before = |at: usize| row_parts(l, w.start, at).iter().map(RowPart::width).sum::<f32>();
        let sung = progress(w, now, |at| if at < w.end { width_before(at) } else { width_before(w.end) + gap });
        let leaving = (now.saturating_sub(w.until) as f32 / EDGE_LEAVES_WORD_MS as f32).min(1.);
        let mut edge = lerp(sung - soft, sung + soft, leaving);
        for part in row_parts(l, w.start, w.end) {
            let lit = if rtl { Lit::Edge { at: part.right - edge, soft: -soft } } else { Lit::Edge { at: part.left + edge, soft } };
            looks.push((part.start, Sung { lit, ..Default::default() }));
            edge -= part.width()
        }
    }
    looks
}
/// The entry of `looks` a byte belongs to.
pub fn look_of(looks: &[(usize, Sung)], byte: usize) -> Sung {
    looks[..looks.partition_point(|l| l.0 <= byte)].last().or(looks.first()).map_or(Sung::default(), |l| l.1)
}

/// What the view shows one below the other: a line, or dots while nobody sings.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub line: Option<usize>,
    pub from: u64,
    pub until: u64,
    pub words: Vec<Word>,
    /// Other lines sung at the same time: a second voice or backing vocals.
    pub also: Vec<(usize, Vec<Word>)>,
}
/// A line of notes stands for music without words.
fn silent(words: &str) -> bool {
    !words.chars().any(|c| !c.is_whitespace() && !matches!(c, '♪' | '♫' | '♩' | '♬' | '•' | '·'))
}
fn sung_until(line: &lyrics::LyricLine, words: &[Word]) -> u64 {
    let last_word_ends = words.last().map_or(line.start_ms, |w| w.until);
    last_word_ends.max(line.end_ms.unwrap_or_default())
}
/// A shorter overlap than this is just rounding between one line and the next.
const OVERLAP: u64 = 120;
pub fn estimated_line(l: &lyrics::Lyrics, now: u64, duration: u64) -> usize {
    let letters = |line: &lyrics::LyricLine| (line.words.chars().count() + UNTIMED_PAUSE_LETTERS) as f32;
    let share = (now as f32 / duration.max(1) as f32 - UNTIMED_INTRO_SHARE) / UNTIMED_SUNG_SHARE;
    let mut left = l.lines.iter().map(letters).sum::<f32>() * share.clamp(0., 1.);
    let is_current = |line| {
        left -= letters(line);
        left < 0.
    };
    l.lines.iter().position(is_current).unwrap_or(l.lines.len().saturating_sub(1))
}
pub fn rows(l: &lyrics::Lyrics, duration: u64) -> Vec<Row> {
    if l.sync_type == "UNSYNCED" {
        return (0..l.lines.len())
            .map(|i| Row {
                line: Some(i),
                from: l.lines[i].start_ms,
                until: l.lines[i].start_ms + interval(l, i, duration),
                words: Vec::new(),
                also: Vec::new(),
            })
            .collect();
    }
    let syllable_ms = pacing::syllable_ms(&l.lines);
    let mut out: Vec<Row> = Vec::with_capacity(l.lines.len() + 4);
    let mut end = 0;
    let n = l.lines.len();
    let mut i = 0;
    while i < n {
        let x = &l.lines[i];
        if silent(&x.words) {
            let until = l.lines.get(i + 1).map_or(duration, |n| n.start_ms);
            // Joins the pause before a line of notes with what that stands for.
            let from = if until.saturating_sub(end) < 9000 { end.max(out.last().map_or(0, |r| r.from)) } else { x.start_ms };
            let least = if out.is_empty() { SHORTEST_INTRO_MS } else { SHORTEST_PAUSE_MS };
            if until.saturating_sub(from) >= least && !out.last().is_some_and(|r| r.line.is_none()) {
                out.push(Row { line: None, from, until, words: Vec::new(), also: Vec::new() })
            } else if let Some(r) = out.last_mut().filter(|r| r.line.is_none()) {
                r.until = r.until.max(until)
            }
            end = end.max(until);
            i += 1;
            continue;
        }
        let start = x.start_ms;
        let mut group_end = start + interval(l, i, duration);
        let mut next = i + 1;
        while next < n {
            let y = &l.lines[next];
            if silent(&y.words) {
                break;
            }
            if y.backing {
                next += 1;
                continue;
            }
            let y_end = y.start_ms + interval(l, next, duration);
            // A shared start or a real overlap is another voice, not the next line.
            if y.start_ms < group_end && group_end - y.start_ms >= OVERLAP {
                group_end = group_end.max(y_end);
                next += 1;
            } else {
                break;
            }
        }
        let least = if out.is_empty() { SHORTEST_INTRO_MS } else { SHORTEST_PAUSE_MS };
        if start.saturating_sub(end) >= least && !out.last().is_some_and(|r| r.line.is_none()) {
            out.push(Row { line: None, from: end, until: start, words: Vec::new(), also: Vec::new() })
        }
        let primary = words(x, interval(l, i, duration), syllable_ms);
        let mut last_end = sung_until(x, &primary);
        let mut also = Vec::with_capacity(next - i - 1);
        for k in i + 1..next {
            let y = &l.lines[k];
            let w = words(y, interval(l, k, duration), syllable_ms);
            last_end = last_end.max(sung_until(y, &w));
            also.push((k, w));
        }
        let following = l.lines.get(next).map_or(duration, |z| z.start_ms);
        out.push(Row { line: Some(i), from: start, until: group_end.min(following.max(start)), words: primary, also });
        end = end.max(last_end);
        i = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cue(start: usize, start_ms: u64, end_ms: Option<u64>) -> lyrics::Syllable {
        lyrics::Syllable { start, start_ms, end_ms }
    }
    fn line(words: &str, start_ms: u64, syllables: Vec<lyrics::Syllable>) -> lyrics::LyricLine {
        lyrics::LyricLine { start_ms, words: words.into(), syllables, ..Default::default() }
    }
    fn times(w: &[Word]) -> Vec<(usize, usize, u64, u64)> {
        w.iter().map(|w| (w.start, w.end, w.from, w.until)).collect()
    }

    #[test]
    fn interval_uses_server_end_and_bounds() {
        let mut l = lyrics::Lyrics::default();
        for start_ms in [0, 900, 2300] {
            l.lines.push(line("", start_ms, vec![]))
        }
        l.lines[0].end_ms = Some(500);
        assert_eq!(interval(&l, 0, 5000), 500);
        assert_eq!(interval(&l, 1, 5000), 1400);
        assert_eq!(interval(&l, 2, 5000), 2700);
    }
    #[test]
    fn syllables_join_into_words_and_pauses_stay_out() {
        let l = line("uh-uh да ну", 1000, vec![cue(0, 1000, None), cue(3, 1200, None), cue(6, 1500, None), cue(11, 9000, Some(9300))]);
        let w = words(&l, 12_000, 300);
        // Two letters are not held for the seven seconds until the next word.
        assert_eq!(times(&w), [(0, 5, 1000, 1500), (6, 10, 1500, 2700), (11, 15, 9000, 9300)]);
        assert_eq!(w[0].cues, [(0, 1000), (3, 1200)]);
        let kanji = line("夜に駆ける", 0, vec![cue(0, 0, None), cue(3, 300, None), cue(6, 600, None)]);
        assert_eq!(words(&kanji, 3000, 300).len(), 3, "no spaces, so every cue is a word");
    }
    #[test]
    fn words_without_timings_share_the_line() {
        let sung = line("ab cidef gho", 1000, vec![]);
        assert_eq!(times(&words(&sung, 60_000, 200)), [(0, 2, 1000, 1220), (3, 8, 1220, 1660), (9, 12, 1660, 2100)]);
        assert_eq!(times(&words(&sung, 500, 200)), [(0, 2, 1000, 1100), (3, 8, 1100, 1300), (9, 12, 1300, 1500)]);
        assert!(words(&line("", 0, vec![]), 100, 300).is_empty());
        let w = words(&line("春が、来た yes", 0, vec![]), 2000, 300);
        assert_eq!(w.iter().map(|w| w.start).collect::<Vec<_>>(), [0, 3, 9, 12, 16], "a letter each, commas stay with them");
    }
    #[test]
    fn it_repaints_only_while_something_moves() {
        let l = line("one twooo", 1000, vec![cue(0, 1000, Some(1300)), cue(4, 2000, Some(3000))]);
        let w = words(&l, 4000, 300);
        assert_eq!(rest(&w, 400), Some(600));
        assert_eq!(rest(&w, 1100), Some(0));
        assert_eq!(rest(&w, 1400), Some(0), "the light still leaves the last letter");
        assert_eq!(rest(&w, 1500), Some(500));
        assert_eq!(rest(&w, 3200), None);
    }
    #[test]
    fn the_light_goes_through_syllables() {
        let w = Word { start: 0, end: 10, from: 0, until: 1000, cues: vec![(0, 0), (4, 800)], letters: 10 };
        let place = |at: usize| at as f32 / 10.;
        assert!((progress(&w, 400, place) - 0.2).abs() < 1e-3);
        assert!((progress(&w, 900, place) - 0.7).abs() < 1e-3);
        assert_eq!(progress(&w, 5000, place), 1.);
    }
    #[test]
    fn dots_stand_for_music_without_words() {
        let l = lyrics::Lyrics {
            lines: vec![
                line("one", 5000, vec![cue(0, 5000, Some(5400))]),
                line("two", 6000, vec![cue(0, 6000, Some(6400))]),
                line("♪", 8000, vec![]),
                line("three", 20_000, vec![cue(0, 20_000, Some(20_500))]),
                line("four", 30_000, vec![]),
            ],
            ..Default::default()
        };
        let r: Vec<_> = rows(&l, 40_000).into_iter().map(|r| (r.line, r.from, r.until)).collect();
        assert_eq!(r, [(None, 0, 5000), (Some(0), 5000, 6000), (Some(1), 6000, 8000), (None, 8000, 20_000), (Some(3), 20_000, 30_000), (None, 20_500, 30_000), (Some(4), 30_000, 40_000)]);
        let unsynced = lyrics::Lyrics { sync_type: "UNSYNCED".into(), ..l };
        assert_eq!(rows(&unsynced, 40_000).len(), 5);
    }
    #[test]
    fn overlapping_lines_share_a_row() {
        let mut l = lyrics::Lyrics { sync_type: "LINE_SYNCED".into(), ..Default::default() };
        l.lines.push(lyrics::LyricLine { end_ms: Some(15_000), ..line("I will follow the river", 10_000, vec![]) });
        l.lines.push(lyrics::LyricLine { end_ms: Some(16_500), ..line("Follow the river home", 12_500, vec![]) });
        l.lines.push(lyrics::LyricLine { end_ms: Some(19_000), ..line("Next line", 17_000, vec![]) });
        let r = rows(&l, 30_000);
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].line, r[0].from, r[0].until), (None, 0, 10_000));
        assert_eq!((r[1].line, r[1].from, r[1].until), (Some(0), 10_000, 16_500));
        assert_eq!(r[1].also.len(), 1);
        assert_eq!(r[1].also[0].0, 1);
        assert_eq!(r[1].words.last().unwrap().until, 13_141);
        assert_eq!((r[2].line, r[2].from, r[2].until), (Some(2), 17_000, 19_000));
        // Two lines with the same timestamp are two voices of one row too.
        let mut same = lyrics::Lyrics { sync_type: "LINE_SYNCED".into(), ..Default::default() };
        same.lines.push(line("Lead", 1000, vec![]));
        same.lines.push(line("Oh", 1000, vec![]));
        same.lines.push(line("Next", 4000, vec![]));
        let r = rows(&same, 8000);
        assert_eq!((r.len(), r[0].line, r[0].also.len(), r[0].until), (2, Some(0), 1, 4000));
        assert_eq!(r[0].words[0].until, 1660);
    }
    #[test]
    fn untimed_text_passes_with_the_song() {
        let l = lyrics::Lyrics { lines: vec![line("ab", 0, vec![]), line("a much longer line", 0, vec![]), line("ab", 0, vec![])], ..Default::default() };
        let at = |share: f32| estimated_line(&l, (share * 100_000.) as u64, 100_000);
        assert_eq!([0., 0.05, 0.2, 0.5, 0.9, 1.].map(at), [0, 0, 0, 1, 2, 2]);
    }
    #[test]
    fn backing_vocals_stay_with_their_line_and_let_the_next_one_lead() {
        let ended = |words: &str, start_ms, end_ms| lyrics::LyricLine { end_ms: Some(end_ms), ..line(words, start_ms, vec![]) };
        let echo = lyrics::LyricLine { backing: true, ..ended("(see the morning)", 11_700, 13_800) };
        let l = lyrics::Lyrics {
            sync_type: "LINE_SYNCED".into(),
            lines: vec![ended("to see the morning", 10_000, 12_200), echo, ended("over the water", 12_400, 14_000)],
            ..Default::default()
        };
        let r = rows(&l, 30_000);
        assert_eq!(r.iter().map(|r| r.line).collect::<Vec<_>>(), [None, Some(0), Some(2)]);
        assert_eq!((r[1].until, r[1].also[0].0), (12_200, 1));
    }
    #[test]
    fn a_pause_begins_where_the_line_is_known_to_end() {
        let pause = |end_ms| {
            let first = lyrics::LyricLine { end_ms, ..line("la la", 0, vec![]) };
            let lines = vec![first, line("la la", 9_000, vec![])];
            let r = rows(&lyrics::Lyrics { lines, ..Default::default() }, 12_000);
            r.iter().find(|r| r.line.is_none()).map(|r| (r.from, r.until))
        };
        assert_eq!([Some(2_500), Some(4_000), None].map(pause), [Some((2_500, 9_000)), None, Some((990, 9_000))]);
    }
}
