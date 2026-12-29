//! NetEase Cloud Music, through a NeteaseCloudMusicApi deployment on Vercel. NetEase itself limits how
//! often one address may ask it, so nothing here talks to it directly.
use super::apple::{same_name, search_terms};
use super::{cues, parse_lrc, right_to_left, LyricLine, Lyrics, LRCLIB_AGENT, LONGEST_MS, MOST_LETTERS, MOST_LINES};
use crate::catalog::Track;
use crate::client::ApiClient;
use crate::error::SpotifyError;
use serde_json::Value;

const API: &str = "https://neteaseapi-eight-tan.vercel.app";
/// The address the API is told to ask for: NetEase refuses most addresses outside China.
const REAL_IP: &str = "116.25.146.177";

/// The id of the search result that is this song: the same artist and length first, then the same
/// title and a length to the second.
fn pick_song(found: &Value, title: &str, artist: &str, length_s: f64) -> Option<u64> {
    let songs = found["result"]["songs"].as_array()?;
    let seconds = |s: &Value| s["dt"].as_f64().or_else(|| s["duration"].as_f64()).unwrap_or(0.) / 1000.;
    let fits = |s: &Value, within: f64| length_s <= 0. || seconds(s) == 0. || (seconds(s) - length_s).abs() <= within;
    let same_artist = |s: &Value| {
        let all = s["ar"].as_array().or_else(|| s["artists"].as_array());
        all.is_some_and(|all| all.iter().any(|a| same_name(a["name"].as_str().unwrap_or(""), artist)))
    };
    let same_title = |s: &Value| same_name(s["name"].as_str().unwrap_or(""), title);
    songs
        .iter()
        .find(|s| same_artist(s) && fits(s, 5.))
        .or_else(|| songs.iter().find(|s| same_title(s) && length_s > 0. && seconds(s) > 0. && fits(s, 2.)))
        .and_then(|s| s["id"].as_u64())
}

/// NetEase's word-by-word lyrics (YRC): `[start,length](start,length,0)word(start,length,0)word`, all
/// in milliseconds. The lines of JSON with the credits are skipped.
fn parse_yrc(source: &str) -> Vec<LyricLine> {
    // `(1,2,0)` at the start of `text`: start, length, and how long the tag is.
    fn tag(text: &str) -> Option<(u64, u64, usize)> {
        let inner = text.strip_prefix('(')?;
        let end = inner.find(')')?;
        let mut numbers = inner[..end].split(',');
        let (start, length, kind) = (numbers.next()?.parse().ok()?, numbers.next()?.parse().ok()?, numbers.next()?);
        (numbers.next().is_none() && kind.parse::<i64>().is_ok()).then_some((start, length, end + 2))
    }
    let mut lines = Vec::new();
    for raw in source.lines().take(MOST_LINES * 2) {
        let raw = raw.trim();
        let Some((head, body)) = raw.strip_prefix('[').and_then(|r| r.split_once(']')) else { continue };
        let Some((start, length)) = head.split_once(',') else { continue };
        let (Ok(start), Ok(length)) = (start.parse::<u64>(), length.parse::<u64>()) else { continue };
        let tags: Vec<(usize, (u64, u64, usize))> = body.match_indices('(').filter_map(|(at, _)| Some((at, tag(&body[at..])?))).collect();
        let mut words = Vec::with_capacity(tags.len());
        for (i, &(at, (from, lasts, size))) in tags.iter().enumerate() {
            let end = tags.get(i + 1).map_or(body.len(), |t| t.0);
            let text = &body[at + size..end];
            if !text.trim().is_empty() && from <= LONGEST_MS {
                words.push(LyricLine { start_ms: from, end_ms: Some(from.saturating_add(lasts)).filter(|t| *t > from), words: text.to_owned(), ..Default::default() });
            }
        }
        let text: String = words.iter().map(|w| w.words.as_str()).collect::<String>().trim().chars().take(MOST_LETTERS).collect();
        if text.is_empty() || start > LONGEST_MS || lines.len() == MOST_LINES {
            continue;
        }
        let syllables = cues(&text, &words).unwrap_or_default();
        lines.push(LyricLine { start_ms: start, end_ms: Some(start.saturating_add(length)).filter(|t| *t > start), words: text, syllables, ..Default::default() });
    }
    lines.sort_by_key(|l| l.start_ms);
    // NetEase has no second voices: a line that runs into the next one is only timed loosely.
    for i in 1..lines.len() {
        let next = lines[i].start_ms;
        let line = &mut lines[i - 1];
        line.end_ms = line.end_ms.map(|e| e.min(next)).filter(|e| *e > line.start_ms);
    }
    lines
}

/// What `/lyric/new` answered: word by word, else the timed lines, else any words at all.
fn read_answer(answer: &Value) -> Option<Lyrics> {
    let named = |sync_type: &str, lines: Vec<LyricLine>| Lyrics {
        sync_type: sync_type.into(),
        is_rtl: right_to_left(&lines),
        lines,
        provider: Some("netease".into()),
        provider_display_name: Some("NetEase".into()),
        language: None,
    };
    // A song with no words.
    let instrumental = || named("UNSYNCED", Vec::new());
    if answer["nolyric"] == true {
        return Some(instrumental());
    }
    let words = parse_yrc(answer["yrc"]["lyric"].as_str().unwrap_or(""));
    if !words.is_empty() {
        return Some(named("LINE_SYNCED", words));
    }
    let texts: Vec<String> = ["lrc", "tlyric", "romalrc"]
        .iter()
        .map(|key| answer[*key]["lyric"].as_str().unwrap_or("").lines().filter(|l| !l.trim_start().starts_with('{')).collect::<Vec<_>>().join("\n"))
        .filter(|text| !text.trim().is_empty())
        .collect();
    let read = texts.iter().find_map(|t| parse_lrc(true, t.as_bytes()).filter(|l| l.sync_type != "UNSYNCED")).or_else(|| parse_lrc(false, texts.first()?.as_bytes()))?;
    // What NetEase writes for instrumentals.
    if read.lines.len() <= 2 && read.lines.iter().any(|l| l.words.contains("纯音乐")) {
        return Some(instrumental());
    }
    Some(named(&read.sync_type, read.lines))
}

async fn get(api: &ApiClient, path: &str, query: &[(&str, &str)]) -> Result<Option<Value>, SpotifyError> {
    let Ok(url) = reqwest::Url::parse_with_params(&format!("{API}{path}"), query) else { return Ok(None) };
    match api.get_public_bytes(url.as_str(), &[("User-Agent", LRCLIB_AGENT)]).await {
        Ok(bytes) => Ok(Some(serde_json::from_slice(&bytes)?)),
        Err(SpotifyError::Status { status: 404, .. }) => Ok(None),
        Err(e) => Err(e),
    }
}

pub(super) async fn load(api: &ApiClient, track: &Track) -> Result<Option<Lyrics>, SpotifyError> {
    let artist = track.artists.first().map_or(&track.artist_names, |a| &a.name);
    let (title, artist) = search_terms(&track.title, artist);
    // Without an artist any song of that name would match.
    if title.is_empty() || artist.is_empty() {
        return Ok(None);
    }
    let words = format!("{title} {artist}");
    let Some(found) = get(api, "/cloudsearch", &[("keywords", &words), ("limit", "5"), ("realIP", REAL_IP)]).await? else { return Ok(None) };
    let Some(id) = pick_song(&found, &title, &artist, track.duration_ms as f64 / 1000.) else { return Ok(None) };
    let Some(answer) = get(api, "/lyric/new", &[("id", &id.to_string()), ("realIP", REAL_IP)]).await? else { return Ok(None) };
    Ok(read_answer(&answer))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_same_song_is_picked() {
        let found = json!({"result": {"songs": [
            {"id": 1, "name": "Song", "ar": [{"name": "Cover Band"}], "dt": 260000},
            {"id": 2, "name": "Song", "artists": [{"name": "Band"}], "duration": 203000},
        ]}});
        assert_eq!(pick_song(&found, "Song", "Band", 200.), Some(2));
        assert_eq!(pick_song(&found, "Song", "Someone", 203.5), Some(2));
        assert_eq!(pick_song(&found, "Song", "Someone", 230.), None);
        assert_eq!(pick_song(&json!({"code": 400}), "Song", "Band", 200.), None);
    }

    #[test]
    fn word_by_word_lyrics_are_read() {
        let yrc = "{\"t\":0,\"c\":[{\"tx\":\"作曲: \"}]}\n[1000,2000](1000,500,0)Hello (1500,500,0)(oh) (2000,900,0)you\n[2500,500](2500,500,0)还(2600,100,0)没\n";
        let l = read_answer(&json!({"yrc": {"lyric": yrc}, "lrc": {"lyric": "[00:01.00]no"}})).unwrap();
        assert_eq!((l.sync_type.as_str(), l.lines.len()), ("LINE_SYNCED", 2));
        assert_eq!(l.lines[0].words, "Hello (oh) you");
        assert_eq!(l.lines[0].syllables.iter().map(|s| (s.start, s.start_ms, s.end_ms)).collect::<Vec<_>>(), [(0, 1000, Some(1500)), (6, 1500, Some(2000)), (11, 2000, Some(2900))]);
        assert_eq!(l.lines[0].end_ms, Some(2500), "it does not sing over the next line");
        assert_eq!(l.lines[1].syllables.len(), 2);
    }

    #[test]
    fn without_them_the_timed_lines_are() {
        let l = read_answer(&json!({"yrc": {"lyric": ""}, "lrc": {"lyric": "{\"t\":0}\n[00:01.00]One\n[00:02.00]Two"}})).unwrap();
        assert_eq!((l.sync_type.as_str(), l.lines.len(), l.lines[1].words.as_str()), ("LINE_SYNCED", 2, "Two"));
        let l = read_answer(&json!({"lrc": {"lyric": "One\nTwo"}})).unwrap();
        assert_eq!((l.sync_type.as_str(), l.lines.len()), ("UNSYNCED", 2));
        assert!(read_answer(&json!({"nolyric": true})).unwrap().lines.is_empty());
        assert!(read_answer(&json!({"lrc": {"lyric": "[00:05.00]纯音乐,请欣赏"}})).unwrap().lines.is_empty());
        assert!(read_answer(&json!({"lrc": {"lyric": ""}})).is_none());
    }
}
