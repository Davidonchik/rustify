use super::{LyricLine, Syllable};

const USUAL_SYLLABLE_MS: u64 = 300;
const SYLLABLES_TO_JUDGE_PACE: usize = 4;
const BURST_CUES: usize = 6;
const FASTEST_SYLLABLES_PER_SECOND: u64 = 16;
const CYRILLIC_VOWELS: &str = "аеёиоуыэюяіїєў";
const LATIN_VOWELS: &str = "aeiouyäöüàáâãåæèéêëìíîïòóôõøùúûýÿœ";

pub fn syllables(text: &str) -> usize {
    let mut count = 0;
    let mut after_latin_vowel = false;
    for letter in text.chars().flat_map(char::to_lowercase) {
        let latin_vowel = LATIN_VOWELS.contains(letter);
        if CYRILLIC_VOWELS.contains(letter) || is_whole_syllable(letter) || latin_vowel && !after_latin_vowel {
            count += 1;
        }
        after_latin_vowel = latin_vowel;
    }
    count.max(1)
}

pub(super) fn is_whole_syllable(letter: char) -> bool {
    matches!(letter, 'ぁ'..='ヺ' | '\u{3400}'..='\u{9fff}' | '가'..='힣' | '\u{f900}'..='\u{faff}' | '\u{20000}'..)
}

pub fn syllable_ms(lines: &[LyricLine]) -> u64 {
    let sung: Vec<&LyricLine> = lines.iter().filter(|line| !line.backing).collect();
    let mut paces: Vec<u64> = sung
        .windows(2)
        .filter_map(|pair| {
            let count = syllables(&pair[0].words);
            let until_next = pair[1].start_ms.saturating_sub(pair[0].start_ms);
            (count >= SYLLABLES_TO_JUDGE_PACE && until_next > 0).then_some(until_next / count as u64)
        })
        .collect();
    if paces.is_empty() {
        return USUAL_SYLLABLE_MS;
    }
    paces.sort_unstable();
    paces[paces.len() / 4].max(1)
}

pub(super) fn is_singable(text: &str, cues: &[Syllable]) -> bool {
    let in_order = cues.windows(2).all(|pair| pair[0].start_ms <= pair[1].start_ms);
    in_order
        && cues.windows(BURST_CUES).all(|burst| {
            let (first, last) = (&burst[0], &burst[BURST_CUES - 1]);
            let count = syllables(&text[first.start..last.start]) as u64;
            count * 1000 <= FASTEST_SYLLABLES_PER_SECOND * (last.start_ms - first.start_ms)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start_ms: u64, words: &str) -> LyricLine {
        LyricLine { start_ms, words: words.into(), ..Default::default() }
    }

    fn cue(start: usize, start_ms: u64) -> Syllable {
        Syllable { start, start_ms, end_ms: None }
    }

    #[test]
    fn vowels_are_counted_in_every_script() {
        assert_eq!(syllables("Тихий вечер над рекою"), 8);
        assert_eq!(syllables("lanterns by the river"), 6);
        assert_eq!(syllables("東京"), 2);
        assert_eq!(syllables("사랑해"), 3);
        assert_eq!(syllables("тсс"), 1, "a word without vowels still takes time");
    }

    #[test]
    fn the_pace_comes_from_the_lines_sung_without_a_pause() {
        let lines = [
            line(0, "ла ла ла ла"),
            line(1_000, "ла ла ла ла"),
            line(2_000, "ла ла ла ла"),
            line(30_000, "ла"),
            line(31_000, "ла ла ла ла"),
        ];
        assert_eq!(syllable_ms(&lines), 250);
        assert_eq!(syllable_ms(&lines[..1]), USUAL_SYLLABLE_MS);
    }

    #[test]
    fn words_that_rush_or_go_back_are_not_singable() {
        let text = "la la la la la la";
        let evenly = |step: u64| -> Vec<Syllable> { (0..6).map(|n| cue(n * 3, n as u64 * step)).collect() };
        assert!(is_singable(text, &evenly(100)));
        assert!(!is_singable(text, &evenly(50)));
        assert!(!is_singable(text, &[cue(0, 500), cue(3, 400)]));
    }
}
