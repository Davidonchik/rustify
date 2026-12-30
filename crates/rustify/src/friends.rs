//! Listening activity: what the people the listener follows are playing, in the panel on the right.
use super::*;
use rustify_core::friends::{short_ago, Ago, FriendActivity, FriendsCache, FriendsError};

/// How often the list is read again while the panel is open.
const POLL: Duration = Duration::from_secs(20);
/// A row: avatar, name and time, and the song under them.
const ROW: f32 = 64.;
const AVATAR: f32 = 48.;
const BADGE: f32 = 20.;

/// What the panel knows about friends' listening.
#[derive(Default)]
pub struct FriendsState {
    pub cache: Arc<FriendsCache>,
    /// The last list read, kept while the next one is on its way.
    pub list: Option<Arc<Vec<FriendActivity>>>,
    pub error: Option<FriendsError>,
    pub in_flight: bool,
    pub fetched_at: Option<Instant>,
    pub request: u64,
    /// Whether the main window is visible and in front, so polling only runs while someone looks at it.
    pub focused: bool,
    /// Failed reads in a row; the next automatic try waits longer each time.
    pub failures: u32,
}

impl Desk {
    /// Asks for the list now, unless a read is already on its way.
    pub fn refresh_friends(&mut self) {
        if self.friends.in_flight {
            return;
        }
        self.friends.in_flight = true;
        self.friends.request += 1;
        self.friends.fetched_at = Some(Instant::now());
        self.jobs.friends(self.friends.request, self.friends.cache.clone());
    }
    /// Tries again after an error, on the person's request.
    pub fn retry_friends(&mut self) {
        self.friends.error = None;
        self.friends.failures = 0;
        self.refresh_friends();
    }
    /// A read came back.
    pub fn friends_loaded(
        &mut self,
        request: u64,
        result: Result<Vec<FriendActivity>, FriendsError>,
    ) {
        if request != self.friends.request {
            return;
        }
        self.friends.in_flight = false;
        self.friends.fetched_at = Some(Instant::now());
        match result {
            Ok(list) => {
                self.friends.list = Some(Arc::new(list));
                self.friends.error = None;
                self.friends.failures = 0;
            }
            Err(error) => {
                self.friends.error = Some(error);
                self.friends.failures = self.friends.failures.saturating_add(1);
            }
        }
    }
    /// While the panel is open in the focused window, the list is read again every 20 seconds.
    /// A refusal is not asked again by itself, and other errors back off.
    pub fn friends_tick(&mut self, ctx: &mut Context) {
        if self.v.pane != Pane::Friends || self.friends.in_flight || !self.friends.focused {
            return;
        }
        let wait = match self.friends.error {
            Some(FriendsError::Unavailable) => return,
            Some(_) => POLL.saturating_mul(1 << self.friends.failures.min(4)),
            None => POLL,
        };
        match self.friends.fetched_at.map(|at| at.elapsed()) {
            Some(elapsed) if elapsed < wait => ctx.request_repaint_after(wait - elapsed),
            _ => self.refresh_friends(),
        }
    }
    /// The toggle in the top bar, left of the listener's picture.
    pub fn friends_button(&mut self, ui: &mut Ui, a: Rect) {
        if icon(ui, "listening-activity", a, Icon::People, tr("Listening activity"), self.v.pane == Pane::Friends) {
            self.flip(Pane::Friends)
        }
    }
    /// The panel: a title, a close button, and the friends.
    pub fn friends_panel(&mut self, ui: &mut Ui, head: Rect, body: Rect) {
        let flat = css::spotify();
        // The Spotify panel already insets its head by the panel padding; the glass one does not.
        let pad = if flat { 0. } else { 4. };
        text(ui, sub(head, pad, 0., head.width() - pad - 36., head.height()), tr("Listening activity"), if flat { 14.4 } else { 17. }, Weight::Bold, text_color());
        let close = Rect::from_center_size(vec2(if flat { head.right() + 14.4 - 26. } else { head.right() - 17. }, head.center().y), Vec2::splat(28.));
        if icon(ui, "friends-close", close, Icon::Close, tr("Close panel"), false) {
            self.v.pane = Pane::None
        }
        let list = self.friends.list.clone();
        match (list, self.friends.error) {
            (Some(list), _) if !list.is_empty() => {
                let w = body.width();
                ui.in_rect("friends-list", body, |ui| {
                    ScrollArea::new().id("friends").content_width(w).fade(4., 12.).show(ui, |ui| {
                        ui.spacing = 0.;
                        ui.space(4.);
                        for (n, friend) in list.iter().enumerate() {
                            self.friend_row(ui, n, friend, w);
                        }
                        ui.space(12.);
                    });
                });
            }
            (_, Some(FriendsError::Unavailable)) => {
                let retry = ui.in_rect("friends-unavailable", body, |ui| {
                    state(ui, Icon::People, tr("Listening activity isn't available"), tr("Spotify didn't let this account read what friends are playing."), Some((tr("Try again"), Icon::Undo)))
                });
                if retry {
                    self.retry_friends();
                }
            }
            (_, Some(_)) => {
                let retry = ui.in_rect("friends-error", body, |ui| {
                    state(ui, Icon::Warning, tr("Couldn't load listening activity"), tr("Check your connection and try again."), Some((tr("Try again"), Icon::Undo)))
                });
                if retry {
                    self.retry_friends();
                }
            }
            (Some(_), None) => {
                ui.in_rect("friends-empty", body, |ui| {
                    state(ui, Icon::People, tr("No listening activity"), tr("What the people you follow play on Spotify shows here."), None);
                });
            }
            (None, None) => {
                ui.in_rect("friends-loading", body, |ui| {
                    state(ui, Icon::People, tr("Loading…"), "", None);
                });
            }
        }
    }
    fn friend_row(&mut self, ui: &mut Ui, n: usize, f: &FriendActivity, _w: f32) {
        let b = row(ui, ROW);
        let green = Color::hex(0x1ed760);
        let avatar = Rect::from_center_size(vec2(b.left() + 14. + AVATAR * 0.5, b.center().y), Vec2::splat(AVATAR));
        let text_x = avatar.right() + 14.;
        let right = b.right() - 12.;

        // The row opens the song; the names on it are links of their own.
        let (r, h) = hit(ui, ("friend", n), b, &format!("{} {}", f.user_name, f.track_name));
        if h > 0.01 {
            ui.painter().fill(b.shrink2(vec2(4., 1.)), 6., Color::white(0.08 * h));
        }
        self.cover(ui, avatar, &f.avatar, true, Icon::User);
        let mut badge_played = false;
        if !f.cover.sources.is_empty() {
            let badge = rect(avatar.right() - BADGE + 3., avatar.bottom() - BADGE + 3., BADGE, BADGE);
            let back = if css::spotify() { spotify::panel_color() } else { Color::hex(0x1a1a1a) };
            ui.painter().fill(badge.expand(2.), 5., back);
            self.cover(ui, badge, &f.cover, false, Icon::Music);
            if !f.track_uri.is_empty() {
                let (br, bh) = hit(ui, ("friend-badge", n), badge.expand(2.), tr("Play"));
                if bh > 0.01 {
                    ui.painter().fill(badge, 3., Color::black(0.55 * bh));
                    let here = self.audio.now_playing.as_ref().is_some_and(|t| t.uri == f.track_uri) && self.audio.is_playing();
                    ui.painter().icon(badge.center(), 12., if here { Icon::Pause } else { Icon::Play }, WHITE.fade(bh));
                }
                if br.clicked() {
                    badge_played = true;
                    self.play_friend_track(f);
                }
            }
        }

        // First line: the friend, then the time unless they are listening now.
        let top = b.top() + 12.;
        let name_w = ui.ctx.measure(&f.user_name, 14.5, Weight::Bold).x;
        let tail = if f.playing { 4. } else { 44. };
        let name_max = (right - text_x - tail).max(20.);
        let shown_name = fitted_text(ui, &f.user_name, 14.5, Weight::Bold, name_max);
        let name_rect = rect(text_x, top, name_w.min(name_max), 20.);
        let name_clicked = link_text_ex(ui, ("friend-name", n), name_rect, &shown_name, 14.5, Weight::Bold, text_color()).0;
        let after = text_x + name_w.min(name_max);
        if !f.playing {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            let when = match rustify_core::friends::ago(f.timestamp_ms, now) {
                Ago::Now => tr("now").to_string(),
                other => short_ago(other),
            };
            text(ui, rect(after + 5., top + 1., 60., 20.), &format!("• {when}"), 13., Weight::Regular, muted_color());
        }

        // Second line: the bars of someone listening now, then the song and its artist.
        let line_y = top + 22.;
        let color = if f.playing { green } else { muted_color() };
        let mut x = text_x;
        if f.playing {
            equalizer_bars(ui, vec2(x, line_y + 10.), green, n);
            x += 18.;
        }
        let title = if f.track_name.is_empty() && !f.track_uri.is_empty() {
            tr("Unknown").to_string()
        } else {
            f.track_name.clone()
        };
        let sep = " • ";
        let sep_w = ui.ctx.measure(sep, 13.5, Weight::Regular).x;
        let title_w = ui.ctx.measure(&title, 13.5, Weight::Regular).x;
        let artist_w = ui.ctx.measure(&f.artist_name, 13.5, Weight::Regular).x;
        let avail = (right - x).max(10.);
        let (title_max, artist_max) = if f.artist_name.is_empty() {
            (avail, 0.)
        } else if title_w + sep_w + artist_w <= avail {
            (title_w, artist_w)
        } else {
            // Both give way, but neither takes less than half unless it is short.
            let room = (avail - sep_w).max(10.);
            let half = room * 0.5;
            if title_w <= half {
                (title_w, room - title_w)
            } else if artist_w <= half {
                (room - artist_w, artist_w)
            } else {
                (half, half)
            }
        };
        let shown_title = fitted_text(ui, &title, 13.5, Weight::Regular, title_max);
        let title_shown_w = ui.ctx.measure(&shown_title, 13.5, Weight::Regular).x;
        let title_rect = rect(x, line_y, title_shown_w.min(title_max) + 1., 20.);
        let title_clicked = !f.track_uri.is_empty()
            && link_text_ex(ui, ("friend-track", n), title_rect, &shown_title, 13.5, Weight::Regular, color).0;
        if f.track_uri.is_empty() {
            text(ui, title_rect, &shown_title, 13.5, Weight::Regular, color);
        }
        x = title_rect.right();
        let mut artist_clicked = false;
        if !f.artist_name.is_empty() {
            text(ui, rect(x, line_y, sep_w + 1., 20.), sep, 13.5, Weight::Regular, color);
            x += sep_w;
            let shown_artist = fitted_text(ui, &f.artist_name, 13.5, Weight::Regular, artist_max);
            let artist_shown_w = ui.ctx.measure(&shown_artist, 13.5, Weight::Regular).x;
            let artist_rect = rect(x, line_y, artist_shown_w.min(artist_max) + 1., 20.);
            if f.artist_uri.starts_with("spotify:artist:") {
                artist_clicked = link_text_ex(ui, ("friend-artist", n), artist_rect, &shown_artist, 13.5, Weight::Regular, color).0;
            } else {
                text(ui, artist_rect, &shown_artist, 13.5, Weight::Regular, color);
            }
        }

        if badge_played {
            // The badge already played or paused the song.
        } else if name_clicked {
            self.visit(Route::User(f.user_uri.clone()));
        } else if artist_clicked {
            self.visit(Route::item(&f.artist_uri));
        } else if title_clicked || (r.clicked() && !f.track_uri.is_empty()) {
            self.visit(Route::item(&f.track_uri));
        }
    }
    /// Plays a friend's song from its cover badge, or pauses it when it is the song playing here.
    fn play_friend_track(&mut self, f: &FriendActivity) {
        if self.audio.now_playing.as_ref().is_some_and(|t| t.uri == f.track_uri) {
            self.toggle();
            return;
        }
        self.player.play_track(Track {
            uri: f.track_uri.clone(),
            title: f.track_name.clone(),
            artist_names: f.artist_name.clone(),
            art: f.cover.clone(),
            playable: true,
            ..Default::default()
        });
    }
}

fn fitted_text(ui: &mut Ui, s: &str, size: f32, weight: Weight, w: f32) -> String {
    let style = TextStyle::new(size).weight(weight);
    fitted(ui, s, &style, w).map(|t| t.to_string()).unwrap_or_else(|| s.to_string())
}

/// Three green bars beside someone listening now, moving like the bars that mark
/// the playing song elsewhere in Rustify (ui_kit bars): same pace, same repaint rate.
/// They stand on one baseline. Still when motion is reduced or the window saves energy.
/// Only drawn rows ask for the next frame, so a closed panel or a list with nobody
/// listening draws nothing more.
fn equalizer_bars(ui: &mut Ui, at: Vec2, color: Color, n: usize) {
    let moving = !ui.ctx.theme.reduce_motion && ui.ctx.quality != Quality::Low;
    if moving {
        ui.ctx.request_repaint_after(Duration::from_millis(66));
    }
    let time = (ui.ctx.time % 3600.) as f32;
    let baseline = at.y + 6.5;
    let mut p = ui.painter();
    for (i, rest) in [0.62, 1., 0.46].into_iter().enumerate() {
        let k = if moving {
            rest * (0.55 + 0.45 * (time * 5.2 + i as f32 * 1.7 + n as f32 * 0.9).sin())
        } else {
            rest * 0.8
        };
        let hgt = (13. * k).max(2.6);
        let x = at.x + i as f32 * 4.5;
        p.fill(rect(x, baseline - hgt, 2.6, hgt), Corner::Capsule, color);
    }
}
