use super::quality::{Quality, Source};
use super::song::Song;
use super::ttml::clock_ms;
use super::verse::{timed, LineDraft, Verse};
use super::word_times::moved;
use super::{get_json, parse_lrc, Lyrics};
use crate::client::ApiClient;
use serde_json::Value;

const API: &str = "https://lyricsplus.binimum.org/v2/lyrics/get";
const EVEN_CUES_OF_A_CREDIT: usize = 3;
const LENGTH_BEYOND_TEXT_MS: u64 = 500;
const QQ_MUSIC_LAG_MS: i64 = 95;

pub(super) async fn find(api: &ApiClient, song: &Song) -> Vec<(Source, Lyrics)> {
    let this_release = match &song.isrc {
        Some(isrc) => ask(api, song, Some(("isrc", isrc))).await,
        None => None,
    };
    if this_release.as_ref().is_some_and(|(_, lyrics)| Quality::of(lyrics) == Quality::Words) {
        return this_release.into_iter().collect();
    }
    let (any_release, qq_music) = tokio::join!(ask(api, song, None), ask(api, song, Some(("source", "qq"))));
    [this_release, any_release, qq_music].into_iter().flatten().collect()
}

async fn ask(api: &ApiClient, song: &Song, about: Option<(&str, &str)>) -> Option<(Source, Lyrics)> {
    let seconds = song.seconds();
    let title = song.plain_title();
    let mut query = vec![("title", title.as_str()), ("artist", song.artist()), ("duration", &seconds)];
    query.extend(about);
    parse(&get_json(api, API, &query).await?, song)
}

fn parse(answer: &Value, song: &Song) -> Option<(Source, Lyrics)> {
    let about = &answer["metadata"];
    let text = |key: &str| about[key].as_str().unwrap_or_default();
    let same_release = song.isrc.as_ref().is_some_and(|isrc| text("sourceUrl").contains(isrc.as_str()));
    if !same_release && !text("title").is_empty() && !song.is_same_as(text("title"), text("artist")) {
        return None;
    }
    let provider = text("source");
    let source = match provider {
        "Apple" | "lrc.red" if same_release => Source::Apple,
        "QQ Music" => Source::QqMusic,
        "Deezer" => Source::Deezer,
        _ => Source::OtherRelease,
    };
    let provider = if provider.is_empty() { "LyricsPlus".to_owned() } else { format!("LyricsPlus · {provider}") };

    let entries = answer["lyrics"].as_array()?;
    if answer["type"] != "None" && (same_release || is_timed_for(song, about, entries)) {
        let verses = entries.iter().skip_while(|entry| is_credit(entry)).filter_map(verse).collect();
        let lyrics = timed(verses, &provider)?;
        return Some((source, if source == Source::QqMusic { moved(lyrics, -QQ_MUSIC_LAG_MS) } else { lyrics }));
    }
    let text: Vec<&str> = entries.iter().filter_map(|entry| entry["text"].as_str()).collect();
    let plain = parse_lrc(false, text.join("\n").as_bytes())?;
    Some((source, Lyrics { provider_display_name: Some(provider), ..plain }))
}

fn is_timed_for(song: &Song, about: &Value, entries: &[Value]) -> bool {
    let text_end_ms = entries.iter().filter_map(sung).map(|(_, end_ms)| end_ms).max().unwrap_or_default();
    let stated_ms = about["totalDuration"].as_str().and_then(clock_ms).unwrap_or_default();
    if stated_ms > text_end_ms + LENGTH_BEYOND_TEXT_MS {
        song.has_length(stated_ms)
    } else {
        song.lasts_until(text_end_ms)
    }
}

fn verse(entry: &Value) -> Option<Verse> {
    let (start_ms, end_ms) = sung(entry)?;
    let (mut lead, mut backing) = (LineDraft::default(), LineDraft::default());
    for syllable in entry["syllabus"].as_array().into_iter().flatten() {
        let draft = if syllable["isBackground"] == true { &mut backing } else { &mut lead };
        draft.push(syllable["text"].as_str().unwrap_or_default(), sung(syllable));
    }
    if entry["syllabus"].as_array().is_none_or(Vec::is_empty) {
        lead.push(entry["text"].as_str()?, None);
    }
    Verse::new(lead, backing, start_ms, Some(end_ms))
}

fn sung(entry: &Value) -> Option<(u64, u64)> {
    let start_ms = entry["time"].as_f64()?.max(0.0);
    let length_ms = entry["duration"].as_f64().unwrap_or_default().max(0.0);
    Some((start_ms.round() as u64, (start_ms + length_ms).round() as u64))
}

fn is_credit(entry: &Value) -> bool {
    let cues = entry["syllabus"].as_array().map_or(&[][..], Vec::as_slice);
    let lengths: Vec<f64> = cues.iter().filter_map(|cue| cue["duration"].as_f64()).collect();
    let evenly_timed = lengths.iter().all(|length| (length - lengths[0]).abs() <= 1.0);
    let names_a_role = entry["text"].as_str().is_some_and(|text| text.contains('：'));
    names_a_role || lengths.len() >= EVEN_CUES_OF_A_CREDIT && evenly_timed
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn song() -> Song {
        Song {
            spotify_id: "id".into(),
            isrc: Some("RUA110900123".into()),
            title: "Группа крови".into(),
            artists: vec!["Кино".into()],
            album: String::new(),
            duration_ms: 286_000,
        }
    }

    fn syllable(text: &str, time: u64, duration: u64) -> Value {
        json!({"text": text, "time": time, "duration": duration})
    }

    #[test]
    fn credits_are_dropped_and_words_keep_their_times() {
        let credit = json!({"time": 0, "duration": 9_000, "text": "Группа крови - Кино", "syllabus": [
            syllable("Группа", 0, 3_000), syllable(" ", 3_000, 3_000), syllable("крови", 6_000, 3_000)]});
        let line = json!({"time": 45_520, "duration": 900, "text": "Тихая вода", "syllabus": [
            syllable("Тихая ", 45_520, 400), syllable("вода", 45_920, 500)]});
        let writer = json!({"time": 9_000, "duration": 500, "text": "Lyrics by：Виктор Цой"});
        let answer = json!({"type": "Word", "metadata": {"source": "QQ Music"}, "lyrics": [credit, writer, line]});
        let (source, lyrics) = parse(&answer, &song()).unwrap();
        assert_eq!((source, lyrics.provider_display_name.as_deref()), (Source::QqMusic, Some("LyricsPlus · QQ Music")));
        assert_eq!((lyrics.lines.len(), lyrics.lines[0].words.as_str()), (1, "Тихая вода"));
        assert_eq!((lyrics.lines[0].start_ms, lyrics.lines[0].syllables[1].end_ms), (45_425, Some(46_325)));
    }

    #[test]
    fn backing_vocals_do_not_break_the_words_they_overlap() {
        let mut echo = syllable("(away)", 1_800, 900);
        echo["isBackground"] = json!(true);
        let line = json!({"time": 1_000, "duration": 1_700, "text": "sail away (away)", "syllabus": [
            syllable("sail ", 1_000, 400), syllable("away ", 1_400, 600), echo]});
        let answer = json!({"type": "Word", "metadata": {"source": "Apple"}, "lyrics": [line]});
        let (_, lyrics) = parse(&answer, &song()).unwrap();
        assert_eq!(lyrics.lines.iter().map(|line| (line.words.as_str(), line.backing)).collect::<Vec<_>>(), [
            ("sail away", false),
            ("(away)", true),
        ]);
        assert_eq!(lyrics.lines[0].syllables.len(), 2);
    }

    #[test]
    fn times_of_a_longer_recording_are_not_used() {
        let sync_type = |length: &str, text_end_ms: u64, url: &str| {
            let line = json!({"time": 1_000, "duration": text_end_ms - 1_000, "text": "Тихая вода"});
            let about = json!({"totalDuration": length, "sourceUrl": url});
            parse(&json!({"type": "Line", "metadata": about, "lyrics": [line]}), &song()).unwrap().1.sync_type
        };
        assert_eq!(sync_type("5:20.000", 1_900, ""), "UNSYNCED");
        assert_eq!(sync_type("0:01.900", 1_900, ""), "LINE_SYNCED", "this is where the text ends, not the recording");
        assert_eq!(sync_type("4:46.000", 380_000, ""), "UNSYNCED", "the text is longer than the song");
        assert_eq!(sync_type("5:20.000", 1_900, "https://lrc.red/s/RUA110900123"), "LINE_SYNCED");
    }

    #[test]
    fn another_song_is_refused_unless_the_isrc_is_the_same() {
        let line = json!({"time": 1_000, "duration": 900, "text": "Blood type"});
        let source_of = |title: &str, url: &str| {
            let about = json!({"title": title, "artist": "Kino", "source": "Apple", "sourceUrl": url});
            parse(&json!({"type": "Line", "metadata": about, "lyrics": [line]}), &song()).map(|(source, _)| source)
        };
        assert_eq!(source_of("Blood Type", "https://lrc.red/s/GBAYE0000001"), None);
        assert_eq!(source_of("Blood Type", "https://lrc.red/s/RUA110900123"), Some(Source::Apple));
        assert_eq!(source_of("Группа крови", "https://lrc.red/s/GBAYE0000001"), Some(Source::OtherRelease));
    }
}
