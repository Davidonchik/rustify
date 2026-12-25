//! Taps a finger on the screens of a 412 by 915 phone. No GPU and no window: only the logic runs.

use rust_glass::input::Event;
use rust_glass::prelude::*;
use rustify_mobile::Rustify;
use rustify_mobile::state::{Repeat, Tab};

struct Phone {
    ctx: Context,
    app: Rustify,
    time: f64,
    size: Vec2,
}

impl Phone {
    fn new() -> Self {
        Self::sized(vec2(412.0, 915.0))
    }

    fn sized(size: Vec2) -> Self {
        let mut phone = Self {
            ctx: Context::new(),
            app: Rustify::new(),
            time: 0.0,
            size,
        };
        phone.app.setup(&mut phone.ctx);
        phone.wait();
        phone
    }

    fn frame(&mut self, events: &[Event]) {
        self.time += 1.0 / 60.0;
        let mut events = events;
        for _ in 0..3 {
            self.ctx.begin_frame(self.size, 1.0, self.time, events);
            self.app.update(&mut self.ctx, &FrameInfo::default());
            self.ctx.end_frame();
            events = &[];
            if !self.ctx.wants_relayout() {
                break;
            }
        }
    }

    /// Lets animations come to rest.
    fn wait(&mut self) {
        (0..90).for_each(|_| self.frame(&[]));
    }

    fn tap(&mut self, x: f32, y: f32) {
        self.frame(&[Event::PointerMoved(vec2(x, y))]);
        self.frame(&[Event::PointerDown]);
        self.frame(&[Event::PointerUp]);
        self.frame(&[Event::PointerLeft]);
        self.wait();
    }
}

#[test]
fn the_tab_bar_changes_pages_and_back_returns() {
    let mut p = Phone::new();
    p.tap(283.0, 856.0);
    assert_eq!(p.app.nav.tab, Tab::Library);
    // The second row of the library, then the back button.
    p.tap(150.0, 258.0);
    assert_eq!(p.app.nav.page(), Some(6));
    p.tap(34.0, 60.0);
    assert_eq!(p.app.nav.page(), None);
    p.tap(150.0, 258.0);
    // A second press on the tab of the page clears it.
    p.tap(283.0, 856.0);
    assert_eq!((p.app.nav.tab, p.app.nav.page()), (Tab::Library, None));
    p.tap(206.0, 856.0);
    assert_eq!(p.app.nav.tab, Tab::Search);
    p.frame(&[Event::Back]);
    assert_eq!(p.app.nav.tab, Tab::Home);
}

#[test]
fn the_mini_player_plays_likes_and_opens() {
    let mut p = Phone::new();
    let song = p.app.playback.current().unwrap();
    let liked = p.app.playback.liked.contains(&song);
    p.tap(370.0, 785.0);
    assert!(p.app.playback.playing && !p.app.nav.player);
    p.tap(320.0, 785.0);
    assert_ne!(p.app.playback.liked.contains(&song), liked);
    assert!(!p.app.nav.player);
    p.tap(150.0, 785.0);
    assert!(p.app.nav.player);
}

#[test]
fn every_control_of_the_player_answers() {
    let mut p = Phone::new();
    p.tap(150.0, 785.0);
    p.tap(206.0, 781.0);
    assert!(p.app.playback.playing);
    p.tap(206.0, 781.0);
    assert!(!p.app.playback.playing);
    p.tap(287.0, 781.0);
    assert_eq!(p.app.playback.index, 1);
    p.tap(125.0, 781.0);
    assert_eq!(p.app.playback.index, 0);
    p.tap(43.0, 781.0);
    assert!(p.app.playback.shuffle);
    p.tap(369.0, 781.0);
    assert_eq!(p.app.playback.repeat, Repeat::All);
    // Three quarters of the way along the seek bar, which spans 30 to 382.
    p.tap(294.0, 703.0);
    let done = p.app.playback.position / p.app.playback.duration();
    assert!((done - 0.75).abs() < 0.01, "{done}");
    p.tap(206.0, 865.0);
    assert!(p.app.nav.queue);
    // The first song in the queue.
    let next = p.app.playback.queue[1];
    p.tap(150.0, 148.0);
    assert_eq!(p.app.playback.current(), Some(next));
    p.tap(34.0, 60.0);
    assert!(!p.app.nav.player && !p.app.nav.queue);
}

#[test]
fn nothing_below_the_player_can_be_touched() {
    let mut p = Phone::new();
    p.tap(150.0, 785.0);
    p.tap(283.0, 856.0);
    assert!(p.app.nav.player);
    assert_eq!(p.app.nav.tab, Tab::Home);
}

#[test]
fn the_clock_runs_only_while_playing() {
    let mut p = Phone::new();
    let at = p.app.playback.position;
    p.wait();
    assert_eq!(p.app.playback.position, at);
    p.app.playback.toggle();
    p.wait();
    assert!((p.app.playback.position - at - 1.5).abs() < 0.1);
}

#[test]
fn a_phone_on_its_side_has_its_controls_at_the_right() {
    let mut p = Phone::sized(vec2(915.0, 412.0));
    // The tab bar stands beside the mini player.
    p.tap(858.0, 352.0);
    assert_eq!(p.app.nav.tab, Tab::Library);
    p.tap(617.0, 352.0);
    assert!(p.app.playback.playing && !p.app.nav.player);
    p.tap(200.0, 352.0);
    assert!(p.app.nav.player);
    p.tap(637.0, 298.0);
    assert!(!p.app.playback.playing);
    p.tap(751.0, 298.0);
    assert_eq!(p.app.playback.index, 1);
    // The queue takes the place of the cover.
    p.tap(837.0, 60.0);
    assert!(p.app.nav.queue);
    let next = p.app.playback.queue[2];
    p.tap(150.0, 109.0);
    assert_eq!(p.app.playback.current(), Some(next));
    p.tap(394.0, 60.0);
    assert!(!p.app.nav.player);
}
