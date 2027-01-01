//! Looks at every page, panel and menu in every language for text that lies on something else, leaves its
//! button or is cut. It reads the list of what was painted, so it finds what nobody would see in some
//! thousands of pictures. Of every finding there is one picture and a line in `audit.txt`.
//!
//! `AUDIT` picks parts of the walk by name, and `AUDIT_LANGUAGES` some languages.
use super::*;
use menus::Menu;
use rust_glass::paint::{Mark, Painted};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The texts of the interface in one language, to tell them from names of songs.
struct Words {
    exact: HashMap<String, &'static str>,
    /// Texts with something to fill in, cut there.
    patterns: Vec<(Vec<String>, &'static str)>,
}
impl Words {
    fn of(language: i18n::Language) -> Self {
        let mut all = Self { exact: HashMap::new(), patterns: Vec::new() };
        for (key, text) in i18n::texts(language) {
            if text.contains('{') {
                let parts: Vec<String> = text.split('{').enumerate().map(|(n, s)| if n == 0 { s } else { s.split_once('}').map_or("", |p| p.1) }.to_owned()).collect();
                if parts.iter().flat_map(|p| p.chars()).filter(|c| c.is_alphabetic()).count() >= if language.glyphs() == "en-US" { 4 } else { 1 } {
                    all.patterns.push((parts, key))
                }
            } else {
                all.exact.entry(text.to_owned()).or_insert(key);
            }
        }
        all
    }
    fn key(&self, text: &str) -> Option<&'static str> {
        if let Some(key) = self.exact.get(text) {
            return Some(key);
        }
        let fits = |parts: &[String]| {
            let (first, last) = (&parts[0], &parts[parts.len() - 1]);
            let Some(mut rest) = text.strip_prefix(first.as_str()).and_then(|t| t.strip_suffix(last.as_str())) else { return false };
            parts[1..parts.len() - 1].iter().all(|p| rest.find(p.as_str()).map(|at| rest = &rest[at + p.len()..]).is_some())
        };
        self.patterns.iter().find(|p| fits(&p.0)).map(|p| p.1)
    }
    /// The text this one is the beginning of.
    fn cut(&self, text: &str) -> Option<&'static str> {
        let start = text.strip_suffix('…')?.trim_end();
        if start.chars().count() < 2 || self.exact.contains_key(text) {
            return None;
        }
        let whole = self.exact.iter().find(|(t, _)| t.starts_with(start)).map(|t| *t.1);
        whole.or_else(|| self.patterns.iter().find(|(p, _)| p[0].starts_with(start) || p[0].chars().count() >= 4 && start.starts_with(p[0].as_str())).map(|p| p.1))
    }
}

struct Fault {
    kind: &'static str,
    /// The same in every language.
    key: String,
    seen: String,
    at: Rect,
}

fn overlap(a: Rect, b: Rect) -> Vec2 {
    vec2(a.right().min(b.right()) - a.left().max(b.left()), a.bottom().min(b.bottom()) - a.top().max(b.top()))
}
fn common(a: Rect, b: Rect) -> Rect {
    Rect { min: vec2(a.left().max(b.left()), a.top().max(b.top())), max: vec2(a.right().min(b.right()), a.bottom().min(b.bottom())) }
}
/// Where the letters are: lines are higher than those.
fn ink(m: &Mark) -> Rect {
    match &m.what {
        Painted::Text(..) => {
            let line = m.rect.height().min(40.);
            Rect { min: vec2(m.rect.left() + 0.5, m.rect.top() + line * 0.24), max: vec2(m.rect.right() - 0.5, m.rect.bottom() - line * 0.24) }
        }
        _ => m.rect.shrink(m.rect.width() * 0.16),
    }
}

/// `over` is what floats above the page, where the controls under it do not count.
fn faults(ctx: &Context, words: &Words, over: &[Rect]) -> Vec<Fault> {
    let marks = ctx.marks();
    let screen = ctx.screen;
    let mut out: Vec<Fault> = Vec::new();
    let name = |s: &str| words.key(s).map_or_else(|| format!("“{}”", s.chars().take(40).collect::<String>()), str::to_owned);
    // Whether something painted later in the layer hides this place.
    let hidden = |from: usize, at: Rect| marks[from + 1..].iter().any(|m| m.layer == marks[from].layer && matches!(m.what, Painted::Cover) && m.alpha > 0.55 && m.rect.contains(at.min) && m.rect.contains(at.max));
    let seen: Vec<(usize, &Mark, Rect)> = marks
        .iter()
        .enumerate()
        .filter(|(_, m)| !matches!(m.what, Painted::Cover) && m.alpha > 0.12)
        .map(|(n, m)| (n, m, common(common(ink(m), m.clip), screen)))
        .filter(|(n, _, at)| at.width() > 1. && at.height() > 1. && !hidden(*n, *at))
        .collect();
    for (n, (i, a, ra)) in seen.iter().enumerate() {
        for (j, b, rb) in &seen[n + 1..] {
            let o = overlap(*ra, *rb);
            if a.layer != b.layer || o.x < 1.5 || o.y < 2. || hidden(*i.max(j), common(*ra, *rb)) {
                continue;
            }
            // A cover between the two hides the first one there.
            if marks[i + 1..*j].iter().any(|m| m.layer == a.layer && matches!(m.what, Painted::Cover) && m.alpha > 0.55 && { let c = common(*ra, *rb); m.rect.contains(c.min) && m.rect.contains(c.max) }) {
                continue;
            }
            let (kind, key, what) = match (&a.what, &b.what) {
                (Painted::Text(x), Painted::Text(y)) if x == y || x.is_empty() || y.is_empty() => continue,
                (Painted::Text(x), Painted::Text(y)) => ("text on text", format!("{} | {}", name(x), name(y)), format!("{x} | {y}")),
                (Painted::Text(x), Painted::Icon(y)) | (Painted::Icon(y), Painted::Text(x)) => ("text on icon", format!("{} | {y}", name(x)), format!("{x} | {y}")),
                _ => continue,
            };
            out.push(Fault { kind, key, seen: what, at: Rect { min: vec2(ra.left().min(rb.left()), ra.top().min(rb.top())), max: vec2(ra.right().max(rb.right()), ra.bottom().max(rb.bottom())) } });
        }
    }
    let controls: Vec<&Node> = ctx.access_nodes().iter().filter(|n| n.role.clickable() && n.rect.height() <= 64. && n.rect.width() > 8. && screen.contains(n.rect.center())).collect();
    for (n, m, at) in &seen {
        let Painted::Text(s) = &m.what else { continue };
        let ours = words.key(s);
        if let Some(key) = words.cut(s) {
            out.push(Fault { kind: "cut short", key: key.into(), seen: s.to_string(), at: *at });
        }
        let Some(key) = ours else { continue };
        let line = common(m.rect, screen);
        if m.rect.left() < screen.left() - 1. && m.rect.right() > 0. || m.rect.right() > screen.right() + 1. && m.rect.left() < screen.right() {
            out.push(Fault { kind: "out of the window", key: key.into(), seen: s.to_string(), at: line });
        } else if m.rect.right() > m.clip.right() + 1.5 && m.rect.left() < m.clip.right() || m.rect.left() < m.clip.left() - 1.5 && m.rect.right() > m.clip.left() {
            out.push(Fault { kind: "cut by its box", key: key.into(), seen: s.to_string(), at: line });
        }
        // What it stands on, when that is no wider than a button.
        let under = marks[..*n].iter().rev().find(|c| c.layer == m.layer && matches!(c.what, Painted::Cover) && c.alpha > 0.03 && c.rect.contains(m.rect.center()));
        let spill = |b: Rect| (b.left() - m.rect.left()).max(m.rect.right() - b.right());
        if let Some(c) = under.filter(|c| c.rect.height() <= 64. && c.rect.width() < 420. && c.rect.height() > 12. && c.rect.width() > c.rect.height() * 0.8 && m.rect.height() < c.rect.height() + 10.) {
            if spill(c.rect) > -2.5 {
                out.push(Fault { kind: "wider than its button", key: key.into(), seen: format!("{s} by {:.1}", spill(c.rect)), at: line });
            }
        }
        for b in &controls {
            if b.label == **s && b.rect.contains(m.rect.center()) && spill(b.rect) > 1.5 && m.rect.height() < b.rect.height() + 10. {
                out.push(Fault { kind: "wider than its control", key: key.into(), seen: format!("{s} by {:.1}", spill(b.rect)), at: line });
            }
        }
    }
    for (n, a) in controls.iter().enumerate() {
        for b in &controls[n + 1..] {
            let o = overlap(a.rect, b.rect);
            let inside = |a: Rect, b: Rect| a.expand(1.5).contains(b.min) && a.expand(1.5).contains(b.max);
            let floats = |r: Rect| over.iter().position(|o| o.contains(r.center()));
            if o.x < 2. || o.y < 2. || a.layer() != b.layer() || floats(a.rect) != floats(b.rect) || inside(a.rect, b.rect) || inside(b.rect, a.rect) || a.label == b.label {
                continue;
            }
            if words.key(&a.label).is_none() || words.key(&b.label).is_none() {
                continue;
            }
            out.push(Fault { kind: "control on control", key: format!("{} | {}", name(&a.label), name(&b.label)), seen: format!("{} | {}", a.label, b.label), at: common(a.rect, b.rect) });
        }
    }
    out
}

struct Audit {
    tag: String,
    languages: Vec<(i18n::Language, Words)>,
    only: Option<Vec<String>>,
    /// Kind and key, with where it was seen in which languages.
    found: BTreeMap<(&'static str, String), (BTreeSet<String>, BTreeSet<String>, String, String)>,
    places: usize,
}
impl Audit {
    fn new() -> Self {
        let some = std::env::var("AUDIT_LANGUAGES").ok();
        let languages = i18n::Language::ALL.into_iter().filter(|l| *l == i18n::Language::English || some.as_ref().is_none_or(|s| s.split(',').any(|s| s == format!("{l:?}")))).map(|l| (l, Words::of(l))).collect();
        let only = std::env::var("AUDIT").ok().map(|s| s.split(',').map(str::to_owned).collect());
        Self { tag: String::new(), languages, only, found: BTreeMap::new(), places: 0 }
    }
    fn wants(&self, part: &str) -> bool {
        self.only.as_ref().is_none_or(|o| o.iter().any(|s| s == part))
    }
    /// The place that is open now, in all languages one after another.
    fn look(&mut self, w: &mut Walk, place: &str) {
        self.places += 1;
        let mut usual = HashSet::new();
        for (language, words) in &self.languages {
            i18n::set(*language);
            w.desk().extra.language = Some(*language);
            // Long steps: only where everything comes to rest counts.
            (0..9).for_each(|_| w.host.step(&mut w.app, 0.1, &[]));
            let mut all = faults(&w.host.ctx, words, &w.desk_ref().v.floating);
            // What a menu covers cannot be told from it here.
            all.retain(|f| f.kind != "control on control" || !place.starts_with("menu") && !place.starts_with("open"));
            let english = *language == i18n::Language::English;
            if matches!(language, i18n::Language::Russian | i18n::Language::German) {
                w.save(&format!("au-{}-{place}-{language:?}", self.tag));
            }
            for f in all {
                if english {
                    usual.insert((f.kind, f.key.clone()));
                } else if usual.contains(&(f.kind, f.key.clone())) {
                    continue;
                }
                let new = !self.found.contains_key(&(f.kind, f.key.clone()));
                let picture = format!("fault-{:04}", self.found.len());
                let line = self.found.entry((f.kind, f.key.clone())).or_insert_with(|| (BTreeSet::new(), BTreeSet::new(), f.seen.clone(), picture.clone()));
                line.0.insert(format!("{}/{place}", self.tag));
                line.1.insert(format!("{language:?}"));
                if new {
                    crop(w, &picture, f.at)
                }
            }
        }
        i18n::set(i18n::Language::English);
        w.desk().extra.language = Some(i18n::Language::English);
        w.host.settle(&mut w.app, 1.2);
        self.write(w);
    }
    fn write(&self, w: &Walk) {
        let mut text = format!("{} places in {} languages\n", self.places, self.languages.len());
        for ((kind, key), (places, languages, seen, picture)) in &self.found {
            let few = |s: &BTreeSet<String>, n: usize| s.iter().take(n).cloned().collect::<Vec<_>>().join(", ") + if s.len() > n { "…" } else { "" };
            let _ = writeln!(text, "{picture}  {kind}  [{key}]  {seen:?}\n    {} languages: {}\n    {} places: {}", languages.len(), few(languages, 12), places.len(), few(places, 6));
        }
        std::fs::write(w.out.join("audit.txt"), text).expect("a writable folder");
    }
}
/// The place with what is around it, and a frame.
fn crop(w: &Walk, name: &str, at: Rect) {
    let mut image = image::RgbaImage::from_raw(w.size.0, w.size.1, w.host.pixels()).expect("a full frame");
    let k = w.size.0 as f32 / w.host.ctx.screen.width();
    let r = at.expand(2.);
    let (x0, y0, x1, y1) = ((r.left() * k) as i32, (r.top() * k) as i32, (r.right() * k) as i32, (r.bottom() * k) as i32);
    let mut dot = |x: i32, y: i32| {
        if x >= 0 && y >= 0 && (x as u32) < image.width() && (y as u32) < image.height() {
            image.put_pixel(x as u32, y as u32, image::Rgba([255, 40, 40, 255]))
        }
    };
    (x0..=x1).for_each(|x| [y0, y1].into_iter().for_each(|y| dot(x, y)));
    (y0..=y1).for_each(|y| [x0, x1].into_iter().for_each(|x| dot(x, y)));
    let (left, top) = ((x0 - 170).max(0) as u32, (y0 - 70).max(0) as u32);
    let (right, bottom) = (((x1 + 170).max(1) as u32).min(image.width()), ((y1 + 70).max(1) as u32).min(image.height()));
    if right > left && bottom > top {
        let part = image::imageops::crop_imm(&image, left, top, right - left, bottom - top).to_image();
        part.save(w.out.join(format!("{name}.png"))).expect("a writable folder")
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU, and half an hour"]
async fn audit_of_all_languages() {
    let mut a = Audit::new();
    for (skin, name) in [(Skin::Glass, "glass"), (Skin::Spotify, "spotify"), (Skin::Apple, "apple")] {
        for (size, tag) in [(SMALL, "small"), (NORMAL, "normal")] {
            if !a.wants(name) && a.only.as_ref().is_some_and(|o| o.iter().any(|s| ["glass", "spotify", "apple"].contains(&s.as_str()))) || a.only.as_ref().is_some_and(|o| o.iter().any(|s| ["small", "normal"].contains(&s.as_str())) && !a.wants(tag)) {
                continue;
            }
            a.tag = format!("{name}-{tag}");
            audit(&mut a, skin, size).await;
        }
    }
    i18n::set(i18n::Language::English);
    css::set_skin(Skin::Glass);
    println!("{} findings in {} places", a.found.len(), a.places);
}

async fn audit(a: &mut Audit, skin: Skin, size: (u32, u32)) {
    let mut w = Walk::playing(size).await;
    w.app.0.set_skin(&mut w.host.ctx, skin);
    w.wait().await;
    let part = |a: &Audit, s: &str| a.only.as_ref().is_none_or(|o| !o.iter().any(|s| ["pages", "settings", "panes", "lyrics", "menus", "player"].contains(&s.as_str())) || o.iter().any(|p| p == s));
    if part(a, "pages") {
        for (name, route, screens) in [
            ("home", Route::home(), 2),
            ("new", Route::Home(WHATS_NEW.into()), 1),
            ("liked", Route::item(LIKED), 1),
            ("own", list("m_road"), 1),
            ("others", list("m_rain"), 1),
            ("album", Route::item("spotify:album:water"), 2),
            ("artist", Route::item("spotify:artist:juno"), 4),
            ("show", Route::item("spotify:show:pod_city"), 2),
            ("episode", Route::item("spotify:episode:pod_city0"), 1),
            ("song", Route::item("spotify:track:arcade1"), 1),
            ("library", Route::library(), 1),
            ("search", Route::Search("vera".into()), 2),
            ("nothing", Route::Search("zzzz".into()), 1),
            ("browse", Route::Search(String::new()), 1),
            ("genre", Route::Genre("spotify:genre:water".into()), 1),
            ("recents", Route::Recents(0), 1),
            ("folder", Route::Library("spotify:user:mira:folder:trips".into()), 1),
            ("listener", Route::User("spotify:user:loop".into()), 1),
            ("profile", Route::User("spotify:user:mira".into()), 2),
            ("files", Route::Files, 1),
            ("error", Route::item(BAD_OFFLINE), 1),
            ("empty", Route::item(BAD_EMPTY), 1),
            ("records", Route::Records("spotify:artist:juno".into()), 1),
            ("themes", Route::Themes, 2),
            ("theme", Route::Theme("nord".into()), 2),
        ] {
            if matches!(route, Route::Records(_)) && skin != Skin::Apple {
                continue;
            }
            w.go(route).await;
            screens_of(a, &mut w, name, screens).await;
        }
    }
    if part(a, "settings") {
        {
            let extra = &mut w.desk().extra;
            (extra.eq_enabled, extra.eq_preamp, extra.eq_gains) = (true, Some(-3.5), [4.5, -2.5, 0., 1.5, -6., 6.]);
        }
        w.app.0.adjust_theme();
        w.wait().await;
        screens_of(a, &mut w, "appearance", 9).await;
        w.go(Route::Settings).await;
        screens_of(a, &mut w, "settings", 24).await;
        w.desk().extra.eq_pro = true;
        w.scroll_up().await;
        w.scroll_to("Equalizer", 60.).await;
        a.look(&mut w, "equalizer-pro");
        w.desk().extra.eq_pro = false;
        // Lists that drop down are named after what is chosen in them.
        for chosen in ["English", "Automatic", "Flat", "None", "Auto"] {
            w.scroll_up().await;
            w.scroll_to(chosen, 260.).await;
            let list = w.top(chosen);
            w.press(list);
            w.wait().await;
            a.look(&mut w, &format!("open-{}", chosen.to_lowercase()));
            w.tap(Key::Escape);
            w.wait().await;
        }
        w.scroll_up().await;
    }
    if part(a, "panes") {
        for (name, pane) in [("queue", Pane::Queue), ("lyrics", Pane::Lyrics), ("details", Pane::Details), ("devices", Pane::Connect), ("output", Pane::AudioOutput)] {
            w.go(list("m_road")).await;
            w.desk().v.pane = pane;
            w.wait().await;
            a.look(&mut w, &format!("pane-{name}"));
        }
        w.desk().v.pane = Pane::None;
        w.wait().await;
    }
    if part(a, "lyrics") {
        // With kana, Latin letters and a translation to choose from. No language of the app is the one of this song.
        let page = Route::Lyrics(w.desk().audio.now_playing.as_ref().unwrap().uri.clone());
        w.go(list("m_road")).await;
        w.desk().v.pane = Pane::Lyrics;
        w.wait().await;
        let plain = w.desk().pages.insert(page.clone(), foreign_lyrics("la")).expect("lyrics");
        w.desk().extra.lyric_translated = true;
        answered(&mut w).await;
        w.wait().await;
        a.look(&mut w, "pane-lyrics-foreign");
        w.desk().pages.insert(page, plain);
        w.desk().extra.lyric_translated = false;
        w.desk().v.pane = Pane::None;
        w.wait().await;
    }
    if part(a, "player") {
        w.go(list("m_road")).await;
        w.desk().expand_player();
        w.wait().await;
        a.look(&mut w, "stage");
        w.tap(Key::Char('l'));
        w.wait().await;
        a.look(&mut w, "stage-lyrics");
        w.tap(Key::Escape);
        w.wait().await;
        w.desk().v.expanded = false;
        w.wait().await;
        // The editor of mixes.
        w.desk().extra.mixes.remove("spotify:playlist:m_road");
        w.click("Mix");
        w.wait().await;
        a.look(&mut w, "mix");
        if let Some(chip) = w.find("Transition: Auto") {
            w.press(chip);
            w.wait().await;
            a.look(&mut w, "mix-editor");
        }
        if w.find("Expand to fullscreen").is_some() {
            w.click("Expand to fullscreen");
            w.wait().await;
            a.look(&mut w, "mix-editor-full");
            w.tap(Key::Escape);
            w.wait().await;
        }
        w.tap(Key::Escape);
        w.wait().await;
        w.desk().mixer.editor = None;
        w.desk().extra.mixes.remove("spotify:playlist:m_road");
        w.wait().await;
    }
    if part(a, "menus") {
        w.go(list("m_road")).await;
        let page = w.app.0.pages[&list("m_road")].clone();
        let (_, _, tracks) = page.playback().expect("songs");
        let song = tracks[0].clone();
        let item = |w: &mut Walk, kind: LibraryKind| w.desk().library().iter().find(|i| i.kind == kind).cloned();
        let mut menus = vec![
            ("create", Menu::Create),
            ("edit-new", Menu::Edit { uri: String::new(), name: "Road trip".into(), desc: String::new(), original_name: String::new(), original_desc: String::new(), folder: false }),
            ("edit", Menu::Edit { uri: "spotify:playlist:m_road".into(), name: "Road trip".into(), desc: "Songs".into(), original_name: "Road trip".into(), original_desc: "Songs".into(), folder: false }),
            ("edit-folder", Menu::Edit { uri: String::new(), name: "Trips".into(), desc: String::new(), original_name: "Trips".into(), original_desc: String::new(), folder: true }),
            ("delete", Menu::Delete("spotify:playlist:m_road".into(), "Дорога домой".into())),
            ("block", Menu::Block("loop".into(), "Loop".into())),
            ("logout", Menu::Logout),
            ("clear", Menu::Clear),
            ("song", Menu::Song(Box::new(song.clone()), None)),
            ("song-in-list", Menu::Song(Box::new(song.clone()), Some(("spotify:playlist:m_road".into(), "0".into())))),
            ("song-short", Menu::Short(Box::new(song.clone()), None)),
            ("artist", Menu::Artist { uri: "spotify:artist:juno".into(), name: "Juno Vale".into() }),
            ("columns", Menu::Columns { album: false, last: true }),
            ("columns-album", Menu::Columns { album: true, last: true }),
            ("controls", Menu::Controls),
            ("pace", Menu::Pace),
            ("profile", Menu::Profile { username: "mira".into(), own: true }),
            ("profile-other", Menu::Profile { username: "loop".into(), own: false }),
            ("profile-edit", Menu::ProfileEdit { username: "mira".into(), name: "Mira".into(), original: "Mira".into(), avatar: ImageSet::default(), saving: false, error: true }),
        ];
        for (name, kind) in [("lib-playlist", LibraryKind::Playlist), ("lib-album", LibraryKind::Album), ("lib-artist", LibraryKind::Artist), ("lib-folder", LibraryKind::Folder), ("lib-show", LibraryKind::Show), ("lib-liked", LibraryKind::LikedSongs)] {
            if let Some(i) = item(&mut w, kind) {
                menus.push((name, Menu::Library(i)))
            }
        }
        if let Some(i) = item(&mut w, LibraryKind::Album) {
            menus.push(("record", Menu::Record(Box::new(i))))
        }
        if let Some(i) = item(&mut w, LibraryKind::Playlist) {
            menus.push(("whole", Menu::Whole { item: i, own: true, tracks: tracks.iter().cloned().collect() }))
        }
        for (name, menu) in menus {
            w.at(vec2(size.0 as f32 * 0.4, size.1 as f32 * 0.3));
            w.app.0.popup(&mut w.host.ctx, menu);
            w.wait().await;
            if w.desk().v.menu.is_none() {
                continue;
            }
            a.look(&mut w, &format!("menu-{name}"));
            if name == "song" {
                for sub in ["Add to playlist", "Sleep timer", "Share"] {
                    if let Some(p) = w.find(sub) {
                        w.press(p);
                        w.wait().await;
                        a.look(&mut w, &format!("menu-{name}-{}", sub.split(' ').next().unwrap()));
                    }
                }
            }
            w.desk().v.menu = None;
            w.desk().v.submenu = None;
            w.wait().await;
        }
        w.at(Vec2::ZERO);
        // What opens by a button.
        for (name, route, buttons) in [
            ("sort-list", list("m_road"), &["Custom order", "Sort"][..]),
            ("sort-library", list("m_road"), &["Sort and view"][..]),
            ("more", list("m_road"), &["More controls"][..]),
            ("history", list("m_road"), &["Recently played"][..]),
        ] {
            w.go(route).await;
            let Some(p) = buttons.iter().find_map(|b| w.find(b)) else { continue };
            w.press(p);
            w.wait().await;
            a.look(&mut w, &format!("open-{name}"));
            w.tap(Key::Escape);
            w.wait().await;
            w.at(Vec2::ZERO);
        }
        w.go(Route::home()).await;
        w.key(Key::Char('k'), true, false);
        w.wait().await;
        a.look(&mut w, "open-search");
        w.tap(Key::Escape);
        w.wait().await;
    }
}

/// The page from its beginning, one window after another.
async fn screens_of(a: &mut Audit, w: &mut Walk, name: &str, screens: usize) {
    w.at(Vec2::ZERO);
    w.wait().await;
    let mut before = w.desk().v.page_scroll;
    for n in 0..screens {
        a.look(w, &if n == 0 { name.to_owned() } else { format!("{name}-{}", n + 1) });
        if n + 1 == screens {
            break;
        }
        let step = w.size.1 as f32 - 260.;
        w.at(w.margin());
        w.events(&[E::Scroll(vec2(0., -step))]);
        w.wait().await;
        w.at(Vec2::ZERO);
        w.wait().await;
        let now = w.desk().v.page_scroll;
        if now < before + 30. {
            break;
        }
        before = now
    }
}

#[test]
fn rustify_sans_faces() {
    let mut ctx = Context::new();
    load_fonts(&mut ctx);
    fonts(&mut ctx, Skin::Glass);
    for (size, weight, family, expected) in [
        (13., Weight::Regular, "Rustify Sans", 400),
        (16., Weight::Semibold, "Rustify Sans", 700),
        (22., Weight::Bold, "Rustify Sans Display", 700),
        (60., Weight::Black, "Rustify Sans Display", 800),
    ] {
        let style = TextStyle::new(size).weight(weight);
        let layout = ctx.text.layout("Rustify·Ёжик·Їжак·Ґанок·Łódź·Đà·03:19", &style);
        let faces = ctx.text.faces(&layout);
        assert!(!faces.is_empty());
        for face in faces {
            assert!(!face.missing);
            assert_eq!((face.family.as_str(), face.weight), (family, expected));
        }
    }
}

/// Which fonts draw the interface in every language: whether a letter is missing, a word has letters of
/// two fonts, bold text is not bold, or letters are taller than their line.
#[test]
#[ignore = "depends on the fonts of the system"]
fn audit_of_the_fonts() {
    let out = PathBuf::from(std::env::var("LAB_OUT").unwrap_or("target/ui-lab/shots".into()));
    let mut ctx = Context::new();
    load_fonts(&mut ctx);
    fonts(&mut ctx, Skin::Glass);
    let mut text = String::new();
    for language in i18n::Language::ALL {
        ctx.text.set_locale(language.glyphs());
        let all: Vec<&str> = i18n::texts(language).into_iter().map(|t| t.1).collect();
        let _ = writeln!(text, "{language:?}");
        for (name, size, weight) in [("small", 12.5, Weight::Regular), ("text", 14., Weight::Medium), ("strong", 14., Weight::Semibold), ("section", 22., Weight::Bold), ("title", 30., Weight::Bold), ("huge", 60., Weight::Black)] {
            let style = TextStyle::new(size).weight(weight);
            let (mut fonts, mut missing, mut mixed) = (BTreeMap::<(String, u16), usize>::new(), BTreeSet::new(), BTreeSet::new());
            let (mut above, mut below) = ((0f32, ""), (0f32, ""));
            for s in &all {
                let l = ctx.text.layout(s, &style);
                let faces = ctx.text.faces(&l);
                // Letters only: signs come from the first font that has them.
                let letter = |at: usize| s[at..].chars().next().filter(|c| c.is_alphabetic());
                for f in &faces {
                    let c = s[f.start..].chars().next().unwrap_or(' ');
                    if f.missing && !c.is_whitespace() && !c.is_control() {
                        missing.insert(c);
                    }
                    if letter(f.start).is_some() {
                        *fonts.entry((f.family.clone(), f.weight)).or_default() += 1
                    }
                    if let Some((top, bottom)) = f.ink {
                        if -top > above.0 {
                            above = (-top, s)
                        }
                        if bottom - l.size.y > below.0 {
                            below = (bottom - l.size.y, s)
                        }
                    }
                }
                let mut word: Option<(usize, &str)> = None;
                let mut sorted: Vec<_> = faces.iter().collect();
                sorted.sort_by_key(|f| f.start);
                for f in sorted {
                    let Some(c) = letter(f.start) else { word = None; continue };
                    // Latin letters in the middle of a Japanese sentence are not a word with them.
                    let latin = c.is_ascii();
                    if let Some((at, family)) = word {
                        let before = s[at..].chars().next().unwrap();
                        if family != f.family && before.is_ascii() == latin && s[at..f.start].chars().all(char::is_alphabetic) {
                            mixed.insert(format!("{before}{c} {family}+{} in {s:?}", f.family));
                        }
                    }
                    word = Some((f.start, &f.family))
                }
            }
            let fonts = fonts.iter().map(|((f, w), n)| format!("{f} {w} ({n})")).collect::<Vec<_>>().join(", ");
            let _ = writeln!(text, "  {name} {}: {fonts}", weight_name(weight));
            if !missing.is_empty() {
                let _ = writeln!(text, "    MISSING {}", missing.iter().collect::<String>());
            }
            for m in mixed.iter().take(3) {
                let _ = writeln!(text, "    MIXED ({}) {m}", mixed.len());
            }
            for (side, (far, s)) in [("above", above), ("below", below)] {
                if far > size * 0.04 {
                    let _ = writeln!(text, "    {:.1} pt {side} its line: {s:?}", far);
                }
            }
        }
    }
    std::fs::write(out.join("audit-fonts.txt"), &text).expect("a writable folder");
    println!("{text}");
}
fn weight_name(w: Weight) -> &'static str {
    match w {
        Weight::Regular => "400",
        Weight::Medium => "500",
        Weight::Semibold => "600",
        Weight::Bold => "700",
        Weight::Black => "900",
    }
}

/// Screens of their own, such as the sign-in: `draw` shows one in the language that is set by then.
pub(crate) fn screen_in_all_languages(tag: &str, mut draw: impl FnMut() -> Headless) {
    let out = PathBuf::from(std::env::var("LAB_OUT").unwrap_or("target/ui-lab/shots".into()));
    let (mut text, mut usual) = (String::new(), HashSet::new());
    for language in i18n::Language::ALL {
        i18n::set(language);
        let words = Words::of(language);
        let host = draw();
        let found = faults(&host.ctx, &words, &[]);
        let known = matches!(language, i18n::Language::English | i18n::Language::Russian | i18n::Language::German);
        for f in &found {
            if language == i18n::Language::English {
                usual.insert((f.kind, f.key.clone()));
            } else if usual.contains(&(f.kind, f.key.clone())) {
                continue;
            }
            let _ = writeln!(text, "{language:?}  {}  [{}]  {:?}", f.kind, f.key, f.seen);
        }
        if known || !found.is_empty() {
            let size = host.ctx.screen.size() * host.ctx.pixels_per_point + Vec2::splat(0.5);
            let image = image::RgbaImage::from_raw(size.x as u32, size.y as u32, host.pixels()).expect("a full frame");
            image.save(out.join(format!("au-{tag}-{language:?}.png"))).expect("a writable folder");
        }
    }
    i18n::set(i18n::Language::English);
    std::fs::write(out.join(format!("audit-{tag}.txt")), text).expect("a writable folder");
}

/// The mini player, and what comes before the app itself.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs RUSTIFY_FIXTURE and a GPU"]
async fn audit_of_small_windows() {
    let mut found = BTreeMap::<(&'static str, String), (String, BTreeSet<String>)>::new();
    let mut note = |tag: &str, language: i18n::Language, all: Vec<Fault>, usual: &mut HashSet<(&'static str, String)>| {
        for f in all {
            if language == i18n::Language::English {
                usual.insert((f.kind, f.key.clone()));
            } else if usual.contains(&(f.kind, f.key.clone())) {
                continue;
            }
            found.entry((f.kind, format!("{tag}: {}", f.key))).or_insert_with(|| (f.seen, BTreeSet::new())).1.insert(format!("{language:?}"));
        }
    };
    let words: Vec<_> = i18n::Language::ALL.into_iter().map(|l| (l, Words::of(l))).collect();
    for (skin, name) in Skin::ALL {
        for (size, open, tag) in [((320, 420), false, "cover"), ((420, 150), false, "line"), ((380, 620), true, "lyrics")] {
            let mut w = Walk::playing(size).await;
            w.app.0.set_skin(&mut w.host.ctx, skin);
            w.wait().await;
            let (glow, mut usual) = (w.app.1, HashSet::new());
            for (language, words) in &words {
                i18n::set(*language);
                w.host.settle(&mut Small(&mut w.app.0, glow, open), 1.);
                note(&format!("mini {name} {tag}"), *language, faults(&w.host.ctx, words, &[]), &mut usual);
                if *language == i18n::Language::Russian {
                    w.save(&format!("au-mini-{name}-{tag}"))
                }
            }
            i18n::set(i18n::Language::English);
        }
    }
    let out = PathBuf::from(std::env::var("LAB_OUT").unwrap_or("target/ui-lab/shots".into()));
    for (size, tag) in [(SMALL, "small"), (NORMAL, "normal")] {
        let (mut host, mut usual) = (Headless::new(size.0, size.1, 1.).expect("a GPU"), HashSet::new());
        host.ctx.theme.dark = true;
        load_fonts(&mut host.ctx);
        fonts(&mut host.ctx, Skin::Glass);
        host.ctx.set_accessibility(true);
        for (language, words) in &words {
            i18n::set(*language);
            host.settle(&mut Choice(None), 0.6);
            note(&format!("choice {tag}"), *language, faults(&host.ctx, words, &[]), &mut usual);
            if matches!(language, i18n::Language::Russian | i18n::Language::German) {
                let image = image::RgbaImage::from_raw(size.0, size.1, host.pixels()).expect("a full frame");
                image.save(out.join(format!("au-choice-{tag}-{language:?}.png"))).expect("a writable folder");
            }
        }
        i18n::set(i18n::Language::English);
    }
    css::set_skin(Skin::Glass);
    let mut text = String::new();
    for ((kind, key), (seen, languages)) in &found {
        let _ = writeln!(text, "{kind}  [{key}]  {seen:?}\n    {}", languages.iter().cloned().collect::<Vec<_>>().join(", "));
    }
    std::fs::write(out.join("audit-small.txt"), text).expect("a writable folder");
}
