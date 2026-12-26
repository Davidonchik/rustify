use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};


fn parse_retry_seconds(msg: &str) -> Option<u64> {
    let i = msg.find("retry in ")? + 9;
    let rest = &msg[i..];
    let end = rest.find(|c: char| !c.is_ascii_digit())?;
    rest[..end].parse().ok()
}

use rustify_core::{
    ApiClient, AudioCache, AuthSession, Pathfinder, SpClient,
    actions, await_device_login, catalog, load_stored_session, lyrics,
};

#[derive(Clone)]
pub enum LoginState {
    LoggedOut,
    Pending { user_code: String, uri: String },
    LoggedIn { username: Option<String> },
    Failed(String),
}

pub struct OnlineTrack {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub seconds: f32,
    pub uri: String,
    pub art_url: Option<String>,
    pub cover: Option<Vec<u8>>,
}

#[derive(Clone)]
pub struct SearchCard {
    pub title: String,
    pub subtitle: String,
    pub uri: String,
    pub art_url: Option<String>,
    pub kind: rustify_core::catalog::EntityKind,
    pub round: bool,
}

pub struct OnlineSearchResults {
    pub top: Option<SearchCard>,
    pub tracks: Vec<OnlineTrack>,
    pub albums: Vec<SearchCard>,
    pub artists: Vec<SearchCard>,
    pub playlists: Vec<SearchCard>,
}

impl OnlineSearchResults {
    pub fn new() -> Self {
        Self { top: None, tracks: Vec::new(), albums: Vec::new(), artists: Vec::new(), playlists: Vec::new() }
    }

    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty() && self.albums.is_empty() && self.artists.is_empty() && self.playlists.is_empty()
    }

    pub fn clear(&mut self) {
        self.tracks.clear();
        self.albums.clear();
        self.artists.clear();
        self.playlists.clear();
    }
}

struct Session {
    sp: SpClient,
    pathfinder: Pathfinder,
}

pub struct Streaming {
    rt: tokio::runtime::Runtime,
    state: Arc<Mutex<LoginState>>,
    session: Arc<Mutex<Option<Session>>>,
    cache: Option<AudioCache>,
    img_cache_dir: PathBuf,
    retry_notice: Arc<Mutex<Option<String>>>,
}

impl Streaming {
    pub fn new(data_dir: PathBuf) -> Self {
        #[allow(deprecated)]
        unsafe {
            std::env::set_var("XDG_DATA_HOME", &data_dir);
        }
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(2)
            .build()
            .expect("a tokio runtime");
        let cache_dir = data_dir.join("rustify").join("audio-cache");
        let _ = std::fs::create_dir_all(&cache_dir);
        let cache = Some(AudioCache::new(cache_dir, 512 * 1024 * 1024));
        let img_cache_dir = data_dir.join("rustify").join("img-cache");
        let _ = std::fs::create_dir_all(&img_cache_dir);
        let state = Arc::new(Mutex::new(LoginState::LoggedOut));
        let session = Arc::new(Mutex::new(None));
        let retry_notice = Arc::new(Mutex::new(None));
        let mut streaming = Self {
            rt,
            state,
            session,
            cache,
            img_cache_dir,
            retry_notice,
        };
        streaming.try_restore();
        streaming
    }

    pub fn img_cache_dir(&self) -> &Path {
        &self.img_cache_dir
    }

    pub fn take_retry_notice(&self) -> Option<String> {
        self.retry_notice
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn login_state(&self) -> LoginState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn logout(&self) {
        let _ = rustify_core::login::logout();
        self.set_state(LoginState::LoggedOut);
        *self.session.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    fn set_state(&self, new: LoginState) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = new;
    }

    fn set_session(&self, api: ApiClient) {
        let pathfinder = Pathfinder::new(api.clone());
        let sp = SpClient::new(api);
        *self.session.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Session { sp, pathfinder });
    }

    fn try_restore(&mut self) {
        if let Some(stored) = load_stored_session() {
            match self.rt.block_on(AuthSession::from_default()) {
                Ok(auth) => {
                    let api = ApiClient::from_session(&auth);
                    self.set_session(api);
                    self.set_state(LoginState::LoggedIn {
                        username: stored.username,
                    });
                }
                Err(e) => {
                    eprintln!("rustify: session restore failed: {e}");
                }
            }
        }
    }

    pub fn start_login(&self) {
        let state = self.state.clone();
        let session = self.session.clone();
        self.rt.spawn(async move {
            let scope = rustify_core::login::DEFAULT_SCOPES;
            let state2 = state.clone();
            let result = await_device_login(scope, |code, status| {
                if status == "pending" {
                    *state2.lock().unwrap_or_else(|e| e.into_inner()) = LoginState::Pending {
                        user_code: code.user_code.clone(),
                        uri: code.verification_uri_complete.clone(),
                    };
                }
            })
            .await;
            match result {
                Ok(login) => {
                    let username = login.username.clone();
                    match AuthSession::from_default().await {
                        Ok(auth) => {
                            let api = ApiClient::from_session(&auth);
                            let pathfinder = Pathfinder::new(api.clone());
                            let sp = SpClient::new(api);
                            *session.lock().unwrap_or_else(|e| e.into_inner()) =
                                Some(Session { sp, pathfinder });
                            *state.lock().unwrap_or_else(|e| e.into_inner()) =
                                LoginState::LoggedIn { username };
                        }
                        Err(e) => {
                            *state.lock().unwrap_or_else(|e| e.into_inner()) =
                                LoginState::Failed(e.to_string());
                        }
                    }
                }
                Err(e) => {
                    *state.lock().unwrap_or_else(|e| e.into_inner()) =
                        LoginState::Failed(e.to_string());
                }
            }
        });
    }

    pub fn load_library(&self) -> Result<catalog::LibraryV3, String> {
        let session = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.pathfinder.clone());
        let Some(pathfinder) = session else {
            return Err("not logged in".into());
        };
        let username = match &*self.state.lock().unwrap_or_else(|e| e.into_inner()) {
            LoginState::LoggedIn { username } => username.clone(),
            _ => None,
        };
        self.rt
            .block_on(catalog::load_library_v3(&pathfinder, username.as_deref()))
            .map_err(|e| e.to_string())
    }

    pub fn load_home(&self, facet: &str) -> Result<catalog::HomeData, String> {
        let session = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.pathfinder.clone());
        let Some(pathfinder) = session else {
            return Err("not logged in".into());
        };
        self.rt
            .block_on(catalog::load_home(&pathfinder, facet))
            .map_err(|e| e.to_string())
    }

    pub fn search(&self, query: &str) -> Result<OnlineSearchResults, String> {
        let session = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.pathfinder.clone());
        let Some(pathfinder) = session else {
            return Err("not logged in".into());
        };
        let result = self
            .rt
            .block_on(pathfinder.search_desktop(query))
            .map_err(|e| e.to_string())?;
        let data = catalog::parse_search(&result, query);
        let tracks: Vec<OnlineTrack> = data
            .tracks
            .into_iter()
            .filter(|t| t.playable)
            .map(|t| OnlineTrack {
                title: t.title,
                artist: t.artist_names,
                album: t
                    .album
                    .as_ref()
                    .map_or_else(String::new, |a| a.name.clone()),
                seconds: t.duration_ms as f32 / 1000.0,
                uri: t.uri,
                art_url: t.art.pick(300),
                cover: None,
            })
            .collect();
        let to_card = |c: catalog::Card| SearchCard {
            title: c.title,
            subtitle: c.subtitle,
            uri: c.uri,
            art_url: c.art.pick(300),
            kind: c.kind,
            round: c.round,
        };
        let top = data.top.map(|t| match t {
            catalog::TopResult::Card(c) => to_card(c),
            catalog::TopResult::Track(t) => SearchCard {
                title: t.title,
                subtitle: t.artist_names,
                uri: t.uri,
                art_url: t.art.pick(300),
                kind: catalog::EntityKind::Track,
                round: false,
            },
        });
        Ok(OnlineSearchResults {
            top,
            tracks,
            albums: data.albums.into_iter().map(to_card).collect(),
            artists: data.artists.into_iter().map(to_card).collect(),
            playlists: data.playlists.into_iter().map(to_card).collect(),
        })
    }

    pub fn load_browse(&self) -> Result<Vec<catalog::BrowseCard>, String> {
        let session = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.pathfinder.clone());
        let Some(pathfinder) = session else {
            return Err("not logged in".into());
        };
        self.rt
            .block_on(catalog::load_browse(&pathfinder))
            .map_err(|e| e.to_string())
    }

    pub fn load_recents(&self) -> Result<catalog::RecentsPage, String> {
        let session = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.pathfinder.clone());
        let Some(pathfinder) = session else {
            return Err("not logged in".into());
        };
        self.rt
            .block_on(catalog::load_recents(&pathfinder, 0, 30))
            .map_err(|e| e.to_string())
    }

    pub(crate) fn load_entity_detail(&self, uri: &str) -> Result<crate::SpotifyDetail, String> {
        let session = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let session = session.as_ref().ok_or("not logged in")?;
        let is_liked = uri == catalog::COLLECTION_TRACKS_URI
            || uri == "spotify:user:@:collection"
            || uri == "spotify:collection";
        if is_liked {
            let username = match &*self.state.lock().unwrap_or_else(|e| e.into_inner()) {
                LoginState::LoggedIn { username } => username.clone(),
                _ => None,
            };
            let page = self
                .rt
                .block_on(catalog::load_liked_songs_for(
                    &session.sp,
                    session.sp.api(),
                    username.as_deref(),
                ))
                .map_err(|e| e.to_string())?;
            Ok(crate::SpotifyDetail::Playlist(page))
        } else if uri.contains(":playlist:") {
            let page = self
                .rt
                .block_on(catalog::load_playlist(&session.sp, session.sp.api(), uri))
                .map_err(|e| e.to_string())?;
            Ok(crate::SpotifyDetail::Playlist(page))
        } else if uri.contains(":album:") {
            let page = self
                .rt
                .block_on(catalog::load_album(&session.pathfinder, uri))
                .map_err(|e| e.to_string())?;
            Ok(crate::SpotifyDetail::Album(page))
        } else if uri.contains(":artist:") {
            let page = self
                .rt
                .block_on(catalog::load_artist(&session.pathfinder, uri))
                .map_err(|e| e.to_string())?;
            Ok(crate::SpotifyDetail::Artist(page))
        } else {
            Err("unsupported entity type".into())
        }
    }

    pub fn fetch(&self, uri: &str) -> Result<Arc<Vec<u8>>, String> {
        let sp = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.sp.clone());
        let Some(sp) = sp else {
            return Err("not logged in".into());
        };
        let cache = self.cache.as_ref();
        let uri = uri.to_owned();
        let notice = self.retry_notice.clone();
        self.rt
            .block_on(async {
                for attempt in 0..3 {
                    match sp.fetch_decrypted_ogg_cached(&uri, cache).await {
                        Ok(audio) => {
                            *notice.lock().unwrap_or_else(|e| e.into_inner()) = None;
                            return Ok(audio);
                        }
                        Err(e) => {
                            let msg = e.to_string();
                            let is_rate_limit =
                                msg.contains("429") || msg.contains("rate");
                            if !is_rate_limit || attempt == 2 {
                                *notice.lock().unwrap_or_else(|e| e.into_inner()) = None;
                                return Err(e);
                            }
                            let wait = parse_retry_seconds(&msg).unwrap_or(5 + attempt * 10);
                            eprintln!("rustify: 429 on {uri}, waiting {wait}s");
                            *notice.lock().unwrap_or_else(|e| e.into_inner()) =
                                Some(format!("Loading\u{2026} retrying in {wait}s"));
                            tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                        }
                    }
                }
                unreachable!()
            })
            .map(|(_format, data)| data)
            .map_err(|e| e.to_string())
    }

    pub fn fetch_bytes(&self, url: &str) -> Result<Vec<u8>, String> {
        let url = url.to_owned();
        self.rt
            .block_on(async {
                let resp = reqwest::get(&url).await.map_err(|e| e.to_string())?;
                resp.bytes()
                    .await
                    .map(|b| b.to_vec())
                    .map_err(|e| e.to_string())
            })
    }

    pub fn load_profile(&self) -> Result<actions::UserProfile, String> {
        let api = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.sp.api().clone());
        let Some(api) = api else {
            return Err("not logged in".into());
        };
        self.rt
            .block_on(async { actions::load_profile(&api).await })
            .map_err(|e| e.to_string())
    }

    pub fn like_track(&self, uri: &str) {
        let api = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.sp.api().clone());
        let Some(api) = api else { return };
        let uris = vec![uri.to_owned()];
        self.rt.spawn(async move {
            if let Err(e) = actions::like_tracks(&api, &uris).await {
                eprintln!("rustify: like failed: {e}");
            }
        });
    }

    pub fn unlike_track(&self, uri: &str) {
        let api = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.sp.api().clone());
        let Some(api) = api else { return };
        let uris = vec![uri.to_owned()];
        self.rt.spawn(async move {
            if let Err(e) = actions::unlike_tracks(&api, &uris).await {
                eprintln!("rustify: unlike failed: {e}");
            }
        });
    }

    pub fn follow_artist(&self, uri: &str) {
        let api = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.sp.api().clone());
        let Some(api) = api else { return };
        let usernames = vec![uri.to_owned()];
        self.rt.spawn(async move {
            if let Err(e) = actions::follow_users(&api, &usernames).await {
                eprintln!("rustify: follow failed: {e}");
            }
        });
    }

    pub fn unfollow_artist(&self, uri: &str) {
        let api = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.sp.api().clone());
        let Some(api) = api else { return };
        let usernames = vec![uri.to_owned()];
        self.rt.spawn(async move {
            if let Err(e) = actions::unfollow_users(&api, &usernames).await {
                eprintln!("rustify: unfollow failed: {e}");
            }
        });
    }

    pub fn load_lyrics(&self, track_uri: &str) -> Result<lyrics::Lyrics, String> {
        let api = self
            .session
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|s| s.sp.api().clone());
        let Some(api) = api else {
            return Err("not logged in".into());
        };
        let uri = track_uri.to_owned();
        self.rt
            .block_on(async { lyrics::load_lyrics(&api, &uri).await })
            .map_err(|e| e.to_string())
    }
}
