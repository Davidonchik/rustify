use super::song::Song;
use super::ttml::verses;
use super::verse::timed;
use super::{get_json, Lyrics, Source};
use crate::client::ApiClient;
use serde_json::Value;

const API: &str = "https://api.amll.dev/v1/lyrics/get";

pub(super) async fn find(api: &ApiClient, song: &Song) -> Option<(Source, Lyrics)> {
    let answer = match ttml(api, "spotifyId", &song.spotify_id).await {
        Some(answer) => answer,
        None => ttml(api, "isrc", song.isrc.as_ref()?).await?,
    };
    Some((Source::Amll, timed(verses(answer["data"]["lyrics"].as_str()?)?, "AMLL")?))
}

async fn ttml(api: &ApiClient, key: &str, value: &str) -> Option<Value> {
    get_json(api, API, &[(key, value), ("format", "ttml")]).await
}
