//! Network and blocking work live outside the render loop. Each signed-in
//! session owns a separate channel, so a late reply cannot reach a new account.
use super::*;
use native::decode_canvas;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};

/// No request is waited for longer than this. A stalled network never answers by itself.
const PATIENCE: Duration = Duration::from_secs(40);

/// The answer, or `None` when it failed or did not come in time.
async fn in_time<T, E>(work: impl Future<Output = Result<T, E>>) -> Option<T> {
    tokio::time::timeout(PATIENCE, work).await.ok()?.ok()
}

pub enum DownloadOutcome {
    Done(Box<OfflinePlaylist>),
    Cancelled,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct ExportSummary {
    pub saved: usize,
    pub failed: usize,
    pub last: String,
}

pub enum ExportOutcome {
    Done(ExportSummary),
    Cancelled,
    Failed(String),
}

pub enum Event {
    Outputs(Vec<(String, String)>),
    Account(String, String),
    Saved(String, Option<bool>),
    Page(Route, u64, Result<Arc<Page>, &'static str>),
    /// An unchanged collection needs no new page. A failed check keeps the last good one.
    Likes(u64, Result<Option<Arc<Page>>, ()>),
    /// A shared playlist checked for changes on another device.
    SharedPlaylist(u64, Result<Option<Arc<Page>>, ()>),
    /// `Err(true)` if the server does not have the picture. The bool is true
    /// when the bytes came from a local/disk cache and should show without a fade.
    Art(String, Result<(u32, u32, Vec<u8>, u32, Vec<u8>), bool>, bool),
    SearchMore(Route, SearchGroup, u64, Result<SearchData, &'static str>),
    Canvas(String, u64, Result<Option<canvas::CanvasInfo>, ()>),
    Movie(String, u64, Vec<Arc<Vec<u8>>>),
    /// Spotify's Mix of a playlist: whether it is mixed there and its chosen transitions.
    PlaylistMix(String, Result<rustify_core::mix::PlaylistMix, &'static str>),
    History(Option<Vec<RecentItem>>),
    /// The chips above the liked songs, and the tags of some of those songs.
    Moods(Vec<rustify_core::moods::Mood>),
    Tags(HashMap<String, Vec<String>>),
    Suggestions(rustify_core::catalog::Suggestions),
    Changed(Result<Option<String>, &'static str>),
    Picked(Option<String>),
    Scanned(bool),
    /// The songs of these folders and files are off the list.
    Forgotten(Vec<String>),
    Cache(Option<u64>),
    ArtistYear(String, Option<u32>),
    DjAccess(Option<bool>),
    /// Songs in the history, with their artists.
    Played(Vec<Track>),
    /// What is said in this episode.
    Transcript(String, Result<podcast::Transcript, &'static str>),
    /// What it is made from, the number of the request, and the playlist.
    Radio(String, u64, Result<String, &'static str>),
    LibraryFolder(String, u64, Result<Vec<LibraryItem>, &'static str>),
    Credits(String, Result<TrackCredits, &'static str>),
    /// A feed of previews, from which song on, and those with the place of the next ones.
    Feed(String, u64, Result<(Vec<rustify_core::feed::Preview>, Option<u64>), &'static str>),
    /// The sound of a preview by its address.
    Clip(String, Option<Vec<u8>>),
    Readings(String, Vec<rustify_core::readings::LineReading>),
    ConnectTracks(Vec<String>, Vec<(String, Track)>),
    DownloadProgress(String, String, usize, usize),
    DownloadDone(String, DownloadOutcome),
    DownloadRemoved(Result<Option<OfflineManifest>, ()>),
    ExportProgress(u64, String, usize, usize),
    ExportDone(u64, ExportOutcome),
    ProfileSaved(String, String, Result<(), ()>),
    Person(String, Person),
    /// The name to show, and whether it worked.
    PersonChanged(String, String, PersonChange, bool),
    /// The songs that recommendations are not made from.
    Ignored(Option<Vec<String>>),
    /// A song, whether it was to be ignored, and whether that was saved.
    IgnoreChanged(String, bool, bool),
    PickedDownloadFolder(Option<String>),
    PickedCover(String, Option<String>),
    /// The listening activity list, with the request number it answers.
    Friends(
        u64,
        Result<Vec<rustify_core::friends::FriendActivity>, rustify_core::friends::FriendsError>,
    ),
}
#[derive(Clone)]
pub struct Jobs {
    pub api: ApiClient,
    pub user: String,
    pub tx: mpsc::Sender<Event>,
    pub limit: Arc<tokio::sync::Semaphore>,
    pub tracks: Arc<std::sync::Mutex<HashMap<String, Track>>>,
    pub show_sort: Arc<std::sync::Mutex<HashMap<String, EpisodeSort>>>,
}
fn accept_shared_refresh(previous: &PlaylistPage, mut page: PlaylistPage) -> Option<PlaylistPage> {
    if page.members_unknown {
        if !previous.members_unknown {
            page.members = previous.members.clone();
            page.members_unknown = false;
        } else if !previous.members.is_empty() {
            page.members = previous.members.clone();
        }
    }
    if same_playlist(previous, &page) { None } else { Some(page) }
}
impl Jobs {
    pub fn send(&self, event: Event) {
        let _ = self.tx.send(event);
    }
    pub fn check_saved(&self, uri: String) {
        let j = self.clone();
        tokio::spawn(async move {
            let result = in_time(actions::are_in_library(&j.api, std::slice::from_ref(&uri))).await;
            let saved = result.and_then(|rows| rows.first().map(|(_, value)| *value));
            j.send(Event::Saved(uri, saved));
        });
    }
    /// Changes the display name of the signed-in listener.
    pub fn set_profile_name(&self, username: String, name: String) {
        let j = self.clone();
        tokio::spawn(async move {
            let sp = SpClient::new(j.api.clone());
            let res = sp.edit_profile_name(&username, &name).await.map_err(|_| ());
            j.send(Event::ProfileSaved(username, name, res));
        });
    }
    pub fn person(&self, username: String) {
        let j = self.clone();
        tokio::spawn(async move {
            let sp = SpClient::new(j.api.clone());
            let (hidden, blocked) = tokio::join!(in_time(sp.activity_hidden(&username)), in_time(sp.is_blocking(&j.user, &username)));
            let known = hidden.is_some() && blocked.is_some();
            j.send(Event::Person(username, Person { hidden: hidden.flatten(), blocked: blocked.unwrap_or(false), known }));
        });
    }
    /// Asks for the `chips` above the liked songs, and for the tags of these songs.
    pub fn moods(&self, chips: bool, uris: Vec<String>) {
        let j = self.clone();
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                j.send(Event::Moods(lab::fixture::moods()));
                return j.send(Event::Tags(lab::fixture::tags(&uris)));
            }
            let sp = SpClient::new(j.api.clone());
            if chips {
                match in_time(sp.liked_moods()).await {
                    Some(chips) if !chips.is_empty() => j.send(Event::Moods(chips)),
                    _ => return,
                }
            }
            // What has arrived stays, and the rest is asked for on the next visit.
            for batch in uris.chunks(rustify_core::moods::TAG_BATCH) {
                match in_time(sp.tags(batch)).await {
                    Some(tags) => j.send(Event::Tags(tags)),
                    None => break,
                }
            }
        });
    }
    pub fn ignored(&self) {
        let j = self.clone();
        tokio::spawn(async move {
            let songs = in_time(SpClient::new(j.api.clone()).ignored_songs(&j.user)).await;
            j.send(Event::Ignored(songs))
        });
    }
    pub fn ignore(&self, uri: String, ignore: bool) {
        let j = self.clone();
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                return j.send(Event::IgnoreChanged(uri, ignore, true));
            }
            let done = in_time(SpClient::new(j.api.clone()).ignore_song(&j.user, &uri, ignore)).await;
            j.send(Event::IgnoreChanged(uri, ignore, done.is_some()));
        });
    }
    pub fn change_person(&self, username: String, name: String, change: PersonChange) {
        let j = self.clone();
        tokio::spawn(async move {
            let sp = SpClient::new(j.api.clone());
            let done = match change {
                PersonChange::Hide(hide) => in_time(sp.hide_activity(&username, hide)).await,
                PersonChange::Block(block) => in_time(sp.block_user(&j.user, &username, block)).await,
            };
            j.send(Event::PersonChanged(username, name, change, done.is_some()));
        });
    }
    pub fn episode_sort(&self, uri: &str) -> EpisodeSort {
        self.show_sort
            .lock()
            .ok()
            .and_then(|sorts| sorts.get(uri).copied())
            .unwrap_or_default()
    }
    pub fn dj_access(&self) {
        let j = self.clone();
        tokio::spawn(async move {
            let available = rustify_core::dj::available(&j.api).await;
            j.send(Event::DjAccess(available))
        });
    }
    pub fn artist_year(&self, uri: String, total: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let year = rustify_core::catalog::load_artist_first_year(&pf, &uri, total).await;
            j.send(Event::ArtistYear(uri, year));
        });
    }
    pub fn load(&self, r: Route, id: u64) {
        let j = self.clone();
        if r == Route::Profile {
            let profile = self.clone();
            tokio::spawn(async move {
                if let Ok((plan, market)) = actions::account_summary(&profile.api).await {
                    profile.send(Event::Account(plan, market))
                }
            });
        }
        tokio::spawn(async move {
            let data = tokio::time::timeout(Duration::from_secs(40), j.fetch(&r))
                .await
                .map_err(|_| tr("Request timed out. Try again."))
                .and_then(|x| x.map(Arc::new).map_err(|e| friendly(&e.to_string())));
            j.send(Event::Page(r, id, data));
        });
    }
    pub fn refresh_likes(&self, id: u64, previous: Arc<Page>, retry: bool) {
        let j = self.clone();
        tokio::spawn(async move {
            let Page::List(list) = previous.as_ref() else { return j.send(Event::Likes(id, Err(()))) };
            #[cfg(feature = "lab")]
            if let Some(page) = lab::fixture::page(&Route::item(LIKED)).await {
                return j.send(Event::Likes(id, page.map(|p| Some(Arc::new(p))).map_err(|_| ())));
            }
            // On a return after a failure, try the usual playlist fallback too.
            // Never replace a live collection with an older offline download.
            if retry {
                let result = in_time(j.fetch_online(&Route::item(LIKED))).await;
                return j.send(Event::Likes(id, result.map(|p| Some(Arc::new(p))).ok_or(())));
            }
            let pf = Pathfinder::new(j.api.clone());
            let result = in_time(refresh_liked_songs(&pf, list)).await
                .ok_or(()).map(|p| p.map(|l| Arc::new(Page::List(l))));
            j.send(Event::Likes(id, result));
        });
    }
    pub fn refresh_shared_playlist(&self, id: u64, previous: Arc<Page>) {
        let j = self.clone();
        tokio::spawn(async move {
            let Page::List(prev) = previous.as_ref() else { return j.send(Event::SharedPlaylist(id, Err(()))) };
            #[cfg(feature = "lab")]
            if let Some(page) = lab::fixture::page(&Route::item(&prev.uri)).await {
                return j.send(Event::SharedPlaylist(id, page.map(|p| Some(Arc::new(p))).map_err(|_| ())));
            }
            let result = in_time(async {
                let user = (!j.user.is_empty()).then_some(j.user.as_str());
                let page = refresh_shared_playlist_page(&j.api, &prev.uri, user).await?;
                Ok::<_, SpotifyError>(accept_shared_refresh(prev, page).map(|p| Arc::new(Page::List(p))))
            })
            .await;
            j.send(Event::SharedPlaylist(id, result.ok_or(())));
        });
    }
    pub fn search_more(&self, r: Route, query: String, group: SearchGroup, offset: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            #[cfg(feature = "lab")]
            if let Some(page) = lab::fixture::page(&r).await {
                let more = match page {
                    Ok(Page::Search(s)) => Ok(s),
                    _ => Err(tr("Request timed out. Try again.")),
                };
                return j.send(Event::SearchMore(r, group, offset, more));
            }
            let data = tokio::time::timeout(
                Duration::from_secs(40),
                load_search_page(&pf, &query, group, offset),
            )
            .await
            .map_err(|_| tr("Request timed out. Try again."))
            .and_then(|x| x.map_err(|e| friendly(&e.to_string())));
            j.send(Event::SearchMore(r, group, offset, data));
        });
    }
    pub(crate) async fn fetch(&self, r: &Route) -> Result<Page, SpotifyError> {
        #[cfg(feature = "lab")]
        if let Some(page) = lab::fixture::page(r).await {
            return page.map(|mut page| {
                if let Page::Show(show, tracks) = &mut page {
                    if show.show.is_podcast && self.episode_sort(&show.show.uri) == EpisodeSort::Newest {
                        show.episodes.reverse();
                        tracks.reverse();
                    }
                }
                page
            });
        }
        match self.fetch_online(r).await {
            Ok(page) => Ok(page),
            Err(e) => {
                let offline = OfflineManifest::load_default();
                match r {
                    Route::Item(u, _) => offline
                        .get(u)
                        .map(|p| match p.kind {
                            OfflineKind::Album => Page::Album(p.to_album()),
                            OfflineKind::Playlist => Page::List(p.to_page()),
                        })
                        .ok_or(e),
                    Route::Library(f) if f.is_empty() && !offline.is_empty() => {
                        Ok(Page::Library(offline.library()))
                    }
                    _ => Err(e),
                }
            }
        }
    }

    async fn fetch_online(&self, r: &Route) -> Result<Page, SpotifyError> {
        let api = &self.api;
        let pf = Pathfinder::new(api.clone());
        let sp = SpClient::new(api.clone());
        let user = (!self.user.is_empty()).then_some(self.user.as_str());
        Ok(match r {
            Route::Home(f) if f == WHATS_NEW => {
                let cards = load_whats_new(&pf).await?.into_iter().map(|(c, stamp)| {
                    let day = pages::day(&stamp, false);
                    Card { subtitle: [c.subtitle.as_str(), &day].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "), ..c }
                });
                let all = HomeSection { cards: cards.collect(), ..Default::default() };
                Page::Home(HomeData { sections: vec![all], ..Default::default() })
            }
            Route::Home(f) => {
                #[cfg(feature = "lab")]
                if f.is_empty() {
                    self.write_reports()
                }
                Page::Home(load_home(&pf, f).await?)
            }
            Route::Search(q) if q.is_empty() => Page::Browse(load_browse(&pf).await?),
            Route::Genre(u) => Page::Genre(load_genre(&pf, u).await?),
            Route::Search(q) => {
                Page::Search(load_search(&pf, q).await?)
            }
            Route::Library(f) => Page::Library(if f.is_empty() {
                load_library_v3(&pf, user).await?
            } else {
                load_library_folder(&pf, user, Some(f)).await?
            }),
            Route::Item(u, offset) => match u.split(':').nth(1) {
                Some("album") => Page::Album(load_album(&pf, u).await?),
                Some("artist") => Page::Artist(load_artist(&pf, u).await?),
                Some("show") => {
                    let p = match self.episode_sort(u) {
                        EpisodeSort::Oldest => podcast::load_show_oldest(&pf, u, *offset, 40).await?,
                        EpisodeSort::Newest => podcast::load_show(&pf, u, *offset, 40).await?,
                    };
                    let tracks = p.episodes.iter().map(|e| e.as_track()).collect();
                    Page::Show(p, tracks)
                }
                Some("episode") => Page::Episode(podcast::load_episode(&pf, u).await?),
                Some("track") => Page::Track(load_track(&pf, u).await?),
                Some("collection") if u == LIKED => {
                    Page::List(load_liked_songs_for(&sp, api, user).await?)
                }
                _ => Page::List(load_playlist_for(&sp, api, u, user).await?),
            },
            Route::User(u) => {
                let (profile, follow) = tokio::join!(
                    load_user_profile(&sp, u),
                    actions::is_following_users(api, std::slice::from_ref(u))
                );
                let mut profile = profile?;
                if let Ok(f) = follow {
                    if let Some((_, on)) = f.first() {
                        profile.is_following = *on;
                    }
                }
                if profile.is_current_user {
                    if let Ok(top) = load_user_top_artists(&pf, 10).await {
                        profile.top_artists = top;
                    }
                }
                Page::User(profile)
            }
            Route::Recents(n) => Page::Recent(load_recents(&pf, *n, 50).await?),
            Route::Profile | Route::Settings => Page::Profile(actions::load_profile(api).await?),
            Route::Files => Page::Files(
                tokio::task::spawn_blocking(local_files::all_tracks)
                    .await
                    .unwrap_or_default(),
            ),
            Route::Lyrics(u) => Page::Lyrics(lyrics::load_lyrics(api, u).await?),
            Route::Records(u) => Page::Records(load_artist_records(&pf, u).await?),
            Route::Genre(u) => Page::Genre(load_genre(&pf, u).await?),
            Route::Author(u) => Page::Genre(load_author(&sp, &pf, u).await?),
            Route::Section(u) => {
                let s = load_home_section(&pf, u).await?;
                Page::Cards(CardPage { title: s.title, subtitle: s.subtitle, cards: s.cards, cut: s.cut, from: None })
            }
            Route::Shelf(u, shelf) => {
                let (name, cards) = load_artist_shelf(&pf, u, *shelf).await?;
                Page::Cards(CardPage { title: pages::shelf_title(*shelf, &name), cards, ..Default::default() })
            }
            Route::Cards(_) | Route::Themes | Route::Theme(_) => {
                return Err(SpotifyError::Status {
                    status: 200,
                    body: "card pages are local".into(),
                });
            }
        })
    }
    /// `full` keeps up to 1280 pixels instead of [`COVER_PX`].
    pub fn image(&self, url: String, avatar: bool, full: bool) {
        fn local_cover_bytes(url: &str) -> Option<Vec<u8>> {
            use std::path::Component;
            let raw = url.strip_prefix("rustify-cover:")?;
            let path = PathBuf::from(raw);
            let covers = rustify_core::user_data::data_dir().join("covers");
            if !path.is_absolute()
                || !path.starts_with(&covers)
                || path.components().any(|c| c == Component::ParentDir)
            {
                return None;
            }
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if !meta.file_type().is_file() || meta.len() > 8 * 1024 * 1024 {
                return None;
            }
            std::fs::read(&path).ok()
        }
        let j = self.clone();
        tokio::spawn(async move {
            // The profile photo has its own slot, even while Home is fetching covers.
            let _slot = if avatar {
                None
            } else {
                let Ok(slot) = j.limit.acquire().await else {
                    return;
                };
                Some(slot)
            };
            let (data, gone, cached) = if let Some(bytes) = themes::bundled(&url).or_else(|| local_cover_bytes(&url)) {
                (Some(bytes), false, true)
            } else if let Some(bytes) = cover_cache::load(&url) {
                (Some(bytes), false, true)
            } else {
                let data = tokio::time::timeout(
                    Duration::from_secs(14),
                    j.api
                        .get_public_bytes(&url, &[("User-Agent", "Spotify/1.3.14.3042")]),
                )
                .await;
                let gone = matches!(&data, Ok(Err(SpotifyError::Status { status: 404, .. })));
                let data = data.ok().and_then(Result::ok);
                if let Some(bytes) = &data {
                    cover_cache::store(&url, bytes);
                }
                #[cfg(feature = "lab")]
                let data = data.or_else(|| lab::fixture::image(&url));
                (data, gone, false)
            };
            let img = tokio::task::spawn_blocking(move || {
                let data = data?;
                let img = image::load_from_memory(&data).ok()?;
                drop(data);
                let avg = img.thumbnail_exact(1, 1).to_rgb8().get_pixel(0, 0).0;
                let mut backdrop = img.thumbnail_exact(80, 80).blur(3.2).to_rgba8().into_raw();
                // Lift dark covers and preserve the original hue under the contrast scrim.
                for px in backdrop.chunks_exact_mut(4) {
                    let l = (px[0] as f32 + px[1] as f32 + px[2] as f32) / 3.;
                    for c in &mut px[..3] {
                        *c = (l * 1.12 + (*c as f32 - l) * 1.62).clamp(0., 255.) as u8
                    }
                }
                // The big player at a scale of 2. Larger originals only cost memory.
                let most = if full { 1280 } else { COVER_PX };
                let img = if img.width().max(img.height()) > most {
                    img.resize(most, most, image::imageops::FilterType::Lanczos3)
                } else {
                    img
                };
                Some((
                    img.width(),
                    img.height(),
                    img.into_rgba8().into_raw(),
                    u32::from_be_bytes([0, avg[0], avg[1], avg[2]]),
                    backdrop,
                ))
            })
            .await
            .ok()
            .flatten();
            if img.is_none() && cached {
                cover_cache::forget(&url)
            }
            j.send(Event::Art(url, img.ok_or(gone), cached));
        });
    }
    pub fn tempos(&self, uris: Vec<String>, tx: mpsc::Sender<mixer::Loaded>) {
        let sp = SpClient::new(self.api.clone());
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                let _ = tx.send(mixer::Loaded::Tempos(Some(lab::fixture::tempos(&uris))));
                let _ = tx.send(mixer::Loaded::TemposEnd);
                return;
            }
            // What has arrived stays, also when a later request of a long list fails.
            for batch in uris.chunks(rustify_core::mix::TEMPO_BATCH) {
                let tempos = sp.tempos(batch).await.ok();
                let failed = tempos.is_none();
                let _ = tx.send(mixer::Loaded::Tempos(tempos));
                if failed {
                    break;
                }
            }
            let _ = tx.send(mixer::Loaded::TemposEnd);
            crate::tray::wake()
        });
    }
    /// The best order for a mixed list, whose places are those of the `items` and of the `rest`, which
    /// comes last. Long ones take a moment.
    pub fn arrange(&self, uri: String, key: u64, items: Vec<rustify_core::mix::order::Item>, first: usize, [heard, rest]: [Vec<usize>; 2], tx: mpsc::Sender<mixer::Loaded>) {
        tokio::task::spawn_blocking(move || {
            let order = rustify_core::mix::order::arrange(&items, first).into_iter().map(|i| heard[i]).chain(rest).collect();
            let _ = tx.send(mixer::Loaded::Order(uri, key, order));
            crate::tray::wake()
        });
    }
    pub fn grid(&self, uri: String, tx: mpsc::Sender<mixer::Loaded>) {
        let api = self.api.clone();
        let sp = SpClient::new(api.clone());
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                let grid = lab::fixture::grid(&uri);
                let _ = tx.send(mixer::Loaded::Grid(uri, Some(grid)));
                return;
            }
            let song = uri.clone();
            let sung = lyrics::load_sung(&api, &song);
            tokio::pin!(sung);
            // Both at once, but no plan waits long for the lyrics. It gets better when they arrive.
            let (grid, early) = tokio::join!(sp.grid(&uri), tokio::time::timeout(Duration::from_millis(1200), &mut sung));
            let Ok(mut grid) = grid else {
                let _ = tx.send(mixer::Loaded::Grid(uri, None));
                return;
            };
            let late = early.is_err();
            grid.sung = early.ok().flatten();
            let _ = tx.send(mixer::Loaded::Grid(uri.clone(), Some(grid.clone())));
            if late {
                if let Ok(Some(sung)) = tokio::time::timeout(Duration::from_secs(10), sung).await {
                    grid.sung = Some(sung);
                    let _ = tx.send(mixer::Loaded::Grid(uri, Some(grid)));
                }
            }
        });
    }
    /// Reads what friends are listening to, off the render loop.
    pub fn friends(&self, request: u64, cache: Arc<rustify_core::friends::FriendsCache>) {
        let j = self.clone();
        tokio::spawn(async move {
            let result = tokio::time::timeout(
                Duration::from_secs(40),
                rustify_core::friends::load(&j.api, &cache),
            )
            .await
            .unwrap_or(Err(rustify_core::friends::FriendsError::Network));
            j.send(Event::Friends(request, result));
        });
    }
    pub fn outputs(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::Outputs(Player::outputs())));
    }
    pub fn scan(&self, dirs: Vec<String>) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || {
            let paths: Vec<_> = dirs.into_iter().map(PathBuf::from).collect();
            let done = local_files::scan_and_register(&paths);
            j.send(Event::Scanned(done.is_ok_and(|(_, missed)| missed.is_none())));
        });
    }
    pub fn pick_folder(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::Picked(native::pick_folder())));
    }
    pub fn pick_download_folder(&self) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::PickedDownloadFolder(native::pick_folder())));
    }
    pub fn pick_cover(&self, playlist: String) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::PickedCover(playlist, native::pick_image())));
    }
    pub fn playlist_mix(&self, uri: String) {
        #[cfg(feature = "lab")]
        if lab::fixture::active() {
            self.send(Event::PlaylistMix(uri, Err("fixture")));
            return;
        }
        let j = self.clone();
        tokio::spawn(async move {
            let sp = SpClient::new(j.api.clone());
            let mix = sp.playlist_mix(&uri).await.map_err(|_| "playlist mix");
            j.send(Event::PlaylistMix(uri, mix));
        });
    }
    pub fn export_tracks(
        &self,
        id: u64,
        tracks: Vec<Track>,
        folder: String,
        cancel: Arc<AtomicBool>,
        quality: AudioQuality,
    ) {
        let j = self.clone();
        tokio::spawn(async move {
            let result = export_tracks_job(&j, id, tracks, &folder, &cancel, quality).await;
            j.send(Event::ExportDone(id, result));
        });
    }
    pub fn cache(&self, clear: bool) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || {
            let cache = AudioCache::default_dir();
            let res = (|| -> std::io::Result<u64> {
                let mut bytes = 0;
                if cache.dir().is_dir() {
                    for entry in std::fs::read_dir(cache.dir())? {
                        let entry = entry?;
                        let p = entry.path();
                        if !entry.file_type()?.is_file()
                            || p.extension().and_then(|x| x.to_str()) != Some("ogg")
                            || !p.with_extension("fmt").is_file()
                        {
                            continue;
                        }
                        if clear {
                            std::fs::remove_file(&p)?;
                            std::fs::remove_file(p.with_extension("fmt"))?
                        } else {
                            bytes += entry.metadata()?.len()
                        }
                    }
                }
                if clear {
                    cover_cache::clear()?;
                } else if let Ok(cover_bytes) = cover_cache::bytes() {
                    bytes = bytes.saturating_add(cover_bytes);
                }
                Ok(bytes)
            })();
            j.send(Event::Cache(res.ok()))
        });
    }
    pub fn history(&self) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let searches = tokio::time::timeout(Duration::from_secs(40), load_recent_searches(&pf))
                .await
                .ok()
                .and_then(Result::ok);
            j.send(Event::History(searches));
        });
    }
    /// What Spotify offers for a search that is being typed.
    pub fn suggest(&self, query: String) {
        let j = self.clone();
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if let Some(found) = lab::fixture::suggestions(&query) {
                return j.send(Event::Suggestions(found));
            }
            let pf = Pathfinder::new(j.api.clone());
            let found = tokio::time::timeout(Duration::from_secs(15), rustify_core::catalog::load_suggestions(&pf, &query)).await;
            j.send(Event::Suggestions(found.ok().and_then(Result::ok).unwrap_or_else(|| rustify_core::catalog::Suggestions { query, ..Default::default() })))
        });
    }
    pub fn remove_recent_searches(&self, uris: Vec<String>) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let _ = remove_recent_searches(&pf, &uris).await;
        });
    }
    pub fn save_recent_search(&self, uri: String) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let _ = save_recent_searches(&pf, &[uri]).await;
        });
    }
    pub fn radio(&self, seed: String, request: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                return j.send(Event::Radio(seed, request, Ok(lab::fixture::RADIO.into())));
            }
            let list = in_time(SpClient::new(j.api.clone()).radio_playlist(&seed)).await;
            j.send(Event::Radio(seed, request, list.ok_or(tr("Couldn't start radio. Try again."))));
        });
    }
    pub fn library_folder(&self, folder: String, request: u64) {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let user = (!j.user.is_empty()).then_some(j.user.as_str());
            let result = tokio::time::timeout(
                Duration::from_secs(40),
                load_library_folder(&pf, user, Some(&folder)),
            )
            .await
            .map_err(|_| tr("Request timed out. Try again."))
            .and_then(|x| {
                x.map(|library| library.items)
                    .map_err(|_| tr("Couldn't load this folder."))
            });
            j.send(Event::LibraryFolder(folder, request, result));
        });
    }
    pub fn readings(&self, uri: String, lines: Vec<String>) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || j.send(Event::Readings(uri, rustify_core::readings::read(&lines))));
    }
    pub fn transcript(&self, uri: String, url: String) {
        let j = self.clone();
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                return j.send(Event::Transcript(uri, Ok(lab::fixture::transcript())));
            }
            let result = tokio::time::timeout(Duration::from_secs(40), podcast::load_transcript(&j.api, &url))
                .await
                .map_err(|_| tr("Request timed out. Try again."))
                .and_then(|x| x.map_err(|_| tr("Couldn't load the transcript.")));
            j.send(Event::Transcript(uri, result));
        });
    }
    /// `seen` are the songs that came before `offset`.
    pub fn feed(&self, uri: String, offset: u64, seen: Vec<String>) {
        let j = self.clone();
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                return j.send(Event::Feed(uri, offset, Ok(lab::fixture::previews(offset))));
            }
            let pf = Pathfinder::new(j.api.clone());
            let result = tokio::time::timeout(Duration::from_secs(40), rustify_core::feed::load_feed(&pf, &uri, offset, &seen))
                .await
                .map_err(|_| tr("Request timed out. Try again."))
                .and_then(|x| x.map_err(|e| friendly(&e.to_string())));
            j.send(Event::Feed(uri, offset, result));
        });
    }
    /// The sound of a preview.
    pub fn clip(&self, url: String) {
        let j = self.clone();
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                return j.send(Event::Clip(url, lab::fixture::sound()));
            }
            let data = tokio::time::timeout(Duration::from_secs(40), rustify_core::feed::load_preview(&j.api, &url)).await;
            j.send(Event::Clip(url, data.ok().and_then(Result::ok)));
        });
    }
    pub fn credits(&self, uri: String) {
        let j = self.clone();
        tokio::spawn(async move {
            #[cfg(feature = "lab")]
            if lab::fixture::active() {
                return j.send(Event::Credits(uri.clone(), Ok(lab::fixture::credits(&uri))));
            }
            let pf = Pathfinder::new(j.api.clone());
            let result = tokio::time::timeout(
                Duration::from_secs(40),
                load_track_credits(&pf, &uri),
            )
            .await
            .map_err(|_| tr("Request timed out. Try again."))
            .and_then(|x| x.map_err(|_| tr("Couldn't load credits.")));
            j.send(Event::Credits(uri, result));
        });
    }
    pub fn played(&self, uris: Vec<String>) {
        let j = self.clone();
        tokio::spawn(async move {
            // Without an answer they are asked for on the next start.
            if let Ok(songs) = tokio::time::timeout(PATIENCE, load_tracks(&j.api, &uris)).await {
                j.send(Event::Played(songs))
            }
        });
    }
    pub fn connect_tracks(&self, uris: Vec<String>) {
        let j = self.clone();
        tokio::spawn(async move {
            let mut out = Vec::new();
            let tracks: Vec<String> = uris
                .iter()
                .filter(|u| u.starts_with("spotify:track:"))
                .cloned()
                .collect();
            let results = load_track_results(&j.api, &tracks).await;
            for (uri, result) in tracks.into_iter().zip(results) {
                if let Some(track) = result {
                    out.push((uri, track));
                }
            }
            let pf = Pathfinder::new(j.api.clone());
            for uri in uris.iter().filter(|u| u.starts_with("spotify:episode:")) {
                if let Ok(ep) = podcast::load_episode(&pf, uri).await {
                    out.push((uri.clone(), ep.as_track()));
                }
            }
            if let Ok(mut cache) = j.tracks.lock() {
                for (uri, track) in &out {
                    if track.playable {
                        cache.insert(uri.clone(), track.clone());
                    }
                }
            }
            j.send(Event::ConnectTracks(uris, out));
        });
    }
    pub fn canvas_meta(&self, u: String, token: u64) -> tokio::task::JoinHandle<()> {
        let j = self.clone();
        tokio::spawn(async move {
            let pf = Pathfinder::new(j.api.clone());
            let result = canvas::load_canvas(&pf, &u).await.map_err(|_| ());
            j.send(Event::Canvas(u, token, result));
        })
    }
    pub fn movie(
        &self,
        u: String,
        info: canvas::CanvasInfo,
        token: u64,
    ) -> tokio::task::JoinHandle<()> {
        let j = self.clone();
        tokio::spawn(async move {
            let frames = async {
                // Aborting this task cannot stop an already running blocking
                // decoder. Keep its slot until it drops its frame buffers.
                static DECODERS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
                let slot = DECODERS.acquire().await.ok()?;
                let bytes = canvas::download_canvas(&j.api, &info).await.ok()?;
                if bytes.len() > 24 * 1024 * 1024 {
                    return None;
                }
                tokio::task::spawn_blocking(move || {
                    let _slot = slot;
                    decode_canvas(bytes)
                })
                .await
                .ok()?
            }
            .await
            .unwrap_or_default();
            j.send(Event::Movie(u, token, frames));
        })
    }
    pub fn remove_download(&self, uri: String, mut manifest: OfflineManifest) {
        let j = self.clone();
        tokio::task::spawn_blocking(move || {
            let cache = AudioCache::default_dir();
            let result = manifest.remove_and_save(&uri, &cache, &OfflineManifest::default_path())
                .map(|removed| removed.then_some(manifest))
                .map_err(|_| ());
            j.send(Event::DownloadRemoved(result));
        });
    }

    pub fn download_playlist(
        &self,
        uri: String,
        snapshot: Option<OfflinePlaylist>,
        cancel: Arc<AtomicBool>,
        quality: AudioQuality,
    ) {
        let j = self.clone();
        tokio::spawn(async move {
            let cache = AudioCache::default_dir();
            let result = download_playlist_job(&j, &uri, snapshot, &cache, &cancel, quality).await;
            if matches!(result, DownloadOutcome::Cancelled | DownloadOutcome::Failed(_)) {
                OfflineManifest::cleanup_unsaved(&OfflineManifest::default_path(), &cache);
            }
            j.send(Event::DownloadDone(uri, result));
        });
    }
}

async fn wait_or_cancel<F: std::future::Future>(
    fut: F,
    cancel: &AtomicBool,
) -> Option<F::Output> {
    tokio::pin!(fut);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        tokio::select! {
            out = &mut fut => return Some(out),
            _ = tokio::time::sleep(Duration::from_millis(120)) => {}
        }
    }
}

async fn download_playlist_job(
    j: &Jobs,
    uri: &str,
    snapshot: Option<OfflinePlaylist>,
    cache: &AudioCache,
    cancel: &AtomicBool,
    quality: AudioQuality,
) -> DownloadOutcome {
    let playlist = match snapshot {
        Some(p) => p,
        None => {
            let sp = SpClient::new(j.api.clone()).with_quality(quality);
            let viewer = (!j.user.is_empty()).then_some(j.user.as_str());
            let loaded = wait_or_cancel(
                async {
                    if uri.starts_with("spotify:album:") {
                        let pf = Pathfinder::new(j.api.clone());
                        load_album(&pf, uri).await.map(|a| OfflinePlaylist::from_album(&a))
                    } else if uri == LIKED {
                        load_liked_songs_for(&sp, &j.api, viewer).await.map(|p| OfflinePlaylist::from(&p))
                    } else {
                        load_playlist_for(&sp, &j.api, uri, viewer).await.map(|p| OfflinePlaylist::from(&p))
                    }
                },
                cancel,
            )
            .await;
            match loaded {
                None => return DownloadOutcome::Cancelled,
                Some(Ok(page)) => page,
                Some(Err(e)) => return DownloadOutcome::Failed(download_error(&e)),
            }
        }
    };
    if cancel.load(Ordering::Relaxed) {
        return DownloadOutcome::Cancelled;
    }
    let uris = playlist.download_uris();
    if uris.is_empty() {
        return DownloadOutcome::Failed(tr("No playable tracks to download.").into());
    }
    let total = uris.len();
    j.send(Event::DownloadProgress(
        playlist.uri.clone(),
        playlist.title.clone(),
        0,
        total,
    ));
    let sp = SpClient::new(j.api.clone()).with_quality(quality);
    for (idx, track_uri) in uris.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return DownloadOutcome::Cancelled;
        }
        if !cache.is_pinned(track_uri) {
            let result = wait_or_cancel(download_track(&sp, cache, track_uri, quality), cancel).await;
            match result {
                None => return DownloadOutcome::Cancelled,
                Some(Err(e)) => {
                    if cancel.load(Ordering::Relaxed) {
                        return DownloadOutcome::Cancelled;
                    }
                    return DownloadOutcome::Failed(download_error(&e));
                }
                Some(Ok(())) => {}
            }
        }
        j.send(Event::DownloadProgress(
            playlist.uri.clone(),
            playlist.title.clone(),
            idx + 1,
            total,
        ));
    }
    if cancel.load(Ordering::Relaxed) {
        return DownloadOutcome::Cancelled;
    }
    DownloadOutcome::Done(Box::new(playlist))
}

async fn export_tracks_job(
    j: &Jobs,
    id: u64,
    tracks: Vec<Track>,
    folder: &str,
    cancel: &AtomicBool,
    quality: AudioQuality,
) -> ExportOutcome {
    let dir = PathBuf::from(folder);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        return ExportOutcome::Failed(tf(
            "Couldn't create the download folder: {error}",
            &[("error", &e.to_string())],
        ));
    }
    let sp = SpClient::new(j.api.clone()).with_quality(quality);
    let cache = AudioCache::default_dir();
    let total = tracks.len();
    let mut saved = 0usize;
    let mut failed = 0usize;
    let mut last_error = None;
    let mut last_saved = String::new();
    let first = tracks.first().map_or_else(String::new, |t| t.title.clone());
    j.send(Event::ExportProgress(id, first, 0, total));
    for (idx, track) in tracks.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return ExportOutcome::Cancelled;
        }
        let title = track.title.clone();
        if idx > 0 {
            j.send(Event::ExportProgress(id, title.clone(), idx, total));
        }
        match wait_or_cancel(export_track(&sp, &cache, &track, &dir, quality), cancel).await {
            None => return ExportOutcome::Cancelled,
            Some(Ok(_)) => {
                saved += 1;
                last_saved = title.clone();
            }
            Some(Err(e)) => {
                failed += 1;
                if last_error.is_none() {
                    last_error = Some(export_error(&e));
                }
            }
        }
        j.send(Event::ExportProgress(id, title, idx + 1, total));
    }
    if saved == 0 && failed > 0 {
        ExportOutcome::Failed(last_error.unwrap_or_else(|| {
            tr("Couldn't download this track. Check your connection and try again.").into()
        }))
    } else {
        ExportOutcome::Done(ExportSummary {
            saved,
            failed,
            last: last_saved,
        })
    }
}

async fn export_track(
    sp: &SpClient,
    cache: &AudioCache,
    track: &Track,
    dir: &std::path::Path,
    quality: AudioQuality,
) -> Result<PathBuf, SpotifyError> {
    if !track.playable
        || track.uri.is_empty()
        || !track.uri.starts_with("spotify:")
        || rustify_core::local_files::is_local_uri(&track.uri)
    {
        return Err(SpotifyError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "track is not downloadable",
        )));
    }
    let resolved = sp
        .resolved_track_uri(&track.uri)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| track.uri.clone());
    let cached = cache
        .get_for_download(&track.uri, quality)
        .or_else(|| (resolved != track.uri).then(|| cache.get_for_download(&resolved, quality)).flatten());
    let (format, data) = match cached {
        Some(v) => v,
        None => sp.fetch_decrypted_ogg(&resolved).await?,
    };
    let data = rustify_core::downloads::playable_ogg(&data);
    let path = rustify_core::downloads::export_file_path(dir, track, format);
    rustify_core::downloads::write_export(&path, data)?;
    Ok(path)
}

fn export_error(e: &SpotifyError) -> String {
    let s = e.to_string();
    if s.contains("http status 429") || s.contains("rate-limited") {
        tr("Spotify rate limit reached. Wait a minute and try again.").into()
    } else if s.contains("http status 403") {
        tr("Some tracks can't be downloaded on your account.").into()
    } else {
        tr("Couldn't download this track. Check your connection and try again.").into()
    }
}

async fn download_track(
    sp: &SpClient,
    cache: &AudioCache,
    track_uri: &str,
    quality: AudioQuality,
) -> Result<(), SpotifyError> {
    let resolved = sp
        .resolved_track_uri(track_uri)
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| track_uri.to_string());
    if let Some((format, data)) = cache.get_for_download(track_uri, quality) {
        return cache.put_pinned(track_uri, format, rustify_core::downloads::playable_ogg(&data));
    }
    if resolved != track_uri {
        if let Some((format, data)) = cache.get_for_download(&resolved, quality) {
            return cache.put_pinned(track_uri, format, rustify_core::downloads::playable_ogg(&data));
        }
    }
    let (format, data) = sp.fetch_decrypted_ogg(&resolved).await?;
    cache.put_pinned(track_uri, format, rustify_core::downloads::playable_ogg(&data))
}

fn download_error(e: &SpotifyError) -> String {
    let s = e.to_string();
    if s.contains("http status 429") || s.contains("rate-limited") {
        tr("Spotify rate limit reached. Wait a minute and try again.").into()
    } else if s.contains("http status 403") {
        tr("Some tracks can’t be downloaded on your account.").into()
    } else {
        tr("Couldn't download this playlist. Check your connection and try again.").into()
    }
}

// Only short public Canvas clips. No audio, network protocols or persistent files.
// Native NV12 uploads reuse one GPU texture for the whole loop.
pub const VW: u32 = 288;
pub const VH: u32 = 512;
pub const FPS: f64 = 20.;

#[cfg(test)]
mod tests {
    #[test]
    fn shared_refresh_keeps_known_members_and_accepts_confirmed_empty() {
        use super::{accept_shared_refresh, PlaylistMember, PlaylistPage};
        let member = |name: &str| PlaylistMember { name: name.into(), username: name.to_lowercase() };
        let previous = PlaylistPage {
            uri: "spotify:playlist:p".into(),
            members: vec![member("Owner"), member("Anna")],
            members_unknown: false,
            ..Default::default()
        };
        let mut missing = previous.clone();
        missing.title = "Updated".into();
        missing.members_unknown = true;
        missing.members.clear();
        let kept = accept_shared_refresh(&previous, missing).expect("updated title");
        assert_eq!(kept.members, previous.members);
        assert!(!kept.members_unknown);

        let mut partial = previous.clone();
        partial.title = "Updated".into();
        partial.members_unknown = true;
        partial.members.truncate(1);
        let kept = accept_shared_refresh(&previous, partial).expect("updated title");
        assert_eq!(kept.members, previous.members);

        let mut empty = previous.clone();
        empty.members.clear();
        empty.members_unknown = false;
        let next = accept_shared_refresh(&previous, empty).expect("confirmed empty list");
        assert!(next.members.is_empty() && !next.members_unknown);
        assert!(accept_shared_refresh(&previous, previous.clone()).is_none());

        let mut fallback = previous.clone();
        fallback.members_unknown = true;
        fallback.members.clear();
        let mut known_empty = fallback.clone();
        known_empty.members_unknown = false;
        assert!(accept_shared_refresh(&fallback, known_empty).is_some());
    }

    /// Spotify sends covers of some playlists as WebP.
    #[test]
    fn covers_come_in_three_formats() {
        let webp = [
            82, 73, 70, 70, 34, 0, 0, 0, 87, 69, 66, 80, 86, 80, 56, 32, 22, 0, 0, 0, 48, 1, 0, 157, 1, 42, 1, 0, 1, 0, 14, 192, 254, 37, 164, 0, 3, 112,
            0, 0, 0, 0,
        ];
        assert!(image::load_from_memory(&webp).is_ok());
        for format in [image::ImageFormat::Jpeg, image::ImageFormat::Png] {
            assert!(format.reading_enabled(), "{format:?}");
        }
    }
}
