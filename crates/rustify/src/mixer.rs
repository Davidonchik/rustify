//! Mix: songs of a playlist go over into each other in time. What the listener chooses is kept on
//! this computer, by playlist and pair of songs; tempo, key and beats come from Spotify.
use super::*;
use rustify_core::mix::{planned, Beatmatch, FxStyle, Grid, LoopStyle, MixTransition, PlaylistMix, Song, Tempo, Transition};
use rustify_player::{Blend, Curve, EqBlend, FilterBlend, UpcomingSource, VolumeBlend};

/// Height a transition takes under its song.
pub const GAP: f32 = 36.;
/// Beats and waveforms are only needed around what plays and what is edited.
const MAX_GRIDS: usize = 8;
const RETRY: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Mix {
    pub on: bool,
    /// Whether the list is shown and played in the order that mixes best, see [`PlaylistSort::BestMix`].
    pub best: bool,
    /// Somebody chose another order while it was mixed, and gets that the next time as well.
    pub own_order: bool,
    /// The listener turned Mix on or off here, so Spotify's state no longer changes it.
    pub chosen: bool,
    /// Transitions somebody chose, by [`pair`]. All others are automatic.
    pub pairs: HashMap<String, Transition>,
    /// Pairs saved here, including an explicit Auto (`None`). Sync leaves them alone.
    #[serde(default)]
    pub local: HashSet<String>,
    /// Pairs last taken from Spotify, which sync may update or remove.
    #[serde(default)]
    pub synced: HashSet<String>,
}
pub(crate) fn pair(a: &str, b: &str) -> String {
    format!("{a} {b}")
}
pub enum Loaded {
    Tempos(Option<HashMap<String, Tempo>>),
    /// Nothing more comes for one of the requests for tempos.
    TemposEnd,
    /// The best order for the songs of a list that [`songs_key`] stands for.
    Order(String, u64, Vec<usize>),
    Grid(String, Option<Grid>),
}
/// Tells whether a list still has the same songs in the same places.
fn songs_key(tracks: &[Track]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    tracks.iter().for_each(|t| t.uri.hash(&mut h));
    h.finish()
}
/// An order that was found or is being looked for.
struct Arranged {
    key: u64,
    order: Option<Vec<usize>>,
}
pub(crate) enum MixAction {
    Close,
    Panel(Pane),
    ExpandPlayer,
    FullScreen,
    /// Another theme, for the other version of the interface.
    UseTheme(String),
    Switch(String, Box<[Track; 2]>),
    Toggle(String),
    Shuffle,
    ShuffleList(String, String, Vec<Track>, usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Audition {
    Open,
    Listen,
    Edit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum CurveKind {
    Volume,
    Eq,
    Filter,
}

#[derive(Clone, Copy)]
pub(crate) struct PendingAudition {
    pub(crate) started: f64,
    pub(crate) deadline: f64,
    pub(crate) ring: bool,
    pub(crate) request: Audition,
}

pub(crate) struct CurveDrag {
    pub(crate) kind: CurveKind,
    pub(crate) lane: usize,
    pub(crate) index: usize,
    pub(crate) previous: Option<Transition>,
    pub(crate) curve: Curve,
    pub(crate) offset: Vec2,
    pub(crate) moved: bool,
}

pub(crate) struct Editor {
    pub(crate) list: String,
    pub(crate) songs: [Track; 2],
    pub(crate) opened: f64,
    pub(crate) closing: Option<f64>,
    /// Whether the editor fills the page like Spotify's expanded panel.
    pub(crate) expanded: bool,
    /// What is stored for the pair when the editor opened.
    pub(crate) saved: Option<Transition>,
    /// What the controls currently show. `None` means Auto.
    pub(crate) draft: Option<Transition>,
    pub(crate) undo: Vec<Option<Transition>>,
    pub(crate) redo: Vec<Option<Transition>>,
    pub(crate) custom: Option<Transition>,
    pub(crate) audition: Option<Audition>,
    pub(crate) dragging: Option<(usize, Option<Transition>)>,
    pub(crate) curve_drag: Option<CurveDrag>,
    pub(crate) editing_curve: Option<CurveKind>,
    pub(crate) hover_curve: Option<CurveKind>,
    pub(crate) pending: Option<PendingAudition>,
    pub(crate) nudge: Option<(usize, f64, u64)>,
    pub(crate) preset_offset: f32,
    pub(crate) reveal_preset: bool,
}

impl Editor {
    pub(crate) fn new(list: String, songs: [Track; 2], saved: Option<Transition>, now: f64, expanded: bool) -> Self {
        Self {
            list, songs, opened: now, closing: None, expanded, saved, draft: saved,
            undo: Vec::new(), redo: Vec::new(), custom: saved.filter(|t| t.preset.is_none()),
            audition: Some(Audition::Open), dragging: None,
            curve_drag: None, editing_curve: None, hover_curve: None, pending: None,
            preset_offset: 0., reveal_preset: true, nudge: None,
        }
    }

    pub(crate) fn is_dragging(&self) -> bool {
        self.dragging.is_some() || self.curve_drag.is_some()
    }

    fn remember_draft(&mut self) {
        if let Some(t) = self.draft.filter(|t| t.preset.is_none()) {
            self.custom = Some(t);
        }
        self.reveal_preset = true;
    }

    pub(crate) fn changed(&mut self) {
        self.remember_draft();
        self.pending = None;
        self.audition = Some(Audition::Edit);
    }

    /// Commit a curve drag: Spotify waits two seconds with a ring on the
    /// preview button before playing the edited transition.
    fn curve_changed(&mut self, now: f64) {
        self.remember_draft();
        self.audition = None;
        self.pending = Some(PendingAudition {
            started: now,
            deadline: now + 2.,
            ring: true,
            request: Audition::Edit,
        });
    }

    fn defer_changed(&mut self, now: f64) {
        self.remember_draft();
        self.audition = None;
        self.pending = Some(PendingAudition {
            started: now,
            deadline: now + 0.2,
            ring: false,
            request: Audition::Edit,
        });
    }

    /// Ends a pointer drag: records one undo step and only now lets the
    /// sounding transition follow the new draft.
    pub(crate) fn end_drag(&mut self, now: f64) {
        if let Some((_, previous)) = self.dragging.take() {
            if previous != self.draft {
                self.record(previous);
            }
            self.defer_changed(now);
            return;
        }
        if let Some(drag) = self.curve_drag.take() {
            if drag.moved && drag.previous != self.draft {
                self.record(drag.previous);
                self.curve_changed(now);
            }
        }
    }

    pub(crate) fn record(&mut self, previous: Option<Transition>) {
        self.nudge = None;
        if previous == self.draft {
            return;
        }
        if self.undo.len() == 250 {
            self.undo.remove(0);
        }
        self.undo.push(previous);
        self.redo.clear();
    }

    pub(crate) fn change(&mut self, next: Option<Transition>) {
        if self.draft != next {
            let previous = self.draft;
            self.draft = next;
            self.record(previous);
            self.changed();
        }
    }

    pub(crate) fn history(&mut self, redo: bool) {
        if self.is_dragging() {
            return;
        }
        let (from, to) = if redo { (&mut self.redo, &mut self.undo) } else { (&mut self.undo, &mut self.redo) };
        if let Some(next) = from.pop() {
            self.nudge = None;
            to.push(self.draft);
            self.draft = next;
            self.changed();
        }
    }
}
pub struct Mixer {
    pub(crate) tempos: HashMap<String, Tempo>,
    /// What tempos were asked for, by list and length.
    asked: HashSet<(String, usize)>,
    pub(crate) grids: HashMap<String, Option<Arc<Grid>>>,
    pub(crate) retry: Option<Instant>,
    /// The settings behind the last automatic transitions.
    settings: Vec<(Blend, Transition)>,
    /// How the songs that were played last came in, and those before each of them, by their uri.
    came_in: Vec<(String, Vec<Transition>)>,
    /// What an automatic transition must not repeat, by [`pair`]. It stays as it was when the pair was
    /// first looked at, so that what is heard is what was shown.
    recent: HashMap<String, Vec<Transition>>,
    /// Requests for tempos that still run.
    asking: usize,
    /// The best order of lists, by their uri.
    orders: HashMap<String, Arranged>,
    /// Counts up with each change of those.
    pub(crate) arranged: u32,
    /// Context, both songs and the transition the player knows about.
    pub sent: Option<(String, [String; 2], Blend)>,
    pub(crate) editor: Option<Editor>,
    pub(crate) confirm: Option<MixAction>,
    pub(crate) panel_width: Option<f32>,
    /// Wakes the app while there is something to plan, see [`App::woken`].
    ticking: Option<tokio::task::JoinHandle<()>>,
    /// A channel of its own, because a minimized window reads no other events.
    pub(crate) tx: mpsc::Sender<Loaded>,
    pub(crate) rx: mpsc::Receiver<Loaded>,
}
impl Default for Mixer {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self { tempos: HashMap::new(), asked: HashSet::new(), grids: HashMap::new(), retry: None, settings: Vec::new(), came_in: Vec::new(), recent: HashMap::new(), asking: 0, orders: HashMap::new(), arranged: 0, sent: None, editor: None, confirm: None, panel_width: None, ticking: None, tx, rx }
    }
}
impl Mixer {
    /// How `song` was gone over into, and the songs before it.
    fn came_in(&self, song: &str) -> &[Transition] {
        self.came_in.iter().find(|c| c.0 == song).map_or(&[], |c| &c.1)
    }
    /// Remembers that `a` goes over into `b` like this.
    fn goes_over(&mut self, a: &str, b: &str, t: Transition) {
        let before = self.came_in(a).to_vec();
        self.came_in.retain(|c| c.0 != b);
        self.came_in.insert(0, (b.into(), [t].into_iter().chain(before).take(rustify_core::mix::MEMORY).collect()));
        self.came_in.truncate(8)
    }
    /// Has the best order looked for again, from the song that plays then.
    pub(crate) fn forget_order(&mut self, list: &str) {
        self.orders.remove(list);
        self.arranged += 1
    }
}
impl Drop for Mixer {
    fn drop(&mut self) {
        if let Some(t) = self.ticking.take() {
            t.abort()
        }
    }
}
/// Name Spotify shows for a transition, `Auto` when nothing is stored for the pair.
pub fn transition_name(t: Option<&Transition>) -> &'static str {
    match t {
        None => "Auto",
        Some(t) => match t.preset {
            Some(preset) => preset.label(),
            None => "Custom",
        },
    }
}
pub fn key_chip_width(ui: &mut Ui, key: &str) -> f32 {
    ui.ctx.measure(key, 11., Weight::Bold).x + 10.
}
/// The key of a song on the Camelot wheel, in the color of its place there.
pub fn key_chip(ui: &mut Ui, a: Rect, t: &Tempo) {
    if t.key.is_empty() {
        return;
    }
    let place = t.key.trim_end_matches(['A', 'B']).parse::<f32>().unwrap_or(0.);
    let color = t.color.map_or_else(|| Color::from_hsv(place / 12., 0.45, 1.), Color::hex);
    let b = sub(a, 0., (a.height() - 17.) * 0.5, key_chip_width(ui, &t.key), 17.);
    ui.painter().fill(b, 4., color);
    let l = ui.layout_text(&t.key, &TextStyle::new(11.).weight(Weight::Bold));
    ui.painter().text(b.center() - l.size * 0.5, &l, Color::BLACK)
}

/// The record-shaped transport on mixed playlists in the Spotify skin.
pub fn mix_play(ui: &mut Ui, a: Rect, playing: bool, loading: bool) -> bool {
    let (r, h) = hit(ui, "context", a, if playing { tr("Pause") } else { tr("Play") });
    let b = PressEffect::update(ui.ctx, &r, 1.).rect.expand(1.2 * h);
    let mut p = ui.painter();
    p.shadow(b, Corner::Capsule, 12., Color::black(0.35));
    p.fill(b, Corner::Capsule, accent_color());
    p.fill(b.shrink(3.), Corner::Capsule, Color::BLACK);
    p.gradient(b.shrink(5.), Corner::Capsule, Color::hex(0x282828), Color::hex(0x737373), vec2(0.4, 1.));
    p.stroke(b.shrink(5.), Corner::Capsule, 1., Color::white(0.6));
    if loading {
        ui.in_rect(r.id.with("wait"), b.shrink(14.), |ui| {
            ui.add(Spinner::new().size(28.).color(WHITE));
        });
    } else {
        p.icon(a.center(), a.width().min(a.height()) * 0.45, if playing { Icon::Pause } else { Icon::Play }, WHITE);
    }
    r.clicked()
}

fn mix_button(ui: &mut Ui, a: Rect, on: bool) -> bool {
    mix_pill(ui, "mix", a, tr("Mix"), tr("Mix"), 1., on)
}

/// The capsule with the bars and `Mix` in it, at `s` times the usual size.
pub(crate) fn mix_pill(ui: &mut Ui, key: impl std::hash::Hash, a: Rect, label: &str, text: &str, s: f32, on: bool) -> bool {
    let (r, h) = hit(ui, key, a, label);
    let b = PressEffect::update(ui.ctx, &r, 1.).rect;
    let mut p = ui.painter();
    let fill = if on { accent_color().fade(0.24 + 0.08 * h) } else { Color::white(0.1 + 0.08 * h) };
    p.fill(b, Corner::Capsule, fill);
    if !on {
        picture::rim(&mut p, b, Corner::Capsule)
    }
    for (dx, dy) in [(16., -2.), (21., 3.), (26., -4.)] {
        let x = b.left() + dx * s;
        p.line(vec2(x, b.center().y - 7. * s), vec2(x, b.center().y + 7. * s), 1.2 * s, WHITE);
        p.fill(Rect::from_center_size(vec2(x, b.center().y + dy * s), vec2(4. * s, 2. * s)), 0.5, WHITE);
    }
    center(ui, sub(b, 23. * s, 0., b.width() - 23. * s, b.height()), text, 14. * s, Weight::Semibold, WHITE);
    r.clicked()
}

impl Desk {
    pub fn mixes(&self, list: &str) -> bool {
        self.extra.mixes.get(list).is_some_and(|m| m.on)
    }
    pub fn toggle_mix(&mut self, list: &str) {
        let m = self.extra.mixes.entry(list.into()).or_default();
        m.chosen = true;
        m.on ^= true;
        let on = m.on;
        if on {
            self.player.set_shuffle(false);
            // The songs of a record are in the order somebody meant them to have. A list gets its own back
            // when Mix is turned off.
            m.best = list.starts_with("spotify:playlist:") && !m.own_order;
            self.mixer.forget_order(list)
        } else if self.local.context_uri == list {
            if let (Some((from, _)), Some(to)) = (&self.local.mixing_from, &self.local.now_playing) {
                self.player.send(PlayerCommand::EditMix {
                    context_uri: list.into(),
                    songs: [(from.clone(), 0), (to.uri.clone(), to.duration_ms)],
                    blend: None,
                    audition: false,
                });
            }
        }
        self.save()
    }
    /// Takes what Spotify knows of a playlist's Mix, keeping transitions chosen here.
    pub(crate) fn apply_playlist_mix(&mut self, list: &str, mix: PlaylistMix) -> bool {
        let changed = merge_playlist_mix(self.extra.mixes.entry(list.into()).or_default(), mix);
        if changed {
            self.save();
        }
        changed
    }
    pub fn tempo(&self, uri: &str) -> Option<&Tempo> {
        self.mixer.tempos.get(uri)
    }
    pub(crate) fn chosen(&self, list: &str, a: &str, b: &str) -> Option<Transition> {
        self.extra.mixes.get(list)?.pairs.get(&pair(a, b)).copied().map(Transition::from_saved)
    }
    /// Stores the editor draft for its pair, or removes the stored transition for Auto.
    pub(crate) fn commit_mix_draft(&mut self, e: &mut Editor) {
        let key = pair(&e.songs[0].uri, &e.songs[1].uri);
        let m = self.extra.mixes.entry(e.list.clone()).or_default();
        match e.draft {
            Some(t) => { m.pairs.insert(key.clone(), t.to_saved()); }
            None => { m.pairs.remove(&key); }
        }
        m.local.insert(key.clone());
        m.synced.remove(&key);
        e.saved = e.draft;
        self.save();
    }
    /// Whether the editor is showing this pair of songs.
    pub(crate) fn editing_pair(&self, list: &str, a: &str, b: &str) -> bool {
        self.mixer.editor.as_ref().is_some_and(|e| e.closing.is_none() && e.list == list && e.songs[0].uri == a && e.songs[1].uri == b)
    }
    /// Asks once for the tempos of the `len` songs of `list`, and again some time after a failure.
    pub fn want_tempos<'a>(&mut self, list: &str, len: usize, uris: impl Iterator<Item = &'a str>) {
        let m = &mut self.mixer;
        if m.asked.iter().any(|(l, n)| l == list && *n == len) || m.retry.is_some_and(|at| at.elapsed() < RETRY) {
            return;
        }
        m.asked.insert((list.into(), len));
        let missing: HashSet<&str> = uris.filter(|u| u.starts_with("spotify:track:") && !m.tempos.contains_key(*u)).collect();
        if !missing.is_empty() {
            m.asking += 1;
            self.jobs.tempos(missing.into_iter().map(String::from).collect(), m.tx.clone())
        }
    }
    pub(crate) fn grid(&mut self, uri: &str) -> Option<Arc<Grid>> {
        if let Some(grid) = self.mixer.grids.get(uri) {
            return grid.clone();
        }
        if !uri.starts_with("spotify:track:") || self.mixer.retry.is_some_and(|at| at.elapsed() < RETRY) {
            return None;
        }
        let m = &mut self.mixer;
        if m.grids.len() >= MAX_GRIDS {
            let (sent, editor) = (&m.sent, &m.editor);
            m.grids.retain(|u, _| sent.as_ref().is_some_and(|s| s.1.contains(u)) || editor.as_ref().is_some_and(|e| e.songs.iter().any(|t| t.uri == *u)))
        }
        m.grids.insert(uri.into(), None);
        self.jobs.grid(uri.into(), m.tx.clone());
        None
    }
    pub(crate) fn blend(&mut self, list: &str, [a, b]: [&Track; 2]) -> Option<Blend> {
        let own = if self.editing_pair(list, &a.uri, &b.uri) {
            self.mixer.editor.as_ref().and_then(|e| e.draft)
        } else if self.mixes(list) {
            self.chosen(list, &a.uri, &b.uri)
        } else {
            None
        };
        let chosen = own.or_else(|| self.global_mix_transition());
        self.planned([a, b], chosen.as_ref())
    }
    pub(crate) fn send_mix_edit(&mut self, e: &Editor, audition: bool) {
        let transition = if audition { e.draft } else { e.saved };
        let blend = self.planned(e.songs.each_ref(), transition.as_ref());
        self.player.send(PlayerCommand::EditMix {
            context_uri: e.list.clone(),
            songs: e.songs.each_ref().map(|t| (t.uri.clone(), t.duration_ms)),
            blend,
            audition,
        });
    }
    pub(crate) fn planned(&mut self, [a, b]: [&Track; 2], chosen: Option<&Transition>) -> Option<Blend> {
        let grids = [a, b].map(|t| self.grid(&t.uri));
        let song = |t: &Track, n: usize| Song {
            duration_ms: t.duration_ms,
            bpm: self.tempo(&t.uri).map_or(0., |t| t.bpm),
            key: self.tempo(&t.uri).map_or("", |t| &t.key),
            grid: grids[n].as_deref().filter(|g| !g.beats.is_empty()),
        };
        let key = pair(&a.uri, &b.uri);
        let recent = self.mixer.recent.get(&key).cloned().unwrap_or_else(|| self.mixer.came_in(&a.uri).to_vec());
        let (first, second) = (song(a, 0), song(b, 1));
        let (blend, settings) = planned(&first, &second, chosen, &recent)?;
        if chosen.is_none() && !self.mixer.settings.iter().any(|s| s.0 == blend) {
            if first.grid.is_some() && second.grid.is_some() {
                if self.mixer.recent.len() > 2000 {
                    self.mixer.recent.clear()
                }
                self.mixer.recent.insert(key, recent);
            }
            // The song that comes next and the pair in the editor, before and after its lyrics arrive.
            self.mixer.settings.truncate(3);
            self.mixer.settings.insert(0, (blend, settings))
        }
        Some(blend)
    }
    /// The songs of a list in this order. The best one takes a moment to find, and until then they are
    /// in their own.
    pub fn songs_in_order(&self, uri: &str, tracks: &[Track], sort: PlaylistSortSetting) -> Vec<usize> {
        if sort.key == PlaylistSort::BestMix {
            if let Some(order) = self.mixer.orders.get(uri).filter(|a| a.key == songs_key(tracks)).and_then(|a| a.order.clone()) {
                return order;
            }
        }
        playlist_sort_order(tracks, sort)
    }
    /// Looks for the best order of the mixed lists that are open or play, once their tempos are there.
    fn want_order(&mut self) {
        let mut lists = vec![self.route.uri().to_owned(), self.local.context_uri.clone()];
        lists.dedup();
        for uri in lists {
            if !self.extra.mixes.get(&uri).is_some_and(|m| m.on && m.best) {
                continue;
            }
            let Some(page) = self.pages.get(&Route::item(&uri)).cloned() else { continue };
            let Page::List(l) = &*page else { continue };
            let key = songs_key(&l.tracks);
            if self.mixer.orders.get(&uri).is_some_and(|a| a.key == key) {
                continue;
            }
            self.want_tempos(&uri, l.tracks.len(), l.tracks.iter().map(|t| t.uri.as_str()));
            if self.mixer.asking > 0 || !self.mixer.asked.contains(&(uri.clone(), l.tracks.len())) {
                continue;
            }
            // From the song that is heard, so that all others are still to come.
            let now = self.local.now_playing.as_ref().filter(|_| self.local.context_uri == uri);
            // What is passed over would tear those apart that it stands between.
            let (heard, rest): (Vec<usize>, Vec<usize>) = (0..l.tracks.len()).partition(|&i| l.tracks[i].is_playable() && !self.track_blocked(&l.tracks[i]));
            let first = now.and_then(|t| heard.iter().position(|&i| l.tracks[i].uri == t.uri)).unwrap_or(0);
            let items = heard.iter().map(|&i| &l.tracks[i]).map(|t| rustify_core::mix::order::Item {
                tempo: self.tempo(&t.uri).cloned(),
                artist: t.artists.first().map_or(String::new(), |a| a.uri.clone()),
            }).collect();
            self.mixer.orders.insert(uri.clone(), Arranged { key, order: None });
            self.jobs.arrange(uri, key, items, first, [heard, rest], self.mixer.tx.clone())
        }
    }
    /// Has the songs of a list that plays go on in the order it is shown in.
    pub(crate) fn arrange_queue(&mut self, uri: &str) {
        if self.local.context_uri != uri {
            return;
        }
        let Some(page) = self.pages.get(&Route::item(uri)).cloned() else { return };
        if let Page::List(l) = &*page {
            self.player.send(PlayerCommand::Arrange { context_uri: uri.into(), tracks: self.playlist_tracks_ordered(l) })
        }
    }
    /// Tells the player how the current song goes over into the next. Also runs while the window
    /// is minimized.
    pub fn mix_tick(&mut self) {
        let mut learned_bpm = false;
        while let Ok(loaded) = self.mixer.rx.try_recv() {
            match loaded {
                Loaded::TemposEnd => self.mixer.asking = self.mixer.asking.saturating_sub(1),
                Loaded::Order(list, key, order) => {
                    if let Some(a) = self.mixer.orders.get_mut(&list).filter(|a| a.key == key) {
                        a.order = Some(order);
                        self.mixer.arranged += 1;
                        self.arrange_queue(&list)
                    }
                }
                Loaded::Tempos(Some(all)) => {
                    for (uri, tempo) in &all {
                        learned_bpm |= self.extra.paces.record_bpm(uri, tempo.bpm);
                    }
                    self.mixer.tempos.extend(all);
                }
                Loaded::Tempos(None) => {
                    self.mixer.asked.clear();
                    self.mixer.retry = Some(Instant::now())
                }
                Loaded::Grid(uri, Some(grid)) => {
                    self.mixer.grids.insert(uri, Some(Arc::new(grid)));
                }
                Loaded::Grid(uri, None) => {
                    self.mixer.grids.remove(&uri);
                    self.mixer.retry = Some(Instant::now())
                }
            }
        }
        self.want_order();
        if learned_bpm && self.extra.paces.unit == rustify_player::TempoUnit::Bpm {
            self.player.set_paces(self.extra.paces.clone());
        }
        // A target BPM needs the tempo of what plays next before it starts.
        if self.extra.paces.unit == rustify_player::TempoUnit::Bpm && self.extra.paces.all_bpm.is_some() {
            let playing = self.local.clone();
            if let Some(t) = playing.now_playing.as_ref().filter(|t| t.narration.is_none() && t.uri.starts_with("spotify:track:")) {
                let ahead = playing.upcoming.iter().map(|i| i.track.uri.as_str());
                self.want_tempos(&t.uri, playing.upcoming.len(), ahead.chain([t.uri.as_str()]));
            }
        }
        // Keep the pair open in the editor ready, even when it is not next in playback.
        if let Some([a, b]) = self.mixer.editor.as_ref().filter(|e| e.closing.is_none()).map(|e| [e.songs[0].uri.clone(), e.songs[1].uri.clone()]) {
            let key = format!("pair:{a}:{b}");
            self.want_tempos(&key, 2, [a.as_str(), b.as_str()].into_iter());
            let _ = self.grid(&a);
            let _ = self.grid(&b);
        }
        let audio = self.local.clone();
        // The timer waits for the end of a song, which a mixed one never reaches.
        let whole = matches!(self.v.sleep, Some(SleepTimer::EndOfTrack { .. }));
        let mixed = self.global_mix() || self.mixes(&audio.context_uri);
        let next = next_in_mix(&audio).filter(|_| !whole).filter(|(a, b)| mixed && mixable(a) && mixable(b));
        let context = &audio.context_uri;
        let blend = next.and_then(|(a, b)| {
            if self.tempo(&a.uri).is_none() || self.tempo(&b.uri).is_none() {
                let ahead = audio.upcoming.iter().map(|i| i.track.uri.as_str());
                // Named by both songs, as one that is queued later need not change how many there are.
                self.want_tempos(&pair(&a.uri, &b.uri), audio.upcoming.len(), ahead.chain([a.uri.as_str()]))
            }
            Some(([a.uri.clone(), b.uri.clone()], self.blend(context, [a, b])?))
        });
        let known = self.mixer.sent.as_ref().map(|s| (&s.0, &s.1, &s.2));
        if known == blend.as_ref().map(|(songs, blend)| (context, songs, blend)) {
            return;
        }
        let blends = blend.iter().map(|([a, b], blend)| ((a.clone(), b.clone()), *blend)).collect();
        self.player.send(PlayerCommand::SetMix { context_uri: context.clone(), blends });
        if let Some(([a, b], blend)) = &blend {
            let t = self.chosen(context, a, b).unwrap_or_else(|| self.automatic(blend));
            self.mixer.goes_over(a, b, t)
        }
        self.mixer.sent = blend.map(|(songs, blend)| (context.clone(), songs, blend));
        let m = &mut self.mixer;
        if m.sent.is_none() {
            if let Some(t) = m.ticking.take() {
                t.abort()
            }
        } else if m.ticking.is_none() {
            m.ticking = Some(tokio::spawn(async {
                loop {
                    tokio::time::sleep(Duration::from_secs(2)).await;
                    crate::tray::wake()
                }
            }))
        }
    }

    // ----- in the playlist -----

    /// Mix behind the buttons at the top of the Spotify version, and whether there was room for it.
    /// The order of the list takes what is left of that line, so this comes first.
    pub fn mix_beside(&mut self, ui: &mut Ui, uri: &str) -> bool {
        let a = self.v.head_actions;
        let w = ui.ctx.measure(tr("Mix"), 14., Weight::Semibold).x + 51.;
        if !css::spotify() || a.width() < w {
            return false;
        }
        if mix_button(ui, sub(a, 0., (a.height() - 32.) * 0.5, w, 32.), self.mixes(uri)) {
            self.request_mix_action(MixAction::Toggle(uri.into()), ui.ctx)
        }
        self.v.head_actions.min.x += w + 12.;
        true
    }
    /// Albums have no playlist sort row to hold Mix when the header is narrow.
    pub fn mix_album(&mut self, ui: &mut Ui, uri: &str) {
        if self.mix_beside(ui, uri) {
            return;
        }
        let w = ui.ctx.measure(tr("Mix"), 14., Weight::Semibold).x + 51.;
        let free = self.v.head_actions;
        let a = if !css::spotify() && free.width() >= w {
            free
        } else {
            let a = row(ui, 36.);
            ui.space(8.);
            a
        };
        let on = self.mixes(uri);
        let clicked = if css::spotify() {
            mix_button(ui, sub(a, 0., 0., w, 32.), on)
        } else {
            pill(ui, "mix", sub(a, a.width() - w, (a.height() - 36.) * 0.5, w, 36.), tr("Mix"), Some(Icon::Crossfade), on)
        };
        if clicked {
            self.request_mix_action(MixAction::Toggle(uri.into()), ui.ctx)
        }
    }
    /// Turns Mix on and off, next to what else changes the whole list. In the Spotify version it may be
    /// `above` already, see [`Self::mix_beside`].
    pub fn mix_tools(&mut self, ui: &mut Ui, l: &PlaylistPage, own: bool, above: bool) {
        let on = self.mixes(&l.uri);
        if !css::spotify() {
            let a = self.v.head_actions;
            let w = ui.ctx.measure(tr("Mix"), 14., Weight::Semibold).x + 51.;
            if pill(ui, "mix", sub(a, a.width() - w, 1., w, 36.), tr("Mix"), Some(Icon::Crossfade), on) {
                self.request_mix_action(MixAction::Toggle(l.uri.clone()), ui.ctx)
            }
            return;
        }
        if above && !own {
            return;
        }
        let a = row(ui, 32.);
        let mut x = 0.;
        for (n, (i, label, shown)) in [(Icon::Plus, tr("Add"), own), (Icon::Crossfade, tr("Mix"), !above), (Icon::Pencil, tr("Name & details"), own)].into_iter().enumerate() {
            if !shown {
                continue;
            }
            let w = ui.ctx.measure(label, 14., Weight::Semibold).x + 51.;
            let rect = sub(a, x, 0., w, 32.);
            let clicked = if n == 1 { mix_button(ui, rect, on) } else { pill(ui, ("tool", n), rect, label, Some(i), false) };
            if clicked {
                match n {
                    0 => {
                        self.v.focus_search = true;
                        self.go(Route::Search(String::new()))
                    }
                    1 => self.request_mix_action(MixAction::Toggle(l.uri.clone()), ui.ctx),
                    _ => self.popup(ui.ctx, menus::Menu::Edit { uri: l.uri.clone(), name: l.title.clone(), desc: l.description.clone(), original_name: l.title.clone(), original_desc: l.description.clone(), folder: false }),
                }
            }
            x += w + 8.
        }
        ui.space(12.)
    }
    /// The transition between two rows of the table, `GAP` high.
    pub fn transition_chip(&mut self, ui: &mut Ui, id: Id, a: Rect, list: &str, [from, to]: [&Track; 2]) {
        if !a.intersects(&ui.clip) {
            return;
        }
        let editing = self.editing_pair(list, &from.uri, &to.uri);
        let stored = if editing {
            self.mixer.editor.as_ref().and_then(|e| e.draft)
        } else {
            self.chosen(list, &from.uri, &to.uri)
        };
        let available = mixable(from) && mixable(to);
        let label = tr(if available { transition_name(stored.as_ref()) } else { "Content cannot be mixed" });
        let w = ui.ctx.measure(label, 13.5, Weight::Medium).x + 24.;
        let b = sub(a, 0., 4., w, 28.);
        let line = |y: f32| sub(a, 19., y, 1., 3.5);
        ui.painter().fill(line(0.), 0., Color::white(0.1));
        ui.painter().fill(line(32.5), 0., Color::white(0.1));
        let (r, h) = hit(ui, id, b, &tf("Transition: {name}", &[("name", label)]));
        let bg = if editing { Color::WHITE } else { Color::white(0.1 + 0.07 * h) };
        ui.painter().fill(b, 8., bg);
        let c = if editing { Color::hex(0x121212) } else if available { text_color() } else { MUTED };
        let l = ui.layout_text(label, &TextStyle::new(13.5).weight(Weight::Medium));
        ui.painter().text(vec2(b.left() + 12., (b.center().y - l.size.y * 0.5).round()), &l, c);
        if !available && r.hovered {
            ui.ctx.cursor = rust_glass::context::Cursor::NotAllowed;
            tooltip(ui.ctx, r.id, b, label);
        }
        if r.clicked() && available {
            if self.remote_target().is_some() {
                ui.ctx.toast(Some(Icon::Info), tr("Not available while connected to this device"));
            } else if editing {
                self.request_mix_action(MixAction::Close, ui.ctx);
            } else {
                self.request_mix_action(MixAction::Switch(list.into(), Box::new([from.clone(), to.clone()])), ui.ctx);
            }
            ui.ctx.request_repaint();
        }
    }

    // ----- one transition -----

    pub fn editing_mix(&self) -> bool {
        self.mixer.editor.is_some()
    }
    /// What an automatic transition does, as a start for changes.
    pub(crate) fn automatic(&self, blend: &Blend) -> Transition {
        let found = self.mixer.settings.iter().find(|s| s.0 == *blend).map(|s| s.1).unwrap_or_default();
        // Where it was found to fit, so that a change elsewhere does not move it.
        Transition { start_ms: [Some(blend.leave_ms), Some(blend.enter_ms)], ..found }
    }
    /// Plays the last seconds before the transition, and then it.
    pub(crate) fn listen_pair(&self, songs: &[Track; 2], blend: Blend) {
        let songs = songs.each_ref().map(|song| (song.uri.clone(), song.duration_ms));
        self.player.send(PlayerCommand::PreviewMix { songs, blend });
    }
}
/// What the 0.2.3 sync parser wrote before it read presets and styles: only timing survived.
fn legacy_synced(t: &Transition) -> bool {
    t.preset.is_none()
        && t.volume == VolumeBlend::Smooth
        && t.eq == EqBlend::BassSwap
        && t.filter == FilterBlend::None
        && t.shift == [0, 0]
        && t.start_ms.iter().all(Option::is_some)
        && t.volume_out_curve.is_none()
        && t.volume_in_curve.is_none()
        && t.eq_out_curve.is_none()
        && t.eq_in_curve.is_none()
        && t.filter_out_curve.is_none()
        && t.filter_in_curve.is_none()
        && t.effect == FxStyle::None
        && t.looping == LoopStyle::None
        && t.beatmatch == Beatmatch::Auto
}

/// Brings in Spotify's Mix state and transitions, leaving what was chosen here in place.
/// Pairs taken from Spotify follow later changes and disappear when Spotify drops them.
fn merge_playlist_mix(m: &mut Mix, mix: PlaylistMix) -> bool {
    let mut changed = false;
    if mix.mixed && !m.chosen && !m.on {
        m.on = true;
        changed = true;
    }
    let mut seen = HashSet::new();
    for t in mix.transitions {
        let key = pair(&t.from, &t.to);
        seen.insert(key.clone());
        if m.local.contains(&key) {
            continue;
        }
        if m.pairs.get(&key) == Some(&t.transition) {
            if m.synced.insert(key) {
                changed = true;
            }
            continue;
        }
        let replace = !m.pairs.contains_key(&key)
            || m.synced.contains(&key)
            || m.pairs.get(&key).is_some_and(legacy_synced);
        if replace {
            m.pairs.insert(key.clone(), t.transition);
            m.synced.insert(key);
            changed = true;
        }
    }
    let stale: Vec<String> = m.synced.iter().filter(|k| !seen.contains(*k)).cloned().collect();
    for key in stale {
        m.synced.remove(&key);
        if m.pairs.remove(&key).is_some() {
            changed = true;
        }
    }
    changed
}
/// The song that plays, and the one a mixed playlist takes it into: whatever is heard next, be it from
/// the list, shuffled, queued or found by autoplay. Only a list that begins again does so without a
/// transition. The player leaves that out for a shuffled one, whose order is new each time.
fn next_in_mix(audio: &PlayerState) -> Option<(&Track, &Track)> {
    let next = audio.upcoming.iter().find(|i| i.track.is_playable())?;
    let follows = match next.source {
        UpcomingSource::Context(n) => audio.shuffle || n > audio.context_index,
        UpcomingSource::Autoplay(_) | UpcomingSource::UserQueue(_) => true,
    };
    audio.now_playing.as_ref().filter(|a| follows && a.uri != next.track.uri).map(|a| (a, &next.track))
}
pub(crate) fn mixable(track: &Track) -> bool {
    track.is_playable() && track.narration.is_none() && track.duration_ms >= 1250
        && (track.uri.starts_with("spotify:track:") || track.uri.starts_with("spotify:local:"))
}
#[test]
fn it_is_known_how_the_last_songs_came_in() {
    let t = |bars| Transition { bars, ..Default::default() };
    let mut m = Mixer::default();
    assert!(m.came_in("a").is_empty());
    m.goes_over("a", "b", t(1));
    m.goes_over("b", "c", t(2));
    m.goes_over("c", "d", t(9));
    // It was planned anew, which replaces the first plan.
    m.goes_over("c", "d", t(3));
    let bars = |m: &Mixer, s: &str| m.came_in(s).iter().map(|t| t.bars).collect::<Vec<_>>();
    assert_eq!((bars(&m, "b"), bars(&m, "c"), bars(&m, "d")), (vec![1], vec![2, 1], vec![3, 2, 1]));
    (0..20).for_each(|n| m.goes_over(&format!("{n}"), &format!("{}", n + 1), t(4)));
    assert!(m.came_in.len() <= 8 && bars(&m, "20") == [4; 5]);
}
#[test]
fn a_mix_goes_on_into_whatever_comes_next() {
    use rustify_player::UpcomingItem;
    use UpcomingSource::*;
    let track = |id: &str| Track { uri: format!("spotify:track:{id}"), playable: true, ..Default::default() };
    let next = |source: UpcomingSource, shuffle: bool| {
        let audio = PlayerState {
            now_playing: Some(track("a")),
            context_index: 3,
            shuffle,
            upcoming: Arc::new(vec![UpcomingItem { source, track: track("b") }]),
            ..Default::default()
        };
        next_in_mix(&audio).map(|(a, b)| (a.uri.clone(), b.uri.clone())) == Some((track("a").uri, track("b").uri))
    };
    assert!(next(Context(4), false) && next(Autoplay(0), false) && next(Autoplay(7), false));
    assert!(!next(Context(0), false), "repeat begins the list again");
    assert!(next(Context(5), false), "a song in between cannot be played");
    assert!(next(Context(9), true) && next(Context(0), true) && next(Autoplay(0), true), "shuffled");
    assert!(next(UserQueue(0), false) && next(UserQueue(0), true), "queued");
    let track = track("a");
    let again = PlayerState { now_playing: Some(track.clone()), upcoming: Arc::new(vec![UpcomingItem { source: UserQueue(0), track }]), ..Default::default() };
    assert!(next_in_mix(&again).is_none(), "a song does not go over into itself");
}
#[test]
fn spotify_mix_brings_transitions_and_respects_local_choices() {
    let mut m = Mix::default();
    let remote = Transition { bars: 6, start_ms: [Some(1000), Some(250)], ..Default::default() };
    let mix = PlaylistMix {
        mixed: true,
        transitions: vec![MixTransition { from: "spotify:track:a".into(), to: "spotify:track:b".into(), transition: remote }],
    };
    assert!(merge_playlist_mix(&mut m, mix.clone()));
    assert!(m.on && m.pairs.contains_key("spotify:track:a spotify:track:b"));
    let local = Transition { bars: 2, ..Default::default() };
    m.pairs.insert("spotify:track:a spotify:track:b".into(), local);
    m.synced.remove("spotify:track:a spotify:track:b");
    m.local.insert("spotify:track:a spotify:track:b".into());
    assert!(!merge_playlist_mix(&mut m, mix));
    assert_eq!(m.pairs["spotify:track:a spotify:track:b"], local);
    m.on = false;
    m.chosen = true;
    assert!(!merge_playlist_mix(&mut m, PlaylistMix { mixed: true, transitions: vec![] }));
    assert!(!m.on);
}

#[test]
fn playlist_mix_follows_spotify_edits_but_not_local_ones() {
    let remote = |bars| MixTransition {
        from: "spotify:track:a".into(),
        to: "spotify:track:b".into(),
        transition: Transition { bars, ..Default::default() },
    };
    let mut m = Mix::default();
    assert!(merge_playlist_mix(&mut m, PlaylistMix { mixed: true, transitions: vec![remote(4)] }));
    assert_eq!(m.pairs["spotify:track:a spotify:track:b"].bars, 4);
    // A later edit in Spotify replaces a transition that came from Spotify.
    assert!(merge_playlist_mix(&mut m, PlaylistMix { mixed: true, transitions: vec![remote(8)] }));
    assert_eq!(m.pairs["spotify:track:a spotify:track:b"].bars, 8);
    // Setting Auto in Spotify removes it here too.
    assert!(merge_playlist_mix(&mut m, PlaylistMix { mixed: true, transitions: vec![] }));
    assert!(!m.pairs.contains_key("spotify:track:a spotify:track:b"));
    // A transition edited here wins over sync, also after Spotify changes it.
    m.pairs.insert("spotify:track:a spotify:track:b".into(), Transition { bars: 2, ..Default::default() });
    m.local.insert("spotify:track:a spotify:track:b".into());
    assert!(!merge_playlist_mix(&mut m, PlaylistMix { mixed: true, transitions: vec![remote(16)] }));
    assert_eq!(m.pairs["spotify:track:a spotify:track:b"].bars, 2);
    // Timing from the first sync implementation is corrected by the richer parser.
    let mut old = Mix::default();
    old.pairs.insert("spotify:track:a spotify:track:b".into(), Transition {
        start_ms: [Some(1_000), Some(250)],
        ..Default::default()
    });
    assert!(merge_playlist_mix(&mut old, PlaylistMix { mixed: true, transitions: vec![remote(8)] }));
    assert_eq!(old.pairs["spotify:track:a spotify:track:b"], remote(8).transition);
}
#[test]
fn auto_choice_and_sync_sets_survive_sync_and_restart() {
    let key = "spotify:track:a spotify:track:b".to_string();
    let remote = |bars| MixTransition {
        from: "spotify:track:a".into(),
        to: "spotify:track:b".into(),
        transition: Transition { bars, ..Default::default() },
    };
    let mut m = Mix::default();
    assert!(merge_playlist_mix(&mut m, PlaylistMix { mixed: true, transitions: vec![remote(4)] }));
    assert!(m.synced.contains(&key) && !m.local.contains(&key));
    // Setting Auto here records a local choice even though the pair is absent.
    m.pairs.remove(&key);
    m.synced.remove(&key);
    m.local.insert(key.clone());
    assert!(!merge_playlist_mix(&mut m, PlaylistMix { mixed: true, transitions: vec![remote(8)] }));
    assert!(!m.pairs.contains_key(&key), "a local Auto is not turned back into a blend");
    let saved = serde_json::to_vec(&m).unwrap();
    let mut restored: Mix = serde_json::from_slice(&saved).unwrap();
    assert!(restored.local.contains(&key) && !restored.synced.contains(&key) && !restored.pairs.contains_key(&key));
    assert!(!merge_playlist_mix(&mut restored, PlaylistMix { mixed: true, transitions: vec![remote(16)] }));
    assert!(!restored.pairs.contains_key(&key));
}

#[test]
fn a_transition_is_named_by_what_it_does() {
    assert_eq!(transition_name(None), "Auto");
    let t = rustify_core::mix::Preset::Fade.transition();
    assert_eq!(transition_name(Some(&t)), "Fade");
    let mut t = t;
    t.preset = None;
    assert_eq!(transition_name(Some(&t)), "Custom");
    t.shift = [0, 4];
    assert_eq!(transition_name(Some(&t)), "Custom");
}
