//! The phone interface of Rustify, on the same `rust-glass` renderer as the desktop app.
//!
//! On a phone, and in the preview given a folder, it plays real files. Without one it shows
//! made-up music and **playback is simulated**.

mod art;
mod art_cache;
mod bars;
mod deck;
mod device;
mod kit;
pub mod library;
#[cfg(target_os = "android")]
mod platform;
mod sample;
mod saved;
mod screens;
#[cfg(target_os = "android")]
mod service;
pub mod session;
pub mod state;
pub mod streaming;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Duration;

use rust_glass::input::Key;
use rust_glass::prelude::*;
use rustify_core::catalog;

pub use device::{Access, Gate};
use library::Library;
use state::{Nav, Playback};
use streaming::{OnlineTrack, Streaming};

fn img_cache_key(url: &str) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in url.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}.img")
}

pub(crate) enum SpotifyDetail {
    Album(catalog::AlbumPage),
    Playlist(catalog::PlaylistPage),
    Artist(catalog::ArtistPage),
}

/// The parts of the screen the system keeps for itself, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Insets {
    /// What a phone roughly has, for the preview: a status bar and a gesture bar.
    pub const PREVIEW: Insets = Insets {
        top: 32.0,
        right: 0.0,
        bottom: 20.0,
        left: 0.0,
    };
}

pub struct Rustify {
    pub nav: Nav,
    pub playback: Playback,
    /// What is typed into the search field.
    pub query: String,
    pub insets: Insets,
    /// The screen is wider than it is tall, as a phone on its side.
    wide: bool,
    /// The choice on Home, and the one in the library.
    facet: usize,
    filter: usize,
    /// Where the finger holds the seek bar, from 0 to 1.
    seek: Option<f32>,
    /// When the simulated clock was last moved on.
    clock: Option<f64>,
    art: art::Art,
    deck: deck::Deck,
    /// Where real music comes from. `None` with the made-up music.
    device: Option<device::Device>,
    /// The last thing that went wrong.
    pub notice: Option<String>,
    /// The listener was not shown it yet.
    unsaid: bool,
    /// Since when it is on the screen.
    said: Option<f64>,
    /// Whether we already auto-opened the browser for Spotify login.
    login_opened: bool,
    /// Another app has the sound for a while.
    interrupted: bool,
    /// What is kept between runs. `None` keeps nothing.
    keeper: Option<session::Keeper>,
    streaming: Option<Arc<Streaming>>,
    /// The query that the online search last ran.
    online_query: String,
    /// What came back from Spotify.
    online_results: streaming::OnlineSearchResults,
    /// A search is running on a background thread.
    online_searching: bool,
    /// The background thread sends its answer here.
    online_receiver: Option<Receiver<Result<streaming::OnlineSearchResults, String>>>,
    pub(crate) search_filter: usize,
    /// When the search query last changed, so the request is debounced.
    online_changed: Option<f64>,
    /// URL-based art cache for all Spotify thumbnails (home, search, library, browse, recents, detail).
    pub(crate) art_cache: art_cache::ArtCache,
    /// Spotify home data, loaded in background.
    spotify_home: Option<catalog::HomeData>,
    /// Background receiver for home data.
    home_receiver: Option<Receiver<Result<catalog::HomeData, String>>>,
    /// Whether a home load is in progress.
    home_loading: bool,
    /// Whether we already triggered the first home load after login.
    home_loaded_once: bool,
    /// A Spotify entity detail page (album, playlist or artist).
    pub(crate) spotify_detail: Option<SpotifyDetail>,
    spotify_detail_receiver: Option<Receiver<Result<SpotifyDetail, String>>>,
    spotify_detail_cover: Option<ImageId>,
    pub(crate) spotify_detail_cover_bytes: Option<Vec<u8>>,
    /// JPEG cover bytes for each online track, keyed by Spotify URI.
    online_cover_bytes: std::collections::HashMap<String, Vec<u8>>,
    spotify_detail_cover_receiver: Option<Receiver<Vec<u8>>>,
    pub(crate) spotify_library: Option<catalog::LibraryV3>,
    pub(crate) library_loading: bool,
    library_loaded_once: bool,
    library_receiver: Option<Receiver<Result<catalog::LibraryV3, String>>>,
    pub(crate) library_filter: usize,
    pub(crate) browse_cards: Option<Vec<catalog::BrowseCard>>,
    browse_loading: bool,
    browse_loaded_once: bool,
    browse_receiver: Option<Receiver<Result<Vec<catalog::BrowseCard>, String>>>,
    pub(crate) recent_items: Option<catalog::RecentsPage>,
    recents_loading: bool,
    recents_loaded_once: bool,
    recents_receiver: Option<Receiver<Result<catalog::RecentsPage, String>>>,
    restored_cover_receiver: Option<Receiver<(usize, Vec<u8>)>>,
    pub(crate) user_profile: Option<rustify_core::actions::UserProfile>,
    pub(crate) profile_avatar: Option<ImageId>,
    profile_avatar_bytes: Option<Vec<u8>>,
    needs_image_refresh: bool,
    refresh_frames: u8,
    profile_loading: bool,
    profile_loaded: bool,
    profile_receiver: Option<Receiver<Result<rustify_core::actions::UserProfile, String>>>,
    profile_avatar_receiver: Option<Receiver<Vec<u8>>>,
    pub(crate) lyrics: Option<rustify_core::lyrics::Lyrics>,
    lyrics_uri: String,
    lyrics_loading: bool,
    lyrics_receiver: Option<Receiver<Result<rustify_core::lyrics::Lyrics, String>>>,
    pub(crate) audio_quality: usize,
    pub(crate) cache_limit_mb: u32,
    pub(crate) eq_enabled: bool,
    pub(crate) eq_gains: [f32; 6],
    pub(crate) eq_preset: usize,
    pub(crate) eq_effect: usize,
    pub(crate) frame_rate: usize,
    like_toast_text: String,
    like_toast_at: Option<f64>,
    /// The outputs found when the picker was last opened.
    audio_outputs: Vec<device::AudioOutput>,
    /// Paired Bluetooth audio devices (connected or not).
    paired_bluetooth: Vec<device::PairedBluetooth>,
    /// Address of the BT device currently being connected, if any.
    bt_connecting: Option<String>,
    show_audio_outputs: bool,
    /// Horizontal offset of the mini player during a swipe-to-dismiss gesture.
    mini_swipe_x: f32,
    /// The mini player is animating out after a successful swipe.
    mini_dismissing: bool,
    /// Interactive drag of the player: 0.0 = mini, 1.0 = full screen. `None` = not dragging.
    player_drag: Option<f32>,
}

impl Default for Rustify {
    fn default() -> Self {
        Self::new()
    }
}

impl Rustify {
    fn with(playback: Playback, device: Option<device::Device>) -> Self {
        Self {
            nav: Nav::default(),
            playback,
            query: String::new(),
            insets: Insets::PREVIEW,
            wide: false,
            facet: 0,
            filter: 0,
            seek: None,
            clock: None,
            art: art::Art::default(),
            deck: deck::Deck::default(),
            device,
            notice: None,
            unsaid: false,
            said: None,
            login_opened: false,
            interrupted: false,
            keeper: None,
            streaming: None,
            online_query: String::new(),
            online_results: streaming::OnlineSearchResults::new(),
            online_searching: false,
            online_receiver: None,
            search_filter: 0,
            online_changed: None,
            art_cache: art_cache::ArtCache::new(),
            spotify_home: None,
            home_receiver: None,
            home_loading: false,
            home_loaded_once: false,
            spotify_detail: None,
            spotify_detail_receiver: None,
            spotify_detail_cover: None,
            spotify_detail_cover_bytes: None,
            online_cover_bytes: std::collections::HashMap::new(),
            spotify_detail_cover_receiver: None,
            spotify_library: None,
            library_loading: false,
            library_loaded_once: false,
            library_receiver: None,
            library_filter: 0,
            browse_cards: None,
            browse_loading: false,
            browse_loaded_once: false,
            browse_receiver: None,
            recent_items: None,
            recents_loading: false,
            recents_loaded_once: false,
            recents_receiver: None,
            restored_cover_receiver: None,
            user_profile: None,
            profile_avatar: None,
            profile_avatar_bytes: None,
            needs_image_refresh: false,
            refresh_frames: 0,
            profile_loading: false,
            profile_loaded: false,
            profile_receiver: None,
            profile_avatar_receiver: None,
            lyrics: None,
            lyrics_uri: String::new(),
            lyrics_loading: false,
            lyrics_receiver: None,
            audio_quality: rustify_core::spclient::audio_quality().index(),
            cache_limit_mb: 512,
            eq_enabled: false,
            eq_gains: [0.0; 6],
            eq_preset: 0,
            eq_effect: 0,
            frame_rate: 0,
            like_toast_text: String::new(),
            like_toast_at: None,
            audio_outputs: Vec::new(),
            paired_bluetooth: Vec::new(),
            bt_connecting: None,
            show_audio_outputs: false,
            mini_swipe_x: 0.0,
            mini_dismissing: false,
            player_drag: None,
        }
    }

    /// The made-up music, on Home, with a song loaded and paused.
    pub fn new() -> Self {
        let mut playback = Playback::new(Arc::new(Library::sample()));
        playback.liked.extend([0, 5, 9, 17, 23]);
        for collection in [2, 8, 4, 6] {
            playback.play(collection, 0);
        }
        playback.playing = false;
        playback.seek(0.36);
        Self::with(playback, None)
    }

    /// The audio files in `folder`, which the interface calls `label`. `access` is what has
    /// to allow reading them.
    pub fn with_folder(folder: PathBuf, label: String, access: Option<Box<dyn Access>>) -> Self {
        let device = device::Device::new(folder, label, access);
        Self::with(Playback::new(Arc::default()), Some(device))
    }

    /// What stands in the way of the music.
    pub fn gate(&self) -> Gate {
        let g = self
            .device
            .as_ref()
            .map_or(Gate::Open, |d| d.gate(&self.playback.library));
        if g == Gate::Empty && self.streaming.is_some() {
            return Gate::Open;
        }
        g
    }

    pub(crate) fn apply_eq(&self) {
        let mut cfg = rustify_audio::eq::EqConfig::basic(self.eq_enabled, self.eq_gains);
        cfg.effect = rustify_audio::eq::EqEffect::from_index(self.eq_effect);
        self.deck.eq().configure(cfg);
    }

    pub fn init_streaming(&mut self, data_dir: PathBuf) {
        let s = Arc::new(Streaming::new(data_dir));
        self.deck.streaming = Some(s.clone());
        self.streaming = Some(s);
    }

    /// Asks the phone what it can play on. The preview has nothing to ask.
    pub(crate) fn refresh_audio_outputs(&mut self) {
        #[cfg(target_os = "android")]
        {
            self.audio_outputs = service::audio_outputs();
            self.paired_bluetooth = service::paired_bluetooth();
        }
        // A chosen device that is gone is forgotten.
        if let Some(chosen) = self.deck.output()
            && !self.audio_outputs.iter().any(|o| o.id == chosen)
        {
            self.deck.set_output(None);
        }
    }

    /// Connects a paired Bluetooth device and refreshes the output list.
    pub(crate) fn connect_bluetooth(&mut self, address: &str) {
        self.bt_connecting = Some(address.to_owned());
        #[cfg(target_os = "android")]
        {
            service::connect_bluetooth(address);
        }
    }

    /// Whether there is an audio stream, or one on its way.
    pub fn has_audio_stream(&self) -> bool {
        self.deck.is_open()
    }

    /// Lets go of what belonged to a window that is gone, before another is set up.
    /// Called on fresh Context/Renderer creation — old ImageIds are invalid.
    pub fn window_opened(&mut self) {
        self.art = art::Art::default();
        self.clock = None;
        self.said = None;
        self.seek = None;
        if let Some(device) = &mut self.device {
            device.reopen();
        }
        // Old ImageIds belong to a destroyed renderer — discard without
        // ctx.remove_image() so they don't collide with new allocations.
        self.art_cache.clear_stale_ids();
        self.spotify_detail_cover = None;
        self.profile_avatar = None;
    }

    /// Brings the sound and the state in line, as [`deck::Deck::sync`] does.
    pub fn sync_sound(&mut self) {
        // Playing again, by whatever means, ends an interruption.
        self.interrupted &= !self.playback.playing;
        if let Some(trouble) = self.deck.sync(&mut self.playback) {
            self.notice = Some(trouble);
            self.unsaid = true;
        }
    }

    fn refresh_all_images(&mut self, ctx: &mut Context) {
        let cached = self.art_cache.len();

        if cached > 0 {
            // GPU textures invalidated by Android suspend — re-upload from memory.
            self.art_cache.reupload(ctx);
        }

        if let Some(id) = self.spotify_detail_cover { ctx.remove_image(id); }
        self.spotify_detail_cover = None;
        if let Some(data) = &self.spotify_detail_cover_bytes {
            let side = 640_u32;
            if let Ok(img) = image::load_from_memory(data) {
                let square = img
                    .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                    .into_rgba8();
                self.spotify_detail_cover = Some(ctx.add_image(side, side, square.into_raw()));
            }
        }
        if let Some(id) = self.profile_avatar { ctx.remove_image(id); }
        self.profile_avatar = None;
        if let Some(data) = &self.profile_avatar_bytes {
            let side = 128_u32;
            if let Ok(img) = image::load_from_memory(data) {
                let square = img
                    .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                    .into_rgba8();
                self.profile_avatar = Some(ctx.add_image(side, side, square.into_raw()));
            }
        }
        self.spotify_detail_cover_receiver = None;

        let library = &self.playback.library;
        self.art.load(ctx, library.liked(), art::drawn(library));
        self.reapply_online_covers(ctx);

        self.request_visible_images();
        ctx.request_relayout();
    }

    fn request_visible_images(&mut self) {
        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
        let visible = art_cache::VisibleData {
            home: self.spotify_home.as_ref(),
            search_results: &self.online_results,
            library: self.spotify_library.as_ref(),
            browse: self.browse_cards.as_ref(),
            recents: self.recent_items.as_ref(),
        };
        self.art_cache.request_all_visible(&visible, cache_dir.clone());

        if let Some(detail) = &self.spotify_detail {
            let mut urls = Vec::new();
            match detail {
                SpotifyDetail::Artist(p) => {
                    for card in &p.albums {
                        if let Some(url) = card.art.pick(640) { urls.push(url); }
                    }
                    for card in &p.singles {
                        if let Some(url) = card.art.pick(640) { urls.push(url); }
                    }
                    for t in &p.top_tracks {
                        if let Some(url) = t.art.pick(640) { urls.push(url); }
                    }
                }
                SpotifyDetail::Album(p) => {
                    for t in &p.tracks {
                        if let Some(url) = t.art.pick(640) { urls.push(url); }
                    }
                }
                SpotifyDetail::Playlist(p) => {
                    for t in &p.tracks {
                        if let Some(url) = t.art.pick(640) { urls.push(url); }
                    }
                }
            }
            if !urls.is_empty() {
                self.art_cache.request(urls, cache_dir);
            }
        }
    }

    fn advance(&mut self, ctx: &mut Context) {
        let before = self.clock.replace(ctx.time).unwrap_or(ctx.time);
        if let Some(device) = &mut self.device {
            device.watch(ctx.time, ctx.input.focused);
            let new = device.scanned();
            if device.waiting() {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            if let Some(new) = new {
                self.art.load(ctx, new.library.liked(), new.pictures);
                self.playback
                    .set_library(Arc::new(new.library), &mut self.nav);
                self.restore_queue();
                self.reapply_online_covers(ctx);
                self.fetch_restored_covers();
                ctx.request_relayout();
            }
        } else {
            self.playback.tick((ctx.time - before) as f32);
        }
        self.poll_online_search(ctx);
        self.poll_restored_covers(ctx);
        self.poll_spotify_home(ctx);
        self.poll_spotify_detail(ctx);
        self.poll_spotify_library(ctx);
        self.poll_browse_cards(ctx);
        self.poll_recents(ctx);
        self.poll_lyrics(ctx);
        self.poll_profile(ctx);

        self.art_cache.poll(ctx);
        // Trigger home, library, browse, recents and profile load on first login.
        if !self.home_loaded_once && !self.home_loading {
            if let Some(s) = &self.streaming {
                if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                    if self.spotify_home.is_none() {
                        self.load_cached_home(ctx);
                    }
                    self.load_spotify_home("");
                    self.home_loaded_once = true;
                }
            }
        }
        if !self.library_loaded_once && !self.library_loading {
            if let Some(s) = &self.streaming {
                if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                    self.preload_cached_urls("library", "library_urls.json");
                    self.load_spotify_library();
                    self.library_loaded_once = true;
                }
            }
        }
        if !self.browse_loaded_once && !self.browse_loading {
            if let Some(s) = &self.streaming {
                if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                    self.preload_cached_urls("browse", "browse_urls.json");
                    self.load_browse_cards();
                    self.browse_loaded_once = true;
                }
            }
        }
        if !self.recents_loaded_once && !self.recents_loading {
            if let Some(s) = &self.streaming {
                if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                    self.preload_cached_urls("recents", "recents_urls.json");
                    self.load_recents();
                    self.recents_loaded_once = true;
                }
            }
        }
        if !self.profile_loaded && !self.profile_loading {
            if let Some(s) = &self.streaming {
                if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                    self.load_profile();
                }
            }
        }
        // Try restoring online queue after login if the scanner found no local files.
        if let Some(k) = &self.keeper {
            if k.waiting.as_ref().is_some_and(|s| !s.online.is_empty()) {
                if let Some(s) = &self.streaming {
                    if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) {
                        self.restore_queue();
                        self.fetch_restored_covers();
                        ctx.request_relayout();
                    }
                }
            }
        }
        if let Some(s) = &self.streaming {
            if let Some(msg) = s.take_retry_notice() {
                self.notice = Some(msg);
                self.unsaid = true;
                ctx.request_repaint();
            }
        }
        self.sync_sound();
    }

    /// Polls the online search receiver and stores results when they arrive.
    pub(crate) fn poll_online_search(&mut self, _ctx: &mut Context) {
        if let Some(rx) = &self.online_receiver {
            match rx.try_recv() {
                Ok(Ok(results)) => {
                    let mut urls: Vec<String> = results
                        .tracks
                        .iter()
                        .filter_map(|t| t.art_url.clone())
                        .collect();
                    for card in results.albums.iter().chain(results.artists.iter()).chain(results.playlists.iter()) {
                        if let Some(url) = &card.art_url {
                            urls.push(url.clone());
                        }
                    }
                    if !urls.is_empty() {
                        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                        self.art_cache.request(urls, cache_dir);
                    }
                    self.online_results = results;
                    self.online_searching = false;
                    self.online_receiver = None;
                }
                Ok(Err(_)) => {
                    self.online_results.clear();
                    self.online_searching = false;
                    self.online_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.online_searching = false;
                    self.online_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    fn load_cached_home(&mut self, ctx: &mut Context) {
        let Some(s) = &self.streaming else { return };
        let path = s.img_cache_dir().join("home_data.json");
        let Ok(json) = std::fs::read_to_string(&path) else { return };
        let Ok(data) = serde_json::from_str::<catalog::HomeData>(&json) else { return };
        let cache_dir = s.img_cache_dir();
        let mut preloaded = 0u32;
        for sec in data.sections.iter().take(3) {
            for card in &sec.cards {
                if let Some(url) = card.art.pick(640) {
                    if self.art_cache.get(&url).is_some() { continue; }
                    let cache_file = cache_dir.join(img_cache_key(&url));
                    if let Ok(bytes) = std::fs::read(&cache_file) {
                        if let Ok(img) = image::load_from_memory(&bytes) {
                            let sq = img.resize_to_fill(300, 300, image::imageops::FilterType::Triangle).into_rgba8();
                            let raw = sq.into_raw();
                            let id = ctx.add_image(300, 300, raw);
                            self.art_cache.insert_direct(url, id, bytes);
                            preloaded += 1;
                        }
                    }
                }
            }
        }
        let urls: Vec<String> = data.sections.iter()
            .flat_map(|s| s.cards.iter().filter_map(|c| c.art.pick(640)))
            .collect();
        self.spotify_home = Some(data);
        if !urls.is_empty() {
            let cd = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
            self.art_cache.request(urls, cd);
        }
        ctx.request_relayout();
    }

    fn preload_cached_urls(&mut self, name: &str, file: &str) {
        let Some(s) = &self.streaming else { return };
        let path = s.img_cache_dir().join(file);
        let Ok(json) = std::fs::read_to_string(&path) else { return };
        let Ok(urls) = serde_json::from_str::<Vec<String>>(&json) else { return };
        log::info!("[{name}-cache] requesting {} urls async", urls.len());
        let cd = Some(s.img_cache_dir().to_owned());
        self.art_cache.request(urls, cd);
    }

    /// Starts loading Spotify home data on a background thread.
    pub(crate) fn load_spotify_home(&mut self, facet: &str) {
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.home_loading = true;
        let facet = facet.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.home_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_home(&facet));
        });
    }

    /// Polls the home data receiver and starts downloading covers when data arrives.
    pub(crate) fn poll_spotify_home(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.home_receiver else { return };
        match rx.try_recv() {
            Ok(Ok(data)) => {
                if let Some(s) = &self.streaming {
                    let path = s.img_cache_dir().join("home_data.json");
                    if let Ok(json) = serde_json::to_string(&data) {
                        let _ = std::fs::write(path, json);
                    }
                }
                let urls: Vec<String> = data.sections.iter()
                    .flat_map(|s| s.cards.iter().filter_map(|c| c.art.pick(640)))
                    .collect();
                self.spotify_home = Some(data);
                if !urls.is_empty() {
                    let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                    self.art_cache.request(urls, cache_dir);
                }
                self.home_loading = false;
                self.home_receiver = None;
                ctx.request_relayout();
            }
            Ok(Err(_)) => {
                self.home_loading = false;
                self.home_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.home_loading = false;
                self.home_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    pub(crate) fn load_spotify_library(&mut self) {
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.library_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.library_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_library());
        });
    }

    fn poll_spotify_library(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.library_receiver else { return };
        match rx.try_recv() {
            Ok(Ok(data)) => {
                let urls: Vec<String> = data.items.iter()
                    .filter_map(|item| item.art.pick(640))
                    .collect();
                if let Some(s) = &self.streaming {
                    let path = s.img_cache_dir().join("library_urls.json");
                    if let Ok(json) = serde_json::to_string(&urls) {
                        let _ = std::fs::write(path, json);
                    }
                }
                if !urls.is_empty() {
                    let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                    self.art_cache.request(urls, cache_dir);
                }
                self.spotify_library = Some(data);
                self.library_loading = false;
                self.library_receiver = None;
                ctx.request_relayout();
            }
            Ok(Err(_)) => {
                self.library_loading = false;
                self.library_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.library_loading = false;
                self.library_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    pub(crate) fn load_browse_cards(&mut self) {
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.browse_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.browse_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_browse());
        });
    }

    fn poll_browse_cards(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.browse_receiver else { return };
        match rx.try_recv() {
            Ok(Ok(cards)) => {
                let urls: Vec<String> = cards.iter()
                    .filter_map(|card| card.art.pick(640))
                    .collect();
                if let Some(s) = &self.streaming {
                    let path = s.img_cache_dir().join("browse_urls.json");
                    if let Ok(json) = serde_json::to_string(&urls) {
                        let _ = std::fs::write(path, json);
                    }
                }
                if !urls.is_empty() {
                    let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                    self.art_cache.request(urls, cache_dir);
                }
                self.browse_cards = Some(cards);
                self.browse_loading = false;
                self.browse_receiver = None;
                ctx.request_relayout();
            }
            Ok(Err(_)) => {
                self.browse_loading = false;
                self.browse_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.browse_loading = false;
                self.browse_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    pub(crate) fn load_recents(&mut self) {
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.recents_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.recents_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_recents());
        });
    }

    fn poll_recents(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.recents_receiver else { return };
        match rx.try_recv() {
            Ok(Ok(data)) => {
                let urls: Vec<String> = data.items.iter()
                    .filter_map(|item| item.art.pick(640))
                    .collect();
                if let Some(s) = &self.streaming {
                    let path = s.img_cache_dir().join("recents_urls.json");
                    if let Ok(json) = serde_json::to_string(&urls) {
                        let _ = std::fs::write(path, json);
                    }
                }
                if !urls.is_empty() {
                    let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                    self.art_cache.request(urls, cache_dir);
                }
                self.recent_items = Some(data);
                self.recents_loading = false;
                self.recents_receiver = None;
                ctx.request_relayout();
            }
            Ok(Err(_)) => {
                self.recents_loading = false;
                self.recents_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.recents_loading = false;
                self.recents_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    fn load_profile(&mut self) {
        if self.profile_loading || self.profile_loaded {
            return;
        }
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.profile_loading = true;
        let (tx, rx) = std::sync::mpsc::channel();
        self.profile_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_profile());
        });
    }

    fn poll_profile(&mut self, ctx: &mut Context) {
        if let Some(rx) = &self.profile_receiver {
            match rx.try_recv() {
                Ok(Ok(profile)) => {
                    let url = profile.avatar.pick(200);
                    self.user_profile = Some(profile);
                    self.profile_loading = false;
                    self.profile_loaded = true;
                    self.profile_receiver = None;
                    if let Some(url) = url {
                        let streaming = self.streaming.clone();
                        let (tx, rx) = std::sync::mpsc::channel();
                        self.profile_avatar_receiver = Some(rx);
                        std::thread::spawn(move || {
                            if let Some(s) = streaming {
                                if let Ok(bytes) = s.fetch_bytes(&url) {
                                    let _ = tx.send(bytes);
                                }
                            }
                        });
                    }
                    ctx.request_relayout();
                }
                Ok(Err(_)) => {
                    self.profile_loading = false;
                    self.profile_loaded = true;
                    self.profile_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.profile_loading = false;
                    self.profile_receiver = None;
                }
            }
        }
        if let Some(rx) = &self.profile_avatar_receiver {
            if let Ok(data) = rx.try_recv() {
                if let Ok(img) = image::load_from_memory(&data) {
                    let side = 128_u32;
                    let square = img
                        .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                        .into_rgba8();
                    self.profile_avatar = Some(ctx.add_image(side, side, square.into_raw()));
                    self.profile_avatar_bytes = Some(data);
                }
                self.profile_avatar_receiver = None;
                ctx.request_relayout();
            }
        }
    }

    fn reapply_online_covers(&mut self, ctx: &mut Context) {
        if self.online_cover_bytes.is_empty() {
            return;
        }
        let library = self.playback.library.clone();
        for (uri, bytes) in &self.online_cover_bytes {
            if let Some(idx) = library
                .tracks
                .iter()
                .position(|t| t.uri.as_deref() == Some(uri))
            {
                if let Some(pic) = art::from_jpeg(bytes) {
                    self.art.extend_single(ctx, idx, pic);
                }
            }
        }
    }

    fn fetch_restored_covers(&mut self) {
        if self.restored_cover_receiver.is_some() {
            return;
        }
        let library = self.playback.library.clone();
        let urls: Vec<(usize, String)> = library
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| {
                let url = t.art_url.as_ref()?;
                if t.uri.is_some() && t.path.is_none() {
                    Some((i, url.clone()))
                } else {
                    None
                }
            })
            .collect();
        if urls.is_empty() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        self.restored_cover_receiver = Some(rx);
        let streaming = self.streaming.clone();
        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
        std::thread::spawn(move || {
            for (idx, url) in urls {
                let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                    let _ = tx.send((idx, bytes));
                    continue;
                }
                if let Some(s) = &streaming {
                    if let Ok(bytes) = s.fetch_bytes(&url) {
                        if let Some(f) = &cache_file {
                            let _ = std::fs::write(f, &bytes);
                        }
                        let _ = tx.send((idx, bytes));
                    }
                }
            }
        });
    }

    fn poll_restored_covers(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.restored_cover_receiver else { return };
        let mut got = false;
        loop {
            match rx.try_recv() {
                Ok((idx, bytes)) => {
                    got = true;
                    if let Some(pic) = art::from_jpeg(&bytes) {
                        self.art.extend_single(ctx, idx, pic);
                    }
                    if let Some(uri) = self.playback.library.tracks.get(idx).and_then(|t| t.uri.clone()) {
                        self.online_cover_bytes.insert(uri, bytes);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.restored_cover_receiver = None;
                    break;
                }
            }
        }
        if got {
            ctx.request_relayout();
        }
    }

    pub(crate) fn load_lyrics_for(&mut self, track_uri: &str) {
        if track_uri == self.lyrics_uri && (self.lyrics.is_some() || self.lyrics_loading) {
            return;
        }
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        self.lyrics = None;
        self.lyrics_uri = track_uri.to_owned();
        self.lyrics_loading = true;
        let uri = track_uri.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.lyrics_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_lyrics(&uri));
        });
    }

    fn poll_lyrics(&mut self, ctx: &mut Context) {
        let Some(rx) = &self.lyrics_receiver else { return };
        match rx.try_recv() {
            Ok(Ok(l)) => {
                self.lyrics = Some(l);
                self.lyrics_loading = false;
                self.lyrics_receiver = None;
                ctx.request_relayout();
            }
            Ok(Err(_)) => {
                self.lyrics_loading = false;
                self.lyrics_receiver = None;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.lyrics_loading = false;
                self.lyrics_receiver = None;
            }
        }
    }

    pub(crate) fn sync_like(&mut self, track: usize, time: f64) {
        let now_liked = self.playback.is_liked(track);
        if now_liked {
            self.like_toast_text = "Added to Liked Songs".into();
        } else {
            self.like_toast_text = "Removed from Liked Songs".into();
        }
        self.like_toast_at = Some(time);
        if let Some(uri) = self
            .playback
            .library
            .tracks
            .get(track)
            .and_then(|t| t.uri.as_ref())
        {
            if let Some(s) = &self.streaming {
                if now_liked {
                    s.like_track(uri);
                } else {
                    s.unlike_track(uri);
                }
            }
        }
        self.library_loaded_once = false;
    }

    pub(crate) fn is_following_artist(&self, uri: &str) -> bool {
        self.spotify_library
            .as_ref()
            .map_or(false, |lib| {
                lib.items.iter().any(|item| {
                    item.kind == catalog::LibraryKind::Artist && item.uri == uri
                })
            })
    }

    pub(crate) fn toggle_follow_artist(&mut self, uri: &str, name: &str, currently_following: bool, time: f64) {
        if let Some(s) = &self.streaming {
            if currently_following {
                s.unfollow_artist(uri);
                self.like_toast_text = format!("Unfollowed {name}");
            } else {
                s.follow_artist(uri);
                self.like_toast_text = format!("Following {name}");
            }
            self.like_toast_at = Some(time);
            self.library_loaded_once = false;
        }
    }

    pub(crate) fn open_spotify_detail(&mut self, uri: &str) {
        if self.spotify_detail_receiver.is_some() {
            return;
        }
        let streaming = match &self.streaming {
            Some(s) => s.clone(),
            None => return,
        };
        let uri = uri.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(streaming.load_entity_detail(&uri));
        });
        self.spotify_detail_receiver = Some(rx);
    }

    fn poll_spotify_detail(&mut self, ctx: &mut Context) {
        if let Some(rx) = &self.spotify_detail_receiver {
            match rx.try_recv() {
                Ok(Ok(detail)) => {
                    if let Some(id) = self.spotify_detail_cover.take() {
                        ctx.remove_image(id);
                    }
                    self.spotify_detail_cover_receiver = None;
                    let art_url = match &detail {
                        SpotifyDetail::Album(p) => p.art.pick(640),
                        SpotifyDetail::Playlist(p) => p.art.pick(640),
                        SpotifyDetail::Artist(p) => {
                            p.header_art.pick(640).or_else(|| p.art.pick(640))
                        }
                    };
                    if let Some(url) = art_url {
                        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                        let (tx, rx) = std::sync::mpsc::channel();
                        std::thread::spawn(move || {
                            let cache_file = cache_dir.as_ref().map(|d| d.join(img_cache_key(&url)));
                            if let Some(bytes) = cache_file.as_ref().and_then(|f| std::fs::read(f).ok()) {
                                let _ = tx.send(bytes);
                                return;
                            }
                            let rt = tokio::runtime::Builder::new_current_thread()
                                .enable_all()
                                .build()
                                .unwrap();
                            if let Ok(bytes) = rt.block_on(async {
                                let resp = reqwest::get(&url).await?;
                                resp.bytes().await
                            }) {
                                let bytes = bytes.to_vec();
                                if let Some(f) = &cache_file {
                                    let _ = std::fs::write(f, &bytes);
                                }
                                let _ = tx.send(bytes);
                            }
                        });
                        self.spotify_detail_cover_receiver = Some(rx);
                    }
                    // Request artist shelf and track thumbnails via art_cache.
                    let mut urls = Vec::new();
                    match &detail {
                        SpotifyDetail::Artist(artist) => {
                            for card in &artist.albums {
                                if let Some(url) = card.art.pick(640) { urls.push(url); }
                            }
                            for card in &artist.singles {
                                if let Some(url) = card.art.pick(640) { urls.push(url); }
                            }
                            for t in &artist.top_tracks {
                                if let Some(url) = t.art.pick(640) { urls.push(url); }
                            }
                        }
                        SpotifyDetail::Album(p) => {
                            for t in &p.tracks {
                                if let Some(url) = t.art.pick(640) { urls.push(url); }
                            }
                        }
                        SpotifyDetail::Playlist(p) => {
                            for t in &p.tracks {
                                if let Some(url) = t.art.pick(640) { urls.push(url); }
                            }
                        }
                    }
                    if !urls.is_empty() {
                        let cache_dir = self.streaming.as_ref().map(|s| s.img_cache_dir().to_owned());
                        self.art_cache.request(urls, cache_dir);
                    }
                    self.spotify_detail = Some(detail);
                    self.spotify_detail_receiver = None;
                    ctx.request_relayout();
                }
                Ok(Err(_)) => {
                    self.spotify_detail_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.spotify_detail_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        // Poll the cover image.
        if let Some(rx) = &self.spotify_detail_cover_receiver {
            match rx.try_recv() {
                Ok(data) => {
                    let side = 640_u32;
                    if let Ok(img) = image::load_from_memory(&data) {
                        let square = img
                            .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
                            .into_rgba8();
                        self.spotify_detail_cover = Some(ctx.add_image(side, side, square.into_raw()));
                        self.spotify_detail_cover_bytes = Some(data);
                        ctx.request_relayout();
                    }
                    self.spotify_detail_cover_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.spotify_detail_cover_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    /// Fires an online search on a background thread when the query changed long enough ago.
    pub(crate) fn maybe_online_search(&mut self, query: &str, now: f64) {
        let streaming = match &self.streaming {
            Some(s) if matches!(s.login_state(), streaming::LoginState::LoggedIn { .. }) => {
                s.clone()
            }
            _ => return,
        };
        let trimmed = query.trim();
        if trimmed.is_empty() {
            self.online_results.clear();
            self.online_query.clear();
            self.online_changed = None;
            return;
        }
        if trimmed == self.online_query {
            return;
        }
        match self.online_changed {
            Some(t) if now - t < 0.5 => return,
            None => {
                self.online_changed = Some(now);
                return;
            }
            _ => {}
        }
        self.online_query = trimmed.to_owned();
        self.online_searching = true;
        self.online_changed = None;
        let q = trimmed.to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.online_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(streaming.search(&q));
        });
    }

    /// Plays a set of online tracks starting at `index`, adding them to the library.
    pub(crate) fn play_online(&mut self, ctx: &mut Context, tracks: &[OnlineTrack], index: usize) {
        use library::{Collection, Kind, Track};

        let old = &self.playback.library;
        let base_track = old.tracks.len();
        let col_index = old.collections.len();

        let mut new_tracks: Vec<Track> = old
            .tracks
            .iter()
            .map(|t| Track {
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: t.album,
                seconds: t.seconds,
                path: t.path.clone(),
                genre: t.genre,
                uri: t.uri.clone(),
                art_url: t.art_url.clone(),
            })
            .collect();

        for t in tracks {
            new_tracks.push(Track {
                title: t.title.clone(),
                artist: t.artist.clone(),
                album: col_index,
                seconds: t.seconds,
                path: None,
                genre: "",
                uri: Some(t.uri.clone()),
                art_url: t.art_url.clone(),
            });
        }

        let collection = Collection {
            name: "Search results".into(),
            by: format!("{} songs from Spotify", tracks.len()),
            kind: Kind::Playlist,
            tracks: (base_track..base_track + tracks.len()).collect(),
        };

        let mut new_collections: Vec<Collection> = old
            .collections
            .iter()
            .map(|c| Collection {
                name: c.name.clone(),
                by: c.by.clone(),
                kind: c.kind,
                tracks: c.tracks.clone(),
            })
            .collect();
        new_collections.push(collection);

        let new_lib = Library {
            tracks: new_tracks,
            collections: new_collections,
            real: old.real,
        };
        let base = self.art.picture_count();
        let mut pictures = Vec::new();
        let mut track_arts = Vec::new();
        for t in tracks.iter() {
            let bytes = t.art_url.as_ref().and_then(|url| self.art_cache.get_bytes(url));
            if let Some(pic) = bytes.and_then(|b| art::from_jpeg(b)) {
                track_arts.push(base + pictures.len());
                pictures.push(pic);
            } else {
                track_arts.push(0);
            }
            if let Some(bytes) = bytes {
                self.online_cover_bytes.insert(t.uri.clone(), bytes.clone());
            }
        }

        self.playback
            .set_library(Arc::new(new_lib), &mut self.nav);
        self.art.extend(ctx, pictures, track_arts);

        self.playback.play(col_index, index);
        self.nav.player = true;
    }

    /// At the first page there is nowhere left to go: a phone leaves the app
    /// running behind, and the preview does nothing.
    fn back(&mut self, ctx: &mut Context) {
        if std::mem::take(&mut self.show_audio_outputs) {
            ctx.request_relayout();
            return;
        }
        if self.spotify_detail.is_some() {
            self.spotify_detail = None;
            if let Some(id) = self.spotify_detail_cover.take() {
                ctx.remove_image(id);
            }
            self.spotify_detail_cover_bytes = None;
            self.spotify_detail_cover_receiver = None;
            ctx.request_relayout();
            return;
        }
        if self.nav.back() {
            ctx.request_relayout();
        } else {
            ctx.move_to_background();
        }
    }
}

impl App for Rustify {
    fn host_window(&mut self, window: Arc<winit::window::Window>) {
        self.window_created(&window);
        if cfg!(target_os = "android") {
            self.needs_image_refresh = true;
        }
    }

    fn setup(&mut self, ctx: &mut Context) {
        ctx.theme.dark = true;
        ctx.theme.accent = kit::ACCENT;
        ctx.theme.body_size = 16.0;
        ctx.theme.control_height = 48.0;
        ctx.theme.scroll_bars = false;
        // The glass of the desktop app.
        ctx.theme.thick.blur = 28.0;
        ctx.theme.regular.blur = 21.0;
        ctx.theme.glass_tint = 0.22;
        let library = &self.playback.library;
        self.art.load(ctx, library.liked(), art::drawn(library));
    }

    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        #[cfg(target_os = "android")]
        {
            let a = ctx.safe_area();
            self.insets = Insets {
                top: a.top,
                right: a.right,
                bottom: a.bottom,
                left: a.left,
            };
        }
        // The back gesture of a phone, or Escape in the preview.
        if ctx.input.take_key(Key::Escape) || ctx.input.take_back() {
            self.back(ctx);
        }
        if self.needs_image_refresh {
            self.needs_image_refresh = false;
            self.refresh_all_images(ctx);
            self.refresh_frames = 5;
        }
        self.advance(ctx);
        self.screens(ctx);
        // What was just tapped is heard without waiting for the next frame.
        self.sync_sound();
        self.show_notice(ctx);
        self.show_like_toast(ctx);
        if self.playback.playing {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
        // Poll for BT connection completing.
        if self.bt_connecting.is_some() {
            #[cfg(target_os = "android")]
            {
                let outputs = service::audio_outputs();
                let bt = service::paired_bluetooth();
                let addr = self.bt_connecting.as_deref().unwrap_or("");
                let now_connected = bt.iter().any(|b| b.address == addr && b.connected)
                    || outputs.iter().any(|o| o.kind == device::AudioOutputKind::Bluetooth);
                self.audio_outputs = outputs;
                self.paired_bluetooth = bt;
                if now_connected {
                    self.bt_connecting = None;
                } else {
                    ctx.request_repaint_after(Duration::from_millis(500));
                }
            }
        }
        // Keep the frame loop alive while login or image loading is in progress,
        // or for a few frames after image refresh to fill all swapchain buffers.
        if self.spotify_home.is_none() || self.art_cache.has_pending() || self.refresh_frames > 0 {
            if self.refresh_frames > 0 { self.refresh_frames -= 1; }
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    #[cfg(target_os = "android")]
    fn frame_limit(&self) -> Option<Duration> {
        match self.frame_rate {
            0 => None,                                    // Max (display refresh)
            1 => Some(Duration::from_nanos(8_333_333)),   // 120 Hz
            2 => Some(Duration::from_nanos(11_111_111)),  // 90 Hz
            3 => Some(Duration::from_nanos(16_666_667)),  // 60 Hz
            _ => None,
        }
    }

    // With the window gone there are no frames, but the next song still has to start. On
    // Android a thread of its own does this, see `service`.
    fn minimized_interval(&self) -> Option<Duration> {
        (self.device.is_some() && self.playback.playing).then_some(Duration::from_millis(200))
    }

    fn minimized_update(&mut self) {
        self.sync_sound();
    }
}

/// How the window or activity is opened.
pub fn options() -> Options {
    Options {
        title: "Rustify mobile preview".into(),
        size: (412.0, 915.0),
        min_size: (320.0, 360.0),
        vsync: false,
        ..Default::default()
    }
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub fn android_main(app: rust_glass::AndroidApp) {
    #[cfg(target_os = "android")]
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("rustify"),
    );
    service::run(app);
}
