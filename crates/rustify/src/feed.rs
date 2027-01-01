//! The window with short previews of the songs of a page, one after the other, that Spotify calls the
//! watch feed. A small framed cover in the glass at the top of the page opens it.

use super::*;
use artist_modal::SHEET_CORNER;
use changes::Change;
use menus::Menu;
use playback::Movie;
use rust_glass::{
    animation::{Spring, Tuning},
    geometry::lerp,
    paint::Feather,
};
use rustify_core::feed::{FeedLink, FeedTag, Preview};

/// How many songs before the last one the next ones are asked for.
const AHEAD: usize = 5;
/// Space at the edges of the window.
const PAD: f32 = 34.;
/// A swipe is over when nothing came for this long.
const SWIPE_ENDS: f64 = 0.16;
/// How far the fingers go until the next song comes, as a part of the height of the window.
const SWIPE: f32 = 0.24;
/// One step of a wheel that has steps is at least this much at once.
const NOTCH: f32 = 50.;
/// The places for pictures, as in Spotify: how high one is and what lies between two, as parts of the
/// height of the window, and how small a cover gets in the middle.
const PLACE: f32 = 0.8827;
const BETWEEN: f32 = 0.0177;
const SMALL: f32 = 0.85;
/// A line of genres.
const TAGS: f32 = 30.;

/// Follows the fingers. The picture sticks to the middle: it comes along a little, goes back when they stop
/// too early, and only goes on to the next one when they went far enough. One swipe is one song at most.
#[derive(Default)]
struct Pull {
    at: f64,
    way: f32,
    /// How fast it was last. While it runs out it only gets slower.
    last: f32,
    done: bool,
}
impl Pull {
    /// The songs to go, one at most. `need` is how far the fingers have to go for it.
    fn step(&mut self, y: f32, now: f64, need: f32) -> isize {
        if y == 0. {
            return 0;
        }
        let pause = now - self.at;
        let again = self.done && pause > 0.03 && y.abs() > self.last * 1.8 + 6.;
        let fresh = pause > SWIPE_ENDS || again;
        if fresh {
            (self.way, self.done) = (0., false)
        }
        (self.at, self.last) = (now, y.abs());
        self.way += y;
        if self.done || self.way.abs() < need && !(fresh && y.abs() >= NOTCH) {
            return 0;
        }
        self.done = true;
        if self.way < 0. { 1 } else { -1 }
    }
    fn held(&self, now: f64) -> bool {
        !self.done && self.way != 0. && now - self.at < SWIPE_ENDS
    }
    /// How far the picture came along, from -1 to 1. The farther, the easier it goes.
    fn out(&self, now: f64, need: f32) -> f32 {
        if !self.held(now) {
            return 0.;
        }
        let x = (-self.way / need).clamp(-1., 1.);
        x * x.abs().sqrt()
    }
}

/// Where a picture lies that is `d` songs below the middle, from there, and how large it is. In a window
/// `h` high. Those of videos only move. Covers are smaller in the middle and lie next to it at the edges.
fn place(d: f32, tall: bool, h: f32) -> (f32, Vec2) {
    let full = vec2(h * PLACE * 9. / 16., h * PLACE);
    let away = d.abs().min(1.);
    let size = if tall { full } else { Vec2::splat(full.x * lerp(SMALL, 1., away)) };
    let next = full.y * 0.5 + h * BETWEEN + if tall { full.y } else { full.x } * 0.5;
    let more = (d.abs() - 1.).max(0.) * h * (PLACE + BETWEEN);
    (d.signum() * (next * away + more), size)
}

pub struct Feed {
    uri: String,
    /// The page it belongs to. It goes when that does.
    route: Route,
    title: String,
    songs: Vec<Preview>,
    next: Option<u64>,
    /// These are on their way, from here on.
    asked: Option<u64>,
    error: Option<&'static str>,
    at: usize,
    /// The song before this one, and since when its words go.
    from: usize,
    moved: f64,
    /// The song in the middle, with those on their way between two.
    roll: Spring,
    opened: f64,
    closing: Option<f64>,
    muted: bool,
    /// The sounds by address. An empty one could not be loaded.
    clips: HashMap<String, Option<Arc<Vec<u8>>>>,
    /// The song whose sound was given to the player.
    heard: Option<usize>,
    /// Something played before and goes on afterwards.
    resume: bool,
    /// That was seen paused, so when it plays now the listener wanted it.
    quiet: bool,
    pull: Pull,
    movie: Movie,
}
impl Feed {
    fn preview(&self) -> Option<&Preview> {
        self.songs.get(self.at)
    }
    fn go(&mut self, step: isize, now: f64) {
        if let Some(to) = self.at.checked_add_signed(step).filter(|n| *n < self.songs.len()) {
            (self.from, self.at, self.moved) = (self.at, to, now)
        }
    }
    /// The songs that are there, for those that come after them.
    fn seen(&self) -> Vec<String> {
        self.songs.iter().map(|p| p.track.uri.clone()).collect()
    }
}

/// The capsule for an artist, which begins at `x`. Returns whether it was pressed.
fn follow(ui: &mut Ui, x: f32, mid: f32, on: bool) -> bool {
    let label = if on { tr("Following") } else { tr("Follow") };
    let w = ui.ctx.measure(label, 12.5, Weight::Semibold).x + 26.;
    let a = rect(x, mid - 14., w, 28.);
    let (r, h) = hit(ui, "follow", a, label);
    ui.painter().stroke(a, Corner::Capsule, 1., Color::white(0.4 + 0.6 * h));
    center(ui, a, label, 12.5, Weight::Semibold, WHITE);
    r.clicked()
}
/// The genres of a song next to each other, as many as fit. Returns the one that was pressed.
fn genres(ui: &mut Ui, a: Rect, tags: &[FeedTag]) -> Option<usize> {
    let (mut x, mut picked) = (a.left(), None);
    for (n, tag) in tags.iter().enumerate() {
        let label = format!("#{}", tag.title);
        let w = ui.ctx.measure(&label, 13., Weight::Semibold).x + 26.;
        if x + w > a.right() {
            break;
        }
        if chip(ui, ("tag", n), rect(x, a.top(), w, a.height()), &label, 13., false) {
            picked = Some(n)
        }
        x += w + 8.
    }
    picked
}
/// Bars that move next to the cover on both sides, fainter the farther they are.
fn waves(ui: &mut Ui, cover: Rect, playing: bool, shown: f32) {
    let moving = playing && !ui.ctx.theme.reduce_motion && ui.ctx.quality != Quality::Low;
    if moving {
        ui.ctx.request_repaint_after(Duration::from_millis(40))
    }
    let time = if moving { (ui.ctx.time % 3600.) as f32 } else { 0. };
    let step = cover.width() * 0.05;
    for n in 0..6 {
        let k = n as f32;
        let tall = cover.height() * (0.3 - 0.03 * k) * (0.55 + 0.45 * (time * 4.4 + k * 1.9).sin() * (time * 1.7 + k).cos());
        for side in [-1., 1.] {
            let x = cover.center().x + side * (cover.width() * 0.5 + step * (k + 1.));
            let b = Rect::from_center_size(vec2(x, cover.center().y), vec2(step * 0.42, tall.max(step * 0.42)));
            ui.painter().fill(b, Corner::Capsule, Color::white(0.3 * shown * (1. - k / 6.)))
        }
    }
}

impl Desk {
    /// The button for previews in the glass at the top of a page: a small cover in a frame, taller than
    /// wide, as in Spotify.
    pub fn feed_button(&mut self, ui: &mut Ui, a: Rect, art: &ImageSet, label: &str) -> bool {
        let (r, h) = hit(ui, "previews", a, label);
        let d = press(ui, &r);
        let frame = Rect::from_center_size(a.center(), vec2(21., 27.) * (1. - 0.05 * d));
        ui.painter().stroke(frame, 6., 1.4, Color::white(lerp(0.62, 1., h)));
        let picture = frame.shrink(2.6);
        self.cropped(ui, picture, art, 3.8, 1.);
        ui.painter().fill(picture, 3.8, Color::black(lerp(0.34, 0.2, h)));
        ui.painter().icon(picture.center() + vec2(0.5, 0.), 10., Icon::Play, Color::WHITE);
        if r.hovered {
            tooltip(ui.ctx, r.id, a, label)
        }
        r.clicked()
    }
    /// The middle of a picture over all of `a`, whatever shape that has.
    fn cropped(&mut self, ui: &mut Ui, a: Rect, art: &ImageSet, corner: f32, alpha: f32) {
        ui.painter().fill(a, corner, Color::white(0.08 * alpha));
        let Some((id, born, aspect, _)) = self.art.picture(ui.ctx, &self.jobs, art, a.width().max(a.height()), self.extra.artwork) else {
            return;
        };
        let seen = if ui.ctx.theme.reduce_motion || born == f64::NEG_INFINITY { 1. } else { ((ui.ctx.time - born) * 5.5 * motion::rate(Move::Covers)).clamp(0., 1.) as f32 };
        if seen < 1. {
            ui.ctx.request_repaint()
        }
        let (aspect, target) = (aspect.max(0.01), a.width() / a.height().max(1.));
        let uv = if aspect > target { rect((1. - target / aspect) * 0.5, 0., target / aspect, 1.) } else { rect(0., (1. - aspect / target) * 0.5, 1., aspect / target) };
        ui.painter().image(a, corner, id, uv, Color::WHITE.fade(alpha * seen))
    }

    pub fn open_feed(&mut self, link: &FeedLink, title: &str, now: f64) {
        let resume = self.audio.is_on();
        if resume {
            self.toggle()
        }
        let mut movie = Movie::default();
        // Its answers are told from those for the player by their numbers.
        movie.token = 1 << 32;
        self.jobs.feed(link.uri.clone(), 0, Vec::new());
        self.v.feed = Some(Feed {
            uri: link.uri.clone(),
            route: self.route.clone(),
            title: title.to_owned(),
            songs: Vec::new(),
            next: None,
            asked: Some(0),
            error: None,
            at: 0,
            from: 0,
            moved: f64::NEG_INFINITY,
            roll: Spring::new(0.),
            opened: now,
            closing: None,
            muted: false,
            clips: HashMap::new(),
            heard: None,
            resume,
            quiet: !resume,
            pull: Pull::default(),
            movie,
        })
    }
    pub fn close_feed(&mut self, now: f64) {
        if let Some(mut f) = self.v.feed.take() {
            self.end_feed(&mut f, now, true);
            self.v.feed = Some(f)
        }
    }
    /// `back` lets go on what played before.
    fn end_feed(&mut self, f: &mut Feed, now: f64, back: bool) {
        if f.closing.is_some() {
            return;
        }
        f.closing = Some(now);
        self.player.send(PlayerCommand::StopClip);
        // If the pause has not arrived yet, this comes right behind it.
        if back && f.resume && (!self.audio.is_on() || !f.quiet) {
            self.toggle()
        }
    }
    /// Songs that arrived for the feed `uri` from `offset` on, and where the next ones begin.
    pub fn feed_arrived(&mut self, uri: &str, offset: u64, result: Result<(Vec<Preview>, Option<u64>), &'static str>) {
        let Some(f) = self.v.feed.as_mut().filter(|f| f.uri == uri && f.asked == Some(offset)) else { return };
        f.asked = None;
        match result {
            Ok((songs, next)) => {
                f.songs.extend(songs);
                f.next = next
            }
            Err(why) if f.songs.is_empty() => f.error = Some(why),
            // What is there can still be heard.
            Err(_) => f.next = None,
        }
    }
    pub fn clip_arrived(&mut self, url: String, data: Option<Vec<u8>>) {
        if let Some(f) = self.v.feed.as_mut() {
            f.clips.insert(url, Some(Arc::new(data.unwrap_or_default())));
        }
    }
    /// No video is visible in the tray. Keep metadata and the user's position
    /// so the next visible frame can request just the video it needs.
    pub fn release_videos(&mut self, ctx: &mut Context) {
        self.movie.release_video(ctx);
        if let Some(feed) = &mut self.v.feed {
            feed.movie.release_video(ctx);
        }
    }

    /// The frames of a video, if it is the one that is seen here.
    pub fn feed_movie(&mut self, uri: &str, token: u64, now: f64, frames: &mut Vec<Arc<Vec<u8>>>) {
        if let Some(m) = self.v.feed.as_mut().map(|f| &mut f.movie).filter(|m| m.uri == uri && m.token == token && m.task.is_some()) {
            m.task = None;
            if frames.is_empty() { m.video_failed(now) } else { m.video_loaded(now, std::mem::take(frames)) }
        }
    }

    /// Loads what the song and the one after it need, and plays its sound.
    fn feed_plays(&mut self, ctx: &mut Context, f: &mut Feed) {
        if let (Some(next), None, true) = (f.next, f.asked, f.at + AHEAD >= f.songs.len()) {
            f.asked = Some(next);
            self.jobs.feed(f.uri.clone(), next, f.seen())
        }
        for p in f.songs.iter().skip(f.at).take(2) {
            if let Some(url) = p.audio.as_ref().filter(|u| !f.clips.contains_key(*u)) {
                f.clips.insert(url.clone(), None);
                self.jobs.clip(url.clone())
            }
        }
        // Half a minute of sound each, so only those around are kept.
        if f.clips.len() > 12 {
            let near: HashSet<&String> = f.songs.iter().skip(f.at.saturating_sub(3)).take(7).filter_map(|p| p.audio.as_ref()).collect();
            f.clips.retain(|url, _| near.contains(url))
        }
        let Some(p) = f.preview().cloned() else { return };
        if f.heard.is_some_and(|n| n != f.at) {
            f.heard = None;
            self.player.send(PlayerCommand::StopClip)
        }
        if let (None, Some(Some(data))) = (f.heard, p.audio.as_ref().and_then(|u| f.clips.get(u))) {
            f.heard = Some(f.at);
            if !data.is_empty() {
                self.player.send(PlayerCommand::PlayClip { data: data.clone(), muted: f.muted })
            }
        }
        if f.movie.uri != p.track.uri {
            f.movie.clear(ctx);
            f.movie.uri = p.track.uri.clone();
            f.movie.info = p.canvas.clone().filter(|c| c.kind.starts_with("VIDEO"))
        }
        // The videos of previews are part of the feed itself, not the optional Canvas of Now Playing.
        let wanted = !ctx.software_renderer();
        if let (Some(info), true) = (f.movie.info.clone(), wanted && f.movie.frames.is_empty() && f.movie.task.is_none() && f.movie.video_due(ctx.time)) {
            let token = f.movie.next_token();
            f.movie.task = Some(self.jobs.movie(p.track.uri.clone(), info, token))
        }
    }

    pub fn feed_window(&mut self, ctx: &mut Context) {
        let Some(mut f) = self.v.feed.take() else { return };
        let now = ctx.time;
        if !self.audio.is_on() {
            f.quiet = true
        } else if f.quiet {
            self.end_feed(&mut f, now, false)
        }
        if self.route != f.route || !css::apple() {
            self.end_feed(&mut f, now, true)
        }
        let closing = f.closing.is_some();
        let reduce = self.extra.reduce;
        let t = match f.closing {
            _ if reduce => if closing { 0. } else { 1. },
            Some(closed) => 1. - stage::phase(now, closed, 0.26),
            None => stage::phase(now, f.opened, 0.3),
        }
        .clamp(0., 1.);
        if closing && t <= 0.001 {
            return f.movie.clear(ctx);
        }
        if t < 1. {
            ctx.request_repaint()
        }
        let screen = ctx.screen;
        let w = (screen.width() * 0.85).min(screen.height() * 0.85 * 1.6);
        let need = w / 1.6 * SWIPE;
        let covered = self.v.menu.is_some() || self.v.credits.is_some() || self.v.cover_view.is_some() || self.v.artist_modal.is_some();
        if !closing {
            self.feed_plays(ctx, &mut f);
            if !covered {
                let mut step = f.pull.step(ctx.input.scroll.y, now, need);
                step += ctx.input.take_key(Key::Down) as isize - ctx.input.take_key(Key::Up) as isize;
                if step != 0 {
                    f.go(step, now)
                }
                if ctx.input.take_key(Key::Char('m')) {
                    f.muted = !f.muted;
                    self.player.send(PlayerCommand::MuteClip(f.muted))
                }
            }
        }

        let light = ctx.set_negative(false);
        let area = Rect::from_center_size(screen.center() - vec2(0., 20. * (1. - t)), vec2(w, w / 1.6));
        let block = ctx.layer(Id::new("feed-scrim"), Order::Modal);
        ctx.interact(Id::new("feed-block"), screen, screen, block, Sense::Click);
        ctx.painter(block, screen).fill(screen, 0., Color::black(0.55 * t));
        let mut close = !closing && !covered && ctx.pressed_outside(area);
        // The pictures follow the fingers, and roll on or back to the middle by themselves.
        let out = f.pull.out(now, need);
        let edge = f.at.checked_add_signed(if out < 0. { -1 } else { 1 }).is_none_or(|n| n >= f.songs.len());
        let reach = SWIPE / (PLACE + BETWEEN) * if edge { 0.3 } else { 1. };
        let tuning = if out != 0. { Tuning::new(0.1, 1.) } else { Tuning::new(0.46, 0.84) };
        if reduce {
            f.roll.set(f.at as f32)
        } else if f.roll.step(f.at as f32 + out * reach, ctx.tuning(tuning), ctx.dt) || f.pull.held(now) {
            ctx.request_repaint()
        }
        let roll = f.roll.value;
        let ground = |d: &Self, n: usize| {
            let hex = f.songs.get(n).and_then(|p| p.track.color.or_else(|| d.art.color(&p.track.art))).unwrap_or(0x3a3a3c);
            let (hue, sat, value) = Color::hex(hex).to_hsv();
            Color::from_hsv(hue, sat.min(0.75), value.clamp(0.22, 0.42))
        };
        let last = f.songs.len().saturating_sub(1);
        let low = (roll.max(0.) as usize).min(last);
        let glow = ground(self, low).lerp(ground(self, (low + 1).min(last)), (roll - low as f32).clamp(0., 1.));
        ctx.clear_focus_list();
        Panel::new(("feed", f.opened.to_bits()), area).presence(t).order(Order::Popup).padding(0.).corner(SHEET_CORNER).show(ctx, |ui| {
            ui.opacity = t;
            let full = ui.available();
            ui.mask = ui.painter().add_mask(full, SHEET_CORNER, false, Feather::default());
            ui.clip = full;
            ui.painter().fill(full, 0., Color::hex(0x0c0c0e));
            ui.painter().gradient(full, 0., glow.fade(0.12), glow, vec2(1., 0.));
            if f.songs.is_empty() {
                if f.asked.is_some() {
                    spinner(ui, full.center(), t)
                } else {
                    let a = Rect::from_center_size(full.center(), vec2(full.width() - 80., 226.));
                    let again = ui.in_rect("none", a, |ui| match f.error {
                        Some(why) => state(ui, Icon::WifiOff, tr("Couldn’t open this page"), why, Some((tr("Try again"), Icon::Refresh))),
                        None => state(ui, Icon::Music, tr("Nothing here"), "", None),
                    });
                    if again {
                        (f.error, f.asked) = (None, Some(0));
                        self.jobs.feed(f.uri.clone(), 0, Vec::new())
                    }
                }
            } else {
                for n in low.saturating_sub(1)..=(low + 2).min(last) {
                    self.feed_picture(ui, &mut f, n, full)
                }
                close |= self.feed_words(ui, &mut f, full);
                self.feed_tools(ui, &f, full)
            }
            text(ui, sub(full, PAD, 16., full.width() * 0.45, 28.), &f.title, 14.5, Weight::Semibold, WHITE);
            let y = full.top() + 30.;
            if !f.songs.is_empty() {
                let (i, label) = if f.muted { (Icon::VolumeX, tr("Unmute  ·  M")) } else { (Icon::Volume, tr("Mute  ·  M")) };
                if apple::glyph(ui, "mute", vec2(full.right() - PAD - 84., y), 20., i, label, 0.85, false).clicked() {
                    f.muted = !f.muted;
                    self.player.send(PlayerCommand::MuteClip(f.muted))
                }
                let heard = !f.muted && self.player_clip().is_some();
                bars_in(ui, vec2(full.right() - PAD - 43., y), 17., heard, Color::white(if heard { 0.95 } else { 0.5 }));
                for (key, i, up, label, step) in [("before", Icon::ChevronUp, 42., tr("Previous track"), -1isize), ("after", Icon::ChevronDown, 0., tr("Next track"), 1)] {
                    let there = f.at.checked_add_signed(step).is_some_and(|n| n < f.songs.len());
                    let at = vec2(full.right() - PAD, full.bottom() - PAD - up);
                    if !there {
                        ui.painter().icon(at, 20., i, Color::white(0.25))
                    } else if apple::glyph(ui, key, at, 20., i, label, 0.85, false).clicked() {
                        f.go(step, now)
                    }
                }
            }
            close |= apple::glyph(ui, "close", vec2(full.right() - PAD, y), 17., Icon::Close, tr("Close"), 0.9, false).clicked()
        });
        ctx.set_negative(light);
        if close {
            self.end_feed(&mut f, now, true)
        }
        self.v.feed = Some(f)
    }

    /// The picture of a song: the video, a still of it, or the cover.
    fn feed_picture(&mut self, ui: &mut Ui, f: &mut Feed, n: usize, a: Rect) {
        let Some(p) = f.songs.get(n).cloned() else { return };
        let video = n == f.at && !f.movie.frames.is_empty();
        let tall = video || !p.still.sources.is_empty();
        let d = n as f32 - f.roll.value;
        let (y, size) = place(d, tall, a.height());
        let b = Rect::from_center_size(vec2(a.left() + a.width() * 0.65, a.center().y + y), size);
        if !b.intersects(&a) {
            return;
        }
        let near = 1. - d.abs().min(1.);
        if !tall && n == f.at {
            let playing = !f.muted && self.player_clip().is_some();
            waves(ui, b, playing, ((near - 0.7) / 0.3).clamp(0., 1.))
        }
        ui.painter().shadow(b.translate(vec2(0., 4.)), 12., 30., Color::black(0.5 * near));
        if video {
            f.movie.draw(ui, b, 12., true)
        } else {
            self.cropped(ui, b, if tall { &p.still } else { &p.track.art }, 12., 1.)
        }
        ui.painter().stroke(b, 12., 1., Color::white(0.1))
    }

    /// Everything to the left of the pictures. When another song comes only its title goes up and fades, and
    /// what else is not the same. Returns whether something was opened that takes the place of the window.
    fn feed_words(&mut self, ui: &mut Ui, f: &mut Feed, a: Rect) -> bool {
        let (Some(p), Some(old)) = (f.songs.get(f.at).cloned(), f.songs.get(f.from).cloned()) else { return false };
        let now = ui.ctx.time;
        // From 0, when the other song was picked, to 1.
        let x = if self.extra.reduce { 1. } else { ((now - f.moved) / 0.32).clamp(0., 1.) as f32 };
        if x < 1. {
            ui.ctx.request_repaint()
        }
        let x = x * x * (3. - 2. * x);
        // What goes is nearly gone before the next is seen, or the words would lie on each other.
        let (gone, seen) = ((1. - x * 1.8).max(0.), ((x - 0.4) / 0.6).max(0.));
        let up = if f.at >= f.from { -1. } else { 1. };
        let mut left = false;
        let left_edge = a.left() + PAD;
        let mid = a.left() + a.width() * 0.65;
        let wide = a.height() * PLACE * 9. / 16.;
        // Next to the widest picture, and next to a cover with its waves.
        let whole = mid - wide * 0.5 - 24. - left_edge;
        let room = whole.min(mid - wide * SMALL * 0.88 - left_edge);
        let size = (a.width() * 0.031).clamp(19., 38.);
        let share = self.player_clip();
        let thumb = 54.;

        // The title stands on the line of the artist, with room for two lines, so that one does not move the other.
        let title = clamp(ui, &p.track.title, size, Weight::Bold, room, 3);
        let two = ui.layout_text("A\nA", &TextStyle::new(size).weight(Weight::Bold)).size.y;
        let high = ui.ctx.animate(ui.make_id("title-high"), title.size.y.max(two), Tuning::SMOOTH);
        let base = a.center().y - (high + 6. + 22. + 18. + thumb) * 0.5 + high;
        let base = (base * ui.ctx.pixels_per_point).round() / ui.ctx.pixels_per_point;
        let shown = ui.opacity;
        if x < 1. {
            let was = clamp(ui, &old.track.title, size, Weight::Bold, room, 3);
            ui.opacity = shown * gone;
            ui.painter().text(vec2(left_edge, base - was.size.y + up * size * 1.1 * x), &was, WHITE);
            ui.opacity = shown
        }
        let b = rect(left_edge, base - title.size.y, title.size.x.min(room), title.size.y);
        let (r, hover) = hit(ui, "title", b, &p.track.title);
        ui.opacity = shown * seen;
        ui.painter().text(b.min - vec2(0., up * size * 0.6 * (1. - x)), &title, Color::white(lerp(1., 0.8, hover)));
        ui.opacity = shown;
        if let (true, Some(album)) = (r.clicked(), &p.track.album) {
            left = true;
            self.open(ui.ctx, &album.uri)
        }

        // Who made it.
        let y = base + 6.;
        let same = p.track.explicit == old.track.explicit && p.track.artist_names == old.track.artist_names;
        let mut by = |ui: &mut Ui, t: &Track, dy: f32, live: bool| {
            let mut x = left_edge;
            if t.explicit {
                let e = rect(x, y + dy + 3., 16., 16.);
                ui.painter().fill(e, 3.5, Color::white(0.6));
                center(ui, e, "E", 10., Weight::Bold, Color::hex(0x101012));
                x += 23.
            }
            let (enabled, id) = (std::mem::replace(&mut ui.enabled, live), ui.make_id(("artists", live)));
            self.artist_line_in(ui, id, rect(x, y + dy, left_edge + room - x, 22.), t, 15., Weight::Medium, WHITE);
            ui.enabled = enabled
        };
        if !same && x < 1. {
            ui.opacity = shown * gone;
            by(ui, &old.track, up * 11. * x, false)
        }
        ui.opacity = shown * if same { 1. } else { seen };
        by(ui, &p.track, if same { 0. } else { -up * 11. * (1. - x) }, true);
        ui.opacity = shown;

        // The cover, where the picture is that of a video, and how far the preview is.
        let y = y + 22. + 18.;
        let small = |p: &Preview| !p.still.sources.is_empty();
        let beside = ui.ctx.animate_bool(ui.make_id("beside"), small(&p), Tuning::SMOOTH).clamp(0., 1.);
        for (p, k) in [(&old, gone), (&p, seen)] {
            if small(p) && k > 0. {
                ui.opacity = shown * k;
                self.cropped(ui, rect(left_edge, y, thumb, thumb), &p.track.art, 6., 1.)
            }
        }
        ui.opacity = shown;
        let from = left_edge + (thumb + 14.) * beside;
        let line = rect(from, y + lerp(2., thumb * 0.5, beside) - 2., (room - (from - left_edge)).min(318. - (from - left_edge)), 4.);
        if p.audio.is_some() {
            ui.painter().fill(line, Corner::Capsule, Color::white(0.22));
            if let Some(share) = share {
                ui.ctx.request_repaint_after(Duration::from_millis(100));
                // As a part of the whole line, so that both ends keep its shape.
                let clip = ui.clip;
                ui.clip = clip.intersect(rect(line.left(), line.top(), line.width() * share, line.height()));
                ui.painter().fill(line, Corner::Capsule, Color::white(0.95));
                ui.clip = clip
            }
        }

        // The artist at the bottom, with the genres below.
        let foot = a.bottom() - PAD + 16.;
        let tags = ui.ctx.animate_bool(ui.make_id("tags"), !p.tags.is_empty(), Tuning::SMOOTH).clamp(0., 1.);
        let y = foot - 16. - (TAGS + 14.) * tags;
        let lead = |p: &Preview| p.lead.as_ref().map(|l| l.artist.uri.clone());
        if lead(&old) == lead(&p) || x >= 1. {
            left |= self.feed_lead(ui, &p, y, left_edge, whole)
        } else {
            ui.opacity = shown * gone;
            let enabled = std::mem::replace(&mut ui.enabled, false);
            ui.in_rect("lead-gone", a, |ui| self.feed_lead(ui, &old, y, left_edge, whole));
            ui.enabled = enabled;
            ui.opacity = shown * seen;
            left |= self.feed_lead(ui, &p, y, left_edge, whole)
        }
        let b = rect(left_edge, foot - TAGS, whole, TAGS);
        let mut picked = None;
        if old.tags != p.tags && x < 1. {
            ui.opacity = shown * gone;
            let enabled = std::mem::replace(&mut ui.enabled, false);
            ui.in_rect("tags-gone", a, |ui| genres(ui, b, &old.tags));
            ui.enabled = enabled;
            ui.opacity = shown * seen;
        } else {
            ui.opacity = shown
        }
        if let Some(n) = genres(ui, b, &p.tags) {
            picked = p.tags.get(n).cloned()
        }
        ui.opacity = shown;
        if let Some(tag) = picked {
            self.feed_tag(ui.ctx, f, &tag)
        }
        left
    }
    /// The first artist of a song, with a line in the middle at `y`.
    fn feed_lead(&mut self, ui: &mut Ui, p: &Preview, y: f32, x: f32, room: f32) -> bool {
        let Some(lead) = &p.lead else { return false };
        let end = x + room;
        let face = rect(x, y - 16., 32., 32.);
        self.cropped(ui, face, &lead.art, 16., 1.);
        let x = face.right() + 12.;
        let name = ui.ctx.measure(&lead.artist.name, 14., Weight::Semibold).x.min(room * 0.45) + 1.;
        let left = link_text_ex(ui, "lead", rect(x, y - 11., name, 22.), &lead.artist.name, 14., Weight::Semibold, WHITE).0;
        if left {
            self.open(ui.ctx, &lead.artist.uri)
        }
        let mut x = x + name + 12.;
        if let Some(count) = lead.listeners.filter(|n| *n > 0) {
            let count = tf("{count} monthly listeners", &[("count", &format_count(count))]);
            let wide = ui.ctx.measure(&count, 12.5, Weight::Regular).x + 1.;
            if x + wide + 110. < end {
                text(ui, rect(x, y - 11., wide, 22.), &count, 12.5, Weight::Regular, Color::white(0.7));
                x += wide + 14.
            }
        }
        let on = self.saved(&lead.artist.uri);
        if x + 60. < end && follow(ui, x, y, on) {
            let item = LibraryItem { name: lead.artist.name.clone(), uri: lead.artist.uri.clone(), kind: LibraryKind::Artist, art: lead.art.clone(), ..Default::default() };
            self.change(ui.ctx, Change::Save(item, !on))
        }
        left
    }
    /// Goes over to the previews of a genre, in the same window.
    fn feed_tag(&mut self, ctx: &mut Context, f: &mut Feed, tag: &FeedTag) {
        self.player.send(PlayerCommand::StopClip);
        f.movie.clear(ctx);
        f.movie.uri.clear();
        self.jobs.feed(tag.uri.clone(), 0, Vec::new());
        (f.uri, f.title) = (tag.uri.clone(), format!("#{}", tag.title));
        f.songs.clear();
        (f.next, f.asked, f.error, f.heard) = (None, Some(0), None, None);
        (f.at, f.from, f.moved, f.roll, f.pull) = (0, 0, f64::NEG_INFINITY, Spring::new(0.), Pull::default())
    }
    /// What can be done with the song in the middle.
    fn feed_tools(&mut self, ui: &mut Ui, f: &Feed, a: Rect) {
        let Some(t) = f.preview().map(|p| p.track.clone()) else { return };
        let at = |n: f32| vec2(a.right() - PAD, a.center().y + (n - 1.5) * 46.);
        if apple::glyph(ui, "more", at(0.), 21., Icon::Ellipsis, tr("More options"), 0.85, false).clicked() {
            self.popup(ui.ctx, Menu::Short(Box::new(t.clone()), None))
        }
        let b = Rect::from_center_size(at(1.), Vec2::splat(30.));
        if apple::glyph(ui, "share", at(1.), 21., Icon::Share, tr("Share"), 0.85, false).clicked() {
            self.v.share = Some(chrome::Share { uri: t.uri.clone(), name: t.title.clone(), art: t.art.clone(), from: b })
        }
        if apple::glyph(ui, "queue", at(2.), 21., Icon::Queue, tr("Add to queue"), 0.85, false).clicked() {
            if self.track_blocked(&t) {
                ui.ctx.toast(Some(Icon::Warning), tr("This artist is blocked."))
            } else {
                self.queue_track_active(&t, false);
                ui.ctx.toast(Some(Icon::Queue), tr("Added to queue"))
            }
        }
        let b = Rect::from_center_size(at(3.), Vec2::splat(30.));
        // Another song that is liked did not get liked just now.
        self.heart_apple(ui, ("heart", f.at), b, &t, 1., 20., None, true)
    }
    /// How far the preview is that plays now.
    fn player_clip(&self) -> Option<f32> {
        self.player.snapshot().clip
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `RUSTIFY_REAL` is a video of Spotify.
    #[test]
    #[ignore = "needs a file of Spotify"]
    fn real_videos_can_be_played() {
        let bytes = std::fs::read(std::env::var("RUSTIFY_REAL").unwrap()).unwrap();
        let since = Instant::now();
        let frames = native::decode_canvas(bytes).expect("a video");
        println!("video: {} frames in {:?}", frames.len(), since.elapsed());
    }
    #[test]
    fn a_swipe_goes_one_song_on() {
        const NEED: f32 = 170.;
        let mut s = Pull::default();
        // Fast at first, then it runs out for a second.
        let steps: Vec<isize> = (0..60).map(|n| s.step(-40. * 0.93f32.powi(n), 1. + n as f64 / 60., NEED)).collect();
        assert_eq!((steps.iter().sum::<isize>(), steps[0]), (1, 0));
        // The next one goes the other way.
        let back: isize = (0..20).map(|n| s.step(12., 3. + n as f64 / 60., NEED)).sum();
        assert_eq!(back, -1);
        // A small one only pulls at the picture, which goes back once it is over.
        let little: isize = (0..10).map(|n| s.step(-8., 5. + n as f64 / 60., NEED)).sum();
        let (held, over) = (s.out(5.16, NEED), s.out(5.5, NEED));
        assert!(little == 0 && held > 0.2 && held < 80. / NEED && over == 0., "{little} {held} {over}");
        // A wheel with steps needs only one of them.
        assert_eq!((s.step(-56., 7., NEED), s.step(-56., 7.05, NEED)), (1, 0));
    }
    #[test]
    fn covers_grow_toward_the_edges_and_never_touch() {
        let h = 700.;
        let (y, size) = place(0., false, h);
        assert!(y == 0. && (size.x - h * PLACE * 9. / 16. * SMALL).abs() < 0.01);
        // The next one looks in from the edge.
        let (y, size) = place(1., false, h);
        assert!(y - size.y * 0.5 < h * 0.5 - 20. && (size.x - h * PLACE * 9. / 16.).abs() < 0.01);
        for (one, two) in [(false, false), (false, true), (true, false), (true, true)] {
            for k in 0..=20 {
                let d = k as f32 / 20.;
                let ((a, s), (b, t)) = (place(-d, one, h), place(1. - d, two, h));
                assert!(b - t.y * 0.5 - (a + s.y * 0.5) >= h * BETWEEN - 0.01, "{one} {two} {d}")
            }
        }
    }
}
