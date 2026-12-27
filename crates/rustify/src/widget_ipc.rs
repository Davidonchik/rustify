//! Local NDJSON-over-loopback-TCP (v1) IPC bridge for WidgetRustify.
//!
//! Binds strictly to IPv4 loopback (`127.0.0.1:<port>`), sleeps in `accept()`
//! at 0% CPU when no widget is connected, enforces a line-1 `Hello` handshake
//! to reject browser HTTP smuggling, and offloads cover art thumbnailing to a
//! dedicated background thread.

use base64::Engine as _;
use rustify_core::catalog::{
    ImageSet, LibraryItem, LibraryKind, COLLECTION_TRACKS_URI, LIKED_SONGS_URI,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Cursor, Read, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

pub const PROTOCOL_VERSION: u8 = 1;
pub const DEFAULT_IPC_PORT: u16 = 49178;
pub const HANDSHAKE_MAX_BYTES: usize = 4 * 1024;
pub const MAX_LINE_BYTES: usize = 512 * 1024;
pub const DEFAULT_ACCENT_RGB: u32 = 0x5856D6;
pub const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(2);

const WRITE_TIMEOUT: Duration = Duration::from_secs(2);
const POSITION_DRIFT_TOLERANCE_MS: u64 = 600;
const COVER_MAX_EDGE: u32 = 256;

/// Resolves the local loopback bind address (`127.0.0.1:<port>`), honoring
/// `RUSTIFY_WIDGET_PORT` when set to a valid `u16`.
pub fn ipc_socket_addr() -> SocketAddr {
    let port = std::env::var("RUSTIFY_WIDGET_PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(DEFAULT_IPC_PORT);
    SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port))
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Buffering,
    #[default]
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaylistItemKind {
    Liked,
    Playlist,
    Folder,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetTrack {
    pub uri: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub accent_rgb: u32,
    pub duration_ms: u64,
    pub has_cover: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetPlaylistItem {
    pub uri: String,
    pub name: String,
    pub kind: PlaylistItemKind,
    pub subtitle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_uri: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetSnapshot {
    pub protocol_version: u8,
    pub connected_account: bool,
    pub status: PlaybackStatus,
    pub track: Option<WidgetTrack>,
    pub position_ms: u64,
    pub updated_at_ms: u64,
    pub volume: f32,
    pub is_liked: bool,
    pub playlists_loaded: bool,
    pub playlists: Vec<WidgetPlaylistItem>,
}

impl WidgetSnapshot {
    pub fn empty(now_ms: u64) -> Self {
        Self {
            protocol_version: PROTOCOL_VERSION,
            connected_account: false,
            status: PlaybackStatus::Stopped,
            track: None,
            position_ms: 0,
            updated_at_ms: now_ms,
            volume: 1.0,
            is_liked: false,
            playlists_loaded: false,
            playlists: Vec::new(),
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientActionKind {
    Hello,
    GetSnapshot,
    TogglePlay,
    Play,
    Pause,
    Next,
    Previous,
    Seek,
    SetVolume,
    SetLike,
    RequestPlaylists,
    AddToPlaylist,
    CreatePlaylistWithTrack,
    FocusRustify,
    Ping,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum ClientMessage {
    Hello {
        protocol_version: u8,
        client: String,
    },
    GetSnapshot,
    TogglePlay,
    Play,
    Pause,
    Next,
    Previous,
    Seek {
        position_ms: u64,
    },
    SetVolume {
        volume: f32,
    },
    SetLike {
        track_uri: String,
        liked: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
    },
    RequestPlaylists {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder_uri: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
    },
    AddToPlaylist {
        playlist_uri: String,
        track_uri: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
    },
    CreatePlaylistWithTrack {
        name: String,
        track_uri: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
    },
    FocusRustify,
    Ping {
        timestamp_ms: u64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum ServerMessage {
    Snapshot {
        snapshot: WidgetSnapshot,
    },
    CoverArt {
        track_uri: String,
        encoded_base64: String,
    },
    FolderPlaylists {
        folder_uri: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        items: Vec<WidgetPlaylistItem>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    ActionResult {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        request_id: Option<String>,
        action: ClientActionKind,
        ok: bool,
        message: String,
    },
    Pong {
        timestamp_ms: u64,
    },
}

pub fn interpolate_position_ms(snapshot: &WidgetSnapshot, now_ms: u64) -> u64 {
    let Some(track) = &snapshot.track else {
        return 0;
    };
    let duration = track.duration_ms;
    let base = snapshot.position_ms;
    let projected = if snapshot.status == PlaybackStatus::Playing {
        base.saturating_add(now_ms.saturating_sub(snapshot.updated_at_ms))
    } else {
        base
    };
    if duration > 0 {
        projected.min(duration)
    } else {
        projected
    }
}

pub fn snapshot_has_meaningful_change(prev: &WidgetSnapshot, next: &WidgetSnapshot) -> bool {
    if prev.protocol_version != next.protocol_version
        || prev.connected_account != next.connected_account
        || prev.status != next.status
        || prev.track != next.track
        || (prev.volume - next.volume).abs() > 0.001
        || prev.is_liked != next.is_liked
        || prev.playlists_loaded != next.playlists_loaded
        || prev.playlists != next.playlists
    {
        return true;
    }
    if next.status == PlaybackStatus::Playing {
        let projected = interpolate_position_ms(prev, next.updated_at_ms);
        projected.abs_diff(next.position_ms) > POSITION_DRIFT_TOLERANCE_MS
    } else {
        prev.position_ms != next.position_ms
    }
}

/// Rejects HTTP request lines to prevent cross-origin browser fetch/POST smuggling.
pub fn looks_like_http_request(line: &str) -> bool {
    let trimmed = line.trim_start();
    const VERBS: [&str; 8] = [
        "GET ", "POST ", "PUT ", "DELETE ", "HEAD ", "OPTIONS ", "CONNECT ", "PATCH ",
    ];
    VERBS.iter().any(|verb| {
        trimmed
            .get(..verb.len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(verb))
    })
}

fn encode_line<T: Serialize>(msg: &T) -> Result<String, serde_json::Error> {
    let mut json = serde_json::to_string(msg)?;
    json.push('\n');
    Ok(json)
}

fn decode_client_line(line: &str) -> Result<ClientMessage, &'static str> {
    if line.len() > MAX_LINE_BYTES {
        return Err("line exceeds maximum length");
    }
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Err("empty line");
    }
    if looks_like_http_request(trimmed) {
        return Err("http request rejected");
    }
    serde_json::from_str(trimmed).map_err(|_| "invalid client message json")
}

/// Reads a single `\n`-terminated UTF-8 line while capping allocations strictly
/// at `max_bytes` so an unterminated payload cannot exhaust memory.
fn read_bounded_line<R: BufRead>(reader: &mut R, max_bytes: usize) -> io::Result<Option<String>> {
    let mut buf = Vec::new();
    let limit = (max_bytes as u64).saturating_add(1);
    reader.take(limit).read_until(b'\n', &mut buf)?;
    if buf.is_empty() {
        return Ok(None);
    }
    if buf.len() > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "line exceeds maximum length",
        ));
    }
    String::from_utf8(buf)
        .map(Some)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid utf-8"))
}

/// Strips the signed-in account username from Liked Songs and folder URIs before
/// sending them over IPC.
pub fn redact_user_uri(uri: &str, user: &str) -> String {
    if uri == COLLECTION_TRACKS_URI
        || uri == LIKED_SONGS_URI
        || uri == "spotify:user:@:collection"
        || (uri.starts_with("spotify:user:") && uri.ends_with(":collection"))
    {
        return COLLECTION_TRACKS_URI.to_owned();
    }
    if !user.is_empty() {
        if let Some(rest) = uri.strip_prefix("spotify:user:") {
            if let Some((owner, folder_id)) = rest.split_once(":folder:") {
                if owner.eq_ignore_ascii_case(user) {
                    return format!("spotify:user:@:folder:{folder_id}");
                }
            }
        }
    }
    uri.to_owned()
}

/// Restores a redacted `@` folder URI back to the signed-in user's real URI for
/// internal `Jobs::library_folder` requests.
pub fn restore_user_uri(uri: &str, user: &str) -> String {
    if !user.is_empty() {
        if let Some(folder_id) = uri
            .strip_prefix("spotify:user:@:folder:")
            .or_else(|| uri.strip_prefix("spotify:folder:"))
        {
            return format!("spotify:user:{user}:folder:{folder_id}");
        }
    }
    uri.to_owned()
}

/// Converts a Rustify `LibraryItem` to a `WidgetPlaylistItem`, keeping only
/// `LikedSongs`, `Playlist`, and `Folder` entries and redacting account names.
pub fn library_item_to_widget(
    item: &LibraryItem,
    user: &str,
    parent_folder: Option<&str>,
) -> Option<WidgetPlaylistItem> {
    let kind = match item.kind {
        LibraryKind::LikedSongs => PlaylistItemKind::Liked,
        LibraryKind::Playlist => PlaylistItemKind::Playlist,
        LibraryKind::Folder => PlaylistItemKind::Folder,
        _ => return None,
    };
    let mut sanitized = item.clone();
    if !user.is_empty() && sanitized.subtitle.eq_ignore_ascii_case(user) {
        sanitized.subtitle = "You".to_owned();
    }
    let uri = if item.kind == LibraryKind::LikedSongs {
        COLLECTION_TRACKS_URI.to_owned()
    } else {
        redact_user_uri(&item.uri, user)
    };
    let name = crate::model::item_title(&item.uri, &item.name).to_owned();
    let subtitle = crate::library::item_line(&sanitized);
    let folder_uri = parent_folder.map(|f| redact_user_uri(f, user));
    Some(WidgetPlaylistItem {
        uri,
        name,
        kind,
        subtitle,
        folder_uri,
    })
}

/// Orders candidate artwork URLs so the cover worker prefers a crisp `>= 256px`
/// cached image first without decoding oversized originals unnecessarily.
fn candidate_cover_urls(art: &ImageSet) -> Vec<String> {
    let width_of = |w: Option<u32>, h: Option<u32>| w.or(h).unwrap_or(0);
    let mut large: Vec<(u32, String)> = Vec::new();
    let mut unknown: Vec<String> = Vec::new();
    let mut small: Vec<(u32, String)> = Vec::new();
    for s in &art.sources {
        if s.url.is_empty() {
            continue;
        }
        let w = width_of(s.width, s.height);
        if w >= COVER_MAX_EDGE {
            large.push((w, s.url.clone()));
        } else if w == 0 {
            unknown.push(s.url.clone());
        } else {
            small.push((w, s.url.clone()));
        }
    }
    large.sort_by_key(|(w, _)| *w);
    small.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out = Vec::with_capacity(art.sources.len() + 1);
    let mut push_unique = |url: String| {
        if !url.is_empty() && !out.contains(&url) {
            out.push(url);
        }
    };
    for (_, u) in large {
        push_unique(u);
    }
    for u in unknown {
        push_unique(u);
    }
    if let Some(best) = art.best_url() {
        push_unique(best);
    }
    for (_, u) in small {
        push_unique(u);
    }
    out
}

/// Validates and downscales cover bytes to `<= 256x256`, returning standard
/// Base64 ready for `ServerMessage::CoverArt`.
pub fn encode_cover_thumbnail(raw_bytes: &[u8]) -> Option<String> {
    let img = image::load_from_memory(raw_bytes).ok()?;
    if img.width() <= COVER_MAX_EDGE && img.height() <= COVER_MAX_EDGE {
        let encoded = base64::engine::general_purpose::STANDARD.encode(raw_bytes);
        if encoded.len() + 128 <= MAX_LINE_BYTES {
            return Some(encoded);
        }
    }
    let resized = img.resize(
        COVER_MAX_EDGE,
        COVER_MAX_EDGE,
        image::imageops::FilterType::Lanczos3,
    );
    let mut out = Vec::new();
    if resized.color().has_alpha() {
        resized
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .ok()?;
    } else {
        let rgb = resized.to_rgb8();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 86);
        enc.encode_image(&rgb).ok()?;
    }
    let encoded = base64::engine::general_purpose::STANDARD.encode(&out);
    (encoded.len() + 128 <= MAX_LINE_BYTES).then_some(encoded)
}

const CLIENT_OUTBOX_CAP: usize = 32;

struct ClientHandle {
    tx: mpsc::SyncSender<Arc<str>>,
    ctrl: TcpStream,
}

struct SharedState {
    snapshot: WidgetSnapshot,
    cover: Option<(String, String)>,
    clients: HashMap<u64, ClientHandle>,
}

impl SharedState {
    fn new() -> Self {
        Self {
            snapshot: WidgetSnapshot::empty(crate::session::now_ms()),
            cover: None,
            clients: HashMap::new(),
        }
    }
}

fn client_writer_loop(
    client_id: u64,
    mut stream: TcpStream,
    rx: mpsc::Receiver<Arc<str>>,
    shared: Arc<Mutex<SharedState>>,
    shutdown: Arc<AtomicBool>,
) {
    while let Ok(line) = rx.recv() {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        if stream.write_all(line.as_bytes()).is_err() || stream.flush().is_err() {
            break;
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
    let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
    guard.clients.remove(&client_id);
}

fn broadcast_line(shared: &Arc<Mutex<SharedState>>, line: Arc<str>) {
    let mut evicted = Vec::new();
    {
        let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
        let dead_ids: Vec<u64> = guard
            .clients
            .iter()
            .filter_map(|(&id, client)| match client.tx.try_send(Arc::clone(&line)) {
                Ok(()) => None,
                Err(mpsc::TrySendError::Full(_)) | Err(mpsc::TrySendError::Disconnected(_)) => {
                    Some(id)
                }
            })
            .collect();
        for id in dead_ids {
            if let Some(client) = guard.clients.remove(&id) {
                evicted.push(client);
            }
        }
    }
    for client in evicted {
        let _ = client.ctrl.shutdown(Shutdown::Both);
    }
}

fn send_line_to_client(shared: &Arc<Mutex<SharedState>>, client_id: u64, line: Arc<str>) -> bool {
    let (sent, evicted) = {
        let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
        match guard.clients.get(&client_id) {
            Some(client) => match client.tx.try_send(line) {
                Ok(()) => (true, None),
                Err(mpsc::TrySendError::Full(_)) | Err(mpsc::TrySendError::Disconnected(_)) => {
                    (false, guard.clients.remove(&client_id))
                }
            },
            None => (false, None),
        }
    };
    if let Some(client) = evicted {
        let _ = client.ctrl.shutdown(Shutdown::Both);
    }
    sent
}

fn send_message_to_client(shared: &Arc<Mutex<SharedState>>, client_id: u64, msg: &ServerMessage) {
    let Ok(line) = encode_line(msg) else {
        return;
    };
    let _ = send_line_to_client(shared, client_id, Arc::from(line));
}

fn handle_client(
    stream: TcpStream,
    client_id: u64,
    shared: Arc<Mutex<SharedState>>,
    cmd_tx: mpsc::Sender<(u64, ClientMessage)>,
    shutdown: Arc<AtomicBool>,
    handshake_timeout: Duration,
) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(handshake_timeout));
    let _ = stream.set_write_timeout(Some(WRITE_TIMEOUT));

    let Ok(write_stream) = stream.try_clone() else {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    };
    let Ok(ctrl_stream) = stream.try_clone() else {
        let _ = stream.shutdown(Shutdown::Both);
        return;
    };
    let mut reader = BufReader::new(stream);

    // Line 1 MUST be a valid protocol v1 Hello within the handshake timeout and byte cap.
    let first_line = match read_bounded_line(&mut reader, HANDSHAKE_MAX_BYTES) {
        Ok(Some(line)) => line,
        _ => {
            let _ = ctrl_stream.shutdown(Shutdown::Both);
            return;
        }
    };
    if looks_like_http_request(&first_line) {
        let _ = ctrl_stream.shutdown(Shutdown::Both);
        return;
    }
    let hello_ok = matches!(
        decode_client_line(&first_line),
        Ok(ClientMessage::Hello {
            protocol_version,
            ..
        }) if protocol_version == PROTOCOL_VERSION
    );
    if !hello_ok {
        let _ = ctrl_stream.shutdown(Shutdown::Both);
        return;
    }

    // Idle widgets stay connected at 0% CPU without keepalive polling.
    let _ = reader.get_ref().set_read_timeout(None);
    let (out_tx, out_rx) = mpsc::sync_channel::<Arc<str>>(CLIENT_OUTBOX_CAP);

    let registered = {
        let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
        if shutdown.load(Ordering::Acquire) {
            false
        } else {
            // Queue the initial state before exposing the handle so broadcasts cannot overtake it.
            let initial_snapshot = guard.snapshot.clone();
            let initial_cover = guard.cover.clone().filter(|(uri, _)| {
                initial_snapshot.track.as_ref().is_some_and(|t| t.uri == *uri)
            });
            let mut ok = true;
            if let Ok(line) = encode_line(&ServerMessage::Snapshot {
                snapshot: initial_snapshot,
            }) {
                ok = out_tx.try_send(Arc::from(line)).is_ok();
            }
            if ok {
                if let Some((track_uri, encoded_base64)) = initial_cover {
                    if let Ok(line) = encode_line(&ServerMessage::CoverArt {
                        track_uri,
                        encoded_base64,
                    }) {
                        ok = out_tx.try_send(Arc::from(line)).is_ok();
                    }
                }
            }
            if ok {
                guard.clients.insert(
                    client_id,
                    ClientHandle {
                        tx: out_tx,
                        ctrl: ctrl_stream,
                    },
                );
            }
            ok
        }
    };
    if !registered {
        let _ = write_stream.shutdown(Shutdown::Both);
        return;
    }

    let writer_shared = Arc::clone(&shared);
    let writer_shutdown = Arc::clone(&shutdown);
    let Ok(writer_thread) = std::thread::Builder::new()
        .name(format!("widget-ipc-write-{client_id}"))
        .spawn(move || {
            client_writer_loop(
                client_id,
                write_stream,
                out_rx,
                writer_shared,
                writer_shutdown,
            );
        })
    else {
        let removed = {
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            guard.clients.remove(&client_id)
        };
        if let Some(client) = removed {
            let _ = client.ctrl.shutdown(Shutdown::Both);
        }
        return;
    };

    while !shutdown.load(Ordering::Acquire) {
        let line = match read_bounded_line(&mut reader, MAX_LINE_BYTES) {
            Ok(Some(line)) => line,
            _ => break,
        };
        let msg = match decode_client_line(&line) {
            Ok(msg) => msg,
            Err(_) => break,
        };
        match msg {
            ClientMessage::Hello { .. } => break,
            ClientMessage::Ping { timestamp_ms } => {
                if let Ok(pong) = encode_line(&ServerMessage::Pong { timestamp_ms }) {
                    if !send_line_to_client(&shared, client_id, Arc::from(pong)) {
                        break;
                    }
                }
            }
            ClientMessage::GetSnapshot => {
                let (snap, cover) = {
                    let guard = shared.lock().unwrap_or_else(|e| e.into_inner());
                    let snap = guard.snapshot.clone();
                    let cover = guard.cover.clone().filter(|(uri, _)| {
                        snap.track.as_ref().is_some_and(|t| t.uri == *uri)
                    });
                    (snap, cover)
                };
                if let Ok(snap_line) = encode_line(&ServerMessage::Snapshot { snapshot: snap }) {
                    if !send_line_to_client(&shared, client_id, Arc::from(snap_line)) {
                        break;
                    }
                }
                if let Some((track_uri, encoded_base64)) = cover {
                    if let Ok(cover_line) = encode_line(&ServerMessage::CoverArt {
                        track_uri,
                        encoded_base64,
                    }) {
                        if !send_line_to_client(&shared, client_id, Arc::from(cover_line)) {
                            break;
                        }
                    }
                }
            }
            other => {
                if cmd_tx.send((client_id, other)).is_err() {
                    break;
                }
                crate::tray::wake();
            }
        }
    }

    let removed = {
        let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
        guard.clients.remove(&client_id)
    };
    if let Some(client) = removed {
        let _ = client.ctrl.shutdown(Shutdown::Both);
    }
    let _ = reader.get_ref().shutdown(Shutdown::Both);
    let _ = writer_thread.join();
}

fn cover_worker_loop(
    rx: mpsc::Receiver<(String, Vec<String>)>,
    shared: Arc<Mutex<SharedState>>,
    shutdown: Arc<AtomicBool>,
) {
    while let Ok((track_uri, urls)) = rx.recv() {
        if shutdown.load(Ordering::Acquire) {
            break;
        }
        // Skip work if another track already superseded this one or it is already cached.
        let still_needed = {
            let guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            guard.snapshot.track.as_ref().is_some_and(|t| t.uri == track_uri)
                && guard.cover.as_ref().is_none_or(|(u, _)| u != &track_uri)
        };
        if !still_needed {
            continue;
        }
        let encoded = urls.iter().find_map(|url| {
            let bytes = crate::cover_cache::load(url)?;
            encode_cover_thumbnail(&bytes)
        });
        let Some(encoded_base64) = encoded else {
            continue;
        };
        let line = {
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            if shutdown.load(Ordering::Acquire) {
                break;
            }
            let matches_current = guard
                .snapshot
                .track
                .as_ref()
                .is_some_and(|t| t.uri == track_uri);
            let already_sent = guard.cover.as_ref().is_some_and(|(u, _)| u == &track_uri);
            if !matches_current || already_sent {
                continue;
            }
            guard.cover = Some((track_uri.clone(), encoded_base64.clone()));
            encode_line(&ServerMessage::CoverArt {
                track_uri,
                encoded_base64,
            })
            .ok()
        };
        if let Some(line) = line {
            broadcast_line(&shared, Arc::from(line));
        }
    }
}

pub struct WidgetBridge {
    addr: SocketAddr,
    shared: Arc<Mutex<SharedState>>,
    cmd_rx: mpsc::Receiver<(u64, ClientMessage)>,
    cover_tx: Option<mpsc::Sender<(String, Vec<String>)>>,
    shutdown: Arc<AtomicBool>,
    listener_thread: Option<JoinHandle<()>>,
    cover_thread: Option<JoinHandle<()>>,
    published: bool,
    last_cover_request: Option<String>,
}

impl WidgetBridge {
    /// Starts the local loopback IPC server on `127.0.0.1:<RUSTIFY_WIDGET_PORT or 49178>`.
    /// Returns `None` without affecting Rustify startup if the port is already occupied.
    pub fn start() -> Option<Self> {
        Self::start_at(ipc_socket_addr(), HANDSHAKE_TIMEOUT)
    }

    #[cfg(test)]
    pub fn start_on(port: u16) -> Option<Self> {
        Self::start_at(
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)),
            HANDSHAKE_TIMEOUT,
        )
    }

    fn start_at(bind_addr: SocketAddr, handshake_timeout: Duration) -> Option<Self> {
        let listener = TcpListener::bind(bind_addr).ok()?;
        let addr = listener.local_addr().ok()?;
        let shared = Arc::new(Mutex::new(SharedState::new()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (cmd_tx, cmd_rx) = mpsc::channel::<(u64, ClientMessage)>();
        let (cover_tx, cover_rx) = mpsc::channel::<(String, Vec<String>)>();

        let cover_shared = Arc::clone(&shared);
        let cover_shutdown = Arc::clone(&shutdown);
        let cover_thread = std::thread::Builder::new()
            .name("widget-ipc-cover".into())
            .spawn(move || cover_worker_loop(cover_rx, cover_shared, cover_shutdown))
            .ok()?;

        let accept_shared = Arc::clone(&shared);
        let accept_shutdown = Arc::clone(&shutdown);
        let next_client_id = Arc::new(AtomicU64::new(1));
        let listener_thread = std::thread::Builder::new()
            .name("widget-ipc".into())
            .spawn(move || {
                for incoming in listener.incoming() {
                    if accept_shutdown.load(Ordering::Acquire) {
                        break;
                    }
                    let Ok(stream) = incoming else {
                        continue;
                    };
                    if accept_shutdown.load(Ordering::Acquire) {
                        let _ = stream.shutdown(Shutdown::Both);
                        break;
                    }
                    let client_id = next_client_id.fetch_add(1, Ordering::Relaxed);
                    let shared = Arc::clone(&accept_shared);
                    let tx = cmd_tx.clone();
                    let stop = Arc::clone(&accept_shutdown);
                    let _ = std::thread::Builder::new()
                        .name(format!("widget-ipc-client-{client_id}"))
                        .spawn(move || {
                            handle_client(stream, client_id, shared, tx, stop, handshake_timeout);
                        });
                }
            })
            .ok()?;

        Some(Self {
            addr,
            shared,
            cmd_rx,
            cover_tx: Some(cover_tx),
            shutdown,
            listener_thread: Some(listener_thread),
            cover_thread: Some(cover_thread),
            published: false,
            last_cover_request: None,
        })
    }

    #[cfg(test)]
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn try_recv(&self) -> Option<(u64, ClientMessage)> {
        self.cmd_rx.try_recv().ok()
    }

    /// Publishes `snapshot` only when it differs meaningfully from the last
    /// published snapshot. Returns `true` if a broadcast occurred.
    pub fn publish_snapshot(&mut self, snapshot: WidgetSnapshot) -> bool {
        let changed = {
            let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            let should_send =
                !self.published || snapshot_has_meaningful_change(&guard.snapshot, &snapshot);
            if !should_send {
                return false;
            }
            let prev_uri = guard.snapshot.track.as_ref().map(|t| t.uri.clone());
            let next_uri = snapshot.track.as_ref().map(|t| t.uri.clone());
            if prev_uri != next_uri {
                guard.cover = None;
                self.last_cover_request = None;
            }
            guard.snapshot = snapshot.clone();
            self.published = true;
            true
        };
        if changed {
            if let Ok(line) = encode_line(&ServerMessage::Snapshot { snapshot }) {
                broadcast_line(&self.shared, Arc::from(line));
            }
        }
        changed
    }

    pub fn has_cover_for(&self, track_uri: &str) -> bool {
        let guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        guard.cover.as_ref().is_some_and(|(u, _)| u == track_uri)
    }

    /// Schedules background cover-art thumbnailing from `cover_cache` when the
    /// track changed (or when `force_retry` is set after `Event::Art`).
    /// Returns `true` when `CoverArt` is not yet cached for `track_uri`.
    pub fn request_cover(&mut self, track_uri: &str, art: &ImageSet, force_retry: bool) -> bool {
        if self.has_cover_for(track_uri) {
            return false;
        }
        let already_requested = self.last_cover_request.as_deref() == Some(track_uri);
        if !already_requested || force_retry {
            self.last_cover_request = Some(track_uri.to_owned());
            let urls = candidate_cover_urls(art);
            if !urls.is_empty() {
                if let Some(tx) = &self.cover_tx {
                    let _ = tx.send((track_uri.to_owned(), urls));
                }
            }
        }
        true
    }

    pub fn send_to(&self, client_id: u64, msg: ServerMessage) {
        send_message_to_client(&self.shared, client_id, &msg);
    }

    #[cfg(test)]
    fn publish_cover_direct(&mut self, track_uri: String, encoded_base64: String) -> bool {
        let line = {
            let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            if guard.cover.as_ref().is_some_and(|(u, _)| u == &track_uri) {
                return false;
            }
            guard.cover = Some((track_uri.clone(), encoded_base64.clone()));
            encode_line(&ServerMessage::CoverArt {
                track_uri,
                encoded_base64,
            })
            .ok()
        };
        if let Some(line) = line {
            broadcast_line(&self.shared, Arc::from(line));
            true
        } else {
            false
        }
    }
}

impl Drop for WidgetBridge {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Release);
        let clients: Vec<ClientHandle> = {
            let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            guard.clients.drain().map(|(_, c)| c).collect()
        };
        for client in clients {
            let _ = client.ctrl.shutdown(Shutdown::Both);
        }
        self.cover_tx = None;
        // Nudge the blocking accept() loop so the port is released synchronously.
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(50));
        if let Some(handle) = self.listener_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.cover_thread.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustify_core::catalog::ImageSource;

    fn sample_track(uri: &str) -> WidgetTrack {
        WidgetTrack {
            uri: uri.to_owned(),
            title: "Resonance".into(),
            artist: "HOME".into(),
            album: "Odyssey".into(),
            accent_rgb: DEFAULT_ACCENT_RGB,
            duration_ms: 212_000,
            has_cover: true,
        }
    }

    fn read_server_msg(reader: &mut BufReader<TcpStream>) -> ServerMessage {
        let line = read_bounded_line(reader, MAX_LINE_BYTES)
            .expect("read line")
            .expect("expected server message, got EOF");
        serde_json::from_str(line.trim()).expect("valid server message json")
    }

    fn wait_cmd(bridge: &WidgetBridge) -> (u64, ClientMessage) {
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(item) = bridge.try_recv() {
                return item;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "timed out waiting for client command"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn wire_protocol_roundtrip_matches_widget_contract() {
        let hello = ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: "widget-rustify".into(),
        };
        let encoded = encode_line(&hello).unwrap();
        assert_eq!(
            encoded,
            "{\"type\":\"hello\",\"protocolVersion\":1,\"client\":\"widget-rustify\"}\n"
        );
        assert_eq!(decode_client_line(&encoded).unwrap(), hello);

        let client_msgs = [
            ClientMessage::GetSnapshot,
            ClientMessage::TogglePlay,
            ClientMessage::Play,
            ClientMessage::Pause,
            ClientMessage::Next,
            ClientMessage::Previous,
            ClientMessage::Seek { position_ms: 42_000 },
            ClientMessage::SetVolume { volume: 0.75 },
            ClientMessage::SetLike {
                track_uri: "spotify:track:1".into(),
                liked: true,
                request_id: Some("r1".into()),
            },
            ClientMessage::RequestPlaylists {
                folder_uri: Some("spotify:user:@:folder:f1".into()),
                request_id: Some("r2".into()),
            },
            ClientMessage::AddToPlaylist {
                playlist_uri: "spotify:playlist:p1".into(),
                track_uri: "spotify:track:1".into(),
                request_id: Some("r3".into()),
            },
            ClientMessage::CreatePlaylistWithTrack {
                name: "Night Drive".into(),
                track_uri: "spotify:track:1".into(),
                request_id: None,
            },
            ClientMessage::FocusRustify,
            ClientMessage::Ping { timestamp_ms: 99 },
        ];
        for msg in client_msgs {
            let line = encode_line(&msg).unwrap();
            assert_eq!(decode_client_line(&line).unwrap(), msg);
        }

        let server_msgs = [
            ServerMessage::Snapshot {
                snapshot: WidgetSnapshot::empty(1234),
            },
            ServerMessage::CoverArt {
                track_uri: "spotify:track:1".into(),
                encoded_base64: "AQID".into(),
            },
            ServerMessage::FolderPlaylists {
                folder_uri: "spotify:user:@:folder:f1".into(),
                request_id: Some("rf".into()),
                items: vec![WidgetPlaylistItem {
                    uri: "spotify:playlist:p1".into(),
                    name: "Synth".into(),
                    kind: PlaylistItemKind::Playlist,
                    subtitle: "Playlist".into(),
                    folder_uri: Some("spotify:user:@:folder:f1".into()),
                }],
                error: None,
            },
            ServerMessage::ActionResult {
                request_id: Some("r3".into()),
                action: ClientActionKind::AddToPlaylist,
                ok: true,
                message: "Added to playlist".into(),
            },
            ServerMessage::Pong { timestamp_ms: 99 },
        ];
        for msg in server_msgs {
            let line = encode_line(&msg).unwrap();
            let decoded: ServerMessage = serde_json::from_str(line.trim()).unwrap();
            assert_eq!(decoded, msg);
        }
    }

    #[test]
    fn rejects_http_smuggling_oversized_and_non_hello_first_lines() {
        let bridge = WidgetBridge::start_on(0).expect("bind ephemeral loopback");
        assert_eq!(bridge.local_addr().ip(), std::net::IpAddr::V4(Ipv4Addr::LOCALHOST));

        let oversized = format!("{}\n", "a".repeat(HANDSHAKE_MAX_BYTES + 256));
        let bad_payloads: [&str; 6] = [
            "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
            "POST /ipc HTTP/1.1\r\nContent-Length: 0\r\n\r\n",
            "options * HTTP/1.1\n",
            "{\"type\":\"toggle_play\"}\n",
            "{\"type\":\"hello\",\"protocolVersion\":2,\"client\":\"widget-rustify\"}\n",
            oversized.as_str(),
        ];

        for payload in bad_payloads {
            let mut stream = TcpStream::connect(bridge.local_addr()).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let _ = stream.write_all(payload.as_bytes());
            let _ = stream.flush();
            let mut buf = [0u8; 64];
            let n = stream.read(&mut buf).unwrap_or(0);
            assert_eq!(n, 0, "server must close socket without replying for {payload:?}");
        }
        std::thread::sleep(Duration::from_millis(30));
        assert!(bridge.try_recv().is_none(), "no commands may bypass Hello");
    }

    #[test]
    fn handshake_timeout_closes_silent_client() {
        assert_eq!(HANDSHAKE_TIMEOUT, Duration::from_secs(2));
        let bridge = WidgetBridge::start_at(
            SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0)),
            Duration::from_millis(150),
        )
        .expect("bind");

        let mut stream = TcpStream::connect(bridge.local_addr()).unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut buf = [0u8; 16];
        let n = stream.read(&mut buf).unwrap_or(0);
        assert_eq!(n, 0, "silent client must be closed after handshake timeout");
    }

    #[test]
    fn hello_receives_initial_snapshot_cover_ping_pong_and_routes_commands() {
        let mut bridge = WidgetBridge::start_on(0).expect("bind");
        let mut snap = WidgetSnapshot::empty(1_000);
        snap.connected_account = true;
        snap.status = PlaybackStatus::Playing;
        snap.track = Some(sample_track("spotify:track:abc"));
        snap.position_ms = 12_000;
        assert!(bridge.publish_snapshot(snap.clone()));
        assert!(bridge.publish_cover_direct("spotify:track:abc".into(), "AQID".into()));

        let mut writer = TcpStream::connect(bridge.local_addr()).unwrap();
        writer.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut reader = BufReader::new(writer.try_clone().unwrap());

        let hello = encode_line(&ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: "widget-rustify".into(),
        })
        .unwrap();
        writer.write_all(hello.as_bytes()).unwrap();
        writer.flush().unwrap();

        assert_eq!(
            read_server_msg(&mut reader),
            ServerMessage::Snapshot { snapshot: snap.clone() }
        );
        assert_eq!(
            read_server_msg(&mut reader),
            ServerMessage::CoverArt {
                track_uri: "spotify:track:abc".into(),
                encoded_base64: "AQID".into(),
            }
        );

        // Ping is answered directly on the client thread.
        writer
            .write_all(encode_line(&ClientMessage::Ping { timestamp_ms: 777 }).unwrap().as_bytes())
            .unwrap();
        writer.flush().unwrap();
        assert_eq!(read_server_msg(&mut reader), ServerMessage::Pong { timestamp_ms: 777 });

        // GetSnapshot replies immediately with the current snapshot and cover.
        writer
            .write_all(encode_line(&ClientMessage::GetSnapshot).unwrap().as_bytes())
            .unwrap();
        writer.flush().unwrap();
        assert_eq!(
            read_server_msg(&mut reader),
            ServerMessage::Snapshot { snapshot: snap }
        );
        assert_eq!(
            read_server_msg(&mut reader),
            ServerMessage::CoverArt {
                track_uri: "spotify:track:abc".into(),
                encoded_base64: "AQID".into(),
            }
        );

        // Commands route to Desk via try_recv() and targeted replies arrive via send_to().
        let cmd = ClientMessage::SetLike {
            track_uri: "spotify:track:abc".into(),
            liked: true,
            request_id: Some("like-1".into()),
        };
        writer
            .write_all(encode_line(&cmd).unwrap().as_bytes())
            .unwrap();
        writer.flush().unwrap();

        let (client_id, received) = wait_cmd(&bridge);
        assert_eq!(received, cmd);

        let reply = ServerMessage::ActionResult {
            request_id: Some("like-1".into()),
            action: ClientActionKind::SetLike,
            ok: true,
            message: "Added to Liked Songs".into(),
        };
        bridge.send_to(client_id, reply.clone());
        assert_eq!(read_server_msg(&mut reader), reply);
    }

    #[test]
    fn snapshot_diff_only_broadcasts_on_real_changes() {
        let mut bridge = WidgetBridge::start_on(0).expect("bind");
        let mut base = WidgetSnapshot::empty(10_000);
        base.connected_account = true;
        base.status = PlaybackStatus::Playing;
        base.track = Some(sample_track("spotify:track:1"));
        base.position_ms = 5_000;
        base.volume = 0.8;

        assert!(bridge.publish_snapshot(base.clone()));

        // Normal playback tick (+250ms wall time, +240ms audio position -> 10ms drift <= 600ms).
        let mut smooth = base.clone();
        smooth.updated_at_ms = 10_250;
        smooth.position_ms = 5_240;
        assert!(!bridge.publish_snapshot(smooth));

        // Explicit seek while playing (drift > 600ms).
        let mut seeked = base.clone();
        seeked.updated_at_ms = 10_300;
        seeked.position_ms = 45_000;
        assert!(bridge.publish_snapshot(seeked.clone()));

        // Transition to Paused.
        let mut paused = seeked.clone();
        paused.status = PlaybackStatus::Paused;
        paused.updated_at_ms = 11_000;
        assert!(bridge.publish_snapshot(paused.clone()));

        // Idle while Paused (even much later in wall time) produces zero broadcasts.
        let mut paused_idle = paused.clone();
        paused_idle.updated_at_ms = 25_000;
        assert!(!bridge.publish_snapshot(paused_idle));

        // Seek while Paused broadcasts immediately.
        let mut paused_seek = paused.clone();
        paused_seek.position_ms = 46_000;
        assert!(bridge.publish_snapshot(paused_seek.clone()));

        // Like state change broadcasts.
        let mut liked = paused_seek.clone();
        liked.is_liked = true;
        assert!(bridge.publish_snapshot(liked.clone()));

        // Volume change > 0.001 broadcasts.
        let mut louder = liked.clone();
        louder.volume = 0.9;
        assert!(bridge.publish_snapshot(louder));
    }

    #[test]
    fn cover_thumbnail_downscales_to_256_and_sends_once_per_track() {
        let img = image::RgbImage::from_fn(640, 400, |x, y| {
            image::Rgb([(x % 256) as u8, (y % 256) as u8, 128])
        });
        let mut raw = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut raw), image::ImageFormat::Png)
            .unwrap();

        let b64 = encode_cover_thumbnail(&raw).expect("thumbnail encoded");
        let decoded_bytes = base64::engine::general_purpose::STANDARD
            .decode(b64.as_bytes())
            .expect("valid base64");
        let decoded = image::load_from_memory(&decoded_bytes).expect("valid image");
        assert!(decoded.width() <= COVER_MAX_EDGE && decoded.height() <= COVER_MAX_EDGE);
        assert_eq!(decoded.width(), 256);

        // Sending CoverArt for the same track twice is deduplicated; switching track allows resend.
        let mut bridge = WidgetBridge::start_on(0).expect("bind");
        let mut snap = WidgetSnapshot::empty(1_000);
        snap.connected_account = true;
        snap.track = Some(sample_track("spotify:track:t1"));
        bridge.publish_snapshot(snap.clone());

        assert!(bridge.publish_cover_direct("spotify:track:t1".into(), b64.clone()));
        assert!(!bridge.publish_cover_direct("spotify:track:t1".into(), b64.clone()));

        snap.track = Some(sample_track("spotify:track:t2"));
        bridge.publish_snapshot(snap);
        assert!(!bridge.has_cover_for("spotify:track:t2"));
        assert!(bridge.publish_cover_direct("spotify:track:t2".into(), b64));

        // Candidate URL ordering prefers >= 256px ascending before smaller fallbacks.
        let set = ImageSet {
            sources: vec![
                ImageSource { url: "https://example.invalid/64.jpg".into(), width: Some(64), height: Some(64) },
                ImageSource { url: "https://example.invalid/640.jpg".into(), width: Some(640), height: Some(640) },
                ImageSource { url: "https://example.invalid/300.jpg".into(), width: Some(300), height: Some(300) },
            ],
        };
        let urls = candidate_cover_urls(&set);
        assert_eq!(
            urls,
            vec![
                "https://example.invalid/300.jpg",
                "https://example.invalid/640.jpg",
                "https://example.invalid/64.jpg",
            ]
        );
    }

    #[test]
    fn privacy_redacts_username_from_library_items_and_folder_uris() {
        let user = "secret_account_123";
        let liked = LibraryItem {
            uri: format!("spotify:user:{user}:collection"),
            kind: LibraryKind::LikedSongs,
            name: "Liked Songs".into(),
            count: Some(42),
            ..Default::default()
        };
        let folder = LibraryItem {
            uri: format!("spotify:user:{user}:folder:deadbeef"),
            kind: LibraryKind::Folder,
            name: "Synthwave".into(),
            ..Default::default()
        };
        let playlist = LibraryItem {
            uri: "spotify:playlist:abc123".into(),
            kind: LibraryKind::Playlist,
            name: "Night Drive".into(),
            subtitle: user.into(),
            ..Default::default()
        };
        let artist = LibraryItem {
            uri: "spotify:artist:xyz".into(),
            kind: LibraryKind::Artist,
            name: "HOME".into(),
            ..Default::default()
        };

        let items: Vec<WidgetPlaylistItem> = [&liked, &folder, &playlist, &artist]
            .into_iter()
            .filter_map(|i| library_item_to_widget(i, user, None))
            .collect();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].uri, COLLECTION_TRACKS_URI);
        assert_eq!(items[0].kind, PlaylistItemKind::Liked);
        assert_eq!(items[1].uri, "spotify:user:@:folder:deadbeef");
        assert_eq!(items[1].kind, PlaylistItemKind::Folder);
        assert_eq!(items[2].kind, PlaylistItemKind::Playlist);

        let json = serde_json::to_string(&items).unwrap();
        assert!(
            !json.contains(user),
            "account username must never appear in IPC payload: {json}"
        );
        assert_eq!(
            restore_user_uri(&items[1].uri, user),
            format!("spotify:user:{user}:folder:deadbeef")
        );
    }

    #[test]
    fn occupied_port_returns_none_without_panicking() {
        let occupied = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = occupied.local_addr().unwrap().port();
        assert!(WidgetBridge::start_on(port).is_none());
    }

    #[test]
    fn stalled_clients_never_block_publish_snapshot_or_healthy_clients() {
        let mut bridge = WidgetBridge::start_on(0).expect("bind");
        let hello = encode_line(&ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: "widget-rustify".into(),
        })
        .unwrap();

        // Five clients complete Hello and then stop reading completely.
        let mut stalled = Vec::new();
        for _ in 0..5 {
            let mut stream = TcpStream::connect(bridge.local_addr()).unwrap();
            stream.write_all(hello.as_bytes()).unwrap();
            stream.flush().unwrap();
            stalled.push(stream);
        }

        // One healthy client reads continuously on a background thread.
        let mut healthy = TcpStream::connect(bridge.local_addr()).unwrap();
        healthy.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        healthy.write_all(hello.as_bytes()).unwrap();
        healthy.flush().unwrap();
        let mut healthy_reader = BufReader::new(healthy);
        let _ = read_server_msg(&mut healthy_reader);

        // Wait briefly so all five stalled clients finish Hello and register.
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            let count = bridge.shared.lock().unwrap().clients.len();
            if count == 6 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        let healthy_handle = std::thread::spawn(move || {
            let mut last_pos = 0u64;
            loop {
                match read_bounded_line(&mut healthy_reader, MAX_LINE_BYTES) {
                    Ok(Some(line)) => {
                        if let Ok(ServerMessage::Snapshot { snapshot }) =
                            serde_json::from_str::<ServerMessage>(line.trim())
                        {
                            last_pos = snapshot.position_ms;
                            if last_pos == 80_000 {
                                return last_pos;
                            }
                        }
                    }
                    _ => return last_pos,
                }
            }
        });

        let bulky_playlists: Vec<WidgetPlaylistItem> = (0..180)
            .map(|i| WidgetPlaylistItem {
                uri: format!("spotify:playlist:pl_{i:04}"),
                name: format!("Long Playlist Title Number {i:04} — Synthwave Mix"),
                kind: PlaylistItemKind::Playlist,
                subtitle: "Playlist, Listener".into(),
                folder_uri: None,
            })
            .collect();

        let total_start = std::time::Instant::now();
        for i in 1..=80u64 {
            let mut snap = WidgetSnapshot::empty(1_000 + i * 1_000);
            snap.connected_account = true;
            snap.status = PlaybackStatus::Playing;
            snap.track = Some(sample_track("spotify:track:bulk"));
            snap.position_ms = i * 1_000;
            snap.is_liked = i % 2 == 0;
            snap.playlists_loaded = true;
            snap.playlists = bulky_playlists.clone();

            let call_start = std::time::Instant::now();
            assert!(bridge.publish_snapshot(snap));
            assert!(
                call_start.elapsed() < Duration::from_millis(100),
                "publish_snapshot #{i} blocked caller thread for {:?}",
                call_start.elapsed()
            );
        }
        assert!(
            total_start.elapsed() < Duration::from_millis(800),
            "80 broadcasts with 5 stalled clients took {:?} on window thread",
            total_start.elapsed()
        );

        assert_eq!(healthy_handle.join().unwrap(), 80_000);
        drop(stalled);
    }

    #[test]
    fn stopping_bridge_closes_port_and_disconnects_clients() {
        let bridge = WidgetBridge::start_on(0).expect("bind");
        let addr = bridge.local_addr();

        let mut client = TcpStream::connect(addr).unwrap();
        client.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let hello = encode_line(&ClientMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
            client: "widget-rustify".into(),
        })
        .unwrap();
        client.write_all(hello.as_bytes()).unwrap();
        client.flush().unwrap();
        let mut reader = BufReader::new(client);
        let _ = read_server_msg(&mut reader);

        drop(bridge);

        // Connected client sees EOF immediately and port can be rebound right away.
        assert_eq!(read_bounded_line(&mut reader, MAX_LINE_BYTES).unwrap(), None);
        let rebound = TcpListener::bind(addr);
        assert!(rebound.is_ok(), "port must be closed after bridge drop");
    }
}
