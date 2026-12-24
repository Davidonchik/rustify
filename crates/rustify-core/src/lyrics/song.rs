use crate::catalog::load_track;
use crate::client::ApiClient;
use crate::spclient::SpClient;
use crate::Pathfinder;

const LENGTH_TOLERANCE_MS: u64 = 3_000;
const TITLE_NOTES: [&str; 12] = [
    "feat", "ft", "featuring", "with", "prod", "remaster", "remastered", "single version", "album version", "radio edit",
    "original mix", "bonus track",
];
const OTHER_RECORDINGS: [&str; 16] = [
    "remix", "live", "acoustic", "slowed", "reverb", "sped up", "speed up", "nightcore", "instrumental", "karaoke", "cover",
    "demo", "orchestral", "ремикс", "кавер", "акустика",
];

#[derive(Clone, Debug)]
pub(super) struct Song {
    pub spotify_id: String,
    pub isrc: Option<String>,
    pub title: String,
    pub artists: Vec<String>,
    pub album: String,
    pub duration_ms: u64,
}

impl Song {
    pub async fn load(api: &ApiClient, track_uri: &str) -> Option<Self> {
        let pathfinder = Pathfinder::new(api.clone());
        let spclient = SpClient::new(api.clone());
        let (track, isrc) = tokio::join!(load_track(&pathfinder, track_uri), spclient.isrc(track_uri));
        let track = track.ok()?;
        let artists: Vec<String> = track.artists.iter().map(|artist| artist.name.clone()).collect();
        Some(Self {
            spotify_id: track_uri.trim_start_matches("spotify:track:").to_owned(),
            isrc: isrc.ok().flatten(),
            title: track.title,
            artists: if artists.is_empty() { vec![track.artist_names] } else { artists },
            album: track.album.map(|album| album.name).unwrap_or_default(),
            duration_ms: track.duration_ms,
        })
    }

    pub fn artist(&self) -> &str {
        self.artists.first().map_or("", String::as_str)
    }

    pub fn plain_title(&self) -> String {
        without_notes(&self.title)
    }

    pub fn seconds(&self) -> String {
        (self.duration_ms as f64 / 1000.0).round().to_string()
    }

    pub fn has_length(&self, other_ms: u64) -> bool {
        other_ms.abs_diff(self.duration_ms) <= LENGTH_TOLERANCE_MS
    }

    pub fn lasts_until(&self, moment_ms: u64) -> bool {
        moment_ms <= self.duration_ms + LENGTH_TOLERANCE_MS
    }

    pub fn is_same_as(&self, title: &str, artist: &str) -> bool {
        let sung_by = |name: &String| !share_alphabet(name, artist) || same_name(name, artist);
        let same_recording = OTHER_RECORDINGS
            .iter()
            .all(|version| contains_words(&words(&self.title), version) == contains_words(&words(title), version));
        same_recording && self.artists.iter().any(sung_by) && same_name(&self.plain_title(), &without_notes(title))
    }
}

fn without_notes(title: &str) -> String {
    let mut plain = String::with_capacity(title.len());
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let Some(length) = rest[open..].find([')', ']']) else { break };
        let close = open + length + 1;
        let kept = if is_note(&rest[open..close]) { rest[..open].trim_end() } else { &rest[..close] };
        plain.push_str(kept);
        rest = &rest[close..];
    }
    plain.push_str(rest);
    let name = match plain.rsplit_once(" - ") {
        Some((name, note)) if is_note(note) => name.trim(),
        _ => plain.trim(),
    };
    if name.is_empty() { title.to_owned() } else { name.to_owned() }
}

fn is_note(text: &str) -> bool {
    let text = words(text);
    TITLE_NOTES.iter().any(|note| contains_words(&text, note))
}

fn words(text: &str) -> String {
    let letters = text.to_lowercase().replace('ё', "е");
    letters.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

fn contains_words(text: &str, wanted: &str) -> bool {
    format!(" {text} ").contains(&format!(" {wanted} "))
}

fn same_name(wanted: &str, found: &str) -> bool {
    let (wanted, found) = (words(wanted), words(found));
    !wanted.is_empty() && !found.is_empty() && (contains_words(&found, &wanted) || contains_words(&wanted, &found))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Alphabet {
    Latin,
    Cyrillic,
    EastAsian,
    Other,
}

fn alphabet(letter: char) -> Option<Alphabet> {
    if !letter.is_alphabetic() {
        return None;
    }
    Some(match letter {
        'a'..='z' | 'A'..='Z' | '\u{c0}'..='\u{24f}' => Alphabet::Latin,
        '\u{400}'..='\u{52f}' => Alphabet::Cyrillic,
        '\u{3040}'..='\u{9fff}' | '\u{ac00}'..='\u{d7a3}' | '\u{f900}'..='\u{faff}' => Alphabet::EastAsian,
        _ => Alphabet::Other,
    })
}

fn share_alphabet(first: &str, second: &str) -> bool {
    let of_first: Vec<Alphabet> = first.chars().filter_map(alphabet).collect();
    let mut of_second = second.chars().filter_map(alphabet).peekable();
    of_first.is_empty() || of_second.peek().is_none() || of_second.any(|letter| of_first.contains(&letter))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(title: &str, artists: &[&str]) -> Song {
        Song {
            spotify_id: "id".into(),
            isrc: None,
            title: title.into(),
            artists: artists.iter().map(|artist| artist.to_string()).collect(),
            album: String::new(),
            duration_ms: 200_000,
        }
    }

    #[test]
    fn notes_about_a_release_are_not_part_of_the_name() {
        for (title, plain) in [
            ("Blinding Lights", "Blinding Lights"),
            ("Save Your Tears (with Ariana Grande) (Remix)", "Save Your Tears (Remix)"),
            ("Heroes - 2017 Remaster", "Heroes"),
            ("Дежавю (feat. Кто-то)", "Дежавю"),
            ("Bitter Sweet Symphony - Radio Edit", "Bitter Sweet Symphony"),
            ("Song [Live at Wembley]", "Song [Live at Wembley]"),
            ("(feat. Nobody)", "(feat. Nobody)"),
        ] {
            assert_eq!(without_notes(title), plain);
        }
    }

    #[test]
    fn the_same_song_is_known_by_name_and_any_of_its_artists() {
        let duet = song("Хорошо", &["Голос Омерики", "Нуки"]);
        assert!(duet.is_same_as("Хорошо", "Нуки"));
        assert!(duet.is_same_as("ХОРОШО (feat. Нуки)", "Голос Омерики, Нуки"));
        assert!(!duet.is_same_as("Хорошо", "Кто-то другой"));
        assert!(!duet.is_same_as("Хорошо там", "Кто-то другой"));
    }

    #[test]
    fn an_artist_written_in_another_alphabet_is_not_compared() {
        let song = song("Группа крови", &["Кино"]);
        assert!(song.is_same_as("Группа крови", "Viktor Tsoi, Kino"));
        assert!(!song.is_same_as("Звезда по имени Солнце", "Viktor Tsoi, Kino"));
    }

    #[test]
    fn another_recording_is_another_song() {
        let song = song("Levitating", &["Dua Lipa"]);
        assert!(!song.is_same_as("Levitating (Live)", "Dua Lipa"));
        assert!(!song.is_same_as("Levitating - Slowed", "Dua Lipa"));
        assert!(song.has_length(202_900) && !song.has_length(203_100));
        assert!(song.lasts_until(150_000) && !song.lasts_until(203_100));
    }
}
