#![cfg_attr(
    all(windows, not(debug_assertions), not(feature = "windows-debug")),
    windows_subsystem = "windows"
)]
mod appearance;
mod apple;
mod apple_devices;
mod artist_modal;
#[cfg(windows)]
mod autostart;
mod chrome;
mod connect;
mod cover_cache;
mod cover_view;
mod credits;
mod css;
mod debug_info;
mod device_names;
mod devices;
mod dj;
mod equalizer;
mod feed;
mod friends;
mod glass;
mod hotkeys;
mod i18n;
mod icons;
mod instance;
#[cfg(feature = "lab")]
mod lab;
mod media;
mod mini;
mod mixer;
mod mix_all;
mod mix_ui;
mod model;
mod stage;
mod sung;
mod verse;
use rust_glass::winit::window::{Fullscreen, Window};
#[cfg(any(not(windows), test))]
mod canvas_codec;
mod changes;
mod library;
mod memory;
mod menus;
mod motion;
mod native;
mod offline;
mod pace;
mod pages;
mod picture;
mod playback;
mod proxy;
mod session;
mod shows;
#[cfg(windows)]
mod setup;
mod shell;
mod shortcuts;
mod sidebar;
mod skin;
mod sparks;
#[cfg(test)]
mod smoke;
mod spotify;
mod startup_log;
mod themes;
mod toolbar;
mod song_tempo;
mod transpose;
mod tray;
mod ui_kit;
mod updater;
mod worker;

use motion::Move;
use i18n::{format_count, format_duration_long, label, subtitle, tf, tr};
use model::*;
use rust_glass::{context::HostCommand, input::Key, prelude::*, widgets::press::PressEffect};
use rustify_core::{
    actions, canvas,
    catalog::*,
    discord,
    downloads::{canonical_uri, OfflineKind, OfflineManifest, OfflinePlaylist},
    local_files, login, lyrics,
    podcast::{self, ShowPage},
    user_data::{self, Preferences},
    ApiClient, AudioCache, AuthSession, Pathfinder, SpClient, SpotifyError,
};
use rustify_player::{Player, PlayerCommand, PlayerState, RepeatMode, EQ_BANDS, EQ_MAX_DB};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use ui_kit::*;
use worker::{DownloadOutcome, Event, Jobs};

enum Auth {
    Checking,
    Start(&'static str),
    Waiting {
        code: String,
        url: String,
        base: String,
        end: Instant,
    },
    Ready(AuthSession),
    Approved(login::StoredSession),
}
struct Rustify {
    #[cfg(windows)]
    start_minimized: bool,
    window: Option<Arc<Window>>,
    auth: Auth,
    /// Whether the last connect attempt started the browser device flow.
    auth_device: bool,
    rx: mpsc::Receiver<Auth>,
    task: Option<tokio::task::JoinHandle<()>>,
    desk: Option<Desk>,
    glow: Option<ImageId>,
    login_since: Option<f64>,
    /// The proxy form of the sign-in screen, while it is open.
    proxy: Option<proxy::Form>,
    css: css::CssWatcher,
    /// See [`display_scale`]. `None` until there was a monitor to measure.
    display: Option<f32>,
    /// Saved interface settings used before the account session is ready.
    stored_zoom: i8,
    stored_reduce: bool,
    stored_skin: Option<Skin>,
    /// Size and position of the main window as last left, before the account session is ready.
    window_place: (Option<[f32; 2]>, Option<[i32; 2]>),
    mini: mini::MiniWindow,
}
/// The smallest window the layout is made for, in points.
const MIN_SIZE: (f32, f32) = (760., 540.);
/// The interface at 100 %, compared to the points its layout is counted in.
const USUAL: f32 = 1.07;
/// How much larger that is on a monitor with `points` along its short side. Monitors grow with
/// their resolution, but only about half as fast: 1.15 for QHD and 1.41 for 4K without scaling.
fn display_scale(points: f32) -> f32 {
    (points / 1080.).sqrt().clamp(1., 1.5)
}
/// The saved inner size of the main window in points, at least the smallest layout size.
fn window_size(saved: Option<[f32; 2]>) -> (f32, f32) {
    let usual = (1340. * USUAL, 844. * USUAL);
    let Some([w, h]) = saved else { return usual };
    if !w.is_finite() || !h.is_finite() {
        return usual;
    }
    (w.clamp(MIN_SIZE.0, 10_000.), h.clamp(MIN_SIZE.1, 10_000.))
}
fn signed_out() -> PathBuf {
    user_data::data_dir().join("signed-out")
}
impl Rustify {
    /// Measures the monitor of the window. Returns whether that changes how large things are.
    fn measure_display(&mut self) -> bool {
        let Some(w) = &self.window else { return false };
        // Wayland tells which monitor a window is on once it is there, so the first look guesses.
        let guess = cfg!(target_os = "linux") && self.display.is_none();
        let monitor = w.current_monitor().or_else(|| guess.then(|| w.available_monitors().next())?);
        // On Windows winit panics when asked for the size of a monitor that was just unplugged.
        let Some(m) = monitor.filter(|m| !cfg!(windows) || m.refresh_rate_millihertz().is_some()) else { return false };
        let size = m.size();
        let display = display_scale(size.width.min(size.height) as f32 / w.scale_factor() as f32);
        self.display.replace(display) != Some(display)
    }
    fn on_screen(&self) -> bool {
        self.window.as_ref().is_some_and(|w| w.is_visible() != Some(false) && w.is_minimized() != Some(true))
    }
    fn sync_tray_visibility(&self) {
        tray::set_visible(self.on_screen());
    }
    fn pump_tray(&mut self, ctx: &mut Context) {
        let mut show = false;
        let mut hide = false;
        let mut quit = false;
        while let Some(command) = tray::next() {
            match command {
                tray::Command::Show => show = true,
                tray::Command::Hide => hide = true,
                tray::Command::Quit => quit = true,
                tray::Command::Toggle => {
                    if let Some(d) = self.desk.as_mut() {
                        d.toggle()
                    }
                }
                tray::Command::ToggleLike => {
                    if let Some(d) = self.desk.as_mut() {
                        if let Some(t) = d.audio.now_playing.clone() {
                            d.like(ctx, &t)
                        }
                    }
                }
                tray::Command::Next => {
                    if let Some(d) = self.desk.as_mut() {
                        d.skip(1)
                    }
                }
                tray::Command::Previous => {
                    if let Some(d) = self.desk.as_mut() {
                        d.skip(-1)
                    }
                }
            }
        }
        if let Some(d) = self.desk.as_mut() {
            d.pump_hotkeys(ctx)
        }
        if quit {
            ctx.host_commands.push(HostCommand::Close);
        } else if show {
            let reveal = reveal_on_show(
                self.window.is_some(),
                self.window.as_ref().and_then(|w| w.is_visible()),
                self.window.as_ref().and_then(|w| w.is_minimized()),
            );
            ctx.show_window();
            tray::set_visible(true);
            if !reveal {
                // An open or minimized window keeps its painted content; only bring it forward.
            } else if let Some(d) = self.desk.as_mut() {
                d.v.transition = Transition::Reveal;
                d.v.transition_at = -1.;
                d.v.entered = -1.;
                d.v.prev_route = None;
                d.v.prev_page = None;
                d.v.loading_done = None;
                d.v.loading_since = None;
            } else {
                self.login_since = None;
            }
        } else if hide {
            ctx.hide_window();
            tray::set_visible(false);
        }
    }
    /// Keeps the last normal size and position of the main window in memory for this session.
    fn track_window(&mut self) {
        let Some(w) = self.window.as_deref() else { return };
        if self.mini.active() || w.is_minimized() == Some(true) || w.is_maximized() || w.fullscreen().is_some() {
            return;
        }
        let scale = w.scale_factor().max(0.25);
        let s = w.inner_size().to_logical::<f32>(scale);
        if s.width < MIN_SIZE.0 - 2. || s.height < MIN_SIZE.1 - 2. {
            return;
        }
        let place = (Some([s.width, s.height]), w.outer_position().ok().map(|p| [p.x, p.y]));
        if self.window_place == place {
            return;
        }
        self.window_place = place;
        if let Some(d) = self.desk.as_mut() {
            d.extra.window_size = place.0;
            d.extra.window_pos = place.1;
        }
    }
    /// Saves the size and position of the main window, unless the mini player or a maximized
    /// state is what is on screen.
    fn remember_window(&mut self) {
        self.track_window();
        if let Some(d) = self.desk.as_mut() {
            d.extra.window_size = self.window_place.0;
            d.extra.window_pos = self.window_place.1;
        } else if self.window_place.0.is_some() {
            let path = user_data::data_dir().join("interface.json");
            let mut extra: Extras = user_data::read_json_settings(&path).unwrap_or_default();
            extra.window_size = self.window_place.0;
            extra.window_pos = self.window_place.1;
            if let Ok(bytes) = serde_json::to_vec(&extra) {
                let _ = user_data::write_settings(&path, &bytes);
            }
        }
    }
    /// Everything that is quick. The slow rest is in `closed`, once the window is gone.
    fn shutdown(&mut self) {
        self.remember_window();
        if let Some(d) = self.desk.as_mut() {
            d.save();
            d.player.stop();
            if let Some(r) = &d.presence {
                r.clear()
            }
            d.media = None;
            d.hotkeys = None;
        }
        tray::shutdown();
    }
    fn poll_auth(&mut self) {
        while let Ok(event) = self.rx.try_recv() {
            match event {
                Auth::Ready(s) => {
                    self.desk = Some(Desk::new(s));
                    self.login_since = None;
                    self.proxy = None;
                    self.auth = Auth::Checking;
                }
                Auth::Approved(s) => {
                    if login::save_stored_session(&s).is_ok() {
                        let _ = std::fs::remove_file(signed_out());
                        self.connect(false);
                    } else {
                        self.auth =
                            Auth::Start(tr("Can’t save the session. Check disk permissions."))
                    }
                }
                e => self.auth = e,
            }
        }
    }
    fn connect(&mut self, device: bool) {
        // Only pairing is cut off. A check of the saved login may be about to store a new token,
        // and the old one is worth nothing then.
        if let Some(t) = self.task.take().filter(|_| self.auth_device) {
            t.abort()
        }
        self.auth_device = device;
        let (tx, rx) = mpsc::channel();
        self.rx = rx;
        self.auth = Auth::Checking;
        self.task = Some(tokio::spawn(async move {
            let event = if !device {
                match AuthSession::from_default().await {
                    Ok(s) => Auth::Ready(s),
                    // A saved login that merely couldn't be checked is still good.
                    Err(e)
                        if login::poll_retryable(&e)
                            && login::load_stored_session().is_some() =>
                    {
                        Auth::Start(tr("Couldn't reach Spotify. Check your connection."))
                    }
                    Err(_) => Auth::Start(tr("Connect your Spotify account to get started.")),
                }
            } else {
                Self::pair(&tx).await
            };
            let _ = tx.send(event);
        }));
    }
    async fn pair(tx: &mpsc::Sender<Auth>) -> Auth {
        let Ok(d) = login::start_device_login(login::DEFAULT_SCOPES).await else {
            return Auth::Start(tr("Couldn’t request a code. Try again."));
        };
        let end = Instant::now() + Duration::from_secs(d.expires_in.min(3600));
        let _ = tx.send(Auth::Waiting {
            code: d.user_code,
            url: if d.verification_uri_complete.is_empty() {
                d.verification_uri.clone()
            } else {
                d.verification_uri_complete
            },
            base: d.verification_uri,
            end,
        });
        let mut wait = Duration::from_secs(d.interval.clamp(1, 60));
        loop {
            tokio::time::sleep(wait).await;
            if Instant::now() >= end {
                break;
            }
            match login::poll_device_token(&d.device_code).await {
                Ok(login::DevicePoll::Pending) => (),
                Ok(login::DevicePoll::SlowDown) => wait += login::SLOW_DOWN,
                Ok(login::DevicePoll::Denied) => {
                    return Auth::Start(tr("Request declined. You can try again."))
                }
                Ok(login::DevicePoll::Expired) => break,
                Ok(login::DevicePoll::Approved(mut session)) => {
                    session.username = login::fetch_current_username(&session.access_token).await;
                    return Auth::Approved(session);
                }
                // One lost request must not throw away a code that is still valid.
                Err(e) if login::poll_retryable(&e) => (),
                Err(_) => {
                    return Auth::Start(tr("Couldn't verify this code. Check your connection."))
                }
            }
        }
        Auth::Start(tr("Your code expired. Request a new one."))
    }
    fn login_screen(&mut self, ctx: &mut Context) {
        use updater::{update_primary, update_secondary};
        let t = if ctx.theme.reduce_motion {
            1.
        } else {
            stage::phase(ctx.time, *self.login_since.get_or_insert(ctx.time), 0.36)
        };
        if t < 1. {
            ctx.request_repaint();
        }
        welcome_panel("sign", ctx.screen, t, 0.).show(ctx, |ui| {
            let a = ui.available();
            let w = a.width();
            let start = self.proxy.is_none() && matches!(self.auth, Auth::Start(_));
            let (secondary, primary) = updater::two_buttons(ui, a, if start { tr("Retry") } else { tr("Cancel") });
            if let Some(form) = &mut self.proxy {
                welcome_header(ui, tr("Proxy settings"), "", t, false);
                text_snug(ui, sub(a, 0., 124., w - 276., 36.), tr("Proxy type"), 15., Weight::Medium, WHITE);
                form.mode(ui, sub(a, w - 266., 124., 266., 36.));
                // Escape first leaves the field. That happens while it is drawn, so ask before.
                let typing = form.typing;
                ui.in_rect("proxy", sub(a, 0., 172., w, 122.), |ui| form.fields(ui));
                let applied = ui.add_enabled(form.ready(), |ui| update_primary(ui, primary, tr("Apply and reconnect"), false, 0., false)) && form.apply(ui.ctx);
                if applied || update_secondary(ui, secondary, tr("Cancel")) || !typing && ui.ctx.input.take_key(Key::Escape) {
                    self.proxy = None
                }
                if applied && !(signed_out().exists() && matches!(self.auth, Auth::Start(_))) {
                    // A saved login may only have needed a way to Spotify.
                    self.connect(self.auth_device && login::load_stored_session().is_none())
                }
                return;
            }
            match &self.auth {
                Auth::Waiting {
                    code,
                    url,
                    base,
                    end,
                } => {
                    welcome_header(
                        ui,
                        tr("Connect Spotify"),
                        tr("Enter this code on the Spotify pairing page."),
                        t,
                        false,
                    );
                    let code_box = sub(a, 80., 147., w - 160., 68.);
                    surface(ui, code_box, 21., 0.25);
                    center_snug(ui, code_box.shrink(8.), code, 36., Weight::Bold, ACCENT);
                    center_snug(
                        ui,
                        sub(a, 0., 222., w, 26.),
                        base,
                        14.,
                        Weight::Medium,
                        WHITE,
                    );
                    if update_primary(ui, primary, tr("Open in browser"), false, 0., false)
                        && url.starts_with("https://")
                    {
                        ui.ctx
                            .host_commands
                            .push(rust_glass::context::HostCommand::OpenUrl(url.clone()))
                    }
                    let secs = end.saturating_duration_since(Instant::now()).as_secs();
                    center_snug(
                        ui,
                        sub(a, 0., 249., w, 28.),
                        &tf(
                            "Waiting for approval  ·  {time}",
                            &[("time", &format!("{}:{:02}", secs / 60, secs % 60))],
                        ),
                        14.,
                        Weight::Medium,
                        MUTED,
                    );
                    ui.ctx.request_repaint_after(Duration::from_millis(250));
                    if update_secondary(ui, secondary, tr("Cancel"))
                        || ui.ctx.input.take_key(Key::Escape)
                    {
                        if let Some(task) = self.task.take() {
                            task.abort()
                        }
                        self.rx = mpsc::channel().1;
                        self.auth = Auth::Start(tr("Sign in when you’re ready."));
                    }
                }
                Auth::Start(msg) => {
                    welcome_header(ui, tr("Welcome to Rustify"), msg, t, false);
                    let retry = !signed_out().exists();
                    center_snug(
                        ui,
                        sub(a, 0., 178., w, 32.),
                        tr("Sign in through your browser"),
                        18.,
                        Weight::Semibold,
                        WHITE,
                    );
                    center_snug(
                        ui,
                        sub(a, 0., 213., w, 28.),
                        tr("Use a one-time code to link this device to Spotify."),
                        14.,
                        Weight::Regular,
                        MUTED,
                    );
                    let slot = if retry {
                        primary
                    } else {
                        sub(a, 0., 306., w, 58.)
                    };
                    if update_primary(ui, slot, tr("Sign in with Spotify"), false, 0., false) {
                        self.connect(true)
                    } else if retry && update_secondary(ui, secondary, tr("Retry")) {
                        if self.auth_device || login::load_stored_session().is_none() {
                            self.connect(true)
                        } else {
                            self.connect(false)
                        }
                    }
                }
                _ => {
                    welcome_header(ui, tr("Rustify"), tr("Connecting to Spotify…"), t, true);
                    ui.in_rect("busy", sub(a, w * 0.5 - 14., 210., 28., 28.), |ui| {
                        ui.spinner();
                    });
                    ui.ctx.request_repaint_after(Duration::from_millis(100));
                }
            }
            if !matches!(self.auth, Auth::Waiting { .. }) {
                let label = tr("Proxy settings");
                let size = ui.ctx.measure(label, 14., Weight::Semibold).x + 36.;
                if pill(ui, "proxy-settings", sub(a, (w - size) * 0.5, 255., size, 34.), label, None, false) {
                    self.proxy = Some(proxy::Form::default())
                }
            }
        });
    }
}
impl Rustify {
    /// The chosen version of the interface. `None` before the first choice.
    fn skin(&self) -> Option<Skin> {
        self.desk.as_ref().map_or(self.stored_skin, |d| d.extra.skin)
    }
    fn apply_skin(&self, ctx: &mut Context) {
        let skin = self.skin().unwrap_or_default();
        css::set_skin(skin);
        fonts(ctx, skin);
        Look::of(skin).apply(ctx)
    }
}
/// The least time between two frames that the listener wants.
fn chosen_limit(d: &Desk) -> Option<Duration> {
    if d.extra.eco { Some(Duration::from_micros(33333)) } else { d.extra.fps_limit.interval() }
}
impl App for Rustify {
    fn zoom(&self) -> f32 {
        // The mini player is small whatever the size of everything else.
        if self.mini.active() {
            return 1.;
        }
        // Spotify's 100 % is about a step smaller than the glass layout's usual size.
        let usual = match self.skin() {
            Some(Skin::Spotify) => USUAL * 0.9,
            // As large as everything else on a Mac.
            Some(Skin::Apple) => 1.,
            _ => USUAL,
        };
        usual
            * self.display.unwrap_or(1.)
            * self
                .desk
                .as_ref()
                .map_or_else(|| zoom(self.stored_zoom), |d| zoom(d.extra.zoom))
    }
    fn decorations(&self) -> bool {
        !chrome::OWN_FRAME
    }
    fn corner_radius(&self) -> f32 {
        // DWM rounds the window on Windows.
        if cfg!(any(windows, target_os = "macos")) {
            0.
        } else {
            14.
        }
    }
    fn see_through(&self) -> bool {
        // Keep the window itself opaque; macOS Apple Music uses a split transparent
        // sidebar layer via `see_through_left` so the main Metal layer stays opaque.
        false
    }
    fn see_through_left(&self) -> (f32, bool) {
        if !cfg!(target_os = "macos") || self.mini.active() {
            return (0.0, true);
        }
        match self.desk.as_ref() {
            Some(d) if css::apple() => (apple::SIDE, !d.v.apple.bright),
            None if self.stored_skin == Some(Skin::Apple) => (apple::SIDE, true),
            _ => (0.0, true),
        }
    }
    fn minimized_interval(&self) -> Option<Duration> {
        Some(Duration::from_millis(if self.desk.as_ref().is_some_and(Desk::remote_ab_active) { 125 } else { 400 }))
    }
    fn minimized_update(&mut self) {
        self.poll_auth();
        self.sync_tray_visibility();
        let window = self.window.clone();
        if let Some(d) = &mut self.desk {
            // While minimized the window can lose and regain focus between two frames.
            d.v.liked_sync.focused = false;
            let a = d.player.snapshot();
            d.poll_remote_ab_minimized(&a);
            d.local = a.clone();
            d.mix_tick();
            if let Some(media) = &mut d.media {
                d.v.media_error = media.sync(&a).is_err();
            }
            if d.v.connect_remote.is_empty() {
                d.audio = a;
            }
            d.sleep_poll(None);
            d.sync_discord();
            d.sync_tray();
            if let Some(w) = window.as_deref() {
                d.sync_window_title(w)
            }
            d.drop_pictures()
        }
    }
    fn rest(&mut self, ctx: &mut Context) {
        if let Some(d) = &mut self.desk {
            d.movie.release_video(ctx);
            d.art.rest(ctx);
        }
    }
    fn sleep(&mut self, ctx: &mut Context) {
        self.glow = None;
        if let Some(d) = &mut self.desk {
            d.v.app_icons = None;
            d.movie.release_video(ctx);
            d.v.mini_artwork.clear(ctx);
            d.art.sleep();
        }
        memory::give_back()
    }
    fn awake(&mut self, ctx: &mut Context) {
        self.glow = Some(glow(ctx))
    }
    fn loading(&self) -> bool {
        self.desk.as_ref().is_some_and(|d| !d.art.settled())
    }
    fn frame_limit(&self) -> Option<Duration> {
        // `None` is the least of all.
        self.desk.as_ref().and_then(|d| chosen_limit(d).max(d.pace.interval().filter(|_| !d.extra.no_tune && !d.extra.eco)))
    }
    fn host_window(&mut self, w: Arc<Window>) {
        chrome::native_frame(&w, true);
        chrome::follow_screen(&w);
        chrome::window_menu();
        icons::follow(&w);
        tray::init(w.clone());
        tray::set_visible(true);
        #[cfg(windows)]
        if self.start_minimized {
            chrome::show_minimized(&w);
        }
        self.css.set_window(w.clone());
        self.window = Some(w);
        self.measure_display();
    }
    fn window_dropped(&mut self) {
        self.window = None;
        self.css.clear_window();
        self.mini = mini::MiniWindow::default();
        tray::set_visible(false);
    }
    fn woken(&mut self, ctx: &mut Context) {
        self.pump_tray(ctx);
        // A covered window gets no frames, and the next song still needs its transition.
        if let Some(d) = self.desk.as_mut() {
            d.transport_woken();
            if let Some(w) = self.window.as_deref() {
                d.sync_window_title(w)
            }
        }
    }
    fn closed(&mut self) {
        if let Some(d) = &self.desk {
            d.connect.close()
        }
    }

    fn setup(&mut self, ctx: &mut Context) {
        tray::set_waker(ctx.waker());
        ctx.theme.dark = true;
        ctx.theme.accent = ACCENT;
        ctx.theme.body_size = 15.;
        ctx.theme.scroll_bars = true;
        load_fonts(ctx);
        self.apply_skin(ctx);
        ctx.theme.reduce_motion = self.stored_reduce;
        ctx.quality = Quality::Reduced;
        self.css.poll();
        css::apply_to_context(ctx, ACCENT);
        self.glow = Some(glow(ctx));
        if !signed_out().exists() {
            self.connect(false)
        }
    }
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        #[cfg(feature = "windows-debug")]
        {
            static FIRST_FRAME: std::sync::atomic::AtomicBool =
                std::sync::atomic::AtomicBool::new(true);
            if FIRST_FRAME.swap(false, std::sync::atomic::Ordering::Relaxed) {
                debug_trace(format!("first UI frame completed in {} ms", info.ui_ms.round()));
                if smoke_test_requested() {
                    debug_trace("smoke test: first UI frame reached; closing");
                    ctx.host_commands.push(HostCommand::Close);
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(400));
        ctx.text.set_locale(i18n::current().glyphs());
        if self.measure_display() {
            ctx.request_repaint()
        }
        self.sync_tray_visibility();
        self.poll_auth();
        if let Some(d) = self.desk.as_mut() {
            d.pump_hotkeys(ctx);
            let limit = chosen_limit(d);
            d.pace.feed(info, limit, ctx.time);
        }
        self.css
            .set_enabled(self.desk.as_ref().is_some_and(|d| d.extra.custom_css));
        self.css.poll();
        css::apply_to_context(ctx, ACCENT);
        ctx.clear_color = ctx.clear_color.alpha(1.);
        ctx.set(Id::new("apple-sheet-right"), 0.0f32);
        if let Some(w) = self.window.as_deref() {
            icons::follow(w);
            self.mini.observe(w);
            if !self.mini.active() {
                chrome::match_skin(w)
            }
        }
        self.track_window();
        let mut drew_mini = false;
        let window_active = !self.mini.active() && self.window.as_ref().is_some_and(|w| w.has_focus());
        if let Some(d) = self.desk.as_mut() {
            d.friends.focused = window_active;
        }
        if self.skin().is_none() {
            if let Some(d) = self.desk.as_mut() {
                d.tick(ctx)
            }
            background(ctx, self.glow.unwrap(), 0x8056fa);
            if let Some(skin) = skin::choose(ctx) {
                self.stored_skin = Some(skin);
                match self.desk.as_mut() {
                    Some(d) => d.set_skin(ctx, skin),
                    None => skin::store(skin),
                }
            }
        } else if let Some(d) = self.desk.as_mut() {
            d.tick(ctx);
            if self.mini.active() && !d.can_mini_player() {
                if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
                d.v.mini_artwork.clear(ctx);
                d.v.mini_lyrics.clear();
            }
            if self.mini.active() {
                drew_mini = true;
                if let Some(w) = self.window.as_deref() {
                    if !ctx.input.down {
                        chrome::compact_controls(w, mini::on_corner(ctx))
                    }
                    if self.mini.settle(w) {
                        ctx.request_repaint_after(Duration::from_millis(50))
                    }
                }
                d.apply_look(ctx);
                if let Some(action) = d.mini_ui(ctx, self.glow.unwrap(), self.mini.lyrics_open()) {
                    if action == mini::MiniAction::Restore {
                        if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
                        d.v.mini_artwork.clear(ctx);
                        d.v.mini_lyrics.clear();
                        ctx.set_focus(None);
                        ctx.request_repaint();
                    } else if action == mini::MiniAction::Move {
                        if let Some(w) = self.window.as_deref().filter(|_| ctx.hand_off_press()) {
                            let _ = w.drag_window();
                        }
                    } else if let mini::MiniAction::Pull(corner) = action {
                        if let Some(w) = self.window.as_deref() { self.mini.pull(w, corner) }
                    } else if action == mini::MiniAction::Lyrics {
                        if let Some(w) = self.window.as_deref() { self.mini.toggle_lyrics(w); }
                        ctx.request_repaint();
                    } else {
                        d.mini_action(action, ctx.time);
                    }
                }
            } else {
                d.shell(ctx, self.glow.unwrap());
                if std::mem::take(&mut d.v.mini_requested) && d.can_mini_player() {
                    if let Some(w) = self.window.as_deref() {
                        if self.mini.enter(w) {
                            d.v.search_history_open = false;
                            d.v.editing = false;
                            ctx.set_focus(None);
                            ctx.request_repaint();
                        }
                    }
                }
            }
            d.windows(self.window.as_deref());
            d.copy_debug_info(ctx, self.window.as_deref(), info);
            d.share(ctx, self.window.as_deref());
            if d.v.logout {
                if std::fs::write(signed_out(), b"").is_ok() && login::logout().is_ok() {
                    if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
                    d.v.mini_artwork.clear(ctx);
                    d.v.mini_lyrics.clear();
                    self.stored_zoom = d.extra.zoom;
                    self.stored_reduce = d.extra.reduce;
                    self.stored_skin = d.extra.skin;
                    d.extra.local_recent.clear();
                    d.extra.hidden_recent.clear();
                    d.shutdown(ctx);
                    self.desk = None;
                    #[cfg(windows)]
                    tray::thumbnail::status(None);
                    self.auth = Auth::Start(tr("Sign in to listen on this device."));
                } else {
                    d.v.logout = false;
                    let _ = std::fs::remove_file(signed_out());
                    ctx.toast(Some(Icon::Warning), tr("Couldn’t sign out. Try again."))
                }
            }
            if let Some(d) = self.desk.as_mut().filter(|d| d.v.reconnect) {
                self.stored_zoom = d.extra.zoom;
                self.stored_reduce = d.extra.reduce;
                self.stored_skin = d.extra.skin;
                d.shutdown(ctx);
                self.desk = None;
                self.connect(false);
            }
        } else {
            if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
            self.apply_skin(ctx);
            background(ctx, self.glow.unwrap(), 0x8056fa);
            self.login_screen(ctx)
        }
        if drew_mini {
            chrome::no_controls()
        } else if let Some(w) = &self.window {
            chrome::controls(ctx, w)
        }
        self.mini.finish_frame(ctx, drew_mini);
    }
    fn file_dropped(&mut self, ctx: &mut Context, p: &std::path::Path) {
        if let Some(d) = self.desk.as_mut() {
            if p.is_dir() {
                d.add_folder(p.to_string_lossy().into_owned());
                d.go_local()
            } else if local_files::is_audio_file(p) {
                d.add_file(p);
                d.go_local()
            } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("css")) {
                d.add_theme(ctx, p)
            } else {
                ctx.toast(Some(Icon::Warning), tr("This file type can’t be played"))
            }
        }
    }
    fn close_requested(&mut self, ctx: &mut Context) -> bool {
        #[cfg(feature = "windows-debug")]
        if smoke_test_requested() {
            debug_trace("smoke test: close requested");
            return true;
        }
        if self.mini.active()
            && !tray::exiting()
            && self.desk.as_ref().is_none_or(|d| !d.updater.installed && !d.updater.restarting())
        {
            if let Some(w) = self.window.as_deref() { self.mini.exit(w); }
            if let Some(d) = self.desk.as_mut() {
                d.v.mini_artwork.clear(ctx);
                d.v.mini_lyrics.clear();
            }
            ctx.set_focus(None);
            ctx.request_repaint();
            return false;
        }
        self.remember_window();
        let minimize = self.desk.as_ref().is_none_or(|d| {
            d.extra.close_behavior == CloseBehavior::MinimizeToTray
                && !d.updater.installed
                && !d.updater.restarting()
        });
        if tray::enabled() && !tray::exiting() && minimize {
            if let Some(d) = self.desk.as_mut() {
                d.save();
            }
            ctx.hide_window();
            tray::set_visible(false);
            return false;
        }
        self.shutdown();
        true
    }
}
/// The name of the desktop file and the icon on Linux. Wayland finds both by the id of the window.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
const APP_ID: &str = "io.github.davidonchik.Rustify";

/// The CI-only switch lets the portable executable finish after its first frame.
#[cfg(feature = "windows-debug")]
fn smoke_test_requested() -> bool {
    std::env::var_os("RUSTIFY_SMOKE_TEST").is_some()
}

/// A no-op in normal builds, and a flushed log line in the Windows debug build.
fn debug_trace(step: impl AsRef<str>) {
    #[cfg(feature = "windows-debug")]
    startup_log::trace(step);
    #[cfg(not(feature = "windows-debug"))]
    let _ = step;
}

fn run_app() -> Result<(), String> {
    #[cfg(windows)]
    if let Some(result) = setup::startup() {
        debug_trace("Windows setup handler returned");
        return result;
    }
    debug_trace("Windows setup check completed");
    let handoff = std::env::args_os()
        .skip(1)
        .any(|arg| arg.to_str() == Some("--replace-instance"));
    #[cfg(windows)]
    rustify_core::time_zone::set_platform_lookup(native::time_zone);
    #[cfg(windows)]
    let startup = autostart::Mode::from_arg(
        std::env::args_os()
            .nth(1)
            .as_deref()
            .and_then(std::ffi::OsStr::to_str),
    );
    #[cfg(windows)]
    let background = startup != autostart::Mode::Off;
    #[cfg(not(windows))]
    let background = false;
    debug_trace("checking for another Rustify instance");
    let instance = match instance::acquire(handoff, background) {
        instance::Start::First(guard) => {
            debug_trace("single-instance guard acquired");
            guard
        }
        instance::Start::Existing => {
            debug_trace("another Rustify instance is already running");
            return Ok(());
        }
    };
    debug_trace("creating the async runtime");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    debug_trace("async runtime ready");
    let entered = rt.enter();
    debug_trace("reading saved interface settings");
    let mut stored = std::fs::read(user_data::data_dir().join("interface.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<model::Extras>(&b).ok());
    icons::set(stored.as_ref().map_or_else(Default::default, |e| e.icon));
    icons::prepare();
    if let Some(e) = &mut stored {
        themes::convert(e);
        css::set_colors(e.palette().copied().unwrap_or_default());
        css::set_backdrop(e.theme_choice("background") == "From the theme", false);
        themes::start(e)
    }
    let app = Rustify {
        #[cfg(windows)]
        start_minimized: startup == autostart::Mode::Minimized,
        window: None,
        auth: Auth::Start(tr("Sign in to listen on this device.")),
        auth_device: false,
        rx: mpsc::channel().1,
        task: None,
        desk: None,
        glow: None,
        login_since: None,
        proxy: None,
        css: css::CssWatcher::new(css::default_css_path()),
        display: None,
        stored_zoom: stored.as_ref().map_or(0, |e| e.zoom),
        stored_reduce: stored.as_ref().is_some_and(|e| e.reduce),
        stored_skin: stored.as_ref().and_then(|e| e.skin).or(user_data::OWN_NAME.map(|_| Skin::Apple)),
        window_place: (
            stored.as_ref().and_then(|e| e.window_size),
            stored.as_ref().and_then(|e| e.window_pos),
        ),
        mini: mini::MiniWindow::default(),
    };
    let size = window_size(app.window_place.0);
    debug_trace("opening the main window and graphics renderer");
    let result = run(
        Options {
            #[cfg(windows)]
            visible: !app.start_minimized,
            title: user_data::OWN_NAME.unwrap_or(tr("Rustify")).into(),
            app_id: APP_ID.into(),
            icon: Some(icons::chosen().picture(64)),
            size,
            position: app.window_place.1.map(|[x, y]| (x, y)),
            min_size: MIN_SIZE,
            #[cfg(windows)]
            graphics_note: Some(graphics_note()),
            ..Default::default()
        },
        app,
    );
    debug_trace("main window event loop returned");
    drop(entered);
    // Dropping the runtime would wait for a running file scan or an open folder dialog.
    rt.shutdown_timeout(Duration::from_millis(250));
    drop(instance);
    result
}

/// Shared with Setup, so that what one of them learned about the driver helps the other.
#[cfg(windows)]
fn graphics_note() -> rust_glass::GraphicsNote {
    let dir = user_data::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    rust_glass::GraphicsNote { file: dir.join("graphics.txt"), version: updater::CURRENT_VERSION.into() }
}

fn report_startup_error(error: &str) {
    debug_trace(format!("startup error: {error}"));
    let dir = user_data::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("startup-error.log"), format!("{error}\n"));
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let body: Vec<u16> = format!("{}\n\n{error}", tr("Rustify couldn’t start:"))
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let title: Vec<u16> = tr("Rustify").encode_utf16().chain(Some(0)).collect();
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(body.as_ptr()),
                PCWSTR(title.as_ptr()),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    eprintln!("Rustify couldn’t start: {error}");
}

/// Whether showing the window should replay the entrance fade.
/// A minimized window still has its painted content while unminimizing, even on macOS
/// where `NSWindow.isVisible` is `false` while miniaturized.
fn reveal_on_show(has_window: bool, visible: Option<bool>, minimized: Option<bool>) -> bool {
    minimized != Some(true) && (!has_window || visible == Some(false))
}

#[test]
fn only_hidden_windows_replay_the_reveal_on_show() {
    assert!(reveal_on_show(false, None, None));
    assert!(reveal_on_show(true, Some(false), Some(false)));
    assert!(reveal_on_show(true, Some(false), None));
    assert!(!reveal_on_show(true, Some(false), Some(true)), "macOS miniaturized window");
    assert!(!reveal_on_show(true, Some(true), Some(true)));
    assert!(!reveal_on_show(true, Some(true), Some(false)));
    assert!(!reveal_on_show(true, None, None));
}

#[test]
fn larger_monitors_get_a_larger_interface() {
    let at = |points: f32| (display_scale(points) * 100.).round() / 100.;
    assert_eq!([1080., 1440., 2160.].map(at), [1., 1.15, 1.41]);
    assert_eq!(at(768.), 1., "a small one keeps its points");
    assert_eq!(at(0.), 1., "and so does one of unknown size");
    assert_eq!(at(8640.), 1.5);
}

#[test]
fn a_saved_window_size_is_kept_within_reasonable_bounds() {
    let usual = (1340. * USUAL, 844. * USUAL);
    assert_eq!(window_size(None), usual);
    assert_eq!(window_size(Some([1000., 700.])), (1000., 700.));
    assert_eq!(window_size(Some([100., 50.])), MIN_SIZE);
    assert_eq!(window_size(Some([20_000., 20_000.])), (10_000., 10_000.));
    assert_eq!(window_size(Some([f32::NAN, 700.])), usual);
}

fn main() {
    #[cfg(feature = "windows-debug")]
    startup_log::init();
    debug_trace("program started");
    native::tune_allocator();
    debug_trace("allocator tuned");
    let _ = i18n::init_for_launch();
    debug_trace("translations ready");
    #[cfg(not(feature = "windows-debug"))]
    if std::env::var_os("RUST_GLASS_STARTUP_TRACE").is_none() {
        let path = user_data::data_dir().join("gpu-startup.log");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, "");
        std::env::set_var("RUST_GLASS_STARTUP_TRACE", &path);
    }
    if let Err(error) = run_app() {
        report_startup_error(&error);
    }
    debug_trace("program ended");
    #[cfg(feature = "windows-debug")]
    if let Some(path) = startup_log::path() {
        eprintln!("Rustify diagnostic log: {}", path.display());
    }
}

struct Desk {
    #[cfg(windows)]
    startup: Option<(Instant, autostart::Mode)>,
    #[cfg(windows)]
    setup_child: Option<std::process::Child>,
    dj: dj::PanelState,
    dj_access: Option<bool>,
    connect: connect::Receiver,
    media: Option<media::Media>,
    /// What the window title last said, so it only changes when the song does.
    window_title: String,
    hotkeys: Option<hotkeys::Hotkeys>,
    pace: pace::Pace,
    jobs: Jobs,
    rx: mpsc::Receiver<Event>,
    /// Events that arrived while nobody saw the window.
    waiting: VecDeque<Event>,
    player: Player,
    audio: Arc<PlayerState>,
    local: Arc<PlayerState>,
    prefs: Preferences,
    extra: Extras,
    downloads: OfflineManifest,
    download: Option<offline::ActiveDownload>,
    presence: Option<discord::DiscordPresence>,
    route: Route,
    pages: Pages,
    loading: HashMap<Route, u64>,
    errors: HashMap<Route, &'static str>,
    serial: u64,
    likes: HashSet<String>,
    pending: Option<changes::Undo>,
    art: Art,
    movie: playback::Movie,
    mixer: mixer::Mixer,
    friends: friends::FriendsState,
    themes: themes::Themes,
    picture: picture::Picture,
    updater: updater::Updater,
    news: Option<updater::News>,
    v: View,
    look: Look,
    #[cfg(feature = "lab")]
    lab: lab::Lab,
}
