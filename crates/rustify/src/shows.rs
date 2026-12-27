//! Podcasts in the look of Apple Music: what a show and an episode say about themselves, and the transcript.
use super::*;
use menus::Menu;
use podcast::{Episode, Said, Show, Transcript};

/// Lines of text are not wider, so that they can be read.
const READ: f32 = 680.;
const BODY: f32 = 14.;
const EPISODE: f32 = 112.;
const TRAILER: f32 = 80.;

/// What was played shorter than this was not begun, and what has no more than that left is over.
const BEGUN: u64 = 5_000;
const OVER: u64 = 15_000;
/// How many episodes are remembered.
const HEARD: usize = 500;
/// The line that shows how far an episode was played: as wide and high as the one of Spotify.
const LINE: Vec2 = vec2(85., 4.);

/// How far an episode was played here. Spotify is not told, but knows what was played elsewhere.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Heard {
    pub ms: u64,
    pub done: bool,
    /// What Spotify said at that time. Once it says something else, that is newer.
    pub told: Option<(u64, bool)>,
    /// When it was played, since 1970.
    pub at: u64,
}

/// Takes over that Spotify says `now` of an episode.
fn learn(heard: &mut HashMap<String, Heard>, uri: &str, now: (u64, bool)) {
    match heard.get_mut(uri) {
        Some(h) if h.told.is_none() => h.told = Some(now),
        Some(h) if h.told != Some(now) => {
            heard.remove(uri);
        }
        _ => (),
    }
}

/// What is said in the episode that was opened last.
#[derive(Default)]
pub struct Words {
    pub uri: String,
    /// `None` while it loads.
    pub said: Option<Result<Arc<Transcript>, &'static str>>,
    /// Where each part ends, and for which width.
    ends: (f32, Vec<f32>),
}

/// The part that is said at `ms`.
fn part_at(parts: &[Said], ms: u64) -> Option<usize> {
    parts.partition_point(|p| p.start_ms <= ms).checked_sub(1)
}

fn stars(average: f32) -> String {
    let s = format!("{average:.1}");
    if i18n::current() == Language::English { s } else { s.replace('.', ",") }
}

impl Desk {
    /// How far an episode was played, and whether to the end.
    fn heard(&self, uri: &str) -> (u64, bool) {
        self.extra.heard.get(uri).map(|h| (h.ms, h.done)).or_else(|| self.v.told.get(uri).copied()).unwrap_or_default()
    }
    /// Where an episode goes on that was not played to its end.
    fn goes_on(&self, uri: &str) -> Option<u64> {
        let (ms, done) = self.heard(uri);
        (!done && ms >= BEGUN).then_some(ms)
    }
    /// What has just been asked to play goes on where it stopped, if it is an episode.
    pub fn go_on_from(&mut self, uri: &str) {
        self.v.hears = uri.to_owned();
        if let Some(ms) = self.goes_on(uri) {
            self.player.seek_ms(ms)
        }
    }
    /// Takes over how far the episodes of a page were played by what Spotify says.
    pub fn learn_heard(&mut self, p: &Page) {
        let episodes = match p {
            Page::Show(s, _) => s.episodes.as_slice(),
            Page::Episode(e) => std::slice::from_ref(e),
            _ => return,
        };
        for e in episodes {
            let now = (e.played_ms, e.finished);
            self.v.told.insert(e.uri.clone(), now);
            learn(&mut self.extra.heard, &e.uri, now)
        }
    }
    /// Keeps how far the episode that plays here has come. One that the queue came to goes on too.
    pub fn remember_heard(&mut self) {
        let l = self.local.clone();
        let Some(t) = l.now_playing.as_ref().filter(|_| l.is_playing() && !l.audio_loading) else { return };
        let speech = rustify_player::is_speech(t);
        if t.uri != self.v.hears {
            self.v.hears = t.uri.clone();
            if let Some(ms) = self.goes_on(&t.uri).filter(|_| speech && l.position_ms < BEGUN) {
                return self.player.seek_ms(ms);
            }
        }
        let ms = l.position_ms / 1000 * 1000;
        let old = self.extra.heard.get(&t.uri);
        if !speech || ms < BEGUN || old.is_some_and(|h| h.ms == ms) {
            return;
        }
        let told = self.v.told.get(&t.uri).copied().or(old.and_then(|h| h.told));
        let now = Heard { ms, done: ms + OVER >= l.duration_ms, told, at: session::now_ms() };
        self.extra.heard.insert(t.uri.clone(), now);
        if self.extra.heard.len() > HEARD {
            let oldest = self.extra.heard.iter().min_by_key(|(_, h)| h.at).map(|(uri, _)| uri.clone());
            self.extra.heard.remove(&oldest.unwrap_or_default());
        }
    }
    /// How long an episode is or how much of it is left, and the part that was played, which is there as
    /// soon as it plays.
    pub fn episode_left(&self, e: &Episode) -> (String, Option<f32>) {
        let on = self.current(&e.uri);
        let (ms, done) = if on { (self.audio.position_ms, false) } else { self.heard(&e.uri) };
        if done {
            return (tr("Finished").into(), None);
        }
        if e.duration_ms == 0 || !on && ms < BEGUN {
            return (format_duration_long(e.duration_ms), None);
        }
        // The last minute is still one.
        let left = e.duration_ms.saturating_sub(ms).div_ceil(60_000).max(1) * 60_000;
        (tf("{time} left", &[("time", &format_duration_long(left))]), Some((ms as f32 / e.duration_ms as f32).min(1.)))
    }
    /// The facts of an episode, and behind them a line with how far it was played.
    #[allow(clippy::too_many_arguments)]
    pub fn facts_heard(&self, ui: &mut Ui, a: Rect, facts: &str, e: &Episode, size: f32, weight: Weight, color: Color) {
        let Some(part) = self.episode_left(e).1 else {
            return text(ui, a, facts, size, weight, color);
        };
        // A narrow page rather cuts the facts than loses the line.
        let words = ui.ctx.measure(facts, size, weight).x.min(a.width() - LINE.x - 10.).max(0.);
        text(ui, sub(a, 0., 0., words + 1., a.height()), facts, size, weight, color);
        let line = rect(a.left() + words + 10., (a.center().y - LINE.y * 0.5).round(), LINE.x, LINE.y);
        ui.painter().fill(line, Corner::Capsule, Color::white(0.3));
        // As a part of the whole line, so that both ends keep its shape.
        let clip = ui.clip;
        ui.clip = clip.intersect(rect(line.left(), line.top() - 1., line.width() * part, line.height() + 2.));
        ui.painter().fill(line, Corner::Capsule, Color::white(0.92));
        ui.clip = clip
    }
    /// What an episode is about and what is said in it, and the way to the others.
    pub fn episode_words(&mut self, ui: &mut Ui, e: &Episode) {
        let key = format!("transcript:{}", e.uri);
        let mut reads = false;
        if e.transcript.is_some() {
            reads = self.v.opened.contains(&key);
            if let Some(n) = self.choices(ui, "words", &[tr("Description"), tr("Transcript")], reads as usize) {
                if n == 1 { self.v.opened.insert(key) } else { self.v.opened.remove(&key) };
                ui.ctx.request_repaint()
            }
            ui.space(18.)
        }
        if let (true, Some(url)) = (reads, &e.transcript) {
            return self.transcript(ui, e, url);
        }
        if !e.description.is_empty() {
            self.told(ui, &e.uri, &e.description, 7);
            ui.space(24.)
        }
        if !e.show_uri.is_empty() {
            let label = tr("See all episodes");
            let w = ui.ctx.measure(label, 14., Weight::Semibold).x + 36.;
            let a = row(ui, 36.);
            if pill(ui, "all-episodes", sub(a, 0., 0., w, 36.), label, None, false) {
                self.open(ui.ctx, &e.show_uri)
            }
        }
    }
    /// A text with its paragraphs, the first `lines` of it until all is asked for.
    fn told(&mut self, ui: &mut Ui, key: &str, s: &str, lines: usize) {
        let w = ui.available_width().min(READ);
        let open = self.v.opened.contains(key);
        let whole = ui.layout_text(s, &TextStyle::new(BODY).wrap(w));
        let short = clamp(ui, s, BODY, Weight::Regular, w, lines);
        let l = if open { &whole } else { &short };
        let a = row(ui, l.size.y);
        ui.painter().text(a.min, l, muted_color());
        if whole.size.y > short.size.y + 1. {
            ui.space(6.);
            let a = row(ui, 24.);
            let label = if open { tr("Show less") } else { tr("Show more") };
            if link_text_ex(ui, ("read", key), a, label, BODY, Weight::Semibold, WHITE).0 && !self.v.opened.remove(key) {
                self.v.opened.insert(key.into());
            }
        }
    }
    /// Everything that is said, with the names of the speakers. A press plays the episode from there.
    fn transcript(&mut self, ui: &mut Ui, e: &Episode, url: &str) {
        if self.v.words.uri != e.uri {
            self.v.words = Words { uri: e.uri.clone(), ..Default::default() };
            self.jobs.transcript(e.uri.clone(), url.to_owned())
        }
        let said = match &self.v.words.said {
            Some(Ok(said)) if !said.parts.is_empty() => said.clone(),
            None => {
                let a = row(ui, 80.);
                return sized_spinner(ui, a.center(), 0.8, 12.);
            }
            failed => {
                let why = failed.as_ref().and_then(|r| r.as_ref().err()).copied().unwrap_or(tr("Couldn't load the transcript."));
                if state(ui, Icon::Lyrics, why, "", Some((tr("Try again"), Icon::Refresh))) {
                    self.v.words = Words::default()
                }
                return;
            }
        };
        para(ui, if said.by_author { tr("Transcript provided by the creator.") } else { tr("This transcript was generated automatically. Its accuracy may vary.") });
        ui.space(14.);
        let w = ui.available_width().min(READ);
        let style = TextStyle::new(BODY).wrap(w);
        if self.v.words.ends.0 != w {
            let mut y = 0.;
            let ends = said.parts.iter().map(|p| {
                y += if p.is_speaker { 44. } else { ui.layout_text(&p.text, &style).size.y + 10. };
                y
            });
            self.v.words.ends = (w, ends.collect())
        }
        let ends = std::mem::take(&mut self.v.words.ends);
        let a = row(ui, ends.1.last().copied().unwrap_or(0.));
        let on = self.current(&e.uri);
        let now = on.then(|| part_at(&said.parts, self.audio.position_ms)).flatten();
        // An hour of talking is long, so only what is in view is drawn.
        let first = ends.1.partition_point(|y| a.top() + y < ui.clip.top());
        for (n, p) in said.parts.iter().enumerate().skip(first) {
            let top = if n == 0 { 0. } else { ends.1[n - 1] };
            if a.top() + top > ui.clip.bottom() {
                break;
            }
            let b = sub(a, 0., top, w, ends.1[n] - top);
            if p.is_speaker {
                let b = sub(b, 0., 16., w, 22.);
                let x = ui.ctx.measure(&p.text, 13., Weight::Bold).x + 10.;
                text(ui, b, &p.text, 13., Weight::Bold, WHITE);
                text(ui, sub(b, x, 0., (w - x).max(0.), 22.), &format_ms(p.start_ms), 12., Weight::Medium, MUTED);
                continue;
            }
            let (r, h) = hit(ui, ("said", n), b, &p.text);
            let l = ui.layout_text(&p.text, &style);
            ui.painter().text(vec2(b.left(), b.top() + 3.), &l, if now == Some(n) { text_color() } else { muted_color().lerp(text_color(), 0.6 * h) });
            if r.clicked() {
                if on { self.seek_active(p.start_ms) } else { self.play_from(&e.as_track(), p.start_ms) }
            }
        }
        self.v.words.ends = ends
    }
    /// The trailer of a podcast, how it is rated and what it is about.
    pub fn show_facts(&mut self, ui: &mut Ui, s: &Show) {
        if let Some(e) = &s.trailer {
            let a = row(ui, TRAILER);
            let b = sub(a, 0., 0., a.width().min(READ), TRAILER);
            let (r, h) = hit(ui, "trailer", b, &e.name);
            ui.painter().fill(b, 12., Color::white(0.07 + 0.05 * h));
            self.cover(ui, sub(b, 10., 10., 60., 60.), &e.art, false, Icon::Mic);
            let w = b.width() - 86. - 64.;
            let on = self.current(&e.uri);
            text(ui, sub(b, 86., 18., w, 22.), &e.name, 14.5, Weight::Semibold, if on { accent_color() } else { WHITE });
            text(ui, sub(b, 86., 41., w, 20.), &format!("{} · {}", tr("Trailer"), format_ms(e.duration_ms)), 13., Weight::Regular, MUTED);
            if play(ui, "play-trailer", sub(b, b.width() - 52., 21., 38., 38.), self.playing(&e.uri), on && self.audio.audio_loading) {
                if on { self.toggle() } else { self.single(&e.as_track()) }
            } else if r.clicked() {
                self.open(ui.ctx, &e.uri)
            } else if r.secondary_clicked {
                self.popup(ui.ctx, Menu::track(e.as_track(), None))
            }
            ui.space(14.)
        }
        let rating = s.rating.map(|(average, by)| (stars(average), format!("({})", format_count(by))));
        let wide = |ui: &mut Ui, s: &str, w| ui.ctx.measure(s, 13.5, w).x;
        let mut widths = Vec::new();
        if let Some((average, by)) = &rating {
            widths.push(wide(ui, average, Weight::Semibold) + wide(ui, by, Weight::Regular) + 53.)
        }
        for t in &s.topics {
            widths.push(wide(ui, &t.0, Weight::Semibold) + 28.)
        }
        if widths.is_empty() {
            return;
        }
        let at = flow(&widths, 8., ui.available_width());
        let a = row(ui, 32. + 40. * at.last().map_or(0, |p| p.1) as f32);
        let place = |n: usize| sub(a, at[n].0, at[n].1 as f32 * 40., widths[n], 32.);
        if let Some((average, by)) = &rating {
            let b = place(0);
            ui.painter().fill(b, Corner::Capsule, Color::white(0.09));
            let x = 14. + wide(ui, average, Weight::Semibold);
            text(ui, sub(b, 14., 0., x, 32.), average, 13.5, Weight::Semibold, WHITE);
            ui.painter().icon(vec2(b.left() + x + 11., b.center().y - 0.5), 13., Icon::Star, text_color());
            text(ui, sub(b, x + 23., 0., b.width() - x - 23., 32.), by, 13.5, Weight::Regular, MUTED)
        }
        for (n, (name, uri)) in s.topics.iter().enumerate() {
            if chip(ui, ("topic", n), place(n + rating.is_some() as usize), name, 13.5, false) {
                self.open_genre(uri, name)
            }
        }
        ui.space(14.)
    }
    /// An episode in the list of its podcast: with what it is about, and buttons that keep and play it.
    pub fn episode_row(&mut self, ui: &mut Ui, s: &ShowPage, tracks: &[Track], i: usize) {
        let (e, t) = (&s.episodes[i], &tracks[i]);
        let b = sub(row(ui, EPISODE + 2.), 0., 0., ui.available_width(), EPISODE);
        if !ui.clip.intersects(&b) {
            return;
        }
        self.v.right_targets.push((b, Menu::track(t.clone(), None)));
        let (r, _) = hit(ui, ("episode", &e.uri), b, &e.name);
        let on = self.current(&e.uri);
        let h = ui.ctx.animate_bool(r.id.with("inside"), r.hovered || self.over(ui, b), Tuning::SNAP);
        ui.painter().fill(b, 12., Color::white(0.075 * h));
        self.cover(ui, sub(b, 10., 12., 88., 88.), &e.art, false, Icon::Mic);
        let w = b.width() - 114. - 112.;
        text(ui, sub(b, 114., 11., w, 22.), &e.name, 14.5, Weight::Semibold, if on { accent_color() } else { WHITE });
        let about = e.description.split_whitespace().collect::<Vec<_>>().join(" ");
        let l = clamp(ui, &about, 13., Weight::Regular, w, 2);
        ui.painter().text(vec2(b.left() + 114., b.top() + 36.), &l, muted_color());
        self.facts_heard(ui, sub(b, 114., 78., w, 20.), &self.episode_facts(e), e, 12.5, Weight::Medium, WHITE);
        let y = b.center().y;
        let saved = self.saved(&e.uri);
        if apple::round(ui, ("keep", i), vec2(b.right() - 84., y), 32., if saved { Icon::Check } else { Icon::Plus }, if saved { tr("Saved") } else { tr("Save") }, false) {
            self.like(ui.ctx, t)
        } else if play(ui, ("play", i), Rect::from_center_size(vec2(b.right() - 33., y), Vec2::splat(38.)), self.playing(&e.uri), on && self.audio.audio_loading) {
            self.play_index(&s.show.name, &s.show.uri, tracks, i, ui.ctx.time)
        } else if r.clicked() {
            self.open(ui.ctx, &e.uri)
        } else if r.secondary_clicked {
            self.popup(ui.ctx, Menu::track(t.clone(), None))
        }
    }
    /// Plays one song or episode from `ms` on.
    fn play_from(&mut self, t: &Track, ms: u64) {
        self.single(t);
        // Also instead of where it stopped. The player takes it as the place to begin at while it still loads.
        self.player.seek_ms(ms)
    }
}

#[test]
fn what_spotify_says_later_is_newer() {
    let mut heard: HashMap<String, Heard> = [("a".to_owned(), Heard { ms: 60_000, ..Default::default() })].into();
    learn(&mut heard, "a", (0, false));
    learn(&mut heard, "a", (0, false));
    assert_eq!(heard["a"], Heard { ms: 60_000, told: Some((0, false)), ..Default::default() }, "nothing new");
    learn(&mut heard, "a", (90_000, false));
    assert!(heard.is_empty(), "it went on elsewhere");
}

#[test]
fn a_transcript_knows_what_is_said_now() {
    let at = |start_ms| Said { start_ms, ..Default::default() };
    let parts = [at(300), at(300), at(5000)];
    assert_eq!([0, 300, 4999, 5000, 90_000].map(|ms| part_at(&parts, ms)), [None, Some(1), Some(1), Some(2), Some(2)]);
}
