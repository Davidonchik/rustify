use super::*;
fn trim_connect_tracks(
    visible: &mut HashMap<String, Track>,
    mut transfer: Option<&mut HashMap<String, Track>>,
    near: &HashSet<&String>,
) {
    visible.retain(|uri, _| {
        if near.contains(uri) {
            return true;
        }
        // The worker may already have cached the next reply.
        if let Some(cache) = &mut transfer {
            cache.remove(uri);
        }
        false
    });
}

#[test]
fn connect_eviction_keeps_the_queue_and_pending_replies() {
    let mut visible = HashMap::from([
        ("playing".to_owned(), Track::default()),
        ("old".to_owned(), Track::default()),
    ]);
    let mut transfer = visible.clone();
    transfer.insert("pending".into(), Track::default());
    let playing = "playing".to_owned();
    trim_connect_tracks(&mut visible, Some(&mut transfer), &HashSet::from([&playing]));
    assert_eq!(visible.len(), 1);
    assert!(visible.contains_key(&playing));
    assert_eq!(transfer.len(), 2);
    assert!(transfer.contains_key(&playing));
    assert!(transfer.contains_key("pending"));
}

fn extras_path() -> PathBuf {
    user_data::data_dir().join("interface.json")
}

/// How long after a change of the Discord settings another one belongs to the same row of them.
const DISCORD_SETTLES: Duration = Duration::from_secs(2);

// A local track can finish between two polls, even when repeat starts the same song again.
fn track_finished_since(previous: &mut Option<u64>, current: Option<u64>) -> bool {
    let last = std::mem::replace(previous, current);
    matches!((last, current), (Some(a), Some(b)) if a != b)
}

#[test]
fn sleep_timer_follows_local_completions_across_polls() {
    let mut last = Some(7);
    assert!(!track_finished_since(&mut last, Some(7)), "a manual skip");
    assert!(track_finished_since(&mut last, Some(8)), "a natural end");
    assert!(!track_finished_since(&mut last, None), "switched to Connect");
    assert!(!track_finished_since(&mut last, Some(10)), "back to local playback");
    assert!(track_finished_since(&mut last, Some(11)));
}

fn shows_likes(r: &Route) -> bool {
    r.uri() == LIKED || apple::Place::of(r) == Some(apple::Place::Songs)
}

/// A playlist that other people can change: a collaboration, or one owned by someone else.
/// Spotify's own lists and Liked Songs are left out so only shared lists are polled.
fn shared_playlist(l: &PlaylistPage) -> bool {
    l.uri.starts_with("spotify:playlist:")
        && (l.members.len() > 1
            || (!l.owner.is_empty()
                && !matches!(l.owner.as_str(), "You" | "Unknown" | "Spotify")))
}

fn same_art(a: &ImageSet, b: &ImageSet) -> bool {
    a.sources.len() == b.sources.len()
        && a.sources.iter().zip(&b.sources).all(|(x, y)| {
            x.url == y.url && x.width == y.width && x.height == y.height
        })
}

/// Whether a freshly read page has nothing new to show.
fn same_playlist(a: &PlaylistPage, b: &PlaylistPage) -> bool {
    a.title == b.title
        && a.description == b.description
        && a.owner == b.owner
        && a.owner_id == b.owner_id
        && a.color == b.color
        && a.total_tracks == b.total_tracks
        && a.total_ms == b.total_ms
        && a.uids == b.uids
        && a.members == b.members
        && a.added_by == b.added_by
        && a.made_for == b.made_for
        && a.public == b.public
        && same_art(&a.art, &b.art)
        && a.tracks.len() == b.tracks.len()
        && a.tracks.iter().zip(&b.tracks).all(|(x, y)| {
            x.uri == y.uri
                && x.title == y.title
                && x.artist_names == y.artist_names
                && x.duration_ms == y.duration_ms
                && x.added_at == y.added_at
                && x.playable == y.playable
                && x.explicit == y.explicit
                && x.color == y.color
                && same_art(&x.art, &y.art)
                && x.album.as_ref().map(|a| (a.uri.as_str(), a.name.as_str()))
                    == y.album.as_ref().map(|a| (a.uri.as_str(), a.name.as_str()))
        })
}

impl PlaylistSync {
    /// Whether the open shared playlist is due for another read. The first read waits one
    /// interval after the playlist opens, so opening it does not load it twice.
    fn due(&mut self, now: Instant, focused: bool, uri: Option<&str>) -> bool {
        if uri != Some(self.uri.as_str()) {
            self.uri = uri.unwrap_or_default().to_string();
            self.checked = Some(now);
            self.in_flight = None;
            self.failures = 0;
            return false;
        }
        if !focused || uri.is_none() || self.in_flight.is_some() {
            return false;
        }
        let wait = Duration::from_secs(20).saturating_mul(1 << self.failures.min(4));
        self.checked.is_none_or(|at| now.saturating_duration_since(at) >= wait)
    }
    fn finished(&mut self, success: bool) {
        self.checked = Some(Instant::now());
        self.in_flight = None;
        self.failures = if success { 0 } else { self.failures.saturating_add(1) };
    }
    fn accept(&mut self, uri: &str, id: u64, success: bool) -> bool {
        if self.in_flight != Some(id) || self.uri != uri {
            return false;
        }
        self.finished(success);
        true
    }
}

impl LikedSync {
    /// Coalesce rapid tab switches. Only the open collection keeps polling.
    fn due(&mut self, now: Instant, focused: bool, visible: bool) -> bool {
        // The first frame already has the startup request.
        self.requested |= focused && !self.focused && self.checked.is_some();
        self.focused = focused;
        if !focused || self.in_flight.is_some() || !(visible || self.requested) {
            return false;
        }
        let seconds = if self.requested { 5 } else { 30 };
        let wait = Duration::from_secs(seconds << self.failures.min(4));
        self.checked.is_none_or(|at| now.saturating_duration_since(at) >= wait)
    }

    fn finished(&mut self, success: bool) {
        self.checked = Some(Instant::now());
        self.in_flight = None;
        self.failures = if success { 0 } else { self.failures.saturating_add(1) };
    }

    fn accept(&mut self, id: u64, success: bool) -> bool {
        if self.in_flight != Some(id) {
            return false;
        }
        self.finished(success);
        true
    }
}

fn active_remote_id_in(local_id: &str, disabled: bool, state: &connect::ConnectState, local: &PlayerState) -> Option<String> {
    if disabled || !state.enabled || !state.connected || local.is_playing() || local.audio_loading {
        return None;
    }
    let cluster = state.cluster.as_ref()?;
    if !cluster.active_is_remote(local_id) { return None }
    cluster.active().map(|_| cluster.active_device_id.clone())
}
#[test]
fn connect_ownership_on_wake_uses_the_current_local_transport() {
    let remote = connect::ConnectState {
        enabled: true, connected: true,
        cluster: Some(connect::ClusterView {
            active_device_id: "other".into(),
            devices: vec![connect::DeviceView { id: "other".into(), ..Default::default() }],
            ..Default::default()
        }), ..Default::default()
    };
    let mut local = PlayerState::default();
    assert_eq!(active_remote_id_in("self", false, &remote, &local).as_deref(), Some("other"));
    local.now_playing = Some(Track::default());
    local.playing = true;
    assert!(active_remote_id_in("self", false, &remote, &local).is_none());
    local.playing = false;
    local.audio_loading = true;
    assert!(active_remote_id_in("self", false, &remote, &local).is_none());
}

impl View {
    pub fn finish_connect_fetch(&mut self, requested: &[String]) {
        for uri in requested {
            self.connect_fetching.remove(uri);
        }
    }
}

#[test]
fn finishing_one_connect_request_keeps_the_other_pending() {
    let mut view = View::default();
    view.connect_fetching.extend(["a".into(), "b".into(), "c".into()]);
    view.finish_connect_fetch(&["a".into(), "c".into()]);
    assert_eq!(view.connect_fetching, HashSet::from(["b".into()]));
    view.finish_connect_fetch(&["b".into()]);
    assert!(view.connect_fetching.is_empty());
}

fn restore_for_account(saved: &str, current: &str) -> bool {
    saved.is_empty() || current.is_empty() || saved.eq_ignore_ascii_case(current)
}

#[derive(Debug, PartialEq)]
enum MinuteTimer {
    Waiting,
    Pause,
    Done,
}

fn minute_timer(now: Instant, until: Instant, audio: &PlayerState) -> MinuteTimer {
    if now < until {
        MinuteTimer::Waiting
    } else if audio.is_on() {
        MinuteTimer::Pause
    } else {
        MinuteTimer::Done
    }
}

#[test]
fn the_minute_timer_stops_pending_playback_at_the_deadline() {
    let now = Instant::now();
    let mut audio = PlayerState {
        now_playing: Some(Track::default()),
        audio_loading: true,
        paused: false,
        ..Default::default()
    };
    assert_eq!(minute_timer(now, now + Duration::from_secs(1), &audio), MinuteTimer::Waiting);
    assert_eq!(minute_timer(now, now, &audio), MinuteTimer::Pause);
    audio.paused = true;
    assert_eq!(minute_timer(now, now, &audio), MinuteTimer::Done);
    assert_eq!(minute_timer(now, now, &PlayerState::default()), MinuteTimer::Done);
}

/// The song to open again next time, and where in it.
fn left_at(a: &PlayerState, on: &Track) -> (String, u64) {
    // A suggestion is not in its list, so the list would not be found by it.
    if let Some(own) = a.before_suggested.as_ref().filter(|_| a.is_suggested(&on.uri)) {
        return (own.clone(), 0);
    }
    let position = if a.position_ms >= a.duration_ms { 0 } else { a.position_ms };
    (on.uri.clone(), position)
}
#[test]
fn a_suggestion_leaves_its_list_to_open_again() {
    let song = |uri: &str| Track { uri: uri.into(), ..Default::default() };
    let mut a = PlayerState { position_ms: 5, duration_ms: 9, ..Default::default() };
    assert_eq!(left_at(&a, &song("a")), ("a".into(), 5));
    a.suggested = Arc::new(["x".to_string()].into());
    a.before_suggested = Some("b".into());
    assert_eq!(left_at(&a, &song("x")), ("b".into(), 0), "it is not in the list, which could not be found by it");
    assert_eq!(left_at(&a, &song("queued")), ("queued".into(), 5));
    a.position_ms = 9;
    assert_eq!(left_at(&a, &song("a")), ("a".into(), 0));
}

fn same_folder(a: &str, b: &str) -> bool {
    if cfg!(any(windows, target_os = "macos")) { a.eq_ignore_ascii_case(b) } else { a == b }
}

fn history_label(item: &RecentItem) -> Option<(String, String)> {
    (item.kind == EntityKind::Track).then(|| {
        (
            item.title.trim().to_lowercase(),
            item.subtitle.trim().to_lowercase(),
        )
    })
}

fn merge_search_history(
    local: &[RecentItem],
    server: &[RecentItem],
    hidden: &[String],
) -> Vec<RecentItem> {
    let hidden: HashSet<&str> = hidden.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut seen_labels = HashSet::new();
    for item in local.iter().chain(server) {
        if item.uri.is_empty()
            || hidden.contains(item.uri.as_str())
            || !seen.insert(item.uri.clone())
        {
            continue;
        }
        if let Some(label) = history_label(item) {
            if !seen_labels.insert(label) {
                continue;
            }
        }
        out.push(item.clone());
    }
    out.truncate(80);
    out
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}
/// `ms` since 1970 the way Spotify writes a time.
pub fn iso(ms: u64) -> String {
    let (day, s) = (ms / 86_400_000 + 719_468, ms / 1000 % 86_400);
    // Years that begin in March have their leap day at the end, so months count evenly.
    let (era, day) = (day / 146_097, day % 146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let (d, m) = (day - (153 * month + 2) / 5 + 1, if month < 10 { month + 3 } else { month - 9 });
    let y = era * 400 + year + (m < 3) as u64;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

fn remote_image_url(raw: &str) -> Option<String> {
    if let Some(id) = raw.strip_prefix("spotify:image:") {
        return Some(format!("https://i.scdn.co/image/{id}"));
    }
    if raw.starts_with("https://") || raw.starts_with("http://") {
        return Some(raw.into());
    }
    if raw.len() >= 32 && raw.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Some(format!("https://i.scdn.co/image/{raw}"));
    }
    None
}

fn remote_track_fallback(rt: &connect::RemoteTrackView, duration_ms: u64) -> Track {
    let meta = &rt.metadata;
    let pick = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| meta.get(*k).filter(|v| !v.is_empty()).cloned())
    };
    let title =
        pick(&["title", "name", "track_name"]).unwrap_or_else(|| tr("Loading track…").into());
    let artist_names = pick(&["artist_name", "artist_names", "artist"]).unwrap_or_default();
    let album_title = pick(&["album_title", "album_name"]).unwrap_or_default();
    let album_uri = if rt.album_uri.is_empty() {
        pick(&["album_uri"]).unwrap_or_default()
    } else {
        rt.album_uri.clone()
    };
    let artist_uri = if rt.artist_uri.is_empty() {
        pick(&["artist_uri"]).unwrap_or_default()
    } else {
        rt.artist_uri.clone()
    };
    let album = (!album_uri.is_empty()).then(|| AlbumRef {
        uri: album_uri,
        name: album_title,
    });
    let artists = if !artist_uri.is_empty() && !artist_names.is_empty() {
        vec![ArtistRef {
            uri: artist_uri,
            name: artist_names.clone(),
        }]
    } else {
        Vec::new()
    };
    let mut art = ImageSet::default();
    if let Some(url) = pick(&["image_url", "image_uri", "image"]).and_then(|u| remote_image_url(&u))
    {
        art.sources.push(ImageSource {
            url,
            width: Some(640),
            height: Some(640),
        });
    }
    let duration = pick(&["duration"])
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(duration_ms);
    Track {
        uri: rt.uri.clone(),
        title,
        artists,
        artist_names,
        album,
        duration_ms: duration,
        art,
        playable: true,
        ..Default::default()
    }
}

/// Presses that seek, one soon after the other.
#[derive(Clone, Default)]
struct SeekRun {
    song: String,
    to: u64,
    /// Time of the last press, and of the last request.
    at: f64,
    sent: f64,
    /// The target still has to be sent.
    waits: bool,
}
/// Stops a second before the end, so a key that is held down does not run into the next song.
fn seek_target(from: u64, by: i64, duration: u64) -> u64 {
    from.saturating_add_signed(by).min(duration.saturating_sub(1000))
}
fn connect_toast(message: &str) -> String {
    match message {
        "Connect access denied" => tr("Spotify Connect access denied. Check your account.").into(),
        "Rate limited" => tr("Spotify Connect is rate limited. Try again in a minute.").into(),
        "Refreshing session" => tr("Refreshing Spotify session…").into(),
        "Connect request timed out" | "Connect unavailable" => {
            tr("Couldn't reach Spotify Connect. Check your connection.").into()
        }
        _ => tr("Spotify Connect request failed.").into(),
    }
}

/// What was asked to play. The player fades out the song before it first, and tells of the new one a
/// moment later. Until then the interface shows it as if it had begun, and no stop in between.
pub struct Starts {
    track: Track,
    label: String,
    uri: String,
    /// Of the player when it was asked.
    generation: u64,
    errors: u64,
    at: Instant,
}
impl Starts {
    /// After this the player is believed, whatever it says.
    const LIMIT: Duration = Duration::from_secs(2);

    /// Whether the player tells of it by itself now, or of what went wrong.
    fn is_over(&self, now: &PlayerState, waited: Duration) -> bool {
        let begun = now.playback_generation != self.generation
            && now.context_uri == self.uri
            && now.now_playing.as_ref().is_some_and(|t| t.uri == self.track.uri);
        begun || now.error_serial != self.errors || waited > Self::LIMIT
    }
    /// `now` with it on.
    fn over(&self, now: &PlayerState) -> PlayerState {
        PlayerState {
            now_playing: Some(self.track.clone()),
            context_uri: self.uri.clone(),
            context_label: self.label.clone(),
            audio_loading: true,
            playing: false,
            paused: false,
            position_ms: 0,
            duration_ms: self.track.duration_ms,
            format_label: String::new(),
            stream_format: None,
            sample_rate: 0,
            error: None,
            ..now.clone()
        }
    }
}
#[test]
fn what_was_asked_for_is_on_until_the_player_tells_of_it() {
    let track = |uri: &str| Track { uri: uri.into(), ..Default::default() };
    let starts = Starts { track: track("b"), label: "List".into(), uri: "list".into(), generation: 4, errors: 1, at: Instant::now() };
    let old = PlayerState { now_playing: Some(track("a")), paused: true, playback_generation: 4, error_serial: 1, ..Default::default() };
    let soon = Duration::from_millis(100);
    assert!(!old.is_on() && !starts.is_over(&old, soon));
    let shown = starts.over(&old);
    assert!(shown.is_on() && !shown.is_playing() && shown.is_context_active("list"));
    // One that was asked for before it comes first.
    let other = PlayerState { playback_generation: 5, ..old.clone() };
    assert!(!starts.is_over(&other, soon));
    let begun = PlayerState { now_playing: Some(track("b")), context_uri: "list".into(), playback_generation: 6, ..old.clone() };
    assert!(starts.is_over(&begun, soon));
    assert!(starts.is_over(&PlayerState { error_serial: 2, ..old.clone() }, soon), "it failed");
    assert!(starts.is_over(&old, Duration::from_secs(3)), "nothing came");
}
/// The order of a list before the listener picks one.
fn usual_sort(liked: bool) -> PlaylistSortSetting {
    if liked { PlaylistSortSetting::new(PlaylistSort::Added) } else { PlaylistSortSetting::default() }
}
impl Desk {
    pub fn playlist_sort_for(&self, uri: &str, liked: bool) -> PlaylistSortSetting {
        if css::spotify() && self.mixes(uri) {
            return PlaylistSortSetting::new(PlaylistSort::Custom);
        }
        self.extra.playlist_sort.get(uri).copied().unwrap_or_else(|| usual_sort(liked))
    }
    /// Takes the next order after a press on the name of the column `key` of this list.
    pub fn sort_by_column(&mut self, uri: &str, liked: bool, key: PlaylistSort) {
        let usual = usual_sort(liked);
        let next = self.playlist_sort_for(uri, liked).after_press(key, usual);
        if next == usual {
            self.extra.playlist_sort.remove(uri);
        } else {
            self.extra.playlist_sort.insert(uri.into(), next);
        }
        self.save()
    }
    /// The order of the songs of a record, where the listener picked one.
    pub fn album_order(&self, a: &AlbumPage) -> Option<Vec<usize>> {
        let sort = Some(self.playlist_sort_for(&a.uri, false))
            .filter(|s| css::apple() && !self.mixes(&a.uri) && s.key != PlaylistSort::Custom)?;
        Some(playlist_sort_order(&a.tracks, sort))
    }
    pub fn episode_sort_for(&self, uri: &str) -> EpisodeSort {
        self.extra.show_sort.get(uri).copied().unwrap_or_default()
    }
    /// Stores a podcast's episode order and fetches its pages again in that order.
    pub fn set_episode_sort(&mut self, uri: &str, sort: EpisodeSort) {
        self.extra.show_sort.insert(uri.to_string(), sort);
        if let Ok(mut sorts) = self.jobs.show_sort.lock() {
            sorts.insert(uri.to_string(), sort);
        }
        self.save();
        let mine = |r: &Route| matches!(r, Route::Item(u, _) if u == uri);
        self.pages.retain(|r, _| !mine(r));
        self.loading.retain(|r, _| !mine(r));
        self.errors.retain(|r, _| !mine(r));
        let target = Route::Item(uri.to_string(), 0);
        if matches!(&self.route, Route::Item(u, _) if u == uri) {
            self.switch(target)
        } else {
            self.go(target)
        }
    }
    pub fn playlist_order(&self, l: &PlaylistPage) -> Vec<usize> {
        let liked = l.uri == LIKED;
        playlist_sort_order(&l.tracks, self.playlist_sort_for(&l.uri, liked))
    }
    pub fn playlist_tracks_ordered(&self, l: &PlaylistPage) -> Vec<Track> {
        let order = self.playlist_order(l);
        if order.iter().enumerate().all(|(i, &j)| i == j) {
            l.tracks.clone()
        } else {
            order
                .into_iter()
                .filter_map(|i| l.tracks.get(i).cloned())
                .collect()
        }
    }
    pub fn new(s: AuthSession) -> Self {
        let mut prefs = user_data::load_preferences();
        let mut extra: Extras = user_data::read_json_settings(&extras_path()).unwrap_or_else(|| Extras {
            lyric_size: 1,
            ..Default::default()
        });
        if user_data::OWN_NAME.is_some() {
            extra.skin.get_or_insert(Skin::Apple);
        }
        let language_first = extra.language.is_none();
        if language_first {
            extra.language = Some(crate::i18n::Language::detect());
        }
        crate::i18n::set(extra.language.unwrap_or_default());
        if std::mem::take(&mut extra.no_sweep) {
            extra.lyric_mode = LyricMode::Line;
        }
        themes::convert(&mut extra);
        let discord_migrated = extra.migrate_discord_default();
        let canvas_migrated = extra.migrate_canvas_default();
        let search_history_migrated = !extra.search_history_v2;
        if search_history_migrated {
            extra.local_recent.clear();
            extra.search_history_v2 = true;
        }
        if !extra.quality_split {
            // Before the streaming and download tiers were split, High meant 320 kbps.
            if extra.audio_quality == AudioQuality::High {
                extra.audio_quality = AudioQuality::VeryHigh;
            }
            extra.quality_split = true;
        }
        extra.validate_eq();
        if let Some(moved) = prefs.move_volume() {
            extra.last_volume = extra.last_volume.map(moved)
        }
        css::set_colors(extra.palette().copied().unwrap_or_default());
        css::set_backdrop(extra.theme_choice("background") == "From the theme", false);
        rustify_core::spclient::set_audio_quality(extra.audio_quality);
        let cached_access = extra.dj_access;
        let skin = extra.skin.unwrap_or_default();
        let account = s.username().unwrap_or_default();
        let (tx, rx) = mpsc::channel();
        let jobs = Jobs {
            api: ApiClient::from_session(&s),
            user: account.clone(),
            tx,
            limit: Arc::new(tokio::sync::Semaphore::new(6)),
            tracks: Default::default(),
            show_sort: Arc::new(std::sync::Mutex::new(extra.show_sort.clone())),
        };
        let cache = AudioCache::new(
            AudioCache::default_dir().dir(),
            prefs.audio_cache_limit_mb.clamp(64, 16384) * 1024 * 1024,
        );
        let manifest = OfflineManifest::default_path();
        let downloads = match OfflineManifest::try_load(&manifest) {
            Ok(mut downloads) => {
                if downloads.prune_missing(&cache) {
                    let _ = downloads.save_default();
                }
                downloads.cleanup_orphans(&cache);
                downloads
            }
            // Keep the audio, it is reused if the playlist is downloaded again.
            Err(_) => {
                let _ = std::fs::copy(&manifest, manifest.with_extension("json.bak"));
                OfflineManifest::default()
            }
        };
        let player = Player::spawn_with(s.clone(), cache);
        player.on_playback_change(tray::wake);
        let audio = player.snapshot();
        player.set_volume(prefs.volume);
        player.normalize(extra.normalized());
        player.send(PlayerCommand::SkipDjSpeech(extra.skip_dj_speech));
        player.send(PlayerCommand::SetPace(extra.pace.unwrap_or(1.)));
        player.equalizer().configure(extra.eq_config());
        player.send(PlayerCommand::SetOutput(extra.output.clone()));
        player.set_auto_advance(prefs.auto_advance);
        player.set_autoplay(prefs.autoplay);
        player.set_blocked_artists(extra.blocked_artists.clone());
        player.set_transpose(extra.transpose.clone());
        player.set_paces(extra.paces.clone());
        player.set_shuffle(prefs.shuffle);
        player.set_smart_shuffle(prefs.shuffle && prefs.smart_shuffle && !extra.no_smart_shuffle);
        player.set_repeat(match prefs.repeat.as_str() {
            "track" => RepeatMode::Track,
            "context" => RepeatMode::Context,
            _ => RepeatMode::Off,
        });
        let device_id = rustify_core::user_data::stable_device_id();
        let new_id = extra.connect_id != device_id;
        if new_id {
            extra.connect_id = device_id;
        }
        let mut d = Self {
            #[cfg(windows)]
            startup: None,
            #[cfg(windows)]
            setup_child: None,
            dj: Default::default(),
            dj_access: if cfg!(test) {
                Some(true)
            } else {
                cached_access
            },
            connect: connect::Receiver::spawn(
                s,
                jobs.clone(),
                player.clone(),
                extra.connect_id.clone(),
                !extra.no_connect && !cfg!(test),
                extra.private_session(),
            ),
            media: None,
            window_title: String::new(),
            hotkeys: None,
            pace: Default::default(),
            jobs,
            rx,
            waiting: Default::default(),
            player,
            audio: audio.clone(),
            local: audio,
            prefs,
            extra,
            downloads,
            download: None,
            presence: None,
            route: Route::home(),
            pages: Pages::new(),
            loading: HashMap::new(),
            errors: HashMap::new(),
            serial: 0,
            likes: HashSet::new(),
            pending: None,
            art: Art::default(),
            movie: Default::default(),
            mixer: Default::default(),
            friends: Default::default(),
            themes: Default::default(),
            picture: Default::default(),
            updater: Default::default(),
            news: if user_data::OWN_NAME.is_none() { updater::News::startup() } else { None },
            v: View::default(),
            #[cfg(not(feature = "lab"))]
            look: Look::of(skin),
            #[cfg(feature = "lab")]
            look: if skin == Skin::Glass { lab::look() } else { Look::of(skin) },
            #[cfg(feature = "lab")]
            lab: Default::default(),
        };
        d.v.connect = d.connect.snapshot();
        if language_first || discord_migrated || canvas_migrated || new_id || search_history_migrated {
            d.save();
        }
        if !cfg!(test) {
            d.jobs.dj_access();
        }
        if d.extra.own_presence() && !cfg!(test) {
            d.presence = discord::spawn();
            d.v.own_presence = true;
        }
        for r in [
            Route::home(),
            Route::Profile,
            Route::library(),
            Route::item(LIKED),
        ] {
            d.reload(r)
        }
        if restore_for_account(&d.prefs.last_account, &account)
            && !d.prefs.last_track_uri.is_empty()
        {
            let r = if local_files::is_local_uri(&d.prefs.last_track_uri) {
                Some(Route::Files)
            } else {
                Route::link(&d.prefs.last_context_uri)
                    .or_else(|| Route::link(&d.prefs.last_track_uri))
            };
            if let Some(r) = r {
                d.ensure(&r);
                d.v.restore = Some(r)
            }
        }
        if d.extra.skin == Some(Skin::Apple) {
            d.v.pane = d.extra.side_open.unwrap_or_default()
        }
        d.v.history_loading = true;
        d.v.transition = Transition::Reveal;
        d.v.transition_at = -1.;
        d.v.entered = -1.;
        d.jobs.history();
        if user_data::OWN_NAME.is_none() {
            d.updater.check(false)
        }
        d
    }
    pub fn history_items(&self) -> Vec<RecentItem> {
        merge_search_history(
            &self.extra.local_recent,
            &self.v.history_searches,
            &self.extra.hidden_recent,
        )
    }
    pub fn refresh_history(&mut self, now: f64, force: bool) {
        if self.v.history_loading || (!force && now - self.v.history_at < 30.) {
            return;
        }
        self.v.history_loading = true;
        self.v.history_at = now;
        self.jobs.history();
    }
    pub fn remember_history(&mut self, item: RecentItem) {
        if item.uri.is_empty() || local_files::is_local_uri(&item.uri) {
            return;
        }
        self.extra.hidden_recent.retain(|u| u != &item.uri);
        let label = history_label(&item);
        self.extra
            .local_recent
            .retain(|x| x.uri != item.uri && label.as_ref().is_none_or(|l| history_label(x).as_ref() != Some(l)));
        self.extra.local_recent.insert(0, item.clone());
        self.extra.local_recent.truncate(80);
        self.jobs.save_recent_search(item.uri);
        self.save();
    }
    pub fn remove_history_item(&mut self, uri: &str) {
        let label = self
            .v
            .history_searches
            .iter()
            .chain(&self.extra.local_recent)
            .find(|x| x.uri == uri)
            .and_then(history_label);
        let matches = |x: &RecentItem| {
            x.uri == uri
                || label
                    .as_ref()
                    .is_some_and(|l| history_label(x).as_ref() == Some(l))
        };
        let mut removed = Vec::new();
        for x in self
            .v
            .history_searches
            .iter()
            .chain(&self.extra.local_recent)
        {
            if matches(x) && !removed.contains(&x.uri) {
                removed.push(x.uri.clone());
            }
        }
        let before = self.v.history_searches.len() + self.extra.local_recent.len();
        self.v.history_searches.retain(|x| !matches(x));
        self.extra.local_recent.retain(|x| !matches(x));
        let was_search = before != self.v.history_searches.len() + self.extra.local_recent.len();
        self.extra.hide_recent(if removed.is_empty() { vec![uri.to_string()] } else { removed.clone() });
        self.save();
        if was_search {
            self.jobs.remove_recent_searches(if removed.is_empty() {
                vec![uri.to_string()]
            } else {
                removed
            });
        }
    }
    pub fn clear_history(&mut self) {
        let mut search_uris: Vec<String> = self
            .v
            .history_searches
            .iter()
            .chain(&self.extra.local_recent)
            .map(|it| it.uri.clone())
            .collect();
        search_uris.sort();
        search_uris.dedup();
        // The newest comes last, where it stays longest.
        let all = self.history_items().into_iter().rev().map(|it| it.uri).collect();
        self.extra.hide_recent(all);
        self.extra.local_recent.clear();
        self.extra.history.clear();
        self.v.history_searches.clear();
        self.save();
        if !search_uris.is_empty() {
            self.jobs.remove_recent_searches(search_uris);
        }
    }
    pub fn save(&mut self) {
        // Headless playback tests use a muted player and a temporary queue.
        if cfg!(test) {
            return;
        }
        let a = self.player.snapshot();
        let p = &mut self.prefs;
        if self.v.snapshot_ready {
            p.volume = a.volume;
            p.autoplay = a.autoplay;
            if a.context_uri != rustify_core::dj::URI {
                p.shuffle = a.shuffle;
                p.smart_shuffle = a.smart_shuffle;
                p.auto_advance = a.auto_advance;
                p.repeat = format!("{:?}", a.repeat).to_lowercase();
            }
        }
        if let Some(t) = a.now_playing.as_ref().filter(|t| t.narration.is_none()) {
            if !self.jobs.user.is_empty() {
                p.last_account = self.jobs.user.clone();
            }
            (p.last_track_uri, p.last_position_ms) = left_at(&a, t);
            p.last_context_uri = if a.context_uri == rustify_core::dj::URI {
                t.uri.clone()
            } else {
                a.context_uri.clone()
            };
            p.last_context_label = a.context_label.clone();
        }
        self.v.unsaved = user_data::save_preferences(p).is_err();
        if let Ok(bytes) = serde_json::to_vec(&self.extra) {
            let _ = user_data::write_settings(&extras_path(), &bytes);
        }
    }
    pub fn shutdown(&mut self, ctx: &mut Context) {
        // Signing out stops playback but keeps the listening position for the
        // same account, just like closing and reopening the app.
        self.save();
        self.connect.close();
        self.player.stop();
        // It would go on with the old login and the old proxy, and nobody would save its result.
        if let Some(download) = self.download.take() {
            download.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            ctx.toast(Some(Icon::Info), tr("Download canceled"))
        }
        if self.v.export.take().is_some() {
            ctx.toast(Some(Icon::Info), tr("Download canceled"))
        }
        if let Some(p) = self.presence.take() {
            p.clear()
        }
        self.movie.clear(ctx);
        self.art.clear(ctx);
        self.extra.history.clear();
        if let Ok(b) = serde_json::to_vec(&self.extra) {
            let _ = user_data::write_settings(&extras_path(), &b);
        }
    }
    fn check_likes(&mut self, focused: bool) {
        if !self.v.liked_sync.due(Instant::now(), focused, shows_likes(&self.route)) || self.pending.is_some() {
            return;
        }
        let key = Route::item(LIKED);
        if self.loading.contains_key(&key) {
            return;
        }
        if let Some(page) = self.pages.get(&key) {
            self.serial += 1;
            self.v.liked_sync.in_flight = Some(self.serial);
            let requested = std::mem::take(&mut self.v.liked_sync.requested);
            let retry = self.v.liked_sync.failures > 0 && requested;
            self.jobs.refresh_likes(self.serial, page.clone(), retry);
        } else {
            self.reload(key);
        }
    }
    /// Re-reads the open shared playlist while the window has focus. Other pages and
    /// non-shared playlists are not polled.
    fn check_playlist_refresh(&mut self, focused: bool) {
        let shared = match (&self.route, self.pages.get(&self.route).map(AsRef::as_ref)) {
            (Route::Item(_, _), Some(Page::List(l))) if shared_playlist(l) => Some(l.uri.clone()),
            _ => None,
        };
        if !self.v.playlist_sync.due(Instant::now(), focused, shared.as_deref())
            || self.pending.is_some()
            || self.loading.contains_key(&self.route)
        {
            return;
        }
        let Some(uri) = shared else { return };
        self.serial += 1;
        let id = self.serial;
        self.v.playlist_sync.in_flight = Some(id);
        self.jobs.refresh_playlist(uri, id);
    }
    fn accept_playlist_refresh(&mut self, ctx: &mut Context, uri: String, fresh: Arc<Page>) {
        let route = match &self.route {
            Route::Item(u, _) if u == &uri => self.route.clone(),
            _ => return,
        };
        if self.pending.is_some() || self.loading.contains_key(&route) {
            return;
        }
        let Page::List(new) = fresh.as_ref() else { return };
        let changed = matches!(self.pages.get(&route).map(AsRef::as_ref),
            Some(Page::List(old)) if !same_playlist(old, new));
        if !changed {
            return;
        }
        let mut page = fresh;
        if !self.extra.playlist_covers.is_empty() {
            apply_playlist_covers(Arc::make_mut(&mut page), &self.extra.playlist_covers);
        }
        self.pages.insert(route, page);
        self.jobs.playlist_mix(uri);
        ctx.request_repaint();
    }
    /// The library and Liked Songs can arrive in either order. The count belongs
    /// to the same snapshot as the rows and the hearts in the player.
    fn sync_like_count(&mut self) {
        let Some(Page::List(list)) = self.pages.get(&Route::item(LIKED)).map(AsRef::as_ref) else { return };
        let count = Some(list.total_tracks);
        let Some(page) = self.pages.get_mut(&Route::library()) else { return };
        let Page::Library(lib) = page.as_ref() else { return };
        let Some(i) = lib.items.iter().position(|i| i.kind == LibraryKind::LikedSongs && i.count != count) else { return };
        if let Page::Library(lib) = Arc::make_mut(page) {
            lib.items[i].count = count;
            self.v.found = Default::default();
        }
    }
    fn accept_likes(&mut self, page: &Page) {
        if let Page::List(list) = page {
            self.likes = list.tracks.iter().map(|t| t.uri.clone()).collect();
            self.v.moods.asked = None;
        }
    }
    pub fn reload(&mut self, r: Route) {
        if matches!(r, Route::Themes | Route::Theme(_)) {
            return;
        }
        if r == Route::Settings {
            self.jobs.cache(false);
            if self.extra.output.is_some() && self.v.outputs.is_none() {
                self.jobs.outputs();
            }
            self.reload(Route::Profile);
            return;
        }
        if apple::Place::of(&r).is_some() {
            // Made of what is here already, so Spotify is not asked for it.
            self.pages.insert(r, Arc::new(Page::Cards(CardPage::default())));
            return;
        }
        if r.uri() == LIKED {
            self.v.liked_sync.in_flight = None;
            self.v.liked_sync.requested = false;
        }
        self.serial += 1;
        self.errors.remove(&r);
        self.loading.insert(r.clone(), self.serial);
        self.jobs.load(r, self.serial)
    }
    pub fn ensure(&mut self, r: &Route) {
        if !r.is_local()
            && !self.pages.contains_key(r)
            && !self.loading.contains_key(r)
            && !self.errors.contains_key(r)
        {
            self.reload(r.clone())
        }
    }
    pub fn go(&mut self, r: Route) {
        if rustify_core::dj::is_uri(r.uri()) {
            if self.dj.open {
                self.dj.open = false;
                self.dj.editing = false;
                self.v.menu = None;
            } else {
                self.open_dj();
            }
            return;
        }
        if r != self.route {
            // A radio that was asked for on the page before does not take the listener away from this one.
            self.v.radio_seq = self.v.radio_seq.wrapping_add(1);
            self.v.past.push(self.route.clone());
            if self.v.past.len() > 100 {
                self.v.past.remove(0);
            }
            self.v.forward.clear();
            self.switch(r)
        } else {
            self.v.expanded = false;
            self.v.liked_sync.requested |= shows_likes(&r);
            self.uncover(&r)
        }
    }
    /// Closes the lyrics where they lie over the page that opens. In Music the controls of Settings
    /// and Themes reach the edge that the sheet takes, so both close whatever lies there.
    fn uncover(&mut self, r: &Route) {
        let settings = css::apple() && r.is_local();
        if self.v.pane == Pane::Lyrics && css::spotify() || settings {
            self.v.pane = Pane::None;
            // Not sliding away over the settings.
            self.v.pane_at_once = settings
        }
    }
    pub fn switch(&mut self, r: Route) {
        // The page that is left lies under the lyrics or the big player. It does not show up again
        // only to go.
        let covered = self.v.expanded || css::spotify() && self.v.pane == Pane::Lyrics;
        self.v.menu = None;
        self.v.cover_view = None;
        self.v.selecting = false;
        self.v.selected_tracks.clear();
        self.v.selection_uri.clear();
        self.v.selection_anchor = None;
        self.v.apple.line = None;
        self.v.apple.mark = None;
        (self.v.list_look, self.v.list_old) = (None, None);
        if shows_likes(&r) {
            self.v.liked_sync.requested = true;
            // All songs again, and the page that is left keeps its own until it is gone.
            (self.v.moods.on, self.v.moods.asked) = (None, None)
        }
        self.v.people.retain(|_, p| p.known);
        if r == Route::Files {
            // It begins with the downloads on each visit of the Music version.
            if css::apple() {
                self.v.files_tab = 1
            }
        }
        self.v.search_history_open = false;
        self.v.suggest_open = false;
        self.v.editing = false;
        self.v.expanded = false;
        // What it says about itself is short again on each visit.
        self.v.opened.remove(r.uri());
        self.uncover(&r);
        // The field may be gone from the next page, and only it could clear this.
        self.v.searching = false;
        self.v.search_at = None;
        self.v.query = if let Route::Search(q) = &r {
            q.clone()
        } else {
            String::new()
        };
        let old_route = self.route.clone();
        let old_page = self.pages.get(&old_route).cloned();
        if self.v.edit_when_ready.as_deref() != Some(r.uri()) {
            self.v.edit_when_ready = None;
        }
        let transition = self
            .v
            .next_transition
            .take()
            .filter(|t| !covered || match t {
                Transition::None => true,
                // A cover may still fly in from the library.
                Transition::Morph => self.v.cover_morph.as_ref().is_some_and(|m| !m.reverse),
                _ => false,
            })
            .unwrap_or(Transition::Reveal);
        // Music does not slide its pages or fly covers; pages hold and cross-dissolve.
        let transition = match transition {
            Transition::Slide(_) | Transition::SlideX(_) | Transition::Morph if css::apple() => {
                Transition::Reveal
            }
            t => t,
        };
        if !(matches!(transition, Transition::None)
            && matches!((&old_route, &r), (Route::Home(_), Route::Home(_))))
        {
            self.v.home_prev = None;
        }
        self.v.transition = transition;
        self.v.transition_at = -1.;
        self.v.loading_since = None;
        self.v.loading_out_from = 0.;
        self.v.page_in_at = 0.;
        self.v.hero_current = None;
        self.v.hero_stand = None;
        self.v.rendering_old = false;
        if matches!(
            transition,
            Transition::Slide(_) | Transition::SlideX(_) | Transition::Morph | Transition::Unfold
        ) && !covered
        {
            self.v.prev_route = Some(old_route.clone());
            self.v.prev_page = old_page;
        } else if css::apple() && !covered && matches!(transition, Transition::Reveal) {
            // The page that is left stays until the next one is there. One that never came does not
            // take the place of what is still seen.
            if old_page.is_some()
                || old_route.is_local()
                || apple::Place::of(&old_route).is_some()
                || self.v.prev_route.is_none()
            {
                self.v.apple.held = 1.;
                self.v.prev_route = Some(old_route.clone());
                self.v.prev_page = old_page;
            }
        } else {
            self.v.prev_route = None;
            self.v.prev_page = None;
        }
        if !matches!(transition, Transition::Unfold) {
            self.v.flight = None;
        }
        if !matches!(transition, Transition::Morph) {
            self.v.cover_morph = None;
            self.v.morph_back = None;
        }
        if matches!(transition, Transition::Reveal) {
            self.v.entered = -1.;
        }
        if let Some(index) = sidebar_index(&r) {
            self.v.side_index = index;
        }
        if r == Route::Settings {
            self.jobs.cache(false)
        }
        if matches!(r, Route::Library(_)) {
            self.v.library_plays.remove(&r);
            self.v.found[2] = None
        }
        // The way back from there leads to the cards.
        if matches!(r, Route::Theme(_)) {
            self.themes.adjusting = false
        }
        self.ensure(&r);
        self.route = r;
        if matches!(self.route, Route::Recents(_))
            && self.pages.contains_key(&self.route)
            && !self.loading.contains_key(&self.route)
            && !self.errors.contains_key(&self.route)
        {
            let recents = self.route.clone();
            self.reload(recents);
        }
        // Spotify reorders Home's shelves between loads, so reloading it while the
        // listener is away shifts the feed they come back to. Keep the Home they left.
    }
    /// Switching from the sidebar moves the page vertically in the direction
    /// of the sidebar item (`1.0` from below, `-1.0` from above).
    pub fn navigate_side(&mut self, r: Route, index: usize) {
        if r == Route::Themes {
            self.themes.from_top |= std::mem::take(&mut self.themes.adjusting)
        }
        if r == self.route {
            self.v.next_transition = None;
            self.go(r);
            return;
        }
        let old = self.v.side_index;
        let dir = if index > old {
            1.
        } else if index < old {
            -1.
        } else {
            1.
        };
        self.v.side_index = index;
        self.v.next_transition = Some(Transition::Slide(dir));
        self.go(r);
    }
    fn reverse_morph_for(&self, target: &Route, old: &Route) -> Option<CoverMorph> {
        if css::apple() {
            return None;
        }
        let b = self
            .v
            .morph_back
            .as_ref()
            .filter(|b| b.dest == *old && b.origin == *target)?
            .clone();
        let from = self
            .v
            .hero_current
            .as_ref()
            .filter(|(r, _)| *r == *old)
            .map(|(_, r)| *r)
            .or(b.hero)?;
        Some(CoverMorph {
            art: b.art,
            round: [b.round[1], b.round[0]],
            fallback: b.fallback,
            from,
            to: b.card,
            dest_route: target.clone(),
            at: -1.,
            reverse: true,
        })
    }
    fn forward_morph_for(&self, target: &Route, old: &Route) -> Option<CoverMorph> {
        if css::apple() {
            return None;
        }
        let b = self
            .v
            .morph_back
            .as_ref()
            .filter(|b| b.origin == *old && b.dest == *target)?
            .clone();
        Some(CoverMorph {
            art: b.art,
            round: b.round,
            fallback: b.fallback,
            from: b.card,
            to: Rect::default(),
            dest_route: target.clone(),
            at: -1.,
            reverse: false,
        })
    }
    /// The flight between the page `all` with the cards of a shelf and the page `shelf`.
    fn flight(&self, all: &Route, shelf: &Route, back: bool) -> Option<Flight> {
        let Some(Page::Cards(p)) = self.pages.get(all).map(|p| &**p) else { return None };
        let (_, places) = p.from.as_ref().filter(|(r, _)| r == shelf)?;
        Some(Flight { page: all.clone(), title: p.title.clone(), shelf: places.clone(), back })
    }
    pub fn history_back(&mut self) {
        let Some(r) = self.v.past.pop() else {
            return;
        };
        self.v.forward.push(self.route.clone());
        if self.step_artist(&r, false) {
            return;
        }
        let old = self.v.side_index;
        let target = sidebar_index(&r);
        if let Some(index) = target {
            self.v.side_index = index;
        }
        let dir = match target {
            Some(index) if index < old => -1.,
            Some(index) if index > old => 1.,
            _ => -1.,
        };
        let same_home = matches!((&self.route, &r), (Route::Home(_), Route::Home(_)));
        let reverse = self
            .reverse_morph_for(&r, &self.route)
            .filter(|_| !same_home);
        let flight = self.flight(&self.route, &r, true);
        self.v.next_transition = Some(if let Some(m) = reverse {
            self.v.cover_morph = Some(m);
            Transition::Morph
        } else if flight.is_some() {
            self.v.flight = flight;
            Transition::Unfold
        } else if same_home {
            Transition::SlideX(-1.)
        } else {
            Transition::Slide(dir)
        });
        self.switch(r);
    }
    pub fn history_forward(&mut self) {
        let Some(r) = self.v.forward.pop() else {
            return;
        };
        self.v.past.push(self.route.clone());
        if self.step_artist(&r, true) {
            return;
        }
        let old = self.v.side_index;
        let target = sidebar_index(&r);
        if let Some(index) = target {
            self.v.side_index = index;
        }
        let dir = match target {
            Some(index) if index < old => -1.,
            Some(index) if index > old => 1.,
            _ => 1.,
        };
        let same_home = matches!((&self.route, &r), (Route::Home(_), Route::Home(_)));
        let forward = self
            .forward_morph_for(&r, &self.route)
            .filter(|_| !same_home);
        let flight = self.flight(&r, &self.route, false);
        self.v.next_transition = Some(if let Some(m) = forward {
            self.v.cover_morph = Some(m);
            Transition::Morph
        } else if flight.is_some() {
            self.v.flight = flight;
            Transition::Unfold
        } else if same_home {
            Transition::SlideX(1.)
        } else {
            Transition::Slide(dir)
        });
        self.switch(r);
    }
    pub fn open(&mut self, ctx: &mut Context, u: &str) {
        if rustify_core::dj::is_uri(u) {
            self.toggle_dj(ctx);
        } else if let Some(r) = Route::link(u) {
            self.go(r)
        } else if u == LOCAL {
            self.go_local()
        } else {
            ctx.toast(
                Some(Icon::Info),
                tr("This link isn’t available in the catalog"),
            )
        }
    }
    /// Moves a list that starts to play to the front of Recents.
    fn touch_library(&mut self) {
        if self.audio.is_playing() && self.audio.context_uri != self.v.library_last {
            self.v.library_last = self.audio.context_uri.clone();
            self.v.library_played.insert(self.v.library_last.clone(), iso(now_ms()));
            self.mark_played()
        }
    }
    /// Spotify may not know yet what has just played, so every load of the library is told again.
    fn mark_played(&mut self) {
        let Some(page) = self.pages.get_mut(&Route::library()).filter(|_| !self.v.library_played.is_empty()) else { return };
        if let Page::Library(l) = Arc::make_mut(page) {
            for i in &mut l.items {
                let at = library::item_route(i).and_then(|r| self.v.library_played.get(r.uri()));
                if let Some(at) = at.filter(|at| **at > i.played_at) {
                    i.played_at = at.clone()
                }
            }
        }
    }
    pub fn library(&self) -> &[LibraryItem] {
        match self.pages.get(&Route::library()).map(AsRef::as_ref) {
            Some(Page::Library(l)) => &l.items,
            _ => &[],
        }
    }
    pub fn saved(&self, u: &str) -> bool {
        if let Some(value) = self.v.membership.get(u) {
            return *value;
        }
        if u.starts_with("spotify:track:") {
            self.likes.contains(u)
        } else {
            self.pages.iter().any(|(r, p)| {
                matches!(r, Route::Library(_))
                    && matches!(p.as_ref(),Page::Library(l) if l.items.iter().any(|i|i.uri==u))
            })
        }
    }
    /// Asks once what can be done with a listener, before the menu on their page is opened.
    pub fn know_person(&mut self, username: &str) {
        if !self.v.people.contains_key(username) {
            self.v.people.insert(username.into(), Person::default());
            self.jobs.person(username.into())
        }
    }
    fn person_changed(&mut self, ctx: &mut Context, username: String, name: &str, change: PersonChange, done: bool) {
        if !done {
            return ctx.toast(Some(Icon::Warning), tr("Couldn’t save changes. Refreshing from Spotify."));
        }
        let person = self.v.people.entry(username.clone()).or_default();
        let name = &[("name", name)];
        match change {
            PersonChange::Hide(hide) => {
                person.hidden = Some(hide);
                ctx.toast(Some(Icon::Info), if hide { tf("{name}’s activity is hidden.", name) } else { tf("{name}’s activity will be shown in your feed when they’re sharing.", name) })
            }
            PersonChange::Block(block) => {
                person.blocked = block;
                ctx.toast(Some(Icon::Info), if block { tr("You have blocked this account.") } else { tr("You have unblocked this account.") });
                // They no longer follow each other.
                let gone: Vec<Route> = self.pages.iter().filter(|(_, p)| matches!(&***p, Page::User(u) if u.username == username)).map(|(r, _)| r.clone()).collect();
                for r in gone {
                    self.reload(r)
                }
            }
        }
    }
    pub fn artist_blocked(&self, uri: &str) -> bool {
        self.extra.blocked_artists.iter().any(|u| u == uri)
    }
    pub fn track_blocked(&self, track: &Track) -> bool {
        track.artists.iter().any(|a| self.artist_blocked(&a.uri))
    }
    pub fn sleep_status(&self) -> Option<String> {
        match self.v.sleep.as_ref()? {
            SleepTimer::Minutes { until, .. } => {
                let secs = until
                    .saturating_duration_since(Instant::now())
                    .as_secs()
                    .max(1);
                Some(format!("{}:{:02}", secs / 60, secs % 60))
            }
            SleepTimer::EndOfTrack { .. } => Some(tr("End of track").into()),
        }
    }
    pub fn set_sleep_minutes(&mut self, ctx: &mut Context, minutes: u64) {
        let until = Instant::now() + Duration::from_secs(minutes * 60);
        self.v.sleep = Some(SleepTimer::Minutes { until, minutes });
        ctx.toast(
            Some(Icon::Sleep),
            &tf(
                "Sleep timer set for {count} minutes",
                &[("count", &minutes.to_string())],
            ),
        );
        ctx.request_repaint();
    }
    pub fn set_sleep_end_of_track(&mut self, ctx: &mut Context) {
        let Some(uri) = self.audio.now_playing.as_ref().map(|t| t.uri.clone()) else {
            ctx.toast(Some(Icon::Info), tr("Nothing is playing."));
            return;
        };
        self.v.sleep_finished = self.v.connect_remote.is_empty().then_some(self.audio.finished_serial);
        self.v.sleep = Some(SleepTimer::EndOfTrack { uri });
        ctx.toast(
            Some(Icon::Sleep),
            tr("Sleep timer set for the end of this track"),
        );
        ctx.request_repaint();
    }
    pub fn clear_sleep(&mut self, ctx: Option<&mut Context>) {
        self.v.sleep = None;
        if let Some(c) = ctx {
            c.toast(Some(Icon::Sleep), tr("Sleep timer turned off"));
            c.request_repaint();
        }
    }
    pub fn remote_target(&self) -> Option<&str> {
        (!self.v.connect_remote.is_empty()).then_some(self.v.connect_remote.as_str())
    }
    pub fn remote_ab_active(&self) -> bool {
        self.v.remote_ab.markers() != rustify_player::AbRepeat::Off
    }

    /// The hidden/minimized app has no frame Context. Use a non-consuming
    /// current Connect snapshot so visible-mode error notifications aren't lost.
    pub fn poll_remote_ab_minimized(&mut self, local: &PlayerState) {
        if !self.remote_ab_active() { return; }
        let state = self.connect.snapshot();
        let device = if !self.extra.no_connect && !local.is_playing() && !local.audio_loading
            && self.v.connect_pending.is_none()
        {
            state.cluster.as_ref().filter(|c| c.active_is_remote(&self.extra.connect_id))
                .map(|c| c.active_device_id.as_str())
        } else { None };
        if let Some((key, ms)) = self.v.remote_ab.tick(&state, device, now_ms(), Instant::now()) {
            let receipt = self.connect.seek_ab(key, ms);
            self.v.remote_ab.requested(receipt, Instant::now(), ms);
        }
    }

    fn active_remote_id(&self, local: &PlayerState) -> Option<String> {
        active_remote_id_in(&self.extra.connect_id, self.extra.no_connect, &self.v.connect, local)
    }
    fn pause_active(&mut self) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            self.connect.set_paused(&id, true);
        } else {
            self.player.send(PlayerCommand::SetPaused(true));
        }
    }
    pub fn seek_active(&mut self, ms: u64) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            if self.v.remote_ab.markers() != rustify_player::AbRepeat::Off {
                let key = connect::AbKey::current(&self.v.connect, &id);
                if let Some((key, target)) = self.v.remote_ab.seek(key, ms) {
                    let receipt = self.connect.seek_ab(key, target);
                    self.v.remote_ab.requested(receipt, Instant::now(), target);
                }
            } else {
                self.connect.seek(&id, ms);
            }
        } else {
            self.player.seek_ms(ms);
        }
    }
    /// Seeks `by` milliseconds from here, or from the last target while presses follow each other:
    /// the player reports its position late, and another device much later. Runs every frame, with
    /// 0 when nothing was pressed.
    pub fn seek_by(&mut self, ctx: &mut Context, by: i64) {
        let duration = self.audio.duration_ms;
        let Some(song) = self.audio.now_playing.as_ref().map(|t| &t.uri).filter(|_| duration > 0) else { return };
        let id = Id::new("seek-run");
        let mut run: SeekRun = ctx.take(id);
        if run.song != *song || ctx.time - run.at > 2. {
            if by == 0 {
                return;
            }
            run = SeekRun { song: song.clone(), to: self.audio.position_ms, at: ctx.time, sent: f64::NEG_INFINITY, waits: false }
        }
        if by != 0 {
            let played = if self.audio.is_playing() { ((ctx.time - run.at) * 1000. * self.audio.speed() as f64) as u64 } else { 0 };
            run.to = seek_target(run.to + played, by, duration);
            run.at = ctx.time;
            run.waits = true
        }
        // Whatever else was pressed may move the song too.
        let over = by == 0 && (ctx.input.pressed || !ctx.input.keys.is_empty());
        // Another device takes one request after the other, and Spotify limits how many.
        if run.waits && (over || self.remote_target().is_none() || ctx.time - run.sent >= 0.2) {
            self.seek_active(run.to);
            run.sent = ctx.time;
            run.waits = false
        }
        if run.waits {
            ctx.request_repaint_after(Duration::from_millis(200))
        }
        if !over {
            ctx.set(id, run)
        }
    }
    pub fn set_volume_active(&mut self, volume: f32) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            let locked = self
                .v
                .connect
                .cluster
                .as_ref()
                .and_then(|c| c.active())
                .is_some_and(|d| d.id == id && d.disable_volume);
            if !locked {
                self.connect.set_volume(&id, volume);
            }
        } else {
            self.player.set_volume(volume);
        }
    }
    /// Off, shuffle, Smart Shuffle and off again. Another device only has the first two, and so has this
    /// one if the listener wants it.
    pub fn toggle_shuffle_active(&mut self) {
        let smart = !self.extra.no_smart_shuffle && self.remote_target().is_none();
        if smart && self.audio.shuffle && !self.audio.smart_shuffle {
            self.player.set_smart_shuffle(true)
        } else {
            self.set_shuffle_active(!self.audio.shuffle)
        }
    }
    /// Symbol and name of the button for that. `on` is whether it belongs to what plays.
    pub fn shuffle_look(&self, on: bool) -> (Icon, &'static str) {
        if on && self.audio.smart_shuffle { (Icon::SmartShuffle, tr("Smart Shuffle")) } else { (Icon::Shuffle, tr("Shuffle")) }
    }
    pub fn set_shuffle_active(&mut self, on: bool) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            self.connect.set_shuffle(&id, on);
        } else if on && css::spotify() && self.mixes(&self.audio.context_uri) {
            self.mixer.confirm = Some(mixer::MixAction::Shuffle);
        } else {
            self.player.set_shuffle(on);
        }
    }
    pub fn set_repeat_active(&mut self, mode: RepeatMode) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            self.connect
                .set_repeat(&id, mode == RepeatMode::Track, mode == RepeatMode::Context);
        } else {
            self.player.set_repeat(mode);
        }
    }
    pub fn cycle_repeat_active(&mut self) {
        let mode = match self.audio.repeat {
            RepeatMode::Off => RepeatMode::Context,
            RepeatMode::Context => RepeatMode::Track,
            RepeatMode::Track => RepeatMode::Off,
        };
        self.set_repeat_active(mode);
    }
    pub fn queue_track_active(&mut self, track: &Track, next: bool) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            self.connect.queue(&id, &track.uri, next);
        } else if next {
            self.player.play_next(track.clone());
        } else {
            self.player.add_to_queue(track.clone());
        }
    }
    pub fn connect_transfer(&mut self, ctx: &mut Context, from: &str, to: &str, paused: bool) {
        if !self.v.connect.connected {
            ctx.toast(Some(Icon::Warning), tr("Spotify Connect is offline."));
            return;
        }
        if from.is_empty() || to.is_empty() || from == to {
            return;
        }
        self.v.remote_ab.clear();
        self.v.connect_pending = Some((to.into(), ctx.time));
        self.connect.transfer(from, to, paused);
        ctx.request_repaint();
    }
    fn build_remote_state(
        &self,
        cluster: &connect::ClusterView,
        local: &PlayerState,
        now: u64,
    ) -> PlayerState {
        let remote = &cluster.player;
        let device = cluster.active();
        let cache = &self.v.remote_tracks;
        let track_for = |rt: &connect::RemoteTrackView, duration_ms: u64| {
            cache
                .get(&rt.uri)
                .cloned()
                .unwrap_or_else(|| remote_track_fallback(rt, duration_ms))
        };
        let duration = if remote.duration_ms > 0 {
            remote.duration_ms as u64
        } else {
            track_for(&remote.track, 0).duration_ms
        };
        let mut now_playing = if remote.track.uri.is_empty() {
            None
        } else {
            Some(track_for(&remote.track, duration))
        };
        if let Some(t) = now_playing.as_mut() {
            if t.duration_ms == 0 {
                t.duration_ms = duration;
            }
        }
        let upcoming: Vec<rustify_player::UpcomingItem> = remote
            .next
            .iter()
            .take(64)
            .enumerate()
            .map(|(i, rt)| {
                let track = track_for(rt, 0);
                let source = match rt.provider.as_str() {
                    "queue" => rustify_player::UpcomingSource::UserQueue(i),
                    "autoplay" => rustify_player::UpcomingSource::Autoplay(i),
                    _ => rustify_player::UpcomingSource::Context(i),
                };
                rustify_player::UpcomingItem { source, track }
            })
            .collect();
        let context_label = remote
            .context_metadata
            .get("context_description")
            .or_else(|| remote.context_metadata.get("context_title"))
            .or_else(|| remote.page_metadata.get("context_description"))
            .cloned()
            .or_else(|| {
                match self
                    .pages
                    .get(&Route::item(&remote.context_uri))
                    .map(AsRef::as_ref)
                {
                    Some(Page::List(p)) => Some(item_title(&p.uri, &p.title).to_owned()),
                    Some(Page::Album(a)) => Some(a.title.clone()),
                    Some(Page::Artist(a)) => Some(a.name.clone()),
                    Some(Page::Show(s, _)) => Some(s.show.name.clone()),
                    Some(Page::Track(t)) => Some(t.title.clone()),
                    _ => None,
                }
            })
            .or_else(|| {
                device.map(|d| {
                    if d.is_self {
                        tr("This computer").into()
                    } else {
                        tf("Playing on {device}", &[("device", self.extra.device_name(d))])
                    }
                })
            })
            .unwrap_or_else(|| tr("Connect").into());
        let mut volume = device.map(|d| d.volume()).unwrap_or(local.volume);
        if let Some(rv) = &self.v.connect_volume {
            if Some(rv.target.as_str()) == device.map(|d| d.id.as_str()) {
                volume = rv.value;
            }
        }
        let mut state = PlayerState::default();
        state.now_playing = now_playing;
        state.context_uri = remote.context_uri.clone();
        state.context_label = context_label;
        state.context_len = remote.index_track as usize + 1 + upcoming.len();
        state.context_revision = cluster.changed_timestamp_ms.max(0) as u64;
        state.context_index = remote.index_track as usize;
        state.shuffle = remote.shuffle;
        state.repeat = if remote.repeat_track {
            RepeatMode::Track
        } else if remote.repeat_context {
            RepeatMode::Context
        } else {
            RepeatMode::Off
        };
        state.auto_advance = local.auto_advance;
        state.autoplay = local.autoplay;
        state.audio_loading = remote.is_buffering;
        state.playing = remote.is_active_playing() && state.now_playing.is_some();
        state.paused = remote.is_paused;
        state.position_ms = remote.position_at(now);
        state.duration_ms = duration;
        state.ab_repeat_available = connect::AbKey::current(&self.v.connect, &cluster.active_device_id).is_some();
        if state.ab_repeat_available {
            state.ab_repeat = self.v.remote_ab.markers();
        }
        state.volume = volume.clamp(0., 1.);
        state.error_serial = local.error_serial;
        state.format_label.clear();
        state.upcoming = Arc::new(upcoming);
        state
    }
    fn sync_connect(&mut self, ctx: &mut Context) {
        if let Some(snapshot) = self.connect.changed() {
            let error_changed = snapshot.error_seq != self.v.connect.error_seq;
            let error = snapshot.error.clone();
            self.v.connect = snapshot;
            if error_changed {
                if let Some(message) = error {
                    // One message is enough: what is refused once is refused for a while.
                    let quiet = if message == "Rate limited" { 60. } else { 6. };
                    let said = self.v.connect_said.as_ref().is_some_and(|(m, at)| *m == message && ctx.time - at < quiet);
                    if !said {
                        ctx.toast(Some(Icon::Warning), connect_toast(&message));
                        self.v.connect_said = Some((message, ctx.time))
                    }
                }
            }
        }
        let mut send_volume = None;
        if let Some(rv) = self.v.connect_volume.as_mut() {
            if ctx.time - rv.changed_at > 1.2 {
                self.v.connect_volume = None;
            } else if rv.sent != Some(rv.value) {
                rv.sent = Some(rv.value);
                send_volume = Some((rv.target.clone(), rv.value));
            }
        }
        if let Some((target, value)) = send_volume {
            let locked = self
                .v
                .connect
                .cluster
                .as_ref()
                .and_then(|c| c.device(&target))
                .is_some_and(|d| d.disable_volume);
            if !locked {
                self.connect.set_volume(&target, value);
            } else {
                self.v.connect_volume = None;
            }
        }
        if let Some((target, at)) = self.v.connect_pending.clone() {
            let active = self
                .v
                .connect
                .cluster
                .as_ref()
                .map(|c| c.active_device_id.as_str())
                .unwrap_or_default();
            if active == target || ctx.time - at > 8. {
                self.v.connect_pending = None;
            }
        }
        if !self.extra.no_connect && self.v.connect.enabled && self.v.connect.connected {
            if let Some(cluster) = self.v.connect.cluster.clone() {
                if cluster.active_is_remote(&self.extra.connect_id) {
                    let current = cluster.player.track.uri.as_str();
                    if current.starts_with("spotify:track:")
                        && cluster.player.duration_ms <= 10 * 60 * 1000
                        && self.v.connect_prefetched != current
                    {
                        self.v.connect_prefetched = current.to_string();
                        self.player.prefetch(current);
                    }
                    let uris: Vec<String> = std::iter::once(&cluster.player.track)
                        .chain(cluster.player.next.iter())
                        .take(24)
                        .map(|rt| rt.uri.clone())
                        .filter(|u| {
                            (u.starts_with("spotify:track:") || u.starts_with("spotify:episode:"))
                                && !self.v.remote_tracks.contains_key(u)
                                && !self.v.connect_fetching.contains(u)
                                && self.v.connect_track_due(u, ctx.time)
                        })
                        .collect();
                    if !uris.is_empty() && ctx.time - self.v.connect_fetch_at >= 0.8 {
                        self.v.connect_fetch_at = ctx.time;
                        for uri in &uris {
                            self.v.connect_fetching.insert(uri.clone());
                        }
                        self.jobs.connect_tracks(uris);
                    }
                }
            }
        }
    }
    pub fn sleep_poll(&mut self, ctx: Option<&mut Context>) {
        let Some(timer) = self.v.sleep.take() else {
            return;
        };
        let mut ended = false;
        match timer {
            SleepTimer::Minutes { until, minutes } => {
                match minute_timer(Instant::now(), until, &self.audio) {
                    MinuteTimer::Waiting => self.v.sleep = Some(SleepTimer::Minutes { until, minutes }),
                    MinuteTimer::Pause => {
                        self.pause_active();
                        ended = true;
                    }
                    MinuteTimer::Done => ended = true,
                }
            }
            SleepTimer::EndOfTrack { uri } => {
                let now_uri = self.audio.now_playing.as_ref().map(|t| t.uri.clone());
                let finished = self.v.connect_remote.is_empty().then_some(self.audio.finished_serial);
                if track_finished_since(&mut self.v.sleep_finished, finished) {
                    if self.audio.is_on() { self.pause_active() }
                    ended = true;
                } else if now_uri.as_deref() == Some(uri.as_str()) {
                    if self.audio.is_playing()
                        && self.audio.duration_ms > 0
                        && self.audio.position_ms + 900 >= self.audio.duration_ms
                    {
                        self.pause_active();
                        ended = true;
                    } else {
                        self.v.sleep = Some(SleepTimer::EndOfTrack { uri });
                    }
                } else if let Some(new_uri) = now_uri {
                    self.v.sleep = Some(SleepTimer::EndOfTrack { uri: new_uri });
                } else {
                    ended = true;
                }
            }
        }
        if ended {
            if let Some(c) = ctx {
                c.toast(Some(Icon::Sleep), tr("Sleep timer ended"));
                c.request_repaint();
            }
        }
    }
    pub fn check_saved(&mut self, u: &str) {
        // `areEntitiesInLibrary` has no playlists: the library list carries them instead.
        if u.starts_with("spotify:playlist:") {
            return;
        }
        if self.v.begin_membership(u) {
            self.jobs.check_saved(u.into());
        }
    }
    pub fn scan(&mut self) {
        if !self.v.scanning {
            self.v.scanning = true;
            let paths = self.prefs.local_folders.iter().chain(&self.prefs.local_files);
            self.jobs.scan(paths.cloned().collect())
        }
    }
    /// Adds one audio file, unless its folder is scanned anyway.
    pub fn add_file(&mut self, path: &std::path::Path) {
        if self.v.scanning {
            self.v.rescan = true
        }
        if self.prefs.add_local_file(path) {
            self.save()
        }
        self.scan()
    }
    pub fn add_folder(&mut self, path: String) {
        if self.v.scanning {
            self.v.rescan = true
        }
        if self.prefs.add_local_folder(path) {
            self.save()
        }
        self.scan()
    }
    /// Saves a change of the Discord settings. The first one counts at once, more of them in a row
    /// only when the listener has decided: Discord passes on five changes in 20 seconds.
    pub fn discord_changed(&mut self) {
        let now = Instant::now();
        let last = self.v.discord_changed.replace(now);
        let more = last.is_some_and(|at| now - at < DISCORD_SETTLES);
        self.v.discord_due = Some(if more { now + DISCORD_SETTLES } else { now });
        self.save();
    }
    fn apply_discord(&mut self) {
        self.v.own_presence = self.extra.own_presence();
        if !self.v.own_presence {
            // The connection stays, as Discord takes two of them a minute.
            if let Some(p) = self.presence.as_ref().filter(|_| self.v.last_presence.take().is_some()) {
                p.clear()
            }
        } else if self.presence.is_none() {
            self.presence = discord::spawn()
        }
        self.connect.set_private(self.extra.private_session());
    }
    pub fn sync_discord(&mut self) {
        if self.v.discord_due.is_some_and(|at| at <= Instant::now()) {
            self.v.discord_due = None;
            self.apply_discord();
        }
        let Some(p) = self.presence.as_ref().filter(|_| self.v.own_presence) else { return };
        let a = &self.audio;
        // Its timer goes by the clock, whatever the tempo is.
        let by_clock = |ms: u64| (ms as f64 / a.speed() as f64) as u64;
        // Discord can show an elapsed timer even for a timestamp-free Listening activity.
        if let Some(t) = a.now_playing.as_ref().filter(|_| a.playing && !a.paused) {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64
                - by_clock(a.position_ms) as i64;
            if self
                .v
                .last_presence
                .as_ref()
                .is_some_and(|(u, s)| *u == t.uri && (s - stamp).abs() < 1100)
            {
                return;
            }
            self.v.last_presence = Some((t.uri.clone(), stamp));
            let duration = if a.duration_ms > 0 {
                a.duration_ms
            } else {
                t.duration_ms
            };
            p.set(discord::DiscordActivity::for_track(t, by_clock(a.position_ms), by_clock(duration)));
        } else if self.v.last_presence.take().is_some() {
            p.clear()
        }
    }
    pub fn sync_tray(&mut self) {
        let a = &self.audio;
        let tip = match a.now_playing.as_ref().filter(|_| a.playing || a.paused) {
            Some(t) => {
                let artists = t.artist_names.trim();
                if artists.is_empty() {
                    format!("Rustify — {}", t.title)
                } else {
                    format!("Rustify — {} — {}", t.title, artists)
                }
            }
            None => "Rustify".into(),
        };
        tray::status(&tip, a.is_playing());
        let liked = a
            .now_playing
            .as_ref()
            .filter(|t| t.uri.starts_with("spotify:track:") && t.narration.is_none())
            .map(|t| self.saved(&t.uri));
        tray::liked(liked);
    }
    /// On Wayland a covered window may get no draw callbacks. Process transport
    /// events without replacing the state used by the next frame's transition.
    pub fn transport_woken(&mut self) {
        self.player.acknowledge_playback_change();
        self.local = self.player.snapshot();
        self.mix_tick();
        if self.v.starts.as_ref().is_some_and(|s| s.is_over(&self.local, s.at.elapsed())) {
            self.v.starts = None;
        }
        // The frame's cached Connect owner may be stale if the compositor has
        // stopped drawing. A local start or resume must still be published.
        if self.v.starts.is_none() && !self.local.is_playing() && !self.local.audio_loading && !self.extra.no_connect {
            let latest = self.connect.snapshot();
            if active_remote_id_in(&self.extra.connect_id, false, &latest, &self.local).is_some() { return }
        }
        let current = self.with_start(self.local.clone());
        if let Some(media) = &mut self.media {
            self.v.media_error = media.sync(&current).is_err();
        }
        let shown = std::mem::replace(&mut self.audio, current);
        self.sync_discord();
        self.sync_tray();
        self.audio = shown;
    }
    /// `state`, or what it will be as soon as the player begins with what was asked for.
    fn with_start(&self, state: Arc<PlayerState>) -> Arc<PlayerState> {
        self.v.starts.as_ref().map_or(state.clone(), |s| Arc::new(s.over(&state)))
    }
    fn expect_start(&mut self, label: &str, uri: &str, track: &Track) {
        let now = self.player.snapshot();
        self.v.starts = Some(Starts {
            track: track.clone(),
            label: label.to_owned(),
            uri: uri.to_owned(),
            generation: now.playback_generation,
            errors: now.error_serial,
            at: Instant::now(),
        })
    }
    pub fn start(&mut self, label: &str, uri: &str, ts: &[Track], idx: usize) {
        if ts.is_empty() {
            return;
        }
        let tracks: Vec<Track> = if self.extra.blocked_artists.is_empty() {
            ts.to_vec()
        } else {
            ts.iter()
                .filter(|t| !self.track_blocked(t))
                .cloned()
                .collect()
        };
        self.dj.cancel();
        self.v.radio_seq = self.v.radio_seq.wrapping_add(1);
        self.v.remote_ab.clear();
        self.v.started = true;
        self.v.pending_play = None;
        self.v.restore = None;
        if tracks.is_empty() {
            return;
        }
        // By place, not by song: a list may have the same one twice.
        let start = ts.iter().take(idx).filter(|t| !self.track_blocked(t)).count().min(tracks.len() - 1);
        self.expect_start(label, uri, &tracks[start]);
        let first = tracks[start].uri.clone();
        self.player
            .play_context(label.into(), uri.into(), tracks, start);
        self.go_on_from(&first)
    }
    pub fn single(&mut self, t: &Track) {
        if self.track_blocked(t) {
            return;
        }
        self.dj.cancel();
        self.v.radio_seq = self.v.radio_seq.wrapping_add(1);
        self.v.remote_ab.clear();
        self.v.started = true;
        self.v.pending_play = None;
        self.v.restore = None;
        self.expect_start("Single", "", t);
        self.player.play_track(t.clone());
        self.go_on_from(&t.uri)
    }
    pub fn choose_playlist_cover(&mut self, ctx: &mut Context, uri: &str) {
        if self.can_pick(ctx) {
            self.jobs.pick_cover(uri.into())
        }
    }

    /// Says what is missing when there is no file dialog.
    pub fn can_pick(&self, ctx: &mut Context) -> bool {
        let can = native::can_pick();
        if !can {
            ctx.toast(Some(Icon::Warning), tr("Install zenity or kdialog to choose files."))
        }
        can
    }

    pub fn set_playlist_cover(&mut self, ctx: &mut Context, uri: &str, source: Option<&str>) {
        if !uri.starts_with("spotify:") {
            return;
        }
        let covers = user_data::data_dir().join("covers");
        let remove_old = |old: String, covers: &std::path::Path| {
            use std::path::Component;
            let path = PathBuf::from(old);
            if path.starts_with(covers)
                && path.components().all(|c| !matches!(c, Component::ParentDir))
            {
                let _ = std::fs::remove_file(path);
            }
        };
        if let Some(source) = source {
            use std::hash::{Hash, Hasher};
            use std::io::Cursor;
            use std::time::{SystemTime, UNIX_EPOCH};
            let bytes = match std::fs::read(source) {
                Ok(bytes) if !bytes.is_empty() && bytes.len() <= 8 * 1024 * 1024 => bytes,
                _ => {
                    ctx.toast(Some(Icon::Warning), tr("Couldn't use this image"));
                    return;
                }
            };
            let valid = image::ImageReader::new(Cursor::new(&bytes))
                .with_guessed_format()
                .ok()
                .is_some_and(|mut reader| {
                    let mut limits = image::Limits::default();
                    limits.max_image_width = Some(4096);
                    limits.max_image_height = Some(4096);
                    limits.max_alloc = Some(64 * 1024 * 1024);
                    reader.limits(limits);
                    reader.decode().is_ok()
                });
            if !valid {
                ctx.toast(Some(Icon::Warning), tr("Couldn't use this image"));
                return;
            }
            if std::fs::create_dir_all(&covers).is_err() {
                ctx.toast(Some(Icon::Warning), tr("Couldn't use this image"));
                return;
            }
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            uri.hash(&mut hasher);
            let path = covers.join(format!("{:016x}-{stamp}.img", hasher.finish()));
            if std::fs::write(&path, &bytes).is_err() {
                ctx.toast(Some(Icon::Warning), tr("Couldn't use this image"));
                return;
            }
            if let Some(old) = self.extra
                .playlist_covers
                .insert(uri.to_owned(), path.to_string_lossy().into_owned())
            {
                remove_old(old, &covers);
            }
        } else if let Some(old) = self.extra.playlist_covers.remove(uri) {
            remove_old(old, &covers);
        }
        let had_library = self.pages.contains_key(&Route::library());
        self.v.found = Default::default();
        self.pages.clear();
        self.loading.clear();
        self.v.liked_sync = LikedSync::default();
        self.v.playlist_sync = PlaylistSync::default();
        self.errors.clear();
        if had_library {
            self.reload(Route::library());
        }
        let current = self.route.clone();
        if !current.is_local() {
            self.ensure(&current);
        }
        self.save();
        ctx.request_repaint();
    }

    pub fn play_route(&mut self, ctx: &mut Context, r: Route) {
        // A pressed play button picks from DJ; opening the card only opens the menu.
        if rustify_core::dj::is_uri(r.uri()) {
            if self.dj_access == Some(true) {
                self.open_dj();
                self.dj_pick(ctx);
            } else {
                self.open_dj_checked(ctx);
            }
            return;
        }
        // A genre is no list itself.
        let list = self.pages.get(&r).and_then(|p| p.first_list()).and_then(Route::link);
        let r = list.unwrap_or(r);
        // The second press of a double click.
        if self.v.recent_start.as_ref().is_some_and(|(uri, at)| uri == r.uri() && ctx.time - *at < 0.45) {
            return;
        }
        self.dj.cancel();
        // Its button says Pause while the page loads.
        if self.v.pending_play.as_ref() == Some(&r) {
            self.v.pending_play = None;
            return;
        }
        if self.audio.is_context_active(r.uri()) && self.audio.error.is_none() {
            self.toggle();
            return;
        }
        self.v.recent_start = Some((r.uri().to_owned(), ctx.time));
        self.v.restore = None;
        self.v.pending_play = Some(r.clone());
        if self.errors.contains_key(&r) {
            self.reload(r.clone())
        } else {
            self.ensure(&r)
        }
        self.resolve(ctx)
    }
    /// Opens the radio of an artist or a song, which is a playlist of Spotify.
    pub fn open_radio(&mut self, seed: &str) {
        match self.v.radios.get(seed).cloned() {
            Some(list) => self.go(Route::item(&list)),
            None => {
                self.v.radio_seq = self.v.radio_seq.wrapping_add(1);
                self.jobs.radio(seed.to_owned(), self.v.radio_seq)
            }
        }
    }
    pub fn toggle(&mut self) {
        self.v.starts = None;
        // What waits for its page has not begun yet, so there is only the song before it to stop.
        if self.v.pending_play.take().is_some() && !self.audio.is_on() {
            return;
        }
        if let Some(id) = self.remote_target().map(str::to_owned) {
            let pause = self.audio.is_on();
            self.connect.set_paused(&id, pause);
            return;
        }
        if self.audio.now_playing.is_some() {
            self.player.toggle_pause()
        } else if let Some(p) = self.pages.get(&Route::item(LIKED)).cloned() {
            if let Page::List(l) = p.as_ref() {
                let ts = self.playlist_tracks_ordered(l);
                self.start(&l.title, &l.uri, &ts, 0)
            } else if let Some((l, u, ts)) = p.playback() {
                self.start(l, u, ts, 0)
            }
        }
    }
    fn resolve(&mut self, ctx: &mut Context) {
        if self.v.restore.is_some() && self.player.snapshot().now_playing.is_some() {
            self.v.restore = None;
        }
        let restore = self.v.restore.is_some() && !self.v.started;
        let Some(r) = self
            .v
            .pending_play
            .clone()
            .or_else(|| self.v.restore.clone())
        else {
            return;
        };
        if self.loading.contains_key(&r) {
            return;
        }
        self.v.pending_play = None;
        self.v.restore = None;
        let p = self.pages.get(&r).cloned();
        if let Some(list) = p.as_deref().and_then(Page::first_list) {
            // It may have been playing before anyone knew that the genre begins with it.
            if !self.playing(list) {
                self.play_route(ctx, r)
            }
            return;
        }
        let data = match p.as_deref() {
            Some(Page::List(l)) => Some((
                l.title.clone(),
                l.uri.clone(),
                self.playlist_tracks_ordered(l),
            )),
            Some(Page::Episode(e)) => {
                let t = e.as_track();
                Some((t.title.clone(), t.uri.clone(), vec![t]))
            }
            Some(other) => other
                .playback()
                .map(|(l, u, ts)| (l.to_string(), u.to_string(), ts.to_vec())),
            None => None,
        };
        if restore {
            if let Some((_, _, ts)) = data.as_ref() {
                if let Some(idx) = ts.iter().position(|t| t.uri == self.prefs.last_track_uri) {
                    let position_ms = self.prefs.last_position_ms.min(ts[idx].duration_ms);
                    let (label, uri, ts) = data.expect("checked above");
                    self.player.send(PlayerCommand::Restore {
                        label,
                        uri,
                        tracks: ts,
                        index: idx,
                        position_ms,
                        volume: self.prefs.volume,
                    });
                    return;
                }
            }
            if let Some(other) = Route::link(&self.prefs.last_track_uri).filter(|k| *k != r) {
                self.ensure(&other);
                self.v.restore = Some(other)
            }
        } else if let Some((l, u, ts)) = data.filter(|x| !x.2.is_empty()) {
            self.start(&l, &u, &ts, 0)
        } else {
            ctx.toast(
                Some(Icon::Info),
                self.errors
                    .get(&r)
                    .copied()
                    .unwrap_or(tr("No audio available for this item")),
            )
        }
    }
    /// Pictures are as large as they are shown, and would wait in memory for a window that is closed.
    pub fn drop_pictures(&mut self) {
        if !self.art.away {
            return;
        }
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Event::Art(url, ..) => self.art.forget(&url),
                event => self.waiting.push_back(event),
            }
        }
    }
    pub fn tick(&mut self, ctx: &mut Context) {
        self.art.away = false;
        self.themes_tick(ctx);
        #[cfg(windows)]
        setup::handoff(ctx, &mut self.setup_child);
        if self.v.loading_since.is_none() && self.loading.contains_key(&self.route) {
            self.v.loading_since = Some(ctx.time);
        }
        self.sync_connect(ctx);
        let local = self.player.snapshot();
        self.local = local.clone();
        self.mix_tick();
        if self.v.starts.as_ref().is_some_and(|s| s.is_over(&local, s.at.elapsed())) {
            self.v.starts = None
        }
        // What starts now plays here.
        let remote_id = self.active_remote_id(local.as_ref()).filter(|_| self.v.starts.is_none());
        if remote_id.is_some() && self.v.connect_remote.is_empty() && local.ab_repeat != rustify_player::AbRepeat::Off {
            self.player.send(PlayerCommand::SetAbRepeat {
                generation: local.playback_generation,
                action: rustify_player::AbRepeatAction::Clear,
            });
        }
        self.v.connect_remote = remote_id.unwrap_or_default();
        // Poll at most one guarded remote seek; never dispatch during transfer.
        let ab_device = if self.v.connect_pending.is_none() && !self.v.connect_remote.is_empty() {
            Some(self.v.connect_remote.as_str())
        } else { None };
        if let Some((key, ms)) = self.v.remote_ab.tick(&self.v.connect, ab_device, now_ms(), Instant::now()) {
            let receipt = self.connect.seek_ab(key, ms);
            self.v.remote_ab.requested(receipt, Instant::now(), ms);
        }
        let display = if !self.v.connect_remote.is_empty() {
            if let Some(cluster) = self.v.connect.cluster.as_ref() {
                Arc::new(self.build_remote_state(cluster, local.as_ref(), now_ms()))
            } else {
                local.clone()
            }
        } else {
            local.clone()
        };
        let display = self.with_start(display);
        self.track_transition(ctx, &display);
        self.audio = display;
        self.touch_library();
        self.remember_played();
        self.remember_heard();
        self.dj_tick(ctx);
        self.friends_tick(ctx);
        self.sleep_poll(Some(ctx));
        ctx.quality = if self.extra.eco || self.pace.simple() && !self.extra.no_tune {
            Quality::Low
        } else {
            Quality::Reduced
        };
        ctx.theme.reduce_motion = self.extra.reduce;
        for _ in 0..10 {
            let Some(evt) = self.waiting.pop_front().or_else(|| self.rx.try_recv().ok()) else { break };
            match evt {
                Event::Outputs(list) => self.v.outputs = Some(list),
                Event::Account(plan, market) => {
                    self.v.plan = plan;
                    self.v.market = market;
                    if self.dj_access != Some(true) && !cfg!(test) {
                        self.jobs.dj_access()
                    }
                }
                Event::Friends(request, result) => self.friends_loaded(request, result),
                Event::PlaylistMix(uri, Ok(mix)) => {
                    if self.apply_playlist_mix(&uri, mix) {
                        ctx.request_repaint();
                    }
                }
                Event::PlaylistMix(_, Err(_)) => (),
                Event::DjAccess(value) => {
                    if let Some(allowed) = value {
                        self.set_dj_access(allowed);
                    }
                }
                Event::Saved(u, value) => self.v.finish_membership(u, value),
                Event::SearchMore(r, group, offset, result) => {
                    let key = (r, group);
                    self.v.search_loading.remove(&key);
                    match result {
                        Ok(more) => {
                            // Skip a reply for a page that was loaded again since.
                            if let Some(page) = self.pages.get_mut(&key.0).filter(|p| {
                                matches!(p.as_ref(), Page::Search(s)
                                    if s.next.get(&group) == Some(&offset))
                            }) {
                                let page = Arc::make_mut(page);
                                if let Page::Search(s) = page {
                                    s.extend(group, more);
                                    if group == SearchGroup::Playlists && !self.extra.playlist_covers.is_empty() {
                                        apply_playlist_covers(page, &self.extra.playlist_covers);
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            self.v.search_errors.insert(key, e);
                        }
                    }
                    ctx.request_repaint();
                }
                Event::Likes(id, result) => {
                    if !self.v.liked_sync.accept(id, result.is_ok()) {
                        continue;
                    }
                    if let Ok(Some(page)) = result {
                        self.accept_likes(&page);
                        self.pages.insert(Route::item(LIKED), page);
                        self.sync_like_count();
                    }
                }
                Event::PlaylistRefresh(uri, id, result) => {
                    if !self.v.playlist_sync.accept(&uri, id, result.is_ok()) {
                        continue;
                    }
                    if let Ok(page) = result {
                        self.accept_playlist_refresh(ctx, uri, page);
                    }
                }
                Event::Page(r, id, result) => {
                    if self.loading.get(&r) != Some(&id) {
                        continue;
                    }
                    self.loading.remove(&r);
                    if r.uri() == LIKED {
                        self.v.liked_sync.finished(result.is_ok());
                    }
                    match result {
                        Ok(p) => {
                            if r == self.route && self.pages.contains_key(&r) && matches!(r, Route::Home(_)) {
                                self.v.loading_since = None;
                                continue;
                            }
                            if matches!(
                                p.as_ref(),
                                Page::Artist(_)
                                    | Page::Album(_)
                                    | Page::Show(..)
                                    | Page::Episode(_)
                            ) {
                                self.check_saved(r.uri())
                            }
                            if let Page::Profile(user) = p.as_ref() {
                                self.art.preload_avatar(ctx, &self.jobs, &user.avatar, self.extra.artwork);
                                if self.jobs.user != user.username && !user.username.is_empty() {
                                    self.jobs.user = user.username.clone();
                                    self.reload(Route::library())
                                }
                            }
                            if r.uri() == LIKED {
                                self.accept_likes(&p);
                            }
                            if self.pages.len() > 32 {
                                // The way back is short: those are the last to go.
                                let near = |k: &Route| self.v.past.iter().rev().chain(self.v.forward.iter().rev()).take(12).any(|r| r == k);
                                self.pages.retain(|k, _| {
                                    *k == self.route
                                        || near(k)
                                        || *k == Route::Profile
                                        || matches!(k, Route::Home(_) | Route::Library(_))
                                        || k.uri() == LIKED
                                        || (matches!(k, Route::Search(_))
                                            && (self.v.past.contains(k)
                                                || self.v.forward.contains(k)))
                                        || Some(k) == self.v.restore.as_ref()
                                        || Some(k) == self.v.pending_play.as_ref()
                                        || self.v.apple.wants.contains(k)
                                });
                            }
                            if self.v.edit_when_ready.as_deref() == Some(r.uri()) && self.route == r
                            {
                                if let Page::List(l) = p.as_ref() {
                                    if l.owner == "You" {
                                        self.popup(
                                            ctx,
                                            menus::Menu::Edit {
                                                uri: l.uri.clone(),
                                                name: l.title.clone(),
                                                desc: l.description.clone(),
                                                original_desc: l.description.clone(),
                                                folder: false,
                                            },
                                        );
                                    }
                                }
                                self.v.edit_when_ready = None;
                            }
                            if r == self.route {
                                if !self.pages.contains_key(&r) {
                                    let out = self.v.loading_since.map_or(0., |t| {
                                        let v = ((ctx.time - t) / SPINNER_FADE).clamp(0., 1.) as f32;
                                        1. - (1. - v).powi(3)
                                    });
                                    self.v.entered = ctx.time;
                                    self.v.page_in_at = ctx.time;
                                    self.v.loading_done = Some(ctx.time);
                                    self.v.loading_out_from = out;
                                }
                                self.v.loading_since = None;
                            }
                            let mut p = p;
                            if let Page::List(l) = p.as_ref() {
                                if self.v.playlist_sync.uri == l.uri {
                                    self.v.playlist_sync.checked = Some(Instant::now());
                                    self.v.playlist_sync.in_flight = None;
                                    self.v.playlist_sync.failures = 0;
                                }
                            }
                            if !self.extra.playlist_covers.is_empty() {
                                apply_playlist_covers(Arc::make_mut(&mut p), &self.extra.playlist_covers);
                            }
                            let facets = if let Page::Home(h) = p.as_ref() {
                                h.chips
                                    .iter()
                                    .filter(|c| !c.id.is_empty())
                                    .map(|c| Route::Home(c.id.clone()))
                                    .collect::<Vec<_>>()
                            } else {
                                Vec::new()
                            };
                            // A search shows folders too, so any of them can change it.
                            let (library, any) = (r == Route::library(), matches!(r, Route::Library(_)));
                            self.learn_heard(&p);
                            // The way back to the shelf that it was opened from.
                            let from = match self.pages.get(&r).map(|p| &**p) {
                                Some(Page::Cards(c)) => c.from.clone(),
                                _ => None,
                            };
                            if from.is_some() {
                                if let Page::Cards(c) = Arc::make_mut(&mut p) {
                                    c.from = from
                                }
                            }
                            let mix_sync = match p.as_ref() {
                                Page::List(l) if l.uri.starts_with("spotify:playlist:") => Some(l.uri.clone()),
                                _ => None,
                            };
                            let update_count = library || r.uri() == LIKED;
                            self.pages.insert(r, p);
                            if let Some(uri) = mix_sync {
                                self.jobs.playlist_mix(uri);
                            }
                            if update_count {
                                self.sync_like_count();
                            }
                            if any {
                                self.v.found = Default::default()
                            }
                            if library {
                                self.mark_played()
                            }
                            for facet in facets {
                                if facet != self.route
                                    && !self.pages.contains_key(&facet)
                                    && !self.loading.contains_key(&facet)
                                    && !self.errors.contains_key(&facet)
                                {
                                    self.reload(facet);
                                }
                            }
                        }
                        Err(e) => {
                            if self.v.edit_when_ready.as_deref() == Some(r.uri()) {
                                self.v.edit_when_ready = None;
                            }
                            if self.pages.contains_key(&r) {
                                ctx.toast(
                                    Some(Icon::Warning),
                                    tr("Couldn’t refresh. Showing the previous result."),
                                )
                            }
                            if r == self.route {
                                let out = self.v.loading_since.map_or(0., |t| {
                                    let v = ((ctx.time - t) / SPINNER_FADE).clamp(0., 1.) as f32;
                                    1. - (1. - v).powi(3)
                                });
                                self.v.loading_since = None;
                                self.v.loading_done = Some(ctx.time);
                                self.v.loading_out_from = out;
                            }
                            if !self.pages.contains_key(&r) {
                                self.errors.insert(r, e);
                            }
                        }
                    }
                }
                Event::Art(u, img, cached) => self.art.insert_with(ctx, u, img, cached),
                Event::Canvas(u, token, result) => {
                    if self.movie.uri == u
                        && self.movie.token == token
                        && self.movie.meta_task.is_some()
                    {
                        self.movie.meta_task = None;
                        match result {
                            Ok(Some(info)) => self.movie.meta_loaded(info),
                            Ok(None) => self.movie.meta_missing(),
                            Err(()) => self.movie.meta_failed(ctx.time),
                        }
                    }
                }
                Event::Feed(uri, offset, result) => {
                    self.feed_arrived(&uri, offset, result);
                    ctx.request_repaint()
                }
                Event::Clip(url, data) => {
                    self.clip_arrived(url, data);
                    ctx.request_repaint()
                }
                Event::Movie(u, token, mut frames) => {
                    self.feed_movie(&u, token, ctx.time, &mut frames);
                    if self.movie.uri == u && self.movie.token == token && self.movie.task.is_some()
                    {
                        self.movie.task = None;
                        if frames.is_empty() {
                            self.movie.video_failed(ctx.time);
                        } else {
                            self.movie.video_loaded(ctx.time, frames);
                        }
                    }
                }
                Event::History(searches) => {
                    if let Some(s) = searches {
                        self.v.history_searches = s;
                    }
                    self.v.history_loading = false;
                    self.v.history_at = ctx.time;
                }
                Event::Suggestions(found) => {
                    // An answer to what is not in the field any more comes too late.
                    if found.query == self.v.query.trim() {
                        self.v.suggest_pick = None;
                        self.v.suggestions = found
                    }
                }
                Event::Changed(result) => self.finish_change(ctx, result),
                Event::Picked(Some(path)) => self.add_folder(path),
                Event::Picked(None) => (),
                Event::Forgotten(gone) => {
                    for list in [&mut self.prefs.local_folders, &mut self.prefs.local_files] {
                        list.retain(|p| !gone.contains(p))
                    }
                    self.save();
                    self.jobs.send(Event::Scanned(!self.v.unsaved))
                }
                Event::Scanned(ok) => {
                    self.v.scanning = false;
                    if std::mem::take(&mut self.v.rescan) {
                        self.scan()
                    } else if ok {
                        self.reload(Route::Files);
                        ctx.toast(Some(Icon::Check), tr("Local files updated"))
                    } else {
                        // The folders that could be read are up to date all the same.
                        self.reload(Route::Files);
                        ctx.toast(
                            Some(Icon::Warning),
                            tr("Scan failed. Check your music folders."),
                        )
                    }
                }
                Event::Cache(b) => {
                    self.v.cache_bytes = b;
                    if b.is_none() {
                        ctx.toast(Some(Icon::Warning), tr("Couldn’t access the audio cache"))
                    }
                }
                Event::ArtistYear(uri, year) => {
                    self.v.artist_years.insert(uri, year);
                }
                Event::Radio(seed, request, result) => {
                    if request != self.v.radio_seq {
                        continue;
                    }
                    match result {
                        Ok(list) => {
                            self.go(Route::item(&list));
                            self.v.radios.insert(seed, list);
                        }
                        Err(msg) => ctx.toast(Some(Icon::Warning), msg),
                    }
                }
                Event::LibraryFolder(folder, request, result) => {
                    if let Some(menus::Submenu::Pick(pick)) = self.v.submenu.as_mut() {
                        if pick.expects(&folder, request) {
                            pick.loading = false;
                            match result {
                                Ok(items) => {
                                    pick.error = None;
                                    pick.items = Some(items);
                                }
                                Err(msg) => {
                                    pick.error = Some(msg);
                                    pick.items = None;
                                    ctx.toast(Some(Icon::Warning), msg);
                                }
                            }
                        }
                    }
                }
                Event::Readings(uri, found) => {
                    self.v.readings.insert(uri, Some(Arc::new(found)));
                    ctx.request_repaint()
                }
                Event::Played(songs) => {
                    for i in self.extra.played.iter_mut().filter(|i| i.artists.is_empty()) {
                        if let Some(t) = songs.iter().find(|t| t.uri == i.uri) {
                            i.artists = recent_item_from_track(t).artists
                        }
                    }
                    self.save()
                }
                Event::Transcript(uri, result) => {
                    if self.v.words.uri == uri {
                        self.v.words.said = Some(result.map(Arc::new));
                        ctx.request_repaint()
                    }
                }
                Event::Credits(uri, result) => {
                    if self.v.side_credits.0 == uri {
                        self.v.side_credits.1 = result.as_ref().ok().cloned();
                        ctx.request_repaint()
                    }
                    if let Some(m) = self.v.credits.as_mut().filter(|m| m.track.uri == uri) {
                        match result {
                            Ok(data) => m.data = Some(data),
                            Err(_) => m.error = true,
                        }
                        ctx.request_repaint();
                    }
                }
                Event::ConnectTracks(requested, tracks) => {
                    self.v.finish_connect_fetch(&requested);
                    for track in tracks {
                        self.v.record_connect_track(track);
                    }
                    self.v.retry_missing_tracks(requested, ctx.time);
                    if self.v.remote_tracks.len() > 400 {
                        let playing = self.v.connect.cluster.as_ref().map(|c| &c.player);
                        let near: HashSet<_> = playing.into_iter().flat_map(|p| p.next.iter().chain([&p.track])).map(|t| &t.uri).collect();
                        let mut transfer = self.jobs.tracks.lock().ok();
                        trim_connect_tracks(&mut self.v.remote_tracks, transfer.as_deref_mut(), &near);
                    }
                }
                Event::DownloadProgress(uri, title, done, total) => {
                    self.download_progress(ctx, &uri, &title, done, total);
                }
                Event::DownloadRemoved(result) => {
                    self.v.removing_download = false;
                    match result {
                        Ok(Some(manifest)) => {
                            self.downloads = manifest;
                            ctx.toast(Some(Icon::Trash), tr("Download removed"));
                        }
                        Ok(None) => {}
                        Err(()) => { ctx.toast(Some(Icon::Warning), tr("Couldn't save the download.")); }
                    }
                    ctx.request_repaint();
                }
                Event::DownloadDone(uri, outcome) => {
                    self.download_done(ctx, &uri, outcome);
                }
                Event::ExportProgress(id, title, done, total) => {
                    self.export_progress(ctx, id, &title, done, total);
                }
                Event::ExportDone(id, outcome) => {
                    self.export_done(ctx, id, outcome);
                }
                Event::PickedCover(playlist, path) => {
                    if path.is_some() {
                        self.set_playlist_cover(ctx, &playlist, path.as_deref())
                    }
                }
                Event::PickedDownloadFolder(path) => {
                    self.picked_download_folder(ctx, path);
                }
                Event::Person(username, person) => {
                    self.v.people.insert(username, person);
                }
                Event::Moods(chips) => (self.v.moods.chips, self.v.moods.since) = (chips, Some(Instant::now())),
                Event::Tags(tags) => self.v.moods.tags.extend(tags),
                Event::Ignored(Some(songs)) => {
                    self.v.ignored.get_or_insert_default().extend(songs);
                }
                // The next menu asks again.
                Event::Ignored(None) => self.v.ignored = None,
                Event::IgnoreChanged(uri, ignore, done) => {
                    let songs = self.v.ignored.get_or_insert_default();
                    if ignore == done {
                        songs.insert(uri);
                    } else {
                        songs.remove(&uri);
                    }
                    if done {
                        ctx.toast(Some(Icon::Check), if ignore { tr("Excluded from your taste profile") } else { tr("Included in your taste profile") })
                    } else {
                        ctx.toast(Some(Icon::Warning), tr("Couldn’t save changes. Refreshing from Spotify."))
                    }
                }
                Event::PersonChanged(username, name, change, done) => self.person_changed(ctx, username, &name, change, done),
                Event::ProfileSaved(username, name, result) => {
                    match result {
                        Ok(()) => {
                            for page in self.pages.values_mut() {
                                match Arc::make_mut(page) {
                                    Page::User(u)
                                        if u.is_current_user || u.username == username =>
                                    {
                                        u.display_name = name.clone()
                                    }
                                    Page::Profile(p)
                                        if p.username == username || p.username.is_empty() =>
                                    {
                                        p.display_name = name.clone()
                                    }
                                    _ => {}
                                }
                            }
                            self.v.menu = None;
                            self.v.menu_exit = None;
                            ctx.set_focus(None);
                            ctx.toast(Some(Icon::Check), tr("Profile updated"));
                            ctx.request_repaint();
                        }
                        Err(()) => {
                            if let Some(crate::menus::Menu::ProfileEdit { saving, error, .. }) =
                                self.v.menu.as_mut()
                            {
                                *saving = false;
                                *error = true;
                            }
                            ctx.request_repaint();
                        }
                    }
                }
            }
        }
        self.check_likes(ctx.input.focused);
        self.check_playlist_refresh(ctx.input.focused);
        self.art.trim(ctx);
        self.sync_canvas(ctx);
        self.resolve(ctx);
        if self.v.starts.is_some() {
            // The page came in this frame, which shows the new song already.
            let display = self.with_start(self.audio.clone());
            self.track_transition(ctx, &display);
            self.audio = display;
            ctx.request_repaint()
        }
        if self.local.error_serial != self.v.error_serial {
            self.v.error_serial = self.local.error_serial;
            ctx.toast(
                Some(Icon::Warning),
                friendly(self.local.error.as_deref().unwrap_or_default()),
            );
        }
        if self.local.notice_serial != self.v.notice_serial {
            self.v.notice_serial = self.local.notice_serial;
            if let Some(notice) = self.local.notice.as_deref() {
                ctx.toast(Some(Icon::Warning), friendly(notice));
            }
        }
        if self.local.finished_serial != self.v.finished {
            self.v.finished = self.local.finished_serial;
            self.v.seek = None
        }
        self.sync_discord();
        if let Some(at) = self.v.discord_due {
            ctx.request_repaint_after(at.saturating_duration_since(Instant::now()));
        }
        self.sync_tray();
        if ctx.time > 0.5 {
            self.v.snapshot_ready = true
        }
        if ctx.time - self.v.saved_at > 6. && self.local.is_playing() {
            self.save();
            self.v.saved_at = ctx.time
        }
        let busy = self.movie.busy()
            || self.dj.busy()
            || !self.loading.is_empty()
            || !self.v.search_loading.is_empty()
            || self.pending.is_some()
            || !self.art.idle()
            || self.v.pending_play.is_some()
            || self.v.history_loading
            || self.audio.audio_loading;
        let delay = if !ctx.input.keys.is_empty() || ctx.input.released {
            20
        } else if busy {
            35
        } else if self.audio.is_playing() {
            125
        } else {
            420
        };
        ctx.request_repaint_after(Duration::from_millis(delay))
    }
    fn sync_canvas(&mut self, ctx: &mut Context) {
        let uri = self
            .audio
            .now_playing
            .as_ref()
            .map(|t| t.uri.as_str())
            .unwrap_or_default();
        if uri != self.movie.uri {
            self.movie.clear(ctx);
            self.movie.uri = uri.to_owned();
            if !cfg!(windows) || !uri.starts_with("spotify:track:") {
                self.movie.available = Some(false);
            }
        }
        let can_canvas =
            cfg!(windows) && uri.starts_with("spotify:track:") && !ctx.software_renderer();
        let song_sheet = self.v.pane == Pane::Queue && self.song_first();
        let visible = (self.v.pane == Pane::Details || song_sheet || self.v.expanded && self.v.stage.mode == 0)
            && !ctx.software_renderer()
            && !uri.is_empty();
        // Look up Canvas metadata as soon as a track starts, so opening Now Playing does not
        // depend on the first request completing. Failures are retried instead of cached as
        // "unavailable", which used to last until the next track change.
        if can_canvas
            && self.extra.canvas
            && self.movie.available.is_none()
            && self.movie.meta_task.is_none()
            && self.movie.meta_due(ctx.time)
        {
            let token = self.movie.next_token();
            self.movie.meta_task = Some(self.jobs.canvas_meta(uri.to_owned(), token));
        }
        if !visible || !self.extra.canvas {
            // Let the closing animation finish and avoid decoding again on a quick reopen.
            if !self.extra.canvas || ctx.time - self.movie.last_visible > 1. {
                self.movie.release_video(ctx);
            }
            return;
        }
        self.movie.last_visible = ctx.time;
        if self.movie.available == Some(true)
            && self.movie.frames.is_empty()
            && self.movie.task.is_none()
            && self.movie.video_due(ctx.time)
        {
            if let Some(info) = self.movie.info.clone() {
                let token = self.movie.next_token();
                self.movie.task = Some(self.jobs.movie(uri.to_owned(), info, token));
            }
        }
    }
    /// The name of the window: the song and artist while something plays, as Spotify shows it.
    pub fn sync_window_title(&mut self, win: &Window) {
        let title = window_title(self.audio.now_playing.as_ref());
        if self.window_title != title {
            win.set_title(&title);
            self.window_title = title;
        }
    }
    pub fn windows(&mut self, win: Option<&Window>) {
        let Some(w) = win else { return };
        self.sync_window_title(w);
        if self.extra.no_keys {
            self.media = None;
            self.v.media_tried = false
        } else if !self.v.media_tried {
            self.v.media_tried = true;
            self.media = media::Media::start(w, &self.player)
        }
        if let Some(m) = &mut self.media {
            self.v.media_error = m.sync(&self.audio).is_err()
        }
        // macOS shows a still picture of the window while it goes to the whole screen or back. The player has
        // to be in that picture, and this runs before the frame is shown, so one more has to follow.
        let waits = css::apple() && self.v.player_rests < 2;
        if !waits {
            let (to, has) = self.v.screen.step(self.v.fullscreen, w.fullscreen().is_some());
            self.v.fullscreen = has;
            if let Some(whole) = to {
                #[cfg(not(target_os = "macos"))]
                chrome::native_frame(w, !whole);
                w.set_fullscreen(whole.then_some(Fullscreen::Borderless(None)))
            }
        }
        self.v.whole_screen = w.fullscreen().is_some()
    }
}

/// The name of the window: the song and artist while something plays, as Spotify shows it.
fn window_title(track: Option<&Track>) -> String {
    let app = user_data::OWN_NAME.unwrap_or(tr("Rustify"));
    let Some(t) = track else { return app.into() };
    let name = if t.title.is_empty() { tr("Untitled") } else { item_title(&t.uri, &t.title) };
    let artists = t.artist_names.trim();
    if artists.is_empty() { name.to_string() } else { format!("{name} - {artists}") }
}

#[cfg(test)]
mod tests {
    use super::{iso, merge_search_history, restore_for_account, same_folder, seek_target, window_title, RecentItem, Track, tr, user_data};

    #[test]
    fn likes_refresh_on_return_and_only_poll_in_the_open_collection() {
        use super::{apple, shows_likes, Duration, Instant, LikedSync, Route, LIKED};
        assert!(shows_likes(&Route::item(LIKED)));
        assert!(shows_likes(&apple::Place::Songs.route()));
        assert!(!shows_likes(&Route::home()));
        let t = Instant::now();
        let later = |s| t + Duration::from_secs(s);
        let mut sync = LikedSync { checked: Some(t), focused: true, ..Default::default() };
        assert!(!sync.due(later(29), true, true));
        assert!(!sync.due(later(30), true, false));
        assert!(sync.due(later(30), true, true));
        assert!(!sync.due(later(31), false, true));
        assert!(sync.due(later(32), true, false));
        sync.checked = Some(later(32));
        assert!(!sync.due(later(33), true, true));
        assert!(sync.due(later(37), true, true));
    }

    #[test]
    fn likes_ignore_old_replies_and_back_off_on_failure() {
        use super::{Duration, LikedSync};
        let mut sync = LikedSync { in_flight: Some(2), focused: true, ..Default::default() };
        assert!(!sync.accept(1, true));
        assert_eq!(sync.in_flight, Some(2));
        assert!(sync.accept(2, false));
        let at = sync.checked.unwrap();
        assert!(!sync.due(at + Duration::from_secs(30), true, true));
        assert!(sync.due(at + Duration::from_secs(60), true, true));
        assert!(!sync.accept(2, true));
        assert_eq!(sync.failures, 1);
    }

    #[test]
    fn shared_playlists_only_poll_while_open_and_focused() {
        use super::{same_playlist, shared_playlist, Duration, Instant, PlaylistMember, PlaylistPage, PlaylistSync};
        let page = |owner: &str, members: usize| PlaylistPage {
            uri: "spotify:playlist:p".into(),
            owner: owner.into(),
            members: vec![PlaylistMember::default(); members],
            ..Default::default()
        };
        assert!(shared_playlist(&page("You", 2)), "a collaboration");
        assert!(shared_playlist(&page("Anna", 1)), "a list owned by someone else");
        assert!(!shared_playlist(&page("You", 1)));
        assert!(!shared_playlist(&page("Spotify", 1)));
        assert!(!shared_playlist(&PlaylistPage {
            uri: "spotify:collection:tracks".into(),
            owner: "Anna".into(),
            ..Default::default()
        }));
        let a = PlaylistPage {
            uri: "spotify:playlist:p".into(),
            description: "one".into(),
            tracks: vec![Track { uri: "spotify:track:a".into(), title: "A".into(), ..Default::default() }],
            ..Default::default()
        };
        let mut b = a.clone();
        assert!(same_playlist(&a, &b));
        b.description = "two".into();
        assert!(!same_playlist(&a, &b));
        b = a.clone();
        b.tracks[0].title = "B".into();
        assert!(!same_playlist(&a, &b));
        let t = Instant::now();
        let uri = Some("spotify:playlist:p");
        let mut sync = PlaylistSync::default();
        assert!(!sync.due(t, true, uri), "opening starts the wait");
        assert!(!sync.due(t + Duration::from_secs(19), true, uri));
        assert!(!sync.due(t + Duration::from_secs(20), false, uri), "not while unfocused");
        assert!(sync.due(t + Duration::from_secs(20), true, uri));
        sync.in_flight = Some(7);
        assert!(!sync.due(t + Duration::from_secs(45), true, uri), "one read at a time");
        assert!(!sync.accept("spotify:playlist:other", 7, true));
        assert!(sync.accept("spotify:playlist:p", 7, false));
        assert_eq!(sync.failures, 1);
        let at = sync.checked.unwrap();
        assert!(!sync.due(at + Duration::from_secs(20), true, uri), "a failure waits longer");
        assert!(sync.due(at + Duration::from_secs(40), true, uri));
        sync.in_flight = Some(8);
        assert!(!sync.due(at + Duration::from_secs(80), true, None));
        assert_eq!(sync.uri, "");
        assert!(!sync.accept("spotify:playlist:p", 8, true), "a reply after leaving is stale");
    }

    #[test]
    fn the_window_title_names_the_song_and_artist_like_spotify() {
        let track = Track {
            uri: "spotify:track:0123456789abcdefghijkL".into(),
            title: "deathmarrried".into(),
            artist_names: "satn".into(),
            ..Default::default()
        };
        assert_eq!(window_title(Some(&track)), "deathmarrried - satn");
        let alone = Track { artist_names: " ".into(), ..track.clone() };
        assert_eq!(window_title(Some(&alone)), "deathmarrried");
        let unnamed = Track { title: String::new(), artist_names: "satn".into(), ..track };
        assert_eq!(window_title(Some(&unnamed)), format!("{} - satn", tr("Untitled")));
        assert_eq!(window_title(None), user_data::OWN_NAME.unwrap_or(tr("Rustify")));
    }

    #[test]
    fn folders_differ_by_case_only_where_the_system_says_so() {
        assert!(same_folder("/home/me/Music", "/home/me/Music"));
        assert_eq!(same_folder("/home/me/Music", "/home/me/music"), cfg!(any(windows, target_os = "macos")));
    }

    #[test]
    fn times_look_like_those_of_spotify() {
        for (ms, text) in [(0, "1970-01-01T00:00:00Z"), (946_684_799_000, "1999-12-31T23:59:59Z"), (1_709_164_800_000, "2024-02-29T00:00:00Z"), (1_797_966_000_000, "2026-12-22T19:00:00Z"), (4_107_542_400_000, "2100-03-01T00:00:00Z")] {
            assert_eq!(iso(ms), text);
        }
    }
    #[test]
    fn seeking_stays_inside_the_song() {
        assert_eq!(seek_target(74_000, 5000, 197_000), 79_000);
        assert_eq!(seek_target(3000, -5000, 197_000), 0);
        assert_eq!(seek_target(194_000, 5000, 197_000), 196_000);
        assert_eq!(seek_target(0, 5000, 400), 0);
    }

    fn recent(uri: &str) -> RecentItem {
        RecentItem {
            uri: uri.into(),
            title: uri.into(),
            ..Default::default()
        }
    }

    #[test]
    fn playback_snapshot_follows_the_same_account() {
        assert!(restore_for_account("listener", "listener"));
        assert!(restore_for_account("Listener", "listener"));
        assert!(restore_for_account("", "listener"));
        assert!(restore_for_account("listener", ""));
        assert!(!restore_for_account("first", "second"));
    }

    #[test]
    fn search_history_keeps_only_local_and_server_searches() {
        let local = vec![recent("spotify:track:clicked"), recent("spotify:album:x")];
        let server = vec![
            recent("spotify:track:clicked"),
            recent("spotify:artist:y"),
            recent("spotify:track:hidden"),
        ];
        let hidden = vec!["spotify:track:hidden".to_string()];
        let items = merge_search_history(&local, &server, &hidden);
        let uris: Vec<_> = items.iter().map(|item| item.uri.as_str()).collect();
        assert_eq!(
            uris,
            vec![
                "spotify:track:clicked",
                "spotify:album:x",
                "spotify:artist:y"
            ]
        );
    }
}
