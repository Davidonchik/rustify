use super::song::Song;
use super::ttml::verses;
use super::verse::timed;
use super::{get_json, get_text, Lyrics, Source};
use crate::client::ApiClient;
use serde_json::Value;

const SITE: &str = "https://lrc.red/";

pub(super) async fn find(api: &ApiClient, song: &Song) -> Option<(Source, Lyrics)> {
    let (source, ttml) = match by_isrc(api, song).await {
        Some(ttml) => (Source::Apple, ttml),
        None => (Source::OtherRelease, by_name(api, song).await?),
    };
    Some((source, timed(verses(&ttml)?, "lrc.red")?))
}

async fn by_isrc(api: &ApiClient, song: &Song) -> Option<String> {
    let isrc = song.isrc.as_ref()?;
    get_text(api, &format!("{SITE}s/{isrc}.ttml")).await
}

async fn by_name(api: &ApiClient, song: &Song) -> Option<String> {
    let wanted = format!("{} {}", song.plain_title(), song.artist());
    let found = get_json(api, &format!("{SITE}api/v1"), &[("q", &wanted)]).await?;
    let address = lyrics_address(found["results"].as_array()?, song)?;
    get_text(api, address).await
}

fn lyrics_address<'a>(results: &'a [Value], song: &Song) -> Option<&'a str> {
    let text = |result: &'a Value, key: &str| result[key].as_str().unwrap_or_default();
    let matching = || {
        results.iter().filter(|result| {
            let length_ms = result["duration"].as_f64().map(|seconds| (seconds * 1000.0) as u64);
            song.is_same_as(text(result, "track_name"), text(result, "artist_name"))
                && length_ms.is_some_and(|ms| song.has_length(ms))
        })
    };
    let by_word = matching().find(|result| text(result, "timing_type").eq_ignore_ascii_case("word"));
    let best = by_word.or_else(|| matching().next())?;
    Some(text(best, "lyricsUrl")).filter(|address| address.starts_with(SITE))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn words_of_the_same_recording_come_before_its_lines() {
        let song = Song {
            spotify_id: "id".into(),
            isrc: None,
            title: "Blinding Lights".into(),
            artists: vec!["The Weeknd".into()],
            album: String::new(),
            duration_ms: 200_040,
        };
        let result = |title: &str, seconds: u64, timing: &str, url: &str| {
            json!({"track_name": title, "artist_name": "The Weeknd", "duration": seconds, "timing_type": timing, "lyricsUrl": url})
        };
        let results = [
            result("Blinding Lights (Remix)", 200, "word", "https://lrc.red/s/remix.ttml"),
            result("Blinding Lights", 261, "word", "https://lrc.red/s/long.ttml"),
            result("Blinding Lights", 200, "line", "https://lrc.red/s/lines.ttml"),
            result("Blinding Lights", 201, "Word", "https://lrc.red/s/words.ttml"),
        ];
        assert_eq!(lyrics_address(&results, &song), Some("https://lrc.red/s/words.ttml"));
        assert_eq!(lyrics_address(&results[..3], &song), Some("https://lrc.red/s/lines.ttml"));
        assert_eq!(lyrics_address(&results[..2], &song), None);
        let elsewhere = [result("Blinding Lights", 200, "word", "https://example.com/words.ttml")];
        assert_eq!(lyrics_address(&elsewhere, &song), None);
    }
}
