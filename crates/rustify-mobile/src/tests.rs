//! Real files, made here and played into a silent output that keeps time.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::Rustify;
use crate::art;
use crate::deck::Deck;
use crate::device::{Access, Device, Gate};
use crate::library::{self, Library};
use crate::saved::{self, Saved};
use crate::session::{Command, Status};
use crate::state::{Nav, Playback, Repeat, Tab};

/// A folder of its own, removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("rustify-mobile-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// Its path without links, as the reading of covers follows none.
    fn canonical(&self) -> PathBuf {
        let path = self.0.canonicalize().unwrap();
        PathBuf::from(path.to_str().unwrap().trim_start_matches(r"\\?\"))
    }

    fn library(&self) -> Arc<Library> {
        Arc::new(Library::read(&library::list(&self.0), "Everything here"))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `ms` of a quiet tone, mono.
fn wav(ms: u32) -> Vec<u8> {
    const RATE: u32 = 44_100;
    let data: Vec<u8> = (0..RATE * ms / 1000)
        .flat_map(|n| (((n as f32 * 0.03).sin() * 3000.0) as i16).to_le_bytes())
        .collect();
    let mut out = b"RIFF".to_vec();
    out.extend((data.len() as u32 + 36).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend([RATE, RATE * 2].map(u32::to_le_bytes).concat());
    out.extend(b"\x02\0\x10\0data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

/// `audio` with ID3v2.3 frames before it.
fn tagged(frames: &[(&str, Vec<u8>)], audio: Vec<u8>) -> Vec<u8> {
    let tag: Vec<u8> = frames
        .iter()
        .flat_map(|(id, body)| {
            let size = (body.len() as u32).to_be_bytes();
            [id.as_bytes(), &size, &[0, 0], body].concat()
        })
        .collect();
    let n = tag.len() as u32;
    let size = [21, 14, 7, 0].map(|s| (n >> s) as u8 & 127);
    [b"ID3\x03\0\0".as_slice(), &size, &tag, &audio].concat()
}

fn text(s: &str) -> Vec<u8> {
    [b"\0", s.as_bytes()].concat()
}

fn song(title: &str, artist: &str, album: &str, track: u32) -> Vec<u8> {
    tagged(
        &[
            ("TIT2", text(title)),
            ("TPE1", text(artist)),
            ("TALB", text(album)),
            ("TRCK", text(&track.to_string())),
        ],
        wav(300),
    )
}

#[test]
fn an_empty_or_missing_folder_is_an_empty_library() {
    let folder = Folder::new();
    folder.put("cover.jpg", b"not audio");
    folder.put(".hidden.wav", &wav(100));
    for library in [
        folder.library(),
        Arc::new(Library::read(&library::list(&folder.0.join("nowhere")), "")),
    ] {
        assert!(library.real && library.tracks.is_empty() && library.collections.is_empty());
        assert_eq!(library.liked(), 0);
    }
}

#[test]
fn a_file_without_tags_goes_by_its_name() {
    let folder = Folder::new();
    folder.put("Walk.wav", &wav(1500));
    let library = folder.library();
    let t = &library.tracks[0];
    assert_eq!(
        (t.title.as_str(), t.artist.as_str()),
        ("Walk", "Unknown artist")
    );
    assert!((t.seconds - 1.5).abs() < 0.01, "{}", t.seconds);
    let names: Vec<_> = library.collections.iter().map(|c| &c.name).collect();
    assert_eq!(names, ["All songs", "Unknown album"]);
    assert_eq!(t.album, 1);
}

#[test]
fn many_files_are_grouped_by_album_in_track_order() {
    let folder = Folder::new();
    folder.put("a.wav", &song("Zulu", "Ann", "North", 1));
    folder.put("sub/b.wav", &song("Alpha", "Ann", "South", 1));
    folder.put("c.wav", &song("Mike", "Ann", "North", 2));
    folder.put("d.wav", &song("Bravo", "Bob", "North", 3));
    folder.put("broken.mp3", b"this is no music");
    let library = folder.library();
    let titles = |n: usize| -> Vec<&str> {
        let tracks = &library.collections[n].tracks;
        tracks
            .iter()
            .map(|&t| library.tracks[t].title.as_str())
            .collect()
    };
    assert_eq!(titles(0), ["Alpha", "Bravo", "broken", "Mike", "Zulu"]);
    let at = |name: &str| {
        library
            .collections
            .iter()
            .position(|c| c.name == name)
            .unwrap()
    };
    assert_eq!(titles(at("North")), ["Zulu", "Mike", "Bravo"]);
    assert_eq!(library.collections[at("North")].by, "Various artists");
    assert_eq!(library.collections[at("South")].by, "Ann");
    for (i, c) in library.collections.iter().enumerate().skip(1) {
        assert!(c.tracks.iter().all(|&t| library.tracks[t].album == i));
    }
}

const RED: [u8; 4] = [255, 0, 0, 255];

/// A file with a red cover and these other tags.
fn red_cover(tags: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(8, 4, image::Rgb([255, 0, 0]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let apic = [b"\0image/png\0\x03\0".as_slice(), png.get_ref()].concat();
    let mut all = tags.to_vec();
    all.push(("APIC", apic));
    tagged(&all, wav(100))
}

#[test]
fn an_album_wears_the_cover_in_its_files() {
    let folder = Folder::new();
    folder.put("a.wav", &red_cover(&[("TALB", text("Red"))]));
    let library = Library::read(&library::list(&folder.canonical()), "");
    let pictures = art::pictures(&library);
    assert_eq!(pictures.list.len(), 3);
    assert_eq!(pictures.tracks, [1]);
    assert_eq!(pictures.list[1].cover()[..4], RED);
    assert_ne!(pictures.list[0].cover()[..4], RED);
}

#[test]
fn files_that_name_no_album_do_not_share_a_cover() {
    let folder = Folder::new();
    folder.put("a.wav", &red_cover(&[]));
    folder.put("b.wav", &wav(100));
    let library = Library::read(&library::list(&folder.canonical()), "");
    let pictures = art::pictures(&library);
    let worn = |t: usize| pictures.list[pictures.tracks[t]].cover()[..4].to_vec();
    assert_eq!(worn(0), RED);
    assert_ne!(worn(1), RED);
    // Nor does their list take the cover of one of them.
    assert_ne!(pictures.list[1].cover()[..4], RED);
}

#[test]
fn a_rescan_keeps_what_the_listener_chose() {
    let folder = Folder::new();
    folder.put("b.wav", &song("Bee", "Ann", "North", 1));
    folder.put("c.wav", &song("Cee", "Ann", "North", 2));
    let mut p = Playback::new(folder.library());
    let mut nav = Nav::default();
    p.play(1, 1);
    p.position = 0.2;
    p.toggle_like(1);
    nav.select(Tab::Library);
    nav.open(1);
    // A new file sorts before the others, so that every number changes.
    folder.put("a.wav", &song("Aaa", "Ann", "Early", 1));
    p.set_library(folder.library(), &mut nav);
    let title = |t: usize| p.library.tracks[t].title.clone();
    assert_eq!(title(p.current().unwrap()), "Cee");
    assert_eq!(
        p.liked.iter().map(|&t| title(t)).collect::<Vec<_>>(),
        ["Cee"]
    );
    assert_eq!(p.library.name(p.context), "North");
    assert_eq!(p.library.name(nav.page().unwrap()), "North");
    assert!(p.playing && p.position == 0.2);
    // The song that plays is removed.
    std::fs::remove_file(folder.0.join("c.wav")).unwrap();
    nav.player = true;
    p.set_library(folder.library(), &mut nav);
    assert!(p.current().is_none() && !p.playing && p.liked.is_empty() && !nav.player);
}

/// No speaker, but the time of one.
fn silent() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: set once, before any player reads it.
    ONCE.call_once(|| unsafe { std::env::set_var("RUSTIFY_FIXTURE", "1") });
}

struct Listener {
    _folder: Folder,
    deck: Deck,
    p: Playback,
    troubles: Vec<String>,
}

impl Listener {
    /// The files, and the list of all of them at its first song, playing.
    fn new(files: &[(&str, Vec<u8>)]) -> Self {
        silent();
        let folder = Folder::new();
        for (name, bytes) in files {
            folder.put(name, bytes);
        }
        let mut p = Playback::new(folder.library());
        p.play(0, 0);
        Self {
            _folder: folder,
            deck: Deck::default(),
            p,
            troubles: Vec::new(),
        }
    }

    fn sync(&mut self) {
        self.troubles.extend(self.deck.sync(&mut self.p));
    }

    fn pass(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.sync();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn until(&mut self, what: &str, done: impl Fn(&Playback) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !done(&self.p) {
            assert!(Instant::now() < end, "never {what}");
            self.sync();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn a_file_plays_pauses_and_seeks() {
    let mut l = Listener::new(&[("a.wav", wav(4000))]);
    l.until("started", |p| p.position > 0.2);
    l.p.toggle();
    l.sync();
    assert!(!l.deck.is_open(), "no stream while paused");
    let at = l.p.position;
    l.pass(200);
    assert_eq!(l.p.position, at);
    l.p.toggle();
    l.until("went on", |p| p.position > at + 0.1);
    l.p.seek(0.75);
    l.until("moved", |p| p.position > 3.1);
    assert!(l.p.position < 3.6);
    // Sought while paused: it starts from there.
    l.p.toggle();
    l.sync();
    l.p.seek(0.25);
    l.pass(100);
    assert_eq!(l.p.position, 1.0);
    l.p.toggle();
    l.until("started there", |p| p.position > 1.1);
    assert!(l.p.position < 1.6 && l.troubles.is_empty());
}

#[test]
fn the_end_of_a_song_brings_the_next_and_the_last_one_stops() {
    let mut l = Listener::new(&[("a.wav", wav(250)), ("b.wav", wav(250))]);
    l.until("reached the second", |p| p.index == 1);
    l.until("stopped", |p| !p.playing);
    l.sync();
    assert_eq!((l.p.index, l.p.position), (0, 0.0));
    assert!(!l.deck.is_open() && l.troubles.is_empty());
}

#[test]
fn one_song_repeats_and_a_single_song_list_goes_round() {
    for repeat in [Repeat::One, Repeat::All] {
        let mut l = Listener::new(&[("a.wav", wav(300))]);
        l.p.repeat = repeat;
        for _ in 0..2 {
            l.until("neared the end", |p| p.position > 0.2);
            l.until("began again", |p| p.position < 0.1);
        }
        assert!(l.p.playing && l.troubles.is_empty());
    }
}

#[test]
fn next_previous_and_shuffle_move_between_files() {
    let files = ["a.wav", "b.wav", "c.wav"].map(|n| (n, wav(4000)));
    let mut l = Listener::new(&files);
    l.until("started", |p| p.position > 0.1);
    l.p.next();
    l.until("played the second", |p| p.position > 0.1);
    assert_eq!(l.p.index, 1);
    l.p.previous();
    l.until("played the first", |p| p.position > 0.1);
    assert_eq!(l.p.index, 0);
    let song = l.p.current();
    let at = l.p.position;
    l.p.set_shuffle(true);
    l.pass(100);
    assert!(l.p.current() == song && l.p.position > at);
}

#[test]
fn a_broken_or_missing_file_is_said_and_skipped() {
    let mut l = Listener::new(&[
        ("a.mp3", b"this is no music".to_vec()),
        ("b.wav", wav(300)),
        ("c.wav", wav(3000)),
    ]);
    std::fs::remove_file(l._folder.0.join("b.wav")).unwrap();
    l.until("reached the good one", |p| p.index == 2 && p.position > 0.1);
    assert_eq!(l.troubles.len(), 2);
    assert!(l.troubles[0].contains('a') && l.p.playing);
}

#[test]
fn a_list_of_broken_files_stops() {
    for count in [1, 3] {
        let files: Vec<_> = ["a.mp3", "b.mp3", "c.mp3"][..count]
            .iter()
            .map(|&n| (n, b"no music".to_vec()))
            .collect();
        let mut l = Listener::new(&files);
        l.p.repeat = Repeat::All;
        l.until("gave up", |p| !p.playing);
        l.pass(100);
        assert_eq!(l.troubles.len(), count);
        assert!(!l.deck.is_open());
    }
}

struct Fake(Arc<AtomicBool>);

impl Access for Fake {
    fn granted(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
    fn request(&self) {}
    fn open_settings(&self) {}
}

fn scan(device: &mut Device) -> Option<usize> {
    let end = Instant::now() + Duration::from_secs(10);
    while device.waiting() {
        assert!(Instant::now() < end);
        if let Some(new) = device.scanned() {
            return Some(new.library.tracks.len());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    None
}

#[test]
fn the_folder_is_read_once_allowed_and_again_on_return() {
    let folder = Folder::new();
    let allowed = Arc::new(AtomicBool::new(false));
    let mut d = Device::new(
        folder.0.clone(),
        "Music".into(),
        Some(Box::new(Fake(allowed.clone()))),
    );
    let none = Library::default();
    d.watch(0.0, true);
    assert_eq!(d.gate(&none), Gate::Ask);
    // Asked, and the system's question takes the front.
    d.request(1.0);
    d.watch(1.1, false);
    d.watch(5.0, true);
    assert_eq!(d.gate(&none), Gate::Refused);
    // Allowed in the settings.
    d.watch(6.0, false);
    allowed.store(true, Ordering::Relaxed);
    d.watch(7.0, true);
    assert_eq!(d.gate(&none), Gate::Scanning);
    assert_eq!(scan(&mut d), Some(0));
    assert_eq!(d.gate(&none), Gate::Empty);
    folder.put("a.wav", &wav(100));
    d.watch(8.0, false);
    d.watch(9.0, true);
    assert_eq!(scan(&mut d), Some(1));
    // Nothing changed: nothing is loaded again.
    d.rescan();
    assert_eq!(scan(&mut d), None);
    assert_eq!(d.gate(&folder.library()), Gate::Open);
}

/// Android does not show its question a third time: the app stays in front.
#[test]
fn a_question_that_is_not_shown_counts_as_refused() {
    let mut d = Device::new(
        PathBuf::new(),
        String::new(),
        Some(Box::new(Fake(Arc::default()))),
    );
    d.watch(0.0, true);
    d.request(1.0);
    d.watch(1.5, true);
    assert_eq!(d.gate(&Library::default()), Gate::Ask);
    d.watch(2.5, true);
    assert_eq!(d.gate(&Library::default()), Gate::Refused);
}

/// The app with made-up music and a song playing.
fn playing_app() -> Rustify {
    let mut app = Rustify::new();
    app.command(Command::Play);
    app
}

fn playing(app: &Rustify) -> bool {
    app.playback.playing
}

#[test]
fn a_call_pauses_and_gives_the_music_back() {
    let mut app = playing_app();
    app.command(Command::FocusLossTransient);
    assert!(!playing(&app));
    // Told twice, as when a ring becomes a call.
    app.command(Command::FocusLossTransient);
    app.command(Command::FocusGain);
    assert!(playing(&app));
}

#[test]
fn what_the_listener_paused_stays_paused() {
    let mut app = playing_app();
    app.command(Command::Pause);
    app.command(Command::FocusLossTransient);
    app.command(Command::FocusGain);
    assert!(!playing(&app));
    // Also a pause during the interruption, from a headset.
    app.command(Command::Play);
    app.command(Command::FocusLossTransient);
    app.command(Command::Pause);
    app.command(Command::FocusGain);
    assert!(!playing(&app));
}

#[test]
fn a_loss_for_good_pulled_headphones_and_a_refusal_do_not_resume() {
    for command in [Command::FocusLoss, Command::Noisy, Command::FocusDenied] {
        let mut app = playing_app();
        app.command(Command::FocusLossTransient);
        app.command(command);
        app.command(Command::FocusGain);
        assert!(!playing(&app), "{command:?}");
    }
}

#[test]
fn a_skip_during_an_interruption_does_not_end_it() {
    let mut app = playing_app();
    app.command(Command::FocusLossTransient);
    app.command(Command::Next);
    assert!(!playing(&app));
    assert!(app.interrupted);
    app.command(Command::FocusGain);
    assert!(playing(&app));
}

#[test]
fn ducking_keeps_playing_and_ends_with_the_focus() {
    let mut app = playing_app();
    app.command(Command::FocusDuck);
    assert!(playing(&app) && app.deck.duck);
    app.command(Command::FocusGain);
    assert!(playing(&app) && !app.deck.duck);
}

#[test]
fn the_buttons_move_through_the_queue() {
    let mut app = playing_app();
    let start = app.playback.index;
    app.command(Command::Next);
    assert_eq!(app.playback.index, start + 1);
    app.command(Command::Previous);
    assert_eq!(app.playback.index, start);
    app.command(Command::Toggle);
    assert!(!playing(&app));
    app.command(Command::Toggle);
    assert!(playing(&app));
    app.command(Command::Seek(20_000));
    assert!((app.playback.position - 20.0).abs() < 0.01);
    app.command(Command::Stop);
    assert!(!playing(&app));
    assert_eq!(Command::from_code(5, -3), Some(Command::Seek(0)));
    assert_eq!(Command::from_code(99, 0), None);
}

#[test]
fn only_news_is_told_outside() {
    let status = Status {
        track: Some("a".into()),
        playing: true,
        position_ms: 10_000,
        ..Status::default()
    };
    let later = |position_ms| Status {
        position_ms,
        ..status.clone()
    };
    let second = Duration::from_secs(1);
    assert!(!status.differs(&later(11_100), second));
    // A seek, and a song that began again.
    assert!(status.differs(&later(30_000), second));
    assert!(status.differs(&later(0), second));
    let paused = Status {
        playing: false,
        ..later(11_000)
    };
    assert!(status.differs(&paused, second));
    assert!(!paused.differs(&paused.clone(), Duration::from_secs(600)));
}

/// An app on `folder`, as after a start: the state file is read, then the music.
fn started(folder: &Folder, file: &std::path::Path) -> Rustify {
    let mut app = Rustify::with_folder(folder.0.clone(), "Music".into(), None);
    app.remember_in(file);
    read_music(&mut app, folder.library());
    app
}

fn read_music(app: &mut Rustify, library: Arc<Library>) {
    app.playback.set_library(library, &mut app.nav);
    app.restore_queue();
}

fn save(app: &mut Rustify, now: Instant) -> bool {
    let Some((file, text)) = app.save_due(now) else {
        return false;
    };
    saved::write(&file, &text).unwrap();
    true
}

#[test]
fn the_queue_the_place_and_the_likes_come_back_paused() {
    let folder = Folder::new();
    for name in ["a.wav", "b.wav", "c.wav"] {
        folder.put(name, &wav(30_000));
    }
    let private = Folder::new();
    let file = private.0.join("state.txt");
    let mut app = started(&folder, &file);
    app.playback.shuffle = true;
    app.playback.repeat = Repeat::All;
    app.playback.play(0, 1);
    app.playback.next();
    app.playback.position = 12.5;
    app.playback.toggle_like(app.playback.queue[0]);
    let before = Saved::of(&app.playback);
    assert!(save(&mut app, Instant::now()));

    let again = started(&folder, &file);
    assert_eq!(Saved::of(&again.playback), before);
    assert!(!again.playback.playing);
    assert_eq!(again.playback.position, 12.5);
}

#[test]
fn a_like_outlives_its_file_being_away() {
    let folder = Folder::new();
    folder.put("a.wav", &wav(100));
    folder.put("b.wav", &wav(100));
    let private = Folder::new();
    let file = private.0.join("state.txt");
    let mut app = started(&folder, &file);
    app.playback.toggle_like(1);
    let both = app.playback.library.clone();
    std::fs::remove_file(folder.0.join("b.wav")).unwrap();
    read_music(&mut app, folder.library());
    assert!(app.playback.liked.is_empty());
    assert!(save(&mut app, Instant::now()));

    let mut again = started(&folder, &file);
    assert!(again.playback.liked.is_empty());
    read_music(&mut again, both);
    assert_eq!(
        again.playback.liked.iter().copied().collect::<Vec<_>>(),
        [1]
    );
}

#[test]
fn the_file_is_not_written_on_every_look() {
    let folder = Folder::new();
    folder.put("a.wav", &wav(30_000));
    let private = Folder::new();
    let mut app = started(&folder, &private.0.join("state.txt"));
    app.playback.play(0, 0);
    let start = Instant::now();
    let at = |s| start + Duration::from_secs(s);
    assert!(save(&mut app, at(0)));
    assert!(!save(&mut app, at(1)));
    app.playback.position = 3.0;
    assert!(!save(&mut app, at(3)));
    app.playback.position = 11.0;
    assert!(save(&mut app, at(11)));
    app.playback.position = 12.0;
    app.playback.pause();
    assert!(save(&mut app, at(12)));
    assert!(!save(&mut app, at(100)));
}

#[test]
fn nothing_is_written_before_the_music_was_read() {
    let private = Folder::new();
    let file = private.0.join("state.txt");
    let mut app = Rustify::with_folder(private.0.clone(), "Music".into(), None);
    app.remember_in(&file);
    assert!(app.save_due(Instant::now()).is_none());
}

#[test]
fn a_damaged_state_file_is_as_none() {
    let folder = Folder::new();
    folder.put("a.wav", &wav(100));
    let private = Folder::new();
    let file = private.0.join("state.txt");
    let mut app = started(&folder, &file);
    app.playback.play(0, 0);
    let whole = Saved::of(&app.playback).encode();
    assert_eq!(Saved::decode(&whole), Some(Saved::of(&app.playback)));
    for damaged in [
        &whole[..whole.len() / 2],
        "",
        "end\n",
        "rustify 9\nend\n",
        "rustify 1\nindex\tx\nend\n",
        "rustify 1\nqueue\nend\n",
        "\u{0}\u{1}garbage",
    ] {
        assert_eq!(Saved::decode(damaged), None, "{damaged:?}");
        std::fs::write(&file, damaged).unwrap();
        assert!(started(&folder, &file).playback.current().is_none());
    }
    std::fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
    assert!(started(&folder, &file).playback.current().is_none());
}
