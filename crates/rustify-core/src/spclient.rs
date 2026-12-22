use crate::cache::AudioCache;
use crate::client::ApiClient;
use crate::error::SpotifyError;
use crate::playplay::{PlayPlayEngine, PLAYPLAY_TOKEN, PLAYPLAY_VERSION};
use crate::proto::{
    field_bytes, field_string, field_varint, first_bytes, first_varint, parse_fields,
};
use serde_json::Value;
use rustify_proto::endpoints::*;
use rustify_proto::DESKTOP_VERSION;
use rustify_audio::GrowingAudio;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const CLIENT_ID: &str = "65b708073fc0480ea92a077233ca87bd";
const PLAYPLAY_APP_VERSION: &str = "130800620";
const PLAYPLAY_USER_AGENT: &str = "Spotify/130800620 Linux/0 (PC desktop)";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[repr(u8)]
pub enum AudioQuality {
    #[default]
    Auto = 0,
    Lossless = 1,
    High = 2,
    Normal = 3,
    Low = 4,
}

impl AudioQuality {
    pub const ALL: [Self; 5] = [Self::Auto, Self::Lossless, Self::High, Self::Normal, Self::Low];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        Self::ALL.get(i).copied().unwrap_or(Self::Auto)
    }

    pub fn cache_tag(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Lossless => "lossless",
            Self::High => "high",
            Self::Normal => "normal",
            Self::Low => "low",
        }
    }

    /// Audio file format ranks: 22 = FLAC 24-bit, 16 = FLAC, 2 = Ogg 320,
    /// 1 = Ogg 160, 0 = Ogg 96.
    pub fn rank(self, format: u32) -> Option<u8> {
        match self {
            Self::Auto => match format {
                22 => Some(0),
                16 => Some(1),
                2 => Some(2),
                1 => Some(3),
                0 => Some(4),
                _ => None,
            },
            Self::Lossless => match format {
                22 => Some(0),
                16 => Some(1),
                2 => Some(2),
                1 => Some(3),
                0 => Some(4),
                _ => None,
            },
            Self::High => match format {
                2 => Some(0),
                1 => Some(1),
                0 => Some(2),
                _ => None,
            },
            Self::Normal => match format {
                1 => Some(0),
                0 => Some(1),
                _ => None,
            },
            Self::Low => (format == 0).then_some(0),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Lossless => "Lossless",
            Self::High => "High 320 kbps",
            Self::Normal => "Normal 160 kbps",
            Self::Low => "Low 96 kbps",
        }
    }
}

static AUDIO_QUALITY: AtomicU8 = AtomicU8::new(AudioQuality::Auto as u8);

pub fn audio_quality() -> AudioQuality {
    AudioQuality::from_index(AUDIO_QUALITY.load(Ordering::Relaxed) as usize)
}

pub fn set_audio_quality(quality: AudioQuality) {
    let previous = AUDIO_QUALITY.swap(quality as u8, Ordering::Relaxed);
    if previous != quality as u8 {
        if let Ok(mut cache) = shared_memory_cache().lock() {
            cache.clear();
        }
    }
}

#[derive(Debug, Clone)]
pub struct AudioFileEntry {
    pub file_id: String,
    pub format: u32,
    pub size_hint: u64,
}

/// Resolved autoplay continuation for a playback context.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AutoplayContext {
    /// Context URI returned by context-resolve (playlist or station, may have query).
    pub uri: String,
    pub title: String,
    pub tracks: Vec<String>,
}

struct MemoryAudio {
    uri: String,
    format: u32,
    bytes: u64,
    audio: Arc<GrowingAudio>,
}

#[derive(Clone)]
pub struct SpClient {
    api: ApiClient,
}

const MEMORY_CACHE_ENTRIES: usize = 3;
const MEMORY_CACHE_MAX_BYTES: u64 = 12 * 1024 * 1024;

// These caches are process-wide so the playback engine and background
// prefetch/autoplay workers share learned format hints, Client-Tokens,
// rate-limit cooldowns and pre-fetched audio even though each worker owns its
// own reqwest pool and tokio runtime.
fn shared_client_token() -> &'static Mutex<Option<(String, Instant)>> {
    static CACHE: OnceLock<Mutex<Option<(String, Instant)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn shared_format_access() -> &'static Mutex<FormatAccess> {
    static CACHE: OnceLock<Mutex<FormatAccess>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(FormatAccess::default()))
}

/// Forgets which formats the account may play. Needed when the account changes.
pub fn reset_format_access() {
    if let Ok(mut access) = shared_format_access().lock() {
        *access = FormatAccess::default();
    }
}

fn shared_license_cooldown() -> &'static Mutex<Option<Instant>> {
    static CACHE: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn shared_memory_cache() -> &'static Mutex<VecDeque<MemoryAudio>> {
    static CACHE: OnceLock<Mutex<VecDeque<MemoryAudio>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// How long a format the account was refused is tried last. Short enough to
/// notice a new subscription without a restart.
const REFUSAL_TTL: Duration = Duration::from_secs(60 * 60);

/// Which audio formats Spotify licenses to the signed-in account.
///
/// Free accounts get 403 for the better ones. Asking for those first on every
/// track wastes round trips, but the format of the last track says nothing
/// about the next one, so only refusals are remembered.
#[derive(Default)]
struct FormatAccess {
    granted: HashSet<u32>,
    refused: HashMap<u32, Instant>,
}

impl FormatAccess {
    /// Best format first, refused formats at the end.
    fn order(&self, quality: AudioQuality, files: Vec<AudioFileEntry>) -> Vec<AudioFileEntry> {
        let mut files: Vec<_> = files
            .into_iter()
            .filter(|f| quality.rank(f.format).is_some())
            .collect();
        files.sort_by_key(|f| (self.is_refused(f.format), quality.rank(f.format)));
        files
    }

    fn is_refused(&self, format: u32) -> bool {
        self.refused
            .get(&format)
            .is_some_and(|at| at.elapsed() < REFUSAL_TTL)
    }

    /// Records one track's outcome. A track that is refused in every format is
    /// itself restricted and must not count against the formats, so this is
    /// only called once one of them was granted.
    fn learn(&mut self, granted: u32, refused: &[u32]) {
        for &format in refused {
            self.granted.remove(&format);
            self.refused.insert(format, Instant::now());
        }
        self.granted.insert(granted);
        self.refused.remove(&granted);
    }
}

/// Encrypted bytes on their way from the download to the decryption thread.
enum Chunk {
    Data(Vec<u8>),
    End,
}

type Chunks = tokio::sync::mpsc::UnboundedReceiver<Chunk>;

/// Ends the readers of a download that is dropped halfway.
struct FailOnDrop(Arc<GrowingAudio>);

impl Drop for FailOnDrop {
    fn drop(&mut self) {
        self.0.fail("download cancelled");
    }
}

fn engine_error(e: impl std::fmt::Display) -> SpotifyError {
    SpotifyError::Io(std::io::Error::other(e.to_string()))
}

/// Decrypts a download as it arrives.
fn decrypt_into(
    mut engine: PlayPlayEngine,
    license: &[u8],
    mut chunks: Chunks,
    audio: &GrowingAudio,
) -> Result<(), SpotifyError> {
    let key = engine.derive(license).map_err(engine_error)?;
    engine.init_cipher(&key).map_err(engine_error)?;
    let mut waiting: Vec<u8> = Vec::new();
    let mut offset = 0u64;
    let mut ended = false;
    while !ended {
        // Take everything that has arrived in one go.
        let mut next = chunks.blocking_recv();
        loop {
            match next {
                Some(Chunk::Data(data)) => waiting.extend_from_slice(&data),
                Some(Chunk::End) => {
                    ended = true;
                    break;
                }
                None => return Err(engine_error("download stopped early")),
            }
            next = match chunks.try_recv() {
                Ok(chunk) => Some(chunk),
                Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                Err(_) => None,
            };
        }
        // The cipher is slow to resume exactly on a 16-byte block, so stop in
        // the middle of one until the last bytes are here.
        let ready = if ended {
            waiting.len()
        } else {
            let end = offset + waiting.len() as u64;
            let stop = end.saturating_sub(8) / 16 * 16 + 8;
            stop.saturating_sub(offset).min(waiting.len() as u64) as usize
        };
        if ready == 0 {
            continue;
        }
        let rest = waiting.split_off(ready);
        engine.decrypt(offset, &mut waiting).map_err(engine_error)?;
        if offset == 0 && !(waiting.starts_with(b"OggS") || waiting.starts_with(b"fLaC")) {
            return Err(engine_error("decrypted data is not audio"));
        }
        audio.push(&waiting)?;
        offset += ready as u64;
        waiting = rest;
    }
    if offset == 0 {
        return Err(engine_error("empty audio file"));
    }
    Ok(())
}

impl SpClient {
    pub fn new(api: ApiClient) -> Self {
        Self { api }
    }

    fn license_cooldown_remaining(&self) -> Option<Duration> {
        let guard = shared_license_cooldown().lock().ok()?;
        let until = (*guard)?;
        let now = Instant::now();
        (until > now).then(|| until - now)
    }

    fn license_rate_limited(&self) -> SpotifyError {
        if let Ok(mut guard) = shared_license_cooldown().lock() {
            *guard = Some(Instant::now() + Duration::from_secs(60));
        }
        SpotifyError::Status {
            status: 429,
            body: "PlayPlay license endpoint rate-limited this session; try again in a minute".into(),
        }
    }

    fn memory_get(&self, uri: &str) -> Option<(u32, Arc<GrowingAudio>)> {
        let mut guard = shared_memory_cache().lock().ok()?;
        let pos = guard.iter().position(|m| m.uri == uri)?;
        let item = guard.remove(pos)?;
        let out = (item.format, item.audio.clone());
        guard.push_back(item);
        Some(out)
    }

    fn memory_put(&self, uri: &str, format: u32, audio: &Arc<GrowingAudio>) {
        let bytes = audio.len();
        if !(64..=MEMORY_CACHE_MAX_BYTES).contains(&bytes) {
            return;
        }
        let Ok(mut guard) = shared_memory_cache().lock() else {
            return;
        };
        guard.retain(|m| m.uri != uri);
        guard.push_back(MemoryAudio {
            uri: uri.to_string(),
            format,
            bytes,
            audio: audio.clone(),
        });
        while guard.len() > MEMORY_CACHE_ENTRIES
            || guard.iter().map(|m| m.bytes).sum::<u64>() > MEMORY_CACHE_MAX_BYTES
        {
            guard.pop_front();
        }
    }

    /// `[verified]` GET /playlist/v2/playlist/{id}?format=json
    pub async fn playlist_v2_json(&self, playlist_id: &str) -> Result<Value, SpotifyError> {
        let id = playlist_id
            .strip_prefix("spotify:playlist:")
            .unwrap_or(playlist_id);
        let url = format!("{SPCLIENT_BASE}{PATH_PLAYLIST_V2}{id}?format=json");
        self.api.get_json(&url).await
    }

    /// `[verified]` GET /playlist/v2/user/{username}/rootlist?format=json
    pub async fn rootlist_v2_json(&self, username: &str) -> Result<Value, SpotifyError> {
        let encoded = encode_segment(username);
        let url = format!("{SPCLIENT_BASE}{PATH_ROOTLIST_V2}{encoded}/rootlist?format=json");
        self.api.get_json(&url).await
    }

    /// `[verified]` POST /playlist/v2/user/{username}/rootlist/changes
    pub async fn rootlist_changes_json(
        &self,
        username: &str,
        body: &Value,
    ) -> Result<Value, SpotifyError> {
        let encoded = encode_segment(username);
        let url =
            format!("{SPCLIENT_BASE}{PATH_ROOTLIST_V2}{encoded}{PATH_ROOTLIST_CHANGES}");
        self.api.post_json(&url, body).await
    }

    /// `[verified]` POST /playlist/v2/playlist -> `{uri, revision}`.
    pub async fn create_playlist_json(&self, body: &Value) -> Result<Value, SpotifyError> {
        let url = format!("{SPCLIENT_BASE}{PATH_PLAYLIST_CREATE}");
        self.api.post_json(&url, body).await
    }

    /// `[verified]` POST /playlist/v2/playlist/{id}/changes.
    pub async fn playlist_changes_json(
        &self,
        playlist_uri: &str,
        body: &Value,
    ) -> Result<Value, SpotifyError> {
        let id = playlist_uri
            .strip_prefix("spotify:playlist:")
            .unwrap_or(playlist_uri);
        let url = format!("{SPCLIENT_BASE}{PATH_PLAYLIST_V2}{}{PATH_PLAYLIST_CHANGES}", encode_segment(id));
        self.api.post_json(&url, body).await
    }

    /// `[verified]` POST /context-resolve/v1/autoplay with protobuf
    /// `AutoplayContextRequest{context_uri=1, recent_track_uri=2}` -> JSON.
    pub async fn autoplay_context(
        &self,
        context_uri: &str,
        recent_track_uri: &str,
    ) -> Result<AutoplayContext, SpotifyError> {
        let mut body = Vec::new();
        field_string(&mut body, 1, context_uri);
        field_string(&mut body, 2, recent_track_uri);
        let url = format!("{SPCLIENT_BASE}{PATH_CONTEXT_RESOLVE_AUTOPLAY}");
        let raw = self
            .api
            .post_bytes_with_headers(
                &url,
                body,
                &[
                    ("Content-Type", "application/x-protobuf"),
                    ("Accept", "application/json"),
                    ("App-Platform", "Win32"),
                ],
            )
            .await?;
        parse_autoplay_context(&raw)
    }

    /// `[verified]` GET /identity/v3/user/username/{username} -> protobuf bytes.
    pub async fn user_profile_proto(&self, username: &str) -> Result<Vec<u8>, SpotifyError> {
        let url = format!("{SPCLIENT_BASE}{PATH_IDENTITY_USER_USERNAME}{username}");
        self.api
            .get_bytes(&url, "application/protobuf")
            .await
    }

    /// `[verified]` GET /user-profile-view/v3/profile/{username}?playlist_limit=...
    /// -> protobuf profile (name, avatar, counts, follow state, playlists).
    pub async fn profile_view_proto(
        &self,
        username: &str,
        playlists: u32,
        artists: u32,
        episodes: u32,
    ) -> Result<Vec<u8>, SpotifyError> {
        let url = format!(
            "{SPCLIENT_BASE}{PATH_USER_PROFILE_V3}{}?playlist_limit={playlists}&artist_limit={artists}&episode_limit={episodes}",
            encode_segment(username)
        );
        self.api
            .get_bytes(&url, "application/x-protobuf")
            .await
    }

    /// `[verified]` GET /user-profile-view/v3/profile/{username}/followers -> protobuf people list.
    pub async fn profile_followers_proto(&self, username: &str) -> Result<Vec<u8>, SpotifyError> {
        let url = format!(
            "{SPCLIENT_BASE}{PATH_USER_PROFILE_V3}{}/followers",
            encode_segment(username)
        );
        self.api
            .get_bytes(&url, "application/x-protobuf")
            .await
    }

    /// `[verified]` GET /user-profile-view/v3/profile/{username}/following -> protobuf list (artists/users).
    pub async fn profile_following_proto(&self, username: &str) -> Result<Vec<u8>, SpotifyError> {
        let url = format!(
            "{SPCLIENT_BASE}{PATH_USER_PROFILE_V3}{}/following",
            encode_segment(username)
        );
        self.api
            .get_bytes(&url, "application/x-protobuf")
            .await
    }

    /// xpui playback helper: resolve audio file CDN URLs (legacy path).
    pub async fn storage_resolve_audio(
        &self,
        file_id_hex: &str,
        interactive: bool,
    ) -> Result<Value, SpotifyError> {
        let path = if interactive {
            format!("{PATH_STORAGE_RESOLVE_AUDIO}interactive/{file_id_hex}")
        } else {
            format!("{PATH_STORAGE_RESOLVE_AUDIO}{file_id_hex}")
        };
        let url = format!(
            "{SPCLIENT_BASE}{path}?version=10000000&product=9&platform=39&alt=json"
        );
        self.api.get_json(&url).await
    }

    /// `[verified]` GET storage-resolve for a concrete audio format and file id.
    pub async fn storage_resolve_audio_format(
        &self,
        format: u32,
        file_id_hex: &str,
    ) -> Result<Value, SpotifyError> {
        let url = format!(
            "{SPCLIENT_BASE}{PATH_STORAGE_RESOLVE_AUDIO}interactive/{format}/{file_id_hex}?version=10000000&product=9&platform=39&alt=json"
        );
        self.api.get_json(&url).await
    }

    /// Resolves an encrypted audio object and passes it on as it arrives.
    async fn download_audio(
        &self,
        file: &AudioFileEntry,
        out: tokio::sync::mpsc::UnboundedSender<Chunk>,
    ) -> Result<(), SpotifyError> {
        let js = self
            .storage_resolve_audio_format(file.format, &file.file_id)
            .await?;
        let urls: Vec<&str> = js
            .get("cdnurl")
            .and_then(|v| v.as_array())
            .ok_or_else(|| SpotifyError::Status {
                status: 200,
                body: "storage-resolve response has no cdnurl array".into(),
            })?
            .iter()
            .filter_map(|u| u.as_str())
            .collect();
        self.download_from(&urls, out).await
    }

    /// Tries every address, then a few of them again, always continuing where
    /// the last attempt broke off.
    async fn download_from(
        &self,
        urls: &[&str],
        out: tokio::sync::mpsc::UnboundedSender<Chunk>,
    ) -> Result<(), SpotifyError> {
        const RETRIES: usize = 3;
        let mut offset = 0u64;
        let mut last = None;
        for (i, url) in urls.iter().cycle().take(urls.len() + RETRIES).enumerate() {
            if i >= urls.len() {
                tokio::time::sleep(Duration::from_millis(300)).await;
            }
            let mut resp = match self.api.open_public(url, offset).await {
                Ok(resp) => resp,
                Err(e) => {
                    last = Some(e);
                    continue;
                }
            };
            loop {
                match resp.chunk().await {
                    Ok(Some(data)) => {
                        offset += data.len() as u64;
                        if out.send(Chunk::Data(data.to_vec())).is_err() {
                            // The reason is reported by the decryption side.
                            return Ok(());
                        }
                    }
                    Ok(None) => {
                        let _ = out.send(Chunk::End);
                        return Ok(());
                    }
                    Err(e) => {
                        last = Some(e.into());
                        break;
                    }
                }
            }
        }
        Err(last.unwrap_or_else(|| SpotifyError::Status {
            status: 404,
            body: "no CDN URL worked".into(),
        }))
    }

    /// Request a spclient Client-Token from clienttoken.spotify.com.
    pub async fn fetch_client_token(&self) -> Result<String, SpotifyError> {
        let device_id = crate::user_data::stable_device_id();

        let mut win = Vec::new();
        field_varint(&mut win, 1, 10);
        field_varint(&mut win, 3, 22631);
        field_varint(&mut win, 4, 2);
        field_varint(&mut win, 6, 9);
        field_varint(&mut win, 7, 34404);
        field_varint(&mut win, 8, 34404);
        field_varint(&mut win, 10, 1);

        let mut inner = Vec::new();
        field_bytes(&mut inner, 4, &win);
        let mut conn = Vec::new();
        field_bytes(&mut conn, 1, &inner);
        field_string(&mut conn, 2, &device_id);

        let mut client_data = Vec::new();
        field_string(&mut client_data, 1, DESKTOP_VERSION);
        field_string(&mut client_data, 2, CLIENT_ID);
        field_bytes(&mut client_data, 3, &conn);

        let mut req = Vec::new();
        field_varint(&mut req, 1, 1);
        field_bytes(&mut req, 2, &client_data);

        let url = "https://clienttoken.spotify.com/v1/clienttoken";
        let resp = self
            .api
            .post_bytes_with_headers(
                url,
                req,
                &[
                    ("Content-Type", "application/x-protobuf"),
                    ("Accept", "application/x-protobuf"),
                ],
            )
            .await?;
        let outer = parse_fields(&resp)?;
        let granted = first_bytes(&outer, 2).ok_or_else(|| SpotifyError::Status {
            status: 200,
            body: "clienttoken: no granted field".into(),
        })?;
        let fields = parse_fields(granted)?;
        let token = first_bytes(&fields, 1)
            .ok_or_else(|| SpotifyError::Status {
                status: 200,
                body: "clienttoken: no token field".into(),
            })
            .and_then(|b| {
                String::from_utf8(b.to_vec()).map_err(|_| SpotifyError::Status {
                    status: 200,
                    body: "clienttoken: token not utf8".into(),
                })
            })?;
        if token.is_empty() {
            return Err(SpotifyError::Status {
                status: 200,
                body: "clienttoken: empty token".into(),
            });
        }
        Ok(token)
    }

    /// Cached Client-Token lookup (valid for hours; refreshed on 401).
    pub async fn client_token_cached(&self) -> Result<String, SpotifyError> {
        if let Ok(guard) = shared_client_token().lock() {
            if let Some((token, at)) = guard.as_ref() {
                if at.elapsed() < Duration::from_secs(6 * 3600) {
                    return Ok(token.clone());
                }
            }
        }
        let token = self.fetch_client_token().await?;
        if let Ok(mut guard) = shared_client_token().lock() {
            *guard = Some((token.clone(), Instant::now()));
        }
        Ok(token)
    }

    fn invalidate_client_token(&self) {
        if let Ok(mut guard) = shared_client_token().lock() {
            *guard = None;
        }
    }

    /// Fetch extended-metadata audio file entries (Ogg/FLAC/AAC formats).
    pub async fn audio_files_for_track(
        &self,
        track_uri: &str,
    ) -> Result<Vec<AudioFileEntry>, SpotifyError> {
        // Track = extension kind 5 (verified against live backend).
        let mut ent = Vec::new();
        field_string(&mut ent, 1, track_uri);
        let mut kind = Vec::new();
        field_varint(&mut kind, 1, 5);
        field_bytes(&mut ent, 2, &kind);
        let mut body = Vec::new();
        field_bytes(&mut body, 2, &ent);

        let url = format!("{SPCLIENT_BASE}{PATH_EXTENDED_METADATA_V0}");
        let raw = self
            .api
            .post_bytes_with_headers(
                url.as_str(),
                body,
                &[
                    ("Content-Type", "application/protobuf"),
                    ("Accept", "application/protobuf"),
                    ("App-Platform", "Win32"),
                ],
            )
            .await?;

        fn path_error(msg: &'static str) -> SpotifyError {
            SpotifyError::Status {
                status: 200,
                body: msg.into(),
            }
        }

        let outer = parse_fields(&raw)?;
        let ext_meta = first_bytes(&outer, 2).ok_or_else(|| path_error("xmeta: no outer field2"))?;
        let meta_fields = parse_fields(ext_meta)?;
        let ext_entry =
            first_bytes(&meta_fields, 3).ok_or_else(|| path_error("xmeta: no extension field3"))?;
        let ext_entry_fields = parse_fields(ext_entry)?;
        let ext = first_bytes(&ext_entry_fields, 3)
            .ok_or_else(|| path_error("xmeta: no extension payload"))?;
        let ext_fields = parse_fields(ext)?;
        let typed = first_bytes(&ext_fields, 2).ok_or_else(|| path_error("xmeta: no value field2"))?;
        let value_fields = parse_fields(typed)?;

        let mut out = Vec::new();
        for field in value_fields {
            if field.num != 1 || field.wire != 2 {
                continue;
            }
            let entry_fields = parse_fields(field.bytes)?;
            let audio_file = match first_bytes(&entry_fields, 1) {
                Some(b) => b,
                None => continue,
            };
            let af = parse_fields(audio_file)?;
            let file_id_bytes = match first_bytes(&af, 1) {
                Some(b) => b,
                None => continue,
            };
            let file_id: String = file_id_bytes.iter().map(|b| format!("{b:02x}")).collect();
            let format = first_varint(&af, 2).unwrap_or(0) as u32;
            let size_hint = first_varint(&entry_fields, 4).unwrap_or(0);
            out.push(AudioFileEntry {
                file_id,
                format,
                size_hint,
            });
        }
        if out.is_empty() {
            return Err(path_error("xmeta: no audio files found"));
        }
        Ok(out)
    }

    /// `[verified]` POST /playplay/v1/key/{file_id} -> 24-byte raw response.
    pub async fn playplay_license(
        &self,
        file_id_hex: &str,
        client_token: &str,
    ) -> Result<Vec<u8>, SpotifyError> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let mut body = Vec::new();
        field_varint(&mut body, 1, PLAYPLAY_VERSION as u64);
        field_bytes(&mut body, 2, &PLAYPLAY_TOKEN);
        field_varint(&mut body, 4, 1); // INTERACTIVE (accepted for free accounts)
        field_varint(&mut body, 5, 1); // AUDIO_TRACK
        field_varint(&mut body, 6, now);
        let url = format!("{SPCLIENT_BASE}/playplay/v1/key/{file_id_hex}");
        let raw = self
            .api
            .post_bytes_with_headers(
                url.as_str(),
                body,
                &[
                    ("Client-Token", client_token),
                    ("App-Platform", "Linux"),
                    ("Spotify-App-Version", PLAYPLAY_APP_VERSION),
                    ("User-Agent", PLAYPLAY_USER_AGENT),
                    ("Content-Type", "application/x-www-form-urlencoded"),
                    ("Origin", SPCLIENT_BASE),
                ],
            )
            .await?;
        if raw.len() != 24 {
            return Err(SpotifyError::Status {
                status: 200,
                body: format!("playplay: expected 24 bytes, got {}", raw.len()),
            });
        }
        Ok(raw)
    }

    /// Fetches what the first track of a session would otherwise wait for.
    pub async fn warm_up(&self) {
        let _ = self.client_token_cached().await;
    }

    /// Full audio pipeline for one track: extended metadata and client token ->
    /// PlayPlay license (best format first, lower ones as fallback) -> CDN ->
    /// decrypt.
    ///
    /// `ready` gets the audio as soon as its format is settled, so it can be
    /// played while the rest arrives. The call returns once everything has been
    /// downloaded and stored in `cache`.
    pub async fn stream_audio(
        &self,
        track_uri: &str,
        cache: Option<&AudioCache>,
        ready: impl FnOnce(u32, Arc<GrowingAudio>),
    ) -> Result<(u32, Arc<GrowingAudio>), SpotifyError> {
        if let Some((format, audio)) = self.memory_get(track_uri) {
            ready(format, audio.clone());
            return Ok((format, audio));
        }
        if let Some(remaining) = self.license_cooldown_remaining() {
            return Err(SpotifyError::Status {
                status: 429,
                body: format!(
                    "PlayPlay license rate-limited; retry in {}s",
                    remaining.as_secs().max(1)
                ),
            });
        }
        // Unpacking the decryption engine takes about as long as a request, so
        // it runs next to them.
        let engine = tokio::task::spawn_blocking(PlayPlayEngine::new);
        let (files, token) = tokio::join!(
            self.audio_files_for_track(track_uri),
            self.client_token_cached()
        );
        let files = files?;
        let mut token = token?;
        let candidates = shared_format_access()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .order(audio_quality(), files);
        if candidates.is_empty() {
            return Err(SpotifyError::Status {
                status: 200,
                body: "no supported audio format for the selected streaming quality".into(),
            });
        }
        let mut refused = Vec::new();
        let mut renewed = false;
        let mut next = 0;
        let (file, license, chunks, mut download, mut early) = loop {
            let file = &candidates[next];
            let known = shared_format_access()
                .lock()
                .is_ok_and(|a| a.granted.contains(&file.format));
            let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
            let mut download = Box::pin(self.download_audio(file, tx));
            let mut early = None;
            let license = {
                let request = self.playplay_license(&file.file_id, &token);
                tokio::pin!(request);
                loop {
                    tokio::select! {
                        res = &mut request => break res,
                        // Only a format the account can play is worth
                        // downloading before the license is here.
                        res = &mut download, if known && early.is_none() => early = Some(res),
                    }
                }
            };
            match license {
                Ok(license) => break (file, license, rx, download, early),
                Err(SpotifyError::Status { status: 429, .. }) => {
                    return Err(self.license_rate_limited())
                }
                // An expired Client-Token is refused for every format. Get a
                // fresh one and ask again once.
                Err(SpotifyError::Status { status: 401, .. }) if !renewed => {
                    renewed = true;
                    self.invalidate_client_token();
                    token = self.client_token_cached().await?;
                }
                // Not licensed for this account or track: try the next format.
                Err(e @ SpotifyError::Status { status: 403, .. }) => {
                    refused.push(file.format);
                    next += 1;
                    if next == candidates.len() {
                        return Err(e);
                    }
                }
                Err(e) => return Err(e),
            }
        };
        let format = file.format;
        if let Ok(mut access) = shared_format_access().lock() {
            access.learn(format, &refused);
        }
        let engine = engine.await.map_err(engine_error)?.map_err(engine_error)?;

        let entry = cache.and_then(|c| c.begin(track_uri, format).ok());
        let audio = match entry.as_ref().and_then(|e| e.file().ok()) {
            Some(file) => GrowingAudio::in_file(file),
            None => GrowingAudio::in_memory(),
        };
        let guard = FailOnDrop(audio.clone());
        ready(format, audio.clone());
        let sink = audio.clone();
        let decrypt =
            tokio::task::spawn_blocking(move || decrypt_into(engine, &license, chunks, &sink));
        let downloaded = match early.take() {
            Some(res) => res,
            None => download.as_mut().await,
        };
        // Closes the channel, which ends a decryption that waits for more.
        drop(download);
        let decrypted = decrypt.await.map_err(engine_error)?;
        if let Err(e) = downloaded.and(decrypted) {
            audio.fail(e.to_string());
            return Err(e);
        }
        audio.finish();
        drop(guard);
        if !entry.is_some_and(|e| e.commit().is_ok()) {
            self.memory_put(track_uri, format, &audio);
        }
        Ok((format, audio))
    }

    /// Downloads and decrypts a whole track.
    pub async fn fetch_decrypted_ogg(
        &self,
        track_uri: &str,
    ) -> Result<(u32, Vec<u8>), SpotifyError> {
        let (format, audio) = self.stream_audio(track_uri, None, |_, _| {}).await?;
        Ok((format, audio.to_vec()?))
    }

    /// Like [`Self::fetch_decrypted_ogg`], but looks in `cache` first.
    pub async fn fetch_decrypted_ogg_cached(
        &self,
        track_uri: &str,
        cache: Option<&AudioCache>,
    ) -> Result<(u32, Arc<Vec<u8>>), SpotifyError> {
        if let Some((format, data)) = cache.and_then(|c| c.get(track_uri)) {
            return Ok((format, Arc::new(data)));
        }
        let (format, audio) = self.stream_audio(track_uri, cache, |_, _| {}).await?;
        Ok((format, Arc::new(audio.to_vec()?)))
    }
}

/// Parses the JSON returned by `/context-resolve/v1/autoplay`.
pub fn parse_autoplay_context(raw: &[u8]) -> Result<AutoplayContext, SpotifyError> {
    let v: Value = serde_json::from_slice(raw)?;
    let uri = v
        .get("uri")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let title = v
        .pointer("/metadata/context_description")
        .and_then(Value::as_str)
        .or_else(|| {
            v.pointer("/metadata/context_long_description")
                .and_then(Value::as_str)
        })
        .unwrap_or("")
        .to_string();
    let mut tracks = Vec::new();
    if let Some(pages) = v.get("pages").and_then(Value::as_array) {
        for page in pages {
            let Some(items) = page.get("tracks").and_then(Value::as_array) else {
                continue;
            };
            for item in items {
                let Some(t) = item.get("uri").and_then(Value::as_str) else {
                    continue;
                };
                if t.starts_with("spotify:track:") && !tracks.iter().any(|u| u == t) {
                    tracks.push(t.to_string());
                }
            }
        }
    }
    if tracks.is_empty() {
        return Err(SpotifyError::Status {
            status: 200,
            body: "autoplay context returned no tracks".into(),
        });
    }
    Ok(AutoplayContext { uri, title, tracks })
}

fn encode_segment(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_autoplay_context_tracks_in_order() {
        let raw = br#"{
            "uri": "spotify:playlist:pl?prev_uris=t0&autoplay=true",
            "metadata": {"context_description": "Autoplay Mix"},
            "pages": [
                {"tracks": [
                    {"uri": "spotify:track:t1"},
                    {"uri": "spotify:episode:e1"},
                    {"uri": "spotify:track:t2"},
                    {"uri": "spotify:track:t1"}
                ]},
                {"tracks": [{"uri": "spotify:track:t3"}]}
            ]
        }"#;
        let ctx = parse_autoplay_context(raw).expect("autoplay");
        assert_eq!(ctx.uri, "spotify:playlist:pl?prev_uris=t0&autoplay=true");
        assert_eq!(ctx.title, "Autoplay Mix");
        assert_eq!(
            ctx.tracks,
            vec!["spotify:track:t1", "spotify:track:t2", "spotify:track:t3"]
        );
    }

    #[test]
    fn rejects_empty_autoplay_context() {
        let raw = br#"{"uri": "spotify:station:track:x", "pages": [{"tracks": []}]}"#;
        assert!(parse_autoplay_context(raw).is_err());
    }

    #[test]
    fn quality_format_ranks() {
        assert_eq!(AudioQuality::Auto.rank(22), Some(0));
        assert_eq!(AudioQuality::Auto.rank(0), Some(4));
        assert_eq!(AudioQuality::Lossless.rank(16), Some(1));
        assert_eq!(AudioQuality::Lossless.rank(2), Some(2));
        assert_eq!(AudioQuality::Lossless.rank(0), Some(4));
        assert_eq!(AudioQuality::High.rank(2), Some(0));
        assert_eq!(AudioQuality::High.rank(16), None);
        assert_eq!(AudioQuality::Normal.rank(0), Some(1));
        assert_eq!(AudioQuality::Low.rank(0), Some(0));
        assert_eq!(AudioQuality::Low.rank(1), None);
        assert_eq!(AudioQuality::from_index(2), AudioQuality::High);
        assert_eq!(AudioQuality::High.cache_tag(), "high");
    }

    fn files(formats: &[u32]) -> Vec<AudioFileEntry> {
        formats
            .iter()
            .map(|&format| AudioFileEntry {
                file_id: format.to_string(),
                format,
                size_hint: 0,
            })
            .collect()
    }

    fn order(access: &FormatAccess, quality: AudioQuality, formats: &[u32]) -> Vec<u32> {
        access
            .order(quality, files(formats))
            .iter()
            .map(|f| f.format)
            .collect()
    }

    #[test]
    fn a_low_quality_track_does_not_lower_the_next_one() {
        let mut access = FormatAccess::default();
        // Only offered as 320 kbps, so nothing better was refused.
        access.learn(2, &[]);
        assert_eq!(
            order(&access, AudioQuality::Auto, &[0, 1, 2, 16, 22]),
            [22, 16, 2, 1, 0]
        );
    }

    #[test]
    fn refused_formats_go_last_until_they_expire() {
        let mut access = FormatAccess::default();
        access.learn(1, &[22, 16, 2]);
        let offered = [0, 1, 2, 16, 22];
        assert_eq!(order(&access, AudioQuality::Auto, &offered), [1, 0, 22, 16, 2]);
        assert_eq!(order(&access, AudioQuality::High, &offered), [1, 0, 2]);
        assert!(access.granted.contains(&1) && !access.granted.contains(&2));

        if let Some(old) = Instant::now().checked_sub(REFUSAL_TTL) {
            access.refused.insert(2, old);
            assert_eq!(order(&access, AudioQuality::High, &offered), [2, 1, 0]);
        }
        // Granted after all, for example after an upgrade.
        access.learn(22, &[]);
        assert_eq!(order(&access, AudioQuality::Auto, &offered)[0], 22);
    }

    const LICENSE: [u8; 24] = [
        0x0a, 0x10, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 0x12, 4, 1, 0, 0, 0,
    ];

    /// The cipher is its own inverse.
    fn encrypt(plain: &[u8]) -> Vec<u8> {
        let mut engine = PlayPlayEngine::new().unwrap();
        let key = engine.derive(&LICENSE).unwrap();
        engine.init_cipher(&key).unwrap();
        let mut data = plain.to_vec();
        engine.decrypt(0, &mut data).unwrap();
        data
    }

    fn run_decrypt(enc: &[u8], sizes: &[usize], end: bool) -> (Result<(), SpotifyError>, Vec<u8>) {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let enc = enc.to_vec();
        let sizes = sizes.to_vec();
        std::thread::spawn(move || {
            let mut rest = &enc[..];
            for n in sizes.iter().cycle() {
                if rest.is_empty() {
                    break;
                }
                let (part, tail) = rest.split_at((*n).min(rest.len()));
                rest = tail;
                let _ = tx.send(Chunk::Data(part.to_vec()));
                std::thread::yield_now();
            }
            if end {
                let _ = tx.send(Chunk::End);
            }
        });
        let audio = GrowingAudio::in_memory();
        let res = decrypt_into(PlayPlayEngine::new().unwrap(), &LICENSE, rx, &audio);
        (res, audio.to_vec().unwrap())
    }

    #[test]
    fn decrypts_a_download_in_any_chunk_size() {
        let mut plain = b"OggS".to_vec();
        plain.extend((0..700_003u32).map(|i| (i * 13 + i / 251) as u8));
        let enc = encrypt(&plain);
        assert!(enc != plain);
        for sizes in [&[16384][..], &[1, 7, 16, 5000], &[1_000_000]] {
            let (res, got) = run_decrypt(&enc, sizes, true);
            res.unwrap();
            assert!(got == plain, "chunks {sizes:?}");
        }
        // A cut-off download must not pass as a complete one.
        let (res, got) = run_decrypt(&enc[..300_000], &[16384], false);
        assert!(res.is_err() && plain.starts_with(&got));
        // Neither must bytes that were decrypted with the wrong key.
        assert!(run_decrypt(&plain, &[16384], true).0.is_err());
    }

    /// Serves `body` over HTTP, closing the connection after `cut` bytes on the
    /// first request. Returns the address and the `Range` headers it saw.
    fn flaky_server(body: Vec<u8>, cut: usize) -> (String, Arc<Mutex<Vec<String>>>) {
        use std::io::{BufRead, BufReader, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/audio", server.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let ranges = seen.clone();
        std::thread::spawn(move || {
            for (i, stream) in server.incoming().flatten().enumerate() {
                let mut from = 0;
                for line in BufReader::new(&stream).lines().map_while(Result::ok) {
                    if line.is_empty() {
                        break;
                    }
                    if let Some(range) = line.to_ascii_lowercase().strip_prefix("range: bytes=") {
                        from = range.trim_end_matches('-').parse().unwrap();
                        ranges.lock().unwrap().push(range.to_string());
                    }
                }
                let data = &body[from..];
                let send = if i == 0 { &data[..cut] } else { data };
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    data.len()
                );
                let _ = (&stream).write_all(head.as_bytes());
                let _ = (&stream).write_all(send);
            }
        });
        (url, seen)
    }

    #[test]
    fn an_interrupted_download_continues_where_it_stopped() {
        let body: Vec<u8> = (0..300_000u32).map(|i| (i * 3) as u8).collect();
        let (url, seen) = flaky_server(body.clone(), 120_000);
        let sp = SpClient::new(ApiClient::new("test"));
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(sp.download_from(&[&url], tx)).unwrap();
        let mut got = Vec::new();
        loop {
            match rx.try_recv().unwrap() {
                Chunk::Data(data) => got.extend(data),
                Chunk::End => break,
            }
        }
        assert!(got == body);
        assert_eq!(*seen.lock().unwrap(), ["0-", "120000-"]);
    }
}
