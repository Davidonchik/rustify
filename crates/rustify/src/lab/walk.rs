//! Scripted walks through the app: fixtures in, PNGs out. `LAB_OUT` names the folder.
//!
//! Widgets are found by their accessible name, so the scripts survive changes of layout, and
//! a control that loses its name fails them.
use super::*;
pub(crate) mod audit;
#[cfg(windows)]
mod memory;
use crate::menus::Menu;
use rustify_player::{EqBlend, EqEffect, FilterBlend, VolumeBlend};
use fixture::{BAD_EMPTY, BAD_ENDLESS, BAD_FIELDS, BAD_HUGE, BAD_OFFLINE};
use rust_glass::{accessibility::{Node, Role}, headless::Headless, input::{Event as E, Modifiers}};

const NORMAL: (u32, u32) = (1340, 844);
const SMALL: (u32, u32) = (760, 540);
const WIDE: (u32, u32) = (1904, 1026);

/// The app, its glow, and the most zoom its window has room for.
struct Demo(Desk, ImageId, f32);
impl App for Demo {
    fn zoom(&self) -> f32 {
        zoom(self.0.extra.zoom).min(self.2)
    }
    fn update(&mut self, ctx: &mut Context, info: &FrameInfo) {
        ctx.text.set_locale(i18n::current().glyphs());
        self.0.pump_hotkeys(ctx);
        self.0.tick(ctx);
        self.0.shell(ctx, self.1);
        if chrome::AS_ELSEWHERE.get() && (css::apple() || css::spotify()) {
            chrome::strip_in_line(ctx, false, false, true);
        }
        self.0.copy_debug_info(ctx, None, info);
        self.0.share(ctx, None);
    }
}
/// The mini player, in a window as small as that.
struct Small<'a>(&'a mut Desk, ImageId, bool);
impl App for Small<'_> {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        self.0.tick(ctx);
        self.0.mini_ui(ctx, self.1, self.2);
    }
}
/// The app with the playback it was given, which a tick would take from the player again.
struct Still<'a>(&'a mut Demo);
impl App for Still<'_> {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        self.0.0.shell(ctx, self.0.1);
    }
}
struct Walk {
    host: Headless,
    app: Demo,
    size: (u32, u32),
    out: PathBuf,
}
fn list(id: &str) -> Route {
    Route::item(&format!("spotify:playlist:{id}"))
}
impl Walk {
    async fn new(size: (u32, u32)) -> Self {
        Self::scaled(size, 1.).await
    }
    /// Walks count in points, so the interface is a little smaller there than in the app. This
    /// one is drawn with as many pixels per point as asked for.
    async fn scaled(size: (u32, u32), ppp: f32) -> Self {
        Self::hosted(size, Headless::new(size.0, size.1, ppp).expect("a GPU")).await
    }
    async fn hosted(size: (u32, u32), mut host: Headless) -> Self {
        std::env::set_var("SPOTIFY_ACCESS_TOKEN", "fixture");
        assert!(fixture::active(), "set RUSTIFY_FIXTURE, or this test would sign in for real");
        // The same look as `Rustify::setup`.
        host.ctx.theme.dark = true;
        host.ctx.theme.accent = ACCENT;
        host.ctx.theme.body_size = 15.;
        host.ctx.theme.scroll_bars = false;
        load_fonts(&mut host.ctx);
        fonts(&mut host.ctx, Skin::Glass);
        host.ctx.set_accessibility(true);
        let mut desk = Desk::new(AuthSession::from_default().await.expect("fixture session"));
        desk.v.restore = None;
        desk.news = None;
        desk.player.set_volume(0.);
        let glow = glow(&mut host.ctx);
        let out = PathBuf::from(std::env::var("LAB_OUT").unwrap_or("target/ui-lab/shots".into()));
        std::fs::create_dir_all(&out).expect("output folder");
        let mut walk = Self { host, app: Demo(desk, glow, f32::MAX), size, out };
        walk.events(&[E::Focus(true)]);
        walk.wait().await;
        walk
    }
    /// A window with the second song of an album paused at 1:14.
    async fn playing(size: (u32, u32)) -> Self {
        let mut w = Self::new(size).await;
        w.play("water", 1, 74_000, true).await;
        w
    }
    fn desk(&mut self) -> &mut Desk {
        &mut self.app.0
    }
    fn desk_ref(&self) -> &Desk {
        &self.app.0
    }
    fn events(&mut self, events: &[E]) {
        self.host.step(&mut self.app, 1. / 60., events);
    }
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.events(&[]);
        }
    }
    /// Steps until pages and covers have arrived and motion has settled.
    async fn wait(&mut self) {
        let start = Instant::now();
        loop {
            self.frames(3);
            tokio::time::sleep(Duration::from_millis(15)).await;
            let d = &self.app.0;
            let loading = d.loading.keys().any(|r| r.uri() != BAD_ENDLESS);
            if start.elapsed().as_millis() > 450 && !loading && d.art.idle() && !d.audio.audio_loading {
                break;
            }
            assert!(start.elapsed().as_secs() < 20, "still loading: {:?}", d.loading.keys());
        }
        self.host.settle(&mut self.app, 1.2);
    }
    async fn go(&mut self, r: Route) {
        self.app.0.go(r);
        self.wait().await;
    }
    /// Opens the tab with the settings of the theme.
    async fn adjust(&mut self) {
        self.app.0.adjust_theme();
        self.wait().await;
    }
    /// Plays a fixture album and freezes it at `ms`, so the seek line is the same on every run.
    async fn play(&mut self, album: &str, index: usize, ms: u64, paused: bool) {
        let r = Route::item(&format!("spotify:album:{album}"));
        self.app.0.ensure(&r);
        self.wait().await;
        let page = self.app.0.pages[&r].clone();
        let (label, uri, tracks) = page.playback().expect("a playable page");
        self.app.0.start(label, uri, tracks, index);
        self.wait().await;
        self.app.0.player.seek_ms(ms);
        self.wait().await;
        assert!(self.app.0.audio.now_playing.is_some(), "playback did not start: {:?}", self.app.0.audio.error);
        if paused {
            self.app.0.player.send(PlayerCommand::SetPaused(true));
            self.wait().await;
        }
    }
    fn node(&self, label: &str) -> Option<&Node> {
        self.host.ctx.access_nodes().iter().rev().find(|n| n.label == label && n.role != Role::Heading && self.host.ctx.screen.contains(n.rect.center()))
    }
    /// Center of the topmost widget with this accessible name. The player is drawn after the page.
    fn find(&self, label: &str) -> Option<Vec2> {
        self.node(label).map(|n| n.rect.center())
    }
    /// Center of the uppermost widget with this name.
    fn top(&self, label: &str) -> Vec2 {
        // What is scrolled out of view does not count.
        let all = self.host.ctx.access_nodes().iter().filter(|n| n.label == label && n.role != Role::Heading && n.rect.center().y > 0.);
        all.map(|n| n.rect.center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no widget named {label:?}"))
    }
    fn at(&mut self, p: Vec2) {
        self.events(&[E::PointerMoved(p)]);
    }
    fn press(&mut self, p: Vec2) {
        self.at(p);
        self.events(&[E::PointerDown]);
        self.events(&[E::PointerUp]);
    }
    fn right_press(&mut self, p: Vec2) {
        self.at(p);
        self.events(&[E::SecondaryDown]);
        self.frames(2);
    }
    fn click(&mut self, label: &str) {
        let p = self.find(label).unwrap_or_else(|| panic!("no widget named {label:?}"));
        self.press(p);
    }
    fn key(&mut self, key: Key, command: bool, shift: bool) {
        self.events(&[E::Modifiers(Modifiers { ctrl: command && !cfg!(target_os = "macos"), command, shift, ..Default::default() }), E::Key(key)]);
        self.events(&[E::Modifiers(Modifiers::default())]);
    }
    fn tap(&mut self, key: Key) {
        self.key(key, false, false)
    }
    /// Drags the edge of the library by `dx`, bit by bit like a hand does.
    async fn pull(&mut self, dx: f32) {
        let p = self.find("Library width").expect("an edge to drag");
        self.at(p);
        self.events(&[E::PointerDown]);
        for n in 1..=12 {
            self.at(p + vec2(dx * n as f32 / 12., 0.))
        }
        self.events(&[E::PointerUp]);
        self.wait().await;
    }
    /// The width of the page, as the line above it.
    fn page(&self) -> Rect {
        let [_, back, _, me, _] = self.app.0.v.floating;
        Rect { min: back.min, max: me.max }
    }
    /// Names in the library column, in reading order.
    fn shelf(&mut self) -> Vec<String> {
        let names: HashSet<String> = self.desk().library().iter().map(|i| i.name.clone()).collect();
        let (edge, player) = (self.desk().v.library_edge, self.desk().v.floating[0]);
        let mut out: Vec<_> = self.host.ctx.access_nodes().iter().filter(|n| n.rect.right() <= edge.right() && !player.contains(n.rect.center()) && names.contains(&n.label)).map(|n| (n.rect.top() as i32, n.rect.left() as i32, n.label.clone())).collect();
        out.sort();
        out.dedup();
        out.into_iter().map(|n| n.2).collect()
    }
    /// The edge of the page, where no slider takes the wheel.
    fn margin(&self) -> Vec2 {
        vec2(if css::spotify() { self.app.0.v.library_edge.right() + 14. } else if css::apple() { apple::SIDE + apple::PAD + 10. } else { self.page().left() + 2. }, 200.)
    }
    /// Scrolls the page until the control is `y` below the top of the window.
    async fn scroll_to(&mut self, label: &str, y: f32) {
        self.at(self.margin());
        // What is far below is not drawn yet.
        for _ in 0..20 {
            if self.host.ctx.access_nodes().iter().any(|n| n.label == label) {
                break;
            }
            self.events(&[E::Scroll(vec2(0., -300.))]);
            self.frames(30);
        }
        let nodes = self.host.ctx.access_nodes();
        let top = nodes.iter().rev().find(|n| n.label == label).unwrap_or_else(|| panic!("no widget named {label:?}")).rect.top();
        self.events(&[E::Scroll(vec2(0., y - top))]);
        self.wait().await;
        self.at(Vec2::ZERO);
        self.wait().await;
    }
    /// Scrolls the page back to its beginning.
    async fn scroll_up(&mut self) {
        self.at(self.margin());
        self.events(&[E::Scroll(vec2(0., 50_000.))]);
        self.wait().await;
        self.at(Vec2::ZERO);
        self.wait().await;
    }
    /// Name of what the keyboard is on.
    fn on(&self) -> String {
        let id = self.host.ctx.key_focus();
        self.host.ctx.access_nodes().iter().rev().find(|n| Some(n.id) == id).map(|n| n.label.clone()).unwrap_or_default()
    }
    fn text(&mut self, s: &str) {
        self.events(&[E::Text(s.into())]);
    }
    fn uri(&mut self) -> String {
        self.desk().route.uri().to_owned()
    }
    fn save(&self, name: &str) {
        let image = image::RgbaImage::from_raw(self.size.0, self.size.1, self.host.pixels()).expect("a full frame");
        image.save(self.out.join(format!("{name}.png"))).expect("a writable folder");
    }
    /// What is seen in this place, in every `step`th of so many frames, one next to the other. Returns
    /// how many of the pictures differ from the one before.
    fn strip(&mut self, name: &str, at: Rect, frames: usize, step: usize) -> usize {
        let k = self.size.0 as f32 / self.host.ctx.screen.width();
        let (x, y, w, h) = ((at.left() * k) as u32, (at.top() * k) as u32, (at.width() * k) as u32, (at.height() * k) as u32);
        let mut all: Vec<image::RgbaImage> = Vec::new();
        for n in 0..frames {
            self.frames(1);
            if n % step == 0 {
                let image = image::RgbaImage::from_raw(self.size.0, self.size.1, self.host.pixels()).expect("a full frame");
                all.push(image::imageops::crop_imm(&image, x, y, w, h).to_image());
            }
        }
        let row = 12;
        let mut out = image::RgbaImage::new((w + 4) * row, (h + 4) * (all.len() as u32).div_ceil(row));
        for (n, i) in all.iter().enumerate() {
            image::imageops::replace(&mut out, i, ((n as u32 % row) * (w + 4)) as i64, ((n as u32 / row) * (h + 4)) as i64)
        }
        out.save(self.out.join(format!("{name}.png"))).expect("a writable folder");
        all.windows(2).filter(|p| p[0] != p[1]).count()
    }
    /// Named rows that start left of `x` and react to the pointer at both their top and bottom
    /// edge, so a row that is cut off, or lies under the player, does not count.
    fn seen(&mut self, labels: &HashSet<String>, x: f32) -> usize {
        let nodes = self.host.ctx.access_nodes();
        let rows: HashMap<i32, Rect> = nodes
            .iter()
            .filter(|n| labels.contains(&n.label) && n.rect.left() < x && n.rect.height() > 30.)
            .map(|n| (n.rect.top() as i32, n.rect))
            .collect();
        let player = self.app.0.v.floating[0];
        rows.into_values()
            .filter(|r| !r.intersects(&player))
            .filter(|r| {
                [r.top() + 3., r.bottom() - 3.].into_iter().all(|y| {
                    self.at(vec2(r.left() + 20., y));
                    self.frames(2);
                    self.host.ctx.cursor == rust_glass::context::Cursor::Pointer
                })
            })
            .count()
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn every_page() {
    let mut w = Walk::new(NORMAL).await;
    w.save("00-idle");
    w.play("water", 1, 74_000, true).await;
    for (name, route) in [
        ("01-home", Route::home()),
        ("02-playlist", list("m_road")),
        ("03-album", Route::item("spotify:album:water")),
        ("04-artist", Route::item("spotify:artist:juno")),
        ("05-library", Route::library()),
        ("06-search", Route::Search("ода".into())),
        ("07-no-results", Route::Search("zzzz".into())),
        ("08-error", Route::item(BAD_OFFLINE)),
        ("09-loading", Route::item(BAD_ENDLESS)),
        ("10-empty", Route::item(BAD_EMPTY)),
        ("11-broken", Route::item(BAD_FIELDS)),
        ("12-show", Route::item("spotify:show:pod_city")),
        ("13-episode", Route::item("spotify:episode:pod_city0")),
        ("14-song", Route::item("spotify:track:arcade1")),
        ("15-browse", Route::Search(String::new())),
        ("15-genre", Route::Genre("spotify:genre:water".into())),
        ("16-recents", Route::Recents(0)),
        ("17-folder", Route::Library("spotify:user:mira:folder:trips".into())),
        ("18-listener", Route::User("spotify:user:loop".into())),
        ("19-files", Route::Files),
        ("20-settings", Route::Settings),
        ("21-no-category", Route::Home("audiobooks-chip".into())),
    ] {
        w.go(route).await;
        w.save(name);
        let mut ids = HashSet::new();
        let twice = w.host.ctx.access_nodes().iter().find(|n| !ids.insert(n.id)).map(|n| n.label.clone());
        assert!(twice.is_none(), "{name}: two widgets share the state of {twice:?}");
    }
    w.go(Route::home()).await;
    for (name, pane) in [("22-queue", Pane::Queue), ("23-lyrics", Pane::Lyrics), ("24-details", Pane::Details), ("25-devices", Pane::Connect), ("26-output", Pane::AudioOutput)] {
        w.desk().v.pane = pane;
        w.wait().await;
        w.save(name);
    }
    w.desk().v.pane = Pane::None;
    w.play("harbor", 1, 74_000, true).await;
    w.save("27-light-cover");
    // Everything that can be pressed has a name for a screen reader.
    let nameless: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable() && n.label.is_empty()).map(|n| n.rect).collect();
    assert!(nameless.is_empty(), "controls without a name at {nameless:?}");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn every_language() {
    let mut w = Walk::playing(NORMAL).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    for language in i18n::Language::ALL {
        i18n::set(language);
        w.desk().extra.language = Some(language);
        let tag = format!("70-{:02}-{language:?}", language.index());
        for (name, route) in [("home", Route::home()), ("playlist", list("m_road")), ("album", Route::item("spotify:album:water")), ("settings", Route::Settings)] {
            w.go(route).await;
            w.save(&format!("{tag}-{name}"));
        }
        // The list opens at the language that is on.
        let name = language.native_name();
        w.click(name);
        w.wait().await;
        w.save(&format!("{tag}-picker"));
        let nodes = w.host.ctx.access_nodes();
        let items: Vec<_> = nodes.iter().filter(|n| n.role == Role::MenuItem).collect();
        let (first, last) = (items.first().unwrap().rect.top(), items.last().unwrap().rect.bottom());
        let on = items.iter().find(|n| n.label == name).unwrap_or_else(|| panic!("no {name} in the list")).rect;
        let button = nodes.iter().find(|n| n.role == Role::ComboBox && n.label == name).unwrap().rect;
        assert!((on.center().y - button.center().y).abs() < 260., "{name} is out of sight: {on:?}, {first} to {last}, {button:?}");
        w.tap(Key::Escape);
        w.wait().await;
    }
    i18n::set(i18n::Language::English);
    css::set_skin(Skin::Glass);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn every_size() {
    let titles: HashSet<String> = fixture::all_tracks().into_iter().map(|t| t.title).collect();
    for (size, tag, rows) in [(SMALL, "small", 2), ((1000, 640), "medium", 4), (NORMAL, "normal", 9), (WIDE, "wide", 13), ((2560, 1400), "huge", 21)] {
        let mut w = Walk::playing(size).await;
        w.save(&format!("30-{tag}-home"));
        w.go(list("m_road")).await;
        let seen = w.seen(&titles, f32::MAX);
        assert!(seen >= rows, "{tag}: {seen} tracks are in view, {rows} have to be");
        w.at(Vec2::ZERO);
        w.save(&format!("31-{tag}-playlist"));
        w.desk().v.pane = Pane::Queue;
        w.wait().await;
        w.save(&format!("32-{tag}-queue"));
        // Somebody else's playlist has the most buttons in its head.
        w.go(list("m_rain")).await;
        let more = w.node("More options").expect("the menu of the page").rect;
        assert!(more.right() <= size.0 as f32 - w.desk().look.side - w.desk().look.gap, "{tag}: the menu of the page is under the queue");
        w.save(&format!("39-{tag}-someones-playlist"));
        w.desk().v.pane = Pane::None;
        w.go(Route::item("spotify:artist:juno")).await;
        w.save(&format!("33-{tag}-artist"));
        w.go(Route::Search("vera".into())).await;
        w.save(&format!("34-{tag}-search"));
        w.go(Route::Settings).await;
        w.save(&format!("35-{tag}-settings"));
        w.desk().expand_player();
        w.wait().await;
        w.save(&format!("36-{tag}-stage"));
        w.tap(Key::Char('l'));
        w.wait().await;
        w.save(&format!("37-{tag}-stage-lyrics"));
        w.tap(Key::F(11));
        w.wait().await;
        w.save(&format!("38-{tag}-full-screen"));
        w.tap(Key::Escape);
        w.tap(Key::Escape);
        w.wait().await;
        assert!(!w.desk().v.expanded && !w.desk().v.fullscreen);
    }
}
/// In the Spotify version Mix stands behind the three dots, and the order of a list does not lie on the
/// arrow behind it, however long its name is.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn mix_stands_with_the_buttons() {
    use crate::i18n;
    for language in [i18n::Language::English, i18n::Language::Russian] {
        for (skin, size, tag) in [(Skin::Spotify, NORMAL, "sp"), (Skin::Spotify, SMALL, "sp-small"), (Skin::Glass, NORMAL, "glass"), (Skin::Glass, SMALL, "glass-small")] {
            let mut w = Walk::new(size).await;
            w.app.0.set_skin(&mut w.host.ctx, skin);
            i18n::set(language);
            for (name, route) in [("liked", Route::item(LIKED)), ("own", list("m_road")), ("other", list("m_rain")), ("show", Route::item("spotify:show:pod_city"))] {
                w.go(route).await;
                w.wait().await;
                w.save(&format!("mix-row-{tag}-{name}-{language:?}"));
                let page = |w: &Walk, labels: [&str; 2]| w.host.ctx.access_nodes().iter().filter(|n| labels.contains(&n.label.as_str()) && n.rect.left() > 60.).map(|n| n.rect).collect::<Vec<_>>();
                if name != "show" {
                    let mix = page(&w, [i18n::tr("Mix"); 2]);
                    assert_eq!(mix.len(), 1, "{tag} {name}: {mix:?}");
                    let dots = page(&w, [i18n::tr("More options"); 2]);
                    let beside = dots.iter().any(|d| (d.center().y - mix[0].center().y).abs() < 1. && d.right() <= mix[0].left());
                    assert!(skin != Skin::Spotify || size != NORMAL || beside, "{tag} {name}: {mix:?} and {dots:?}");
                }
                let combos: Vec<Rect> = w.host.ctx.access_nodes().iter().filter(|n| matches!(n.role, rust_glass::accessibility::Role::ComboBox)).map(|n| n.rect).collect();
                let arrows = page(&w, [i18n::tr("Descending"), i18n::tr("Ascending")]);
                let mix = page(&w, [i18n::tr("Mix"); 2]);
                for c in &combos {
                    assert!(arrows.iter().chain(&mix).all(|a| !a.intersects(c)), "{tag} {name}: {c:?} lies on {arrows:?} or {mix:?}")
                }
            }
        }
    }
    i18n::set(i18n::Language::English);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn albums_can_mix_in_every_theme() {
    i18n::set(i18n::Language::English);
    let album = "spotify:album:water";
    for (skin, size, tag) in [
        (Skin::Spotify, NORMAL, "spotify"),
        (Skin::Glass, SMALL, "glass-small"),
        (Skin::Apple, NORMAL, "apple"),
    ] {
        let mut w = Walk::new(size).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.desk().extra.mixes.remove(album);
        w.go(Route::item(album)).await;
        w.click("Mix");
        w.wait().await;
        assert!(w.desk().mixes(album), "{tag}");
        assert!(!w.desk().mixes("spotify:playlist:m_road"), "{tag}");
        w.save(&format!("album-mix-{tag}"));
        if size == SMALL {
            w.at(vec2(size.0 as f32 * 0.6, 200.));
            w.events(&[E::Scroll(vec2(0., -240.))]);
            w.wait().await;
        }
        let transition = w.top("Transition: Auto");
        w.press(transition);
        w.wait().await;
        assert_eq!(w.desk().mixer.editor.as_ref().map(|e| e.list.as_str()), Some(album));
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn songs_are_mixed() {
    for (skin, size, tag) in [(Skin::Spotify, NORMAL, "sp"), (Skin::Glass, NORMAL, "glass"), (Skin::Spotify, SMALL, "sp-small"), (Skin::Glass, SMALL, "glass-small")] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.desk().extra.mixes.remove("spotify:playlist:m_road");
        w.go(list("m_road")).await;
        w.click("Mix");
        w.wait().await;
        w.save(&format!("mix-40-{tag}-list"));
        if size == SMALL {
            w.at(vec2(size.0 as f32 * 0.6, 200.));
            w.events(&[E::Scroll(vec2(0., -240.))]);
            w.wait().await;
        }
        let first = w.top("Transition: Auto");
        w.press(first);
        w.wait().await;
        w.save(&format!("mix-41-{tag}-editor"));
        let current = |w: &mut Walk| w.desk().mixer.editor.as_ref().and_then(|e| e.draft);
        assert_eq!(current(&mut w), None);
        if size == SMALL {
            w.tap(Key::Escape);
            w.wait().await;
            w.desk().toggle_mix("spotify:playlist:m_road");
            w.wait().await;
            continue;
        }
        // The same word names an equalizer further down.
        let rise = w.top("Rise");
        w.press(rise);
        w.wait().await;
        let t = current(&mut w).unwrap_or_else(|| panic!("{tag}: a draft transition"));
        assert_eq!((t.volume, t.eq, t.filter, t.shift), (VolumeBlend::Overlap, EqBlend::BassSwap, FilterBlend::None, [0, 0]));
        w.click("Save");
        w.wait().await;
        let stored = |w: &mut Walk| w.desk().extra.mixes.get("spotify:playlist:m_road").and_then(|m| m.pairs.values().next().copied());
        assert_eq!(stored(&mut w).map(|t| (t.volume, t.eq, t.filter)), Some((VolumeBlend::Overlap, EqBlend::BassSwap, FilterBlend::None)), "{tag}");
        w.save(&format!("mix-43-{tag}-rise"));
        // A line that is pointed at can be changed, which its control says in the same color.
        let wave = w.host.ctx.access_nodes().iter().find(|n| n.role == Role::Slider && n.rect.height() > 40. && n.rect.width() > 100.).expect("a waveform").rect;
        let found = (0..wave.height() as u32).any(|y| {
            w.at(vec2(wave.center().x, wave.top() + y as f32));
            w.desk().mixer.editor.as_ref().is_some_and(|e| e.hover_curve.is_some())
        });
        assert!(found, "{tag}: no line in {wave:?}");
        w.frames(30);
        w.save(&format!("mix-45-{tag}-customise"));
        // The first song leaves four beats earlier, moved by keys instead of the hand.
        let song = match &w.desk().pages[&list("m_road")].playback().unwrap().2[0] {
            t => t.title.clone(),
        };
        let nodes = w.host.ctx.access_nodes();
        let lane = nodes
            .iter()
            .find(|n| n.role == rust_glass::accessibility::Role::Slider && n.label == song)
            .or_else(|| nodes.iter().find(|n| n.role == rust_glass::accessibility::Role::Slider && n.rect.height() > 40.))
            .expect("a waveform")
            .rect;
        // Beside the card: in the middle of it a press takes the curve of the volume.
        let lane = vec2(lane.left() + 20., lane.center().y);
        let before = w.desk().mixer.editor.as_ref().unwrap().songs.clone();
        let prior = w.desk().planned(before.each_ref(), Some(&t)).unwrap();
        // The wave follows the hand, and one undo takes that back.
        w.at(lane);
        w.events(&[E::PointerDown]);
        for n in 1..=8 {
            w.at(lane + vec2(n as f32 * 6., 0.));
        }
        w.events(&[E::PointerUp]);
        w.wait().await;
        let start = current(&mut w).and_then(|t| t.start_ms[0]);
        assert!(start.is_some_and(|ms| ms < prior.leave_ms), "{start:?} after {}", prior.leave_ms);
        w.key(Key::Char('z'), true, false);
        w.wait().await;
        assert_eq!(current(&mut w), Some(t));
        // The buttons between the two waves are above them.
        w.at(Vec2::ZERO);
        w.wait().await;
        w.click("Stop transition preview");
        w.wait().await;
        w.click("Play transition preview");
        w.wait().await;
        w.click("Length in bars");
        w.wait().await;
        w.click("4 bars");
        w.wait().await;
        assert_eq!(current(&mut w).map(|t| t.bars), Some(4));
        w.key(Key::Char('z'), true, false);
        w.wait().await;
        assert_eq!(current(&mut w), Some(t));
        w.press(lane);
        for _ in 0..4 {
            w.tap(Key::Left)
        }
        w.wait().await;
        let moved = current(&mut w).unwrap();
        let edited = w.desk().planned(before.each_ref(), Some(&moved)).unwrap();
        let grid = w.desk().grid(&before[0].uri).unwrap();
        let expected = if prior.bars > 0 {
            grid.beats.iter().rev().filter(|b| u64::from(b.0) < prior.leave_ms).nth(3).unwrap().0 as u64
        } else { prior.leave_ms - 4000 };
        assert_eq!(edited.leave_ms, expected);
        assert_eq!(edited.enter_ms, prior.enter_ms);
        assert_eq!(stored(&mut w), Some(t));
        // What the player opens takes the place of the editor, after a question.
        w.click("Queue");
        w.wait().await;
        assert!(w.desk().v.pane == Pane::None && w.desk().mixer.confirm.is_some());
        w.save(&format!("mix-44-{tag}-question"));
        w.click("Keep editing");
        w.wait().await;
        assert_eq!(current(&mut w), Some(moved));
        w.click("Save");
        w.wait().await;
        w.save(&format!("mix-42-{tag}-custom"));
        let nameless: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable() && n.label.is_empty()).map(|n| n.rect).collect();
        assert!(nameless.is_empty(), "{tag}: controls without a name at {nameless:?}");
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.find("Transition: Custom").is_some() && w.desk().route == list("m_road"), "{tag}: only the panel closes");
        let custom = w.top("Transition: Custom");
        w.press(custom);
        w.wait().await;
        let auto = w.top("Auto");
        w.press(auto);
        w.wait().await;
        w.click("Save");
        w.wait().await;
        assert_eq!(w.desk().extra.mixes.get("spotify:playlist:m_road").and_then(|m| m.pairs.values().next().copied()), None, "{tag}: nothing is kept for an automatic transition");
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.find("Transition: Auto").is_some());
        w.desk().toggle_mix("spotify:playlist:m_road");
        w.wait().await;
        assert!(w.find("Transition: Auto").is_none());
    }
}
/// The whole way: a list with Mix on, the tempos, the plan, and the player that follows it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_mix_plays_through() {
    let mut w = Walk::new(NORMAL).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.desk().extra.reduce = true;
    let route = list("m_road");
    w.go(route.clone()).await;
    let page = w.desk().pages[&route].clone();
    let (label, uri, tracks) = page.playback().expect("a playable page");
    w.desk().extra.mixes.remove(uri);
    w.desk().toggle_mix(uri);
    let short = rustify_core::mix::Transition { bars: 2, ..Default::default() };
    w.desk().extra.mixes.get_mut(uri).unwrap().pairs.insert(format!("{} {}", tracks[0].uri, tracks[1].uri), short);
    w.desk().start(label, uri, tracks, 0);
    w.wait().await;
    let (_, songs, blend) = w.desk().mixer.sent.clone().expect("the player knows how the first song ends");
    assert_eq!(songs, [tracks[0].uri.clone(), tracks[1].uri.clone()]);
    assert!(blend.length_ms > 3_000 && blend.length_ms < 4_500, "{blend:?}");
    w.desk().player.seek_ms(blend.leave_ms - 3_000);
    let (start, mut mixed) = (Instant::now(), false);
    loop {
        w.frames(1);
        tokio::time::sleep(Duration::from_millis(10)).await;
        let a = w.desk().local.clone();
        mixed |= a.mixing;
        assert!(!a.audio_loading || !mixed, "the next song has to be there already");
        if a.now_playing.as_ref().is_some_and(|t| t.uri == tracks[1].uri) {
            assert!(mixed, "the songs were never heard together");
            // The incoming song becomes current as soon as it starts over the outgoing tail.
            assert!(a.position_ms.abs_diff(blend.enter_ms) < 400, "at {} instead of {}", a.position_ms, blend.enter_ms);
            break;
        }
        assert!(start.elapsed().as_secs() < 15, "still at {} of the first song, blend {blend:?}", a.position_ms);
    }
    // The bar has switched to B, yet the editor for A -> B must still change
    // the sounding overlap. A separate preview would pause the main clock.
    let before = w.desk().local.clone();
    w.press(w.top("Transition: Custom"));
    w.frames(2);
    w.click("Fade");
    assert_ne!(blend.eq, EqBlend::None);
    for (expected, discard) in [(EqBlend::None, false), (blend.eq, true)] {
        if discard {
            w.tap(Key::Escape);
            w.frames(2);
            w.click("Discard");
        }
        loop {
            w.frames(1);
            let a = w.desk().local.clone();
            assert!(start.elapsed().as_secs() < 15 && a.mixing && a.is_playing() && a.mix_preview.is_none(), "lost the live mix while setting {expected:?}");
            assert_eq!(a.playback_generation, before.playback_generation);
            assert_eq!(a.finished_serial, before.finished_serial);
            if a.mixing_from.as_ref().is_some_and(|(from, b)| from == &tracks[0].uri && b.eq == expected)
                && a.position_ms > before.position_ms {
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        if !discard {
            w.save("mix-50-playing");
        }
    }
    assert_eq!(w.desk().chosen(uri, &tracks[0].uri, &tracks[1].uri), Some(short));
    w.wait().await;
    let next = w.desk().mixer.sent.clone().expect("and how the second one does").1;
    assert_eq!(next, [tracks[1].uri.clone(), tracks[2].uri.clone()]);
    // Whoever wants to fall asleep at the end of a song gets to hear that.
    w.desk().v.sleep = Some(SleepTimer::EndOfTrack { uri: tracks[1].uri.clone() });
    w.wait().await;
    assert!(w.desk().mixer.sent.is_none());
    w.desk().v.sleep = None;
    w.desk().player.set_repeat(RepeatMode::Context);
    w.desk().start(label, uri, tracks, tracks.len() - 1);
    w.wait().await;
    assert_eq!(w.desk().local.repeat, RepeatMode::Context);
    assert_eq!(w.desk().local.duration_ms, tracks.last().unwrap().duration_ms);
    assert!(w.desk().mixer.sent.is_none(), "repeat does not invent a transition back to the first row");
    w.desk().player.set_repeat(RepeatMode::Off);
    w.desk().toggle_mix(uri);
}
/// The choice of the first start, on its own.
struct Choice(Option<Skin>);
impl App for Choice {
    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        let all = ctx.screen;
        ctx.background().fill(all, 0., Color::hex(0x15131f));
        self.0 = self.0.or(skin::choose(ctx));
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_version() {
    let mut w = Walk::playing(NORMAL).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    for (name, route) in [
        ("01-home", Route::home()),
        ("02-playlist", list("m_road")),
        ("03-album", Route::item("spotify:album:water")),
        ("04-artist", Route::item("spotify:artist:juno")),
        ("05-library", Route::library()),
        ("06-search", Route::Search("ода".into())),
        ("07-liked", Route::item(LIKED)),
        ("08-error", Route::item(BAD_OFFLINE)),
        ("10-empty", Route::item(BAD_EMPTY)),
        ("11-broken", Route::item(BAD_FIELDS)),
        ("12-show", Route::item("spotify:show:pod_city")),
        ("13-episode", Route::item("spotify:episode:pod_city0")),
        ("15-browse", Route::Search(String::new())),
        ("16-recents", Route::Recents(0)),
        ("18-listener", Route::User("spotify:user:loop".into())),
        ("20-settings", Route::Settings),
    ] {
        w.go(route).await;
        w.save(&format!("sp-{name}"));
        let mut ids = HashSet::new();
        let twice = w.host.ctx.access_nodes().iter().find(|n| !ids.insert(n.id)).map(|n| n.label.clone());
        assert!(twice.is_none(), "{name}: two widgets share the state of {twice:?}");
    }
    w.go(list("m_road")).await;
    for (name, pane) in [("22-queue", Pane::Queue), ("23-lyrics", Pane::Lyrics), ("24-details", Pane::Details), ("25-devices", Pane::Connect), ("26-output", Pane::AudioOutput)] {
        w.desk().v.pane = pane;
        w.wait().await;
        w.save(&format!("sp-{name}"));
    }
    let nameless: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable() && n.label.is_empty()).map(|n| n.rect).collect();
    assert!(nameless.is_empty(), "controls without a name at {nameless:?}");
    // Opening a page closes the lyrics that lie over it.
    w.desk().v.pane = Pane::Lyrics;
    w.go(Route::home()).await;
    assert!(w.desk().v.pane == Pane::None);
    // And back, with everything that belongs to the glass.
    w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
    w.wait().await;
    assert!(w.host.ctx.theme.flat.is_none() && w.desk().look == Look::default());
    w.save("sp-29-back-to-glass");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_version() {
    use apple::Place;
    // As large as the window of Music that it was measured against.
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.wait().await;
    w.save("am-00-idle");
    w.play("water", 1, 74_000, true).await;
    for (name, route) in [
        ("01-home", Route::home()),
        ("02-playlist", list("m_road")),
        ("03-album", Route::item("spotify:album:water")),
        ("04-artist", Route::item("spotify:artist:juno")),
        ("05-library", Route::library()),
        ("06-search", Route::Search("ода".into())),
        ("07-liked", Route::item(LIKED)),
        ("08-error", Route::item(BAD_OFFLINE)),
        ("10-empty", Route::item(BAD_EMPTY)),
        ("11-broken", Route::item(BAD_FIELDS)),
        ("12-show", Route::item("spotify:show:pod_city")),
        ("13-episode", Route::item("spotify:episode:pod_city0")),
        ("15-browse", Route::Search(String::new())),
        ("16-recents", Route::Recents(0)),
        ("18-listener", Route::User("spotify:user:loop".into())),
        ("19-files", Route::Files),
        ("20-settings", Route::Settings),
        ("49-new", Place::New.route()),
        ("50-radio", Place::Radio.route()),
        ("51-added", Place::Added.route()),
        ("52-artists", Place::Artists.route()),
        ("53-albums", Place::Albums.route()),
        ("54-songs", Place::Songs.route()),
        ("55-playlists", Place::Playlists.route()),
    ] {
        w.go(route).await;
        w.save(&format!("am-{name}"));
        let mut ids = HashSet::new();
        let twice = w.host.ctx.access_nodes().iter().find(|n| !ids.insert(n.id)).map(|n| n.label.clone());
        assert!(twice.is_none(), "{name}: two widgets share the state of {twice:?}");
    }
    w.go(Route::item("spotify:album:water")).await;
    for (name, pane) in [("22-queue", Pane::Queue), ("23-lyrics", Pane::Lyrics), ("24-details", Pane::Details), ("25-devices", Pane::Connect), ("26-output", Pane::AudioOutput)] {
        w.desk().v.pane = pane;
        w.wait().await;
        w.save(&format!("am-{name}"));
    }
    w.desk().v.pane = Pane::None;
    w.desk().expand_player();
    w.wait().await;
    w.save("am-30-stage");
    w.tap(Key::Char('l'));
    w.wait().await;
    w.save("am-31-stage-lyrics");
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    w.save("am-32-stage-queue");
    let nameless: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable() && n.label.is_empty()).map(|n| n.rect).collect();
    assert!(nameless.is_empty(), "controls without a name at {nameless:?}");
    // In a light window, where pages in the color of a cover stay as they are.
    (w.desk().v.pane, w.desk().v.expanded) = (Pane::None, false);
    w.desk().extra.appearance = Appearance::Light;
    for (name, route) in [
        ("01-home", Route::home()),
        ("03-album", Route::item("spotify:album:water")),
        ("06-search", Route::Search("ода".into())),
        ("15-browse", Route::Search(String::new())),
        ("16-recents", Route::Recents(0)),
        ("20-settings", Route::Settings),
        ("50-radio", Place::Radio.route()),
        ("52-artists", Place::Artists.route()),
        ("54-songs", Place::Songs.route()),
    ] {
        w.go(route).await;
        w.save(&format!("am-light-{name}"));
    }
    w.desk().v.pane = Pane::Lyrics;
    w.wait().await;
    w.right_press(vec2(700., 300.));
    let queue = w.find("Add to queue").expect("an entry for the queue");
    w.at(queue);
    w.wait().await;
    w.save("am-light-60-menu");
    w.tap(Key::Escape);
    w.wait().await;
    w.desk().extra.appearance = Appearance::System;
    // And back. The pages of this version stay behind.
    (w.desk().v.pane, w.desk().v.expanded) = (Pane::None, false);
    w.go(Place::Radio.route()).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
    w.wait().await;
    assert!(w.desk().route == Route::home() && w.desk().look == Look::default());
    w.save("am-40-back-to-glass");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_version_at_every_size() {
    let titles: HashSet<String> = fixture::all_tracks().into_iter().map(|t| t.title).collect();
    for (size, tag, rows) in [(SMALL, "small", 2), ((1000, 640), "medium", 3), (WIDE, "wide", 9), ((2560, 1400), "huge", 16)] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
        w.wait().await;
        w.save(&format!("am-60-{tag}-home"));
        w.go(list("m_rain")).await;
        let seen = w.seen(&titles, f32::MAX);
        assert!(seen >= rows, "{tag}: {seen} tracks are in view, {rows} have to be");
        w.at(Vec2::ZERO);
        w.wait().await;
        w.save(&format!("am-61-{tag}-playlist"));
        w.desk().v.pane = Pane::Queue;
        w.wait().await;
        w.save(&format!("am-62-{tag}-queue"));
        w.desk().v.pane = Pane::None;
        w.go(Route::item("spotify:artist:juno")).await;
        w.save(&format!("am-63-{tag}-artist"));
        w.go(apple::Place::Artists.route()).await;
        w.save(&format!("am-64-{tag}-artists"));
        w.go(Route::Search("vera".into())).await;
        w.save(&format!("am-65-{tag}-search"));
        w.desk().expand_player();
        w.wait().await;
        w.save(&format!("am-66-{tag}-stage"));
        w.tap(Key::Char('l'));
        w.wait().await;
        w.save(&format!("am-67-{tag}-stage-lyrics"));
        let screen = w.host.ctx.screen;
        let outside: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable() && !screen.expand(1.).contains(n.rect.max) && n.rect.top() < screen.bottom() && n.rect.right() > screen.right() + 1.).map(|n| n.label.clone()).collect();
        assert!(outside.is_empty(), "{tag}: {outside:?} are cut off");
    }
}
/// An artist and an album open from their cards on Home, and close again, frame by frame.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_pages_open() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.wait().await;
    for (name, tag) in [("Juno Vale", "artist"), ("Long Way Down to Water", "album")] {
        let card = w.host.ctx.access_nodes().iter().find(|n| n.label == name && n.rect.height() > 200.).expect("a card").rect.center();
        w.press(card);
        for n in 0..30 {
            // The network answers after a moment.
            tokio::time::sleep(Duration::from_millis(12)).await;
            w.frames(2);
            w.save(&format!("am-80-{tag}-open-{n:02}"));
        }
        w.wait().await;
        w.click("Back");
        for n in 0..20 {
            w.frames(2);
            w.save(&format!("am-80-{tag}-back-{n:02}"));
        }
        w.wait().await;
    }
}
/// Shelves of Home with a single card stand in one row.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_single_cards() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Light;
    w.wait().await;
    let Page::Home(mut home) = (*w.desk().pages[&Route::home()]).clone() else { panic!("Home is there") };
    let cards = home.sections.remove(1).cards;
    for (n, title) in ["Made for you", "More like Sqwore", "Made for you"].into_iter().enumerate() {
        home.sections.insert(1 + n, HomeSection { title: title.into(), cards: vec![cards[n].clone()], ..Default::default() })
    }
    w.desk().pages.insert(Route::home(), Arc::new(Page::Home(home)));
    w.wait().await;
    w.at(vec2(700., 600.));
    w.events(&[E::Scroll(vec2(0., -560.))]);
    w.wait().await;
    w.save("am-84-single-cards");
    assert!(w.find("More like Sqwore").is_none());
    // What was played last is there once: as Spotify gives it, or from the history without that.
    let Page::Home(mut home) = (*w.desk().pages[&Route::home()]).clone() else { panic!("Home is there") };
    w.events(&[E::Scroll(vec2(0., 5000.))]);
    w.wait().await;
    assert!(w.find("Recently played").is_some());
    let cards = home.sections.iter().find(|s| s.cards.len() > 2).expect("a shelf").cards.clone();
    home.sections.insert(1, HomeSection { title: "Recents".into(), cards, recent: true, ..Default::default() });
    w.desk().pages.insert(Route::home(), Arc::new(Page::Home(home)));
    w.wait().await;
    w.save("am-84-recents");
    assert!(w.find("Recents").is_some() && w.find("Recently played").is_none());
}
/// All artists are a grid first, and a click on one shows the records.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_artists() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Light;
    w.go(apple::Place::Artists.route()).await;
    w.save("am-85-all-artists");
    let face = w.host.ctx.access_nodes().iter().find(|n| n.label == "Juno Vale" && n.rect.left() > 500.).expect("an artist in the grid").rect.center();
    w.press(face);
    w.wait().await;
    assert!(w.find("Glass Arcade").is_some(), "the records of the artist");
    w.save("am-85-one-artist");
    // The songs and then the cover get narrower next to the sheet, without a jump.
    let screen = w.host.ctx.screen.right();
    let title = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.label == "Glass Arcade" && n.rect.height() < 30.).expect("the title of a record").rect.left();
    let mut last = title(&w);
    for (way, step) in [("open", 40), ("shut", 40)] {
        w.desk().flip(Pane::Queue);
        for n in 0..step {
            w.frames(1);
            let now = title(&w);
            assert!((now - last).abs() < 16., "{way}, step {n}: from {last} to {now}");
            last = now
        }
        w.wait().await;
        w.save(&format!("am-85-one-artist-{way}"));
        if way == "open" {
            let sheet = screen - w.desk().look.side;
            let out: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.label == "More options" && n.rect.left() < sheet && n.rect.right() > sheet).map(|n| n.rect).collect();
            assert!(out.is_empty(), "below the sheet: {out:?}")
        }
    }
    w.click("All artists");
    w.wait().await;
    assert!(w.find("Glass Arcade").is_none(), "the grid again");
    // The column is as wide as its line is pulled, and a double click puts it back.
    let line = |w: &Walk| w.node("All artists").expect("the first line").rect;
    let usual = line(&w);
    let edge = vec2(usual.right() + 10., 500.);
    for (by, name) in [(120., "wide"), (-600., "narrow")] {
        let from = vec2(line(&w).right() + 10., 500.);
        w.at(from);
        w.events(&[E::PointerDown]);
        w.at(from + vec2(by, 0.));
        w.frames(3);
        w.events(&[E::PointerUp]);
        w.wait().await;
        w.save(&format!("am-85-column-{name}"));
        let now = line(&w).width();
        let want = if by > 0. { usual.width() + by } else { 130. };
        assert!((now - want).abs() < 2., "{name}: {now} instead of {want}");
        assert!(w.desk().extra.artists_width > 0.);
    }
    let from = vec2(line(&w).right() + 10., 500.);
    w.press(from);
    w.press(from);
    w.wait().await;
    assert!((line(&w).right() + 10. - edge.x).abs() < 1., "the usual width again");
}
/// Another device changed Liked Songs. The fixture is the current collection, and only the
/// copy already open in Rustify is out of date. Neither visit asks for a manual reload.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn liked_songs_sync_on_open_and_focus() {
    let mut w = Walk::new(NORMAL).await;
    w.go(Route::home()).await;
    let route = Route::item(LIKED);
    let page = w.desk_ref().pages[&route].clone();
    let Page::List(current) = page.as_ref() else { panic!("no Liked Songs") };
    assert_eq!(current.tracks.len(), 64);
    let added = &current.tracks[0].uri;
    let removed = fixture::all_tracks().into_iter().find(|t| !w.desk_ref().saved(&t.uri)).unwrap();
    for opening in [true, false] {
        let mut old = current.clone();
        if opening {
            // A like and an unlike together leave the number of songs unchanged.
            old.tracks[0] = removed.clone();
        } else {
            w.events(&[E::Focus(false)]);
            assert!(!w.host.ctx.input.focused);
            old.tracks.remove(0);
            old.uids.remove(0);
        }
        old.total_tracks = old.tracks.len() as u64;
        old.total_ms = old.tracks.iter().map(|t| t.duration_ms).sum();
        let d = w.desk();
        let Page::Library(lib) = Arc::make_mut(d.pages.get_mut(&Route::library()).unwrap()) else { panic!("no library") };
        let item = lib.items.iter_mut().find(|i| i.kind == LibraryKind::LikedSongs).unwrap();
        item.count = Some(old.total_tracks);
        item.subtitle.clear();
        d.likes = old.tracks.iter().map(|t| t.uri.clone()).collect();
        d.pages.insert(route.clone(), Arc::new(Page::List(old)));
        assert!(!d.saved(added));
        assert_eq!(d.saved(&removed.uri), opening);
        // Old enough to check on a visit, too fresh for the periodic check.
        d.v.liked_sync.checked = Some(Instant::now() - Duration::from_secs(6));
        if opening {
            d.go(route.clone());
        } else {
            w.events(&[E::Focus(true)]);
        }
        w.wait().await;
        let start = Instant::now();
        while w.desk_ref().v.liked_sync.in_flight.is_some() {
            assert!(start.elapsed() < Duration::from_secs(5), "the collection is still loading");
            tokio::time::sleep(Duration::from_millis(15)).await;
            w.frames(3);
        }
        let d = w.desk_ref();
        assert_eq!(d.route, route);
        let Page::List(list) = d.pages[&route].as_ref() else { panic!("lost Liked Songs") };
        assert!(list.tracks.iter().map(|t| &t.uri).eq(current.tracks.iter().map(|t| &t.uri)));
        assert!(d.saved(added) && !d.saved(&removed.uri));
        assert_eq!(d.library().iter().find(|i| i.kind == LibraryKind::LikedSongs).unwrap().count, Some(64));
    }
    // Neither a failed request nor a late reply should replace a good collection.
    let d = w.desk();
    let good = d.pages[&route].clone();
    d.v.liked_sync.in_flight = Some(42);
    d.jobs.send(Event::Likes(41, Ok(Some(Arc::new(Page::List(PlaylistPage::default()))))));
    d.jobs.send(Event::Likes(42, Err(())));
    w.frames(3);
    assert!(Arc::ptr_eq(&good, &w.desk_ref().pages[&route]));
    assert!(w.desk_ref().saved(added));
    assert_eq!(w.desk_ref().v.liked_sync.failures, 1);
}
/// The chips above the liked songs show only the songs of a mood, and Play takes those.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_moods() {
    let mut w = Walk::new((1200, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(Route::item(LIKED)).await;
    w.wait().await;
    w.save("am-moods");
    let top = |w: &Walk, label: &str| w.node(label).map(|n| n.rect.top()).unwrap_or_else(|| panic!("no {label}"));
    // The one of the page, and not that of the player.
    let play = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.label == "Play" && n.rect.width() > 100.).expect("the button of the page").rect;
    assert!(play(&w).bottom() < top(&w, "Sad") && top(&w, "Sad") < w.host.ctx.access_nodes().iter().filter(|n| n.label == "Song options").map(|n| n.rect.top()).fold(f32::MAX, f32::min));
    let page = w.desk().pages[&Route::item(LIKED)].clone();
    let Page::List(l) = &*page else { panic!("a list") };
    let all: Vec<usize> = (0..l.tracks.len()).collect();
    assert_eq!(w.desk().in_mood(&l.tracks, all.clone()).len(), all.len());
    w.click("Sad");
    w.wait().await;
    w.save("am-moods-sad");
    let sad: Vec<String> = w.desk().in_mood(&l.tracks, all.clone()).into_iter().map(|i| l.tracks[i].uri.clone()).collect();
    assert!(!sad.is_empty() && sad.len() < all.len());
    let at = play(&w).center();
    w.press(at);
    w.wait().await;
    let now = w.desk().audio.clone();
    assert!(now.now_playing.as_ref().is_some_and(|t| sad.contains(&t.uri)) && now.upcoming.iter().take(sad.len() - 1).all(|u| sad.contains(&u.track.uri)), "a song without the mood plays");
    // Pressed again it shows all of them, and so does the next visit.
    w.click("Sad");
    w.wait().await;
    assert_eq!(w.desk().in_mood(&l.tracks, all.clone()).len(), all.len());
    w.click("Rap");
    w.go(Route::home()).await;
    w.go(Route::item(LIKED)).await;
    assert_eq!(w.desk().in_mood(&l.tracks, all.clone()).len(), all.len());
    // The others are behind the button at the end.
    assert!(w.find("Scroll left").is_none());
    for _ in 0..4 {
        if w.find("Scroll right").is_some() {
            w.click("Scroll right");
            w.wait().await;
        }
    }
    w.save("am-moods-end");
    assert!(w.find("Electronic").is_some() && w.find("Scroll right").is_none() && w.find("Scroll left").is_some());
    w.desk().extra.appearance = Appearance::Light;
    w.go(apple::Place::Songs.route()).await;
    w.wait().await;
    w.save("am-moods-songs-light");
    assert!(w.find("Sad").is_some());
}
/// In Liquid Glass the moods stand apart from the order above them, and the songs change with a transition.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn glass_moods() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::item(LIKED)).await;
    w.wait().await;
    w.save("95-moods");
    let (sort, sad) = (w.node("Recently added").expect("the order").rect, w.node("Sad").expect("a mood").rect);
    assert!((10. ..18.).contains(&(sad.top() - sort.bottom())), "{sort:?} {sad:?}");
    let first = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.label == "Song options").map(|n| n.rect.top()).fold(f32::MAX, f32::min);
    let rows = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.label == "Song options").count();
    let rest = first(&w);
    assert!(rest > sad.bottom() + 16.);
    // The songs of before leave first, and the next ones come up from below.
    w.click("Sad");
    assert!(w.desk().v.list_old.is_some());
    w.strip("95-moods-turn", rect(sad.left() - 70., sad.top() - 10., 300., 260.), 10, 2);
    w.wait().await;
    w.save("95-moods-sad");
    assert!(w.desk().v.list_old.is_none() && (first(&w) - rest).abs() < 0.1 && rows(&w) > 0);
    w.click("Sad");
    w.wait().await;
    // Another visit begins without one.
    w.go(Route::home()).await;
    w.go(Route::item(LIKED)).await;
    assert!(w.desk().v.list_old.is_none());
    // The last ones do not lie under the button at the end.
    for (label, name) in [("Scroll right", "right"), ("Scroll left", "left")] {
        w.click(label);
        w.strip(&format!("95-moods-to-{name}"), rect(sad.left() - 70., sad.top() - 10., 500., 52.), 10, 3);
        w.wait().await;
        w.save(&format!("95-moods-scrolled-{name}"));
        assert!(w.find(label).is_none(), "{label}: it is at the end");
    }
    let combo = w.node("Recently added").expect("the order").rect.center();
    w.press(combo);
    w.wait().await;
    w.save("95-moods-order");
    w.click("Title");
    w.wait().await;
    w.save("95-moods-by-title");
    assert!(w.desk().v.list_old.is_none());
    // Without motion it is there at once.
    w.desk().extra.reduce = true;
    w.click("Sad");
    w.frames(2);
    assert!(w.desk().v.list_old.is_none());
    w.desk().extra.reduce = false;
}
/// The cover of a page opens large over a dark window, leans to the pointer and goes away again.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_cover_view() {
    let mut w = Walk::new((1200, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    for (n, look) in [Appearance::Dark, Appearance::Light].into_iter().enumerate() {
        w.desk().extra.appearance = look;
        for (tag, route) in [("album", Route::item("spotify:album:water")), ("list", list("m_road"))] {
            w.go(route).await;
            w.click("Open cover");
            w.frames(6);
            w.save(&format!("am-cover-{tag}-{n}-opens"));
            w.wait().await;
            assert!(w.desk().v.cover_view.is_some());
            w.save(&format!("am-cover-{tag}-{n}"));
            // The upper left and the lower right corner.
            for (corner, at) in [("left", vec2(340., 180.)), ("right", vec2(860., 690.))] {
                w.at(at);
                w.wait().await;
                w.save(&format!("am-cover-{tag}-{n}-{corner}"));
            }
            // A press on the cover itself leaves it there.
            w.press(vec2(600., 430.));
            w.wait().await;
            assert!(w.desk().v.cover_view.is_some());
            match tag {
                "album" => w.click("Close"),
                _ if n == 0 => w.tap(Key::Escape),
                _ => w.press(vec2(60., 500.)),
            }
            w.wait().await;
            assert!(w.desk().v.cover_view.is_none(), "{tag}");
        }
    }
}
/// The plays in the discography go below the titles when the sheet opens, and do not jump there.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_plays_below() {
    for wide in [1000, 1100, 1200, 1300] {
        let mut w = Walk::new((wide, 939)).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.go(Route::Records("spotify:artist:juno".into())).await;
        w.save(&format!("am-plays-{wide}-shut"));
        for tag in ["opens", "shuts"] {
            w.desk().flip(Pane::Queue);
            for n in 0..30 {
                w.frames(1);
                if n % 3 == 2 {
                    w.save(&format!("am-plays-{wide}-{tag}-{n:02}"))
                }
            }
            w.wait().await;
            w.save(&format!("am-plays-{wide}-{tag}-end"))
        }
    }
}
/// A window that lets the desktop show below the sidebar is drawn in other formats than those of the
/// other checks here. On the usual color behind it both look the same.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_see_through() {
    const SIZE: (u32, u32) = (1496, 939);
    let mut seen = Vec::new();
    for clear in [false, true] {
        let host = if clear { Headless::new_see_through(SIZE.0, SIZE.1, 1.) } else { Headless::new(SIZE.0, SIZE.1, 1.) };
        let mut w = Walk::hosted(SIZE, host.expect("a GPU")).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        for (name, look, route) in [
            ("home", Appearance::Dark, Route::home()),
            ("home-light", Appearance::Light, Route::home()),
            ("artist", Appearance::Dark, Route::item("spotify:artist:juno")),
            ("album", Appearance::Light, Route::item("spotify:album:arcade")),
        ] {
            w.desk().extra.appearance = look;
            w.go(route).await;
            let behind = w.host.ctx.clear_color;
            let mut pixels = w.host.pixels();
            let mut open = 0;
            for p in pixels.chunks_exact_mut(4) {
                let left = 1. - p[3] as f32 / 255.;
                open += (left > 0.05) as usize;
                for (v, c) in p.iter_mut().zip([behind.r, behind.g, behind.b, 1.]) {
                    *v = (*v as f32 + left * c * 255.).round().min(255.) as u8
                }
            }
            assert_eq!(open > 0, clear, "{name}: the desktop shows in {open} pixels");
            image::RgbaImage::from_raw(SIZE.0, SIZE.1, pixels.clone()).unwrap().save(w.out.join(format!("am-clear-{name}-{clear}.png"))).unwrap();
            seen.push((name, pixels))
        }
    }
    let (opaque, clear) = seen.split_at(seen.len() / 2);
    for ((name, a), (_, b)) in opaque.iter().zip(clear) {
        let off = a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 6)).count();
        assert!(off < a.len() / 4 / 500, "{name}: {off} pixels are not the same")
    }
}
/// The records of an artist stay while many other pages arrive, and one that could not be loaded can be
/// asked for again.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_records_stay() {
    let mut w = Walk::new((1496, 560)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(apple::Place::Artists.route()).await;
    let face = w.host.ctx.access_nodes().iter().find(|n| n.label == "Juno Vale" && n.rect.left() > 500.).expect("an artist in the grid").rect.center();
    w.press(face);
    w.wait().await;
    w.at(vec2(1000., 300.));
    w.events(&[E::Scroll(vec2(0., -500.))]);
    w.wait().await;
    let artist = Route::item("spotify:artist:juno");
    let page = w.desk().pages[&artist].clone();
    for n in 0..60 {
        w.desk().pages.insert(Route::Cards(n.to_string()), page.clone());
    }
    w.desk().reload(Route::item("spotify:album:water"));
    w.wait().await;
    assert!(w.desk().pages.len() < 48, "the others are gone");
    assert!(w.desk().pages.contains_key(&artist) && w.find("Late Checkout").is_some(), "the artist went with them");
    w.save("am-stay-records");
    let record = Route::item("spotify:album:towers");
    w.desk().pages.remove(&record);
    w.desk().errors.insert(record.clone(), "Couldn’t load this item. Check your connection and try again.");
    w.wait().await;
    assert!(w.find("Late Checkout").is_none());
    w.save("am-stay-failed");
    w.click("Try again");
    w.wait().await;
    assert!(w.find("Late Checkout").is_some() && w.desk().errors.is_empty(), "the record came");
    // A list that did not come whole says so at its end.
    let shelf = Route::Section("spotify:section:whole".into());
    w.go(shelf.clone()).await;
    if let Page::Cards(c) = Arc::make_mut(w.desk().pages.get_mut(&shelf).unwrap()) {
        c.cut = true
    }
    w.at(vec2(1000., 300.));
    w.events(&[E::Scroll(vec2(0., -3000.))]);
    w.wait().await;
    w.save("am-stay-cut");
    w.click("Try again");
    w.wait().await;
    assert!(!w.desk().pages[&shelf].is_cut() && w.find("Try again").is_none(), "all of it came");
}
/// The page with all records of an artist gets narrower just as they do next to the column of the artists.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_records_narrow() {
    // The first record: its cover, its title, and the title and the menu of its first song, from the left
    // end of the records.
    let seen = |w: &Walk, from: f32| {
        let nodes = w.host.ctx.access_nodes();
        let find = |label: &str, ok: &dyn Fn(Rect) -> bool| nodes.iter().find(|n| n.label == label && n.rect.left() > from && ok(n.rect)).map(|n| n.rect).unwrap_or_else(|| panic!("no {label}"));
        let cover = find("Glass Arcade", &|r| r.height() > 90.);
        let title = find("Glass Arcade", &|r| r.height() < 30.);
        let song = find("Coin Slot", &|r| r.height() == 46.);
        let dots = find("Song options", &|r| song.contains(r.center()));
        [cover.left() - from, cover.width(), title.left() - from, title.top() - cover.top(), song.left() - from, song.top() - cover.top(), song.width(), dots.left() - from]
    };
    // The page of artists has a column of 300 and a line in front of them. On the other page both ends
    // keep the same distance to the edge, which is 5 more on the right.
    for wide in [1240., 1440., 1496., 1700.] {
        let mut ways = Vec::new();
        for (tag, window, route) in [("tab", wide, apple::Place::Artists.route()), ("page", wide - 296., Route::Records("spotify:artist:juno".into()))] {
            let mut w = Walk::new((window as u32, 939)).await;
            w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
            w.desk().extra.appearance = Appearance::Dark;
            w.go(route).await;
            let mut from = apple::SIDE + 5.;
            if tag == "tab" {
                let face = w.host.ctx.access_nodes().iter().find(|n| n.label == "Juno Vale" && n.rect.left() > 500.).expect("an artist in the grid").rect.center();
                w.press(face);
                w.wait().await;
                from += 301.
            }
            let mut way = vec![seen(&w, from)];
            w.desk().flip(Pane::Queue);
            for _ in 0..40 {
                w.frames(1);
                way.push(seen(&w, from))
            }
            w.wait().await;
            way.push(seen(&w, from));
            w.save(&format!("am-narrow-{wide}-{tag}"));
            w.desk().flip(Pane::Queue);
            for n in 0..40 {
                w.frames(1);
                if wide == 1240. && [6, 9, 12].contains(&n) {
                    w.save(&format!("am-narrow-{wide}-{tag}-{n}"))
                }
                way.push(seen(&w, from))
            }
            // Neither way has a step, and the songs are never on the cover.
            for (n, p) in way.windows(2).enumerate().filter(|(n, _)| ![40, 41].contains(n)) {
                let most = (p[1][1] - p[0][1]).abs();
                assert!(most < 24., "{wide}, {tag}, step {n}: the cover goes from {} to {}", p[0][1], p[1][1]);
                assert!((p[1][5] - p[0][5]).abs() < 40., "{wide}, {tag}, step {n}: the songs go from {} to {}", p[0][5], p[1][5])
            }
            for p in &way {
                assert!(p[4] >= p[0] + p[1] || p[5] >= p[1], "{wide}, {tag}: a song on the cover, {p:?}")
            }
            ways.push(way)
        }
        for (n, (tab, page)) in ways[0].iter().zip(&ways[1]).enumerate() {
            let off = tab.iter().zip(page).map(|(a, b)| (a - b).abs()).fold(0., f32::max);
            assert!(off <= 1.5, "{wide}, step {n}: {tab:?} on the tab and {page:?} on the page")
        }
        println!("{wide}: {:?} to {:?}", ways[1][0], ways[1][41])
    }
}
/// The sheet on the right is there again after the settings, the big player and the whole screen, and
/// stays closed where it was closed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_sheet_returns() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    for (song, pane) in [(false, Pane::Queue), (true, Pane::Queue), (false, Pane::Lyrics), (false, Pane::None)] {
        w.desk().extra.set_theme_setting("spotify-player", Some(song.into()));
        w.go(list("m_road")).await;
        w.desk().v.pane = pane;
        w.wait().await;
        w.go(Route::Settings).await;
        assert!(w.desk().v.pane == Pane::None, "{song}: it is over the settings");
        w.go(list("m_road")).await;
        assert!(w.desk().v.pane == pane, "{song}: not there after the settings");
        w.desk().full_screen();
        w.wait().await;
        assert!(w.desk().v.expanded && w.desk().v.pane == Pane::None);
        w.tap(Key::Escape);
        w.wait().await;
        w.tap(Key::Escape);
        w.wait().await;
        assert!(!w.desk().v.expanded && w.desk().v.pane == pane, "{song}: not there after the whole screen");
        w.desk().expand_player();
        w.wait().await;
        w.desk().v.pane = Pane::None;
        w.wait().await;
        w.desk().expand_player();
        w.wait().await;
        assert!(w.desk().v.pane == pane, "{song}: not there after the big player");
        assert_eq!(w.desk().extra.side_open, (pane != Pane::None).then_some(pane), "{song}: the next start would not know it");
        // Closed by hand it stays closed.
        w.desk().v.pane = Pane::None;
        w.wait().await;
        w.go(Route::Settings).await;
        w.go(list("m_road")).await;
        assert!(w.desk().v.pane == Pane::None && w.desk().extra.side_open.is_none(), "{song}: it was closed");
    }
}
/// Whether these entries of the menu that is open stand one below the other.
fn menu_order(w: &Walk, name: &str, entries: &[&str]) {
    let nodes = w.host.ctx.access_nodes();
    let at: Vec<_> = entries.iter().map(|n| (*n, nodes.iter().find(|m| m.label == *n && m.rect.height() < 40. && m.rect.width() > 120.).map_or(-1., |m| m.rect.top()))).collect();
    assert!(at[0].1 > 0. && at.windows(2).all(|p| p[0].1 < p[1].1), "{name}: {at:?}");
}
/// What was found stands below each other little by little while the sheet comes.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_search_sheet() {
    for (query, tag) in [("ода", "found"), ("", "empty")] {
        let mut w = Walk::playing((1496, 939)).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.go(Route::Search(query.into())).await;
        w.save(&format!("am-search-{tag}-a"));
        for way in ["b", "c"] {
            w.desk().flip(Pane::Queue);
            w.strip(&format!("am-search-{tag}-{way}"), rect(800., 125., 420., 105.), 48, 2);
            w.wait().await;
            w.save(&format!("am-search-{tag}-{way}-end"));
        }
    }
}
/// The best match and the songs on every width: the card gives way first, then the space, then a column.
/// Next to the sheet they do not change their places while it moves.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_search_widths() {
    for wide in [1496, 1340, 1200, 1100, 1000] {
        let mut w = Walk::playing((wide, 860)).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.go(Route::Search("ода".into())).await;
        w.save(&format!("search-{wide}-a"));
        w.desk().flip(Pane::Queue);
        for n in 0..16 {
            w.frames(1);
            if n % 5 == 0 {
                w.save(&format!("search-{wide}-b{n:02}"))
            }
        }
        w.wait().await;
        w.save(&format!("search-{wide}-c"));
    }
}
/// What a playlist or a podcast says about itself: right above the buttons where one line or two are enough,
/// and below the head otherwise. The rest comes when asked for, and it is short again on the next visit.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_about() {
    for (tag, route) in [("list", list("m_rain")), ("show", Route::item("spotify:show:pod_city"))] {
        let mut w = Walk::playing((1200, 860)).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.go(route.clone()).await;
        let page = w.desk().pages[&route].clone();
        let short = "Slow guitars, soft drums.";
        let two = "Slow guitars, soft drums and nowhere to be, for long evenings when the rain does not stop at all and nobody has to go out any more, not even to the shop.";
        let much = [two; 8].join(" ");
        for (n, words) in [short, two, &much].into_iter().enumerate() {
            let mut page = (*page).clone();
            match &mut page {
                Page::List(l) => l.description = words.into(),
                Page::Show(s, _) => s.show.description = words.into(),
                _ => unreachable!(),
            }
            w.go(Route::home()).await;
            w.desk().pages.insert(route.clone(), Arc::new(page));
            w.go(route.clone()).await;
            w.save(&format!("about-{tag}-{n}-a"));
            assert_eq!(w.host.ctx.access_nodes().iter().filter(|n| n.label == "More options").count(), 1, "the menu is there twice");
            // The one of the page, not that of the player.
            let play = w.top("Play").y;
            if n == 0 {
                assert!(w.find("Show more").is_none());
                continue;
            }
            let was = w.top("Show more").y;
            assert_eq!(was < play, n == 1, "{tag} {n}: {was} and the buttons at {play}");
            w.click("Show more");
            let mut ys = Vec::new();
            for f in 0..30 {
                w.frames(1);
                ys.extend(w.find("Show less").map(|p| p.y));
                if f == 6 {
                    w.save(&format!("about-{tag}-{n}-b"))
                }
            }
            w.wait().await;
            w.save(&format!("about-{tag}-{n}-c"));
            let end = w.find("Show less").expect("the way back").y;
            println!("{tag} {n}: {was} {ys:?} {end}");
            if n == 1 {
                assert!((end - was).abs() < 0.6 && (w.top("Play").y - play).abs() < 0.1, "the last line stays where it is")
            } else {
                assert!(end > was + 12. && ys.windows(2).all(|p| p[1] >= p[0] - 0.01) && ys.iter().any(|y| *y > was + 2. && *y < end - 2.), "it does not slide")
            }
            w.go(Route::home()).await;
            w.go(route.clone()).await;
            assert!(w.find("Show less").is_none() && w.find("Show more").is_some(), "it stays open");
            if n == 1 {
                // Next to the sheet there is less room, and it goes below the head with a motion.
                w.desk().flip(Pane::Queue);
                w.strip(&format!("about-{tag}-goes"), rect(200., 40., 720., 300.), 30, 5);
                w.wait().await;
                w.save(&format!("about-{tag}-sheet"));
                w.desk().flip(Pane::Queue);
                w.wait().await
            }
        }
    }
}
/// Previews: the button in the glass, the window, the next song and the one before, and what played goes on.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_previews() {
    let label = "Scroll through previews of tracks from this album";
    for (size, look) in [((1496, 939), Appearance::Dark), ((1496, 939), Appearance::Light), ((900, 640), Appearance::Dark)] {
        let tag = format!("feed-{}-{look:?}", size.0);
        let mut w = Walk::new(size).await;
        w.play("water", 1, 74_000, false).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = look;
        w.go(Route::item("spotify:album:ferry")).await;
        w.save(&format!("{tag}-a"));
        w.click(label);
        w.wait().await;
        w.at(vec2(4., 4.));
        w.wait().await;
        w.save(&format!("{tag}-b"));
        let clip = |w: &Walk| w.desk_ref().player.snapshot().clip;
        assert!(!w.desk().audio.is_on() && clip(&w).is_some(), "the preview does not play alone");
        assert!(w.find("Previous track").is_none() || size.0 > 0);
        let title = |w: &Walk| w.host.ctx.access_nodes().iter().rev().find(|n| n.rect.left() < size.0 as f32 * 0.4 && n.rect.height() > 18. && fixture::previews(0).0.iter().any(|p| p.track.title == n.label)).map(|n| n.label.clone());
        let songs: Vec<String> = fixture::previews(0).0.into_iter().map(|p| p.track.title).collect();
        assert_eq!(title(&w).as_ref(), Some(&songs[0]));
        // A little pulls at the cover, which goes back to the middle.
        w.at(vec2(size.0 as f32 * 0.5, size.1 as f32 * 0.5));
        for _ in 0..8 {
            w.events(&[E::Scroll(vec2(0., -9.))]);
        }
        w.save(&format!("{tag}-c0"));
        w.wait().await;
        assert_eq!(title(&w).as_ref(), Some(&songs[0]), "a little is enough");
        // The wheel goes one song on, however long the swipe is.
        for n in 0..40 {
            w.events(&[E::Scroll(vec2(0., -44. * 0.9f32.powi(n)))]);
            if n % 4 == 0 {
                w.save(&format!("{tag}-c{}", 1 + n / 4))
            }
        }
        w.wait().await;
        w.save(&format!("{tag}-d"));
        assert_eq!(title(&w).as_ref(), Some(&songs[1]), "one song, not more");
        for _ in 0..4 {
            w.tap(Key::Down);
            w.wait().await;
        }
        assert!(clip(&w).is_some(), "no sound after a few songs");
        w.save(&format!("{tag}-e"));
        w.click("Mute  ·  M");
        w.wait().await;
        assert!(w.find("Unmute  ·  M").is_some());
        // A genre has previews of its own.
        w.tap(Key::Up);
        w.wait().await;
        let genre = w.host.ctx.access_nodes().iter().find(|n| n.label.starts_with('#')).map(|n| n.label.clone()).expect("genres");
        w.click(&genre);
        w.wait().await;
        w.save(&format!("{tag}-h"));
        assert!(title(&w).as_ref() == Some(&songs[0]) && clip(&w).is_some(), "the genre does not begin");
        // The menu of a song lies above the window, and Escape closes only that.
        w.click("More options");
        w.wait().await;
        w.save(&format!("{tag}-f"));
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.desk().v.feed.is_some(), "the window went with its menu");
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.desk().v.feed.is_none() && w.desk().audio.is_on() && clip(&w).is_none(), "what played before does not go on");
        // A paused song stays paused, and an artist leads to their page.
        w.desk().toggle();
        w.wait().await;
        w.click(label);
        w.wait().await;
        w.tap(Key::Escape);
        w.wait().await;
        assert!(!w.desk().audio.is_on() && w.desk().v.feed.is_none());
        w.go(Route::item("spotify:artist:juno")).await;
        w.save(&format!("{tag}-g"));
    }
}
/// The page of the search opens from the sidebar next to the sheet as it stays: its tiles are as wide in
/// the first frame as in the last, so no title folds on its own.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_search_enters() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.desk().flip(Pane::Queue);
    let search = Route::Search(String::new());
    w.go(search.clone()).await;
    let Some(Page::Browse(cards)) = w.desk().pages.get(&search).map(|p| (**p).clone()) else { panic!("no tiles") };
    let title = i18n::label(&cards[0].title).to_owned();
    let wide = |w: &Walk| w.node(&title).map(|n| n.rect.width());
    for from in [Route::Home(String::new()), apple::Place::Albums.route()] {
        w.go(from.clone()).await;
        // The field at the top has the same name.
        let entry = w.host.ctx.access_nodes().iter().find(|n| n.label == "Search" && n.rect.right() < 260.).expect("an entry in the sidebar").rect.center();
        w.press(entry);
        assert_eq!(w.desk().route, search);
        let mut all = vec![wide(&w)];
        for _ in 0..40 {
            w.frames(1);
            all.push(wide(&w))
        }
        w.wait().await;
        let end = wide(&w);
        println!("{from:?}: {all:?}, at the end {end:?}");
        assert!(end.is_some() && all.iter().flatten().all(|x| Some(*x) == end), "a tile changes its width after the page opens")
    }
    w.save("am-search-enters");
    // Without the sheet there are more tiles in a row, and they stay as tall on the way there too.
    let high = |w: &Walk| w.node(&title).map(|n| n.rect.height()).expect("a tile");
    let was = high(&w);
    w.desk().flip(Pane::Queue);
    for _ in 0..40 {
        w.frames(1);
        assert!((high(&w) - was).abs() < 0.5, "{} was {was}", high(&w))
    }
    w.wait().await;
    assert!((high(&w) - was).abs() < 0.5);
    w.save("am-search-enters-shut");
}
/// What a button does after it is pressed: arrows that go forward, hearts and checks that pop. The heart
/// in the player at the bottom only changes.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_sparks() {
    let mut w = Walk::scaled((2992, 1878), 2.).await;
    w.play("water", 1, 74_000, true).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    // A song is only kept when the list it goes to is there.
    w.go(Route::item(LIKED)).await;
    w.go(Route::item("spotify:album:water")).await;
    w.desk().extra.set_theme_setting("spotify-player", Some(true.into()));
    w.desk().flip(Pane::Queue);
    w.wait().await;
    w.save("am-sparks-page");
    let all = |w: &Walk, label: &[&str]| -> Vec<Rect> { w.host.ctx.access_nodes().iter().filter(|n| label.contains(&n.label.as_str())).map(|n| n.rect).collect() };
    let around = |r: Rect, z: f32| Rect::from_center_size(r.center(), vec2(z, z));
    let shuffles = all(&w, &["Shuffle"]);
    println!("shuffle {shuffles:?}");
    for (n, r) in shuffles.into_iter().enumerate() {
        for way in ["a", "b"] {
            w.press(r.center());
            w.at(vec2(700., 20.));
            let moved = w.strip(&format!("am-sparks-shuffle-{n}-{way}"), around(r, 40.), 48, 2);
            assert!(moved > 10, "shuffle {n} {way}: {moved}");
            w.wait().await;
        }
    }
    let likes = ["Add to Liked Songs", "Remove from Liked Songs"];
    // In the list, in the panel, and the one of the whole record.
    let mut hearts = all(&w, &likes);
    hearts.retain(|r| r.left() > 1200. || r.top() > 840. || r.top() < 400.);
    for (n, r) in hearts.into_iter().chain(all(&w, &["Save", "Saved"])).enumerate() {
        println!("like {n} {r:?}");
        let low = r.center().y > 840. && r.left() < 1100.;
        for way in ["a", "b"] {
            w.desk().pending = None;
            w.press(r.center());
            // Nobody answers here, and what was changed would be taken back.
            w.desk().pending = None;
            let moved = w.strip(&format!("am-sparks-like-{n}-{way}"), around(r, 60.), 48, 2);
            println!("  {way} {moved} {:?}", w.host.ctx.access_nodes().iter().find(|n| n.rect == r).map(|n| n.label.clone()));
            if low {
                assert!(moved < 16, "the player at the bottom stays quiet: {moved}")
            }
            w.wait().await;
        }
    }
}
/// The grids move covers without room next to the sheet to the lines below and back again, evenly, and the
/// others fill the page up to it. Whoever scrolled down keeps looking at the same covers.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_grids() {
    use apple::Place;
    // The second window is as wide in points as a zoomed one on a small screen.
    for (size, tag) in [((1496, 939), "wide"), ((1153, 744), "zoomed")] {
        for (page, route) in [("albums", Place::Albums.route()), ("added", Place::Added.route()), ("artists", Place::Artists.route()), ("cards", Route::Cards("cards-lab".into()))] {
            let mut w = Walk::playing(size).await;
            w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
            w.desk().extra.appearance = Appearance::Dark;
            w.go(Route::home()).await;
            let kind = if page == "artists" { LibraryKind::Artist } else { LibraryKind::Album };
            let library = w.desk().pages[&Route::library()].clone();
            let Page::Library(own) = &*library else { panic!("the library") };
            let mut own = own.clone();
            let some: Vec<LibraryItem> = own.items.iter().filter(|i| i.kind == kind).cloned().collect();
            let many: Vec<LibraryItem> = (0..60).map(|n| LibraryItem { uri: format!("{}{n:02}", some[n % some.len()].uri), name: format!("Cover {n:02}"), ..some[n % some.len()].clone() }).collect();
            if page == "cards" {
                let cards = many.iter().map(library::item_card).collect();
                w.desk().pages.insert(route.clone(), Arc::new(Page::Cards(CardPage { title: "Similar artists".into(), cards, ..Default::default() })));
            }
            // The last page has all kinds, and the first cover in view has to be one of these.
            own.items.retain(|i| i.kind != kind && page != "added");
            own.items.extend(many);
            w.desk().pages.insert(Route::library(), Arc::new(Page::Library(own)));
            w.go(route).await;
            let all = |w: &Walk| -> HashMap<String, Rect> { w.host.ctx.access_nodes().iter().filter(|n| n.label.starts_with("Cover ") && n.rect.width() > 120. && n.rect.height() > 120.).map(|n| (n.label.clone(), n.rect)).collect() };
            for deep in [false, true] {
                if deep {
                    w.at(vec2(700., 400.));
                    w.events(&[E::Scroll(vec2(0., -900.))]);
                    w.wait().await;
                }
                let name = format!("am-grid-{page}-{tag}-{}", if deep { "deep" } else { "top" });
                w.save(&format!("{name}-a"));
                let before = all(&w);
                let z = before.values().next().expect("covers").width();
                let top = before.iter().filter(|c| c.1.center().y > 53.).min_by(|a, b| (a.1.top(), a.1.left()).partial_cmp(&(b.1.top(), b.1.left())).unwrap()).map(|c| (c.0.clone(), *c.1)).unwrap();
                for way in ["b", "c"] {
                    w.desk().flip(Pane::Queue);
                    let mut last = all(&w);
                    for n in 0..45 {
                        w.frames(1);
                        let now = all(&w);
                        for (label, r) in &now {
                            assert!((r.width() / z - 1.).abs() < 0.4, "{name} {way}, step {n}: {label} is {} wide, not about {z}", r.width());
                            if let Some(was) = last.get(label) {
                                assert!((r.min - was.min).length() < 160., "{name} {way}, step {n}: {label} jumps from {was:?} to {r:?}");
                            }
                        }
                        let first = now.get(&top.0).unwrap_or_else(|| panic!("{name} {way}, step {n}: {} is gone", top.0));
                        assert!((first.top() - top.1.top()).abs() < 1.5, "{name} {way}, step {n}: the first cover goes from {:?} to {first:?}", top.1);
                        last = now;
                        if n == 5 {
                            w.save(&format!("{name}-{way}-move"));
                        }
                    }
                    w.wait().await;
                    w.save(&format!("{name}-{way}"));
                    if way == "b" {
                        let sheet = w.desk().v.floating[1].left();
                        let end = all(&w).values().map(|r| r.right()).fold(0., f32::max);
                        assert!(end < sheet && end > sheet - 40., "{name}: the covers end at {end}, and the sheet begins at {sheet}");
                    }
                }
                let after = all(&w);
                assert!(before.iter().all(|(n, r)| after.get(n).is_some_and(|a| (a.min - r.min).length() < 1.5)), "{name}: not back in place");
            }
        }
    }
}
/// A page that is left keeps its width until it is gone, also when the next one makes room for the sheet and
/// it does not, or the other way around.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_page_leaves() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.desk().flip(Pane::Queue);
    let pages = [
        ("artists", apple::Place::Artists.route()),
        ("album", Route::item("spotify:album:water")),
        ("albums", apple::Place::Albums.route()),
        ("artist", Route::item("spotify:artist:juno")),
        ("artists", apple::Place::Artists.route()),
        ("songs", apple::Place::Songs.route()),
        ("artists", apple::Place::Artists.route()),
        ("home", Route::home()),
    ];
    for (_, r) in &pages {
        w.go(r.clone()).await;
    }
    // What is on the page: not the sidebar, the buttons at the top, the player and the sheet.
    let all = |w: &Walk| -> HashSet<(String, [i32; 4])> {
        let page = |r: &Rect| r.left() > 200. && r.left() < 1215. && r.top() > 50. && r.bottom() < 860.;
        w.host.ctx.access_nodes().iter().filter(|n| page(&n.rect) && !n.label.is_empty()).map(|n| (n.label.clone(), [n.rect.left(), n.rect.top(), n.rect.width(), n.rect.height()].map(|v| v.round() as i32))).collect()
    };
    for pair in pages.windows(2) {
        let [(from, a), (to, b)] = pair else { unreachable!() };
        w.go(a.clone()).await;
        w.at(vec2(700., 20.));
        w.wait().await;
        let before = all(&w);
        w.app.0.go(b.clone());
        let mut frames = Vec::new();
        for n in 0..40 {
            w.frames(1);
            if n == 2 {
                w.save(&format!("am-leaves-{from}-{to}"));
            }
            frames.push(all(&w));
        }
        w.wait().await;
        let after = all(&w);
        for (n, now) in frames.iter().enumerate() {
            let odd: Vec<_> = now.iter().filter(|x| !before.contains(x) && !after.contains(x)).take(3).collect();
            assert!(odd.is_empty(), "{from} to {to}, frame {n}: neither where it was nor where it goes: {odd:?}");
        }
    }
}
/// What an episode says about itself: with its paragraphs, all of it when asked for, and word for word.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_episode_words() {
    let show = Route::item("spotify:show:pod_city");
    let episode = Route::item("spotify:episode:pod_city0");
    for (size, tag) in [((1496, 939), "wide"), ((900, 640), "small")] {
        let mut w = Walk::new(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.go(show.clone()).await;
        w.save(&format!("words-{tag}-1-show"));
        let menus = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.label == "More options").count();
        assert_eq!(menus(&w), 1, "{tag}: only the one next to sharing");
        w.go(episode.clone()).await;
        w.save(&format!("words-{tag}-2-episode"));
        assert_eq!(menus(&w), 1, "{tag}: only the one next to sharing");
        w.click("Show more");
        w.wait().await;
        w.save(&format!("words-{tag}-3-more"));
        assert!(w.node("Show less").is_some(), "{tag}: not all of it");
        w.click("Transcript");
        w.wait().await;
        w.save(&format!("words-{tag}-4-transcript"));
        let line = w.host.ctx.access_nodes().iter().find(|n| n.label.starts_with("Он никогда")).map(|n| n.rect).expect("a line");
        w.press(line.center());
        w.wait().await;
        // Where it begins is up to the player, see its own tests: there is no sound for this one here.
        assert!(w.desk().audio.now_playing.as_ref().is_some_and(|t| t.uri == episode.uri()), "{tag}: it does not play");
        w.save(&format!("words-{tag}-5-plays"));
        w.at(vec2(size.0 as f32 * 0.6, size.1 as f32 * 0.5));
        w.events(&[E::Scroll(vec2(0., -9000.))]);
        w.wait().await;
        w.save(&format!("words-{tag}-6-far"));
        w.events(&[E::Scroll(vec2(0., 99000.))]);
        w.wait().await;
        w.click("Description");
        w.wait().await;
        w.click("See all episodes");
        w.wait().await;
        assert_eq!(w.desk().route, show, "{tag}");
    }
}
/// The whole screen opens with the player in its place: nothing slides up while the window grows. The
/// window waits for a frame with the player.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_whole_screen_at_once() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.wait().await;
    let place = |w: &Walk| w.node("Close player").map(|n| n.rect.center());
    w.desk().full_screen();
    assert_eq!(w.desk().v.player_rests, 0, "the window would go before the player is there");
    w.frames(1);
    let first = place(&w).expect("the player is there with the first frame");
    assert_eq!(w.desk().v.player_rests, 1);
    w.wait().await;
    assert_eq!(place(&w), Some(first), "it slid");
    // Opened from the card with the lyrics, it closes the same way.
    w.desk().v.fullscreen_once = true;
    w.tap(Key::Escape);
    w.frames(1);
    assert!(!w.desk().v.expanded && place(&w).is_none(), "it slides down");
    // Without the whole screen it still slides.
    w.desk().expand_player();
    w.frames(2);
    assert_ne!(place(&w), Some(first), "it does not slide any more");
}
/// The names of artists in the queue and in what was played lead to their pages, in the sheet and in the
/// big player. The rest of the line still picks it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_queue_artists() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(list("m_road")).await;
    let Page::List(l) = (*w.desk().pages[&list("m_road")]).clone() else { panic!("a playlist") };
    let songs: Vec<_> = l.tracks.iter().filter(|t| t.artists.len() == 1).take(8).cloned().collect();
    w.desk().extra.played = songs.iter().map(recent_item_from_track).collect();
    w.desk().start("Road", "spotify:playlist:m_road", &songs, 0);
    w.wait().await;
    w.desk().player.send(PlayerCommand::SetPaused(true));
    w.wait().await;
    for big in [false, true] {
        for tab in [0, 1] {
            w.go(Route::home()).await;
            w.desk().v.pane = Pane::Queue;
            w.desk().v.expanded = big;
            w.desk().v.queue_tab = tab;
            w.wait().await;
            let who = songs[2].artists[0].clone();
            let left = if big { 700. } else { 1150. };
            let at = w.host.ctx.access_nodes().iter().filter(|n| n.label == who.name && n.rect.left() > left && n.rect.top() > 100.).map(|n| n.rect).next().unwrap_or_else(|| panic!("no link in list {tab}, big {big}"));
            w.save(&format!("queue-artists-{tab}-{big}"));
            w.press(vec2(at.left() + 6., at.center().y));
            w.wait().await;
            assert_eq!(w.desk().route.uri(), who.uri, "list {tab}, big {big}");
            assert!(!w.desk().v.expanded, "the player covers the page");
        }
    }
}
/// Who made a song, in a window as large as that about an artist. Only the artist leads anywhere.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_credits() {
    for (size, look) in [((1496, 939), Appearance::Dark), ((1496, 939), Appearance::Light), ((900, 640), Appearance::Dark)] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = look;
        w.go(if look == Appearance::Light { Route::home() } else { list("m_road") }).await;
        let song = w.desk().audio.now_playing.clone().unwrap();
        w.app.0.open_credits(&mut w.host.ctx, song);
        w.wait().await;
        w.save(&format!("credits-{}-{look:?}", size.0));
        assert!(w.node("Струй Максим Никитович").is_none(), "a composer is no button");
        w.at(vec2(size.0 as f32 * 0.5, size.1 as f32 * 0.5));
        w.events(&[E::Scroll(vec2(0., -3000.))]);
        w.wait().await;
        w.save(&format!("credits-{}-{look:?}-end", size.0));
        assert!(w.node("Report error").is_some());
        w.events(&[E::Scroll(vec2(0., 6000.))]);
        w.wait().await;
        let name = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Vera Lund" && n.rect.top() < size.1 as f32 * 0.4).last().map(|n| n.rect.center()).expect("the artist");
        w.press(name);
        w.wait().await;
        assert!(w.desk().v.credits.is_none() && w.desk().route.uri().starts_with("spotify:artist:"));
    }
}
/// A song that plays from a playlist: its title and its cover in the panel lead to its own record, and only the
/// line above them to the playlist.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_song_leads() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.set_theme_setting("spotify-player", Some(true.into()));
    w.desk().flip(Pane::Queue);
    w.go(list("m_road")).await;
    let page = w.desk().pages[&list("m_road")].clone();
    let (label, uri, tracks) = page.playback().unwrap();
    // Not one that is called like its record.
    let n = tracks.iter().position(|t| t.album.as_ref().is_some_and(|a| a.name != t.title)).unwrap();
    w.desk().start(label, uri, tracks, n);
    w.wait().await;
    let song = w.desk().audio.now_playing.clone().expect("a song");
    let record = song.album.clone().expect("a record");
    let find = |w: &Walk, label: &str, low: f32| w.host.ctx.access_nodes().iter().find(|n| n.label == label && n.rect.left() > 1200. && n.rect.height() >= low).map(|n| n.rect.center()).unwrap_or_else(|| panic!("no {label}"));
    for (name, low, to) in [(song.title.as_str(), 32., Route::item(&record.uri)), (record.name.as_str(), 100., Route::item(&record.uri)), ("Дорога домой", 0., list("m_road"))] {
        w.go(Route::home()).await;
        let at = find(&w, name, low);
        w.press(at);
        w.wait().await;
        w.save("song-leads");
        assert_eq!(w.desk().route, to, "{name} at {at:?}")
    }
}
/// A right click in the sheet with the song: on its title the menu of the song, on an artist that of the
/// artist, whose link and player for a page are one step further.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_side_menus() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.desk().extra.set_theme_setting("spotify-player", Some(true.into()));
    w.desk().flip(Pane::Queue);
    w.wait().await;
    let song = w.desk().audio.now_playing.clone().expect("a song");
    let find = |w: &Walk, label: &str, high: std::ops::Range<f32>| w.host.ctx.access_nodes().iter().filter(|n| n.label == label && n.rect.left() > 1220. && high.contains(&n.rect.height())).map(|n| n.rect.center()).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("no {label}"));
    let title = find(&w, &song.title, 30.0..34.);
    let artist = find(&w, &song.artists[0].name, 10.0..30.);
    let of_song = |w: &Walk| {
        for name in ["Add to playlist", "Add to queue", "Exclude from your taste profile", "Go to track radio", "Go to artist", "Go to album", "View credits", "Share"] {
            assert!(w.node(name).is_some(), "no {name}")
        }
        assert!(w.host.ctx.access_nodes().iter().any(|n| n.label.contains("Liked Songs") && n.rect.height() < 40. && n.rect.left() > 1000.), "it cannot be liked")
    };
    w.right_press(title);
    w.wait().await;
    w.save("side-menu-title");
    of_song(&w);
    w.tap(Key::Escape);
    w.wait().await;
    w.right_press(artist);
    w.wait().await;
    for name in ["Don't play this artist", "Go to artist radio", "Report", "Share"] {
        assert!(w.node(name).is_some(), "no {name}")
    }
    assert!(w.node("Add to queue").is_none());
    // One menu takes the place of the other.
    w.right_press(title);
    w.wait().await;
    of_song(&w);
    w.tap(Key::Escape);
    w.wait().await;
    w.right_press(artist);
    w.wait().await;
    let share = w.host.ctx.access_nodes().iter().rev().find(|n| n.label == "Share").unwrap().rect.center();
    w.at(share);
    w.wait().await;
    w.save("side-menu-artist");
    assert!(w.node("Embed artist").is_some());
    w.click("Copy link to artist");
    w.wait().await;
    assert!(w.desk().v.menu.is_none())
}
/// The menu of the song in the big player: what Spotify has there, and nothing else.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_stage_menu() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.desk().expand_player();
    w.wait().await;
    w.click("More options");
    w.wait().await;
    w.save("stage-menu-1");
    for name in ["Add to playlist", "Add to queue", "Exclude from your taste profile", "Go to track radio", "Go to artist", "Go to album", "View credits", "Share"] {
        assert!(w.node(name).is_some(), "no {name}")
    }
    for name in ["Play next", "Sleep timer", "Download", "Copy link"] {
        assert!(w.node(name).is_none(), "{name} is there")
    }
    w.click("Exclude from your taste profile");
    w.wait().await;
    w.click("More options");
    w.wait().await;
    assert!(w.node("Include in your taste profile").is_some(), "it is not remembered");
    w.click("Share");
    w.wait().await;
    w.save("stage-menu-2-share");
    w.click("Embed track");
    w.wait().await;
    w.click("More options");
    w.wait().await;
    w.click("Go to album");
    w.wait().await;
    assert!(!w.desk().v.expanded && w.desk().route.uri().starts_with("spotify:album:"), "the player covers the album");
}
/// A radio opens its page and does not play by itself. The page of an artist has it on a shelf too.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_radio() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    let radio = Route::item(fixture::RADIO);
    w.go(apple::Place::Radio.route()).await;
    let song = w.desk().audio.now_playing.clone().map(|t| t.uri);
    for way in ["asked for", "known"] {
        w.click("Juno Vale Radio");
        w.wait().await;
        assert_eq!(w.desk().route, radio, "{way}");
        assert!(!w.desk().audio.is_on() && w.desk().audio.now_playing.clone().map(|t| t.uri) == song, "{way}: it plays");
        w.desk().history_back();
        w.wait().await;
    }
    w.go(Route::item("spotify:artist:juno")).await;
    w.at(vec2(700., 500.));
    w.events(&[E::Scroll(vec2(0., -9000.))]);
    w.wait().await;
    w.save("am-radio-artist");
    assert!(w.find("Featuring Juno Vale").is_some() || w.host.ctx.access_nodes().iter().any(|n| n.label == "Past midnight" && n.rect.height() > 150.), "the shelf with playlists");
}
/// The play button of a card on Home says at once that it plays, and never of a stop on the way, also
/// when another song was paused or plays before it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_home_play() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.go(Route::home()).await;
    let Page::Home(home) = (*w.desk().pages[&Route::home()]).clone() else { panic!("Home is there") };
    let uris: Vec<String> = home.sections.iter().flat_map(|s| &s.cards).filter(|c| c.uri.starts_with("spotify:album:") && c.uri != "spotify:album:water").map(|c| c.uri.clone()).collect();
    let mut seen = HashSet::new();
    let mut tried = 0;
    for uri in uris {
        if tried == 3 || !seen.insert(uri.clone()) {
            continue;
        }
        let title = home.sections.iter().flat_map(|s| &s.cards).find(|c| c.uri == uri).unwrap().title.clone();
        let Some(card) = w.host.ctx.access_nodes().iter().find(|n| n.label == title && n.rect.left() > apple::SIDE && n.rect.right() < 1400. && n.rect.top() > 60. && n.rect.height() > 150. && n.rect.bottom() < 840.).map(|n| n.rect) else { continue };
        tried += 1;
        w.at(card.center());
        w.frames(30);
        let face = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| (n.label == "Play" || n.label == "Pause") && card.expand(2.).contains(n.rect.center())).map(|n| (n.rect.center(), n.label.clone()));
        let (at, label) = face(&w).expect("a play button on the card");
        assert_eq!(label, "Play", "{title}");
        w.press(at);
        let start = Instant::now();
        let (mut said, mut frames) = (Vec::new(), 0);
        while start.elapsed().as_millis() < 1500 {
            w.frames(1);
            let label = face(&w).expect("the button stays").1;
            // The player is drawn after the page.
            let below = w.host.ctx.access_nodes().iter().rev().find(|n| (n.label == "Play" || n.label == "Pause") && n.rect.top() > 850.).map(|n| n.label.clone());
            let now = (label, below, w.desk().playing(&uri));
            if said.last() != Some(&now) {
                said.push(now)
            }
            frames += 1;
            if frames == 12 {
                w.save(&format!("am-home-play-{tried}"));
            }
            tokio::time::sleep(Duration::from_millis(8)).await;
        }
        println!("{title}: {said:?}");
        assert_eq!(said, [("Pause".into(), Some("Pause".into()), true)], "{title}");
        assert!(w.desk().audio.is_playing() && w.desk().v.starts.is_none(), "{title}");
        // The next one starts while this one plays, and the last one while it is paused.
        if tried == 2 {
            w.desk().toggle();
            w.wait().await;
        }
    }
    assert_eq!(tried, 3, "albums on Home to press");
}
/// What is pressed leads to the same place as in the client of Spotify: genres, topics, the titles of
/// shelves and the cards of songs.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_leads() {
    /// Where the title of a shelf is. The sidebar and the buttons above may have the same name.
    fn title(w: &Walk, name: &str, high: f32) -> Option<Rect> {
        let all = w.host.ctx.access_nodes().iter().filter(|n| n.label == name && n.rect.left() > apple::SIDE && n.rect.height() == high);
        all.map(|n| n.rect).next()
    }
    async fn open(w: &mut Walk, name: &str) {
        open_at(w, name, 30.).await
    }
    async fn open_at(w: &mut Walk, name: &str, high: f32) {
        for _ in 0..16 {
            if title(w, name, high).is_some_and(|r| r.top() > 60. && r.bottom() < 780.) {
                break;
            }
            w.at(vec2(700., 300.));
            w.events(&[E::Scroll(vec2(0., -300.))]);
            w.wait().await;
        }
        let at = title(w, name, high).unwrap_or_else(|| panic!("no shelf {name:?} that leads anywhere"));
        w.press(at.center());
        w.wait().await;
    }
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    let genre = Route::Genre("spotify:genre:water".into());

    // A tile of the search opens its genre, and that leads on to a whole section and to other genres.
    w.go(Route::Search(String::new())).await;
    w.click("Indie");
    w.wait().await;
    w.save("am-leads-genre");
    assert_eq!(w.desk().route, genre);
    open(&mut w, "New releases").await;
    w.save("am-leads-section");
    assert_eq!(w.desk().route, Route::Genre("spotify:section:new-releases".into()));
    w.desk().history_back();
    w.wait().await;
    assert_eq!(w.desk().route, genre);
    w.at(vec2(700., 300.));
    w.events(&[E::Scroll(vec2(0., -4000.))]);
    w.wait().await;
    w.save("am-leads-genre-end");
    w.click("Jazz");
    w.wait().await;
    assert_eq!(w.desk().route, Route::Genre("spotify:genre:hills".into()));

    // A grid that has more than what is in it, and an author.
    w.go(genre.clone()).await;
    open_at(&mut w, "Browse more", 32.).await;
    assert_eq!(w.desk().route, Route::Genre("spotify:section:browse-more".into()));
    w.go(Route::Author("spotify:author:ashe".into())).await;
    w.save("am-leads-author");
    assert!(w.find("The Lighthouse Inventory").is_some());

    // A topic of a podcast.
    w.go(Route::item("spotify:show:pod_city")).await;
    w.click("Society");
    w.wait().await;
    assert_eq!(w.desk().route, Route::Genre("spotify:genre:Society".into()));

    // The shelves of Home: first the cards that are there, then all of them.
    w.go(Route::home()).await;
    open(&mut w, "Jump back in").await;
    w.save("am-leads-shelf");
    let section = Route::Section("spotify:section:jump-back-in".into());
    assert_eq!(w.desk().route, section);
    let Page::Cards(all) = (*w.desk().pages[&section]).clone() else { panic!("a page of cards") };
    assert!(all.title == "Jump back in" && !all.cards.is_empty(), "the page has the name of the shelf");

    // The shelves of an artist.
    let artist = Route::item("spotify:artist:juno");
    w.go(artist.clone()).await;
    let Page::Artist(mut a) = (*w.desk().pages[&artist]).clone() else { panic!("an artist") };
    let more = a.albums.clone();
    a.albums = (0..20).map(|i| Card { uri: format!("{}{i}", more[i % more.len()].uri), ..more[i % more.len()].clone() }).collect();
    a.appears_on = a.albums.clone();
    let friends = [("vera", "Vera Lund"), ("ferry", "Night Ferry")];
    a.related = (0..20).map(|i| Card { uri: format!("spotify:artist:{}", friends[i % 2].0), title: friends[i % 2].1.into(), kind: EntityKind::Artist, round: true, ..more[0].clone() }).collect();
    w.desk().pages.insert(artist.clone(), Arc::new(Page::Artist(a)));
    w.wait().await;
    open(&mut w, "Albums").await;
    w.save("am-leads-albums");
    assert_eq!(w.desk().route, Route::Records("spotify:artist:juno".into()));
    for (name, shelf) in [("Appears on", ArtistShelf::AppearsOn), ("Similar artists", ArtistShelf::Related)] {
        w.go(artist.clone()).await;
        open(&mut w, name).await;
        assert_eq!(w.desk().route, Route::Shelf("spotify:artist:juno".into(), shelf));
    }
    w.save("am-leads-related");

    // Downloads come first on each visit, and the files of this computer after them.
    w.click("Downloads");
    w.wait().await;
    w.save("am-leads-downloads");
    assert!(w.desk().route == Route::Files && w.desk().v.files_tab == 1);
    w.click("Local files");
    w.wait().await;
    assert!(w.desk().v.files_tab == 0);
    w.go(Route::home()).await;
    w.go(Route::Files).await;
    assert!(w.desk().v.files_tab == 1);

    // The card of a song opens its record and picks it there. Its button plays it.
    let search = Route::Search("second player".into());
    w.go(search.clone()).await;
    let Page::Search(found) = (*w.desk().pages[&search]).clone() else { panic!("a search") };
    let Some(TopResult::Track(song)) = found.top else { panic!("a song is the best match") };
    let card = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.label == song.title && n.rect.left() > apple::SIDE && n.rect.height() > 120.).map(|n| n.rect).expect("the best match");
    let before = w.desk().audio.now_playing.as_ref().map(|t| t.uri.clone());
    let at = card(&w);
    w.press(vec2(at.left() + 30., at.bottom() - 14.));
    w.wait().await;
    w.save("am-leads-song");
    assert_eq!(w.desk().route, Route::item("spotify:album:arcade"));
    assert_eq!(w.desk().audio.now_playing.as_ref().map(|t| t.uri.clone()), before, "nothing else plays");
    let line = w.desk().v.apple.line.clone().expect("a line is picked");
    assert_eq!(line.1, song.uri);
    w.go(search).await;
    let at = card(&w);
    w.at(at.center());
    w.frames(30);
    let play = w.host.ctx.access_nodes().iter().rev().find(|n| n.label == "Play" && at.contains(n.rect.center())).map(|n| n.rect.center()).expect("a play button on the card");
    w.press(play);
    w.wait().await;
    assert_eq!(w.desk().audio.now_playing.as_ref().map(|t| t.uri.clone()), Some(song.uri));
}
/// The name of an album in a list of songs has the menu of the album, and the rest of the line that of the song.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_album_in_a_list() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    let road = list("m_road");
    w.go(road.clone()).await;
    let page = w.desk().pages[&road].clone();
    let Page::List(l) = &*page else { panic!("a playlist") };
    let head = w.find("Album").expect("the column");
    let (al, at) = l.tracks.iter().filter_map(|t| t.album.as_ref()).find_map(|al| {
        let n = w.host.ctx.access_nodes().iter().find(|n| n.label == al.name && n.rect.top() > head.y && (n.rect.left() - head.x).abs() < 60.)?.rect.center();
        Some((al.clone(), n))
    }).expect("the name of an album");
    w.right_press(at);
    w.wait().await;
    w.save("am-list-album-menu");
    assert!(matches!(&w.desk().v.menu, Some(menus::Menu::Record(i)) if i.uri == al.uri));
    let save = if w.desk().saved(&al.uri) { "Remove from library" } else { "Add to library" };
    menu_order(&w, "an album in a list", &[save, "Add to queue", "Go to artist radio", "Add to playlist", "Download", "Share"]);
    let more = w.find("Add to playlist").unwrap();
    w.at(more);
    w.wait().await;
    w.save("am-list-album-playlists");
    assert!(matches!(w.desk().v.submenu, Some(menus::Submenu::Pick(_))));
    for _ in 0..2 {
        w.tap(Key::Escape);
        w.wait().await
    }
    w.right_press(vec2(at.x + 160., at.y));
    w.wait().await;
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Song(..))), "the line has its own")
}
/// The records of an artist with buttons for their kinds, on the page of the artist and on one of their
/// own, and the menus there.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_discography() {
    let route = Route::item("spotify:artist:juno");
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(route.clone()).await;
    w.save("am-disc-artist");
    w.click("More options");
    w.wait().await;
    w.save("am-disc-menu-artist");
    menu_order(&w, "the artist", &["Unfollow", "Don't play this artist", "Go to artist radio", "Report", "Share"]);
    w.tap(Key::Escape);
    w.wait().await;
    w.at(vec2(900., 700.));
    w.events(&[E::Scroll(vec2(0., -420.))]);
    w.wait().await;
    w.save("am-disc-shelf");
    let title = w.find("Discography").expect("the shelf").y;
    assert!(w.find("Popular releases").is_some_and(|p| p.y > title));
    assert!(w.find("Song options").is_some_and(|p| p.y < title), "below the newest record and the top songs");
    let covers = |w: &Walk| {
        let row = w.find("Popular releases").expect("the buttons").y;
        let mut all: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.rect.top() > row && n.rect.top() < row + 60. && n.rect.height() > 150. && n.rect.left() > apple::SIDE).map(|n| (n.rect.left() as i32, n.label.clone())).collect();
        all.sort();
        all.into_iter().map(|c| c.1).collect::<Vec<_>>()
    };
    let popular = covers(&w);
    w.click("Albums");
    w.wait().await;
    w.save("am-disc-albums");
    assert_eq!(covers(&w), ["Glass Arcade", "Violet Towers"]);
    assert_ne!(popular, covers(&w));
    let cover = w.host.ctx.access_nodes().iter().find(|n| n.label == "Violet Towers" && n.rect.height() > 150.).unwrap().rect.center();
    w.right_press(cover);
    w.wait().await;
    w.save("am-disc-menu-album");
    let save = if w.desk().saved("spotify:album:towers") { "Remove from library" } else { "Add to library" };
    menu_order(&w, "a record", &[save, "Add to queue", "Go to artist radio", "Add to playlist", "Download", "Share"]);
    let queued = |w: &mut Walk| w.desk().audio.upcoming.iter().filter(|u| u.track.album.as_ref().is_some_and(|a| a.uri == "spotify:album:towers")).count();
    assert_eq!(queued(&mut w), 0);
    w.click("Add to queue");
    w.wait().await;
    assert_eq!(queued(&mut w), 5, "all songs of the record");
    // The songs below it. Their button leads to the others on a song only.
    let page = w.desk().pages[&route].clone();
    let Page::Artist(p) = &*page else { panic!("an artist") };
    let dots: Vec<Rect> = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Song options" && n.rect.right() < 1490.).map(|n| n.rect).collect();
    assert!(!dots.is_empty(), "the top songs are in view");
    let mut both = [false; 2];
    for (n, t) in p.top_tracks.iter().enumerate() {
        let Some(row) = w.host.ctx.access_nodes().iter().find(|m| m.label == t.title && m.rect.height() == 56.).map(|m| m.rect) else { continue };
        let Some(dot) = dots.iter().find(|d| row.contains(d.center())) else { continue };
        w.press(dot.center());
        w.wait().await;
        let more = t.artists.len() > 1;
        let like = if w.desk().saved(&t.uri) { "Remove from Liked Songs" } else { "Add to Liked Songs" };
        menu_order(&w, &t.title, &["Add to playlist", like, "Add to queue", "Go to track radio", "Go to album", "View credits", "Share"]);
        assert_eq!(w.find("Go to artist").is_some(), more, "{}", t.title);
        if !std::mem::replace(&mut both[more as usize], true) {
            w.save(&format!("am-disc-menu-song-{n}"));
        }
        w.tap(Key::Escape);
        w.wait().await;
    }
    assert!(both[0] || both[1]);
    // The big button does not tell of a stop while the next song loads.
    w.desk().start(&p.name, &p.uri, &p.top_tracks, 0);
    w.wait().await;
    w.events(&[E::Scroll(vec2(0., 3000.))]);
    w.wait().await;
    let face = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.rect.width() == 72. && n.rect.height() == 72.).map(|n| n.label.clone());
    assert_eq!(face(&w).as_deref(), Some("Pause"));
    let mut loads = false;
    for n in 1..4 {
        w.desk().start(&p.name, &p.uri, &p.top_tracks, n);
        for _ in 0..40 {
            w.frames(1);
            loads |= w.desk().audio.audio_loading;
            assert_eq!(face(&w).as_deref(), Some("Pause"), "song {n}");
        }
    }
    assert!(loads, "no song was seen while it loads");
    // All of them with their songs.
    w.click("Discography");
    w.wait().await;
    w.wait().await;
    assert_eq!(w.desk().route, Route::Records("spotify:artist:juno".into()));
    w.save("am-disc-page");
    assert!(w.find("Coin Slot").is_some(), "the songs of a record");
    // The same rows as next to the column of the artists: nothing takes the room of the titles.
    assert!(!w.host.ctx.access_nodes().iter().any(|n| n.label == "Juno Vale" && n.rect.left() > 700.), "no column with the artist");
    let records = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.label == "Glass Arcade" && n.rect.height() > 150.).count();
    assert_eq!(records(&w), 1);
    // Only the menu and the order at the top, and only the menu at each record.
    for gone in ["Play", "Pause", "Shuffle", "Save", "Saved"] {
        assert!(!w.host.ctx.access_nodes().iter().any(|n| n.label == gone && n.rect.width() < 26. && n.rect.left() > 700. && n.rect.top() > 60. && n.rect.bottom() < 860.), "{gone} is still there")
    }
    let titles = |w: &Walk| {
        let mut all: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.rect.height() > 150. && n.rect.left() > apple::SIDE && !n.label.is_empty() && n.rect.width() > 150. && n.rect.height() - n.rect.width() < 60. && n.rect.width() <= n.rect.height()).map(|n| (n.rect.top() as i32, n.rect.left() as i32, n.label.clone())).collect();
        all.sort();
        all.into_iter().map(|c| c.2).collect::<Vec<_>>()
    };
    let newest = titles(&w);
    w.click("Sort");
    w.wait().await;
    w.save("am-disc-sort");
    menu_order(&w, "the order", &["Release date", "Name", "Ascending", "Descending", "List", "Grid"]);
    w.click("Grid");
    w.wait().await;
    let grid = titles(&w);
    assert!(grid.len() > newest.len() && grid[0] == newest[0], "{grid:?}");
    w.click("Sort");
    w.wait().await;
    w.click("Name");
    w.wait().await;
    w.save("am-disc-grid");
    let named = titles(&w);
    assert!(named.windows(2).all(|p| p[0].to_lowercase() <= p[1].to_lowercase()), "{named:?}");
    for pick in ["List", "Release date"] {
        w.click("Sort");
        w.wait().await;
        w.click(pick);
        w.wait().await;
    }
    assert_eq!(titles(&w), newest);
    w.click("Singles & EPs");
    w.wait().await;
    w.save("am-disc-page-singles");
    assert_eq!(records(&w), 0, "only the singles");
    w.click("All");
    w.wait().await;
    w.desk().flip(Pane::Queue);
    w.wait().await;
    w.save("am-disc-page-sheet");
    w.desk().flip(Pane::Queue);
    w.desk().extra.appearance = Appearance::Light;
    w.wait().await;
    w.save("am-disc-page-light");
}
/// The menu that is open has the entries of Spotify in their order, and no others of a song.
fn short_menu(w: &Walk, name: &str) {
    let nodes = w.host.ctx.access_nodes();
    let order = ["Add to playlist", "Add to queue", "Go to track radio", "Go to artist", "Go to album", "View credits", "Share"].map(|n| {
        let y = nodes.iter().find(|m| m.label == n && m.rect.height() < 45. && m.rect.width() > 120.).map(|m| m.rect.top());
        (n, y.unwrap_or(-1.))
    });
    assert!(order[0].1 > 0. && order.windows(2).all(|p| p[0].1 < p[1].1), "{name}: {order:?}");
    assert!(w.find("Sleep timer").is_none(), "{name}: the whole menu");
}
/// The song as Spotify shows it, on the sheet with the queue.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_song_tab() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.host.ctx.theme.scroll_bars = true;
    w.desk().extra.appearance = Appearance::Dark;
    w.play("water", 1, 74_000, true).await;
    w.go(list("m_road")).await;
    w.desk().flip(Pane::Queue);
    w.wait().await;
    assert!(w.find("Show more").is_none() && w.find("Recently played").is_some(), "only when it is asked for");
    w.desk().flip(Pane::Queue);
    w.wait().await;
    // The search of the settings finds what belongs to the theme.
    w.go(Route::Settings).await;
    const SWITCH: &str = "Bring back the Spotify player";
    w.desk().v.settings_query = "Spotify player".into();
    w.wait().await;
    w.save("am-98-setting");
    w.click(SWITCH);
    w.wait().await;
    assert!(w.desk().extra.theme_switch("spotify-player"));
    w.desk().v.settings_query.clear();
    w.go(list("m_road")).await;
    w.click("Queue");
    w.wait().await;
    w.at(vec2(1360., 300.));
    w.wait().await;
    w.save("am-98-song");
    assert!(w.find("Hide Now Playing view").is_none(), "the pointer is further down");
    // One below the other: the lyrics, the two switches, the artist and the credits, and the lists.
    let top = |w: &Walk, name: &str| w.host.ctx.access_nodes().iter().filter(|n| n.label == name && n.rect.left() > 1200.).map(|n| n.rect.top()).fold(f32::MIN, f32::max);
    let order = ["Share", "Show more", "AutoPlay", "About the artist", "Show all", "Recently played"].map(|n| (n, top(&w, n)));
    assert!(order[0].1 > 0. && order.windows(2).all(|p| p[0].1 < p[1].1), "{order:?}");
    assert_eq!(top(&w, "AutoPlay"), top(&w, "Mix"));
    assert!(!w.host.ctx.access_nodes().iter().any(|n| n.label == "Now playing"), "only two lists");
    // The wheel on the card moves the page, and the button makes it 2.5 times as tall.
    let more = w.node("Show more").unwrap().rect;
    let page = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.label == "Long Way Down to Water" && n.rect.left() > 1200. && n.rect.height() > 200.).map(|n| n.rect.top());
    let was = page(&w).unwrap();
    w.at(more.center() - vec2(60., 40.));
    w.events(&[E::Scroll(vec2(0., -120.))]);
    w.wait().await;
    let moved = was - page(&w).unwrap();
    assert!(moved > 60., "the page moved by {moved}");
    // Its lines cannot be pressed until it is tall.
    let lines = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.label.starts_with("I fold it small") && n.rect.left() > 1200.).count();
    assert_eq!(lines(&w), 0, "a line of the small card can be pressed");
    let foot = |w: &Walk, name: &str| w.node(name).unwrap().rect.bottom();
    let before = foot(&w, "Show more");
    w.save("am-98-scrolled");
    w.click("Show more");
    w.wait().await;
    w.save("am-98-more");
    let after = w.host.ctx.access_nodes().iter().find(|n| n.label == "Show less").expect("the button of the tall card").rect.bottom();
    assert!((after - before - 159. * 1.5).abs() < 2., "{before} to {after}");
    assert_eq!(lines(&w), 1, "a line of the tall card can be pressed");
    let sung = w.host.ctx.access_nodes().iter().find(|n| n.label.starts_with("I fold it small") && n.rect.left() > 1200.).unwrap().rect.center().y;
    assert!((after + 13.7 - 397.5 * 0.5 - sung).abs() < 30., "the line that is sung is at {sung}, the card ends at {after}");
    // It is the page that moves there too, and not the lines.
    let was_tall = page(&w).unwrap();
    w.at(vec2(1340., after - 200.));
    for (by, name) in [(80., "up"), (-80., "down")] {
        let from = page(&w).unwrap();
        w.events(&[E::Scroll(vec2(0., by))]);
        w.wait().await;
        let moved = page(&w).unwrap() - from;
        assert!(moved * by > 0. && moved.abs() > 40., "{name}: the page moved by {moved}");
    }
    assert!((page(&w).unwrap() - was_tall).abs() < 1.);
    // The rest of it.
    w.at(vec2(1230., 200.));
    for n in 0..3 {
        w.events(&[E::Scroll(vec2(0., -420.))]);
        w.wait().await;
        w.save(&format!("am-98-rest-{n}"));
    }
    let tab = w.find("Recently played");
    w.click("Recently played");
    w.wait().await;
    assert_eq!((w.desk().v.queue_tab, w.find("Recently played")), (1, tab), "the tabs stay where they are");
    w.save("am-98-played");
    w.click("Queue");
    w.wait().await;
    assert_eq!(w.desk().v.queue_tab, 0);
    w.at(vec2(1230., 200.));
    w.events(&[E::Scroll(vec2(0., 3000.))]);
    w.wait().await;
    assert_eq!(page(&w), Some(was), "the cover is there again");
    // Its menu has the order that Spotify has.
    w.right_press(vec2(1360., was + 120.));
    w.wait().await;
    w.save("am-98-menu");
    short_menu(&w, "the cover");
    w.tap(Key::Escape);
    w.wait().await;
    // So has that of the button above it, and that of a liked song.
    w.press(vec2(1437., 82.));
    w.wait().await;
    w.save("am-98-menu-top");
    short_menu(&w, "the button");
    w.tap(Key::Escape);
    w.wait().await;
    w.go(apple::Place::Songs.route()).await;
    w.right_press(vec2(700., 460.));
    w.wait().await;
    w.save("am-98-menu-liked");
    short_menu(&w, "a liked song");
    w.tap(Key::Escape);
    w.wait().await;
    w.go(list("m_road")).await;
    w.right_press(vec2(700., 460.));
    w.wait().await;
    assert!(w.find("Sleep timer").is_some(), "other lists have the whole menu");
    w.tap(Key::Escape);
    w.wait().await;
    // The title leads to the album of the song, and so does the cover.
    let name = w.host.ctx.access_nodes().iter().find(|n| n.label == "Long Way Down to Water" && n.rect.left() > 1200. && n.rect.height() == 32.).expect("the title").rect.center();
    w.press(name);
    w.wait().await;
    assert_eq!((w.desk().route.clone(), w.desk().v.expanded), (Route::item("spotify:album:water"), false));
    w.go(list("m_road")).await;
    assert_eq!(w.desk().route, list("m_road"));
    w.press(vec2(1360., was + 120.));
    w.wait().await;
    assert_eq!((w.desk().route.clone(), w.desk().v.expanded, w.desk().v.pane == Pane::Queue), (Route::item("spotify:album:water"), false, true));
    w.save("am-98-source");
    // Those in the players lead to the album of the song, whatever it plays from.
    w.go(list("m_road")).await;
    let begun = w.desk().audio.clone();
    let radio = Arc::new(PlayerState { context_uri: "spotify:album:ferry".into(), ..(*begun).clone() });
    let name = w.host.ctx.access_nodes().iter().find(|n| n.label == "Long Way Down to Water" && n.rect.top() > 860. && n.rect.left() < 1200.).expect("the title in the player").rect.center();
    w.desk().audio = radio;
    w.press(name);
    w.wait().await;
    assert_eq!(w.desk().route, Route::item("spotify:album:water"));
    // The lyrics take the whole window, and the sheet is there again after them.
    w.click("Lyrics");
    w.wait().await;
    assert!(w.desk().v.expanded && w.desk().v.stage.mode == 1 && w.desk().v.pane == Pane::None);
    w.save("am-98-lyrics");
    w.click("Close player");
    w.wait().await;
    assert!(!w.desk().v.expanded && w.desk().v.pane == Pane::Queue);
    // Only pages without a cover are light.
    w.desk().extra.appearance = Appearance::Light;
    w.go(Route::home()).await;
    w.at(vec2(1230., 90.));
    w.events(&[E::Scroll(vec2(0., -240.))]);
    w.wait().await;
    w.save("am-98-light");
    // The two buttons on the lyrics open them in the big player, and one of them on the whole screen.
    for (name, full) in [("Full screen", true), ("Expand player", false)] {
        // They are only there while the pointer is on the card.
        let less = w.host.ctx.access_nodes().iter().find(|n| n.label == "Show less").expect("the button of the tall card").rect;
        assert!(w.find("Full screen").is_none(), "{name}: the buttons wait for the pointer");
        w.at(vec2(less.right() - 60., less.top() - 60.));
        w.wait().await;
        w.save("am-98-hover");
        let at = w.host.ctx.access_nodes().iter().filter(|n| n.label == name && n.rect.width() < 40. && n.rect.left() > 1200.).map(|n| n.rect.center()).max_by(|a, b| a.y.total_cmp(&b.y)).expect(name);
        w.press(at);
        w.wait().await;
        assert_eq!((w.desk().v.expanded, w.desk().v.fullscreen, w.desk().v.stage.mode), (true, full, 1), "{name}");
        assert!(w.desk().v.player_rests > 1, "{name}: the window can change now");
        // Esc leads back to the card from both.
        w.tap(Key::Escape);
        w.frames(1);
        assert_eq!(w.desk().v.player_rests > 0, full, "{name}: at once from the whole screen, otherwise it slides");
        w.wait().await;
        w.at(vec2(1230., 90.));
        w.wait().await;
        assert!(!w.desk().v.expanded && !w.desk().v.fullscreen && w.desk().v.pane == Pane::Queue, "{name}: the sheet is back");
    }
}
/// The volume opens in the player under the pointer and closes when that leaves.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_volume() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    for (tag, look) in [("dark", Appearance::Dark), ("light", Appearance::Light)] {
        w.desk().extra.appearance = look;
        w.desk().player.set_volume(0.6);
        w.wait().await;
        assert!(w.find("Queue").is_some());
        let speaker = w.find("Volume").expect("the speaker");
        w.at(speaker);
        w.wait().await;
        assert!(w.find("Queue").is_some() && w.find("Mute  ·  M").is_none(), "the pointer alone does not open it");
        w.press(speaker);
        for n in 0..8 {
            w.frames(2);
            w.save(&format!("am-88-{tag}-{n}"));
        }
        w.wait().await;
        w.save(&format!("am-88-{tag}-open"));
        let line = w.node("Volume").expect("the line of the volume").rect;
        w.press(vec2(line.left() + line.width() * 0.25, line.center().y));
        w.wait().await;
        assert!((w.desk().audio.volume - 0.25).abs() < 0.02, "{}", w.desk().audio.volume);
        w.at(vec2(700., 300.));
        w.frames(20);
        assert!(w.find("Mute  ·  M").is_none() && w.find("Queue").is_some(), "closed again");
        assert!((w.desk().audio.volume - 0.25).abs() < 0.02, "opening it does not mute");
        w.click("Volume");
        w.wait().await;
        w.click("Mute  ·  M");
        w.wait().await;
        assert_eq!(w.desk().audio.volume, 0.);
        w.save(&format!("am-88-{tag}-muted"));
        w.at(vec2(700., 300.));
        w.wait().await;
    }
}
/// The lines of songs: a click picks one, a second one plays it, the heart is in front of the number, and
/// the columns are dragged. The song in the player has a heart too, and leads to where it plays from.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_song_lines() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    let line = |w: &Walk, n: usize| {
        let h = if w.desk_ref().route.uri().starts_with("spotify:album:") { 46. } else { 52. };
        w.host.ctx.access_nodes().iter().filter(|x| x.rect.height() == h && x.rect.width() > 700.).nth(n).expect("a line").rect
    };
    let song = |w: &Walk| w.desk_ref().audio.now_playing.clone().expect("a song").uri;
    for (tag, light) in [("dark", false), ("light", true)] {
        w.desk().extra.appearance = if light { Appearance::Light } else { Appearance::Dark };
        for (page, route) in [("list", list("m_road")), ("album", Route::item("spotify:album:ferry"))] {
            w.go(route.clone()).await;
            let before = song(&w);
            let a = line(&w, 2);
            w.press(a.center() + vec2(-120., 0.));
            w.wait().await;
            w.save(&format!("am-90-{page}-{tag}-picked"));
            assert_eq!(song(&w), before, "{page}: one click plays");
            assert!(w.desk().v.apple.line_is(2), "{page}: the line is not picked");
            w.press(vec2(a.left() + 500., 60.));
            assert!(w.desk().v.apple.line.is_none(), "{page}: a click on nothing leaves the line");
            w.press(a.center() + vec2(-120., 0.));
            w.wait().await;
            assert!(w.desk().v.apple.line_is(2), "{page}: it cannot be picked again");
            w.go(Route::home()).await;
            w.go(route.clone()).await;
            assert!(w.desk().v.apple.line.is_none(), "{page}: another page leaves the line");
            // Not a second click on the same place.
            w.press(a.center() + vec2(-120., 0.));
            w.wait().await;
            w.press(a.center() + vec2(-120., 0.));
            w.press(a.center() + vec2(-120., 0.));
            w.wait().await;
            assert!(w.desk().audio.context_uri == route.uri() && song(&w) != before, "{page}: two clicks do not play");
            w.save(&format!("am-90-{page}-{tag}-plays"));
            // Next to a cover the number only picks the line. In an album it is the button.
            let a = line(&w, 3);
            let before = song(&w);
            w.at(vec2(a.left() + 300., a.center().y));
            w.wait().await;
            w.save(&format!("am-90-{page}-{tag}-over"));
            w.press(vec2(a.left() + 20., a.center().y));
            w.wait().await;
            w.save(&format!("am-90-{page}-{tag}-number"));
            if page == "album" {
                assert_ne!(song(&w), before, "{page}: the button does not play");
            } else {
                assert!(song(&w) == before && w.desk().v.apple.line_is(3), "{page}: the number plays");
                let a = line(&w, 4);
                w.press(vec2(a.left() + 60., a.center().y));
                w.wait().await;
                assert_ne!(song(&w), before, "{page}: the cover does not play");
            }
        }
        // From another page back to the album that plays.
        w.go(Route::home()).await;
        let name = w.desk().audio.now_playing.clone().expect("a song").title;
        let title = w.host.ctx.access_nodes().iter().rev().find(|n| n.label == name && n.rect.top() > 800.).expect("the title in the player").rect.center();
        w.at(title);
        w.wait().await;
        w.save(&format!("am-90-player-{tag}"));
        w.press(title);
        w.wait().await;
        assert_eq!(w.desk().route, Route::item("spotify:album:ferry"));
    }
    // The end of the first column of a list, dragged and put back.
    w.go(list("m_road")).await;
    let a = line(&w, 0);
    let free = a.width() - 237.;
    let edge = vec2(a.left() + 92. + free * 0.6 + 8., a.top() - 16.);
    w.at(edge);
    w.events(&[E::PointerDown]);
    w.events(&[E::PointerMoved(edge + vec2(-60., 0.))]);
    w.events(&[E::PointerMoved(edge + vec2(-120., 0.))]);
    w.events(&[E::PointerUp]);
    w.wait().await;
    w.save("am-90-columns");
    let cut = w.desk().extra.song_columns[0][0];
    assert!((cut - (0.6 - 120. / free)).abs() < 0.01, "{cut}");
    let edge = edge + vec2(-120., 0.);
    tokio::time::sleep(Duration::from_millis(400)).await;
    w.frames(40);
    w.press(edge);
    w.press(edge);
    w.wait().await;
    assert_eq!(w.desk().extra.song_columns[0], [0.; 2]);
    // Where it is known when the songs were added there is a column for that.
    let route = list("m_road");
    let Some(Page::List(mut p)) = w.desk().pages.get(&route).map(|p| (**p).clone()) else { panic!("a playlist") };
    for (n, t) in p.tracks.iter_mut().enumerate() {
        t.added_at = format!("2025-{:02}-11T08:00:00Z", 1 + n % 12)
    }
    w.desk().pages.insert(route, Arc::new(Page::List(p)));
    // One list is downloaded, and an album is on its way.
    if let Some(Page::List(p)) = w.desk().pages.get(&Route::item("spotify:playlist:m_road")).map(|p| (**p).clone()) {
        w.desk().downloads.insert(rustify_core::downloads::OfflinePlaylist::from(&p))
    }
    w.wait().await;
    w.save("am-90-dates");
    w.go(Route::item("spotify:album:mikro")).await;
    let Some(Page::Album(a)) = w.desk().pages.get(&Route::item("spotify:album:mikro")).map(|p| (**p).clone()) else { panic!("an album") };
    let songs = rustify_core::downloads::OfflinePlaylist::from_album(&a).download_uris();
    w.desk().download = Some(offline::ActiveDownload { uri: a.uri, title: a.title, done: 2, total: songs.len(), canceling: false, cancel: Default::default(), songs });
    w.frames(30);
    w.save("am-90-loads");
    w.go(apple::Place::Albums.route()).await;
    w.frames(30);
    w.save("am-90-loads-albums");
    w.desk().download = None;
    w.desk().downloads = Default::default();
    // How often a song was played is a column like the others.
    w.go(Route::item("spotify:album:water")).await;
    let a = line(&w, 0);
    let free = a.width() - 203.;
    let edge = vec2(a.left() + 58. + free * 0.86 + 24., a.top() - 16.);
    w.at(edge);
    w.events(&[E::PointerDown]);
    w.events(&[E::PointerMoved(edge + vec2(-60., 0.))]);
    w.events(&[E::PointerMoved(edge + vec2(-120., 0.))]);
    w.events(&[E::PointerUp]);
    w.wait().await;
    w.save("am-90-plays-moved");
    let cut = w.desk().extra.song_columns[1][1];
    assert!((cut - (0.86 - 120. / free)).abs() < 0.01, "{cut}");
}
/// The buttons next to the field at the top, with their menus, and what the pages show for them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_tools() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    for (tag, light) in [("dark", false), ("light", true)] {
        w.desk().extra.appearance = if light { Appearance::Light } else { Appearance::Dark };
        w.desk().extra.album_order = None;
        // Albums: the menu, the one next to it, and an order.
        w.go(apple::Place::Albums.route()).await;
        w.click("Sort");
        w.wait().await;
        assert!(w.find("All albums").is_some() && w.find("Only favourites").is_none());
        let options = w.find("Sort options").expect("the orders");
        w.at(options);
        w.wait().await;
        w.save(&format!("am-92-albums-{tag}"));
        // "Year" is there twice: also for what decides next.
        w.click("Date added");
        w.wait().await;
        assert_eq!(w.desk().extra.album_order.map(|o| (o.key, o.desc)), Some((LibrarySort::Added, true)));
        w.save(&format!("am-92-by-day-{tag}"));
        w.click("Find in albums");
        w.wait().await;
        w.text("crossing");
        w.wait().await;
        w.save(&format!("am-92-found-{tag}"));
        // A list: only its button has the orders, and they are saved for that list.
        w.go(list("m_road")).await;
        assert!(w.find("Custom order").is_none(), "the old list of orders is gone");
        w.click("Sort");
        w.wait().await;
        let options = w.find("Sort options").expect("the orders");
        w.at(options);
        w.wait().await;
        w.save(&format!("am-93-list-{tag}"));
        w.click("Plays");
        w.wait().await;
        assert_eq!(w.desk().extra.playlist_sort["spotify:playlist:m_road"], PlaylistSortSetting::new(PlaylistSort::Plays));
        w.desk().extra.playlist_sort.clear();
        // An album with two discs, how often its songs were played, and the shelves below them.
        w.go(Route::item("spotify:album:ferry")).await;
        w.at(vec2(700., 600.));
        w.events(&[E::Scroll(vec2(0., 5000.))]);
        w.wait().await;
        w.save(&format!("am-94-discs-{tag}"));
        w.click("Share");
        w.wait().await;
        assert!(w.desk().v.share.is_none());
        let more = w.top("More options");
        w.press(more);
        w.wait().await;
        w.save(&format!("am-94-more-{tag}"));
        assert!(matches!(w.desk().v.menu, Some(menus::Menu::Whole { .. })), "at {more:?}");
        w.tap(Key::Escape);
        w.wait().await;
        w.at(vec2(700., 600.));
        w.events(&[E::Scroll(vec2(0., -900.))]);
        w.wait().await;
        w.save(&format!("am-94-shelves-{tag}"));
        // An artist with a banner, and one without.
        for who in ["vera", "teo"] {
            w.go(Route::item(&format!("spotify:artist:{who}"))).await;
            w.at(vec2(700., 600.));
            w.events(&[E::Scroll(vec2(0., 5000.))]);
            w.wait().await;
            w.save(&format!("am-95-{who}-{tag}"));
            w.click("About the artist");
            w.wait().await;
            w.save(&format!("am-95-{who}-{tag}-about"));
            w.tap(Key::Escape);
            w.wait().await;
            w.at(vec2(700., 600.));
            w.events(&[E::Scroll(vec2(0., -700.))]);
            w.wait().await;
            w.save(&format!("am-95-{who}-{tag}-below"));
        }
        // The field offers something while one types, and searches with Enter.
        w.desk().extra.local_recent = fixture::all_tracks().iter().take(3).map(recent_item_from_track).collect();
        w.go(Route::Search(String::new())).await;
        let field = w.desk().v.search_rect.center();
        w.press(field);
        w.wait().await;
        w.save(&format!("am-97-recent-{tag}"));
        w.text("la");
        w.wait().await;
        assert!(w.desk().v.suggest_open && !w.desk().v.suggestions.items.is_empty());
        assert_eq!(w.desk().route, Route::Search(String::new()), "nothing is searched yet");
        w.tap(Key::Down);
        w.wait().await;
        assert_eq!(w.desk().v.suggest_pick, Some(0));
        w.save(&format!("am-97-offers-{tag}"));
        w.tap(Key::Up);
        w.tap(Key::Enter);
        w.wait().await;
        assert_eq!(w.desk().route, Route::Search("la".into()));
        assert!(!w.desk().v.suggest_open);
        // The cards of Home go left and right.
        w.go(Route::home()).await;
        w.at(vec2(700., 300.));
        w.events(&[E::Scroll(vec2(-300., 0.))]);
        w.wait().await;
        assert!(w.find("Scroll left").is_some() && w.find("Scroll right").is_some(), "there is more on both sides");
        w.save(&format!("am-96-cards-{tag}"));
    }
}
/// The window buttons that Rustify draws on Windows and Linux: nothing lies below them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_window_buttons() {
    chrome::AS_ELSEWHERE.set(true);
    for (size, tag) in [((1496, 939), "wide"), ((760, 540), "small")] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.wait().await;
        let free = |w: &Walk, what: &str| {
            let all = w.host.ctx.access_nodes();
            let place = |name: &str| all.iter().find(|n| n.label == name).unwrap_or_else(|| panic!("no {name}")).rect;
            let corner = Rect { min: place("Minimize window").min, max: place("Close window").max };
            let own = ["Minimize window", "Maximize window", "Close window"];
            // Pages go on below this line. Only what floats there counts.
            for (r, sense, order) in w.host.ctx.widgets_in(corner) {
                let ours = r.left() >= corner.left() - 1. && r.bottom() <= corner.bottom() + 1. && order == Order::Toast;
                let edge = order == Order::Toast && r.width().min(r.height()) <= 7.;
                assert!(ours || edge || sense == Sense::Hover || order <= Order::Content || r.width() >= size.0 as f32, "{tag} {what}: {r:?} lies below the buttons {corner:?}");
            }
            assert_eq!(all.iter().filter(|n| own.contains(&n.label.as_str())).count(), 3);
        };
        for (name, light) in [("dark", false), ("light", true)] {
            w.desk().extra.appearance = if light { Appearance::Light } else { Appearance::Dark };
            for (page, route) in [
                ("albums", apple::Place::Albums.route()),
                ("album", Route::item("spotify:album:ferry")),
                ("artist", Route::item("spotify:artist:juno")),
                ("artists", apple::Place::Artists.route()),
                ("search", Route::Search(String::new())),
                ("settings", Route::Settings),
            ] {
                w.go(route).await;
                free(&w, page);
                w.save(&format!("am-win-{tag}-{name}-{page}"));
            }
            w.go(Route::item("spotify:album:ferry")).await;
            for pane in [Pane::Queue, Pane::Lyrics, Pane::Connect] {
                w.desk().v.pane = pane;
                w.wait().await;
                free(&w, &format!("{pane:?}"));
                w.save(&format!("am-win-{tag}-{name}-{pane:?}"));
            }
            w.desk().v.pane = Pane::None;
            w.wait().await;
        }
        // The editor of a transition, next to the page and over all of it.
        w.desk().extra.appearance = Appearance::Dark;
        w.desk().extra.mixes.remove("spotify:playlist:m_road");
        w.go(list("m_road")).await;
        w.click("Mix");
        w.wait().await;
        let chip = w.top("Transition: Auto");
        w.press(chip);
        w.wait().await;
        w.save(&format!("am-win-{tag}-mix"));
        for full in [false, true] {
            if full {
                w.click("Expand to fullscreen");
                w.wait().await;
                w.save(&format!("am-win-{tag}-mix-full"));
            }
            free(&w, "mix");
            for name in ["Save", "Close"] {
                let r = w.node(name).unwrap_or_else(|| panic!("{tag}: no {name}")).rect;
                assert!(r.top() >= w.find("Close window").unwrap().y * 2. - 1., "{tag}: {name} at {r:?}");
            }
        }
        w.tap(Key::Escape);
        w.tap(Key::Escape);
        w.wait().await;
        w.desk().extra.mixes.remove("spotify:playlist:m_road");
        // The buttons of the page take a press over all of their height.
        let sort = apple::Place::Albums.route();
        w.go(sort).await;
        let p = w.top("Sort");
        w.press(vec2(p.x, 11.));
        w.wait().await;
        assert!(w.desk().v.menu.is_some(), "{tag}: a press on the upper edge of the button is lost");
        w.tap(Key::Escape);
        w.wait().await;
        let close = w.find("Close window").expect("the window buttons");
        w.at(close);
        w.wait().await;
        w.save(&format!("am-win-{tag}-hover"));
        w.desk().v.expanded = true;
        w.wait().await;
        free(&w, "player");
        w.save(&format!("am-win-{tag}-player"));
    }
    chrome::AS_ELSEWHERE.set(false)
}
/// The Spotify version has the window buttons in the line with the search, and nothing lies below them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_window_buttons() {
    chrome::AS_ELSEWHERE.set(true);
    for (size, tag) in [(WIDE, "wide"), ((1440, 844), "usual"), (NORMAL, "normal"), ((1000, 640), "medium"), (SMALL, "small")] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
        w.wait().await;
        let line = |w: &Walk, what: &str| {
            let all = w.host.ctx.access_nodes();
            let place = |name: &str| all.iter().find(|n| n.label == name).unwrap_or_else(|| panic!("{tag} {what}: no {name}")).rect;
            let corner = Rect { min: place("Minimize window").min, max: place("Close window").max };
            assert_eq!(corner.max.x, size.0 as f32);
            for n in all.iter().filter(|n| n.role.clickable() && !n.label.ends_with(" window")) {
                assert!(!n.rect.intersects(&corner), "{tag} {what}: {} at {:?} lies below the buttons {corner:?}", n.label, n.rect);
            }
        };
        line(&w, "home");
        w.save(&format!("sp-win-{tag}"));
        let place = |name: &str| w.host.ctx.access_nodes().iter().find(|n| n.label == name).unwrap_or_else(|| panic!("no {name}")).rect;
        let (home, me) = (place("Home"), place("Profile and settings"));
        assert_eq!(home.center().y, place("Close window").center().y, "{tag}: they are in one row");
        assert!(place("Local files").right() <= me.left(), "{tag}: the pictures end before the listener");
        assert!(home.left() >= 84., "{tag}: the way back has room");
        let files = place("Local files").center();
        w.at(files);
        w.wait().await;
        w.save(&format!("sp-win-{tag}-name"));
        w.at(w.find("Close window").unwrap());
        w.wait().await;
        w.save(&format!("sp-win-{tag}-hover"));
        w.desk().v.pane = Pane::Queue;
        w.desk().v.expanded = true;
        w.wait().await;
        line(&w, "player");
        w.save(&format!("sp-win-{tag}-player"));
    }
    chrome::AS_ELSEWHERE.set(false)
}
/// Pages in the color of their covers are lighter in the light look, and as they were in the dark one.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_page_colors() {
    let mut w = Walk::playing((1200, 760)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    for (page, route) in [
        ("liked", Route::item(LIKED)),
        ("water", Route::item("spotify:album:water")),
        ("oda", Route::item("spotify:album:oda")),
        ("lime", Route::item("spotify:album:lime")),
        ("list", list("m_road")),
        ("show", Route::item("spotify:show:pod_city")),
        ("episode", Route::item("spotify:episode:pod_city0")),
        ("teo", Route::item("spotify:artist:teo")),
        ("juno", Route::item("spotify:artist:juno")),
    ] {
        let mut seen = [0.; 2];
        for (n, look, name) in [(0, Appearance::Dark, "dark"), (1, Appearance::Light, "light")] {
            w.desk().extra.appearance = look;
            w.go(route.clone()).await;
            let c = w.desk().v.apple.tint.unwrap_or_else(|| panic!("{page} has a color"));
            seen[n] = c.r + c.g + c.b;
            w.save(&format!("am-color-{page}-{name}"));
        }
        assert!(seen[1] > seen[0] * 1.15, "{page}: {seen:?}");
    }
}
/// The big player comes up from the lower edge, and covers go on below the sidebar.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_moves() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    for (tag, light) in [("dark", false), ("light", true)] {
        w.desk().extra.appearance = if light { Appearance::Light } else { Appearance::Dark };
        w.go(Route::home()).await;
        w.at(vec2(300., 700.));
        for _ in 0..3 {
            w.events(&[E::Scroll(vec2(0., -80.))]);
        }
        w.wait().await;
        for _ in 0..3 {
            w.events(&[E::Scroll(vec2(-45., 0.))]);
        }
        w.wait().await;
        w.save(&format!("am-91-below-{tag}"));
        // The tall cards go there as a whole, that of an artist without its circle.
        w.go(Route::home()).await;
        w.at(vec2(700., 300.));
        w.events(&[E::Scroll(vec2(0., 5000.))]);
        w.wait().await;
        for n in 0..4 {
            w.events(&[E::Scroll(vec2(-230., 0.))]);
            w.wait().await;
            w.save(&format!("am-91-cards-{tag}-{n}"));
        }
        // A round cover is as soft all around.
        w.go(Route::item("spotify:artist:vera")).await;
        w.at(vec2(700., 500.));
        w.events(&[E::Scroll(vec2(0., -5000.))]);
        w.wait().await;
        let route = Route::item("spotify:artist:vera");
        let Some(Page::Artist(mut p)) = w.desk().pages.get(&route).map(|p| (**p).clone()) else { panic!("an artist") };
        p.related = p.related.iter().cycle().take(24).cloned().collect();
        w.desk().pages.insert(route, Arc::new(Page::Artist(p)));
        w.wait().await;
        w.events(&[E::Scroll(vec2(0., -5000.))]);
        w.wait().await;
        w.save(&format!("am-91-artist-{tag}"));
        let faces = w.find("Similar artists").expect("the last shelf");
        w.at(faces + vec2(300., 100.));
        w.events(&[E::Scroll(vec2(-130., 0.))]);
        w.wait().await;
        w.save(&format!("am-91-faces-{tag}"));
        w.desk().expand_player();
        for n in 0..10 {
            let t = Instant::now();
            w.frames(2);
            eprintln!("FRAME up {tag} {n} {:?}", t.elapsed() / 2);
            w.save(&format!("am-91-up-{tag}-{n}"));
        }
        w.wait().await;
        w.save(&format!("am-91-up-{tag}-end"));
        w.click("Queue");
        w.wait().await;
        w.save(&format!("am-91-queue-{tag}"));
        assert!(w.find("Clear").is_none());
        w.click("Close player");
        for n in 0..6 {
            let t = Instant::now();
            w.frames(2);
            eprintln!("FRAME down {tag} {n} {:?}", t.elapsed() / 2);
            w.save(&format!("am-91-down-{tag}-{n}"));
        }
        w.desk().v.pane = Pane::None;
        w.wait().await;
    }
}
/// The picture of an artist, and what becomes of it while the page is scrolled.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_artist_photo() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Light;
    w.go(Route::item("spotify:artist:juno")).await;
    w.save("am-86-photo-0");
    w.at(vec2(700., 300.));
    for n in 1..=3 {
        w.events(&[E::Scroll(vec2(0., -80.))]);
        w.wait().await;
        w.save(&format!("am-86-photo-{n}"));
    }
    // The energy saver has simpler glass. The names in the sidebar stay on soft ground.
    w.desk().extra.eco = true;
    w.events(&[E::Scroll(vec2(0., 240.))]);
    w.wait().await;
    w.save("am-86-photo-eco");
}
/// The covers of the categories stand with the same margin on all sides.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_browse() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Light;
    w.go(Route::Search(String::new())).await;
    w.save("am-87-browse");
    // Names as long as Spotify has them, one of them a single word.
    let Page::Browse(cards) = (*w.desk().pages[&Route::Search(String::new())]).clone() else { panic!("the tiles are there") };
    let names = ["Summertime Sounds", "Fresh Finds", "Spotify Singles", "Folk & Acoustic", "Kinder & Familie", "Nederlandstalig", "В машине и в дороге", "Vozes femininas do momento", "Entspannungsmusik", "Made For You", "Netflix", "Dance/Electronic", "Реальные криминальные истории", "Фолк и акустическая музыка"];
    let many = (0..30).map(|i| rustify_core::catalog::BrowseCard { uri: format!("spotify:genre:{i}"), title: names[i % names.len()].into(), ..cards[i % cards.len()].clone() });
    w.desk().pages.insert(Route::Search(String::new()), Arc::new(Page::Browse(many.collect())));
    let tiles = |w: &Walk| {
        let all: Vec<Rect> = w.host.ctx.access_nodes().iter().filter(|n| names.contains(&n.label.as_str())).map(|n| n.rect).collect();
        let first = all.iter().map(|r| r.top()).fold(f32::MAX, f32::min);
        let line: Vec<Rect> = all.into_iter().filter(|r| r.top() < first + 2.).collect();
        (line.len(), line[0].width(), line[0].height())
    };
    w.frames(3);
    w.save("am-87-browse-long");
    let (n, whole, high) = tiles(&w);
    assert!(n == 5 && (high - 96.).abs() < 0.5, "{n} tiles, {high} high");
    w.desk().v.pane = Pane::Queue;
    for n in 0..40 {
        w.frames(1);
        let (_, now, h) = tiles(&w);
        assert!(now > 175. && (h - 96.).abs() < 0.5, "{now} by {h}, and {whole} by {high} before");
        if n % 6 == 0 {
            w.save(&format!("am-87-browse-way-{n:02}"))
        }
    }
    w.wait().await;
    w.save("am-87-browse-sheet");
    let (n, ..) = tiles(&w);
    assert_eq!(n, 4, "in a row next to the sheet");
    drop(w);
    for size in [(1000, 700), (760, 540)] {
        let mut w = Walk::new(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.go(Route::Search(String::new())).await;
        let many = (0..30).map(|i| rustify_core::catalog::BrowseCard { uri: format!("spotify:genre:{i}"), title: names[i % names.len()].into(), ..cards[i % cards.len()].clone() });
        w.desk().pages.insert(Route::Search(String::new()), Arc::new(Page::Browse(many.collect())));
        w.frames(3);
        w.save(&format!("am-87-browse-{}", size.0));
        w.desk().v.pane = Pane::Queue;
        w.wait().await;
        w.save(&format!("am-87-browse-{}-sheet", size.0));
    }
}
/// "New" opens the shelf with new releases as a page, which is not Home once more.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_new_releases() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Light;
    w.wait().await;
    w.click("New");
    w.wait().await;
    assert_eq!(w.desk().route, apple::Place::New.route());
    assert!(w.find("Top picks for you").is_none());
    w.save("am-83-new");
    // Those of followed artists and the shelf of Home with the same records.
    let twice = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Long Way Down to Water" && n.rect.width() > 100.).count();
    assert!(twice >= 2, "{twice}");
    // The stations of Home are on the page of radio as well.
    let Page::Home(mut home) = (*w.desk().pages[&Route::home()]).clone() else { panic!("Home is there") };
    let cards = home.sections[1].cards.clone();
    home.sections.push(HomeSection { title: "Recommended Stations".into(), uri: "spotify:section:0JQ5DAnM3wGh0gz1MXnu3R".into(), cards, ..Default::default() });
    w.desk().pages.insert(Route::home(), Arc::new(Page::Home(home)));
    w.click("Radio");
    w.wait().await;
    w.save("am-83-radio");
    assert!(w.find("Daily Mix 1").is_some(), "a station of Home");
}
/// The lyrics slide over a page that stays as it is, before the first line is sung and in the middle
/// of the song. The player makes room for them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_lyrics_open() {
    let mut w = Walk::new((1496, 939)).await;
    w.host.ctx.theme.scroll_bars = true;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.play("water", 1, 0, true).await;
    let cards = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.rect.height() > 200. && n.rect.left() > 200. && n.rect.right() < 1100.).map(|n| (n.label.clone(), n.rect)).collect::<Vec<_>>();
    for (ms, tag) in [(0, "start"), (74_000, "middle")] {
        w.desk().player.seek_ms(ms);
        w.wait().await;
        let before = cards(&w);
        assert!(!before.is_empty(), "covers to compare");
        w.click("Lyrics");
        for n in 0..24 {
            tokio::time::sleep(Duration::from_millis(8)).await;
            w.frames(2);
            assert_eq!(cards(&w), before, "the page moves in step {n}");
            w.save(&format!("am-81-{tag}-{n:02}"));
        }
        w.wait().await;
        w.save(&format!("am-81-{tag}-end"));
        let [bar, sheet, ..] = w.desk().v.floating;
        assert!(sheet.is_positive() && bar.right() < sheet.left(), "{bar:?} is below {sheet:?}");
        w.click("Lyrics");
        w.wait().await;
    }
    for (tag, light, route) in [("artist", false, Route::item("spotify:artist:juno")), ("light", true, Route::home()), ("light-list", true, list("m_road"))] {
        w.desk().extra.appearance = if light { Appearance::Light } else { Appearance::Dark };
        w.go(route).await;
        w.click("Lyrics");
        w.wait().await;
        w.save(&format!("am-81-{tag}"));
        w.click("Lyrics");
        w.wait().await;
    }
    // The page of an artist, step by step, alone and next to the sheet.
    w.desk().extra.appearance = Appearance::Dark;
    w.go(Route::home()).await;
    w.go(Route::item("spotify:artist:juno")).await;
    for (tag, wide) in [("alone", 1296.), ("sheet", 1020.)] {
        if wide < 1296. {
            w.at(vec2(700., 500.));
            w.events(&[E::Scroll(vec2(0., 5000.))]);
            w.wait().await;
            w.click("Lyrics");
            w.wait().await;
        }
        let play = w.host.ctx.access_nodes().iter().find(|n| (n.label == "Play" || n.label == "Pause") && n.rect.width() == 72.).expect("the button on the picture").rect.center();
        assert!((play - vec2(200. + wide * 0.5, wide * 0.3446 + 168.5)).length() < 1.5, "{tag}: {play:?}");
        for y in (0..=400).step_by(20) {
            w.save(&format!("am-92-{tag}-{y:03}"));
            w.at(vec2(700., 500.));
            w.events(&[E::Scroll(vec2(0., -20.))]);
            w.wait().await;
        }
    }
    w.click("Lyrics");
    w.wait().await;
    // The lyrics go down to the edge, and at their end nothing can be scrolled further than a rest of the panel.
    w.desk().extra.appearance = Appearance::Dark;
    w.desk().player.seek_ms(60_000);
    w.click("Lyrics");
    w.wait().await;
    w.save("am-81-long");
    let sheet = w.desk().v.floating[1];
    w.at(sheet.center());
    w.events(&[E::Scroll(vec2(0., -9000.))]);
    w.frames(4);
    w.save("am-81-pulled");
    w.host.settle(&mut w.app, 2.);
    w.save("am-81-bottom");
    let lines: Vec<Rect> = w.host.ctx.access_nodes().iter().filter(|n| n.rect.left() >= sheet.left() && n.rect.width() > 200. && n.rect.height() < 160. && n.label != "Seek").map(|n| n.rect).collect();
    let last = lines.iter().map(|r| r.bottom()).fold(0., f32::max);
    let part = (last - sheet.top()) / sheet.height();
    assert!((0.62..0.74).contains(&part), "the last line ends at {part} of {sheet:?}: {lines:?}");
    w.click("Lyrics");
    w.wait().await;
    // A song without lyrics says so.
    let song = w.desk().audio.now_playing.clone().expect("a song").uri;
    w.desk().pages.remove(&Route::Lyrics(song.clone()));
    w.desk().errors.insert(Route::Lyrics(song.clone()), "none");
    for (tag, look) in [("light", Appearance::Light), ("dark", Appearance::Dark)] {
        w.desk().extra.appearance = look;
        w.desk().v.pane = Pane::Lyrics;
        w.go(Route::home()).await;
        w.save(&format!("am-81-none-{tag}"));
    }
    w.desk().v.pane = Pane::None;
    w.desk().errors.remove(&Route::Lyrics(song));
    w.desk().player.seek_ms(0);
    w.desk().expand_player();
    w.desk().show_mode(1);
    w.wait().await;
    w.save("am-81-stage-start");
}
/// The words that are sung move as evenly while the sheet or the big player comes as they do later.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_words_while_opening() {
    let mut w = Walk::scaled((2992, 1878), 2.).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.desk().extra.lyric_mode = LyricMode::Fill;
    w.desk().extra.zoom = 1;
    w.play("water", 1, 0, true).await;
    let uri = w.desk().audio.now_playing.as_ref().unwrap().uri.clone();
    w.desk().pages.insert(Route::Lyrics(uri), Arc::new(sung_page()));
    // Each is opened again when the song is at another line than before.
    for (big, ms, words) in [(false, 6_350, "Every lamp"), (false, 21_050, "꽃피는"), (true, 6_350, "Every lamp"), (true, 21_050, "꽃피는")] {
        w.desk().player.seek_ms(ms);
        w.desk().player.send(PlayerCommand::SetPaused(false));
        tokio::time::sleep(Duration::from_millis(80)).await;
        w.frames(1);
        if big {
            w.desk().v.stage.mode = 1;
            w.desk().expand_player()
        } else {
            w.desk().v.pane = Pane::Lyrics
        }
        // Where the line is on what brings it, and how wide it is.
        let mut seen: Vec<[f32; 3]> = Vec::new();
        for _ in 0..50 {
            let at = Instant::now();
            w.frames(1);
            let line = w.host.ctx.access_nodes().iter().rev().find(|n| n.label.starts_with(words)).map(|n| n.rect);
            let from = if big { w.node("Close player").map(|n| n.rect.min) } else { Some(vec2(w.desk_ref().v.apple.sheet, 0.)) };
            if let (Some(line), Some(from)) = (line, from) {
                seen.push([line.left() - from.x, line.top() - from.y, line.width()])
            }
            tokio::time::sleep(Duration::from_micros(16_667).saturating_sub(at.elapsed())).await
        }
        assert!(seen.len() > 30, "{big} {ms}: the line is seen in {} frames", seen.len());
        // The places are only whole pixels.
        let end = seen[seen.len() - 1];
        for now in &seen {
            assert!(now.iter().zip(&end).all(|(a, b)| (a - b).abs() < 0.8), "{big} {ms}: {now:?} is not where it stays: {end:?}")
        }
        assert!(seen.iter().all(|s| (s[2] - end[2]).abs() < 0.01), "{big} {ms}: the lines change their width");
        w.desk().player.send(PlayerCommand::SetPaused(true));
        w.desk().v.pane = Pane::None;
        w.desk().v.expanded = false;
        w.wait().await;
    }
}
/// The page of an artist and that of an album make room for the sheet, evenly and back again, and shelves stay
/// at the card they were scrolled to. In the queue only the cover plays a song.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_sheet_room() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    let route = Route::item("spotify:artist:juno");
    w.go(route.clone()).await;
    let Some(Page::Artist(mut p)) = w.desk().pages.get(&route).map(|p| (**p).clone()) else { panic!("an artist") };
    p.singles = p.singles.iter().cycle().take(16).cloned().collect();
    w.desk().pages.insert(route, Arc::new(Page::Artist(p)));
    w.wait().await;
    w.at(vec2(700., 600.));
    w.events(&[E::Scroll(vec2(0., -420.))]);
    w.wait().await;
    let shelf = w.find("Singles & EPs").expect("a shelf");
    w.at(vec2(700., shelf.y + 100.));
    // Three cards further, where six are in view.
    let pitch = (1226. - 2.) / 6.;
    w.events(&[E::Scroll(vec2(-3. * pitch, 0.))]);
    w.wait().await;
    // The covers of that shelf from the left to the right.
    let covers = |w: &Walk| {
        let top = w.find("Singles & EPs").expect("a shelf").y;
        let mut all: Vec<Rect> = w.host.ctx.access_nodes().iter().map(|n| n.rect).filter(|r| r.width() > 150. && r.width() < 300. && r.height() > r.width() && r.top() > top && r.top() < top + 60. && r.left() > 200.).collect();
        all.sort_by(|a, b| a.left().total_cmp(&b.left()));
        all
    };
    let before = covers(&w);
    assert!((before[0].left() - 235.).abs() < 1.5, "{before:?}");
    w.save("am-97-artist-shut");
    let mut last = before[0].width();
    for (way, grows) in [("open", true), ("shut", false)] {
        w.desk().flip(Pane::Queue);
        for n in 0..30 {
            w.frames(1);
            let now = covers(&w);
            let wide = now[0].width();
            let by = if grows { wide - last } else { last - wide };
            assert!((-0.01..12.).contains(&by), "{way}, step {n}: {last} to {wide}");
            assert!((now[0].left() - 235.).abs() < 1.5, "{way}, step {n}: the first card is at {}", now[0].left());
            last = wide;
            if n % 3 == 0 {
                w.save(&format!("am-97-artist-{way}-{n:02}"))
            }
        }
        w.wait().await;
        w.save(&format!("am-97-artist-{way}-end"));
        last = covers(&w)[0].width();
    }
    assert!((last - before[0].width()).abs() < 0.1, "{last} was {:?}", before[0]);

    // An album, whose times stay in view.
    for (size, tag) in [((1496, 939), "wide"), ((1200, 800), "small")] {
        w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.go(Route::item("spotify:album:ferry")).await;
        let lines = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.rect.height() == 46. && n.rect.width() > 300.).map(|n| n.rect).collect::<Vec<_>>();
        let before = lines(&w)[0];
        let mut last = before.right();
        for (way, sign) in [("open", 1.), ("shut", -1.)] {
            w.desk().flip(Pane::Queue);
            for n in 0..30 {
                w.frames(1);
                let right = lines(&w)[0].right();
                assert!((-0.01..40.).contains(&((last - right) * sign)), "{tag} {way}, step {n}: {last} to {right}");
                last = right;
                if n % 3 == 0 {
                    w.save(&format!("am-97-album-{tag}-{way}-{n:02}"))
                }
            }
            w.wait().await;
            w.save(&format!("am-97-album-{tag}-{way}-end"));
            let sheet = w.desk().v.floating[1];
            assert!(sign < 0. || lines(&w)[0].right() < sheet.left(), "{tag}: the sheet is on the songs");
        }
        assert_eq!(lines(&w)[0], before, "{tag}: as wide as before");
    }

    // The queue.
    w.desk().flip(Pane::Queue);
    w.wait().await;
    let sheet = w.desk().v.floating[1];
    let song = |w: &Walk| w.desk_ref().audio.now_playing.clone().expect("a song").uri;
    // Rows have no name of their own there, so this goes by where they are.
    let at = |n: usize| rect(sheet.left() + 14., 272. + 50. * n as f32, sheet.width() - 28., 48.);
    let (first, second) = (at(0), at(1));
    // The song that plays is above them, and its cover pauses it and lets it go on.
    w.at(vec2(700., 500.));
    w.frames(30);
    w.save("am-97-queue-now");
    for _ in 0..2 {
        let plays = w.desk().audio.is_playing();
        w.press(vec2(sheet.left() + 37., first.top() - 68.));
        w.wait().await;
        assert_ne!(w.desk().audio.is_playing(), plays, "the cover of the song that plays does nothing");
    }
    let before = song(&w);
    w.press(second.center());
    w.wait().await;
    w.save("am-97-queue-picked");
    assert_eq!(song(&w), before, "one click on a line of the queue plays");
    assert!(w.desk().v.apple.line_is(1), "the line is not picked");
    w.at(first.min + vec2(23., 24.));
    w.wait().await;
    w.save("am-97-queue-cover");
    w.press(first.min + vec2(23., 24.));
    w.wait().await;
    let now = song(&w);
    assert_ne!(now, before, "the cover does not play");
    w.press(second.center());
    w.press(second.center());
    w.wait().await;
    assert_ne!(song(&w), now, "two clicks do not play");
    let now = song(&w);
    // What was played, with the same clicks.
    w.click("Recently played");
    w.frames(3);
    w.save("am-97-played-comes");
    w.wait().await;
    w.save("am-97-played");
    assert!(w.desk().extra.played.len() > 1, "nothing was played");
    let line = |n: f32| vec2(sheet.left() + 150., 170. + 50. * n);
    w.press(line(1.));
    w.wait().await;
    w.save("am-97-played-picked");
    assert!(song(&w) == now && w.desk().v.apple.line_is(1), "one click only picks");
    w.press(vec2(sheet.left() + 37., line(1.).y));
    w.wait().await;
    assert_ne!(song(&w), now, "the cover does not play");
    w.click("Queue");
    w.wait().await;
    assert_eq!(w.desk().v.queue_tab, 0);
    w.save("am-97-queue-again");
}
/// The newest record of an artist and the top songs next to it. A swipe ends at the start of a column, up
/// and down moves only the page, and the mouse drags nothing. With room for one column only the record is
/// the first of them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_artist_swipes() {
    let route = Route::item("spotify:artist:juno");
    // The songs from the left to the right, and the start of the page.
    let songs = |w: &Walk| {
        let mut all: Vec<Rect> = w.host.ctx.access_nodes().iter().map(|n| n.rect).filter(|r| r.height() == 56. && r.width() > 200.).collect();
        all.sort_by(|a, b| a.left().total_cmp(&b.left()));
        all
    };
    for (size, tag, beside) in [((1870, 1100), "large", true), ((1496, 939), "wide", true), ((1000, 760), "one", false)] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.go(route.clone()).await;
        let Some(Page::Artist(mut p)) = w.desk().pages.get(&route).map(|p| (**p).clone()) else { panic!("an artist") };
        p.top_tracks = p.top_tracks.iter().cycle().take(20).cloned().collect();
        w.desk().pages.insert(route.clone(), Arc::new(Page::Artist(p)));
        if !beside {
            w.desk().flip(Pane::Queue)
        }
        w.wait().await;
        // They are below the records.
        let newest = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.rect.height() == 160. && n.rect.width() > 200.).map(|n| n.rect.top());
        w.at(vec2(500., 400.));
        for _ in 0..3 {
            let by = newest(&w).map_or(300., |y| y - 450.);
            w.events(&[E::Scroll(vec2(0., -by))]);
            w.wait().await;
        }
        w.save(&format!("am-96-{tag}-0"));
        let first = |w: &Walk| songs(w).first().map(|r| r.left());
        let start = first(&w);
        let spot = if beside { songs(&w)[0].center() + vec2(40., 0.) } else { vec2(500., 520.) };
        let playing = w.desk().audio.now_playing.clone().expect("a song").uri;
        let same = |w: &Walk| match (first(w), start) {
            (Some(a), Some(b)) => (a - b).abs() < 1.,
            (a, b) => a.is_some() == b.is_some(),
        };
        w.at(spot);
        // Up and down with a bit to the side.
        for _ in 0..6 {
            w.events(&[E::Scroll(vec2(-4., -9.))])
        }
        w.wait().await;
        assert!(same(&w), "{tag}: it goes sideways too");
        for _ in 0..6 {
            w.events(&[E::Scroll(vec2(4., 9.))])
        }
        w.wait().await;
        // The mouse.
        w.events(&[E::PointerDown]);
        for n in 1..8 {
            w.at(spot - vec2(20. * n as f32, 0.))
        }
        w.events(&[E::PointerUp]);
        w.wait().await;
        assert!(same(&w), "{tag}: the mouse drags it");
        assert!(w.desk().route == route && w.desk().audio.now_playing.clone().expect("a song").uri == playing, "{tag}: a drag is a click");
        // A swipe that ends somewhere in a column.
        w.at(spot);
        for n in 0..10 {
            w.events(&[E::Scroll(vec2(-16., 1.))]);
            if n % 3 == 0 {
                w.save(&format!("am-96-{tag}-1-swipe-{n}"))
            }
        }
        w.frames(40);
        w.wait().await;
        w.save(&format!("am-96-{tag}-2-settled"));
        let left = if beside { start.expect("songs") } else { 235. };
        let at = |w: &Walk, left: f32| songs(w).iter().any(|r| (r.left() - left).abs() < 1.);
        assert!(at(&w, left), "{tag}: no column at {left}: {:?}", songs(&w));
        // Back to the start, where one can open the record.
        for _ in 0..10 {
            w.events(&[E::Scroll(vec2(18., 1.))])
        }
        w.frames(40);
        w.wait().await;
        w.save(&format!("am-96-{tag}-3-back"));
        assert!(same(&w), "{tag}: not back");
        // The sheet comes and goes, with the songs one column further.
        for _ in 0..10 {
            w.events(&[E::Scroll(vec2(-16., 1.))])
        }
        w.frames(40);
        for way in ["a", "b"] {
            w.desk().flip(Pane::Queue);
            for n in 0..24 {
                w.frames(1);
                if n % 4 == 0 {
                    w.save(&format!("am-96-{tag}-4-{way}-{n:02}"))
                }
            }
            w.wait().await;
            w.save(&format!("am-96-{tag}-5-{way}"));
        }
        // With room for both the first songs were next to the record, so that is where it begins again.
        assert!(at(&w, left) || !beside && same(&w), "{tag}: not in place after the sheet: {:?}", songs(&w));
        // The record is clicked at the start.
        for _ in 0..14 {
            w.events(&[E::Scroll(vec2(30., 0.))])
        }
        w.frames(40);
        w.wait().await;
        w.press(vec2(235. + 200., spot.y));
        w.wait().await;
        assert!(w.desk().route != route, "{tag}: the record does not open");
    }
}
/// The columns of songs leave a narrow list one by one, and their names stay above those that are there.
/// The panels for devices, the audio output and the song that plays.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_narrow_lists() {
    for (page, route) in [("album", Route::item("spotify:album:ferry")), ("list", list("m_road"))] {
        for wide in [1496, 1200, 1100, 1000, 900, 760] {
            let mut w = Walk::playing((wide, 760)).await;
            w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
            w.desk().extra.appearance = Appearance::Dark;
            w.go(route.clone()).await;
            w.save(&format!("am-95-{page}-{wide}"));
            if wide == 1100 {
                w.desk().flip(Pane::Queue);
                for n in 0..20 {
                    w.frames(1);
                    if n % 4 == 0 {
                        w.save(&format!("am-95-{page}-sheet-{n:02}"))
                    }
                }
            }
        }
    }
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(Route::home()).await;
    w.click("Connect");
    assert!(w.desk().v.pane == Pane::Connect, "the button in the player");
    w.wait().await;
    w.save("am-95-pane-devices");
    w.desk().flip(Pane::AudioOutput);
    w.wait().await;
    w.save("am-95-pane-output");
    assert!(w.find("Refresh outputs").is_none());
    w.desk().flip(Pane::Details);
    w.wait().await;
    w.save("am-95-pane-details");
}
/// On every width of the window, with the sheet and without it, each button at the top of a page, of the
/// page itself and of the player is there or in the menu next to it, and none lies on another.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_tools_stay() {
    let pages = [
        ("liked", Route::item(LIKED), "Find in playlist", &["Sort", "Shuffle", "Download", "More options", "Mix"][..]),
        ("list", list("m_road"), "Find in playlist", &["Sort", "Shuffle", "Mix"]),
        ("rain", list("m_rain"), "Find in playlist", &["Sort", "Shuffle", "Mix"]),
        ("album", Route::item("spotify:album:ferry"), "Find in album", &["Shuffle"]),
        ("albums", apple::Place::Albums.route(), "Find in albums", &["Sort"]),
        ("artists", apple::Place::Artists.route(), "Find in artists", &[]),
        ("search", Route::Search("ода".into()), "Search", &[]),
    ];
    for wide in [712, 760, 940, 1072, 1496] {
        let mut w = Walk::playing((wide, 760)).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        for (name, route, field, buttons) in &pages {
            w.go(route.clone()).await;
            for forward in [false, true] {
                if forward {
                    w.go(Route::home()).await;
                    w.desk().history_back();
                    w.wait().await
                }
                for sheet in [false, true] {
                    if sheet {
                        w.desk().flip(Pane::Queue);
                        for n in 0..24 {
                            w.frames(1);
                            if [1072, 940].contains(&wide) && *name == "list" && !forward && n % 3 == 0 {
                                w.save(&format!("tools-{name}-{wide}-move-{n:02}"))
                            }
                        }
                        w.wait().await
                    }
                    let tag = format!("{name}-{wide}{}{}", if sheet { "-sheet" } else { "" }, if forward { "-forward" } else { "" });
                    w.save(&format!("tools-{tag}"));
                    let free = wide as f32 - if sheet { 276. } else { 0. };
                    let line: Vec<(String, Rect)> = w.host.ctx.access_nodes().iter().filter(|n| (n.rect.center().y - 26.).abs() < 4. && n.rect.left() > 200. && n.rect.right() < free && n.rect.height() > 25. && n.rect.width() < 445.).map(|n| (n.label.clone(), n.rect)).collect();
                    let there = |label: &str| line.iter().find(|n| n.0 == label);
                    let f = there(field).unwrap_or_else(|| panic!("{tag}: no {field:?} among {line:?}")).1;
                    println!("{tag}: the field is {} wide", f.width());
                    assert!(*name == "search" || [36., 214.].contains(&f.width().round()), "{tag}: neither the field nor its symbol, {}", f.width());
                    assert!(there("Back").is_some(), "{tag}: no way back, {line:?}");
                    for (i, a) in line.iter().enumerate() {
                        for b in &line[i + 1..] {
                            assert!(a.1.right() <= b.1.left() + 3. || b.1.right() <= a.1.left() + 3., "{tag}: {a:?} is on {b:?}")
                        }
                    }
                    let all = w.host.ctx.access_nodes();
                    for b in *buttons {
                        let seen = all.iter().find(|n| n.label == *b && n.rect.right() <= wide as f32 && n.rect.top() < 400.);
                        assert!(seen.is_some(), "{tag}: no {b:?}")
                    }
                    if sheet {
                        w.desk().flip(Pane::Queue);
                        w.wait().await
                    }
                }
            }
        }
    }
}
/// Above the pages of Apple Music are the way back and forward, Home and the search, in the same place on every
/// page with room for it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_search_is_on_pages() {
    let field = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.label == "Search" && n.rect.left() > 200. && n.rect.top() < 40.).map(|n| n.rect);
    let home = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.label == "Home" && n.rect.left() > 200. && n.rect.top() < 40.).map(|n| n.rect);
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    for (tag, look) in [("dark", Appearance::Dark), ("light", Appearance::Light)] {
        w.desk().extra.appearance = look;
        let mut places = Vec::new();
        for (name, route, there) in [
            ("home", Route::home(), true),
            ("new", apple::Place::New.route(), true),
            ("radio", apple::Place::Radio.route(), true),
            ("artist", Route::item("spotify:artist:juno"), true),
            ("genre", Route::Genre("spotify:genre:hills".into()), true),
            ("profile", Route::Profile, true),
            ("list", list("m_rain"), true),
            ("albums", apple::Place::Albums.route(), true),
            ("search", Route::Search(String::new()), true),
            ("settings", Route::Settings, false),
            ("themes", Route::Themes, false),
        ] {
            w.go(route).await;
            w.at(vec2(600., 500.));
            w.wait().await;
            w.save(&format!("am-99-{tag}-{name}"));
            assert_eq!((field(&w).is_some(), home(&w).is_some()), (there, there), "{name}");
            places.extend(field(&w).zip(home(&w)))
        }
        assert!(places.iter().all(|p| *p == places[0]), "{places:?}");
        w.go(list("m_rain")).await;
        w.press(places[0].1.center());
        w.wait().await;
        assert_eq!(w.desk().route, Route::home());
        w.go(Route::home()).await;
        let at = field(&w).unwrap();
        w.at(at.center());
        w.events(&[E::PointerDown]);
        w.events(&[E::PointerUp]);
        w.wait().await;
        assert!(w.desk().v.search_history_open);
        w.save(&format!("am-99-{tag}-recent"));
        w.text("la");
        w.wait().await;
        assert!(w.desk().v.suggest_open && w.desk().route == Route::home());
        w.save(&format!("am-99-{tag}-offers"));
        w.tap(Key::Enter);
        w.wait().await;
        assert_eq!(w.desk().route, Route::Search("la".into()));
        w.save(&format!("am-99-{tag}-results"));
        // Both halves are there with nothing to go to as well.
        w.click("Back");
        w.wait().await;
        assert!(w.desk().route == Route::home() && w.desk().v.query.is_empty());
        let at = w.find("Forward").expect("the way forward");
        w.at(at);
        w.frames(20);
        w.save(&format!("am-99-{tag}-forward"));
        w.events(&[E::PointerDown]);
        w.frames(8);
        w.save(&format!("am-99-{tag}-forward-held"));
        w.events(&[E::PointerUp]);
        w.wait().await;
        assert_eq!(w.desk().route, Route::Search("la".into()));
        w.tap(Key::Escape);
        w.wait().await;
    }
    // What is found in a playlist is typed into another field, which opens next to this one.
    w.go(list("m_rain")).await;
    w.click("Find in playlist");
    w.wait().await;
    w.text("glass");
    w.wait().await;
    w.save("am-99-find");
    assert!(w.desk().v.apple.find == "glass" && w.desk().v.query.is_empty() && field(&w).is_some());
    // The shortcut takes the field above the page, and where there is none that of the search.
    w.go(Route::home()).await;
    w.key(Key::Char('k'), true, false);
    w.wait().await;
    assert!(w.desk().v.searching && w.desk().route == Route::home());
    w.tap(Key::Escape);
    w.go(Route::Settings).await;
    w.key(Key::Char('k'), true, false);
    w.wait().await;
    assert!(w.desk().v.searching && matches!(w.desk().route, Route::Search(_)));
    // Where there is no room next to the buttons of a page the symbol leads there.
    let mut w = Walk::playing(SMALL).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.go(Route::home()).await;
    w.save("am-99-small");
    assert!(field(&w).unwrap().width() > 200.);
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    w.save("am-99-small-sheet");
    assert!(field(&w).unwrap().width() > 100.);
    w.desk().v.pane = Pane::None;
    w.go(list("m_rain")).await;
    w.save("am-99-small-list");
    let at = field(&w).unwrap();
    assert!(at.width() < 40. && home(&w).is_some());
    w.press(at.center());
    w.wait().await;
    w.save("am-99-small-search");
    assert!(w.desk().v.searching && w.desk().route == Route::Search(String::new()));
    css::set_skin(Skin::Glass);
}
/// The field to find something opens from its symbol and closes again, and what a narrow player has no room for
/// is in its menu.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_tools_open() {
    // Where only its symbol is there, a click opens the field with the keyboard in it, over the buttons next
    // to it. They are back when it is empty again.
    let mut w = Walk::playing((760, 760)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(list("m_road")).await;
    w.desk().flip(Pane::Queue);
    w.wait().await;
    let lines = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.label == "Cabin 412").count();
    assert!(lines(&w) > 0);
    w.click("Find in playlist");
    w.strip("tools-opens", rect(200., 0., 290., 56.), 24, 3);
    w.wait().await;
    w.text("zzz");
    w.wait().await;
    w.save("tools-open");
    assert_eq!(w.desk().v.apple.find, "zzz");
    assert!(w.find("Sort").is_none() && lines(&w) == 0, "the field lies over the others, and finds");
    w.click("Clear text");
    w.wait().await;
    assert!(w.find("Sort").is_none(), "it is still there to type in");
    w.tap(Key::Escape);
    w.wait().await;
    w.save("tools-closed");
    assert!(w.find("Sort").is_some() && w.find("Share").is_some() && w.find("Find in playlist").is_some());
    // With more room the buttons next to it move over.
    let mut w = Walk::playing((1000, 760)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.desk().flip(Pane::Queue);
    w.wait().await;
    w.go(Route::item(LIKED)).await;
    w.save("tools-pushes-a");
    let was = w.top("Sort").x;
    w.click("Find in playlist");
    w.strip("tools-pushes", rect(200., 0., 290., 56.), 24, 3);
    w.wait().await;
    w.save("tools-pushes-b");
    assert!(w.top("Sort").x < was - 60.);
    w.tap(Key::Escape);
    w.wait().await;
    assert!((w.top("Sort").x - was).abs() < 0.6);
    w.desk().flip(Pane::Queue);
    w.wait().await;
    // The menu of the player has what is not in it.
    let mut w = Walk::playing((940, 760)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().flip(Pane::Queue);
    w.wait().await;
    let low = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.label == "Shuffle" && n.rect.top() > 600.).count();
    assert_eq!(low(&w), 0);
    w.click("More controls");
    w.wait().await;
    w.save("tools-controls");
    let was = w.desk().audio.shuffle;
    w.click("Shuffle");
    w.wait().await;
    assert_ne!(w.desk().audio.shuffle, was)
}
/// The button goes from shuffle to Smart Shuffle and off again, and what that brings has a mark.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn smart_shuffle() {
    for (skin, name) in Skin::ALL {
        let mut w = Walk::playing((1340, 844)).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.desk().flip(Pane::Queue);
        w.go(Route::home()).await;
        for (label, now) in [("Shuffle", (true, false)), ("Shuffle", (true, true)), ("Smart Shuffle", (false, false)), ("Shuffle", (true, false)), ("Shuffle", (true, true))] {
            w.click(label);
            w.wait().await;
            assert_eq!((w.desk().audio.shuffle, w.desk().audio.smart_shuffle), now, "{name}");
        }
        // Who does not want it has two steps again.
        w.go(Route::Settings).await;
        w.scroll_to("Auto-advance", 420.).await;
        w.save(&format!("smart-shuffle-setting-{}", name.replace(' ', "-").to_lowercase()));
        // The button of the player has the same name.
        let switch = w.top("Smart Shuffle");
        w.press(switch);
        w.wait().await;
        assert!(w.desk().extra.no_smart_shuffle && w.desk().audio.shuffle && !w.desk().audio.smart_shuffle, "{name}");
        for on in [false, true, false] {
            w.desk().toggle_shuffle_active();
            w.wait().await;
            assert_eq!((w.desk().audio.shuffle, w.desk().audio.smart_shuffle), (on, false), "{name}");
        }
        w.desk().extra.no_smart_shuffle = false;
        for _ in 0..2 {
            w.desk().toggle_shuffle_active();
            w.wait().await;
        }
        w.go(Route::home()).await;
        // There is no network that would bring any.
        let mut audio = (*w.desk().audio).clone();
        let playing = audio.now_playing.iter().map(|t| t.uri.clone());
        audio.suggested = Arc::new(playing.chain(audio.upcoming.iter().skip(1).step_by(4).map(|u| u.track.uri.clone())).collect());
        w.desk().audio = Arc::new(audio);
        w.host.step(&mut Still(&mut w.app), 1. / 60., &[]);
        w.save(&format!("smart-shuffle-{}", name.replace(' ', "-").to_lowercase()));
    }
}
/// All songs play equally loud unless the listener wants them as they were made.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn equally_loud() {
    for (skin, name) in Skin::ALL {
        let mut w = Walk::playing((1340, 844)).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.go(Route::Settings).await;
        w.scroll_to("Normalize volume", 300.).await;
        w.save(&format!("equally-loud-{}", name.replace(' ', "-").to_lowercase()));
        assert_eq!(w.desk().extra.normalized(), Some(VolumeLevel::Normal));
        for (label, now) in [("Quiet", Some(VolumeLevel::Quiet)), ("Loud", Some(VolumeLevel::Loud)), ("Normalize volume", None)] {
            w.click(label);
            w.wait().await;
            assert_eq!(w.desk().extra.normalized(), now, "{name}");
        }
        assert!(w.find("Volume level").is_none() && w.find("Quiet").is_none());
        w.click("Normalize volume");
        w.wait().await;
        assert_eq!(w.desk().extra.normalized(), Some(VolumeLevel::Loud), "it comes back as it was");
    }
}
/// The devices of Connect in the sheet, with this one playing. The button next to the volume opens them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_devices() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(Route::home()).await;
    w.desk().extra.no_connect = false;
    let device = |id: &str, name: &str, on: bool| crate::connect::DeviceView { id: id.into(), name: name.into(), is_active: on, is_self: on, can_play: true, can_be_controlled: true, can_transfer: true, ..Default::default() };
    let devices = vec![device("mac", "This Mac", true), device("tv", "Living room", false), device("phone", "Somebody’s MacBook Pro in the kitchen", false)];
    let cluster = crate::connect::ClusterView { active_device_id: "mac".into(), devices, ..Default::default() };
    w.desk().v.connect = crate::connect::ConnectState { enabled: true, connected: true, cluster: Some(cluster), ..Default::default() };
    w.click("Connect");
    w.wait().await;
    assert!(w.desk().v.pane == Pane::Connect);
    w.save("devices-1");
    // The one below the pointer.
    let at = w.find("Living room").expect("the other device");
    w.at(at);
    w.frames(20);
    w.save("devices-2-hover");
    // It takes over, and goes to the top while the other comes down.
    let cluster = w.desk().v.connect.cluster.as_mut().unwrap();
    cluster.active_device_id = "tv".into();
    for d in &mut cluster.devices {
        d.is_active = d.id == "tv"
    }
    let moved = w.strip("devices-2-switch", rect(1215., 40., 275., 250.), 48, 4);
    assert!(moved > 4, "it goes there: {moved}");
    w.desk().v.outputs = Some([("a", "MacBook speakers"), ("b", "Headphones"), ("c", "A screen with a rather long name on the desk")].map(|(a, b)| (a.to_string(), b.to_string())).to_vec());
    w.desk().extra.output = Some("a".into());
    w.desk().v.pane = Pane::AudioOutput;
    w.wait().await;
    let at = w.find("Headphones").expect("another output");
    w.at(at);
    w.frames(20);
    w.save("devices-3-outputs");
    w.desk().extra.output = Some("b".into());
    let moved = w.strip("devices-3-switch", rect(1215., 40., 275., 320.), 48, 4);
    assert!(moved > 4, "it goes there: {moved}");
}
/// A podcast and an episode: sorted and searched from the top of the page, and played at another speed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_podcast_pages() {
    // The buttons for more episodes stay until those are there, in both orders.
    for (order, first, button) in [(EpisodeSort::Oldest, 0, "Newer"), (EpisodeSort::Newest, 0, "Older"), (EpisodeSort::Newest, 40, "Newer")] {
        let mut w = Walk::new((1496, 939)).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        let show = |at| Route::Item("spotify:show:pod_city".into(), at);
        w.go(show(first)).await;
        w.desk().extra.show_sort.insert("spotify:show:pod_city".into(), order);
        let Page::Show(mut s, tracks) = (*w.desk().pages[&show(first)]).clone() else { panic!("a podcast") };
        s.next_offset = Some(first + 40);
        w.desk().pages.insert(show(first), Arc::new(Page::Show(s, tracks)));
        let next = show(if first == 0 { 40 } else { 0 });
        w.at(vec2(800., 500.));
        w.events(&[E::Scroll(vec2(0., -3000.))]);
        w.wait().await;
        let place = w.find(button).expect(button);
        w.press(place);
        assert_eq!(w.desk().route, next);
        // It takes longer than pages usually do.
        let start = Instant::now();
        while start.elapsed().as_millis() < 900 {
            w.desk().pages.remove(&next);
            w.desk().loading.insert(next.clone(), u64::MAX);
            w.frames(6);
            assert_eq!(w.find(button), Some(place), "{button} went away before the page was there");
            tokio::time::sleep(Duration::from_millis(10)).await
        }
        w.save(&format!("podcast-pages-{first}-{button}-waits"));
        let page = w.desk().pages[&show(first)].clone();
        w.desk().loading.remove(&next);
        w.desk().pages.insert(next, page);
        w.wait().await;
        w.save(&format!("podcast-pages-{first}-{button}-there"));
        assert!(w.desk().v.prev_route.is_none())
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_podcasts() {
    let show = Route::item("spotify:show:pod_city");
    let episode = Route::item("spotify:episode:pod_city0");
    for (size, tag) in [((1496, 939), "wide"), ((900, 640), "small")] {
        let mut w = Walk::new(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.desk().extra.show_sort.clear();
        w.desk().extra.pace = None;
        w.desk().player.send(PlayerCommand::SetPace(1.));
        w.go(show.clone()).await;
        w.save(&format!("podcasts-{tag}-1-show"));
        assert!(w.node("Oldest first").is_none(), "{tag}: the order is on the page");
        w.click("Sort");
        w.wait().await;
        w.save(&format!("podcasts-{tag}-2-sort"));
        w.click("Newest first");
        w.wait().await;
        assert_eq!(w.desk().episode_sort_for(show.uri()), EpisodeSort::Newest);
        if w.node("Find in podcast").is_some() {
            w.click("Find in podcast");
            w.wait().await;
            w.text("метро");
            w.wait().await;
            w.save(&format!("podcasts-{tag}-3-found"));
            assert!(w.node("Кто рисует схемы метро").is_some() && w.node("Река подо льдом").is_none(), "{tag}: not only what was found")
        }
        w.go(episode.clone()).await;
        w.save(&format!("podcasts-{tag}-4-episode"));
        for name in ["Save", "Download", "More options"] {
            assert!(w.node(name).is_some(), "{tag}: no button {name}")
        }
        let Some(Page::Episode(e)) = w.desk().pages.get(&episode).map(|p| (**p).clone()) else { panic!("an episode") };
        w.desk().single(&e.as_track());
        w.wait().await;
        w.desk().player.seek_ms(60_000);
        w.wait().await;
        w.desk().player.send(PlayerCommand::SetPaused(true));
        w.wait().await;
        let at = w.desk().audio.position_ms;
        w.save(&format!("podcasts-{tag}-5-bar"));
        w.click("Forward 15 seconds");
        w.wait().await;
        assert!(w.desk().audio.position_ms.abs_diff(at + 15_000) < 300, "{tag}: {} after {at}", w.desk().audio.position_ms);
        w.click("Back 15 seconds");
        w.wait().await;
        assert!(w.desk().audio.position_ms.abs_diff(at) < 300, "{tag}: {} instead of {at}", w.desk().audio.position_ms);
        if w.node("Playback speed").is_some() {
            w.click("Playback speed");
            w.wait().await;
            w.save(&format!("podcasts-{tag}-6-speeds"));
            w.click("1.5x");
            w.wait().await;
            assert_eq!((w.desk().audio.pace, w.desk().extra.pace), (1.5, Some(1.5)));
            w.save(&format!("podcasts-{tag}-7-faster"))
        }
        w.desk().expand_player();
        w.wait().await;
        w.save(&format!("podcasts-{tag}-8-stage"));
        w.tap(Key::Escape);
        w.wait().await;
        // The podcast under the name of the episode.
        w.go(episode.clone()).await;
        w.click("Город говорит");
        w.wait().await;
        assert_eq!(w.desk().route, show, "{tag}: the podcast does not open")
    }
}
/// An episode says how much of it is left, with a line behind that as soon as it plays, and goes on where it
/// stopped. One that was played to its end begins anew.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_episode_heard() {
    let show = Route::item("spotify:show:pod_city");
    let first = Route::item("spotify:episode:pod_city0");
    for (size, look, tag) in [((1496, 939), Appearance::Dark, "wide"), ((900, 640), Appearance::Light, "small")] {
        let mut w = Walk::new(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = look;
        w.desk().extra.heard.clear();
        w.go(show.clone()).await;
        w.save(&format!("heard-{tag}-1-show"));
        let Page::Show(s, _) = (*w.desk().pages[&show]).clone() else { panic!("a podcast") };
        let episode = |id: &str| s.episodes.iter().find(|e| e.uri.ends_with(id)).cloned().expect("an episode");
        let (new, over, begun) = (episode("pod_city0"), episode("pod_city1"), episode("pod_city3"));
        assert_eq!(w.desk().episode_left(&new), ("25 min".into(), None));
        assert_eq!(w.desk().episode_left(&over), ("Finished".into(), None));
        let (left, part) = w.desk().episode_left(&begun);
        assert_eq!((left.as_str(), part.map(|p| (p * 100.) as u32)), ("13 min left", Some(72)));
        for (e, from) in [(&begun, 1_900_000), (&over, 0), (&new, 0)] {
            w.desk().single(&e.as_track());
            w.desk().player.send(PlayerCommand::SetPaused(true));
            w.wait().await;
            assert_eq!(w.desk().audio.position_ms, from, "{tag}: {}", e.uri);
            assert!(w.desk().episode_left(e).1.is_some(), "{tag}: no line while it plays")
        }
        w.save(&format!("heard-{tag}-2-plays"));
        w.go(first.clone()).await;
        w.save(&format!("heard-{tag}-3-episode"));
    }
}
/// Entries of the sidebar are hidden with the right button, and come back from the plus of their part, which
/// is not there while nothing is hidden.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_side_hides() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(Route::home()).await;
    let spot = |w: &Walk, name: &str| w.host.ctx.access_nodes().iter().find(|n| n.label == name && n.rect.right() < 200. && n.rect.height() == 32.).map(|n| n.rect.center());
    assert!(w.node("Hidden").is_none(), "a plus with nothing hidden");
    // One from the very top, one of the library, a playlist and an artist.
    for (n, name) in ["Radio", "Albums", "All playlists", "Kitchen radio", "Night Ferry"].into_iter().enumerate() {
        let at = spot(&w, name).unwrap_or_else(|| panic!("no entry {name}"));
        w.at(at);
        w.events(&[E::SecondaryDown]);
        w.wait().await;
        w.save(&format!("side-hides-{n}-menu"));
        w.click("Hide");
        w.wait().await;
        assert!(spot(&w, name).is_none(), "{name} is still there");
    }
    w.save("side-hides-5-hidden");
    let saved = serde_json::to_string(&w.desk().extra).expect("settings");
    w.desk().extra = serde_json::from_str(&saved).expect("settings");
    assert_eq!(w.desk().extra.side_hidden.len(), 5);
    // Both of the upper parts are behind the plus of the library.
    let plus = |w: &Walk| {
        let mut all: Vec<Vec2> = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Hidden").map(|n| n.rect.center()).collect();
        all.sort_by(|a, b| a.y.total_cmp(&b.y));
        all
    };
    for name in ["Albums", "Radio"] {
        assert_eq!(plus(&w).len(), 2);
        let at = plus(&w)[0];
        w.press(at);
        w.wait().await;
        w.save(&format!("side-hides-6-plus-{name}"));
        w.click(name);
        w.wait().await;
        assert!(spot(&w, name).is_some(), "{name} did not come back");
    }
    for name in ["Kitchen radio", "All playlists"] {
        w.click("Create playlist or folder");
        w.wait().await;
        w.save("side-hides-7-lists");
        assert!(w.node("New playlist").is_some());
        w.click(name);
        w.wait().await;
        assert!(spot(&w, name).is_some(), "{name} did not come back");
    }
    // Now only the plus of the artists is left.
    assert_eq!(plus(&w).len(), 1);
    w.click("Hidden");
    w.wait().await;
    w.click("Night Ferry");
    w.wait().await;
    assert!(spot(&w, "Night Ferry").is_some() && w.node("Hidden").is_none());
    assert!(w.desk().extra.side_hidden.is_empty() && w.desk().route == Route::home());
}
/// On Home the sheet lies over the shelves. Their last card can be pulled out from below it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_shelves_end() {
    for (size, tag) in [((1496, 939), "wide"), ((1000, 700), "small")] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.go(Route::home()).await;
        w.click("Queue");
        w.wait().await;
        let sheet = w.desk().v.floating[1].left();
        // The right edge of the last card in the line at this height.
        let last = |w: &Walk, y: f32| {
            let cards = w.host.ctx.access_nodes().iter().map(|n| n.rect).filter(|r| r.width() > 120. && r.width() < 320. && r.height() > r.width() && r.left() > 200. && r.top() < y && r.bottom() > y);
            cards.map(|r| r.right()).fold(0., f32::max)
        };
        for (n, y) in [240., 620.].into_iter().enumerate() {
            w.at(vec2(400., y));
            for _ in 0..12 {
                w.events(&[E::Scroll(vec2(-400., 0.))])
            }
            w.wait().await;
            w.save(&format!("shelves-end-{tag}-{n}"));
            let right = last(&w, y);
            assert!(right > 0. && right < sheet, "{tag}: the last card ends at {right}, the sheet begins at {sheet}");
        }
        // Without the sheet the shelves end at the edge of the page again.
        w.desk().flip(Pane::Queue);
        w.wait().await;
        w.save(&format!("shelves-end-{tag}-shut"));
        let right = last(&w, 240.);
        assert!((right - (size.0 as f32 - 35.)).abs() < 2., "{tag}: {right}");
    }
}
/// The entries of the sidebar are dragged into another order, which stays. A drag that is shorter than an
/// entry is tall changes nothing.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_side_order() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(Route::home()).await;
    let spot = |w: &Walk, name: &str| w.host.ctx.access_nodes().iter().find(|n| n.label == name && n.rect.right() < 200. && n.rect.height() == 32.).unwrap_or_else(|| panic!("no entry {name}")).rect.center();
    let order = |w: &Walk, names: &[&str]| {
        let mut all: Vec<(f32, String)> = names.iter().map(|n| (spot(w, n).y, n.to_string())).collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|a| a.1).collect::<Vec<_>>()
    };
    let mine = ["Liked Songs", "Recently added", "Artists", "Albums"];
    assert_eq!(order(&w, &mine), mine, "the songs one likes are on top");
    w.save("am-99-0");
    let drag = |w: &mut Walk, from: Vec2, by: f32, shot: &str| {
        w.at(from);
        w.events(&[E::PointerDown]);
        for n in 1..=12 {
            w.at(from + vec2(0., by * n as f32 / 12.))
        }
        w.save(&format!("am-99-{shot}-carried"));
        w.events(&[E::PointerUp]);
        w.frames(4);
        w.save(&format!("am-99-{shot}-lands"));
    };
    let from = spot(&w, "Liked Songs");
    let here = w.desk().route.clone();
    drag(&mut w, from, 30., "short");
    w.wait().await;
    assert!(order(&w, &mine) == mine && w.desk().extra.side_order.is_empty(), "moved by a short drag");
    let from = spot(&w, "Liked Songs");
    drag(&mut w, from, 34., "one");
    w.wait().await;
    assert_eq!(order(&w, &mine), ["Recently added", "Liked Songs", "Artists", "Albums"], "one place");
    let from = spot(&w, "Liked Songs");
    drag(&mut w, from, -40., "back");
    w.wait().await;
    assert_eq!(order(&w, &mine), mine);
    let from = spot(&w, "Albums");
    drag(&mut w, from, -80., "library");
    w.wait().await;
    let wanted = ["Liked Songs", "Albums", "Recently added", "Artists"];
    assert_eq!(order(&w, &mine), wanted);
    assert!(w.desk().route == here, "it opened a page");
    // The playlists too, and it is as before after a page was opened and the settings were read again.
    let lists = ["Rain on the window", "Kitchen radio", "Past midnight"];
    let before = order(&w, &lists);
    let from = spot(&w, &before[0]);
    drag(&mut w, from, 90., "lists");
    w.wait().await;
    let after = order(&w, &lists);
    assert_ne!(after, before);
    let saved = serde_json::to_string(&w.desk().extra).expect("settings");
    w.desk().extra = serde_json::from_str(&saved).expect("settings");
    w.click("Albums");
    w.wait().await;
    assert!(w.desk().route != here, "a click opens a page again");
    assert!(order(&w, &mine) == wanted && order(&w, &lists) == after);
    w.save("am-99-end");
}
/// A song of the queue that is dragged stays where it is let go, whatever the pointer does next.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_queue_drag() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(Route::home()).await;
    w.click("Queue");
    w.wait().await;
    let sheet = w.desk().v.floating[1];
    let at = |n: f32| vec2(sheet.left() + 120., 296. + 50. * n);
    let order = |w: &Walk| w.desk_ref().audio.upcoming.iter().map(|i| i.track.title.clone()).collect::<Vec<_>>();
    let mut wanted = order(&w);
    w.save("am-98-0-rest");
    w.at(at(0.));
    w.events(&[E::PointerDown]);
    for n in 1..=20 {
        w.at(at(n as f32 * 0.12));
        tokio::time::sleep(Duration::from_millis(4)).await;
    }
    w.save("am-98-1-carried");
    w.events(&[E::PointerUp]);
    let song = wanted.remove(0);
    wanted.insert(2, song);
    for n in 0..36 {
        // Up and to the side again, without a button.
        w.at(at(2.4 - n as f32 / 12.) - vec2(n as f32 * 4., 0.));
        tokio::time::sleep(Duration::from_millis(4)).await;
        if n < 12 || n % 4 == 0 {
            w.save(&format!("am-98-2-moved-{n:02}"))
        }
    }
    w.wait().await;
    assert_eq!(order(&w), wanted);
    // Another one is dragged before the first has landed.
    let drag = |w: &mut Walk, from: f32| {
        w.at(at(from));
        w.events(&[E::PointerDown]);
        for n in 1..=8 {
            w.at(at(from + n as f32 * 0.16))
        }
    };
    drag(&mut w, 0.);
    w.events(&[E::PointerUp]);
    w.at(at(3.));
    w.events(&[E::PointerDown]);
    for n in 0..12 {
        w.at(at(3. - n as f32 * 0.28));
        w.save(&format!("am-98-3-second-{n:02}"))
    }
    w.events(&[E::PointerUp]);
    w.wait().await;
    w.save("am-98-4-end");
    let before = wanted.clone();
    assert_ne!(order(&w), before, "both were moved");
    // Put back where it was, it is neither played nor picked.
    let (song, before) = (w.desk().audio.now_playing.clone().expect("a song").uri, order(&w));
    w.at(at(1.));
    w.events(&[E::PointerDown]);
    for y in [0.1, 0.3, 0.2, 0.] {
        w.at(at(1. + y) - vec2(20., 0.))
    }
    w.events(&[E::PointerUp]);
    w.wait().await;
    assert!(order(&w) == before && w.desk().audio.now_playing.clone().expect("a song").uri == song && w.desk().v.apple.line.is_none());
}
/// What the pointer does in the bars: the line of the player grows, the field of the search shows what
/// was searched only when it is clicked, and the parts of the sidebar fold.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_bars() {
    let mut w = Walk::playing((1496, 939)).await;
    w.host.ctx.theme.scroll_bars = true;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.wait().await;
    w.save("am-82-line");
    let line = w.host.ctx.access_nodes().iter().find(|n| n.label == "Seek").expect("the seek line").rect;
    w.at(line.center());
    for n in 0..6 {
        w.frames(2);
        w.save(&format!("am-82-line-grows-{n}"));
    }
    w.wait().await;
    w.save("am-82-line-grown");
    // On a plain page the song is still seen a little behind the time.
    w.go(Route::Search(String::new())).await;
    for (tag, look) in [("dark", Appearance::Dark), ("light", Appearance::Light)] {
        w.desk().extra.appearance = look;
        w.at(line.center());
        w.wait().await;
        w.save(&format!("am-82-line-plain-{tag}"));
    }
    w.desk().extra.appearance = Appearance::Dark;
    w.go(Route::home()).await;
    w.at(Vec2::ZERO);
    w.wait().await;
    assert!(w.find("Expand player").is_some(), "the song comes back");

    // The one in the sidebar, not the field above the page.
    let row = w.host.ctx.access_nodes().iter().find(|n| n.label == "Search" && n.rect.right() < 200.).expect("the search in the sidebar").rect;
    w.press(row.center());
    w.wait().await;
    assert!(!w.desk().v.search_history_open, "the recent searches wait for a click");
    w.save("am-82-search");
    let field = w.desk().v.search_rect.center();
    w.press(field);
    w.wait().await;
    assert!(w.desk().v.search_history_open, "a click into the field shows them");

    w.go(Route::home()).await;
    let fold = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.label == "Playlists" && n.rect.left() < 200.).expect("the title of the playlists").rect.center();
    let at = fold(&w);
    w.press(at);
    w.wait().await;
    assert!(w.find("All playlists").is_none(), "folded");
    w.save("am-82-folded");
    let at = fold(&w);
    w.press(at);
    w.wait().await;
    assert!(w.find("All playlists").is_some(), "open again");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_menus() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.wait().await;
    // The entries of the sidebar lead to their pages, and the buttons back again.
    for name in ["New", "Radio", "Recently added", "Artists", "Albums", "Liked Songs", "All playlists", "Home"] {
        w.click(name);
        w.wait().await;
        assert!(w.desk().errors.is_empty() && w.host.ctx.access_nodes().iter().all(|n| !n.label.starts_with("Couldn")), "{name} asks Spotify for something");
    }
    assert_eq!(w.desk().route, Route::home());
    w.click("Back");
    w.wait().await;
    assert_eq!(w.desk().route, apple::Place::Playlists.route());
    w.click("Forward");
    w.wait().await;
    // The field at the top finds songs of the page.
    w.go(list("m_road")).await;
    w.click("Find in playlist");
    w.wait().await;
    w.text("cabin");
    w.wait().await;
    w.save("am-70-find");
    let rows = w.host.ctx.access_nodes().iter().filter(|n| n.rect.height() == 52. && n.rect.width() > 700.).count();
    assert_eq!(rows, 1, "one song has that name");
    w.go(Route::item("spotify:album:water")).await;
    assert!(w.desk().v.apple.find.is_empty(), "the next page starts without a filter");
    w.at(vec2(700., 460.));
    w.wait().await;
    w.save("am-71-hover");
    w.right_press(vec2(700., 460.));
    w.wait().await;
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Song(..))));
    let queue = w.find("Add to queue").expect("an entry for the queue");
    w.at(queue);
    w.wait().await;
    w.save("am-72-song-menu");
    w.tap(Key::Escape);
    w.wait().await;
    w.click("More controls");
    w.wait().await;
    w.save("am-73-player-menu");
    w.tap(Key::Escape);
    w.wait().await;
    w.click("Volume");
    w.wait().await;
    w.save("am-74-volume");
    w.at(vec2(700., 460.));
    w.wait().await;
    w.click("Create playlist or folder");
    w.wait().await;
    w.save("am-75-create");
    w.tap(Key::Escape);
    w.wait().await;
    // Playing goes on where the seek line is pressed.
    let seek = w.node("Seek").expect("the seek line").rect;
    w.press(vec2(seek.left() + seek.width() * 0.5, seek.center().y));
    w.wait().await;
    let a = w.desk().audio.clone();
    assert!((a.position_ms as f32 / a.duration_ms as f32 - 0.5).abs() < 0.03, "at {} of {}", a.position_ms, a.duration_ms);
    for (size, open, tag) in [((320, 420), false, "cover"), ((420, 150), false, "line"), ((380, 620), true, "lyrics")] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.wait().await;
        let glow = w.app.1;
        w.host.settle(&mut Small(&mut w.app.0, glow, open), 1.);
        tokio::time::sleep(Duration::from_millis(400)).await;
        w.host.settle(&mut Small(&mut w.app.0, glow, open), 1.);
        w.save(&format!("am-77-mini-{tag}"));
    }
    // The DJ opens from the page of radio, and nowhere else.
    assert!(w.find("Spotify DJ").is_none());
    w.click("Radio");
    w.wait().await;
    w.click("Spotify DJ");
    w.wait().await;
    assert!(w.desk().dj.open);
    w.save("am-76-dj");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_sidebar() {
    // Pixels and points of a maximized window on a 2560 by 1440 screen.
    let mut w = Walk::scaled((2560, 1440), 1.112).await;
    w.host.ctx.theme.scroll_bars = true;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.play("water", 1, 74_000, true).await;
    w.go(list("m_road")).await;
    w.desk().v.pane = Pane::Details;
    w.wait().await;
    w.save("sb-1-song");
    assert!(w.find("Share").is_none(), "the buttons wait for the pointer");
    let art = w.node("Show album art").or(w.node("About the artist")).expect("the artist").rect.center();
    w.at(art);
    w.frames(40);
    w.save("sb-2-song-hover");
    for name in ["Share", "Song options", "Hide Now Playing view", "Open queue", "Show all"] {
        assert!(w.find(name).is_some(), "{name} is missing");
    }
    w.events(&[E::Scroll(vec2(0., -2000.))]);
    w.wait().await;
    w.save("sb-3-song-end");
    // The panel fades from one view to the next.
    w.click("Open queue");
    w.frames(5);
    w.save("sb-4-switch");
    w.wait().await;
    w.save("sb-5-queue");
    let row = w.desk().audio.upcoming[1].track.title.clone();
    let row = w.find(&row).map(|p| vec2(2100., p.y)).unwrap_or(vec2(2100., 420.));
    w.at(row);
    w.frames(40);
    w.save("sb-6-queue-hover");
    w.click("Recently played");
    w.wait().await;
    w.save("sb-7-played");
    // Songs that played are made up. A pause does not list one again.
    for (song, playing) in [(0, true), (1, false), (1, true), (1, true), (0, true)] {
        let now_playing = Some(w.desk().audio.upcoming[song].track.clone());
        let before = w.desk().audio.clone();
        w.desk().audio = Arc::new(PlayerState { now_playing, playing, paused: false, ..(*before).clone() });
        w.desk().remember_played();
        w.desk().audio = before;
    }
    let titles: Vec<_> = w.desk().extra.played.iter().map(|p| p.title.clone()).collect();
    let next: Vec<_> = w.desk().audio.upcoming.iter().map(|u| u.track.title.clone()).collect();
    assert_eq!(titles[..3], [&*next[0], &*next[1], &*next[0]]);
    w.wait().await;
    w.save("sb-7-played-here");
    // Lyrics take the place of the page, and the panel closes at once.
    w.desk().v.pane = Pane::Lyrics;
    w.frames(2);
    assert!(w.find("Recently played").is_none() && w.find("Show Now Playing view").is_some());
    w.wait().await;
    w.save("sb-9-lyrics");
}
/// Lyrics with held and quick words, a pause, and lines that not everybody can read.
fn sung_page() -> Page {
    let line = |start_ms: u64, words: &str, cues: &[(usize, u64, u64)]| lyrics::LyricLine {
        start_ms,
        words: words.into(),
        syllables: cues.iter().map(|&(start, from, until)| lyrics::Syllable { start, start_ms: from, end_ms: Some(until) }).collect(),
        ..Default::default()
    };
    let lines = vec![
        line(6_000, "Every lamp along the harbour", &[(0, 6_000, 6_300), (6, 6_300, 7_500), (11, 7_600, 7_900), (17, 7_900, 8_050), (21, 8_050, 9_200)]),
        line(10_000, "春が来た　山に来た", &[(0, 10_000, 10_800), (3, 10_800, 11_000), (6, 11_000, 11_400), (9, 11_400, 12_000), (15, 12_600, 13_200), (18, 13_200, 13_400), (21, 13_400, 13_800), (24, 13_800, 14_600)]),
        line(15_000, "東京の大きい空を見上げて、もう一度だけ歌いたいと思った夜のこと", &[]),
        line(21_000, "꽃피는 산골", &[(0, 21_000, 21_600), (10, 21_700, 22_800)]),
        line(32_000, "And start again from two", &[]),
    ];
    Page::Lyrics(lyrics::Lyrics { sync_type: "SYLLABLE_SYNCED".into(), lines, provider_display_name: Some("Rustify fixtures".into()), ..Default::default() })
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn lyrics_are_sung() {
    for (skin, tag) in [(Skin::Spotify, "flat"), (Skin::Glass, "glass")] {
        let mut w = Walk::scaled((1700, 1060), 1.25).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.play("water", 1, 0, true).await;
        let uri = w.desk().audio.now_playing.as_ref().unwrap().uri.clone();
        w.desk().pages.insert(Route::Lyrics(uri.clone()), Arc::new(sung_page()));
        w.desk().extra.lyric_mode = LyricMode::Fill;
        (w.desk().extra.no_furigana, w.desk().extra.lyric_latin) = (false, false);
        w.desk().v.pane = if skin == Skin::Spotify { Pane::Lyrics } else { Pane::None };
        w.desk().v.expanded = skin == Skin::Glass;
        w.desk().v.stage.mode = 1;
        w.wait().await;
        w.wait().await;
        let read = w.desk().v.readings[&uri].clone().expect("readings");
        assert_eq!(read[1].ruby.len(), 4);
        w.desk().player.seek_ms(12_900);
        w.wait().await;
        w.save(&format!("ly-{tag}-0-furigana"));
        w.click("Romanization");
        assert!(w.desk().extra.lyric_latin && !w.desk().extra.no_furigana);
        for (n, ms) in [2_500, 6_900, 8_600, 10_500, 12_900, 17_600, 22_100, 26_500, 33_000].into_iter().enumerate() {
            w.desk().player.seek_ms(ms);
            w.wait().await;
            w.save(&format!("ly-{tag}-{}-{ms}", n + 1));
        }
        w.click("Furigana");
        w.click("Romanization");
        w.wait().await;
        assert!(!w.desk().extra.lyric_latin && w.desk().extra.no_furigana);
        w.save(&format!("ly-{tag}-10-words-only"));
        w.desk().extra.no_furigana = false
    }
}
/// The lines of [`lab::fixture::FOREIGN`], said to be in this language.
fn foreign_lyrics(language: &str) -> Arc<Page> {
    let line = |&(start_ms, words, _): &(u64, &str, &str)| lyrics::LyricLine { start_ms, words: words.into(), ..Default::default() };
    let lines = lab::fixture::FOREIGN.iter().map(line).collect();
    Arc::new(Page::Lyrics(lyrics::Lyrics { sync_type: "LINE_SYNCED".into(), lines, provider_display_name: Some("LRCLIB".into()), language: Some(language.into()), ..Default::default() }))
}
/// Steps until Google would have answered, and says how often it was asked so far.
async fn answered(w: &mut Walk) -> usize {
    let start = Instant::now();
    w.frames(2);
    while w.desk().v.meanings.values().any(Option::is_none) {
        assert!(start.elapsed().as_secs() < 20, "no answer");
        w.frames(1);
        tokio::time::sleep(Duration::from_millis(5)).await
    }
    w.frames(1);
    lab::fixture::asked()
}
/// What the lines mean stands below them once somebody wants to know, in every look and in small windows.
/// Google is not asked before that, and a song in the language of the app does not offer it.
async fn lyrics_are_translated(skin: Skin, look: &str) {
    let [_, (_, sung, _), (_, same, _), _, (_, japanese, _), _] = lab::fixture::FOREIGN;
    let place = |w: &Walk, name: &str| w.node(name).unwrap_or_else(|| panic!("nothing is called {name:?}")).rect;
    let height = |w: &Walk, line: &str| place(w, line).height().round();
    // Only two of them fit into a small window with large letters.
    let apart = |w: &Walk, tag: &str| {
        let lines: Vec<Rect> = lab::fixture::FOREIGN.iter().filter_map(|l| w.node(l.1)).map(|n| n.rect).collect();
        assert!(lines.len() > 1 && lines.windows(2).all(|l| l[0].bottom() < l[1].top()), "{tag}: the lines overlap: {lines:?}")
    };
    for (size, wide) in [(NORMAL, "normal"), (SMALL, "small")] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.desk().player.send(PlayerCommand::SetPaused(true));
        let page = Route::Lyrics(w.desk().audio.now_playing.as_ref().unwrap().uri.clone());
        for (big, view) in [(false, "panel"), (true, "large")] {
            let tag = format!("tr-{look}-{wide}-{view}");
            w.desk().pages.insert(page.clone(), foreign_lyrics("en"));
            w.desk().extra.lyric_translated = false;
            w.desk().v.meanings.clear();
            let asked = lab::fixture::asked();
            w.desk().player.seek_ms(6_500);
            if big {
                w.desk().v.pane = Pane::None;
                w.desk().expand_player();
                w.desk().show_mode(1)
            } else {
                w.desk().v.pane = Pane::Lyrics
            }
            w.wait().await;
            assert!(w.find("Translation").is_none(), "{tag}: there is nothing to translate");
            let plain = [sung, same].map(|l| height(&w, l));
            w.desk().pages.insert(page.clone(), foreign_lyrics("es"));
            w.wait().await;
            assert_eq!([sung, same].map(|l| height(&w, l)), plain, "{tag}: off until somebody wants it");
            assert_eq!(lab::fixture::asked(), asked, "{tag}: Google was asked before somebody wanted it");
            w.save(&format!("{tag}-0-off"));
            let button = place(&w, "Translation");
            w.click("Translation");
            assert_eq!(answered(&mut w).await, asked + 1, "{tag}: once is enough");
            w.wait().await;
            assert!(w.desk().extra.lyric_translated);
            assert!(height(&w, sung) > plain[0] + 10., "{tag}: the translation is not below its line");
            assert_eq!(height(&w, same), plain[1], "{tag}: a line that says the same leaves no gap");
            apart(&w, &tag);
            assert_eq!(place(&w, "Translation"), button, "{tag}: the button moves away from the pointer");
            w.save(&format!("{tag}-1-on"));
            w.desk().player.seek_ms(16_000);
            w.wait().await;
            w.save(&format!("{tag}-2-long"));
            // With the kana and the Latin letters there are three things to read.
            w.desk().player.seek_ms(22_000);
            w.wait().await;
            let two = height(&w, japanese);
            w.click("Romanization");
            w.wait().await;
            assert!(height(&w, japanese) > two + 10., "{tag}: both are shown");
            apart(&w, &tag);
            assert_eq!(lab::fixture::asked(), asked + 1, "{tag}: it is asked once for a song");
            w.save(&format!("{tag}-3-both"));
            if !big {
                // As narrow as somebody can make the panel, and in languages with long words. None of them is
                // the one of this song.
                w.desk().pages.insert(page.clone(), foreign_lyrics("la"));
                w.desk().extra.side_width = 1.;
                for language in i18n::Language::ALL {
                    i18n::set(language);
                    w.desk().extra.language = Some(language);
                    (0..4).for_each(|_| w.host.step(&mut w.app, 0.1, &[]));
                    let line = place(&w, japanese);
                    let chips = ["Furigana", "Romanization", "Translation"].map(|name| place(&w, tr(name)));
                    let inside = chips[0].left() > line.left() - 1. && chips[2].right() < line.right() + 1.;
                    let beside = chips.windows(2).all(|c| c[0].right() < c[1].left());
                    assert!(inside && beside, "{tag}, {language:?}: {chips:?} below {line:?}");
                }
                i18n::set(i18n::Language::English);
                w.desk().extra.language = Some(i18n::Language::English);
                assert_eq!(answered(&mut w).await, asked + i18n::Language::ALL.len(), "{tag}: every language has an answer of its own");
                w.wait().await;
                w.save(&format!("{tag}-4-narrow"));
                w.desk().extra.side_width = 0.;
                w.wait().await;
            }
            w.click("Romanization");
            w.desk().player.seek_ms(6_500);
            w.click("Translation");
            w.wait().await;
            assert!(!w.desk().extra.lyric_translated);
            assert_eq!(height(&w, sung), plain[0], "{tag}: off again");
            // Nobody answers, as without a connection. That is said once, and pressing it again asks again.
            let Page::Lyrics(mut other) = foreign_lyrics("es").as_ref().clone() else { unreachable!() };
            other.lines[0].words = "Nadie contesta".into();
            w.desk().pages.insert(page.clone(), Arc::new(Page::Lyrics(other)));
            w.wait().await;
            let (before, asked) = (w.host.pixels(), lab::fixture::asked());
            w.click("Translation");
            assert_eq!(answered(&mut w).await, asked + 1, "{tag}: another song");
            w.frames(40);
            w.save(&format!("{tag}-5-message"));
            // Messages are only painted, in the middle of the upper edge.
            let (now, wide) = (w.host.pixels(), size.0 as usize);
            let spot = (30..64).flat_map(|y| (wide / 2 - 100..wide / 2 + 100).map(move |x| (y * wide + x) * 4));
            let painted = spot.filter(|&i| (i..i + 3).any(|i| now[i].abs_diff(before[i]) > 40)).count();
            assert!(painted > 400, "{tag}: it says nothing about it, {painted}");
            w.wait().await;
            assert_eq!(height(&w, sung), plain[0], "{tag}: this is what another song means");
            assert_eq!(lab::fixture::asked(), asked + 1, "{tag}: asked again and again");
            w.click("Translation");
            w.click("Translation");
            assert_eq!(answered(&mut w).await, asked + 2, "{tag}: it is not asked again");
        }
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn lyrics_are_translated_in_spotify() {
    lyrics_are_translated(Skin::Spotify, "spotify").await
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn lyrics_are_translated_in_glass() {
    lyrics_are_translated(Skin::Glass, "glass").await
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn lyrics_are_translated_in_apple() {
    lyrics_are_translated(Skin::Apple, "apple").await
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn podcast_order_can_be_chosen() {
    for (skin, size, tag) in [
        (Skin::Spotify, NORMAL, "spotify"),
        (Skin::Glass, NORMAL, "glass"),
        (Skin::Spotify, SMALL, "spotify-small"),
        (Skin::Glass, SMALL, "glass-small"),
    ] {
        let mut w = Walk::new(size).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.desk().extra.show_sort.clear();
        if let Ok(mut sorts) = w.desk().jobs.show_sort.lock() {
            sorts.clear();
        }
        let route = Route::item("spotify:show:pod_city");
        w.go(route.clone()).await;
        let names = |w: &mut Walk| match w.desk().pages.get(&route).map(|p| &**p) {
            Some(Page::Show(s, _)) => s.episodes.iter().map(|e| e.name.clone()).collect::<Vec<_>>(),
            _ => panic!("no show page"),
        };
        let oldest = names(&mut w);
        assert_eq!(oldest.len(), 6);
        assert_eq!(w.desk().episode_sort_for(route.uri()), EpisodeSort::Oldest);
        assert!(w.node("Oldest first").is_some(), "{tag}: no order control");
        w.save(&format!("podcast-01-{tag}-oldest"));
        w.click("Oldest first");
        w.wait().await;
        w.save(&format!("podcast-01-{tag}-menu"));
        w.click("Newest first");
        w.wait().await;
        let newest: Vec<_> = oldest.iter().rev().cloned().collect();
        assert_eq!(names(&mut w), newest);
        assert_eq!(w.desk().extra.show_sort.get(route.uri()), Some(&EpisodeSort::Newest));
        assert!(w.node("Newest first").is_some(), "{tag}: the chosen order is not shown");
        w.save(&format!("podcast-02-{tag}-newest"));
        // A fresh load of the page keeps the chosen order.
        w.go(Route::home()).await;
        w.desk().pages.remove(&route);
        w.go(route.clone()).await;
        assert_eq!(names(&mut w), newest);
        w.click("Newest first");
        w.wait().await;
        w.click("Oldest first");
        w.wait().await;
        assert_eq!(names(&mut w), oldest);
        assert_eq!(w.desk().episode_sort_for(route.uri()), EpisodeSort::Oldest);
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_version_at_every_size() {
    let titles: HashSet<String> = fixture::all_tracks().into_iter().map(|t| t.title).collect();
    // The title bar of macOS leaves no room for a song in the smallest window.
    for (size, tag, rows) in [(SMALL, "small", !cfg!(target_os = "macos") as usize), ((1000, 640), "medium", 2), (WIDE, "wide", 7), ((2560, 1400), "huge", 14)] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
        w.wait().await;
        w.save(&format!("sp-30-{tag}-home"));
        w.go(list("m_late")).await;
        w.save(&format!("sp-31-{tag}-playlist"));
        let seen = w.seen(&titles, f32::MAX);
        assert!(seen >= rows, "{tag}: {seen} tracks are in view, {rows} have to be");
        w.at(Vec2::ZERO);
        w.desk().v.pane = Pane::Details;
        w.wait().await;
        w.save(&format!("sp-32-{tag}-now-playing"));
        // The buttons in the head of the page stand next to one another, not on top of each other.
        let nodes: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable()).map(|n| (n.label.clone(), n.rect)).collect();
        let first = nodes.iter().filter(|n| n.0 == "Shuffle").map(|n| n.1).min_by(|a, b| a.top().total_cmp(&b.top())).expect("a button to shuffle");
        let line: Vec<_> = nodes.iter().filter(|(_, r)| (first.left()..first.left() + 400.).contains(&r.left()) && (first.top()..first.bottom()).contains(&r.center().y) && r.height() < 60.).collect();
        for (n, a) in line.iter().enumerate() {
            for b in &line[n + 1..] {
                assert!(a.1.right() <= b.1.left() + 1. || b.1.right() <= a.1.left() + 1., "{tag}: {a:?} and {b:?}");
            }
        }
        w.desk().v.pane = Pane::Lyrics;
        w.wait().await;
        w.save(&format!("sp-33-{tag}-lyrics"));
        w.desk().v.pane = Pane::None;
        w.go(Route::Settings).await;
        w.save(&format!("sp-34-{tag}-settings"));
        w.desk().expand_player();
        w.wait().await;
        w.save(&format!("sp-35-{tag}-stage"));
        w.tap(Key::Char('l'));
        w.wait().await;
        w.save(&format!("sp-36-{tag}-stage-lyrics"));
        let screen = w.host.ctx.screen;
        let outside: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.role.clickable() && !screen.expand(1.).contains(n.rect.max) && n.rect.top() < screen.bottom() && n.rect.right() > screen.right() + 1.).map(|n| n.label.clone()).collect();
        assert!(outside.is_empty(), "{tag}: {outside:?} are cut off");
    }
}
/// The song closes to a strip at the edge of the window, looks out of it under the pointer, comes
/// back with a press, and is as wide as it is pulled.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_song_closes_to_a_strip() {
    let mut w = Walk::scaled((2560, 1440), 1.112).await;
    w.host.ctx.theme.scroll_bars = true;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.play("water", 1, 74_000, true).await;
    w.go(list("m_road")).await;
    let screen = w.host.ctx.screen;
    let show = "Show Now Playing view";
    let strip = w.node(show).expect("the strip").rect;
    assert!((strip.width() - sidebar::STRIP).abs() < 0.5 && strip.right() == screen.right(), "{strip:?}");
    assert!(w.find("Song details").is_none(), "the bar has no button for it");
    w.save("np-1-strip");
    w.at(strip.center());
    w.frames(60);
    let peek = w.node(show).unwrap().rect;
    assert!((peek.width() - sidebar::PEEK).abs() < 0.5, "{peek:?}");
    w.save("np-2-peek");
    w.events(&[E::PointerDown]);
    w.events(&[E::PointerUp]);
    w.frames(5);
    assert!(w.desk().v.pane == Pane::Details);
    w.save("np-3-opening");
    w.frames(40);
    w.save("np-4-open");
    assert!(w.find(show).is_none());
    let edge = w.node("Panel width").expect("an edge to pull").rect.center();
    let usual = w.desk().side_width();
    w.at(edge);
    w.events(&[E::PointerDown]);
    w.at(edge + vec2(60., 0.));
    w.frames(3);
    assert!((w.desk().side_width() - (usual - 60.)).abs() < 1.5, "it follows the pointer: {}", w.desk().side_width());
    w.at(edge + vec2(300., 0.));
    w.frames(3);
    w.events(&[E::PointerUp]);
    w.wait().await;
    w.save("np-5-narrow");
    assert!(w.desk().side_width() > 250. && w.desk().side_width() < 254.);
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    w.save("np-6-narrow-queue");
    w.desk().v.pane = Pane::Connect;
    w.wait().await;
    w.save("np-7-narrow-devices");
    w.desk().v.pane = Pane::Details;
    w.wait().await;
    let edge = w.node("Panel width").expect("an edge to pull").rect;
    w.at(vec2(edge.right() + 100., edge.top() + 28.));
    w.frames(40);
    w.click("Hide Now Playing view");
    w.frames(1);
    assert!(w.desk().v.pane == Pane::None && w.find(show).is_some(), "it is gone at once");
    // Without a song there is nothing to show.
    w.desk().extra.side_width = 0.;
    w.click("More controls");
    w.wait().await;
    assert!(w.find("Song details").is_none() && w.find("Devices").is_some());
    w.save("np-8-menu");
}
/// The page keeps its smallest width next to a wide library and the open panel.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_page_keeps_its_width_between_two_panels() {
    for width in [1140, 1200, 1340] {
        let mut w = Walk::playing((width, 844)).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
        w.desk().extra.library_width = 700.;
        w.desk().v.library_open = true;
        w.desk().v.pane = Pane::Details;
        w.wait().await;
        let library = w.desk().v.library_edge;
        let panel = w.node("Panel width").expect("the edge of the panel").rect;
        w.save(&format!("np-9-{width}-between"));
        assert!(!w.desk().v.rail && library.left() >= 279.);
        assert!((panel.left() - library.right() - shell::PAGE_MIN).abs() < 1.5, "{width}: {library:?} {panel:?}");
    }
}
/// The Spotify bar shows the tempo and key right after the song, and leaves no gap without one.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_bar_tempo() {
    for (size, fits) in [(NORMAL, true), (SMALL, true), ((520, 480), false)] {
        let tag = format!("{}x{}", size.0, size.1);
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
        w.wait().await;
        let song = w.desk().audio.now_playing.clone().expect("a song");
        let tempo = w.desk().tempo(&song.uri).cloned().expect("the bar asked for the tempo");
        let label = format!("{:.0} BPM, {} {}", tempo.bpm, tr("Key"), tempo.key);
        let screen = w.host.ctx.screen;
        let on_bar = |r: Rect| r.top() >= screen.bottom() - 81. && r.bottom() <= screen.bottom() + 1.;
        let node = |s: &str| w.host.ctx.access_nodes().iter().rev().find(|n| n.label == s && on_bar(n.rect)).map(|n| n.rect);
        let tempo_a = node(&label);
        if !fits {
            assert!(tempo_a.is_none(), "{tag}: no room for the tempo: {tempo_a:?}");
            assert!(node(&song.title).is_some(), "{tag}: the song is still there");
            w.save(&format!("sp-bar-{tag}-narrow"));
            continue;
        }
        let tempo_a = tempo_a.unwrap_or_else(|| panic!("{tag}: the bar shows {label:?}"));
        let title_a = node(&song.title).unwrap_or_else(|| panic!("{tag}: the song title"));
        let seek = node("Seek").unwrap_or_else(|| panic!("{tag}: the seek line"));
        assert!((tempo_a.left() - title_a.right() - 16.).abs() < 1., "{tag}: tempo follows the text: {title_a:?} {tempo_a:?}");
        assert!(on_bar(tempo_a), "{tag}: tempo lies in the bar: {tempo_a:?}");
        assert!(tempo_a.right() < seek.left(), "{tag}: the timeline stays clear: {tempo_a:?} {seek:?}");
        let heart = ["Add to Liked Songs", "Remove from Liked Songs"].into_iter().find_map(node);
        if size == NORMAL {
            let heart = heart.unwrap_or_else(|| panic!("{tag}: the like button fits after the tempo"));
            assert!((heart.left() - tempo_a.right() - 8.).abs() < 1., "{tag}: {heart:?} follows {tempo_a:?}");
        } else {
            assert!(heart.is_none(), "{tag}: the like button gives way in a small window");
        }
        w.save(&format!("sp-bar-{tag}"));
    }
    let mut w = Walk::playing(SMALL).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.wait().await;
    let song = w.desk().audio.now_playing.clone().expect("a song");
    let tempo = w.desk().tempo(&song.uri).cloned().expect("tempo");
    let label = format!("{:.0} BPM, {} {}", tempo.bpm, tr("Key"), tempo.key);
    play_sound(&mut w, "water").await;
    w.wait().await;
    let screen = w.host.ctx.screen;
    let in_bar = |n: &&Node| n.rect.top() >= screen.bottom() - 81. && n.rect.bottom() <= screen.bottom() + 1.;
    assert!(w.host.ctx.access_nodes().iter().all(|n| n.label != label || !in_bar(&n)), "a local file has no tempo");
    assert!(w.host.ctx.access_nodes().iter().any(|n| n.label == song.title && in_bar(&n)), "the local song is still on the bar");
    w.save("sp-bar-local");
}

#[test]
#[ignore = "needs a GPU"]
fn the_first_start_asks_for_a_version() {
    for (size, tag) in [(SMALL, "small"), (NORMAL, "normal")] {
        let mut host = Headless::new(size.0, size.1, 1.).expect("a GPU");
        host.ctx.theme.dark = true;
        host.ctx.set_accessibility(true);
        let mut app = Choice(None);
        host.settle(&mut app, 0.5);
        let image = image::RgbaImage::from_raw(size.0, size.1, host.pixels()).expect("a full frame");
        let out = PathBuf::from(std::env::var("LAB_OUT").unwrap_or("target/ui-lab/shots".into()));
        image.save(out.join(format!("sp-00-{tag}-choice.png"))).expect("a writable folder");
        let named = |role, start: &str| host.ctx.access_nodes().iter().find(|n| n.role == role && n.label.starts_with(start)).map(|n| n.rect);
        assert!(named(Role::Heading, "How should").is_some() && named(Role::Label, "You can switch").is_some());
        let card = named(Role::Button, "Spotify. Looks").expect("a card");
        assert!(host.ctx.screen.contains(card.min) && host.ctx.screen.contains(card.max), "{tag}: {card:?}");
        for e in [E::PointerMoved(card.center()), E::PointerDown, E::PointerUp] {
            host.step(&mut app, 1. / 60., &[e]);
        }
        host.step(&mut app, 1. / 60., &[]);
        assert_eq!(app.0, Some(Skin::Spotify));
    }
}
/// The best match for "Jazz" is the genre: it plays where it is, and opens its own page.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_genre_plays_and_opens() {
    for (tag, skin) in [("glass", Skin::Glass), ("sp", Skin::Spotify)] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        let found = Route::Search("jazz".into());
        w.go(found.clone()).await;
        let card = w.node("Jazz").expect("the genre").rect;
        let button = |w: &Walk, label: &str| w.host.ctx.access_nodes().iter().find(|n| n.label == label && card.contains(n.rect.center())).map(|n| n.rect.center());
        w.at(card.center());
        w.wait().await;
        w.save(&format!("44-{tag}-genre-found"));
        let play = button(&w, "Play").expect("a play button");
        w.press(play);
        w.wait().await;
        assert_eq!(w.desk().route, found, "{tag}: it stays where it is");
        assert_eq!(w.desk().v.query, "jazz");
        let list = w.desk().audio.context_uri.clone();
        assert!(w.desk().audio.is_playing() && list.starts_with("spotify:playlist:"), "{tag}: {list}");
        w.press(button(&w, "Pause").expect("it plays"));
        w.wait().await;
        assert!(!w.desk().audio.is_playing(), "{tag}: the same button pauses");
        w.press(button(&w, "Play").expect("it is paused"));
        w.wait().await;
        assert!(w.desk().audio.is_playing() && w.desk().audio.context_uri == list, "{tag}: and goes on");
        w.press(card.min + vec2(40., 40.));
        w.wait().await;
        assert_eq!(w.uri(), "spotify:genre:hills");
        assert!(w.desk().v.query.is_empty(), "{tag}: opening it is no search");
        w.save(&format!("45-{tag}-genre"));
        w.scroll_to("City pop", 300.).await;
        w.save(&format!("46-{tag}-genre-below"));
        w.click("City pop");
        w.wait().await;
        assert_eq!(w.uri(), "spotify:genre:rain");
        w.save(&format!("47-{tag}-one-shelf"));
        w.go(Route::Search(String::new())).await;
        w.click("Indie");
        w.wait().await;
        assert_eq!(w.uri(), "spotify:genre:water", "{tag}: Browse opens it too");
        w.go(found).await;
        w.right_press(w.find("Jazz").expect("the genre"));
        w.wait().await;
        w.click("Open");
        w.wait().await;
        assert_eq!(w.uri(), "spotify:genre:hills", "{tag}: so does its menu");
    }
}
/// In Liquid Glass a cover rises a little below the pointer, and its page opens from there.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn covers_rise() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::home()).await;
    let (page, player) = (w.page(), w.desk().v.floating[0].top());
    let card = |n: &&Node| (n.rect.height() - n.rect.width() - 46.).abs() < 1. && n.rect.left() >= page.left() && n.rect.right() <= page.right() && n.rect.bottom() < player;
    let b = w.host.ctx.access_nodes().iter().find(card).expect("a card on the page").rect;
    let play = |w: &Walk| w.host.ctx.access_nodes().iter().find(|n| n.label == "Play" && b.contains(n.rect.center())).expect("its button").rect.top();
    w.at(Vec2::ZERO);
    w.wait().await;
    let rest = play(&w);
    w.save("94-cover-rests");
    w.at(b.min + vec2(30., 30.));
    w.strip("94-cover-rises", b.expand(12.), 16, 2);
    w.wait().await;
    w.save("94-cover-risen");
    assert!((rest - play(&w) - 4.).abs() < 0.1, "{rest} {}", play(&w));
    w.press(b.min + vec2(30., 30.));
    let from = w.desk().v.cover_morph.as_ref().expect("it opens from the card").from;
    assert!((b.top() - from.top() - 4.).abs() < 0.1, "{b:?} {from:?}");
    // Who wants less movement has none.
    w.go(Route::home()).await;
    w.desk().extra.reduce = true;
    w.at(b.min + vec2(32., 30.));
    w.frames(30);
    assert!((rest - play(&w)).abs() < 0.1);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn tracks_after_a_filtered_search_page() {
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "spotify"), (Skin::Apple, "apple")] {
        let mut w = Walk::new(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        for filter in [0, 1] {
            let route = Route::Search("vera".into());
            w.go(route.clone()).await;
            let mut first = SearchData { query: "vera".into(), ..Default::default() };
            first.next.insert(SearchGroup::Tracks, 0);
            w.desk().pages.insert(route.clone(), Arc::new(Page::Search(first)));
            w.desk().v.search_filter = filter;
            w.wait().await;
            let Page::Search(s) = w.desk_ref().pages[&route].as_ref() else { panic!() };
            assert!(!s.tracks.is_empty(), "{tag} filter {filter}");
            assert!(!s.next.contains_key(&SearchGroup::Tracks));
            w.save(&format!("filtered-search-{tag}-{filter}"));
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn search_answers_twice() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    w.desk().extra.local_recent = vec![recent_item_from_track(&fixture::all_tracks()[0])];
    w.click("Search");
    w.wait().await;
    assert!(w.desk().v.search_history_open);
    w.save("40-recent-searches");
    // Typing searches Spotify a moment later, and leaves the library as it is.
    let shelf = w.shelf();
    w.text("ve");
    w.frames(4);
    assert!(!w.desk().v.search_history_open, "a query replaces the recent searches");
    assert_eq!(w.uri(), "spotify:playlist:m_rain");
    w.text("ra");
    w.wait().await;
    assert_eq!(w.desk().route, Route::Search("vera".into()));
    assert_eq!(w.shelf(), shelf);
    w.save("41-typed");
    // What is opened from the library ends the search.
    let p = w.host.ctx.access_nodes().iter().find(|n| n.label == shelf[1] && n.rect.left() < 320.).expect("an entry of the library").rect.center();
    w.press(p);
    w.wait().await;
    assert!(w.desk().v.query.is_empty() && !matches!(w.desk().route, Route::Search(_)));
    w.go(Route::item("spotify:artist:vera")).await;
    // Ctrl+K keeps the page until something is typed, and Esc on the results returns to it.
    w.key(Key::Char('k'), true, false);
    w.wait().await;
    assert_eq!(w.uri(), "spotify:artist:vera");
    w.text("ода");
    w.wait().await;
    w.click("Tracks");
    w.wait().await;
    w.save("42-only-songs");
    assert!(w.find("Artists").is_some_and(|p| p.x > 320.), "found kinds stay in reach");
    w.click("All");
    w.key(Key::Char('k'), true, false);
    w.tap(Key::Escape);
    w.wait().await;
    assert_eq!(w.uri(), "spotify:artist:vera");
    // A pasted link opens at once.
    w.click("Search");
    w.text("https://open.spotify.com/album/oda?si=x");
    w.wait().await;
    assert_eq!(w.uri(), "spotify:album:oda");
    assert!(w.desk().v.query.is_empty() && !w.desk().v.searching);
    // The field is there in the smallest window too.
    let mut w = Walk::playing(SMALL).await;
    w.key(Key::Char('k'), true, false);
    w.text("ода");
    w.wait().await;
    assert_eq!(w.desk().route, Route::Search("ода".into()), "the field keeps the focus while results change");
    w.save("43-small-search");
    // Esc returns to the page, and then closes other things again.
    w.tap(Key::Escape);
    w.wait().await;
    assert!(!matches!(w.desk().route, Route::Search(_)) && !w.desk().v.searching);
    w.tap(Key::Char('q'));
    w.wait().await;
    w.tap(Key::Escape);
    assert!(w.desk().v.pane == Pane::None, "Esc closes the queue after a search");
    // The shortcut leaves the big player, which hides the field.
    w.go(Route::Search("vera".into())).await;
    w.desk().expand_player();
    w.wait().await;
    w.key(Key::Char('k'), true, false);
    w.wait().await;
    assert!(!w.desk().v.expanded && w.desk().v.searching);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_keyboard_stays_in_an_open_menu() {
    let mut w = Walk::playing(SMALL).await;
    w.go(list("m_rain")).await;
    let from = w.node("Next").expect("a player").id;
    w.host.ctx.focus_with_keys(from);
    w.frames(1);
    // More artists than fit, all of one name.
    let mut song = fixture::all_tracks()[0].clone();
    let artist = |n: usize| ArtistRef { uri: format!("spotify:artist:{n}"), name: "Same Name".into(), ..Default::default() };
    song.artists = (0..30).map(artist).collect();
    song.artists.push(ArtistRef { uri: "spotify:artist:vera".into(), name: "Same Name".into(), ..Default::default() });
    w.app.0.popup(&mut w.host.ctx, menus::Menu::track(song.clone(), None));
    w.wait().await;
    let mut seen = HashSet::new();
    for _ in 0..40 {
        w.tap(Key::Tab);
        let name = w.on();
        assert!(!["", "Next", "Previous", "Search"].contains(&name.as_str()), "Tab left the menu for {name:?}");
        seen.insert(name);
    }
    assert!(seen.contains("Go to artist") && seen.contains("Sleep timer"), "{seen:?}");
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.desk().v.menu.is_none() && w.host.ctx.key_focus() == Some(from), "back to {:?}", w.on());

    w.app.0.popup(&mut w.host.ctx, menus::Menu::track(song, None));
    w.wait().await;
    // The pointer often lies on the menu. It has a say only when it moves.
    let resting = w.find("Play next").expect("a menu");
    w.at(resting);
    for _ in 0..40 {
        if w.on() != "Go to artist" {
            w.tap(Key::Down);
        }
    }
    w.tap(Key::Enter);
    w.wait().await;
    w.save("57-artists");
    for n in 0..31 {
        w.tap(Key::Down);
        w.frames(20);
        assert_eq!(w.on(), "Same Name", "line {n}");
        let id = w.host.ctx.key_focus();
        let line = w.host.ctx.access_nodes().iter().find(|n| Some(n.id) == id).unwrap().rect;
        assert!(line.top() > 0. && line.bottom() < w.size.1 as f32, "line {n} is at {line:?}");
    }
    w.save("57-last-artist");
    w.tap(Key::Enter);
    w.wait().await;
    assert_eq!(w.uri(), "spotify:artist:vera", "the line that was chosen, not the first of that name");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn recent_searches_without_a_mouse() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    let songs: Vec<_> = fixture::all_tracks()[..12].iter().map(recent_item_from_track).collect();
    w.desk().extra.local_recent = songs;
    w.key(Key::Char('k'), true, false);
    w.wait().await;
    assert!(w.desk().v.search_history_open);
    let names: Vec<String> = w.desk().history_items().iter().map(|i| i.title.clone()).collect();
    for name in &names {
        w.tap(Key::Down);
        w.frames(20);
        assert_eq!(&w.on(), name);
    }
    w.save("44-recent-with-keys");
    for _ in &names {
        w.tap(Key::Up);
        w.frames(20);
    }
    assert!(w.desk().v.search_history_open && w.desk().v.searching, "back in the field");
    // Tab goes the same way, and past the button that removes one.
    w.tap(Key::Tab);
    assert_eq!(w.on(), names[0]);
    w.tap(Key::Tab);
    assert_eq!(w.on(), "Remove from recent searches");
    w.tap(Key::Enter);
    w.wait().await;
    assert!(w.desk().v.search_history_open && w.desk().v.searching);
    assert!(!w.desk().history_items().iter().any(|i| i.title == names[0]));
    w.tap(Key::Down);
    w.tap(Key::Escape);
    w.wait().await;
    assert!(!w.desk().v.search_history_open);
    w.key(Key::Char('k'), true, false);
    w.wait().await;
    w.tap(Key::Down);
    w.tap(Key::Enter);
    w.wait().await;
    assert!(!w.desk().v.search_history_open && w.uri() != "spotify:playlist:m_rain", "Enter opens it: {}", w.uri());
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn pointer_and_menus() {
    let mut w = Walk::playing(NORMAL).await;
    w.at(vec2(500., 164.));
    w.wait().await;
    w.save("50-hover-entry");
    w.at(vec2(600., 340.));
    w.wait().await;
    w.save("51-hover-tile");
    w.go(list("m_rain")).await;
    w.at(vec2(600., 382.));
    w.wait().await;
    w.save("52-hover-row");
    // A row under the player does not react to a pointer that is over the player.
    let bar = w.desk().v.floating[0];
    w.at(vec2(bar.left() + 300., bar.top() + 6.));
    w.wait().await;
    w.save("53-pointer-over-player");
    // The menu closes on Esc and keeps the panel open behind it.
    w.desk().v.pane = Pane::Details;
    w.wait().await;
    w.click("More controls");
    w.wait().await;
    w.save("54-player-menu");
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.desk().v.pane == Pane::Details && w.find("Audio output").is_none());
    w.click("More controls");
    w.wait().await;
    w.click("Devices");
    w.wait().await;
    assert!(w.desk().v.pane == Pane::Connect);
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.desk().v.pane == Pane::None);
    // Three thousand rows.
    w.go(Route::item(BAD_HUGE)).await;
    w.at(vec2(800., 500.));
    w.events(&[E::Scroll(vec2(0., -90_000.))]);
    w.wait().await;
    w.save("55-three-thousand");
    // With a menu open, a press on the player reaches the player and not the row behind it.
    let bar = w.desk().v.floating[0];
    w.right_press(vec2(800., 300.));
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Song(..))));
    w.wait().await;
    w.right_press(vec2(bar.left() + 330., bar.center().y));
    w.wait().await;
    assert!(w.desk().v.menu.is_none(), "the menu of a hidden row opened");
    // A playlist in a folder has the menu it has in the column, not the short one of a card.
    w.go(Route::Library("spotify:user:mira:folder:trips".into())).await;
    let tile = w.host.ctx.access_nodes().iter().find(|n| n.rect.left() > 320. && n.rect.height() > 150.).expect("a playlist in the folder").rect.center();
    w.right_press(tile);
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Library(_))));
    // It grows from under the pointer, and flows back there without being in the way.
    for n in 0..4 {
        w.frames(3);
        w.save(&format!("58-folder-menu-{n}"));
    }
    w.wait().await;
    w.save("58-folder-menu");
    w.tap(Key::Escape);
    for n in 4..7 {
        w.frames(3);
        w.save(&format!("58-folder-menu-{n}"));
    }
    w.wait().await;
    assert!(w.desk().v.menu.is_none());
    // The three dots in a row and in the head of a page: the menu covers the button it came from.
    w.go(list("m_rain")).await;
    let dots: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.label == "More options" || n.label == "Song options").map(|n| n.rect).collect();
    let head = *dots.first().expect("three dots in the head");
    w.press(head.center());
    for n in 0..4 {
        w.frames(3);
        w.save(&format!("58-head-menu-{n}"));
    }
    w.wait().await;
    w.save("58-head-menu");
    assert_eq!(w.desk().v.menu_anchor, Some(head));
    // Its submenu comes out of the line, and a choice lets both flow back.
    w.tap(Key::Escape);
    w.wait().await;
    // The big player: a press on the cover plays or pauses, and the song has its menu there.
    w.click("Expand player");
    w.wait().await;
    let art = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Play" || n.label == "Pause").max_by(|a, b| a.rect.height().total_cmp(&b.rect.height())).expect("the cover").rect.center();
    let playing = w.desk().audio.is_playing();
    w.press(art);
    w.wait().await;
    assert_ne!(w.desk().audio.is_playing(), playing);
    w.press(art);
    w.wait().await;
    w.right_press(art);
    w.wait().await;
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Song(..))));
    w.save("59-song-menu");
    w.tap(Key::Escape);
    w.wait().await;
    w.click("More controls");
    w.wait().await;
    w.click("Song options");
    w.wait().await;
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Song(..))), "the same menu without a mouse");
    w.tap(Key::Escape);
    w.wait().await;
    w.tap(Key::Escape);
    w.wait().await;
    w.go(Route::item(BAD_HUGE)).await;
    // The library folds to covers and back, and remembers it.
    w.click("Library width");
    w.wait().await;
    assert!(w.desk().extra.compact && w.desk().v.rail);
    w.save("56-rail");
    w.go(Route::library()).await;
    w.save("56-rail-library");
    w.click("Library width");
    w.wait().await;
    assert!(!w.desk().extra.compact && !w.desk().v.rail);
    // The DJ button is in the player, so its panel opens upwards and stays on screen.
    for i in 0..4 {
        let p = w.desk().dj.anchor.center();
        w.press(p);
        w.frames(3);
        assert_eq!(w.desk().dj.open, i % 2 == 0, "rapid DJ press {i}");
    }
    w.desk().open_dj();
    for n in 0..4 {
        w.frames(5);
        w.save(&format!("57-dj-opens-{n}"));
    }
    w.wait().await;
    let (b, bar) = (w.desk().dj.bounds, w.desk().v.floating[0]);
    assert!(b.top() >= 0. && b.bottom() <= bar.top() && b.left() >= 0. && b.right() <= 1340., "{b:?}");
    w.save("57-dj");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_inspector_resizes() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    assert!(w.find("Panel width").is_none(), "nothing to drag while it is closed");
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    let usual = w.desk().look.side;
    let drag = |w: &mut Walk, dx: f32| {
        let p = w.find("Panel width").expect("an edge to drag");
        w.at(p);
        w.events(&[E::PointerDown]);
        for n in 1..=12 {
            w.at(p + vec2(dx * n as f32 / 12., 0.))
        }
        w.events(&[E::PointerUp]);
    };
    w.at(w.find("Panel width").unwrap());
    w.wait().await;
    w.save("64-inspector-edge");
    assert!(w.host.ctx.cursor == rust_glass::context::Cursor::ResizeHorizontal);
    let page = w.page();
    drag(&mut w, -60.);
    w.wait().await;
    assert!((w.desk().extra.side_width - (usual + 60.)).abs() < 1.5, "it follows the pointer: {}", w.desk().extra.side_width);
    assert!((page.right() - w.page().right() - 60.).abs() < 1.5, "and the page makes room");
    for (dx, width, name) in [(-900., 420., "wide"), (900., 280., "narrow")] {
        drag(&mut w, dx);
        w.wait().await;
        assert_eq!(w.desk().extra.side_width, width, "{name}");
        for (pane, tag) in [(Pane::Queue, "queue"), (Pane::Lyrics, "lyrics"), (Pane::Details, "details"), (Pane::Connect, "devices")] {
            w.desk().v.pane = pane;
            w.wait().await;
            w.save(&format!("65-inspector-{name}-{tag}"));
        }
        w.desk().v.pane = Pane::Queue;
        w.wait().await;
    }
    let edge = w.node("Panel width").expect("an edge").id;
    w.host.ctx.set_focus(Some(edge));
    for (key, width) in [(Key::Left, 300.), (Key::Right, 280.), (Key::Right, 280.)] {
        w.tap(key);
        w.frames(2);
        assert_eq!(w.desk().extra.side_width, width, "{key:?}");
    }
    // The library next to it can still be as wide as the page allows.
    w.host.ctx.set_focus(None);
    drag(&mut w, -900.);
    w.wait().await;
    w.pull(1200.).await;
    assert!((w.page().width() - 420.).abs() < 1.5, "the page keeps its share: {:?}", w.page());
    w.save("66-inspector-and-library");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_card_is_dragged_to_the_library() {
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "sp")] {
        for fold in [false, true] {
            let mut w = Walk::playing(NORMAL).await;
            w.app.0.set_skin(&mut w.host.ctx, skin);
            w.desk().extra.compact = fold;
            w.go(Route::home()).await;
            let card = w.find("Daily Mix 2").expect("a card");
            let has = |w: &mut Walk| w.desk().library().iter().any(|i| i.name == "Daily Mix 2");
            assert!(!has(&mut w));
            let go = |w: &mut Walk, from: Vec2, to: Vec2| {
                for n in 1..=16 {
                    w.at(from + (to - from) * (n as f32 / 16.));
                }
                w.frames(30);
            };
            // Let go of on the page, it does nothing, and it does not open either.
            w.at(card);
            w.events(&[E::PointerDown]);
            go(&mut w, card, card + vec2(90., 40.));
            w.save(&format!("67-card-{tag}-{fold}-drag"));
            w.events(&[E::PointerUp]);
            w.wait().await;
            assert!(!has(&mut w) && w.desk().route == Route::home(), "{tag}: {:?}", w.desk().route);
            // The row stays where it was: a drag moves the card and not what it lies in.
            assert_eq!(w.find("Daily Mix 2"), Some(card), "{tag}");
            let shelf = vec2(40., 420.);
            w.at(card);
            w.events(&[E::PointerDown]);
            go(&mut w, card, shelf);
            w.save(&format!("67-card-{tag}-{fold}-over"));
            w.events(&[E::PointerUp]);
            w.frames(6);
            w.save(&format!("67-card-{tag}-{fold}-dropped"));
            // The made-up Spotify refuses it a moment later, and it goes again.
            assert!(has(&mut w) && w.desk().route == Route::home(), "{tag}: it is in the library");
            w.wait().await;
            w.click("Daily Mix 3");
            w.wait().await;
            assert!(w.desk().route != Route::home(), "{tag}: a click still opens a card");
        }
    }
    css::set_skin(Skin::Glass);
}
/// What the other two themes can do with the panel on the right and with cards, in Music.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_sheet_resizes_and_cards_are_dragged() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(Route::item("spotify:artist:juno")).await;
    assert!(w.find("Panel width").is_none(), "nothing to drag while it is closed");
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    let drag = |w: &mut Walk, dx: f32| {
        let p = w.find("Panel width").expect("an edge to drag");
        w.at(p);
        w.events(&[E::PointerDown]);
        for n in 1..=12 {
            w.at(p + vec2(dx * n as f32 / 12., 0.))
        }
        w.events(&[E::PointerUp]);
    };
    assert_eq!(w.desk().v.apple.sheet, 1496. - 276.);
    w.at(w.find("Panel width").unwrap());
    w.wait().await;
    w.save("am-98-sheet-edge");
    assert!(w.host.ctx.cursor == rust_glass::context::Cursor::ResizeHorizontal);
    for (dx, width, name) in [(-60., 336., "some"), (-900., 420., "wide"), (900., 276., "usual")] {
        drag(&mut w, dx);
        w.wait().await;
        assert!((w.desk().extra.side_width - width).abs() < 1.5, "{name}: {}", w.desk().extra.side_width);
        assert!((w.desk().v.apple.sheet - (1496. - width)).abs() < 1.5, "{name}");
        for (route, tag) in [(Route::item("spotify:artist:juno"), "artist"), (list("m_rain"), "list"), (Route::home(), "home"), (apple::Place::Albums.route(), "albums")] {
            w.go(route).await;
            w.save(&format!("am-98-sheet-{name}-{tag}"));
        }
        w.desk().v.pane = Pane::Lyrics;
        w.wait().await;
        w.save(&format!("am-98-sheet-{name}-lyrics"));
        w.desk().v.pane = Pane::Queue;
        w.wait().await;
    }
    // A window without room for a wider one keeps the usual width.
    drag(&mut w, -900.);
    let mut small = Walk::playing(SMALL).await;
    small.app.0.set_skin(&mut small.host.ctx, Skin::Apple);
    small.desk().extra.side_width = 420.;
    small.go(Route::home()).await;
    small.desk().v.pane = Pane::Queue;
    small.wait().await;
    assert_eq!(small.desk().v.apple.sheet, SMALL.0 as f32 - 276.);
    small.save("am-98-sheet-small");
    drop(small);

    w.desk().v.pane = Pane::None;
    w.go(Route::home()).await;
    w.scroll_to("Daily Mix 2", 450.).await;
    let card = w.find("Daily Mix 2").expect("a card");
    let has = |w: &mut Walk| w.desk().library().iter().any(|i| i.name == "Daily Mix 2");
    assert!(!has(&mut w));
    for (to, name) in [(card + vec2(90., 40.), "page"), (vec2(100., 420.), "side")] {
        w.at(card);
        w.events(&[E::PointerDown]);
        for n in 1..=16 {
            w.at(card + (to - card) * (n as f32 / 16.));
        }
        w.frames(30);
        w.save(&format!("am-98-card-{name}"));
        w.events(&[E::PointerUp]);
        w.frames(6);
        assert!(has(&mut w) == (name == "side") && w.desk().route == Route::home(), "{name}");
        w.wait().await;
    }
    w.click("Daily Mix 3");
    w.wait().await;
    assert!(w.desk().route != Route::home(), "a click still opens a card");
    css::set_skin(Skin::Glass);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_page_under_the_lyrics_does_not_come_back() {
    for (skin, tag) in [(Skin::Spotify, "sp"), (Skin::Glass, "glass"), (Skin::Apple, "am")] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        for back in [false, true] {
            w.go(Route::home()).await;
            w.go(list("m_rain")).await;
            if skin == Skin::Spotify {
                w.desk().v.pane = Pane::Lyrics
            } else {
                w.desk().v.expanded = true
            }
            w.wait().await;
            w.save(&format!("71-covered-{tag}-{back}-0"));
            if back {
                w.desk().history_back()
            } else {
                w.desk().navigate_side(Route::home(), 0)
            }
            assert!(w.desk().v.prev_route.is_none() && w.desk().v.prev_page.is_none(), "{tag} {back}");
            for n in 1..=6 {
                w.frames(2);
                w.save(&format!("71-covered-{tag}-{back}-{n}"));
            }
            w.wait().await;
            assert!(w.desk().route == Route::home() && !w.desk().v.expanded && w.desk().v.pane != Pane::Lyrics);
        }
        if skin == Skin::Apple {
            continue;
        }
        // One that is in sight still goes as it did.
        w.go(list("m_rain")).await;
        w.desk().navigate_side(Route::home(), 0);
        assert!(w.desk().v.prev_route == Some(list("m_rain")), "{tag}");
        w.wait().await;
    }
    css::set_skin(Skin::Glass);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_library_resizes() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    let usual = w.desk().look.side;
    w.at(w.find("Library width").expect("an edge to drag"));
    w.wait().await;
    w.save("64-library-edge");
    assert!(w.host.ctx.cursor == rust_glass::context::Cursor::ResizeHorizontal);
    w.pull(140.).await;
    assert_eq!(w.desk().extra.library_width, usual + 140., "it follows the pointer");
    w.save("65-library-wider");
    w.pull(1200.).await;
    assert_eq!(w.page().width(), 420., "and leaves the page its share");
    w.pull(-1200.).await;
    assert!(w.desk().extra.compact && w.desk().v.rail, "far to the left it folds to covers");
    w.pull(60.).await;
    assert!(w.desk().extra.compact, "a nudge is not enough to open it");
    w.pull(160.).await;
    assert!(!w.desk().extra.compact && w.desk().extra.library_width == 280.);
    // Folded there is nothing but places and covers. A press on the edge opens it as wide as it was.
    w.desk().extra.library_width = 360.;
    w.wait().await;
    w.click("Library width");
    w.wait().await;
    assert!(w.desk().v.rail && ["Search in Library", "Playlists", "Podcasts"].iter().all(|n| w.find(n).is_none()));
    w.at(w.find("Library width").expect("an edge to press"));
    w.wait().await;
    w.save("66-library-folded");
    w.click("Library width");
    w.wait().await;
    assert!(!w.desk().v.rail && w.desk().extra.library_width == 360.);
    // The same without a mouse.
    w.desk().extra.library_width = 280.;
    w.wait().await;
    let edge = w.node("Library width").expect("an edge").id;
    w.host.ctx.set_focus(Some(edge));
    for (key, compact, width) in [(Key::Right, false, 300.), (Key::Left, false, 280.), (Key::Left, true, 280.), (Key::Right, false, 280.)] {
        w.tap(key);
        w.frames(2);
        assert_eq!((w.desk().extra.compact, w.desk().extra.library_width), (compact, width), "{key:?}");
    }
    // With a side panel the page still keeps its share.
    let mut w = Walk::playing((1100, 700)).await;
    w.desk().v.pane = Pane::Queue;
    w.desk().extra.library_width = 420.;
    w.wait().await;
    w.pull(200.).await;
    assert!(w.page().width() >= 420., "{:?}", w.page());
    w.save("66-library-and-queue");
    // A small window folds it by itself. It opens there too, but that is not what a wide one remembers.
    let mut w = Walk::playing(SMALL).await;
    w.desk().extra.library_width = 450.;
    assert!(w.desk().v.rail);
    w.click("Library width");
    w.wait().await;
    assert!(!w.desk().v.rail && w.find("Profile and settings").is_some() && w.page().width() >= 420.);
    assert_eq!(w.desk().extra.library_width, 450.);
    w.save("67-small-library");
    w.tap(Key::Char('q'));
    w.wait().await;
    assert!(w.desk().v.rail && w.find("Library width").is_none(), "the queue takes the room, so there is nothing to drag");
    w.tap(Key::Char('q'));
    w.wait().await;
    w.click("Library width");
    w.wait().await;
    assert!(w.desk().v.rail && !w.desk().extra.compact);
    // A tile that never has room for it keeps the way to Settings and back above the page.
    let mut w = Walk::playing((632, 900)).await;
    assert!(w.find("Library width").is_none());
    w.click("Profile and settings");
    w.wait().await;
    assert_eq!(w.desk().route, Route::Settings);
    w.save("67-narrow-tile");
    w.click("Back");
    w.wait().await;
    assert_eq!(w.desk().route, Route::home());
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_library_sorts_and_searches() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    let pins = ["Liked Songs", "Your Episodes", "Дорога домой"];
    let lower = |names: &[String]| names.iter().map(|n| n.to_lowercase()).collect::<Vec<_>>();
    let recent = w.shelf();
    assert_eq!(&recent[..5], [pins[0], pins[1], pins[2], "Long Way Down to Water", "Rain on the window"], "what plays comes first, then what played last");
    w.click("Sort and view");
    w.wait().await;
    w.save("68-library-menu");
    w.click("Alphabetical");
    w.wait().await;
    let names = w.shelf();
    assert_eq!(names[..3], pins, "pins stay on top");
    assert!(lower(&names[3..]).is_sorted(), "{names:?}");
    w.click("Creator");
    w.wait().await;
    assert_eq!(&w.shelf()[3..5], ["Kitchen radio", "Новый плейлист"], "your own come first");
    w.click("Recently added");
    w.wait().await;
    assert_ne!(w.shelf(), recent);
    // The menu stays open, so views can be compared.
    for (n, view) in ["Compact list", "Compact grid", "Default grid", "Default list"].into_iter().enumerate() {
        w.click(view);
        w.wait().await;
        assert_eq!(w.shelf()[..3], pins, "{view}");
        w.save(&format!("68-library-view-{n}"));
    }
    w.click("Recents");
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.find("Alphabetical").is_none() && w.shelf() == recent);
    // Covers alone are walked with four arrows, and wrap to more in a line when there is room.
    w.desk().extra.library_view = LibraryView::CompactGrid;
    w.desk().extra.library_width = 520.;
    w.wait().await;
    w.save("69-wide-compact-grid");
    let top = w.host.ctx.access_nodes().iter().find(|n| n.label == pins[0] && n.rect.left() < 320.).expect("the first cover").id;
    w.host.ctx.set_focus(Some(top));
    for (key, at) in [(Key::Right, 1), (Key::Down, 7), (Key::Left, 6), (Key::Up, 0)] {
        w.tap(key);
        w.frames(2);
        assert_eq!(w.desk().v.shelf_row, at, "{key:?}");
    }
    w.desk().extra.library_view = LibraryView::Grid;
    w.wait().await;
    w.save("69-wide-grid");
    // The search of the library leaves the page alone, and stays while its matches are opened.
    w.desk().extra.library_view = LibraryView::List;
    w.desk().extra.library_width = 0.;
    w.wait().await;
    w.click("Search in Library");
    w.wait().await;
    w.text("vera");
    w.wait().await;
    assert_eq!(w.uri(), "spotify:playlist:m_rain", "it does not search Spotify");
    assert_eq!(w.shelf(), ["Long Way Down to Water", "Vera Lund"], "names and creators match");
    w.save("69-library-search");
    let p = w.host.ctx.access_nodes().iter().find(|n| n.label == "Vera Lund" && n.rect.right() < 320.).expect("a match").rect.center();
    w.press(p);
    w.wait().await;
    assert_eq!((w.uri().as_str(), w.shelf().len()), ("spotify:artist:vera", 2));
    // Folded there is no field, so nothing may stay filtered by it.
    w.click("Library width");
    w.wait().await;
    assert!(w.desk().found(false).is_some_and(|f| f.len() > 10));
    w.click("Library width");
    w.wait().await;
    // Closed and opened again it starts empty.
    w.click("Cancel search");
    w.wait().await;
    w.click("Search in Library");
    w.wait().await;
    // Playing an entry moves it to the front of Recents.
    w.tap(Key::Escape);
    w.wait().await;
    assert!(!w.desk().v.library_search && w.shelf() == recent, "Esc shows everything again");
    w.play("mikro", 0, 1_000, false).await;
    assert_eq!(w.shelf()[3], "Études for Small Rooms");
    // Spotify learns that later, so a load in between must not undo it. A like brings one, for example.
    w.desk().reload(Route::library());
    w.wait().await;
    assert_eq!(w.shelf()[3], "Études for Small Rooms");
    // On its page nothing moves away from under the pointer. The next visit has it in front.
    let tiles = |w: &Walk| {
        let mut at: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.rect.left() > 330. && n.rect.height() > 150.).map(|n| (n.rect.top() as i32, n.rect.left() as i32, n.label.clone())).collect();
        at.sort();
        at.into_iter().map(|n| n.2).collect::<Vec<_>>()
    };
    w.go(Route::library()).await;
    let before = tiles(&w);
    assert_eq!(before[3], "Études for Small Rooms");
    w.save("69-library-page");
    w.play("water", 0, 1_000, false).await;
    assert_eq!((w.shelf()[3].as_str(), tiles(&w)), ("Long Way Down to Water", before), "the column moves, the page does not");
    w.go(list("m_rain")).await;
    w.go(Route::library()).await;
    assert_eq!(tiles(&w)[3], "Long Way Down to Water");
    // What was just saved is the latest of all, before Spotify has answered.
    let new = LibraryItem { uri: "spotify:album:lime".into(), name: "LOOP 04".into(), kind: LibraryKind::Album, ..Default::default() };
    w.app.0.change(&mut w.host.ctx, crate::changes::Change::Save(new, true));
    w.events(&[]);
    assert_eq!(w.shelf()[3], "LOOP 04");
    w.wait().await;
    // Lists in folders are found, and only once.
    w.click("Search in Library");
    w.text("rain");
    w.wait().await;
    assert_eq!(w.shelf().iter().filter(|n| *n == "Rain on the window").count(), 1);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn zoom_by_keys() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(list("m_rain")).await;
    for (key, scale) in [('+', 1.1), ('=', 1.2), ('+', 1.3), ('+', 1.3)] {
        w.key(Key::Char(key), true, key == '+');
        w.frames(2);
        assert_eq!(w.host.ctx.pixels_per_point, scale);
    }
    w.wait().await;
    w.save("76-zoom-in");
    // It works while something is typed, and types nothing.
    w.key(Key::Char('0'), true, false);
    w.wait().await;
    assert_eq!(w.host.ctx.pixels_per_point, 1.);
    w.click("Search");
    for _ in 0..4 {
        w.key(Key::Char('-'), true, false);
    }
    w.frames(2);
    assert_eq!((w.host.ctx.pixels_per_point, w.desk().v.query.as_str()), (0.7, ""), "and stops at the smallest size");
    w.tap(Key::Escape);
    w.wait().await;
    w.save("77-zoom-out");
    // What an older version saved is as small as it gets, and one press leads away from it.
    w.desk().extra.zoom = -5;
    w.frames(2);
    assert_eq!(w.host.ctx.pixels_per_point, 0.7);
    w.key(Key::Char('+'), true, true);
    w.frames(2);
    assert_eq!(w.host.ctx.pixels_per_point, 0.8);
    // Another step would leave less than the smallest window.
    let mut w = Walk::playing((900, 640)).await;
    for scale in [1.1, 1.1] {
        w.key(Key::Char('+'), true, true);
        w.frames(2);
        assert_eq!(w.host.ctx.pixels_per_point, scale);
    }
    assert!(w.host.ctx.screen.width() >= MIN_SIZE.0 && w.host.ctx.screen.height() >= MIN_SIZE.1);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn keyboard_alone() {
    let mut w = Walk::playing(NORMAL).await;
    // Past the buttons, the places and the kinds to the list, which is one stop.
    let names: HashSet<String> = w.desk().library().iter().map(|i| i.name.clone()).filter(|n| n != "Liked Songs").collect();
    let mut stops = 0;
    while !names.contains(&w.on()) {
        w.tap(Key::Tab);
        w.frames(1);
        stops += 1;
        assert!(stops < 40, "Tab never gets to the list");
    }
    for _ in 0..16 {
        w.tap(Key::Down);
        w.frames(2);
    }
    w.wait().await;
    w.save("60-list-by-key");
    w.tap(Key::Enter);
    w.wait().await;
    assert!(w.uri().starts_with("spotify:"), "Enter opens the entry");
    for _ in 0..6 {
        w.tap(Key::Tab);
    }
    w.wait().await;
    w.save("61-tab-in-page");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_song_in_the_history_pauses() {
    let mut w = Walk::new(NORMAL).await;
    w.play("water", 1, 74_000, false).await;
    w.go(Route::Recents(0)).await;
    w.save("62-recents-playing");
    // The song is there three times. The pointer wakes only the one below it.
    let song = |w: &Walk, n: usize| w.host.ctx.access_nodes().iter().filter(|n| n.label == "Long Way Down to Water" && n.rect.left() > 320. && n.rect.height() > 50.).nth(n).expect("the song and its album").rect;
    let last = song(&w, 0);
    w.at(vec2(last.right() - 28., last.center().y));
    w.wait().await;
    w.save("63-recents-hover");
    let list = w.desk().audio.context_uri.clone();
    w.press(vec2(last.right() - 28., last.center().y));
    w.wait().await;
    let audio = w.desk().audio.clone();
    assert!(audio.paused && audio.context_uri == list, "the button says Pause");
    w.press(vec2(last.right() - 28., last.center().y));
    w.wait().await;
    assert!(w.desk().audio.is_playing() && w.desk().audio.context_uri == list && w.desk().audio.position_ms > 70_000);
}
/// Fast and out-of-order input. Nothing here waits for motion or loading to finish.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn impatient() {
    let mut w = Walk::new(NORMAL).await;
    w.play("water", 0, 1_000, false).await;
    for n in 0..6 {
        w.click("Next");
        if n == 3 {
            w.frames(5);
            w.save("70-cover-turns");
        }
    }
    w.wait().await;
    assert_eq!(w.desk().audio.now_playing.as_ref().map(|t| t.uri.as_str()), Some("spotify:track:water6"), "six presses, six songs");
    // Panels, faster than they open.
    for key in ['q', 'l', 'q', 'q', 'l', 'l', 'q'] {
        w.tap(Key::Char(key));
    }
    assert!(w.desk().v.pane == Pane::Queue, "the last key wins");
    w.wait().await;
    w.tap(Key::Escape);
    assert!(w.desk().v.pane == Pane::None);
    // Pages, before the previous one has loaded.
    for r in ["spotify:album:oda", "spotify:artist:teo", "spotify:playlist:m_gym"] {
        w.desk().go(Route::item(r));
        w.frames(1);
    }
    w.desk().history_back();
    w.frames(1);
    w.desk().history_back();
    w.desk().history_forward();
    w.wait().await;
    assert_eq!(w.uri(), "spotify:artist:teo");
    // The cover flies from the card to the head, there and back, also when interrupted.
    w.go(Route::home()).await;
    w.click("Daily Mix 3");
    w.frames(6);
    w.save("71-cover-flies");
    w.desk().history_back();
    w.frames(4);
    w.save("72-cover-returns");
    w.desk().history_forward();
    w.wait().await;
    w.save("73-cover-landed");
    assert!(w.desk().v.cover_morph.is_none(), "the flight ends");
    // An artist is square in the top grid and a circle on the page.
    w.go(Route::home()).await;
    let tile = w.host.ctx.access_nodes().iter().find(|n| n.label == "Juno Vale" && n.rect.left() > 320.).expect("an artist in the grid").rect.center();
    w.press(tile);
    w.frames(5);
    w.save("75-artist-flies");
    w.wait().await;
    // A query typed letter by letter, replaced and submitted before any answer.
    w.key(Key::Char('k'), true, false);
    for s in ["н", "о", "ч", "ь"] {
        w.text(s);
    }
    w.key(Key::Char('a'), true, false);
    w.text("glass");
    w.tap(Key::Enter);
    assert_eq!(w.desk().route, Route::Search("glass".into()), "at once, not after the pause in typing");
    w.wait().await;
    assert_eq!(w.desk().route, Route::Search("glass".into()));
    // The big player in and out.
    for _ in 0..3 {
        w.tap(Key::F(11));
        w.frames(4);
    }
    for _ in 0..3 {
        w.tap(Key::Escape);
    }
    w.wait().await;
    assert!(!w.desk().v.expanded);
    w.save("74-after-all");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn tuner_changes_the_layout_while_it_runs() {
    let mut w = Walk::playing(NORMAL).await;
    assert!(w.find("Glass blur").is_none(), "closed until asked for");
    w.key(Key::Char('t'), true, true);
    w.wait().await;
    w.save("80-tuner");
    let row = w.find("Row height").expect("a named slider");
    w.at(row);
    w.events(&[E::PointerDown]);
    w.at(row + vec2(60., 0.));
    w.events(&[E::PointerUp]);
    w.wait().await;
    assert!(w.desk().look.row > Look::default().row);
    w.click("Reset");
    w.frames(2);
    assert_eq!(w.desk().look, Look::default());
    // The far ends of the sliders still give a usable window.
    w.key(Key::Char('t'), true, true);
    w.desk().look = Look { side: 240., gap: 28., row: 64., card: 260., radius: 40., ..Default::default() };
    w.go(list("m_rain")).await;
    w.save("81-loose");
    w.desk().look = Look { side: 420., gap: 4., row: 38., card: 120., radius: 8., ..Default::default() };
    w.go(Route::home()).await;
    w.save("82-tight");
}
/// The profile header darkens from the first scroll and shows no gaps around the sticky bar.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn profile_looks_the_same_at_every_size() {
    for size in [(1800, 1000), NORMAL, (1100, 800), (900, 760)] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
        w.go(Route::User("spotify:user:loop".into())).await;
        let tag = format!("profile-{}", size.0);
        w.save(&tag);
        // The colored part ends below the picture and above the buttons.
        let (_, art) = w.desk().v.hero_current.clone().expect("a picture");
        let button = w.node("Follow").expect("a button to follow").rect;
        assert!(button.top() > art.bottom() + 22., "{size:?}: {art:?} {button:?}");
        assert_eq!(art.left(), button.left(), "{size:?}");
        w.at(button.center());
        w.frames(30);
        w.save(&format!("{tag}-hover"));
        w.press(button.center());
        w.frames(4);
        w.save(&format!("{tag}-press"));
        w.wait().await;
        // Longer words, and a profile that is followed.
        i18n::set(i18n::Language::Russian);
        let route = w.desk().route.clone();
        let Some(Page::User(mut p)) = w.desk().pages.get(&route).map(|p| (**p).clone()) else { panic!("no profile") };
        p.is_following = true;
        p.following = 1;
        w.desk().pages.insert(route, Arc::new(Page::User(p)));
        w.wait().await;
        w.save(&format!("{tag}-followed"));
        assert!(w.find("Уже подписаны").is_some());
        i18n::set(i18n::Language::English);
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_library_header() {
    let mut w = Walk::playing(NORMAL).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.desk().extra.library_width = 360.;
    w.at(vec2(900., 500.));
    w.wait().await;
    w.save("lib-0-rest");
    let title = w.find("Collapse Your Library").expect("the name of the library");
    w.at(title + vec2(0., 300.));
    for n in 1..=4 {
        w.frames(5);
        w.save(&format!("lib-1-near-{n}"));
    }
    w.at(title);
    w.frames(40);
    w.save("lib-2-fold-hover");
    w.click("Create");
    w.frames(40);
    w.save("lib-3-create");
    w.tap(Key::Escape);
    w.wait().await;
    w.click("Sort and view");
    w.wait().await;
    w.save("lib-4-sort");
    w.tap(Key::Escape);
    w.wait().await;
    w.click("Expand Your Library");
    w.wait().await;
    assert_eq!(w.desk().route, Route::library());
    w.save("lib-5-whole");
    w.click("Collapse Your Library");
    w.wait().await;
    assert!(w.desk().v.rail);
    w.at(vec2(900., 500.));
    w.frames(40);
    w.save("lib-6-rail");
    let open = w.find("Open library").expect("the way back");
    w.at(open);
    w.frames(40);
    w.save("lib-7-rail-hover");
    w.press(open);
    w.wait().await;
    assert!(!w.desk().v.rail);
    i18n::set(i18n::Language::Russian);
    w.at(title);
    w.wait().await;
    w.save("lib-8-russian");
    w.desk().extra.library_width = 320.;
    w.wait().await;
    w.save("lib-8-russian-320");
    i18n::set(i18n::Language::English);
    // In the narrowest column the words give way to the icons.
    w.desk().extra.library_width = 280.;
    w.at(title);
    w.wait().await;
    w.save("lib-8-narrow");
    assert!(w.find("Create playlist or folder").is_some() || w.find("Create").is_some());
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn profile_header_covers_the_page() {
    let mut w = Walk::playing(NORMAL).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.go(Route::User("spotify:user:mira".into())).await;
    w.save("prof-0-top");
    w.at(vec2(900., 500.));
    for (n, y) in [18., 32., 31., 30., 30.].into_iter().enumerate() {
        w.events(&[E::Scroll(vec2(0., -y))]);
        w.wait().await;
        w.save(&format!("prof-{}-scroll", n + 1));
    }
    assert!(w.desk().v.page_scroll > 100., "scrolled: {}", w.desk().v.page_scroll);
}
/// The menu of another listener has what Spotify offers there, in that order, and blocking asks first.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_person() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.go(Route::User("spotify:user:loop".into())).await;
    w.desk().v.people.insert("loop".into(), Person { hidden: Some(false), blocked: false, known: true });
    w.wait().await;
    w.click("More options");
    w.wait().await;
    w.save("am-person-menu");
    menu_order(&w, "a listener", &["Follow", "Hide their activity", "Block", "Report", "Copy link to profile"]);
    w.click("Block");
    w.wait().await;
    w.save("am-person-block");
    assert!(matches!(w.desk().v.menu, Some(menus::Menu::Block(..))));
    w.click("Cancel");
    w.wait().await;
    assert!(!w.desk().v.people["loop"].blocked);
    // Known as hidden and blocked.
    w.desk().v.people.insert("loop".into(), Person { hidden: Some(true), blocked: true, known: true });
    w.click("More options");
    w.wait().await;
    menu_order(&w, "a blocked listener", &["Follow", "Show their activity", "Unblock", "Report", "Copy link to profile"]);
    w.tap(Key::Escape);
    w.wait().await;
    // The search in a menu has the corner of the menu.
    w.go(Route::item("spotify:album:water")).await;
    let row = w.find("Low Sun").expect("a song");
    w.right_press(row);
    w.wait().await;
    w.click("Add to playlist");
    w.wait().await;
    w.save("am-person-pick");
}
/// Two lines timed to overlap are drawn and animated together as two voices.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn two_voices_are_sung_together() {
    let mut w = Walk::playing(NORMAL).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    let uri = w.desk().audio.now_playing.as_ref().unwrap().uri.clone();
    let line = |start_ms: u64, end_ms: u64, words: &str| lyrics::LyricLine {
        start_ms,
        end_ms: Some(end_ms),
        words: words.into(),
        ..Default::default()
    };
    let page = lyrics::Lyrics {
        sync_type: "LINE_SYNCED".into(),
        lines: vec![
            line(6_000, 10_000, "I will follow the river"),
            line(7_500, 11_500, "Follow the river home"),
            line(12_000, 15_000, "And the lights are calling"),
        ],
        provider_display_name: Some("Rustify fixtures".into()),
        ..Default::default()
    };
    w.desk().pages.insert(Route::Lyrics(uri.clone()), Arc::new(Page::Lyrics(page)));
    w.desk().extra.lyric_mode = LyricMode::Fill;
    w.desk().v.pane = Pane::Lyrics;
    for (n, ms) in [6_500, 8_000, 9_500, 11_000, 12_500].into_iter().enumerate() {
        w.desk().player.seek_ms(ms);
        w.wait().await;
        w.save(&format!("duet-{n}-{ms}"));
    }
}
/// What people see on Full HD, QHD and 4K without scaling, in a full screen window.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn every_monitor() {
    for (size, tag) in [((1920, 1080), "full-hd"), ((2560, 1440), "qhd"), ((3840, 2160), "4k")] {
        let mut w = Walk::scaled(size, USUAL * display_scale(size.1 as f32)).await;
        w.play("water", 1, 74_000, true).await;
        w.go(Route::home()).await;
        w.save(&format!("78-{tag}-home"));
        w.go(list("m_road")).await;
        w.save(&format!("78-{tag}-playlist"));
    }
}
/// Plays noise and a few tones under the cover of an album: the songs of the fixture are silent,
/// and nothing but sound moves the bars.
async fn play_sound(w: &mut Walk, album: &str) {
    let uri = "spotify:local:sound";
    let path = local_files::registry_path().with_file_name("sound.wav");
    let (rate, len) = (44_100u32, 44_100 * 300u32);
    let mut wav = Vec::with_capacity(len as usize * 2 + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend((len * 2 + 36).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend([rate, rate * 2].map(u32::to_le_bytes).concat());
    wav.extend_from_slice(b"\x02\0\x10\0data");
    wav.extend((len * 2).to_le_bytes());
    let (mut seed, mut low) = (1u32, 0f32);
    for n in 0..len {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = seed as f32 / u32::MAX as f32 - 0.5;
        low = low * 0.985 + noise * 0.05;
        let t = n as f64 / rate as f64;
        let tones: f64 = [(55., 0.2), (110., 0.12), (330., 0.05), (880., 0.03), (2_640., 0.012)].map(|(hz, k)| k * (t * hz * std::f64::consts::TAU).sin()).iter().sum();
        wav.extend((((low + noise * 0.03 + tones as f32) * 24_000.) as i16).to_le_bytes());
    }
    std::fs::write(&path, wav).expect("a profile to write to");
    let r = Route::item(&format!("spotify:album:{album}"));
    w.desk().ensure(&r);
    w.wait().await;
    let page = w.desk().pages[&r].clone();
    let mut track = page.playback().expect("a playable page").2[1].clone();
    (track.uri, track.duration_ms) = (uri.into(), len as u64 * 1000 / rate as u64);
    let file = local_files::LocalFile { uri: uri.into(), path, title: track.title.clone(), artist: String::new(), album: String::new(), duration_ms: track.duration_ms, playable: true, disk: None };
    local_files::save_registry(&[file]).expect("a profile to write to");
    w.desk().start("Sound", uri, &[track], 0);
    w.wait().await;
    assert!(w.desk().audio.is_playing(), "{:?}", w.desk().audio.error);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn player_bar_columns() {
    struct Bar(Desk, ImageId, f32);
    impl App for Bar {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            background(ctx, self.1, 0x8056fa);
            let small = self.2 < playback::SMALL_BAR;
            let a = rect(8., 8., self.2, if small { 104. } else { 84. });
            Panel::new("bar", a).padding(0.).show(ctx, |ui| self.0.player_bar(ui, a, small));
        }
    }
    let Walk { mut host, app: Demo(desk, glow, _), out, .. } = Walk::new((1060, 540)).await;
    let mut bar = Bar(desk, glow, 0.);
    for (case, title, second) in [
        ("artists", "8 миля", "VILLIAN"),
        ("long", "8 миля — a very long title with a featured artist and a remix", "The very long second artist name"),
    ] {
        Arc::make_mut(&mut bar.0.audio).now_playing = Some(Track {
            uri: "spotify:track:fixture".into(), title: title.into(), explicit: true,
            artist_names: "E madk1d".into(),
            artists: ["E madk1d", second].into_iter().map(|name| ArtistRef {
                name: name.into(), uri: format!("spotify:artist:{name}"),
            }).collect(),
            ..Default::default()
        });
        for width in [340, 400, 639, 640, 736, 859, 860, 1040] {
            bar.2 = width as f32;
            host.step(&mut bar, 0.05, &[]);
            let find = |s: &str| host.ctx.access_nodes().iter().find(|n| n.label == s).map(|n| n.rect);
            let heart = find("Add to Liked Songs");
            if width == 340 {
                assert!(heart.is_none());
                continue;
            }
            let heart = heart.expect("heart");
            assert!(heart.right() < find(if width < 640 { "Previous" } else { "Shuffle" }).unwrap().left());
            for label in [title, "E madk1d", second] {
                if let Some(column) = find(label) {
                    assert!(column.right() + 7. <= heart.left(), "{width}: {label}");
                }
            }
            if width == 1040 && case == "artists" {
                assert!((heart.left() - find(second).unwrap().right() - 8.).abs() < 1.);
            }
            let image = image::RgbaImage::from_raw(1060, 540, host.pixels()).unwrap();
            image::imageops::crop_imm(&image, 0, 0, width + 16, 120).to_image()
                .save(out.join(format!("bar-{case}-{width}.png"))).unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn equalizer() {
    let band = |w: &Walk, hz: u32| w.node(&format!("{hz} Hz equalizer")).expect("a band").rect;
    let mut w = Walk::new(NORMAL).await;
    play_sound(&mut w, "water").await;
    w.go(Route::Settings).await;
    w.scroll_to("Equalizer", 110.).await;
    let rest = vec2(330., 40.);
    w.at(rest);
    w.wait().await;
    w.save("90-equalizer-off");
    assert!(w.desk().v.eq.levels.iter().any(|v| *v > 0.3), "the bars move at volume 0");
    w.click("Equalizer");
    w.click("Flat");
    w.wait().await;
    w.click("Bass Booster");
    w.at(rest);
    w.wait().await;
    assert!(w.desk().extra.eq_enabled && w.desk().extra.eq_gains[0] > 0.);
    w.save("91-equalizer-basic");
    // One band by hand: drag, arrows, double click, undo.
    let a = band(&w, 1000);
    w.at(a.center());
    w.wait().await;
    w.save("92-equalizer-hover");
    w.events(&[E::PointerDown]);
    w.at(vec2(a.center().x, a.top() + 30.));
    w.wait().await;
    w.save("93-equalizer-drag");
    w.events(&[E::PointerUp]);
    let gain = w.desk().extra.eq_gains[3];
    assert!(gain > 3., "{gain}");
    // Taken by its point, off its middle, a band stays where it is until the hand moves.
    let mid = a.center().y;
    let at = vec2(a.center().x + 5., mid - gain * (a.height() - 24. - 12.) * 0.5 / 6. + 7.);
    w.at(at);
    w.events(&[E::PointerDown]);
    w.frames(3);
    assert_eq!(w.desk().extra.eq_gains[3], gain);
    w.at(at + vec2(0., 12.));
    w.events(&[E::PointerUp]);
    w.frames(3);
    let moved = w.desk().extra.eq_gains[3];
    assert!((gain - moved - 1.).abs() < 0.25, "12 points are about one decibel: {gain} {moved}");
    w.wait().await;
    let gain = moved;
    let id = w.node("1000 Hz equalizer").expect("a band").id;
    w.host.ctx.set_focus(Some(id));
    w.tap(Key::Down);
    assert!((w.desk().extra.eq_gains[3] - gain).abs() <= 0.51 && w.desk().extra.eq_gains[3] < gain);
    w.wait().await;
    w.press(a.center() + vec2(0., 30.));
    w.press(a.center() + vec2(0., 30.));
    w.frames(2);
    assert_eq!(w.desk().extra.eq_gains[3], 0., "a double click resets");
    w.click("Undo");
    w.frames(2);
    assert_ne!(w.desk().extra.eq_gains[3], 0.);
    // Pro, with the preamp by hand and a name.
    w.click("Pro");
    w.wait().await;
    for (hz, dy) in [(30, -50.), (95, 24.), (250, -14.), (630, 40.), (4800, -36.), (8000, 60.)] {
        let p = band(&w, hz).center() + vec2(0., dy);
        w.press(p);
        w.frames(2);
    }
    w.click("Auto preamp");
    w.at(rest);
    w.wait().await;
    w.save("94-equalizer-pro");
    w.click("Equalizer");
    w.wait().await;
    w.save("94-equalizer-pro-off");
    w.click("Equalizer");
    w.click("Save as preset");
    w.wait().await;
    w.click("Preset name");
    w.text("Kitchen");
    w.wait().await;
    w.save("95-equalizer-naming");
    w.tap(Key::Enter);
    w.wait().await;
    assert_eq!(w.desk().extra.eq_name.as_deref(), Some("Kitchen"));
    // The response, by pointer and by key.
    w.click("Response");
    w.wait().await;
    let line = w.node("Frequency response").expect("the response").clone();
    w.at(line.rect.center() + vec2(-40., 0.));
    w.wait().await;
    w.save("96-equalizer-response");
    w.click("Equalizer");
    w.wait().await;
    w.save("96-equalizer-response-off");
    w.click("Equalizer");
    w.at(rest);
    w.click("Edit bands");
    w.frames(2);
    w.click("Response");
    w.frames(2);
    w.tap(Key::Tab);
    let mut presses = 0;
    while !w.host.ctx.shows_focus(line.id) {
        w.tap(Key::Tab);
        w.frames(1);
        presses += 1;
        assert!(presses < 80, "Tab never gets to the response");
    }
    w.wait().await;
    let before = w.node("Frequency response").and_then(|n| n.value.clone());
    w.tap(Key::Left);
    w.frames(2);
    assert_ne!(w.node("Frequency response").and_then(|n| n.value.clone()), before);
    w.save("97-equalizer-response-by-key");
    // Paused, the bars rest.
    w.click("Edit bands");
    w.desk().player.send(PlayerCommand::SetPaused(true));
    w.at(rest);
    w.wait().await;
    w.save("98-equalizer-paused");
    // The hardest backdrop there is.
    play_sound(&mut w, "harbor").await;
    w.save("99-equalizer-light-cover");
}
/// The smallest window, and the narrowest card with everything it can hold.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn equalizer_in_small_windows() {
    let mut w = Walk::new(SMALL).await;
    play_sound(&mut w, "harbor").await;
    let extra = &mut w.desk().extra;
    (extra.eq_enabled, extra.eq_preamp, extra.eq_gains) = (true, Some(-3.5), [4.5, -2.5, 0., 1.5, -6., 6.]);
    (extra.eq_preset, extra.eq_effect) = (EQ_CUSTOM, 2);
    w.go(Route::Settings).await;
    w.scroll_to("Equalizer", 60.).await;
    w.save("9a-equalizer-small");
    for (width, tag) in [(856, "narrow"), (760, "narrowest")] {
        let mut w = Walk::new((width, 900)).await;
        play_sound(&mut w, "harbor").await;
        let extra = &mut w.desk().extra;
        (extra.eq_enabled, extra.eq_pro, extra.eq_preamp, extra.eq_gains) = (true, true, Some(-3.5), [4.5, -2.5, 0., 1.5, -5.5, 6.]);
        (extra.eq_detail, extra.eq_preset, extra.eq_effect) = ([-1.5, 3.5, -4.5, 2.5, -3.5, 5.5], EQ_CUSTOM, 2);
        w.desk().v.pane = Pane::Queue;
        w.go(Route::Settings).await;
        w.scroll_to("Equalizer", 60.).await;
        w.click("Save as preset");
        w.frames(2);
        w.click("Preset name");
        w.text("A name of 24 letters, ok");
        w.tap(Key::Enter);
        w.wait().await;
        w.save(&format!("9b-equalizer-{tag}"));
        w.click("Response");
        w.at(vec2(300., 300.));
        w.wait().await;
        w.save(&format!("9c-equalizer-{tag}-response"));
        w.click("Edit bands");
        // Another device plays: there are no samples to show, so there is a way to get them.
        w.desk().player.send(PlayerCommand::SetPaused(true));
        w.wait().await;
        w.desk().extra.no_connect = false;
        let device = crate::connect::DeviceView { id: "tv".into(), name: "Living room".into(), is_active: true, ..Default::default() };
        let cluster = crate::connect::ClusterView { active_device_id: "tv".into(), devices: vec![device], ..Default::default() };
        w.desk().v.connect = crate::connect::ConnectState { enabled: true, connected: true, cluster: Some(cluster), ..Default::default() };
        w.wait().await;
        w.save(&format!("9d-equalizer-{tag}-remote"));
        w.click("Play on Rustify to see the spectrum");
        assert!(w.desk().v.pane == Pane::Connect);
    }
}
/// In Music the settings close the lyrics, which would lie over their switches, and the top of the window is left
/// to macOS, whatever has been scrolled below it. Its own buttons there are not.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn settings_and_the_title_bar() {
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "flat"), (Skin::Apple, "apple")] {
        let mut w = Walk::playing((1496, 939)).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.go(list("m_road")).await;
        let title = |w: &Walk| w.host.ctx.pressable_at_pointer().is_none_or(|o| o <= Order::Content);
        if !chrome::OWN_FRAME {
            // Rows of the page are below the title bar now.
            // Only that of Music begins at the top of the window.
            w.at(vec2(760., if skin == Skin::Apple { 24. } else { 500. }));
            for _ in 0..6 {
                w.events(&[E::Scroll(vec2(0., -80.))]);
            }
            w.wait().await;
            w.at(vec2(760., 24.));
            w.frames(2);
            assert!(w.desk().v.page_scroll > 100., "{tag}: the wheel does not reach the page from the title bar");
            assert!(title(&w), "{tag}: something of the page takes the title bar");
            let song = w.desk().audio.now_playing.clone().expect("a song").uri;
            w.press(vec2(760., 24.));
            w.press(vec2(760., 24.));
            w.wait().await;
            assert_eq!((w.desk().audio.now_playing.clone().expect("a song").uri, &w.desk().route), (song, &list("m_road")), "{tag}: a click went through the title bar");
            if skin == Skin::Apple {
                let back = w.find("Back").expect("a way back");
                assert!(back.y < apple::TOP);
                w.at(back);
                w.frames(2);
                assert!(!title(&w), "a double click on Back would change the window");
            }
        }
        w.desk().v.pane = Pane::Lyrics;
        w.wait().await;
        w.save(&format!("9e-settings-{tag}-lyrics"));
        w.click("Profile and settings");
        w.frames(2);
        if skin != Skin::Apple {
            // There the settings are a page like the others.
            assert!(w.desk().route == Route::Settings);
            continue;
        }
        assert!(w.desk().v.pane == Pane::None, "{tag}: the lyrics are still over the settings");
        let left: rust_glass::animation::Spring = w.host.ctx.get(Id::new("inspector"));
        assert!(left.value < 0.01, "{tag}: they slide away");
        w.wait().await;
        w.save(&format!("9e-settings-{tag}"));
        w.tap(Key::Char('l'));
        w.wait().await;
        assert!(w.desk().route == Route::home() && w.desk().v.pane == Pane::Lyrics, "{tag}: the lyrics open over the settings");
        w.tap(Key::Char('l'));
        w.wait().await;
    }
}
/// The pencil of a device opens a field in its line, in both versions of the interface.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn devices_get_names() {
    use crate::connect::{ClusterView, ConnectState, DeviceKind, DeviceView};
    let label = |w: &Walk, s: &str| w.host.ctx.access_nodes().iter().any(|n| n.label == s);
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "spotify")] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.desk().extra.device_names.clear();
        w.desk().extra.no_connect = false;
        let device = |id: &str, name: &str, kind| DeviceView { id: id.into(), name: name.into(), kind, can_play: true, can_transfer: true, can_be_controlled: true, ..Default::default() };
        let devices = vec![
            DeviceView { is_active: true, ..device("tv", "Living room", DeviceKind::Tv) },
            DeviceView { is_self: true, ..device("me", "Rustify", DeviceKind::Computer) },
            device("id", "9f3c51d2e8a94b7c9f3c51d2e8a94b7c9f3c51d2", DeviceKind::Speaker),
            DeviceView { is_offline: true, ..device("car", "Car", DeviceKind::Automobile) },
        ];
        let cluster = ClusterView { active_device_id: "tv".into(), devices, ..Default::default() };
        w.desk().v.connect = ConnectState { enabled: true, connected: true, local_id: "me".into(), cluster: Some(cluster), ..Default::default() };
        w.desk().v.pane = Pane::Connect;
        w.wait().await;
        w.save(&format!("25-names-{tag}"));
        // The keyboard gets to every pencil, and shows it.
        let line = w.node("9f3c51d2e8a94b7c9f3c51d2e8a94b7c9f3c51d2").unwrap().rect;
        let pencil = |w: &Walk, line: Rect| {
            let all = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Rename");
            all.map(|n| n.rect.center()).find(|p| p.y > line.top() && p.y < line.bottom()).expect("a pencil")
        };
        let id = w.node("9f3c51d2e8a94b7c9f3c51d2e8a94b7c9f3c51d2").unwrap().id;
        w.host.ctx.set_focus(Some(id));
        w.tap(Key::Tab);
        w.frames(40);
        assert_eq!(w.on(), "Rename", "right after the line");
        w.save(&format!("25-names-{tag}-keyboard"));
        w.host.ctx.set_focus(None);
        w.at(line.center());
        w.frames(40);
        w.save(&format!("25-names-{tag}-pencil"));
        let at = pencil(&w, line);
        w.press(at);
        for n in 1..=4 {
            w.frames(9);
            w.save(&format!("25-names-{tag}-opens-{n}"));
        }
        w.wait().await;
        assert!(w.desk().v.editing && label(&w, "Save") && label(&w, "Cancel"));
        // The old name is selected, so typing takes its place.
        w.host.step(&mut w.app, 0.016, &[E::Text("Kitchen".into())]);
        w.wait().await;
        w.save(&format!("25-names-{tag}-typed"));
        w.click("Save");
        w.wait().await;
        assert_eq!(w.desk().extra.device_names.get("id").map(String::as_str), Some("Kitchen"));
        assert!(label(&w, "Kitchen") && !label(&w, "Save"));
        w.at(Vec2::ZERO);
        w.wait().await;
        w.save(&format!("25-names-{tag}-saved"));
        // Escape keeps the name and the panel, and Enter saves. An empty name brings back the usual one.
        let line = w.node("Kitchen").unwrap().rect;
        w.at(line.center());
        w.frames(40);
        let at = pencil(&w, line);
        w.press(at);
        w.wait().await;
        w.host.step(&mut w.app, 0.016, &[E::Text("!".into())]);
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.desk().v.pane == Pane::Connect && label(&w, "Kitchen") && !label(&w, "Save"));
        w.at(line.center());
        w.frames(40);
        let at = pencil(&w, line);
        w.press(at);
        w.wait().await;
        w.tap(Key::Backspace);
        w.wait().await;
        w.save(&format!("25-names-{tag}-empty"));
        w.tap(Key::Enter);
        w.wait().await;
        assert!(w.desk().extra.device_names.is_empty());
    }
    css::set_skin(Skin::Glass);
}
/// The switch below the devices lets Rustify play something else than they do. The song here goes
/// on, and the settings have the same switch.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn devices_play_on_their_own() {
    use crate::connect::{ClusterView, ConnectState, DeviceKind, DeviceView};
    let label = |w: &Walk, s: &str| w.host.ctx.access_nodes().iter().any(|n| n.label == s);
    let (sync, again) = ("Sync with Connect", "Try again");
    for (skin, size, tag) in [(Skin::Glass, NORMAL, "glass"), (Skin::Spotify, NORMAL, "spotify"), (Skin::Apple, NORMAL, "music"), (Skin::Glass, SMALL, "small")] {
        let mut w = Walk::new(size).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.play("water", 1, 74_000, false).await;
        w.desk().extra.no_connect = false;
        let me = w.desk().v.connect.local_id.clone();
        let device = |id: &str, name: &str, kind| DeviceView { id: id.into(), name: name.into(), kind, can_play: true, can_transfer: true, ..Default::default() };
        let devices = vec![DeviceView { is_self: true, ..device(&me, crate::connect::device_name(), DeviceKind::Computer) }, device("phone", "Phone", DeviceKind::Phone), device("tv", "Living room", DeviceKind::Tv)];
        let cluster = ClusterView { active_device_id: me.clone(), devices, ..Default::default() };
        let state = ConnectState { enabled: true, connected: true, local_id: me, cluster: Some(cluster), ..Default::default() };
        w.desk().v.connect = state.clone();
        w.desk().v.pane = Pane::Connect;
        w.wait().await;
        assert!(label(&w, "Phone") && label(&w, "Don't see your device?"));
        w.save(&format!("27-sync-{tag}-on"));
        let place = w.find(sync).expect("a switch");
        w.press(place);
        for n in 1..=4 {
            w.frames(6);
            w.save(&format!("27-sync-{tag}-goes-{n}"));
        }
        w.at(Vec2::ZERO);
        w.wait().await;
        assert!(w.desk().extra.no_connect && !label(&w, "Phone") && !label(&w, "Don't see your device?"));
        assert!(w.desk().audio.is_playing(), "the song here goes on");
        assert_eq!(w.find(sync), Some(place), "the switch stays under the pointer");
        w.save(&format!("27-sync-{tag}-off"));
        // The keyboard turns it on, and the devices are not there at once.
        let id = w.node(sync).unwrap().id;
        w.host.ctx.set_focus(Some(id));
        w.tap(Key::Enter);
        w.wait().await;
        assert!(!w.desk().extra.no_connect && !label(&w, again));
        assert!(w.desk().audio.is_playing(), "and still does");
        w.save(&format!("27-sync-{tag}-connecting"));
        w.host.ctx.set_focus(None);
        w.desk().v.connect = ConnectState { cluster: None, connected: false, status: "Connection timed out".into(), ..state.clone() };
        w.wait().await;
        assert!(label(&w, again));
        w.save(&format!("27-sync-{tag}-failed"));
        // No translation is too long for its line.
        for language in i18n::Language::ALL.into_iter().filter(|_| tag == "small") {
            i18n::set(language);
            for off in [false, true] {
                w.desk().extra.no_connect = off;
                w.wait().await;
                w.save(&format!("27-sync-{tag}-{}-{off}", language.index()));
            }
        }
        i18n::set(i18n::Language::English);
        w.desk().extra.no_connect = false;
        w.desk().v.connect = state;
        w.wait().await;
        assert!(label(&w, "Phone") && !label(&w, again));
        w.desk().v.outputs = Some(["Speakers (Realtek)", "Headphones"].map(|n| (n.to_string(), n.to_string())).into());
        w.desk().v.pane = Pane::AudioOutput;
        w.wait().await;
        w.click("Headphones");
        w.wait().await;
        assert_eq!(w.desk().extra.output.as_deref(), Some("Headphones"));
        w.save(&format!("27-sync-{tag}-output"));
        w.click("System default");
        w.desk().v.pane = Pane::Connect;
        w.wait().await;
        // The settings say the same, whichever of the two is used.
        w.click(sync);
        w.go(Route::Settings).await;
        w.scroll_to("Spotify Connect (beta)", 200.).await;
        w.save(&format!("27-sync-{tag}-settings"));
        w.click("Spotify Connect (beta)");
        w.wait().await;
        assert!(!w.desk().extra.no_connect);
    }
    css::set_skin(Skin::Glass);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn zoom_in_settings() {
    let scale = |w: &Walk| w.host.ctx.pixels_per_point;
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::Settings).await;
    w.scroll_to("100%", 420.).await;
    for (label, expected) in [("120%", 1.2), ("70%", 0.7), ("Spacious zoom", 1.3), ("Dense zoom", 0.7), ("Default zoom", 1.), ("90%", 0.9)] {
        w.scroll_to("100%", 300.).await;
        w.click(label);
        w.wait().await;
        assert_eq!(scale(&w), expected, "{label}");
    }
    w.click("Reset zoom level");
    w.wait().await;
    assert_eq!((scale(&w), w.desk().extra.zoom), (1., 0));
    // One Tab stop, and the arrows move on from there. The focus follows the choice.
    let stop = |w: &Walk, label: &str| w.host.ctx.access_nodes().iter().find(|n| n.label == label).expect("a stop").id;
    let id = stop(&w, "100%");
    w.host.ctx.set_focus(Some(id));
    for (key, expected) in [(Key::Right, 1.1), (Key::Right, 1.2), (Key::Left, 1.1), (Key::Left, 1.), (Key::Left, 0.9)] {
        w.tap(key);
        w.frames(3);
        assert_eq!(scale(&w), expected, "{key:?}");
    }
    w.tap(Key::Tab);
    w.key(Key::Tab, false, true);
    w.wait().await;
    let id = stop(&w, "90%");
    assert!(w.host.ctx.shows_focus(id), "Tab returns to the chosen stop");
    w.save("78-zoom-focus");
    // A step the window has no room for changes nothing and says why.
    let mut w = Walk::playing(SMALL).await;
    w.go(Route::Settings).await;
    w.scroll_to("100%", 300.).await;
    w.click("130%");
    w.frames(20);
    assert_eq!((scale(&w), w.desk().extra.zoom), (1., 0));
    w.save("79-zoom-no-room");
    // The same when the window became too small after the choice.
    let mut w = Walk::playing(SMALL).await;
    w.app.2 = 1.;
    w.desk().extra.zoom = 3;
    w.go(Route::Settings).await;
    w.scroll_to("100%", 300.).await;
    w.click("120%");
    w.frames(20);
    assert_eq!((scale(&w), w.desk().extra.zoom), (1., 2));
    w.save("79-zoom-shrunk-window");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn settings_at_every_size() {
    const CLOSE: &str = "Close button should minimize the Rustify window";
    for (size, tag) in [(SMALL, "small"), (NORMAL, "normal"), (WIDE, "wide"), ((2560, 1400), "huge")] {
        let mut w = Walk::playing(size).await;
        w.go(Route::Settings).await;
        w.save(&format!("90-{tag}-settings"));
        for (pane, zoom, also) in [(Pane::None, 0, ""), (Pane::Queue, 0, "-queue"), (Pane::None, 3, "-130")] {
            // The smallest window has no room to zoom in.
            if size == SMALL && zoom > 0 {
                continue;
            }
            w.desk().v.pane = pane;
            w.desk().extra.zoom = zoom;
            w.wait().await;
            w.scroll_to("100%", 260.).await;
            let (a, page) = (w.node("100%").expect("the usual size").rect, w.page());
            assert!((a.center().x - page.center().x).abs() <= 1., "{tag}{also}: the settings are not in the middle of the page");
            assert!(a.width() >= 30. && a.height() >= 30.);
            let first = w.node("Dense zoom").expect("a picture").rect;
            assert!(first.left() >= page.left(), "{tag}{also}: the pictures leave the page");
            w.save(&format!("91-{tag}{also}-zoom"));
            w.scroll_to(CLOSE, 200.).await;
            w.save(&format!("92-{tag}{also}-window"));
        }
    }
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::Settings).await;
    w.scroll_to(CLOSE, 300.).await;
    let before = w.desk().extra.close_behavior;
    w.click(CLOSE);
    w.wait().await;
    assert_ne!(w.desk().extra.close_behavior, before);
    w.save("93-window-switched");
    w.scroll_to("Check for updates", 500.).await;
    w.save("94-shortcuts");
}
/// Never applies what it enters: that would write to the profile.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn proxy_in_settings() {
    const APPLY: &str = "Apply and reconnect";
    for (size, tag) in [(SMALL, "small"), (NORMAL, "normal")] {
        let mut w = Walk::playing(size).await;
        w.go(Route::Settings).await;
        w.scroll_to("Auto", 160.).await;
        w.save(&format!("97-{tag}-proxy-auto"));
        w.click("Auto");
        w.wait().await;
        w.save(&format!("97-{tag}-proxy-types"));
        w.click("SOCKS5");
        w.wait().await;
        w.save(&format!("97-{tag}-proxy-empty"));
        assert!(w.find(APPLY).is_none(), "there is no address yet");
        let volume = w.desk().audio.volume;
        w.click("Host");
        w.tap(Key::Char('m'));
        w.text("m.example.com");
        w.wait().await;
        assert_eq!(w.desk().audio.volume, volume, "M is a letter here");
        for (label, text) in [("Port", "1080"), ("Username", "listener"), ("Password", "secret")] {
            w.click(label);
            w.text(text);
            w.wait().await;
        }
        assert_eq!(w.node("Host").and_then(|n| n.value.clone()).as_deref(), Some("m.example.com"));
        assert!(w.find(APPLY).is_some());
        w.save(&format!("97-{tag}-proxy-filled"));
        // SOCKS4 has no login. What was typed there comes back with SOCKS5.
        w.click("SOCKS5");
        w.wait().await;
        w.click("SOCKS4");
        w.wait().await;
        assert!(w.find("Username").is_none());
        w.save(&format!("97-{tag}-proxy-socks4"));
        w.click("SOCKS4");
        w.wait().await;
        w.click("SOCKS5");
        w.wait().await;
        assert_eq!(w.node("Username").and_then(|n| n.value.clone()).as_deref(), Some("listener"));
        assert!(!w.desk().v.reconnect);
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn playback_shortcuts() {
    let mut w = Walk::playing(NORMAL).await;
    let near = |w: &mut Walk, ms: u64| {
        let at = w.desk().audio.position_ms;
        assert!(at.abs_diff(ms) < 200, "{at} instead of {ms}")
    };
    let start = w.desk().audio.position_ms;
    // Faster than the player reports where it is.
    for _ in 0..3 {
        w.key(Key::Right, false, true);
    }
    w.wait().await;
    near(&mut w, start + 15_000);
    w.key(Key::Left, false, true);
    w.wait().await;
    near(&mut w, start + 10_000);
    // A seek by other means in between counts.
    w.key(Key::Right, false, true);
    let line = w.node("Seek").expect("the seek line").rect;
    w.press(vec2(line.center().x, line.center().y));
    w.frames(4);
    tokio::time::sleep(Duration::from_millis(80)).await;
    w.frames(2);
    let middle = w.desk().audio.position_ms;
    w.key(Key::Right, false, true);
    w.wait().await;
    near(&mut w, middle + 5000);
    // In the big player and in full screen, and never out of the song.
    w.desk().expand_player();
    w.wait().await;
    let song = w.desk().audio.now_playing.clone().map(|t| t.uri);
    for _ in 0..60 {
        w.key(Key::Right, false, true);
    }
    w.wait().await;
    let end = w.desk().audio.duration_ms;
    near(&mut w, end - 1000);
    w.tap(Key::F(11));
    w.wait().await;
    for _ in 0..60 {
        w.key(Key::Left, false, true);
    }
    w.wait().await;
    near(&mut w, 0);
    assert_eq!(w.desk().audio.now_playing.clone().map(|t| t.uri), song);
    w.key(Key::Char('s'), true, false);
    w.wait().await;
    assert!(w.desk().audio.shuffle, "Ctrl S in full screen");
    w.tap(Key::Escape);
    w.tap(Key::Escape);
    w.wait().await;
    for mode in [RepeatMode::Context, RepeatMode::Track, RepeatMode::Off] {
        w.key(Key::Char('r'), true, false);
        w.wait().await;
        assert_eq!(w.desk().audio.repeat, mode);
    }
    // A text field keeps its keys.
    w.click("Search");
    w.text("ve");
    w.frames(3);
    let at = w.desk().audio.position_ms;
    w.key(Key::Char('s'), true, false);
    w.key(Key::Char('r'), true, false);
    w.key(Key::Left, false, true);
    w.key(Key::Right, false, true);
    w.wait().await;
    let audio = w.desk().audio.clone();
    assert!(audio.shuffle && audio.repeat == RepeatMode::Off && audio.position_ms == at);
    assert_eq!(w.desk().v.query, "ve");
    w.tap(Key::Escape);
    w.wait().await;
    // A focused slider keeps its plain arrows.
    let volume = w.node("Volume").expect("the volume").id;
    w.host.ctx.set_focus(Some(volume));
    w.tap(Key::Right);
    w.wait().await;
    assert!(w.desk().audio.volume > 0. && w.desk().audio.position_ms == at);
    w.desk().player.set_volume(0.);
    let page = w.desk().route.clone();
    w.go(list("m_rain")).await;
    for (key, route) in [(Key::Left, page), (Key::Right, list("m_rain"))] {
        w.events(&[E::Modifiers(Modifiers { alt: true, ..Default::default() }), E::Key(key)]);
        w.events(&[E::Modifiers(Modifiers::default())]);
        w.wait().await;
        assert_eq!(w.desk().route, route, "{key:?}");
    }
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn icon_of_the_app_in_settings() {
    use crate::icons::{chosen, AppIcon};
    for (skin, name) in Skin::ALL {
        for (size, tag) in [(SMALL, "small"), (NORMAL, "normal")] {
            let mut w = Walk::playing(size).await;
            w.app.0.set_skin(&mut w.host.ctx, skin);
            w.adjust().await;
            w.scroll_to("App icon: Midnight", 300.).await;
            for (icon, look) in AppIcon::ALL {
                w.click(&format!("App icon: {look}"));
                w.wait().await;
                assert_eq!((w.desk().extra.icon, chosen()), (icon, icon));
                let nodes: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.label.starts_with("App icon: ")).map(|n| n.rect).collect();
                assert!(nodes.len() == 6 && nodes.iter().all(|r| w.host.ctx.screen.contains(r.min) && w.host.ctx.screen.contains(r.max)), "{name} {tag}: {nodes:?}");
            }
            w.click("App icon: Dark");
            w.wait().await;
            w.save(&format!("97-icons-{name}-{tag}"));
            w.go(Route::Settings).await;
            w.desk().v.settings_query = "logo".into();
            w.wait().await;
            assert!(w.node("App icon: Classic").is_some() && w.node("Language").is_none());
            w.click("App icon: Glass");
            w.wait().await;
        }
    }
    css::set_skin(Skin::Glass);
}
/// From issue 183: what the player and the settings gave no sign of, or could not be told apart.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn controls_answer_to_the_pointer() {
    let mut w = Walk::playing(NORMAL).await;
    let shot = |w: &Walk, a: Rect| {
        let image = image::RgbaImage::from_raw(w.size.0, w.size.1, w.host.pixels()).expect("a full frame");
        image::imageops::crop_imm(&image, a.left() as u32, a.top() as u32, a.width() as u32, a.height() as u32).to_image()
    };
    for name in ["Volume", "Seek", "Remove from Liked Songs"] {
        let bar = w.app.0.v.floating[0];
        let a = w.host.ctx.access_nodes().iter().find(|n| n.label == name && bar.contains(n.rect.center())).unwrap_or_else(|| panic!("no {name:?}")).rect;
        w.at(Vec2::ZERO);
        w.frames(40);
        let still = shot(&w, a);
        w.at(a.center());
        w.frames(40);
        let near = shot(&w, a);
        let changed = still.pixels().zip(near.pixels()).filter(|(a, b)| a.0.iter().zip(&b.0).any(|(a, b)| a.abs_diff(*b) > 24)).count();
        assert!(changed > 30, "{name}: only {changed} pixels change under the pointer");
        w.save(&format!("98-near-{}", name.split(' ').next().unwrap().to_lowercase()));
    }
    w.go(Route::Settings).await;
    for (language, name) in [(i18n::Language::Russian, "Русский"), (i18n::Language::English, "English")] {
        i18n::set(language);
        w.desk().extra.language = Some(language);
        w.wait().await;
        let button = w.node(name).expect("the language").rect;
        w.press(button.center());
        w.wait().await;
        w.save(&format!("98-languages-{name}"));
        w.press(button.center());
        w.wait().await;
        assert_eq!(i18n::current(), language, "a second click in the same place changes nothing");
    }
    css::set_theme(css::parse_css_with_stats(include_str!("../../../../themes/true-black.css")).0, false);
    w.scroll_to("Close button should minimize the Rustify window", 300.).await;
    w.desk().extra.eco = true;
    w.wait().await;
    w.save("98-true-black");
    css::set_theme(Default::default(), false);
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn covers_and_debug_info_in_settings() {
    let mut w = Walk::playing(NORMAL).await;
    w.adjust().await;
    w.scroll_to("Library as covers only", 200.).await;
    for quality in [ArtworkQuality::Low, ArtworkQuality::Highest, ArtworkQuality::Default] {
        w.click(quality.label());
        w.wait().await;
        assert_eq!(w.desk().extra.artwork, quality);
        assert!(w.desk().art.idle(), "covers have arrived again");
        w.save(&format!("95-covers-{}", quality.label().to_lowercase()));
    }
    w.go(Route::Settings).await;
    w.scroll_to("Copy debug info", 420.).await;
    w.host.ctx.host_commands.clear();
    w.click("Copy debug info");
    w.frames(12);
    w.save("96-debug-info");
    let copied: Vec<_> = w.host.ctx.host_commands.iter().filter_map(|c| if let rust_glass::context::HostCommand::Copy(s) = c { Some(s.clone()) } else { None }).collect();
    let [text] = &copied[..] else { panic!("copied {} times", copied.len()) };
    assert!(text.starts_with(&format!("**Rustify** {}", debug_info::build())) && text.contains("- RAM: ") && !text.contains("Mira"), "{text}");
}

/// The search is above every page, the player keeps its buttons in place, and the glass can be
/// changed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn glass_layout() {
    const RIGHT: [&str; 4] = ["Spotify DJ", "Lyrics", "Queue", "More controls"];
    for (size, tag) in [(SMALL, "small"), ((1000, 640), "medium"), (NORMAL, "normal"), (WIDE, "wide")] {
        let mut w = Walk::playing(size).await;
        w.save(&format!("85-{tag}-home"));
        let places = |w: &Walk| {
            let bar = w.app.0.v.floating[0];
            RIGHT.map(|name| w.host.ctx.access_nodes().iter().find(|n| n.label == name && bar.contains(n.rect.center())).unwrap_or_else(|| panic!("{tag}: no {name:?}")).rect)
        };
        let before = places(&w);
        assert!(before.is_sorted_by(|a, b| a.right() <= b.left() + 1.), "{tag}: {before:?}");
        assert!(before.iter().all(|r| w.app.0.v.floating[0].contains(r.center())), "{tag}: {before:?}");
        for (route, name) in [(Route::home(), "home"), (Route::Recents(0), "recents"), (Route::item("spotify:artist:juno"), "artist"), (Route::Settings, "settings")] {
            w.go(route).await;
            let field = w.desk().v.search_rect;
            assert!(field.width() > 180. && w.page().contains(field.center()), "{tag} {name}: {field:?}");
        }
        w.desk().v.pane = Pane::Queue;
        w.wait().await;
        assert_eq!(places(&w), before, "{tag}: the queue moved the buttons");
        w.save(&format!("85-{tag}-queue"));
        w.desk().v.pane = Pane::None;
        w.desk().expand_player();
        w.wait().await;
        w.save(&format!("85-{tag}-stage"));
        let dj = w.desk().dj.anchor;
        assert!(dj.right() <= size.0 as f32 && dj.top() < 120., "{tag}: the DJ moves into the big player, {dj:?}");
        w.desk().v.expanded = false;
        w.wait().await;
        assert!(w.node("Mini player").is_none() && w.node("Full screen").is_none(), "{tag}: they are in the menu");
        w.click("More controls");
        w.wait().await;
        w.click("Mini player");
        assert!(w.desk().v.mini_requested);
    }

    let mut w = Walk::playing(NORMAL).await;
    for (n, name) in ["Home", "Library", "Recents", "Local files", "Themes"].into_iter().enumerate() {
        let p = w.top(name);
        w.press(p);
        w.wait().await;
        assert_eq!(model::sidebar_index(&w.desk().route), Some([0, 5, 2, 3, 4][n]), "{name}");
        w.save(&format!("86-place-{n}"));
    }
    // Liked Songs is the first of the lists, and nowhere else in the column, open or folded.
    for (compact, tag) in [(false, "open"), (true, "folded")] {
        w.desk().extra.compact = compact;
        w.go(Route::home()).await;
        let edge = w.desk().v.library_edge.right();
        let all: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Liked Songs" && n.rect.right() <= edge).map(|n| n.rect).collect();
        assert!(all.len() == 1 && all[0].top() > w.top("Library").y, "{tag}: {all:?}");
        w.press(all[0].center());
        w.wait().await;
        assert_eq!(w.desk().route, Route::item(LIKED), "{tag}");
        w.save(&format!("86-place-liked-{tag}"));
    }
    w.desk().extra.compact = false;
    w.wait().await;
    let p = w.top("Search");
    let p = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Search" && n.rect.left() < 300.).map(|n| n.rect.center()).next().unwrap_or(p);
    w.press(p);
    w.wait().await;
    let v = &w.desk().v;
    assert!(!v.searching && !v.search_history_open, "it shows what there is to browse, and the field waits for a press");
    assert_eq!(w.desk().route, Route::Search(String::new()));
    w.save("86-place-search");

    w.host.ctx.set_focus(None);
    w.adjust().await;
    w.scroll_to("Transparency", 300.).await;
    w.save("87-glass-usual");
    let usual = w.host.ctx.theme.clone();
    for preset in ["Clear", "Tinted"] {
        w.click(preset);
        w.wait().await;
        assert_ne!(w.host.ctx.theme.glass_tint, usual.glass_tint, "{preset}");
        w.save(&format!("87-glass-{}", preset.to_lowercase()));
    }
    let usual_radius = w.desk().look.radius;
    let round = w.find("Corners of the panels").expect("a slider");
    for (dx, tag, radius) in [(-200., "square", 0.), (200., "round", 42.)] {
        w.at(round);
        w.events(&[E::PointerDown]);
        for n in 1..=8 {
            w.at(round + vec2(dx * n as f32 / 8., 0.))
        }
        w.events(&[E::PointerUp]);
        w.wait().await;
        assert_eq!(w.desk().look.radius, radius);
        w.save(&format!("87-glass-{tag}"));
    }
    w.scroll_to("Reset theme settings", 500.).await;
    w.save("87-glass-reset");
    w.click("Reset theme settings");
    w.wait().await;
    assert!(w.host.ctx.theme == usual && w.desk().look.radius == usual_radius && w.find("Reset theme settings").is_none());
    // The search finds all of it, and one part alone.
    w.go(Route::Settings).await;
    assert!(w.find("Blur").is_none(), "only the search has it here");
    for (query, all) in [("glass", true), ("blur", false)] {
        w.desk().v.settings_query = query.into();
        w.wait().await;
        assert!(w.find("Blur").is_some());
        assert_eq!(w.find("Refraction").is_some(), all, "{query}");
        w.save(&format!("88-search-{query}"));
    }

    // Longer words.
    for (size, tag) in [(SMALL, "small"), (NORMAL, "normal")] {
        let mut w = Walk::playing(size).await;
        i18n::set(i18n::Language::Russian);
        w.wait().await;
        assert!(w.find("Очередь").is_some());
        w.save(&format!("88-russian-{tag}"));
        w.go(Route::Settings).await;
        w.desk().v.settings_query = tr("Glass").into();
        w.wait().await;
        w.save(&format!("88-russian-{tag}-glass"));
        i18n::set(i18n::Language::English);
    }
}

/// Pages take turns without a flash: on the way it is never brighter than at either end, and one
/// that has to load first comes in bit by bit.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn pages_change_without_a_flash() {
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "sp")] {
        for (name, loaded) in [("Recents", true), ("Recents", false), ("Local files", true), ("Daily Mix 2", false), ("Daily Mix 2", true), ("Show all", true)] {
            let mut w = Walk::playing(NORMAL).await;
            w.app.0.set_skin(&mut w.host.ctx, skin);
            w.wait().await;
            if w.find(name).is_none() {
                continue;
            }
            let route = match name {
                "Recents" => Some(Route::Recents(0)),
                "Daily Mix 2" => Some(list("mix1")),
                _ => None,
            };
            if let Some(route) = route.filter(|_| loaded) {
                w.go(route).await;
                w.go(Route::home()).await;
                w.wait().await;
            }
            let left = w.desk().v.library_edge.right() + 30.;
            let body = Rect { min: vec2(left, 130.), max: vec2(NORMAL.0 as f32 - 60., NORMAL.1 as f32 - 120.) };
            let light = |w: &Walk| {
                let (pixels, wide) = (w.host.pixels(), w.size.0 as usize);
                let (mut sum, mut n) = (0u64, 0u64);
                for y in (body.top() as usize..body.bottom() as usize).step_by(2) {
                    for x in (body.left() as usize..body.right() as usize).step_by(2) {
                        let at = (y * wide + x) * 4;
                        sum += pixels[at..at + 3].iter().map(|c| *c as u64).sum::<u64>();
                        n += 3
                    }
                }
                sum as f32 / n as f32
            };
            let p = w.top(name);
            w.at(p);
            w.wait().await;
            let mut seen = vec![light(&w)];
            w.events(&[E::PointerDown]);
            w.events(&[E::PointerUp]);
            for n in 0..260 {
                w.host.step(&mut w.app, 1. / 120., &[]);
                seen.push(light(&w));
                if n < 24 && n % 3 == 0 {
                    w.save(&format!("98-{tag}-{}-{loaded}-{:02}", name.replace(' ', "-"), n));
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
            let (first, last) = (seen[0], seen[seen.len() - 1]);
            let most = seen.iter().copied().fold(0., f32::max);
            let least = seen.iter().copied().fold(f32::MAX, f32::min);
            let step = seen.windows(2).map(|s| s[1] - s[0]).fold(0., f32::max);
            println!("{tag} {name} {loaded}: {first:.1} -> {last:.1}, {least:.1}..{most:.1}, step {step:.1}");
            // The cover that flies and the colors of the next page add a little light of their own.
            assert!(most < first.max(last) + 12., "{tag} {name} {loaded}: a flash: {seen:.1?}");
            assert!(loaded || step < (last - least) * 0.4 + 0.6, "{tag} {name} {loaded}: it pops in: {seen:.1?}");
        }
    }
}

/// A menu can be read without blur too: hardly anything of the page shows through it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn menus_read_without_blur() {
    use crate::glass::GlassStyle;
    let bare = GlassStyle { blur: Some(0), ..Default::default() };
    for (style, tag) in [(GlassStyle::default(), "usual"), (GlassStyle::PRESETS[0].1, "clear"), (bare, "bare"), (GlassStyle { clear: Some(100), ..bare }, "bare-clear")] {
        let mut w = Walk::playing(NORMAL).await;
        *w.desk().extra.glass_mut() = style;
        w.go(list("m_road")).await;
        w.right_press(vec2(345., 520.));
        w.wait().await;
        w.save(&format!("99-{tag}-menu"));
        // The names of the songs below lie under the empty ends of these lines.
        let lines = w.node("Move up").expect("the menu of a song").rect.union(w.node("Move down").expect("its end").rect);
        let (pixels, wide) = (w.host.pixels(), w.size.0 as usize);
        let inside = (lines.top() as usize..lines.bottom() as usize).flat_map(|y| (lines.left() as usize + 145..lines.right() as usize - 40).map(move |x| (x, y)));
        let light = inside.map(|(x, y)| pixels[(y * wide + x) * 4 + 1]).max().unwrap();
        println!("{tag}: {light}");
        assert!(light < 100, "{tag}: {light}");
        w.tap(Key::Escape);
        w.wait().await;
        w.click("Mix");
        w.wait().await;
        let first = w.top("Transition: Auto");
        w.press(first);
        w.wait().await;
        w.click("EQ");
        w.wait().await;
        w.save(&format!("99-{tag}-mix"));
        w.desk().toggle_mix("spotify:playlist:m_road");
        w.desk().extra.glasses.clear();
        w.wait().await;
    }
}

/// Covers are as large in one version as in the other, and a page that is scrolled does not run
/// into the search.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn both_versions_have_one_size() {
    let mut sizes = Vec::new();
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "spotify")] {
        let mut w = Walk::playing((1147, 722)).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.wait().await;
        w.save(&format!("89-size-{tag}"));
        let nodes = w.host.ctx.access_nodes();
        let of = |name: &str| nodes.iter().find(|n| n.label == name && n.rect.left() > 330.).unwrap_or_else(|| panic!("{tag}: no {name:?}")).rect;
        sizes.push((of("Daily Mix 2").width(), of("Juno Vale").height()));
        let (seek, volume, lyrics) = (w.node("Seek").unwrap().rect, w.node("Volume").expect("the volume").rect, w.node("Lyrics").unwrap().rect);
        assert!(volume.width() > 40. && lyrics.left() > seek.right(), "{tag}: {seek:?} {volume:?} {lyrics:?}");
        for n in 0..3 {
            w.at(vec2(700., 400.));
            w.events(&[E::Scroll(vec2(0., -70.))]);
            w.wait().await;
            w.save(&format!("89-size-{tag}-{n}"));
        }
    }
    assert_eq!(sizes[0], sizes[1]);
}

/// "Show all" sends the covers of a shelf to their places on the page, going back returns them, and
/// lyrics in the big player push the cover aside.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn covers_and_lyrics_move_to_their_places() {
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "spotify")] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.wait().await;
        let all = |w: &Walk, name: &str| {
            let nodes = w.host.ctx.access_nodes();
            nodes.iter().filter(|n| n.label == name && n.rect.left() > 330. && n.rect.width() > 100.).map(|n| n.rect).collect::<Vec<_>>()
        };
        let shelf = all(&w, "Daily Mix 1")[0];
        let p = w.top("Show all");
        w.press(p);
        w.at(Vec2::ZERO);
        for n in 0..5 {
            w.save(&format!("90-all-{tag}-{n}"));
            w.frames(6);
        }
        w.wait().await;
        w.save(&format!("90-all-{tag}-9"));
        let grid = all(&w, "Daily Mix 1")[0];
        assert!(grid.top() < shelf.top() && w.desk().v.flight.is_none(), "{tag}: {shelf:?} {grid:?}");
        w.desk().history_back();
        for n in 0..5 {
            w.save(&format!("91-back-{tag}-{n}"));
            w.frames(6);
        }
        w.wait().await;
        w.save(&format!("91-back-{tag}-9"));
        assert_eq!(all(&w, "Daily Mix 1"), [shelf], "{tag}: the shelf is as it was");
        w.desk().history_forward();
        w.frames(4);
        assert!(w.desk().v.flight.as_ref().is_some_and(|f| !f.back && !f.shelf.tiles.is_empty()), "{tag}");
        w.wait().await;
        assert_eq!(all(&w, "Daily Mix 1"), [grid], "{tag}");
    }
    for (size, tag) in [(NORMAL, "normal"), (SMALL, "small"), (SMALL, "narrow")] {
        let mut w = Walk::playing(size).await;
        if tag == "narrow" {
            // With no room for the cover next to the lyrics.
            w.desk().v.pane = Pane::Queue
        }
        w.desk().expand_player();
        w.wait().await;
        for (way, from) in [("in", 0), ("out", 1)] {
            assert_eq!(w.desk().v.stage.mode, from);
            // The one in the big player, not the tab of the panel.
            let p = w.host.ctx.access_nodes().iter().filter(|n| n.label == "Lyrics").map(|n| n.rect.center()).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
            w.press(p);
            w.at(Vec2::ZERO);
            for n in 0..6 {
                w.save(&format!("92-words-{tag}-{way}-{n}"));
                w.frames(5);
            }
            w.wait().await;
            w.save(&format!("92-words-{tag}-{way}-9"));
        }
    }
}

/// Keys of an action are changed in the settings, and what is pressed then does it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn keys_of_the_listener() {
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::Settings).await;
    w.scroll_to("Play or pause, Space", 260.).await;
    w.save("93-keys");
    let (muted, route) = (w.desk().audio.volume, w.desk().route.clone());
    w.click("Queue, Q");
    w.wait().await;
    w.save("93-keys-waiting");
    w.events(&[E::Modifiers(Modifiers { alt: true, shift: true, ..Default::default() })]);
    w.save("93-keys-held");
    w.events(&[E::Modifiers(Modifiers::default())]);
    w.tap(Key::Char('m'));
    w.wait().await;
    w.save("93-keys-taken");
    assert_eq!((w.desk().audio.volume, w.desk().v.pane), (muted, Pane::None), "only the keys change");
    assert!(w.node("Queue, M").is_some() && w.node("Mute, No keys").is_some());
    w.tap(Key::Char('q'));
    assert_eq!(w.desk().v.pane, Pane::None);
    w.tap(Key::Char('m'));
    assert_eq!((w.desk().audio.volume, w.desk().v.pane), (muted, Pane::Queue));
    w.desk().v.pane = Pane::None;
    w.wait().await;
    // Esc keeps the keys and closes nothing, a press elsewhere ends the wait too.
    w.click("Lyrics, L");
    w.frames(2);
    w.tap(Key::Escape);
    w.frames(2);
    assert!(w.desk().v.recording.is_none() && w.desk().route == route && w.node("Lyrics, L").is_some());
    w.click("Lyrics, L");
    w.press(vec2(w.page().left() + 2., 300.));
    w.tap(Key::Char('j'));
    assert!(w.node("Lyrics, L").is_some());
    w.click("Lyrics, L");
    w.frames(2);
    w.tap(Key::Backspace);
    w.wait().await;
    assert!(w.node("Lyrics, No keys").is_some());
    w.scroll_to("Default keys", 600.).await;
    w.click("Default keys");
    w.wait().await;
    assert!(w.node("Default keys").is_none() && w.node("Mute, M").is_some() && w.node("Lyrics, L").is_some());
    for size in [SMALL, WIDE] {
        let mut w = Walk::playing(size).await;
        crate::i18n::set(crate::i18n::Language::German);
        w.go(Route::Settings).await;
        w.scroll_to(&format!("{}, {}", tr("Play or pause"), tr("Space")), 200.).await;
        w.save(&format!("93-keys-{}", size.0));
        crate::i18n::set(crate::i18n::Language::English);
    }
}

/// Keys for other windows are a list of their own, which says what the system made of them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn keys_for_other_windows() {
    use crate::hotkeys::{Hotkeys, Status};
    use crate::shortcuts::Action;
    let mut w = Walk::playing(NORMAL).await;
    w.go(Route::Settings).await;
    w.scroll_to("Shortcuts in other windows", 200.).await;
    w.save("94-other");
    assert!(w.node("Play or pause, Ctrl+Alt+Shift+Space").is_none() && w.desk().hotkeys.is_none());
    w.click("Shortcuts in other windows");
    w.wait().await;
    w.save("94-other-on");
    assert!(w.node("Play or pause, Ctrl+Alt+Shift+Space").is_some() && w.desk().hotkeys.is_some());

    w.click("Mute, No keys");
    w.frames(2);
    assert!(w.desk().hotkeys.is_none(), "the old keys come here while new ones are pressed");
    w.tap(Key::Char('m'));
    w.frames(3);
    w.save("94-other-more");
    assert!(w.desk().v.recording.is_some(), "a letter alone is for typing");
    w.events(&[E::Modifiers(Modifiers { ctrl: true, command: true, shift: true, ..Default::default() }), E::Place('1'), E::Key(Key::Char('!'))]);
    w.events(&[E::Modifiers(Modifiers::default())]);
    w.wait().await;
    assert!(w.node("Mute, Ctrl+Shift+1").is_some() && w.desk().v.recording.is_none() && w.desk().hotkeys.is_some());
    // The same keys in the window would not get there any more, so they are given up.
    let count = |w: &Walk, s: &str| w.host.ctx.access_nodes().iter().filter(|n| n.label == s).count();
    assert_eq!(count(&w, "Next track, Ctrl+→"), 1);
    w.click("Next track, Ctrl+Alt+Shift+→");
    w.key(Key::Right, true, false);
    w.wait().await;
    w.save("94-other-changed");
    assert_eq!((count(&w, "Next track, Ctrl+→"), count(&w, "Next track, No keys")), (1, 1));
    // Both lists go back to what they were.
    for left in [1, 0] {
        w.scroll_to("Default keys", 500.).await;
        w.click("Default keys");
        w.wait().await;
        assert_eq!(count(&w, "Default keys"), left);
    }
    assert!(w.node("Mute, No keys").is_some() && count(&w, "Next track, Ctrl+→") == 1);

    let bound = vec![(Action::GlobalPlay, "Ctrl+Alt+Shift+Space".to_owned()), (Action::GlobalMute, "Meta+M".to_owned())];
    let lines = |w: &Walk| w.node("Mute, No keys").is_some() || w.node("Mute, Meta+M").is_some();
    for (n, (status, shown)) in [
        (Status::Ready { taken: vec![Action::GlobalPlay, Action::GlobalNext] }, true),
        (Status::Desktop(bound), true),
        (Status::Waiting, false),
        (Status::Refused, false),
        (Status::Missing, false),
    ]
    .into_iter()
    .enumerate()
    {
        w.desk().hotkeys = Some(Hotkeys::fake(status));
        w.wait().await;
        w.scroll_to("Shortcuts in other windows", 200.).await;
        w.save(&format!("94-other-status-{n}"));
        assert_eq!(lines(&w), shown, "{n}");
        if n == 1 {
            assert!(w.node("Next track, No keys").is_some());
            w.click("Mute, Meta+M");
            w.wait().await;
            assert!(w.desk().v.recording.is_none(), "they are changed at the desktop");
        }
    }
    w.desk().hotkeys = Some(Hotkeys::fake(Status::Ready { taken: vec![] }));
    for (n, query) in ["mute", "other windows"].into_iter().enumerate() {
        w.desk().v.settings_query = query.into();
        w.wait().await;
        w.save(&format!("94-other-search-{n}"));
        assert!(w.node("Mute, No keys").is_some());
        let switch = w.node("Shortcuts in other windows").is_some_and(|n| n.role == Role::Switch);
        assert_eq!((w.node("Mute, M").is_some(), switch), (n == 0, n == 1));
    }
    for (n, size) in [SMALL, WIDE].into_iter().enumerate() {
        let mut w = Walk::playing(size).await;
        if n == 1 {
            w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
        }
        crate::i18n::set(crate::i18n::Language::Russian);
        w.desk().extra.hotkeys = true;
        w.go(Route::Settings).await;
        w.scroll_to(tr("Shortcuts in other windows"), 200.).await;
        w.desk().hotkeys = Some(Hotkeys::fake(Status::Ready { taken: vec![Action::GlobalLouder] }));
        w.wait().await;
        w.save(&format!("94-other-{}", size.0));
        crate::i18n::set(crate::i18n::Language::English);
    }
}

/// Lines that the search hides leave nothing behind for Tab, pages have titles for screen readers,
/// a folder in a folder keeps its name, and local files open on their own tab.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn what_the_keyboard_and_screen_readers_find() {
    let mut w = Walk::new(NORMAL).await;
    let titles = |w: &Walk| -> Vec<String> { w.host.ctx.access_nodes().iter().filter(|n| n.role == Role::Heading).map(|n| n.label.clone()).collect() };
    w.go(Route::Settings).await;
    assert!(titles(&w).iter().any(|t| t == "Settings") && titles(&w).iter().any(|t| t == "Playback"), "{:?}", titles(&w));
    const OTHER: &str = "Close button should minimize the Rustify window";
    assert!(w.host.ctx.access_nodes().iter().any(|n| n.label == OTHER));
    for query in ["zoom", "proxy", "language", "nothing like this"] {
        w.desk().v.settings_query = query.into();
        w.wait().await;
        w.save(&format!("99-search-{}", query.split(' ').next().unwrap()));
        let nodes = w.host.ctx.access_nodes();
        let away: Vec<_> = nodes.iter().filter(|n| n.rect.left() < -1000. && n.focusable).map(|n| &n.label).collect();
        assert!(away.is_empty(), "{query}: {away:?} are out of sight");
        assert!(nodes.iter().all(|n| n.label != OTHER && n.label != "Reduce motion"));
    }
    w.desk().v.settings_query.clear();

    let (outer, inner) = (Route::Library("spotify:user:mira:folder:trips".into()), Route::Library("spotify:user:mira:folder:drafts".into()));
    w.go(outer.clone()).await;
    let inside = w.desk().pages[&outer].clone();
    w.desk().pages.insert(inner.clone(), inside);
    if let Page::Library(l) = Arc::make_mut(w.desk().pages.get_mut(&outer).unwrap()) {
        l.items.push(LibraryItem { uri: inner.uri().into(), name: "Черновики".into(), kind: LibraryKind::Folder, ..Default::default() });
    }
    w.go(inner).await;
    w.save("99-folder-in-a-folder");
    assert!(titles(&w).iter().any(|t| t == "Черновики"), "{:?}", titles(&w));

    w.desk().v.files_tab = 1;
    w.desk().visit(Route::Files);
    w.wait().await;
    assert!(titles(&w).iter().any(|t| t == "Local files"), "{:?}", titles(&w));
}
/// Never goes back to Rustify's activity: that would connect to Discord.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn discord_activity_in_settings() {
    for (size, tag) in [(SMALL, "small"), (NORMAL, "normal")] {
        let mut w = Walk::playing(size).await;
        w.desk().extra.discord = true;
        w.desk().v.own_presence = true;
        w.go(Route::Settings).await;
        w.scroll_to("Share listening activity", 200.).await;
        w.save(&format!("98-{tag}-discord-rustify"));
        w.click("Spotify");
        w.wait().await;
        assert_eq!(w.desk().extra.discord_source, DiscordSource::Spotify);
        assert!(!w.desk().v.own_presence, "a single change counts at once");
        for source in ["Rustify", "Spotify", "Rustify", "Spotify"] {
            w.click(source);
            let v = &w.desk().v;
            assert!(!v.own_presence && v.discord_due.is_some(), "more of them wait for the last one");
        }
        assert!(w.desk().presence.is_none());
        w.save(&format!("98-{tag}-discord-spotify"));
        w.desk().extra.no_connect = true;
        w.wait().await;
        w.save(&format!("98-{tag}-discord-no-connect"));
    }
}

/// The search of the library opens in the line with its name and goes back the same way. The order
/// stays where it is, works on what was found, and the list does not move.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn library_search_opens_in_its_line() {
    for (size, ppp, width, tag) in [(NORMAL, 1., 0., "usual"), ((1500, 900), 1.25, 0., "125"), (NORMAL, 1., 420., "wide"), (SMALL, 1., 0., "low")] {
        let mut w = Walk::scaled(size, ppp).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
        w.desk().extra.library_width = width;
        if tag == "low" {
            w.desk().fold_library(false)
        }
        w.wait().await;
        let place = |w: &Walk, label: &str| {
            let edge = w.desk_ref().v.library_edge.right();
            w.host.ctx.access_nodes().iter().filter(|n| n.label == label && n.rect.right() <= edge).map(|n| n.rect).max_by(|a, b| a.top().total_cmp(&b.top()))
        };
        let still = |w: &Walk| ["Sort and view", "Create playlist or folder", "Albums"].map(|n| place(w, n));
        let (rest, name) = (still(&w), place(&w, "Library").expect("the name"));
        let start = place(&w, "Search in Library").expect("the magnifier");
        assert!(rest.iter().all(|r| r.is_some()), "{tag}: {rest:?}");
        w.press(start.center());
        // The field takes what is typed long before it is all there.
        w.frames(1);
        w.text("v");
        let mut last = start.left();
        for n in 0..36 {
            w.frames(1);
            let cross = place(&w, "Cancel search").expect("the cross").left();
            assert!(cross <= last && still(&w) == rest, "{tag} {n}: {cross} after {last}, {:?}", still(&w));
            last = cross;
            if n % 4 == 1 && n < 24 {
                w.save(&format!("94-find-{tag}-{:02}", n))
            }
        }
        w.text("era");
        w.wait().await;
        w.at(Vec2::ZERO);
        w.wait().await;
        w.save(&format!("94-find-{tag}-30"));
        let field = place(&w, "Library search").expect("the field");
        let cross = place(&w, "Cancel search").unwrap();
        assert!(cross.left() < name.left() + 12. && field.left() > cross.right() && field.right() < rest[0].unwrap().left(), "{tag}: {cross:?} {field:?}");
        assert!(name.top() <= field.top() && field.bottom() <= name.bottom() && place(&w, "Library").is_none(), "{tag}: in the line, in place of the name");
        assert_eq!(w.desk().v.library_query, "vera");
        // The order works on what was found.
        w.desk().v.library_query = "r".into();
        let mut found = Vec::new();
        for sort in [LibrarySort::Name, LibrarySort::Recents] {
            w.desk().extra.library_sort = sort;
            w.frames(2);
            found.push(w.desk().found(false).unwrap().iter().map(|i| i.name.clone()).collect::<Vec<_>>())
        }
        assert!(found[0].len() > 1 && found[0].len() == found[1].len() && found[0] != found[1], "{found:?}");
        w.desk().v.library_query = "vera".into();
        w.press(rest[0].unwrap().center());
        w.wait().await;
        w.save(&format!("94-find-{tag}-31"));
        assert!(w.node("Creator").is_some() && w.desk().v.library_search, "{tag}");
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.desk().v.library_search, "Escape closes the menu first");
        w.press(cross.center());
        for n in 0..36 {
            w.frames(1);
            assert!(still(&w) == rest, "{tag} {n}");
            if n % 4 == 1 && n < 24 {
                w.save(&format!("95-back-{tag}-{:02}", n))
            }
        }
        w.wait().await;
        assert_eq!((place(&w, "Search in Library"), place(&w, "Library"), place(&w, "Library search")), (Some(start), Some(name), None), "{tag}: all as before");
        assert!(w.desk().v.library_query.is_empty() && w.host.ctx.key_focus().is_none() && w.desk().found(false).unwrap().len() > 10);
        // Turned around on the way.
        w.press(start.center());
        w.frames(6);
        w.tap(Key::Escape);
        w.wait().await;
        assert_eq!(place(&w, "Search in Library"), Some(start), "{tag}");
        assert_eq!(w.uri(), Route::home().uri(), "{tag}: the page is left alone")
    }
}
/// The same in the Spotify version, where the magnifier is on the left and stays there.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn spotify_library_search_opens_in_its_line() {
    for (width, tag) in [(0., "usual"), (420., "wide"), (280., "narrow")] {
        let mut w = Walk::new(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
        w.desk().extra.library_width = width;
        w.at(Vec2::ZERO);
        w.wait().await;
        let place = |w: &Walk, label: &str| {
            let edge = w.desk_ref().v.library_edge.right();
            w.host.ctx.access_nodes().iter().find(|n| n.label == label && n.rect.right() <= edge).map(|n| n.rect)
        };
        let start = place(&w, "Search in Library").expect("the magnifier");
        let sort = place(&w, "Sort and view").expect("the order");
        w.press(start.center());
        w.frames(1);
        w.text("v");
        let mut last = 0.;
        for n in 0..36 {
            w.frames(1);
            assert_eq!(place(&w, "Cancel search"), Some(start), "{tag}: the cross stays where the magnifier was");
            let field = place(&w, "Library search").expect("the field").width();
            assert!(field >= last, "{tag} {n}: {field} after {last}");
            last = field;
            if n % 4 == 1 && n < 24 {
                w.save(&format!("96-find-{tag}-{n:02}"))
            }
        }
        w.text("era");
        w.at(Vec2::ZERO);
        w.wait().await;
        w.save(&format!("96-find-{tag}-30"));
        let (field, now) = (place(&w, "Library search").unwrap(), place(&w, "Sort and view").unwrap());
        assert!(field.left() > start.right() && field.right() < now.left() && now.right() == sort.right(), "{tag}: {field:?} {now:?}");
        assert!(w.desk().v.library_query == "vera" && w.shelf().len() >= 2);
        w.press(start.center());
        for n in 0..36 {
            w.frames(1);
            if n % 4 == 1 && n < 24 {
                w.save(&format!("97-back-{tag}-{n:02}"))
            }
        }
        w.wait().await;
        assert_eq!((place(&w, "Search in Library"), place(&w, "Sort and view"), place(&w, "Library search")), (Some(start), Some(sort), None), "{tag}: all as before");
        assert!(w.desk().v.library_query.is_empty() && w.host.ctx.key_focus().is_none());
    }
}
/// Themes are tried, removed, written and dropped on the window. All of it happens in the folder of
/// the made-up profile.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn themes_are_a_page() {
    let folder = user_data::data_dir().join("themes");
    let _ = std::fs::remove_dir_all(&folder);
    let mut w = Walk::playing((1340, 1100)).await;
    w.desk().extra.set_color_theme(None);
    w.desk().extra.theme_colors.clear();
    w.desk().extra.theme_settings.clear();
    w.desk().extra.shapes.clear();
    css::set_backdrop(false, false);
    w.click("Themes");
    w.wait().await;
    w.save("63-themes-glass");
    let label = |w: &Walk, s: &str| w.host.ctx.access_nodes().iter().any(|n| n.label == s);
    assert!(w.desk().route == Route::Themes && label(&w, "Liquid Glass") && label(&w, "Spotify"));
    // The page of a theme has pictures, the author and the days.
    w.click("Liquid Glass");
    w.wait().await;
    assert!(w.desk().route == Route::Theme("liquid-glass".into()) && !label(&w, "Open file") && !label(&w, "Use theme"));
    w.save("63-theme-page");
    if label(&w, "Next picture") {
        w.click("Next picture");
        w.wait().await;
        w.save("63-theme-page-next");
        w.click("Picture 1");
        w.wait().await;
    }
    w.scroll_to("Davidonchik", 600.).await;
    w.save("63-theme-page-below");
    w.scroll_up().await;
    w.go(Route::Themes).await;
    // The button on the picture wears a theme at once.
    let usual = css::active();
    let card = w.node("Spotify").unwrap().rect;
    w.at(card.center());
    w.frames(40);
    w.save("63-themes-over");
    i18n::set(i18n::Language::Russian);
    w.frames(40);
    w.save("63-themes-over-ru");
    i18n::set(i18n::Language::English);
    w.frames(40);
    w.click("Use “Spotify”");
    w.wait().await;
    assert!(css::spotify() && w.desk().route == Route::Themes);
    w.save("63-themes-spotify");
    assert!(!label(&w, "From the theme"), "there is no cover behind the panels");
    let card = w.node("Liquid Glass").unwrap().rect;
    w.at(card.center());
    w.frames(40);
    w.click("Use “Liquid Glass”");
    w.wait().await;
    assert!(!css::spotify() && css::active() == usual);
    // A theme without a background of its own shows the usual one instead of the music.
    w.click("From the theme");
    w.wait().await;
    assert!(css::active().wallpaper_alpha() == 0. && css::active().has_custom_bg());
    w.save("63-themes-glass-own-background");
    w.go(Route::home()).await;
    w.save("63-home-own-background");
    w.go(Route::Themes).await;
    w.click("From the music");
    w.wait().await;
    assert!(css::active() == usual);
    // A color theme needs one press, and its colors come slowly.
    w.scroll_to("Nord", 700.).await;
    w.click("Nord");
    w.frames(5);
    let between = css::active();
    w.wait().await;
    let nord = css::active();
    assert!(w.desk().route == Route::Themes && nord.accent != usual.accent && between.accent != nord.accent);
    assert!(folder.join("nord.css").is_file() && w.desk().extra.color_theme() == Some("nord"));
    // The cover lies over its background until the listener wants to see that.
    assert_eq!(nord.wallpaper_alpha(), 1.);
    w.save("63-themes-nord-music");
    w.click("From the theme");
    w.wait().await;
    assert!(w.desk().extra.theme_choice("background") == "From the theme" && css::active().wallpaper_alpha() == 0.);
    w.save("63-themes-nord");
    w.go(list("m_rain")).await;
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    w.save("63-themes-nord-queue");
    w.desk().v.pane = Pane::None;
    w.go(Route::Themes).await;
    // Only those that are here.
    w.scroll_to("Colors", 300.).await;
    w.click("Installed");
    w.wait().await;
    assert!(!label(&w, "Dracula") && label(&w, "Nord") && label(&w, "New color theme"));
    // Its page is behind the dots.
    let tile = w.node("Nord").unwrap().rect;
    w.at(tile.center());
    w.frames(40);
    w.save("63-themes-colors-over");
    w.click("About this theme");
    w.wait().await;
    assert!(w.desk().route == Route::Theme("nord".into()));
    w.save("63-theme-page-colors");
    w.click("Remove theme");
    w.wait().await;
    assert!(!folder.join("nord.css").exists() && w.desk().extra.color_theme().is_none());
    assert!(label(&w, "Use theme") && !label(&w, "Open file"), "it can be had again");
    w.save("63-theme-page-use");
    w.click("Use theme");
    w.wait().await;
    w.go(Route::Themes).await;
    w.scroll_to("Colors", 300.).await;
    w.click("All");
    w.wait().await;
    // The shape of the theme in use is changed on the other tab. Its card and its page lead there. There is
    // no other theme because of that.
    w.scroll_up().await;
    let card = w.node("Liquid Glass").unwrap().rect;
    w.at(card.center());
    w.frames(40);
    w.save("63-themes-over-worn");
    w.click("Theme settings");
    w.wait().await;
    assert!(w.desk().route == Route::Themes && w.desk().themes.adjusting && !label(&w, "Nord"));
    w.save("63-appearance");
    w.click("Themes");
    w.wait().await;
    assert!(!w.desk().themes.adjusting && label(&w, "Liquid Glass"));
    w.click("Liquid Glass");
    w.wait().await;
    w.click("Theme settings");
    w.wait().await;
    assert!(w.desk().route == Route::Themes && w.desk().themes.adjusting);
    w.scroll_to("Corners of the panels", 400.).await;
    w.save("63-theme-shape");
    let slide = |w: &mut Walk, name: &str, part: f32| {
        let slider = w.host.ctx.access_nodes().iter().rev().find(|n| n.label == name && n.rect.width() > 60.).map(|n| n.rect).expect("a slider");
        w.press(vec2(slider.left() + slider.width() * part, slider.center().y));
    };
    slide(&mut w, "Corners of the panels", 0.05);
    slide(&mut w, "Height of a song", 0.8);
    w.wait().await;
    let look = w.desk().look;
    let kept = w.desk().extra.shapes["liquid-glass"].clone();
    assert!(look.radius < 6. && look.row > 60. && kept["--radius"] == look.radius && kept["--row-height"] == look.row && kept.len() == 2, "{kept:?}");
    w.save("63-theme-shape-changed");
    for (name, route, pane) in [("list", list("m_rain"), Pane::Queue), ("home", Route::home(), Pane::None), ("settings", Route::Settings, Pane::None)] {
        w.go(route).await;
        w.desk().v.pane = pane;
        w.wait().await;
        w.save(&format!("63-own-{name}"));
        w.desk().v.pane = Pane::None;
    }
    // Spotify has a shape and settings of its own. The tab changes with the theme.
    w.adjust().await;
    assert!(label(&w, "Refraction") && label(&w, "Blurred artwork") && !label(&w, "Color from the cover"));
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.wait().await;
    assert_eq!(w.desk().look, Look::usual(Skin::Spotify));
    assert!(label(&w, "Color from the cover") && !label(&w, "Refraction") && !label(&w, "Blurred artwork") && !label(&w, "Reset theme settings"));
    w.scroll_up().await;
    w.save("63-appearance-spotify");
    slide(&mut w, "Color from the cover", 0.02);
    w.wait().await;
    assert!(w.desk().extra.theme_number("cover-color") < 8.);
    w.scroll_to("Reset theme settings", 600.).await;
    w.go(list("m_rain")).await;
    w.save("63-spotify-without-color");
    w.adjust().await;
    // The zoom level further down has a button with that name too.
    let reset = w.top("Reset");
    w.press(reset);
    w.wait().await;
    assert_eq!(w.desk().extra.theme_number("cover-color"), 100.);
    w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
    w.wait().await;
    w.scroll_to("Corners of the panels", 400.).await;
    for _ in 0..2 {
        let reset = w.top("Reset");
        w.press(reset);
        w.wait().await;
    }
    assert!(w.desk().look == Look::usual(Skin::Glass) && w.desk().extra.shapes["liquid-glass"].is_empty());
    // A color theme of the listener's own begins with the colors that are shown, and is changed on its page.
    w.scroll_up().await;
    w.click("Themes");
    w.wait().await;
    w.scroll_to("Open folder", 500.).await;
    assert!(w.host.ctx.access_nodes().iter().filter(|n| n.label == "Open folder").count() == 1 && label(&w, "Open file"));
    w.save("63-themes-below");
    i18n::set(i18n::Language::Russian);
    w.frames(40);
    w.save("63-themes-below-ru");
    w.scroll_up().await;
    w.save("63-themes-ru");
    i18n::set(i18n::Language::English);
    w.frames(40);
    w.scroll_to("New color theme", 400.).await;
    w.click("New color theme");
    w.wait().await;
    let mine = folder.join("my-colors.css");
    let text = std::fs::read_to_string(&mine).expect("a file to write in");
    assert!(w.desk().route == Route::Theme("my-colors".into()) && w.desk().extra.color_theme() == Some("my-colors"));
    assert!(css::active().accent == nord.accent && label(&w, "Suggest for everyone") && label(&w, "Open file"));
    w.save("63-theme-page-new");
    // As long as it is as it began there is no second one.
    w.go(Route::Themes).await;
    w.scroll_to("New color theme", 400.).await;
    w.click("New color theme");
    w.wait().await;
    assert!(w.desk().route == Route::Theme("my-colors".into()) && !folder.join("my-colors-2.css").exists());
    w.scroll_to("Accent", 400.).await;
    w.save("63-theme-editor-colors");
    // The app follows the file, and says what is wrong with it. An empty one is still being written.
    w.scroll_up().await;
    let orange = format!("{text}\n:root {{ --accent: #ff8800; }}\n");
    std::fs::write(&mine, format!("{orange}\n:root {{ --shadow: 3px; --radius: 4px; --muted: #444444 }}\n")).unwrap();
    for _ in 0..3 {
        w.wait().await;
    }
    assert!(css::active().accent == Some(Color::hex(0xff8800)) && w.desk().look == Look::usual(Skin::Glass), "only its colors count");
    w.save("63-theme-page-faults");
    for content in ["", &orange] {
        std::fs::write(&mine, content).unwrap();
        for _ in 0..3 {
            w.wait().await;
        }
        assert_eq!(css::active().accent, Some(Color::hex(0xff8800)));
    }
    w.save("63-theme-page-own");
    // Its card has a way to its page.
    w.go(Route::Themes).await;
    w.scroll_to("My colors", 400.).await;
    w.save("63-themes-own");
    w.click("Dracula");
    w.wait().await;
    assert!(css::active().accent != Some(Color::hex(0xff8800)) && w.desk().route == Route::Themes);
    w.click("Default");
    w.wait().await;
    assert!(w.desk().extra.color_theme().is_none() && css::active().accent == usual.accent);
    w.click("My colors");
    w.wait().await;
    w.click("Change colors");
    w.wait().await;
    w.click("Remove theme");
    w.wait().await;
    assert!(!mine.exists() && folder.join("removed/my-colors.css").is_file(), "work of one's own is kept");
    assert!(w.desk().route == Route::Themes && w.desk().extra.color_theme().is_none());
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.wait().await;
    // A file from anywhere. Its name may be that of an official theme.
    let dropped = std::env::temp_dir().join(format!("rustify-drop-{}", std::process::id()));
    std::fs::create_dir_all(&dropped).unwrap();
    let file = dropped.join("Spotify.css");
    std::fs::write(&file, "/** @name Rainy Night */\n:root { --accent: #88aaff; --bg-top: #101828; --bg-bottom: #080c14 }").unwrap();
    {
        let Walk { app, host, .. } = &mut w;
        app.0.add_theme(&mut host.ctx, &file);
    }
    w.wait().await;
    assert!(css::active().accent == Some(Color::hex(0x88aaff)) && w.desk().extra.color_theme() == Some("spotify-2"));
    // One for a newer Rustify changes nothing. The same file with a byte order mark is still the same.
    let file = dropped.join("ivy.css");
    let mut drop = |w: &mut Walk, css: &str| {
        std::fs::write(&file, css).unwrap();
        let Walk { app, host, .. } = w;
        app.0.add_theme(&mut host.ctx, &file);
    };
    drop(&mut w, "/** @name Ivy\n * @needs 99.0.0 */\n:root { --accent: #22ff44 }");
    w.wait().await;
    assert!(css::active().accent == Some(Color::hex(0x88aaff)) && !folder.join("ivy.css").exists());
    w.save("63-themes-too-new");
    for _ in 0..2 {
        drop(&mut w, "\u{feff}/** @name Ivy */\r\n:root { --accent: #22ff44 }");
        w.wait().await;
        assert!(css::active().accent == Some(Color::hex(0x22ff44)) && w.desk().extra.color_theme() == Some("ivy"));
    }
    assert!(!folder.join("ivy-2.css").exists());
    // What once was a theme of somebody else brings its colors, and only those.
    drop(&mut w, "/** @name Ivy\n * @base glass\n * @colors nord */\n:root { --radius: 3px }");
    w.wait().await;
    assert!(w.desk().extra.color_theme() == Some("ivy-2") && css::active().accent == nord.accent);
    assert!(css::spotify() && w.desk().look == Look::usual(Skin::Spotify));
    drop(&mut w, "/** @name Sharp\n * @base glass */\n:root { --radius: 3px }");
    w.wait().await;
    assert!(w.desk().extra.color_theme() == Some("ivy-2") && !folder.join("ivy-3.css").exists(), "there is no color in it");
    let _ = std::fs::remove_dir_all(&dropped);
    // A new color theme changes nothing by itself.
    let shown = css::active();
    w.desk().v.pane = Pane::None;
    w.go(Route::Themes).await;
    w.scroll_to("New color theme", 700.).await;
    w.click("New color theme");
    w.wait().await;
    assert!(w.desk().route == Route::Theme("my-colors".into()) && css::active() == shown, "{}", std::fs::read_to_string(folder.join("my-colors.css")).unwrap());
    assert!(label(&w, "Suggest for everyone"));
    w.app.0.use_theme_named(&mut w.host.ctx, "spotify-2");
    w.wait().await;
    assert_eq!(css::active().accent, Some(Color::hex(0x88aaff)));
    w.go(Route::home()).await;
    w.click("Themes");
    w.wait().await;
    assert!(w.desk().route == Route::Themes, "the button of the bar above");
    w.save("63-themes-spotify-own");
    // The settings know the way.
    w.go(Route::Settings).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
    for (query, there) in [("skin", "Themes"), ("css", "Custom CSS (hot-reload)"), ("background of", "From the theme")] {
        w.desk().v.settings_query = query.into();
        w.wait().await;
        let page = w.page();
        assert!(w.host.ctx.access_nodes().iter().any(|n| n.label == there && n.rect.top() > page.bottom()), "{query} finds {there}");
        w.save(&format!("63-themes-in-settings-{query}"));
    }
    w.desk().v.settings_query.clear();
    // The file is gone: the usual colors come back.
    std::fs::remove_file(folder.join("spotify-2.css")).unwrap();
    w.host.settle(&mut w.app, 4.);
    assert!(w.desk().extra.color_theme().is_none());
    let mut w = Walk::playing(SMALL).await;
    w.adjust().await;
    w.save("63-appearance-small");
    w.click("Themes");
    w.wait().await;
    w.save("63-themes-small");
    w.scroll_to("New color theme", 300.).await;
    w.save("63-themes-small-below");
    w.go(Route::Theme("spotify".into())).await;
    w.save("63-theme-page-small");
    let _ = std::fs::remove_dir_all(&folder);
    css::set_theme(Default::default(), false);
    css::set_backdrop(false, false);
}
/// One JPEG of the theme in `LAB_OUT/pictures/<theme>/<number>.jpg`.
fn save_theme_picture(w: &Walk, id: &str, n: usize) {
    let folder = w.out.join("pictures").join(id);
    std::fs::create_dir_all(&folder).unwrap();
    let image = image::RgbaImage::from_raw(w.size.0, w.size.1, w.host.pixels()).expect("a full frame");
    let mut file = std::io::BufWriter::new(std::fs::File::create(folder.join(format!("{n}.jpg"))).unwrap());
    image::DynamicImage::from(image).to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut file, 88)).unwrap();
}

/// The pictures of the gallery: a playlist, Home, an artist, the lyrics, the gallery of themes and
/// their settings in every theme. The Themes workflow publishes them. `LAB_OUT` gets
/// `pictures/<theme>/<number>.jpg`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn pictures_of_the_themes() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let files = std::fs::read_dir(folder).unwrap().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "css"));
    let mut themes: Vec<_> = files.filter(|p| std::fs::read_to_string(p).unwrap().contains("@base")).map(|p| p.file_stem().unwrap().to_str().unwrap().to_owned()).collect();
    themes.sort();
    let mut w = Walk::scaled((1280, 800), 1.15).await;
    w.play("water", 1, 74_000, true).await;
    w.go(Route::Themes).await;
    for id in &themes {
        w.app.0.use_theme_named(&mut w.host.ctx, id);
        // A background is part of the theme here. Without one the cover is seen as always.
        css::set_backdrop(css::theme_has_bg(), false);
        let mut views = vec![(list("m_rain"), Pane::None), (Route::home(), Pane::None), (Route::item("spotify:artist:juno"), Pane::Queue), (Route::home(), Pane::Lyrics)];
        // That version has a light side too, and writes the name of the listener below its sidebar.
        let account = w.desk().pages.get(&Route::Profile).cloned();
        if css::apple() {
            // Home shows most of it, so that comes first.
            views.swap(0, 1);
            views.push((Route::home(), Pane::None));
            w.desk().pages.insert(Route::Profile, Arc::new(Page::Profile(Default::default())));
        }
        let count = views.len();
        for (n, (route, pane)) in views.into_iter().enumerate() {
            w.desk().extra.appearance = if n == 4 { Appearance::Light } else { Appearance::Dark };
            w.go(route.clone()).await;
            if let Some(Page::List(l)) = w.desk().pages.get_mut(&route).map(Arc::make_mut) {
                l.made_for.clear()
            }
            w.desk().v.pane = pane;
            w.at(Vec2::ZERO);
            w.wait().await;
            w.host.settle(&mut w.app, 1.);
            save_theme_picture(&w, id, n + 1);
            w.desk().v.pane = Pane::None;
        }
        // The page where themes and color themes are chosen.
        w.desk().extra.appearance = Appearance::Dark;
        w.desk().themes.adjusting = false;
        w.go(Route::Themes).await;
        w.scroll_up().await;
        w.at(Vec2::ZERO);
        w.wait().await;
        w.host.settle(&mut w.app, 1.);
        save_theme_picture(&w, id, count + 1);
        // The settings of the theme: corners, sizes and what belongs to the version.
        w.adjust().await;
        let (anchor, at) = if css::apple() { ("Corners of buttons", 260.) } else { ("Corners of the panels", 230.) };
        w.scroll_to(anchor, at).await;
        w.at(Vec2::ZERO);
        w.wait().await;
        w.host.settle(&mut w.app, 1.);
        save_theme_picture(&w, id, count + 2);
        w.desk().extra.appearance = Default::default();
        if let Some(account) = account {
            w.desk().pages.insert(Route::Profile, account);
        }
    }
    css::set_theme(Default::default(), false);
    css::set_backdrop(false, false);
}

/// The update offer and the release notes in every theme, dark and light.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn update_views_in_every_theme() {
    for skin in [Skin::Glass, Skin::Spotify, Skin::Apple] {
        let tag = match skin {
            Skin::Glass => "glass",
            Skin::Spotify => "spotify",
            Skin::Apple => "apple",
        };
        for (appearance, mode) in [(Appearance::Dark, "dark"), (Appearance::Light, "light")] {
            if skin != Skin::Apple && appearance == Appearance::Light {
                continue;
            }
            let mut w = Walk::playing((1340, 844)).await;
            w.app.0.set_skin(&mut w.host.ctx, skin);
            w.desk().extra.appearance = appearance;
            w.go(Route::home()).await;
            w.desk().v.pane = Pane::None;
            w.at(Vec2::ZERO);
            w.desk().updater.preview_offer("0.2.2", 12_345_678);
            w.frames(45);
            w.host.settle(&mut w.app, 1.);
            w.save(&format!("update-{tag}-{mode}"));
            w.desk().updater = Default::default();
            w.desk().news = Some(crate::updater::News::preview());
            w.frames(45);
            w.host.settle(&mut w.app, 1.);
            w.save(&format!("news-{tag}-{mode}"));
        }
    }
}

/// The screenshots of the README: Home, the gallery of themes, their colors, their settings, an
/// artist, the equalizer and the Music version. `LAB_OUT` receives `<name>.png`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn screenshots_for_readme() {
    let mut w = Walk::playing((1340, 844)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
    w.desk().extra.appearance = Appearance::Dark;
    w.desk().extra.set_color_theme(None);
    w.desk().extra.theme_colors.clear();
    w.desk().extra.theme_settings.clear();
    w.desk().extra.shapes.clear();
    css::set_backdrop(false, false);
    w.desk().v.pane = Pane::None;
    w.at(Vec2::ZERO);

    w.go(Route::home()).await;
    w.wait().await;
    w.save("home");

    w.go(Route::Themes).await;
    w.scroll_up().await;
    w.wait().await;
    w.save("themes");

    w.scroll_to("Colors", 150.).await;
    w.at(Vec2::ZERO);
    w.wait().await;
    w.save("colors");

    w.adjust().await;
    w.scroll_to("Corners of the panels", 230.).await;
    w.at(Vec2::ZERO);
    w.wait().await;
    w.save("appearance");

    w.go(Route::item("spotify:artist:juno")).await;
    w.desk().v.pane = Pane::None;
    w.at(Vec2::ZERO);
    w.wait().await;
    w.save("artist");

    w.desk().extra.eq_enabled = true;
    w.desk().extra.eq_preset = EQ_CUSTOM;
    w.desk().extra.eq_gains = [0., 0., -6., 0., 0., 0.];
    w.desk().extra.eq_effect = EqEffect::Underwater.index() as u8;
    w.go(Route::Settings).await;
    w.scroll_to("Equalizer", 110.).await;
    w.at(vec2(330., 40.));
    w.wait().await;
    w.save("equalizer");

    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.go(Route::home()).await;
    w.desk().v.pane = Pane::None;
    w.at(Vec2::ZERO);
    w.wait().await;
    w.save("apple-music");
    w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
    css::set_theme(Default::default(), false);
    css::set_backdrop(false, false);
}
/// Songs that share a word in their names are no list to listen to: the other results of a search
/// stay out of the queue, wherever on its page the song was pressed.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_song_from_the_search_comes_alone() {
    let mut w = Walk::new(NORMAL).await;
    w.go(Route::Search("vera".into())).await;
    let page = w.desk().pages[&Route::Search("vera".into())].clone();
    let Page::Search(found) = page.as_ref() else { panic!("results") };
    assert!(found.tracks.len() > 3 && page.playback().is_none());
    for filter in [0, 1] {
        w.desk().v.search_filter = filter;
        // The second song has the name of its album, which is on the page too.
        for song in [&found.tracks[0], &found.tracks[2]] {
            w.wait().await;
            let row = w.host.ctx.access_nodes().iter().find(|n| n.label.contains(&song.title) && n.rect.left() > 330. && n.rect.height() > 30.).expect("a row").rect;
            // The album in the middle of the row is a link.
            w.press(vec2(row.left() + 300., row.center().y));
            w.wait().await;
            let audio = w.desk().audio.clone();
            assert_eq!(audio.now_playing.as_ref().map(|t| &t.uri), Some(&song.uri), "filter {filter}");
            let next: Vec<_> = audio.upcoming.iter().map(|i| i.track.title.clone()).collect();
            assert!(next.is_empty() && audio.context_uri.is_empty(), "{next:?} would follow");
            assert_eq!(audio.context_label, song.title);
        }
    }
}
/// Back and forward are two halves of one button, and Home stands next to the search.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_line_above_the_page() {
    let mut w = Walk::scaled((1500, 900), 1.5).await;
    let (back, forward) = (w.node("Back").is_none(), w.node("Forward").is_none());
    assert!(back && forward, "there is nowhere to go yet");
    w.go(list("m_rain")).await;
    w.go(Route::item("spotify:artist:juno")).await;
    w.desk().history_back();
    w.wait().await;
    let [back, forward, home, field] = ["Back", "Forward", "Home", "Search"].map(|n| {
        let all = w.host.ctx.access_nodes().iter().filter(|x| x.label == n && x.rect.top() < 70.);
        all.map(|x| x.rect).max_by(|a, b| a.left().total_cmp(&b.left())).unwrap_or_else(|| panic!("no {n:?} above the page"))
    });
    assert!(back.right() == forward.left() && back.width() == forward.width(), "{back:?} {forward:?}");
    assert!(forward.right() < home.left() && home.right() < field.left() && field.left() - home.right() < 16., "{home:?} {field:?}");
    assert!(w.host.ctx.access_nodes().iter().filter(|x| x.label == "Home").count() == 1, "it left the panel");
    w.at(vec2(700., 500.));
    w.frames(30);
    w.save("62-line-rest");
    w.at(back.center());
    w.frames(30);
    w.save("62-line-back");
    w.at(forward.center());
    for n in 0..8 {
        w.frames(2);
        w.save(&format!("62-line-flows-{n}"))
    }
    w.frames(20);
    w.save("62-line-forward");
    w.at(back.center());
    w.events(&[E::PointerDown]);
    for n in 0..4 {
        w.frames(4);
        w.save(&format!("62-line-press-{n}"))
    }
    w.events(&[E::PointerUp]);
    w.wait().await;
    assert_eq!(w.uri(), Route::home().uri(), "one step back from the playlist");
    w.save("62-line-home");
    assert!(w.host.ctx.access_nodes().iter().all(|x| x.label != "Back"));
    w.press(forward.center());
    w.wait().await;
    assert_eq!(w.uri(), "spotify:playlist:m_rain");
    w.at(home.center());
    w.events(&[E::PointerDown]);
    w.frames(12);
    w.save("62-line-home-held");
    w.events(&[E::PointerUp]);
    w.wait().await;
    assert_eq!(w.uri(), Route::home().uri());
    // The narrowest page there is.
    let mut w = Walk::playing(SMALL).await;
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    w.save("62-line-small");
    let field = w.desk().v.search_rect;
    assert!(field.width() > 90., "{field:?}");
}
/// The buttons of the dialogs, at rest and under the finger. Red is for what cannot be undone.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn dialogs_have_buttons_of_their_kind() {
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "spotify")] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        let edit = Menu::Edit { uri: String::new(), name: "Road trip".into(), desc: String::new(), original_name: String::new(), original_desc: String::new(), folder: false };
        for (menu, name, sure) in [
            (Menu::Logout, "sign-out", "Sign out"),
            (Menu::Delete("spotify:playlist:m_road".into(), "Дорога домой".into()), "delete", "Delete"),
            (Menu::Clear, "clear", "Clear"),
            (edit, "create", "Create"),
        ] {
            w.at(Vec2::ZERO);
            w.app.0.popup(&mut w.host.ctx, menu);
            w.wait().await;
            w.save(&format!("59-{tag}-{name}"));
            let [cancel, sure] = ["Cancel", sure].map(|n| w.node(n).unwrap_or_else(|| panic!("{tag} {name}: no {n:?}")).rect);
            assert!((cancel.center().y - sure.center().y).abs() < 0.6 && !cancel.intersects(&sure), "{tag} {name}: side by side");
            // Held a little off the middle, which stretches it. Let go outside, nothing happens.
            w.at(sure.center());
            w.events(&[E::PointerDown]);
            w.at(sure.center() + vec2(12., 3.));
            w.frames(14);
            w.save(&format!("59-{tag}-{name}-held"));
            w.at(vec2(4., 300.));
            w.events(&[E::PointerUp]);
            w.frames(2);
            assert!(w.desk().v.menu.is_some(), "{tag} {name}: still open");
            w.press(cancel.center());
            w.wait().await;
            assert!(w.desk().v.menu.is_none(), "{tag} {name}: closed");
        }
    }
}
/// The recent searches end above the player, whose DJ button takes their place with one press.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn recent_searches_and_the_dj_share_the_window() {
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "spotify")] {
        for size in [(900, 640), NORMAL, (1900, 1000)] {
            let mut w = Walk::playing(size).await;
            w.app.0.set_skin(&mut w.host.ctx, skin);
            let tag = format!("{tag}-{}", size.0);
            for count in [2, 14] {
                w.desk().extra.local_recent = fixture::all_tracks()[..count].iter().map(recent_item_from_track).collect();
                w.key(Key::Char('k'), true, false);
                w.wait().await;
                w.save(&format!("58-{tag}-recent-{count}"));
                let (end, bar) = (w.node("Browse categories").expect("the list is open").rect, w.desk().v.floating[0]);
                assert!(end.bottom() + 12. <= bar.top(), "{tag}: {end:?} {bar:?}");
                assert!(end.bottom() < size.1 as f32 * 0.8, "{tag}: it leaves some of the page in sight, {end:?}");
                if count == 2 {
                    w.tap(Key::Escape);
                    w.wait().await;
                }
            }
            let dj = w.find("Spotify DJ").expect("the DJ button");
            assert!(w.desk().v.floating[0].contains(dj), "{tag}: it is in the player");
            w.press(dj);
            w.wait().await;
            w.save(&format!("58-{tag}-dj"));
            let (b, bar) = (w.desk().dj.bounds, w.desk().v.floating[0]);
            assert!(!w.desk().v.search_history_open);
            assert!(w.desk().dj.open && b.bottom() <= bar.top() && b.top() >= 0., "{tag}: {b:?} {bar:?}");
            w.key(Key::Char('k'), true, false);
            w.wait().await;
            assert!(!w.desk().dj.open && w.desk().v.search_history_open, "{tag}: the search takes its place");
        }
    }
}
/// Next to the search of the Spotify version a name slides out over the buttons behind it, and
/// they are still found below it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn names_slide_out_next_to_the_search() {
    const PLACES: [&str; 3] = ["Themes", "Recents", "Local files"];
    for (size, tag) in [((760, 540), "small"), (NORMAL, "normal"), (WIDE, "wide")] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
        w.wait().await;
        assert!(w.node("Mini player").is_none() && w.node("Full screen").is_none(), "{tag}: they are in the menu");
        let places = |w: &Walk| PLACES.map(|name| w.node(name).unwrap_or_else(|| panic!("{tag}: no {name:?}")).rect);
        let before = places(&w);
        let field = w.desk().v.search_rect;
        assert!(field.right() < before[0].left() && before.is_sorted_by(|a, b| (a.right() - b.left()).abs() < 0.01), "{tag}: {field:?} {before:?}");
        assert!(before.iter().all(|b| b.height() == 64. && b.width() == 58.), "{tag}: {before:?}");
        assert!(before[2].right() < w.node("Profile and settings").unwrap().rect.left(), "{tag}: {before:?}");
        w.save(&format!("64-{tag}-rest"));
        for (n, a) in before.iter().enumerate() {
            w.at(a.center());
            w.frames(7);
            w.save(&format!("64-{tag}-{n}-comes"));
            w.frames(50);
            w.save(&format!("64-{tag}-{n}-there"));
            assert_eq!(places(&w), before, "{tag}: nothing moves");
            // It goes as softly as it came: no frame takes much of it, least of all the last ones.
            let spot = (a.center() - vec2(18., 0.)) * w.host.ctx.pixels_per_point;
            let ground = |w: &Walk| w.host.pixels()[(spot.y as usize * w.size.0 as usize + spot.x as usize) * 4] as i32;
            let mut seen = vec![ground(&w)];
            w.at(vec2(before[0].left() - 300., 300.));
            for frame in 0..60 {
                seen.push(ground(&w));
                if frame % 4 == 0 && frame < 28 {
                    w.save(&format!("64-{tag}-{n}-goes-{:02}", frame));
                }
                w.frames(1);
            }
            let (from, to) = (seen[0], seen[60]);
            let most = seen.windows(2).map(|s| (s[0] - s[1]).abs()).max().unwrap();
            assert!(from - to > 20 && most * 6 <= from - to, "{tag} {n}: {most} at once, {seen:?}");
        }
        for (n, route) in [(0, Route::Themes), (1, Route::Recents(0)), (2, Route::Files)] {
            // From the button before it, whose name lies over this one, and no further than its corner.
            w.at(before[n.max(1) - 1].center());
            w.frames(50);
            w.press(before[n].min + vec2(0.5, 0.5));
            w.wait().await;
            assert_eq!(w.desk().route, route, "{tag}");
        }
    }
}
/// A panel next to the page leaves what is on the page where it is, whatever the scale.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_panel_does_not_move_the_page() {
    for ppp in [1., 1.09, 1.1, 1.25] {
        let mut w = Walk::scaled((1500, 900), ppp).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
        w.play("water", 1, 74_000, true).await;
        for (route, name) in [(Route::home(), "Daily Mix 1"), (list("kitchen"), "The Other Shore"), (Route::Search("water".into()), "All")] {
            w.go(route).await;
            for n in 0..20 {
                w.desk().extra.library_width = 281. + n as f32 * 0.7;
                let [closed, open] = [Pane::None, Pane::Details].map(|pane| {
                    w.desk().v.pane = pane;
                    w.frames(4);
                    let page = w.desk().v.library_edge.right();
                    let all = w.host.ctx.access_nodes().iter().filter(|n| n.label == name && n.rect.left() > page);
                    all.map(|n| n.rect.left()).reduce(f32::min).unwrap_or_else(|| panic!("no widget named {name:?}"))
                });
                assert!((closed - open).abs() < 0.05, "{name} at {ppp}, library {n}: {closed} {open}");
            }
        }
    }
}
/// The cover of a card lands where the page has it, also when the page comes late, and nothing
/// about it changes at once after that.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn covers_land_without_a_jolt() {
    for (skin, ppp) in [(Skin::Spotify, 1.), (Skin::Spotify, 1.09), (Skin::Glass, 1.), (Skin::Glass, 1.25)] {
        for name in ["Daily Mix 3", "Juno Vale"] {
            let mut w = Walk::scaled((1500, 1000), ppp).await;
            w.app.0.set_skin(&mut w.host.ctx, skin);
            w.wait().await;
            let p = w.host.ctx.access_nodes().iter().find(|n| n.label == name && n.rect.left() > 330.).expect("a card").rect.center();
            w.press(p);
            w.at(Vec2::ZERO);
            let (mut old, mut landed): (Vec<u8>, _) = (Vec::new(), 0);
            for n in 0..90 {
                w.frames(1);
                tokio::time::sleep(Duration::from_millis(12)).await;
                let v = &w.desk_ref().v;
                let Some(hero) = v.hero_current.as_ref().map(|h| h.1) else { continue };
                if let Some(to) = v.cover_morph.as_ref().map(|m| m.to) {
                    assert!((hero.min - to.min).length() < 0.01 && (hero.size() - to.size()).length() < 0.01, "{skin:?} {ppp} {name}: {hero:?} {to:?}");
                }
                let now = w.host.pixels();
                // Within the circle of an artist too.
                let a = Rect::from_center_size(hero.center() * ppp, hero.size() * ppp * 0.7);
                let (x, y) = (a.left() as usize..a.right() as usize, a.top() as usize..a.bottom() as usize);
                let width = w.size.0 as usize;
                let most = y.flat_map(|y| x.clone().map(move |x| (y * width + x) * 4)).filter(|_| !old.is_empty()).map(|i| (0..3).map(|c| now[i + c].abs_diff(old[i + c])).max().unwrap()).max();
                old = now;
                // The page is there and the cover has flown for longer than it takes.
                landed += 1;
                if landed > 18 {
                    assert!(most.unwrap_or(0) < 40, "{skin:?} {ppp} {name}, frame {n}: a jump of {most:?}")
                }
            }
            assert!(landed > 40 && w.desk().v.cover_morph.is_none(), "{skin:?} {ppp} {name}: {landed}")
        }
    }
}
/// The lyrics of the big player are in their place from the first frame to the last, at the line
/// that is sung, however the rest moves.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn lyrics_stay_while_the_player_moves() {
    for (skin, full, size) in [(Skin::Spotify, true, NORMAL), (Skin::Glass, true, NORMAL), (Skin::Glass, false, NORMAL), (Skin::Spotify, false, SMALL), (Skin::Glass, false, SMALL)] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        if full { w.desk().full_screen() } else { w.desk().expand_player() }
        w.wait().await;
        let lines = ["It's a long wa", "A long way dow", "I count the st", "And start agai", "Your coat stil", "The kettle cli", "I leave the ha", "The road is th", "The river does"];
        let words = |w: &Walk| {
            let all = w.host.ctx.access_nodes().iter().filter_map(|n| Some((lines.iter().position(|l| n.label.starts_with(l))?, n.rect)));
            all.map(|(n, r)| (n, (r.left() * 50.).round() as i32, (r.top() * 50.).round() as i32)).collect::<Vec<_>>()
        };
        for ms in [74_000, 20_000] {
            w.desk().player.seek_ms(ms);
            w.wait().await;
            let mut seen: Vec<Vec<_>> = Vec::new();
            for part in ["open", "close", "again", "leave", "enter"] {
                match part {
                    "leave" | "enter" => w.desk().v.expanded = part == "enter",
                    _ => {
                        let mode = w.desk().v.stage.mode;
                        w.desk().show_mode(1 - mode)
                    }
                }
                for _ in 0..40 {
                    w.frames(1);
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    seen.push(words(&w))
                }
                w.wait().await;
            }
            w.desk().show_mode(0);
            w.wait().await;
            seen.retain(|v| !v.is_empty());
            assert!(seen.len() > 60 && seen.iter().all(|v| *v == seen[0]), "{skin:?} {full} {size:?} {ms}: {:?}", seen.iter().collect::<HashSet<_>>());
        }
    }
}
/// Menus come out of the button or the line they belong to and flow back into it, also after a choice.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn menus_grow_and_flow_back() {
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "sp")] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.go(list("m_rain")).await;
        let row = w.top("Cabin 412");
        w.at(row);
        w.wait().await;
        let dots = w.host.ctx.access_nodes().iter().find(|n| n.label == "Song options" && (n.rect.center().y - row.y).abs() < 40.).expect("three dots in the line").rect;
        w.press(dots.center());
        for n in 0..8 {
            w.frames(3);
            w.save(&format!("menu-0-{tag}-row-{n}"));
        }
        w.wait().await;
        assert_eq!(w.desk().v.menu_anchor, Some(dots), "{tag}");
        w.save(&format!("menu-1-{tag}-row"));
        let sub = w.find("Add to playlist").expect("a line with more behind it");
        w.at(sub);
        for n in 0..3 {
            w.frames(4);
            w.save(&format!("menu-2-{tag}-sub-{n}"));
        }
        w.wait().await;
        w.save(&format!("menu-3-{tag}-sub"));
        // Back over another line the submenu goes, and the menu stays.
        let next = w.find("Add to queue").expect("a line without more");
        w.at(next);
        w.wait().await;
        assert!(w.desk().v.menu.is_some() && w.desk().v.submenu.is_none(), "{tag}: only the submenu goes");
        let queued = |w: &mut Walk| w.desk().audio.upcoming.iter().filter(|u| matches!(u.source, rustify_player::UpcomingSource::UserQueue(_))).count();
        let before = queued(&mut w);
        w.click("Add to queue");
        for n in 0..4 {
            w.frames(2);
            w.save(&format!("menu-4-{tag}-chosen-{n}"));
            assert!(w.desk().menu_leaves(), "{tag}: it flows back after a choice");
        }
        // On its way out it is in nobody's way: another menu opens at once.
        w.right_press(row);
        w.frames(6);
        w.save(&format!("menu-5-{tag}-again"));
        w.wait().await;
        assert!(w.desk().v.menu.is_some() && !w.desk().menu_leaves() && w.desk().v.menu_anchor.is_none(), "{tag}: a second menu");
        assert!(w.desk().v.submenu.is_none(), "{tag}: lines that grew past the pointer open nothing");
        assert_eq!(queued(&mut w), before + 1, "{tag}: one press adds one song");
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.desk().v.menu.is_none() && w.desk().v.menu_exit.is_none(), "{tag}: nothing is left");
    }
}
/// The menu of the player goes back into its button bit by bit, up to the last frame.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_menu_of_the_player_flows_back() {
    use rust_glass::widgets::popup::popup_cover;
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "sp")] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.wait().await;
        w.click("More controls");
        w.wait().await;
        w.save(&format!("more-{tag}-open"));
        w.tap(Key::Escape);
        let mut covers = vec![1.];
        for n in 0..40 {
            w.save(&format!("more-{tag}-back-{n:02}"));
            covers.push(popup_cover(&mut w.host.ctx, Desk::more_id()));
            w.frames(1);
        }
        let step = covers.windows(2).map(|c| c[0] - c[1]).fold(0., f32::max);
        assert!(covers.last() == Some(&0.) && step < 0.25, "{tag}: it goes at once: {covers:?}");
        assert!(covers.windows(2).all(|c| c[1] <= c[0]), "{tag}: it comes back: {covers:?}");
        // One that is asked for on its way back does not flash.
        w.click("More controls");
        w.wait().await;
        w.tap(Key::Escape);
        w.frames(9);
        let left = popup_cover(&mut w.host.ctx, Desk::more_id());
        assert!(left > 0. && left < 1., "{tag}: {left}");
        w.click("More controls");
        for n in 0..8 {
            w.save(&format!("more-{tag}-again-{n}"));
            w.frames(1);
        }
        w.wait().await;
        assert_eq!(popup_cover(&mut w.host.ctx, Desk::more_id()), 1.);
        w.tap(Key::Escape);
        w.wait().await;
    }
}
/// The key on the player opens a menu that moves the song, or all songs, into another key.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_song_goes_into_another_key() {
    use crate::transpose::MusicKey;
    for (tag, skin) in [("glass", Skin::Glass), ("sp", Skin::Spotify)] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.wait().await;
        let song = w.desk().audio.now_playing.clone().expect("a song");
        let tempo = w.desk().tempo(&song.uri).cloned().expect("the bar asked for the tempo");
        let own = MusicKey::camelot(&tempo.key).expect("a key");
        let on_bar = |key: MusicKey| format!("{} {}", tr("Key"), key.place());
        let shift = |w: &mut Walk| w.desk().extra.transpose.of(&song.uri);
        w.click(&on_bar(own));
        for f in 0..6 {
            w.save(&format!("key-{tag}-open-{f}"));
            w.frames(4);
        }
        w.wait().await;
        w.save(&format!("key-{tag}-0"));
        assert!(w.node(&own.name()).is_some(), "the piano names its keys");
        // A press on the bar below it closes it, also where there is nothing, and next to the key.
        let bar = w.node(&on_bar(own)).expect("the key on the bar").rect;
        let empty = |p: &Vec2| w.host.ctx.access_nodes().iter().all(|n| !n.role.clickable() || !n.rect.expand(3.).contains(*p));
        let player = w.desk_ref().v.floating[0];
        let places = (0..400).map(|n| vec2(player.left() + (n % 100) as f32 * player.width() / 100., player.bottom() - 6. - (n / 100) as f32 * 8.));
        let below = places.filter(empty).min_by(|a, b| (a.x - bar.center().x).abs().total_cmp(&(b.x - bar.center().x).abs())).expect("an empty place");
        for at in [below, bar.min + vec2(4., 4.), bar.max - vec2(6., 6.)] {
            assert!(w.host.ctx.popup_open(Desk::key_menu_id()));
            w.press(at);
            w.wait().await;
            assert!(!w.host.ctx.popup_open(Desk::key_menu_id()), "still open after a press at {at:?}, the key is at {bar:?}");
            w.click(&on_bar(own));
            w.wait().await;
        }

        w.click(&own.moved(2).name());
        w.wait().await;
        assert_eq!(shift(&mut w), 2);
        assert!(w.node(&on_bar(own.moved(2))).is_some(), "the player shows the new key");
        w.save(&format!("key-{tag}-1"));
        w.click(tr("A semitone lower"));
        w.click(tr("A semitone lower"));
        w.click(tr("A semitone lower"));
        w.wait().await;
        assert_eq!(shift(&mut w), -1);
        assert_eq!(w.desk().extra.transpose.all, 0);
        w.click(tr("For all songs"));
        w.wait().await;
        assert_eq!((w.desk().extra.transpose.all, w.desk().extra.transpose.songs.len()), (-1, 0));
        w.save(&format!("key-{tag}-2"));
        w.click(tr("A semitone higher"));
        assert_eq!((w.desk().extra.transpose.all, shift(&mut w)), (0, 0));
        w.click(&own.moved(-5).name());
        w.click(tr("Auto"));
        w.wait().await;
        assert_eq!((shift(&mut w), w.desk().extra.transpose.songs.len()), (0, 0));
        for _ in 0..14 {
            w.click(tr("A semitone higher"));
        }
        assert_eq!(shift(&mut w), 12, "an octave is the end");
        w.wait().await;
        w.save(&format!("key-{tag}-3"));
        w.tap(Key::Escape);
        for f in 0..6 {
            w.save(&format!("key-{tag}-close-{f}"));
            w.frames(4);
        }
        w.wait().await;
        assert!(w.node(tr("For all songs")).is_none());

        // The other way in, for songs whose key nobody knows.
        w.desk().mixer.tempos.clear();
        // They may be asked for once more, for a queue that has got another length.
        w.wait().await;
        w.desk().mixer.tempos.clear();
        w.click(tr("More controls"));
        w.wait().await;
        w.click(tr("Key"));
        w.wait().await;
        w.save(&format!("key-{tag}-4"));
        let (steps, piano) = (w.node(tr("A semitone lower")).is_some(), w.node(&own.name()).is_some());
        assert!(steps && !piano, "no piano without a key: {steps} {piano}, {:?}", w.desk().mixer.tempos.len());
        w.click(tr("Auto"));
        w.tap(Key::Escape);
        w.go(Route::Settings).await;
        w.scroll_to(tr("A semitone higher"), 400.).await;
        w.save(&format!("key-{tag}-5"));
    }
}
/// No two entries of a menu look the same, apart from those that take something away.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn every_entry_of_a_menu_has_a_symbol_of_its_own() {
    use menus::Menu;
    let mut w = Walk::playing((1340, 1000)).await;
    w.go(list("m_road")).await;
    let page = w.app.0.pages[&list("m_road")].clone();
    let song = page.playback().expect("songs").2[1].clone();
    let Page::List(songs) = &*page else { panic!("no playlist") };
    let id = songs.uids[1].clone();
    let item = |w: &mut Walk, kind: LibraryKind| w.desk().library().iter().find(|i| i.kind == kind).cloned().expect("one in the library");
    let (record, artist) = (item(&mut w, LibraryKind::Album), item(&mut w, LibraryKind::Artist));
    let menus = [
        ("create", Menu::Create),
        ("song", Menu::Song(Box::new(song.clone()), None)),
        ("song-in-list", Menu::Song(Box::new(song.clone()), Some(("spotify:playlist:m_road".into(), id)))),
        ("song-short", Menu::Short(Box::new(song), None)),
        ("artist", Menu::Artist { uri: artist.uri.clone(), name: artist.name.clone() }),
        ("controls", Menu::Controls),
        ("person", Menu::Profile { username: "loop".into(), own: false }),
        ("list", Menu::Details("spotify:playlist:m_road".into(), "Road".into(), true)),
        ("lib-playlist", Menu::Library(item(&mut w, LibraryKind::Playlist))),
        ("lib-folder", Menu::Library(item(&mut w, LibraryKind::Folder))),
        ("lib-artist", Menu::Library(artist)),
        ("record", Menu::Record(Box::new(record))),
    ];
    for (name, menu) in menus {
        let all = w.app.0.symbols(&menu, &w.host.ctx);
        assert!(!all.is_empty(), "{name} is empty");
        assert_eq!(all.iter().any(|(i, _)| *i == Icon::ToBottom), name == "song-in-list", "{name}");
        for (n, (icon, label)) in all.iter().enumerate() {
            let twin = all[..n].iter().find(|(i, _)| i == icon && *icon != Icon::Trash);
            assert!(twin.is_none(), "{name}: {label:?} looks like {:?}", twin.unwrap().1);
        }
        for (tag, skin) in [("glass", Skin::Glass), ("sp", Skin::Spotify), ("am", Skin::Apple)] {
            w.app.0.set_skin(&mut w.host.ctx, skin);
            w.at(vec2(500., 120.));
            w.app.0.popup(&mut w.host.ctx, menu.clone());
            w.wait().await;
            w.save(&format!("symbols-{tag}-{name}"));
            w.desk().v.menu = None;
            w.wait().await;
        }
    }
}
/// The BPM on the player open a menu that plays the song, or all songs, at another tempo.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_song_plays_at_another_tempo() {
    use crate::{song_tempo::percent, transpose::MusicKey};
    for (tag, skin) in [("glass", Skin::Glass), ("sp", Skin::Spotify)] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.wait().await;
        let song = w.desk().audio.now_playing.clone().expect("a song");
        let tempo = w.desk().tempo(&song.uri).cloned().expect("the bar asked for the tempo");
        let own = tempo.bpm.round();
        let on_bar = |bpm: f32| format!("{bpm:.0} BPM");
        let key = format!("{} {}", tr("Key"), tempo.key);
        let bpm = |w: &mut Walk| (tempo.bpm * w.desk().extra.paces.of(&song.uri)).round();
        // Each of the two tells what it is for.
        for (n, (name, hint)) in [(on_bar(own), tr("Change the tempo")), (key.clone(), tr("Change the key"))].into_iter().enumerate() {
            let a = w.node(&name).unwrap_or_else(|| panic!("{name}")).rect;
            w.at(a.center());
            w.frames(70);
            w.save(&format!("bpm-{tag}-hint-{n}"));
            assert!(!hint.is_empty());
        }
        w.click(&on_bar(own));
        for f in 0..6 {
            w.save(&format!("bpm-{tag}-open-{f}"));
            w.frames(4);
        }
        w.wait().await;
        w.save(&format!("bpm-{tag}-0"));
        assert!(w.host.ctx.popup_open(Desk::tempo_menu_id()) && !w.host.ctx.popup_open(Desk::key_menu_id()));
        assert!(w.node(&MusicKey::camelot(&tempo.key).expect("a key").name()).is_none(), "no piano here");
        // In BPM mode the recorded tempo can be the target for all songs right away.
        w.click(tr("For all songs"));
        w.wait().await;
        assert_eq!(w.desk().extra.paces.all_bpm.map(|bpm| bpm.round()), Some(own));
        w.click(tr("For all songs"));
        w.wait().await;
        assert_eq!(w.desk().extra.paces.all_bpm, None);
        for _ in 0..5 {
            w.click(tr("A little faster"));
        }
        w.wait().await;
        assert_eq!(bpm(&mut w), own + 5.);
        assert!(w.node(&on_bar(own + 5.)).is_some(), "the player shows the new tempo");
        assert_eq!(w.desk().audio.speed(), w.desk().extra.paces.of(&song.uri));
        w.save(&format!("bpm-{tag}-1"));
        // The slider: its middle is the tempo of the song.
        let slider = w.host.ctx.access_nodes().iter().filter(|n| n.label == tr("Tempo")).map(|n| n.rect).next_back().expect("a slider");
        w.press(vec2(slider.left() + slider.width() * 0.75, slider.center().y));
        w.wait().await;
        w.save(&format!("bpm-{tag}-2"));
        assert!((bpm(&mut w) - tempo.bpm * 1.25).abs() < 3., "{} of {own}", bpm(&mut w));
        assert_eq!(w.desk().extra.paces.all, 1.);
        // Neither the menu nor the player moves while it is dragged, or the slider would leave the pointer.
        let still = |w: &Walk| {
            let bpm = w.host.ctx.access_nodes().iter().find(|n| n.label.ends_with(" BPM")).expect("the tempo").rect;
            let rect = |label: &str| w.node(label).unwrap_or_else(|| panic!("{label}")).rect;
            (rect(tr("Auto")), rect(&key), bpm.right())
        };
        let (places, at) = (still(&w), |k: f32| vec2(slider.left() + slider.width() * k, slider.center().y));
        w.at(at(0.75));
        w.events(&[E::PointerDown]);
        let mut before = f32::MAX;
        for n in 0..=60 {
            w.at(at(0.75 - n as f32 * 0.01));
            w.frames(2);
            assert_eq!(still(&w), places, "{tag}: step {n}");
            let now = bpm(&mut w);
            assert!(now <= before, "{tag}: from {before} to {now}");
            before = now
        }
        // The knob ends a little before the track does.
        assert!((0.58..0.66).contains(&(before / own)), "{before} of {own}");
        w.save(&format!("bpm-{tag}-2-dragged"));
        w.at(at(0.75));
        w.events(&[E::PointerUp]);
        w.wait().await;
        w.click(tr("For all songs"));
        w.wait().await;
        let target = w.desk().extra.paces.all_bpm.expect("a BPM for all songs");
        assert!(target > own * 1.2 && w.desk().extra.paces.songs.is_empty() && w.desk().extra.paces.all == 1.);
        w.click(tr("Auto"));
        w.wait().await;
        assert_eq!((w.desk().extra.paces.all_bpm, bpm(&mut w)), (None, own));
        w.click(tr("A little slower"));
        w.wait().await;
        assert_eq!((w.desk().extra.paces.all, bpm(&mut w), w.desk().extra.paces.songs.len()), (1., own - 1., 1));
        // The key has a menu of its own, and one closes the other.
        w.tap(Key::Escape);
        for f in 0..6 {
            w.save(&format!("bpm-{tag}-close-{f}"));
            w.frames(4);
        }
        w.wait().await;
        assert!(w.node(tr("For all songs")).is_none());
        w.click(&key);
        w.wait().await;
        w.save(&format!("bpm-{tag}-3-key"));
        assert!(w.host.ctx.popup_open(Desk::key_menu_id()) && !w.host.ctx.popup_open(Desk::tempo_menu_id()));
        // Its steps move nothing either.
        let place = |w: &Walk| (w.node(tr("Auto")).expect("the menu").rect, w.node(&on_bar(own - 1.)).expect("the tempo").rect);
        let places = place(&w);
        for n in 0..12 {
            w.click(tr("A semitone higher"));
            for _ in 0..4 {
                w.frames(1);
                assert_eq!(place(&w), places, "{tag}: semitone {n}");
            }
        }
        w.save(&format!("bpm-{tag}-3-key-moved"));
        w.click(tr("Auto"));
        w.wait().await;
        w.click(&on_bar(own - 1.));
        w.wait().await;
        w.save(&format!("bpm-{tag}-4-both"));
        assert!(!w.host.ctx.popup_open(Desk::key_menu_id()), "both are open");
        if w.host.ctx.popup_open(Desk::tempo_menu_id()) {
            w.tap(Key::Escape);
            w.wait().await;
        }

        // The other way in, for songs whose tempo nobody knows. It goes by percent.
        w.wait().await;
        w.desk().mixer.tempos.clear();
        w.desk().extra.paces.bpms.clear();
        w.click(tr("More controls"));
        w.wait().await;
        w.save(&format!("bpm-{tag}-5-more"));
        w.click(tr("Tempo"));
        w.wait().await;
        w.desk().mixer.tempos.clear();
        w.desk().extra.paces.bpms.clear();
        w.click(tr("Auto"));
        for _ in 0..3 {
            w.click(tr("A little slower"));
        }
        w.wait().await;
        w.save(&format!("bpm-{tag}-6-unknown"));
        assert_eq!(percent(w.desk().extra.paces.of(&song.uri)), "−3%");
        w.tap(Key::Escape);
        w.go(Route::Settings).await;
        w.scroll_to(tr("Tempo of all songs"), 400.).await;
        w.save(&format!("bpm-{tag}-7-settings"));
        w.click(&format!("{} (1)", tr("Reset")));
        w.wait().await;
        assert!(w.desk().extra.paces.songs.is_empty());
    }
}
/// Music has no key on its player. The menu there leads to it.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_key() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    let song = w.desk().audio.now_playing.clone().expect("a song");
    for (tag, light) in [("dark", false), ("light", true)] {
        w.desk().extra.appearance = if light { Appearance::Light } else { Appearance::Dark };
        w.wait().await;
        w.click(tr("More controls"));
        w.wait().await;
        w.save(&format!("am-key-{tag}-0-menu"));
        w.click(tr("Key"));
        w.frames(5);
        w.save(&format!("am-key-{tag}-1-opens"));
        w.wait().await;
        w.click(tr("A semitone higher"));
        w.click(tr("A semitone higher"));
        w.wait().await;
        w.save(&format!("am-key-{tag}-2"));
        assert_eq!(w.desk().extra.transpose.of(&song.uri), 2, "{tag}");
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.node(tr("For all songs")).is_none(), "{tag}: it goes away");
        w.click(tr("More controls"));
        w.wait().await;
        w.save(&format!("am-key-{tag}-3-shown"));
        w.click(tr("Key"));
        w.wait().await;
        w.click(tr("Auto"));
        w.wait().await;
        assert_eq!(w.desk().extra.transpose.of(&song.uri), 0, "{tag}");
        w.tap(Key::Escape);
        w.wait().await;
        // The tempo is the line below it.
        w.click(tr("More controls"));
        w.wait().await;
        w.click(tr("Tempo"));
        w.wait().await;
        w.click(tr("A little slower"));
        w.click(tr("A little slower"));
        w.wait().await;
        w.save(&format!("am-key-{tag}-4-tempo"));
        assert!(w.desk().extra.paces.of(&song.uri) < 1., "{tag}");
        w.click(tr("Auto"));
        w.tap(Key::Escape);
        w.wait().await;
        assert!(w.desk().extra.paces == Default::default(), "{tag}");
    }
    w.desk().extra.appearance = Default::default();
}
/// The glass of Music is chosen between its light side and the Spotify player, and only there.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_glass() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    for (look, tag) in [(Appearance::Dark, "dark"), (Appearance::Light, "light")] {
        w.desk().extra.appearance = look;
        w.desk().v.pane = Pane::None;
        w.adjust().await;
        w.save(&format!("am-glass-{tag}-settings"));
        assert_eq!(w.desk().v.apple.bright, look == Appearance::Light, "the color of the playlist before is gone");
        let y = |w: &Walk, label: &str| w.host.ctx.access_nodes().iter().find(|n| n.label == label).map(|n| n.rect.top());
        let (side, clear, player) = (y(&w, "Light"), y(&w, "Clear"), y(&w, "Bring back the Spotify player"));
        assert!(side.is_some() && side < clear && clear < player, "{side:?} {clear:?} {player:?}");
        for label in ["Transparency", "Blur", "Refraction", "Edge highlights"] {
            assert!(y(&w, label).is_some(), "{label}")
        }
        for route in [Route::Settings, Route::Theme("apple-music".into()), Route::Themes] {
            w.go(route.clone()).await;
            assert!(y(&w, "Bring back the Spotify player").is_none() && y(&w, "Transparency").is_none(), "{route:?} is no place for them");
        }
        let usual = w.host.ctx.theme.glass_tint;
        for preset in ["Clear", "Default", "Tinted"] {
            w.adjust().await;
            w.scroll_to("Clear", 500.).await;
            let line = w.node("Clear").expect("the glass is there").rect.center().y;
            let at = w.host.ctx.access_nodes().iter().find(|n| n.label == preset && (n.rect.center().y - line).abs() < 1.).expect(preset).rect.center();
            w.press(at);
            w.wait().await;
            w.go(list("m_road")).await;
            w.desk().v.pane = Pane::Queue;
            w.wait().await;
            w.save(&format!("am-glass-{tag}-{}", preset.to_lowercase()));
            assert_eq!(w.host.ctx.theme.glass_tint == usual, preset == "Default", "{preset}");
            w.desk().v.pane = Pane::None
        }
        w.desk().extra.glasses.clear()
    }
    w.desk().extra.appearance = Default::default();
}
/// Music among the themes: it comes with its pictures, and its page leads to its light side.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_theme_page() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    i18n::set(i18n::Language::Russian);
    w.go(Route::home()).await;
    w.save("am-theme-0-home-ru");
    // At the top of the sidebar.
    w.click(tr("Themes"));
    w.wait().await;
    assert_eq!(w.desk().route, Route::Themes);
    w.save("am-theme-1-themes");
    w.go(Route::Theme("apple-music".into())).await;
    w.save("am-theme-3-music");
    w.click(tr("Theme settings"));
    w.wait().await;
    w.scroll_to(tr("Light"), 500.).await;
    w.click(tr("Light"));
    w.wait().await;
    w.save("am-theme-3-music-light");
    assert!(w.desk().extra.appearance == Appearance::Light && w.desk().v.apple.bright);
    w.scroll_up().await;
    w.click(tr("Themes"));
    w.wait().await;
    w.save("am-theme-2-themes-light");
    w.go(Route::Theme("apple-music".into())).await;
    w.click(tr("Next picture"));
    w.wait().await;
    w.save("am-theme-4-music-next");
    let down = [E::PointerMoved(vec2(1300., 500.)), E::Scroll(vec2(0., -500.))];
    w.events(&down);
    w.wait().await;
    w.save("am-theme-4-music-below");
    w.adjust().await;
    w.scroll_to(tr("Dark"), 300.).await;
    w.click(tr("Dark"));
    w.wait().await;
    assert!(!w.desk().v.apple.bright);
    let before = w.desk().extra.theme_switch("spotify-player");
    for on in [!before, before] {
        w.click(tr("Bring back the Spotify player"));
        w.wait().await;
        assert_eq!(w.desk().extra.theme_switch("spotify-player"), on);
    }
    // The colors of a theme are dark. They go when the light side is chosen.
    w.click(tr("Light"));
    w.wait().await;
    w.app.0.use_theme_named(&mut w.host.ctx, "sakura");
    w.wait().await;
    w.save("am-theme-6-sakura");
    assert!(w.desk().extra.color_theme().is_some() && !w.desk().v.apple.bright);
    w.click(tr("Light"));
    w.wait().await;
    assert!(w.desk().extra.color_theme().is_none() && w.desk().v.apple.bright, "the light side comes");
    w.click(tr("Dark"));
    w.wait().await;
    w.save("am-theme-5-music-dark");
    i18n::set(i18n::Language::English);
    w.desk().extra.appearance = Default::default();
}
/// The mark of the chosen filter runs to the next one, and nothing else in the line lights up.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn the_mark_runs_between_filters() {
    for (tag, skin) in [("glass", Skin::Glass), ("sp", Skin::Spotify)] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.go(Route::Search("vera".into())).await;
        // Where the mark is, by the color that only it has in the line.
        let mark = |w: &Walk, y: f32| {
            let (px, wide) = (w.host.pixels(), w.size.0 as usize);
            let line = &px[(y as usize - 12) * wide * 4..][..wide * 4];
            let blue: Vec<usize> = (0..wide).filter(|x| line[x * 4 + 2] > 200 && line[x * 4] < 90).collect();
            (blue.first().copied().unwrap_or(0) as f32, blue.last().copied().unwrap_or(0) as f32)
        };
        let mut before = w.node("All").expect("a filter").rect;
        for (n, name) in ["Albums", "Tracks", "Playlists", "Tracks"].iter().enumerate() {
            let a = w.node(name).expect("a filter").rect;
            w.at(a.center());
            w.frames(8);
            w.events(&[E::PointerDown]);
            w.frames(6);
            w.events(&[E::PointerUp]);
            for f in 0..8 {
                w.save(&format!("filter-{tag}-{n}-{f}"));
                w.frames(2);
                if tag == "glass" && f == 1 {
                    let (l, r) = mark(&w, a.center().y);
                    let mid = (l + r) * 0.5;
                    assert!((mid - before.center().x) * (mid - a.center().x) < 0., "{name}: it is on its way, {l} {r}");
                }
            }
            w.wait().await;
            w.save(&format!("filter-{tag}-{n}-end"));
            if tag == "glass" {
                let (l, r) = mark(&w, a.center().y);
                assert!(l > a.left() - 4. && r < a.right() + 4. && r - l > a.width() * 0.6, "{name}: it has arrived, {l} {r} in {a:?}");
            }
            before = a;
        }
        w.go(Route::home()).await;
        for (n, name) in ["Audiobooks", "Podcasts", "All"].iter().enumerate() {
            let p = w.host.ctx.access_nodes().iter().filter(|x| x.label == *name && x.rect.left() > 330.).map(|x| x.rect.center()).min_by(|a, b| a.y.total_cmp(&b.y)).expect("a facet");
            w.at(p);
            w.frames(8);
            let old = w.host.pixels();
            w.press(p);
            // The cards leave step by step and are not gone in the frame of the click.
            let (new, wide) = (w.host.pixels(), w.size.0 as usize);
            let from = (p.y as usize + 40) * wide * 4;
            let changed = old[from..].iter().zip(&new[from..]).filter(|(a, b)| a.abs_diff(**b) > 24).count();
            assert!(changed * 100 < old.len() - from, "{name}: {changed} of {} jumped", old.len() - from);
            for f in 0..8 {
                w.save(&format!("facet-{tag}-{n}-{f}"));
                w.frames(2);
            }
            w.wait().await;
            w.save(&format!("facet-{tag}-{n}-end"));
        }
    }
}
/// Only what changed is drawn again, and it looks as if everything was.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn partial_frames_match_full_ones() {
    for (tag, skin) in [("glass", Skin::Glass), ("sp", Skin::Spotify)] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        for (n, route) in [Route::home(), list("m_rain"), Route::item("spotify:artist:juno"), Route::library(), Route::Themes].into_iter().enumerate() {
            w.go(route).await;
            for p in [vec2(420., 240.), vec2(90., 420.), vec2(700., 400.)] {
                w.at(p);
                w.frames(9);
            }
            w.host.step(&mut w.app, 0., &[]);
            let part = w.host.pixels();
            w.host.set_full_redraw(true);
            w.host.step(&mut w.app, 0., &[]);
            let full = w.host.pixels();
            w.host.set_full_redraw(false);
            let worst = part.iter().zip(&full).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            let many = part.iter().zip(&full).filter(|(a, b)| a != b).count();
            assert!(worst <= 1, "{tag}, page {n}: {many} values differ by up to {worst}");
        }
        // While music plays only the seek line and the marks of the song move.
        w.go(list("m_rain")).await;
        w.desk().player.send(PlayerCommand::SetPaused(false));
        w.wait().await;
        let mut px = 0;
        for _ in 0..60 {
            w.frames(1);
            px += w.host.info.gpu.redrawn_px;
        }
        let share = px as f32 / 60. / (w.size.0 * w.size.1) as f32;
        assert!(share < 0.3, "{tag}: {share}");
    }
}
/// The glass of a field turns into its choices and back into the field, as one piece all the way.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn select_fields_flow_back() {
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Spotify, "sp")] {
        let mut w = Walk::playing(NORMAL).await;
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.go(Route::Settings).await;
        let fields = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.role == Role::ComboBox).map(|n| n.rect).collect::<Vec<_>>();
        // Below the language is the quality of the stream.
        let at = w.page().left() + 2.;
        w.at(vec2(at, 200.));
        w.events(&[E::Scroll(vec2(0., -300.))]);
        w.wait().await;
        let field = fields(&w)[1];
        w.press(field.center());
        for n in 0..10 {
            w.save(&format!("field-{tag}-open-{n}"));
            w.frames(2);
        }
        w.wait().await;
        w.save(&format!("field-{tag}-open"));
        let rows = |w: &Walk| w.host.ctx.access_nodes().iter().filter(|n| n.role == Role::MenuItem).map(|n| n.rect.center()).collect::<Vec<_>>();
        let choice = rows(&w)[1];
        w.press(choice);
        for n in 0..14 {
            w.save(&format!("field-{tag}-shut-{n}"));
            w.frames(2);
        }
        assert!(rows(&w).is_empty(), "{tag}: nothing can be picked on the way back");
        w.wait().await;
        assert!(!w.host.ctx.wants_repaint(), "{tag}: it comes to rest");
        w.save(&format!("field-{tag}-shut"));
        // It opens again from the middle of its way back.
        w.press(field.center());
        w.wait().await;
        w.tap(Key::Escape);
        w.frames(4);
        w.press(field.center());
        w.wait().await;
        assert!(!rows(&w).is_empty(), "{tag}: a second press opens it");
        let first = rows(&w)[0];
        w.press(first);
        w.wait().await;
        w.press(field.center());
        w.wait().await;
        // A page that is left takes its menu along.
        w.go(list("m_rain")).await;
        w.go(Route::Settings).await;
        assert!(rows(&w).is_empty(), "{tag}: it does not wait on the page");
    }
}
/// Liked Songs cannot be shared, but the button for more is at the top there as on the page of a playlist.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_liked_more() {
    for (size, tag) in [((1496, 939), "wide"), ((760, 700), "narrow")] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
        w.desk().extra.appearance = Appearance::Dark;
        w.go(Route::item(LIKED)).await;
        w.save(&format!("am-liked-{tag}-0"));
        let more: Vec<_> = w.host.ctx.access_nodes().iter().filter(|n| n.label == "More options").map(|n| n.rect).collect();
        assert!(more.len() == 1 && more[0].center().y < 60., "{tag}: {more:?}");
        assert!(w.find("Share").is_none(), "{tag}: nobody else can open these");
        w.click("More options");
        w.wait().await;
        w.save(&format!("am-liked-{tag}-1-menu"));
        assert!(w.find("Set custom cover").is_some(), "{tag}: the menu of the page");
    }
}
/// The editor of a transition has the place of the sheet, which gives way to it and comes back.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_mix_editor() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    for (tag, light) in [("dark", false), ("light", true)] {
        w.desk().extra.appearance = if light { Appearance::Light } else { Appearance::Dark };
        w.desk().extra.mixes.remove("spotify:playlist:m_road");
        w.go(list("m_road")).await;
        w.click("Mix");
        w.wait().await;
        w.desk().v.pane = Pane::Lyrics;
        w.wait().await;
        let chip = w.top("Transition: Auto");
        w.press(chip);
        w.frames(6);
        w.save(&format!("am-mix-{tag}-0-opens"));
        w.wait().await;
        w.save(&format!("am-mix-{tag}-1-docked"));
        let editor = w.desk().v.floating[4];
        assert!(w.desk().v.pane == Pane::None && editor.is_positive() && editor.left() > 1100., "{tag}: {editor:?}");
        w.click("Expand to fullscreen");
        w.wait().await;
        w.save(&format!("am-mix-{tag}-2-full"));
        w.click("Exit fullscreen");
        w.wait().await;
        w.click("Close");
        w.wait().await;
        w.save(&format!("am-mix-{tag}-3-closed"));
        assert!(!w.desk().editing_mix() && w.desk().v.pane == Pane::Lyrics, "{tag}: the lyrics are back");
        w.desk().v.pane = Pane::None;
        w.wait().await;
    }
    w.desk().extra.appearance = Default::default();
    w.desk().extra.mixes.remove("spotify:playlist:m_road");
}
/// The editor of a transition next to the page, over it in a small window, and expanded.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn mix_editor_in_glass() {
    let mut w = Walk::playing(WIDE).await;
    w.desk().extra.mixes.remove("spotify:playlist:m_road");
    w.go(list("m_road")).await;
    w.click("Mix");
    w.wait().await;
    let chip = w.top("Transition: Auto");
    w.press(chip);
    w.frames(6);
    w.save("mixglass-0-opens");
    w.wait().await;
    w.save("mixglass-1-docked");
    w.click("Expand to fullscreen");
    for n in 0..3 {
        w.frames(5);
        w.save(&format!("mixglass-2-expands-{n}"));
    }
    w.wait().await;
    w.save("mixglass-3-full");
    assert!(w.find("Home").is_none() && w.find("Library width").is_none(), "nothing under it can be reached");
    w.click("EQ");
    w.wait().await;
    w.save("mixglass-4-menu");
    w.click("End bass swap");
    w.wait().await;
    let draft = w.desk().mixer.editor.as_ref().and_then(|e| e.draft).expect("a custom draft");
    assert_eq!(draft.eq, EqBlend::BassSwapAtEnd);
    w.click("Try out");
    w.wait().await;
    w.save("mixglass-5-effects");
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.desk().mixer.editor.as_ref().is_some_and(|e| !e.expanded));
    w.save("mixglass-6-docked-effects");
    // The mark of the song opens the big player, which waits for an answer first.
    w.desk().expand_player();
    w.wait().await;
    assert!(!w.desk().v.expanded && w.desk().mixer.confirm.is_some());
    w.click("Discard");
    w.wait().await;
    assert!(w.desk().v.expanded && w.desk().mixer.editor.is_none());
    w.save("mixglass-7-player");
    w.tap(Key::Escape);
    w.wait().await;
    // A press outside asks nothing when nothing was changed.
    let chip = w.top("Transition: Auto");
    w.press(chip);
    w.wait().await;
    w.click("Queue");
    w.wait().await;
    assert!(w.desk().v.pane == Pane::Queue && w.desk().mixer.editor.is_none());
    w.save("mixglass-8-queue");
    w.desk().extra.mix_effects = false;
    w.desk().extra.mixes.remove("spotify:playlist:m_road");
}
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn mix_editor_visuals() {
    let mut w = Walk::new(WIDE).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.desk().extra.mixes.remove("spotify:playlist:m_road");
    w.desk().extra.mix_effects = false;
    w.go(list("m_road")).await;
    w.click("Mix");
    w.wait().await;
    w.save("mixui-0-list");
    let chip = w.top("Transition: Auto");
    w.press(chip);
    w.wait().await;
    w.save("mixui-1-panel");
    w.click("Expand to fullscreen");
    w.wait().await;
    w.save("mixui-2-full");
    // A dropdown opens its menu and selecting a style makes the draft custom.
    w.click("EQ");
    w.wait().await;
    w.save("mixui-2-menu");
    w.click("End bass swap");
    w.wait().await;
    let draft = w.desk().mixer.editor.as_ref().and_then(|e| e.draft).expect("a custom draft");
    assert_eq!(draft.eq, EqBlend::BassSwapAtEnd);
    w.click("Undo");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().and_then(|e| e.draft), None);
    w.click("Redo");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().unwrap().draft, Some(draft));
    w.click("Rise");
    w.wait().await;
    let draft = w.desk().mixer.editor.as_ref().and_then(|e| e.draft).expect("a preset draft");
    assert_eq!((draft.volume, draft.eq, draft.filter), (VolumeBlend::Overlap, EqBlend::BassSwap, FilterBlend::None));
    w.click("Save");
    w.wait().await;
    let stored = w.desk().extra.mixes.get("spotify:playlist:m_road").and_then(|m| m.pairs.values().next().copied());
    assert_eq!(stored.and_then(|t| t.preset), Some(rustify_core::mix::Preset::Rise));
    // No transition disables the controls and is kept when saved.
    w.click("No transition");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().and_then(|e| e.draft).and_then(|t| t.preset), Some(rustify_core::mix::Preset::NoTransition));
    w.click("Auto");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().and_then(|e| e.draft), None);
    // Try out reveals the two new effect rows and remembers the choice.
    w.click("Try out");
    w.wait().await;
    assert!(w.desk().extra.mix_effects && w.find("Effects").is_some() && w.find("Looping").is_some());
    w.click("Effects");
    w.wait().await;
    w.click("Echo ½ cut end");
    w.wait().await;
    w.click("Looping");
    w.wait().await;
    w.click("2 beat loop");
    w.wait().await;
    let custom = w.desk().mixer.editor.as_ref().unwrap().draft.unwrap();
    assert_eq!(custom.effect, rustify_core::mix::FxStyle::EchoHalfCutEnd);
    assert_eq!(custom.looping, rustify_core::mix::LoopStyle::TwoBeat);
    w.click("Wave");
    w.wait().await;
    w.click("Custom");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().unwrap().draft, Some(custom));
    w.save("mixui-3-tryout");
    w.tap(Key::Escape);
    w.wait().await;
    assert!(w.desk().mixer.editor.as_ref().is_some_and(|e| !e.expanded), "Escape leaves full screen first");
    w.tap(Key::Escape);
    w.wait().await;
    w.save("mixui-4-discard");
    w.click("Keep editing");
    w.wait().await;
    assert_eq!(w.desk().mixer.editor.as_ref().unwrap().draft, Some(custom));
    w.desk().mixer.editor.as_mut().unwrap().preset_offset = 9999.;
    w.wait().await;
    w.click("No transition");
    w.wait().await;
    assert!(w.find("Play transition preview").is_none() && w.find("Stop transition preview").is_none());
    w.tap(Key::Escape);
    w.wait().await;
    w.click("Discard");
    w.wait().await;
    assert!(w.desk().mixer.editor.is_none());
    assert_eq!(w.desk().extra.mixes["spotify:playlist:m_road"].pairs.values().next().copied(), stored);
    w.press(w.top("Transition: Rise"));
    w.wait().await;
    w.click("Auto");
    w.wait().await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
    w.wait().await;
    assert!(css::spotify() && w.desk().mixer.editor.is_some());
    w.click("Discard");
    w.wait().await;
    assert!(!css::spotify() && w.desk().mixer.editor.is_none());
    assert_eq!(w.desk().extra.mixes["spotify:playlist:m_road"].pairs.values().next().copied(), stored);
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.desk().extra.mix_effects = false;
    w.desk().extra.mixes.remove("spotify:playlist:m_road");
}
/// How much is drawn in one second of a fast screen while a song plays. The colors behind the big player
/// move in steps, so the words that light up on them do not draw the whole window in every frame.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_drawn_in_a_second() {
    const FRAMES: usize = 120;
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    w.play("water", 1, 74_000, false).await;
    let mut whole = HashMap::new();
    for scene in ["home", "artist", "sheet", "stage"] {
        match scene {
            "home" => w.go(Route::home()).await,
            "artist" => w.go(Route::item("spotify:artist:juno")).await,
            "sheet" => {
                w.click("Lyrics");
                w.wait().await
            }
            _ => {
                w.desk().v.stage.mode = 1;
                w.desk().expand_player();
                w.wait().await
            }
        }
        w.desk().player.seek_ms(74_000);
        w.wait().await;
        let (mut ui, mut drawn, mut all, mut some) = (Vec::new(), 0, 0, 0);
        for _ in 0..FRAMES {
            let start = Instant::now();
            w.host.step(&mut w.app, 1. / FRAMES as f64, &[]);
            let info = w.host.info;
            ui.push(info.last.ui_ms);
            drawn += info.gpu.redrawn_px;
            some += (info.gpu.redrawn_px > 0) as usize;
            all += !w.host.last_frame_partial() as usize;
            tokio::time::sleep(Duration::from_secs_f64(1. / FRAMES as f64).saturating_sub(start.elapsed())).await
        }
        ui.sort_by(f32::total_cmp);
        println!("{scene}: {some} of {FRAMES} frames draw, {all} the whole window, {} million pixels, {:.2} ms of code in the middle one", drawn / 1_000_000, ui[FRAMES / 2]);
        whole.insert(scene, all);
    }
    assert!(whole["stage"] < FRAMES / 3, "{} frames draw the whole big player", whole["stage"]);
}
/// What a frame costs while the words of a song light up in the big player and on the whole screen, in
/// every theme. Like [`what_a_scroll_costs`] it prints the times.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn what_the_lyrics_cost() {
    let soft = std::env::var_os("RUST_GLASS_SOFTWARE").is_some();
    let mut w = if soft { Walk::scaled((960, 540), 0.53).await } else { Walk::scaled((1920, 1080), 1.).await };
    for (skin, name) in [(Skin::Spotify, "Spotify"), (Skin::Glass, "Liquid Glass"), (Skin::Apple, "Apple Music")] {
        w.app.0.set_skin(&mut w.host.ctx, skin);
        w.play("water", 1, 74_000, false).await;
        for (place, wide) in [("panel", false), ("big player", true), ("whole screen", true)] {
            w.desk().v.pane = Pane::None;
            if wide && !w.desk().v.expanded {
                w.desk().expand_player();
                w.desk().show_mode(1);
            } else if !wide {
                w.desk().v.pane = Pane::Lyrics;
            }
            w.desk().v.fullscreen = place == "whole screen";
            w.wait().await;
            w.at(vec2(3., 3.));
            w.wait().await;
            w.save(&format!("cost-{}-{}", name.replace(' ', "").to_lowercase(), place.replace(' ', "-")));
            let mut all: [Vec<f32>; 6] = Default::default();
            let mut kept = 0;
            for n in 0..if soft { 24 } else { 960 } {
                Arc::make_mut(&mut w.desk().audio).position_ms += 8;
                let start = Instant::now();
                w.host.step(&mut Still(&mut w.app), 1. / 120., &[]);
                let whole = start.elapsed().as_secs_f32() * 1000.;
                let (last, gpu) = (w.host.info.last, w.host.info.gpu);
                kept = gpu.kept.max(kept);
                if n >= 8 {
                    let row = [last.ui_ms, last.encode_ms, last.gpu_ms.unwrap_or(0.), gpu.redrawn_px as f32 / 1e6, gpu.passes as f32, whole];
                    all.iter_mut().zip(row).for_each(|(a, v)| a.push(v))
                }
            }
            // In every twentieth frame or so a line gives way to the next one, which moves them all.
            let [ui, encode, gpu, px, passes, whole] = all.map(|mut v| {
                v.sort_by(f32::total_cmp);
                let at = |percent: usize| v[(v.len() - 1) * percent / 100];
                format!("{:.2} ({:.2}, {:.2})", at(50), at(95), at(100))
            });
            println!("LYRICS {name}, {place}, {kept} shapes kept: ui {ui}, encode {encode}, gpu {gpu} ms, {px} million pixels, {passes} passes, {whole} ms in all");
        }
        w.desk().v.fullscreen = false;
        w.desk().v.expanded = false;
        w.wait().await;
    }
    w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
}
/// What a frame costs while a page is scrolled in a maximized window of a usual laptop, in every theme.
/// It only prints the times, since they belong to the computer. With `RUST_GLASS_SOFTWARE=1` the processor
/// draws, in a window of half the size, which shows how much work a frame is.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn what_a_scroll_costs() {
    let soft = std::env::var_os("RUST_GLASS_SOFTWARE").is_some();
    let mut w = if soft { Walk::scaled((960, 520), 0.53).await } else { Walk::scaled((1920, 1040), 1.06).await };
    w.play("water", 1, 74_000, false).await;
    for (skin, name) in [(Skin::Spotify, "Spotify"), (Skin::Glass, "Liquid Glass"), (Skin::Apple, "Apple Music")] {
        w.app.0.set_skin(&mut w.host.ctx, skin);
        for (route, page) in [(list("m_road"), "playlist"), (Route::home(), "home"), (Route::item("spotify:artist:juno"), "artist")] {
            w.go(route).await;
            w.wait().await;
            w.at(vec2(1000., 500.));
            w.wait().await;
            let mut all: [Vec<f32>; 7] = Default::default();
            let mut kept = 0;
            for n in 0..if soft { 32 } else { 240 } {
                // A turn of the wheel every few frames, down and up again.
                let turn = if n / (if soft { 16 } else { 60 }) % 2 == 0 { -40. } else { 40. };
                let events = if n % 4 == 0 { vec![E::Scroll(vec2(0., turn))] } else { vec![] };
                let start = Instant::now();
                w.host.step(&mut w.app, 1. / 120., &events);
                let whole = start.elapsed().as_secs_f32() * 1000.;
                let (last, gpu) = (w.host.info.last, w.host.info.gpu);
                kept = gpu.kept.max(kept);
                if n >= 8 {
                    let row = [last.ui_ms, last.encode_ms, last.gpu_ms.unwrap_or(0.), gpu.redrawn_px as f32 / 1e6, gpu.captured_px as f32 / 1e6, gpu.passes as f32, whole];
                    all.iter_mut().zip(row).for_each(|(a, v)| a.push(v))
                }
            }
            let at = |v: &mut Vec<f32>, k: f32| {
                v.sort_by(f32::total_cmp);
                v[((v.len() - 1) as f32 * k) as usize]
            };
            let [ui, encode, gpu, px, captured, passes, whole] = &mut all;
            println!(
                "SCROLL {name}, {page}, {kept} shapes kept: ui {:.2} ({:.2}), encode {:.2} ({:.2}), gpu {:.2} ({:.2}) ms, {:.2} million pixels, {:.2} behind glass, {} passes, {:.2} ms in all",
                at(ui, 0.5), at(ui, 0.95), at(encode, 0.5), at(encode, 0.95), at(gpu, 0.5), at(gpu, 0.95), at(px, 0.5), at(captured, 0.5), at(passes, 0.5), at(whole, 0.5)
            );
            assert!(kept > 0 || skin == Skin::Apple, "{name}, {page}: the picture behind the page is painted again and again");
            // The same moment, once as it is and once with nothing kept from the frames before.
            w.host.step(&mut w.app, 0., &[]);
            let quick = w.host.pixels();
            w.host.set_full_redraw(true);
            w.host.step(&mut w.app, 0., &[]);
            w.host.set_full_redraw(false);
            let off = quick.iter().zip(&w.host.pixels()).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off <= Some(1), "{name}, {page}: {off:?} off");
        }
    }
    w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
}
/// The names of the columns sort a record and a playlist: one way, the other way, and back.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_columns_sort() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    // Songs from the top down, by their lines.
    let songs = |w: &Walk, all: &[Track]| {
        let nodes = w.host.ctx.access_nodes();
        let line = |t: &Track| nodes.iter().find(|n| n.label == t.title && n.rect.width() > 700.);
        let mut seen: Vec<(i32, usize)> = all.iter().enumerate().filter_map(|(i, t)| line(t).map(|n| (n.rect.top() as i32, i))).collect();
        seen.sort();
        seen.into_iter().map(|s| s.1).collect::<Vec<_>>()
    };
    for (tag, uri, columns) in [("album", "spotify:album:water", &[("Song", 4), ("Artist", 2), ("Plays", 2)][..]), ("list", "spotify:playlist:m_road", &[("Title", 4), ("Album", 2)])] {
        let r = Route::item(uri);
        w.go(r.clone()).await;
        let all = w.desk().pages[&r].playback().unwrap().2.to_vec();
        let own = songs(&w, &all);
        assert!(own.len() > 4 && own.is_sorted(), "{own:?}");
        // The first song is picked, and stays that wherever it goes.
        let first = w.host.ctx.access_nodes().iter().find(|n| n.label == all[0].title && n.rect.width() > 700.).unwrap().rect;
        w.press(vec2(first.left() + 200., first.center().y));
        for &(name, times) in columns {
            // Sorted by its artists, a playlist calls its first column so.
            let label = |n: usize| if n > 3 && tag == "list" { "Artist" } else { name };
            for n in 1..=times {
                w.click(label(n));
                w.wait().await;
                w.at(vec2(700., 200.));
                w.wait().await;
                let sort = w.desk().playlist_sort_for(uri, false);
                let wanted = playlist_sort_order(&all, sort);
                let seen = songs(&w, &all);
                assert_eq!(seen[..], wanted[..seen.len()], "{tag}, {name}, press {n}: {sort:?}");
                let line = w.desk().v.apple.line.clone().expect("a picked line");
                assert_eq!(all[wanted[line.2]].uri, all[0].uri, "another line is picked");
                w.save(&format!("am-sort-{tag}-{}-{n}", name.replace(' ', "")));
            }
            w.click(label(times + 1));
            w.wait().await;
            assert_eq!(songs(&w, &all), own, "{tag}, {name}: back to its own order");
            assert!(!w.desk().extra.playlist_sort.contains_key(uri));
        }
        assert!(!w.host.ctx.access_nodes().iter().any(|n| n.label == "Time"), "the time is no button");
    }
    // Liked Songs have the last added ones on top by themselves, and turn around.
    w.go(Route::item(LIKED)).await;
    if let Page::List(l) = Arc::make_mut(w.desk().pages.get_mut(&Route::item(LIKED)).unwrap()) {
        for (i, t) in l.tracks.iter_mut().enumerate() {
            t.added_at = format!("2026-{:02}-11T08:00:00Z", 1 + i * 5 % 12)
        }
    }
    w.wait().await;
    let liked = |w: &mut Walk| w.desk().playlist_sort_for(LIKED, true);
    assert_eq!(liked(&mut w), PlaylistSortSetting { key: PlaylistSort::Added, desc: true });
    w.save("am-sort-liked-0");
    for desc in [false, true] {
        w.click("Date added");
        w.wait().await;
        assert_eq!(liked(&mut w), PlaylistSortSetting { key: PlaylistSort::Added, desc });
    }
    // Play starts with what is on top.
    let water = Route::item("spotify:album:water");
    w.go(water.clone()).await;
    w.click("Song");
    w.wait().await;
    let all = w.desk().pages[&water].playback().unwrap().2.to_vec();
    let top = songs(&w, &all)[0];
    let play = w.top("Play");
    w.press(play);
    w.wait().await;
    assert_eq!(w.desk().audio.now_playing.as_ref().map(|t| t.title.clone()), Some(all[top].title.clone()));
    w.desk().extra.appearance = Appearance::Light;
    w.wait().await;
    w.save("am-sort-light");
}
/// A right click on the names of the columns, or next to them, tells which ones there are. They come and go
/// while the menu stays open, and the title takes the place of what is gone.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_columns_hide() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    let road = list("m_road");
    w.go(road.clone()).await;
    if let Page::List(l) = Arc::make_mut(w.desk().pages.get_mut(&road).unwrap()) {
        for (i, t) in l.tracks.iter_mut().enumerate() {
            t.added_at = format!("2025-{:02}-11T08:00:00Z", 1 + i % 12)
        }
    }
    w.wait().await;
    // The names above the songs, which are buttons, and not the entries of the menu.
    let names = |w: &Walk, all: &[&str]| all.iter().map(|name| w.host.ctx.access_nodes().iter().any(|n| n.label == *name && n.rect.height() < 26. && n.rect.width() < 700. && n.role != Role::MenuItem)).collect::<Vec<_>>();
    for (tag, route, album, [second, third]) in [("list", road, false, ["Album", "Date added"]), ("album", Route::item("spotify:album:water"), true, ["Artist", "Plays"])] {
        w.go(route).await;
        w.wait().await;
        let first = if album { "Song" } else { "Title" };
        let head = w.find(first).expect("the names of the columns");
        assert_eq!(names(&w, &[second, third]), [true, true], "{tag}");
        // Next to the names, and on one of them, which does not sort the list.
        for at in [vec2(1300., head.y), head] {
            w.right_press(at);
            w.wait().await;
            assert!(matches!(w.desk().v.menu, Some(menus::Menu::Columns { last: true, .. })), "{tag}: a right click at {at:?}");
            w.save(&format!("am-hide-{tag}-menu"));
            w.tap(Key::Escape);
            w.wait().await;
        }
        assert!(w.desk().extra.playlist_sort.is_empty());
        for (n, name) in [second, third].into_iter().enumerate() {
            w.right_press(vec2(1300., head.y));
            w.wait().await;
            let entry = |w: &Walk, name: &str| w.host.ctx.access_nodes().iter().rev().find(|n| n.label == name).expect("an entry").rect.center();
            let at = entry(&w, name);
            w.press(at);
            w.wait().await;
            assert!(w.desk().extra.song_hidden[album as usize][n] && w.desk().v.menu.is_some(), "{tag}: {name} is hidden, and the menu stays");
            w.save(&format!("am-hide-{tag}-{n}-open"));
            w.tap(Key::Escape);
            w.wait().await;
            w.at(Vec2::ZERO);
            w.wait().await;
            assert_eq!(names(&w, &[second, third]), [n == 1, n == 0], "{tag}: without {name}");
            w.save(&format!("am-hide-{tag}-{n}"));
            w.desk().extra.song_hidden = [[false; 2]; 2];
            w.wait().await;
        }
        // Dragged far out of the list, the end of a column stays as far as it can go on that side.
        let edge = |w: &Walk| {
            let name = w.host.ctx.access_nodes().iter().filter(|n| n.label == second).map(|n| n.rect).min_by(|a, b| a.top().total_cmp(&b.top())).expect("the second column");
            vec2(name.left() - 8., name.center().y)
        };
        let from = edge(&w);
        w.at(from);
        w.events(&[E::PointerDown]);
        let mut last = from.x;
        for x in [500., 300., 200., 100., 10., -200.] {
            w.events(&[E::PointerMoved(vec2(x, from.y))]);
            w.wait().await;
            let now = edge(&w).x;
            assert!(now <= last + 0.5, "{tag}: the column jumps from {last} to {now} with the pointer at {x}");
            last = now
        }
        assert!(last < from.x - 100., "{tag}: the column does not move");
        w.save(&format!("am-hide-{tag}-dragged"));
        w.events(&[E::PointerUp]);
        w.desk().extra.song_columns = Default::default();
        w.wait().await;
        w.desk().extra.song_hidden = [[true; 2]; 2];
        w.wait().await;
        assert_eq!(names(&w, &[second, third]), [false, false]);
        w.save(&format!("am-hide-{tag}-both"));
        w.desk().extra.song_hidden = [[false; 2]; 2];
        w.wait().await;
        assert_eq!(names(&w, &[second, third]), [true, true], "{tag}: all of them again");
    }
}
/// A right click opens a menu right below the pointer, and no line of it is lit or opens another one there.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_right_click() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.go(list("m_road")).await;
    w.wait().await;
    for (n, p) in [vec2(600., 400.), vec2(1300., 650.), vec2(600., 810.), vec2(600., 740.), vec2(80., 520.), vec2(80., 776.)].into_iter().enumerate() {
        w.right_press(p);
        // The lines go by below a hand that is not quite still.
        for d in 0..24 {
            w.at(p + vec2(if d % 2 == 0 { 2. } else { -2. }, (d % 3) as f32 - 1.));
            w.frames(1);
            assert!(w.desk().v.submenu.is_none(), "a second menu at {p:?} in frame {d}");
        }
        w.wait().await;
        assert!(w.desk().v.menu.is_some() && w.desk().v.submenu.is_none(), "one menu at {p:?}");
        w.save(&format!("am-right-{n}"));
        w.tap(Key::Escape);
        w.wait().await;
    }
    // In a low window the menu goes up, and its last line has something behind it.
    let mut w = Walk::playing((1000, 620)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.go(Route::item(LIKED)).await;
    w.wait().await;
    for y in [430., 450., 470., 490., 510.] {
        for x in [420., 600., 800.] {
            let p = vec2(x, y);
            w.right_press(p);
            for d in 0..40 {
                w.at(p + vec2(if d % 2 == 0 { 1. } else { -1. }, 0.));
                w.frames(1);
                assert!(w.desk().v.submenu.is_none(), "a second menu at {p:?} in frame {d}");
            }
            w.save("am-right-low");
            w.tap(Key::Escape);
            w.wait().await;
        }
    }
}
/// The menus behind the buttons of Music, which grow out of them, with a symbol for every entry.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_menus_have_symbols() {
    let mut w = Walk::playing((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    for (tag, look) in [("dark", Appearance::Dark), ("light", Appearance::Light)] {
        w.desk().extra.appearance = look;
        w.go(list("m_road")).await;
        w.wait().await;
        for label in ["More options", "Sort", "Song options", "More controls"] {
            let at = w.host.ctx.access_nodes().iter().find(|n| n.label == label).unwrap_or_else(|| panic!("no {label}")).rect.center();
            w.at(at);
            w.wait().await;
            let name = label.to_lowercase().replace(' ', "-");
            w.save(&format!("am-menu-{tag}-{name}-over"));
            w.press(at);
            // The glass of the button grows into the menu, and flows back into the button.
            for n in 0..8 {
                w.frames(if n < 4 { 1 } else { 3 });
                w.save(&format!("am-menu-{tag}-{name}-grows-{n}"))
            }
            w.wait().await;
            let from = w.desk().v.menu_anchor;
            assert!(w.desk().v.menu.is_some() && from.is_some_and(|a| a.contains(at)), "{label} opens a menu out of itself: {from:?}");
            w.save(&format!("am-menu-{tag}-{name}"));
            w.tap(Key::Escape);
            for n in 0..8 {
                w.frames(3);
                w.save(&format!("am-menu-{tag}-{name}-leaves-{n}"))
            }
            w.wait().await;
        }
    }
}
/// "Back" on the page of artists leads to the artist that was picked before, then to all of them, and only
/// then to the page before.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn apple_artists_back() {
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().extra.appearance = Appearance::Dark;
    let (home, artists) = (Route::home(), apple::Place::Artists.route());
    w.go(home.clone()).await;
    w.go(artists.clone()).await;
    // The names stand in the column and, larger, above the records.
    let shown = |w: &Walk, name: &str| w.host.ctx.access_nodes().iter().any(|n| n.label == name && n.rect.left() > 400. && n.rect.height() > 30.);
    let pick = |w: &mut Walk, name: &str| {
        let line = w.host.ctx.access_nodes().iter().find(|n| n.label == name && n.rect.left() > 180. && n.rect.left() < 260.).expect("a line of the column").rect;
        w.press(line.center())
    };
    for name in ["Juno Vale", "Vera Lund"] {
        pick(&mut w, name);
        w.wait().await;
    }
    assert!(shown(&w, "Vera Lund") && !shown(&w, "Juno Vale"));
    // From a record in between it is the same artist again.
    w.go(Route::item("spotify:album:water")).await;
    w.click("Back");
    w.wait().await;
    assert!(w.desk().route == artists && shown(&w, "Vera Lund"));
    w.click("Back");
    w.wait().await;
    w.save("am-artists-back");
    assert!(w.desk().route == artists && shown(&w, "Juno Vale") && !shown(&w, "Vera Lund"), "the one before");
    w.click("Forward");
    w.wait().await;
    assert!(shown(&w, "Vera Lund"), "and forward again");
    w.click("Back");
    w.wait().await;
    w.click("Back");
    w.wait().await;
    assert!(w.desk().route == artists && shown(&w, "Juno Vale") && shown(&w, "Vera Lund"), "all of them");
    w.click("Back");
    w.wait().await;
    assert!(w.desk().route == home, "the page before");
}
/// A color theme with a picture makes the Spotify version see-through, and one whose picture is gone does not.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn a_theme_puts_a_picture_behind_the_window() {
    let folder = themes::folder();
    std::fs::create_dir_all(&folder).unwrap();
    // The sun goes down behind three hills.
    let evening = image::RgbImage::from_fn(1600, 900, |x, y| {
        let (x, y) = (x as f32 / 900., y as f32 / 900.);
        let mut c = Color::hex(0x141a3c).lerp(Color::hex(0xf08a5c), y.powf(1.6));
        let sun = (x - 1.15).hypot(y - 0.42);
        c = c.lerp(Color::hex(0xffe2a8), ((0.17 - sun) * 300.).clamp(0., 1.)).lerp(Color::hex(0xffb070), (0.45 - sun).max(0.));
        for (n, hill) in [0x5a3a66, 0x35264f, 0x171330].into_iter().enumerate() {
            let n = n as f32;
            let top = 0.56 + n * 0.13 + 0.07 * (x * (3.1 + n) + n * 2.).sin() + 0.02 * (x * 11. + n).sin();
            c = c.lerp(Color::hex(hill), ((y - top) * 500.).clamp(0., 1.))
        }
        image::Rgb([c.r, c.g, c.b].map(|v| (v * 255.) as u8))
    });
    evening.save(folder.join("evening.png")).unwrap();
    let css = |name: &str| format!("/** @name {name} */ :root {{ --bg-image: url(\"{name}.png\"); --bg-top: #10101c; --bg-bottom: #10101c; --accent: #ffc49a; --play-bg: #c8643c; --play-color: #ffffff; --tag-bg: #5a3a66 }}");
    for name in ["evening", "gone"] {
        std::fs::write(folder.join(format!("{name}.css")), css(name)).unwrap()
    }
    for (tag, size) in [("wide", WIDE), ("small", SMALL)] {
        let mut w = Walk::playing(size).await;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
        w.go(Route::Themes).await;
        w.app.0.use_theme_named(&mut w.host.ctx, "gone");
        tokio::time::sleep(Duration::from_millis(900)).await;
        w.wait().await;
        assert!(css::active().bg_image == Some("gone.png") && !css::see_through(), "{tag}");
        assert_eq!(css::active().panel, Some(css::PANEL), "solid panels without the picture");
        w.save(&format!("picture-{tag}-gone"));
        w.app.0.use_theme_named(&mut w.host.ctx, "evening");
        tokio::time::sleep(Duration::from_millis(900)).await;
        w.wait().await;
        assert!(css::see_through(), "{tag}");
        for (name, route, pane) in [("liked", Route::item(LIKED), Pane::None), ("home", Route::home(), Pane::Queue), ("artist", Route::item("spotify:artist:juno"), Pane::Connect), ("lyrics", Route::home(), Pane::Lyrics)] {
            w.go(route).await;
            w.desk().v.pane = pane;
            w.at(Vec2::ZERO);
            w.wait().await;
            w.save(&format!("picture-{tag}-{name}"))
        }
        w.desk().v.pane = Pane::None;
        w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
        w.desk().extra.set_theme_setting("background", Some("From the theme".into()));
        tokio::time::sleep(Duration::from_millis(900)).await;
        w.wait().await;
        assert!(!css::see_through(), "only the Spotify version is");
        w.save(&format!("picture-{tag}-glass"));
        w.app.0.leave_colors(&mut w.host.ctx)
    }
    for file in ["evening.png", "evening.css", "gone.css"] {
        std::fs::remove_file(folder.join(file)).unwrap()
    }
    css::set_theme(Default::default(), false);
}

/// The Canvas fills the panel behind the song; without it the square cover comes back.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn canvas_views() {
    fn preview(w: &Walk) -> Rect {
        let art = w.host.ctx.access_nodes().iter().find(|n| n.label == "Expand player" && n.rect.width() > 200. && n.rect.left() > 1000.).unwrap().rect;
        let lyrics = w.node("Lyrics preview").expect("the synchronized preview").rect;
        let about = w.node("About the artist").expect("the artist below the preview").rect;
        assert!((lyrics.left() - art.left() - 14.4).abs() < 1.);
        assert!((art.right() - lyrics.right() - 14.4).abs() < 1.);
        assert!((lyrics.top() - art.bottom() - 87.).abs() < 1.);
        assert!((about.top() - lyrics.bottom() - 14.4).abs() < 1.);
        assert!(about.height() < 130., "compact artist portrait");
        lyrics
    }
    fn frames() -> Vec<Arc<Vec<u8>>> {
        let (w, h) = (crate::worker::VW as usize, crate::worker::VH as usize);
        let mut f = vec![0u8; w * h * 3 / 2];
        for y in 0..h {
            for x in 0..w {
                let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
                let (dx, dy) = (u - 0.5, v - 0.38);
                f[y * w + x] = if dx * dx + dy * dy < 0.1 { 235 } else { (24. + 200. * v + 16. * u) as u8 };
            }
        }
        for y in 0..h / 2 {
            for x in 0..w / 2 {
                let i = w * h + y * w + x * 2;
                f[i] = (90. + 120. * x as f32 / (w / 2) as f32) as u8;
                f[i + 1] = (200. - 110. * y as f32 / (h / 2) as f32) as u8;
            }
        }
        vec![Arc::new(f)]
    }
    let mut w = Walk::new((1496, 939)).await;
    w.app.0.set_skin(&mut w.host.ctx, Skin::Spotify);
    w.play("water", 1, 74_000, true).await;
    w.go(list("m_road")).await;
    w.desk().extra.canvas = true;
    w.desk().v.pane = Pane::Details;
    w.wait().await;
    w.save("canvas-spotify-off");
    assert!(!w.desk().canvas_ready());
    let uri = w.desk().audio.now_playing.as_ref().unwrap().uri.clone();
    let now = w.host.ctx.time;
    {
        let d = w.desk();
        d.movie.uri = uri;
        d.movie.available = Some(true);
        d.movie.frames = frames();
        d.movie.start = 0.;
        d.movie.last_visible = now;
    }
    w.frames(4);
    assert!(w.desk().canvas_ready());
    w.save("canvas-spotify-on");
    let lyrics = preview(&w);
    w.at(lyrics.center());
    w.events(&[E::Scroll(vec2(0., -220.))]);
    w.wait().await;
    w.save("canvas-spotify-scrolled");
    assert!(w.node("Lyrics preview").unwrap().rect.top() < lyrics.top() - 100., "scroll the panel over the preview");

    w.at(Vec2::ZERO);
    w.app.0.set_skin(&mut w.host.ctx, Skin::Glass);
    w.desk().v.pane = Pane::Details;
    w.desk().v.expanded = false;
    w.wait().await;
    assert!(w.desk().canvas_ready());
    w.save("canvas-glass-on");
    preview(&w);
    w.click("Lyrics preview");
    assert!(w.desk().v.pane == Pane::Lyrics);
    w.desk().v.pane = Pane::Details;
    w.desk().movie.frames.clear();
    w.frames(2);
    assert!(!w.desk().canvas_ready());
    w.save("canvas-glass-off");
    w.desk().movie.frames = frames();
    w.desk().movie.start = 0.;
    w.desk().v.expanded = true;
    w.frames(40);
    assert!(w.desk().canvas_ready());
    w.save("canvas-glass-stage");
    w.desk().v.expanded = false;

    w.app.0.set_skin(&mut w.host.ctx, Skin::Apple);
    w.desk().v.pane = Pane::Details;
    w.wait().await;
    assert!(w.desk().canvas_ready());
    w.save("canvas-apple-details");
    w.desk().v.expanded = true;
    w.frames(40);
    w.save("canvas-apple-stage");
    w.desk().v.expanded = false;
    w.desk().extra.set_theme_setting("spotify-player", Some(true.into()));
    w.desk().v.pane = Pane::Queue;
    w.wait().await;
    assert!(w.desk().canvas_ready());
    w.save("canvas-apple-song");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn winter_preview() {
    let mut w = Walk::playing((1000, 660)).await;
    i18n::set(i18n::Language::Russian);
    for (skin, tag) in [(Skin::Glass, "glass"), (Skin::Apple, "apple"), (Skin::Spotify, "spotify")] {
        w.app.0.set_skin(&mut w.host.ctx, skin);
        let d = w.desk();
        d.extra.appearance = Appearance::Light;
        d.extra.snow = None;
        d.extra.greeted_year = 0;
        d.v.winter = winter::State::default();
        d.v.winter.calendar = Some((2026, false));
        w.wait().await;
        w.save(&format!("{tag}-intro"));
        assert_eq!(w.desk().extra.snow, Some(true));
        w.click(tr("Snow"));
        w.frames(40);
        assert_eq!(w.desk().extra.snow, Some(false));
        w.click(tr("Snow"));
        w.click(tr("Done"));
        w.frames(65);
        assert!(!w.desk().v.winter.open());
        w.save(&format!("{tag}-player"));
        if skin == Skin::Glass {
            if std::env::var_os("WINTER_FRAMES").is_some() {
                let seek = w.node(tr("Seek")).unwrap().rect;
                // Press and release away from transport buttons. This exercises the
                // snow without asking the offline fixture to play a remote track.
                for i in 0..110 {
                    match i {
                        12 | 35 | 58 => {
                            let name = match i { 12 => tr("Play"), 35 => tr("Next"), _ => tr("Previous") };
                            let at = w.find(name).expect("transport button");
                            w.at(at);
                            w.events(&[E::PointerDown]);
                        }
                        16 | 39 | 62 => {
                            w.at(Vec2::ZERO);
                            w.events(&[E::PointerUp]);
                        }
                        78 => {
                            w.at(seek.center());
                            w.events(&[E::PointerDown]);
                        }
                        79..=104 => w.at(seek.center() + vec2((i-78) as f32 * seek.width() * 0.012, 0.)),
                        _ => (),
                    }
                    w.frames(2);
                    w.save(&format!("snow-{i:03}"));
                }
                w.events(&[E::PointerUp]);
                w.frames(50);
            }
            w.click(tr("Seek"));
            assert!(w.desk().v.winter.shedding(), "the scrubber should dislodge snow");
            w.frames(8);
            w.save("glass-seek");
            w.frames(48);
            w.click(tr("Volume"));
            assert!(w.desk().v.winter.shedding(), "volume should dislodge snow");
        }
        w.desk().v.winter.calendar = Some((2027, true));
        w.frames(90);
        w.save(&format!("{tag}-greeting"));
        w.click(tr("Star Rustify on GitHub"));
        w.at(Vec2::ZERO);
        for n in 0..80 {
            w.frames(2);
            if tag == "glass" && std::env::var_os("WINTER_FRAMES").is_some() {
                w.save(&format!("frame-{n:03}"));
            }
            if n == 44 { w.save(&format!("{tag}-tree")); }
        }
        assert!(w.find(tr("Open GitHub and click Star")).is_some());
        w.save(&format!("{tag}-guide"));
        w.tap(Key::Escape);
        w.frames(70);
        assert!(!w.desk().v.winter.open());
        assert_eq!(w.desk().extra.greeted_year, 2027);
        if skin == Skin::Spotify {
            w.go(Route::Settings).await;
            w.desk().v.settings_query = tr("Snow").into();
            w.wait().await;
            w.save("spotify-settings");
            w.click(tr("Snow"));
            assert_eq!(w.desk().extra.snow, Some(false));
            assert!(w.desk().v.winter.shedding());
            w.frames(54);
            assert!(!w.desk().v.winter.shedding());
        }
    }
    i18n::set(i18n::Language::English);
    css::set_skin(Skin::Glass);
}
