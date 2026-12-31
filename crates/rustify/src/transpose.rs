//! Songs in another key: the key of a song, and what opens when it is pressed.
use super::*;
use rust_glass::widgets::popup::{popup_at, popup_shown, PopupFrom};
use rustify_core::mix::Tempo;
use rustify_player::{Transpose, MAX_TRANSPOSE};

/// The menu of the key or the one of the tempo.
#[derive(Clone, Copy, Default)]
pub struct SongMenu {
    /// What it grows out of, and whether that is the button for more controls.
    from: Option<PopupFrom>,
    more: bool,
    /// Where it begins from the left. It keeps to it.
    left: Option<f32>,
}
impl SongMenu {
    pub const WIDTH: f32 = 292.;
    pub fn from_more(more: Rect) -> Self {
        Self { from: Some(more.into()), more: true, left: None }
    }
    /// It goes with what it belongs to on the bar, whose place depends on the name of the song.
    pub fn follow(&mut self, rect: Rect, corner: Corner) {
        if !self.more {
            self.from = Some(PopupFrom::Fill { rect, corner })
        }
    }
    pub fn on_bar(&mut self) {
        self.more = false
    }
}

const NOTES: [&str; 12] = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"];
const MINOR_NOTES: [&str; 12] = ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "G♯", "A", "B♭", "B"];

/// A key, by its root in semitones above C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MusicKey {
    pub root: i8,
    pub minor: bool,
}
impl MusicKey {
    /// From its place on the Camelot wheel. One step there is a fifth.
    pub fn camelot(place: &str) -> Option<Self> {
        let minor = place.ends_with('A');
        let n: i8 = place.strip_suffix(['A', 'B'])?.parse().ok().filter(|n| (1..=12).contains(n))?;
        Some(Self { root: (Self::home(minor) + 7 * (n - 8)).rem_euclid(12), minor })
    }
    /// The root at 8 on the wheel, A minor and C major.
    fn home(minor: bool) -> i8 {
        if minor { 9 } else { 0 }
    }
    pub fn place(self) -> String {
        let n = ((self.root - Self::home(self.minor)) * 7 + 7).rem_euclid(12) + 1;
        format!("{n}{}", if self.minor { 'A' } else { 'B' })
    }
    pub fn moved(self, semitones: i8) -> Self {
        Self { root: (self.root + semitones).rem_euclid(12), ..self }
    }
    pub fn name(self) -> String {
        let (note, pattern) = if self.minor { (MINOR_NOTES, "{note} minor") } else { (NOTES, "{note} major") };
        tf(pattern, &[("note", note[self.root as usize])])
    }
}
/// The key a song has once it is moved. The color of its place is only known for the old one.
pub fn moved(t: &Tempo, semitones: i8) -> Tempo {
    match MusicKey::camelot(&t.key).filter(|_| semitones != 0) {
        Some(key) => Tempo { key: key.moved(semitones).place(), color: None, bpm: t.bpm },
        None => t.clone(),
    }
}
/// The shorter way from one root to another.
fn way(from: i8, to: i8) -> i8 {
    (to - from + 5).rem_euclid(12) - 5
}
pub fn signed(semitones: i8) -> String {
    match semitones {
        0 => "0".into(),
        n if n < 0 => format!("−{}", -n),
        n => format!("+{n}"),
    }
}

/// One octave. Returns the root that is pressed.
fn piano(ui: &mut Ui, a: Rect, own: i8, now: MusicKey) -> Option<i8> {
    const WHITE_KEYS: [i8; 7] = [0, 2, 4, 5, 7, 9, 11];
    /// Each with the border between white keys it lies on.
    const BLACK_KEYS: [(i8, f32); 5] = [(1, 0.96), (3, 2.04), (6, 3.94), (8, 5.), (10, 6.06)];
    let w = a.width() / 7.;
    let black = |at: f32| sub(a, at * w - w * 0.31, 0., w * 0.62, a.height() * 0.6);
    let mut picked = None;
    let mut keys = Vec::with_capacity(12);
    let whites = WHITE_KEYS.iter().enumerate().map(|(n, root)| (*root, sub(a, n as f32 * w + 1., 0., w - 2., a.height()), false));
    // The black ones come last. They lie on top, and take the press.
    for (root, b, dark) in whites.chain(BLACK_KEYS.iter().map(|(root, at)| (*root, black(*at), true))) {
        let key = MusicKey { root, ..now };
        let (r, h) = hit(ui, ("piano", root), b, &key.name());
        if let Some(n) = ui.ctx.access_edit(r.id) {
            n.selected(root == now.root);
        }
        if r.clicked() {
            picked = Some(root)
        }
        let on = ui.ctx.animate_bool(r.id.with("on"), root == now.root, Tuning::SNAP).clamp(0., 1.);
        keys.push((root, b, dark, h, press(ui, &r), on))
    }
    let (accent, ink) = (accent_color(), ink_color());
    // White keys are white in a light window as well.
    let negative = ui.ctx.set_negative(false);
    for (root, b, dark, h, down, on) in keys {
        let (rest, lit) = if dark { (Color::hex(0x17161c), Color::hex(0x34323d)) } else { (Color::hex(0xe9e7f0), Color::WHITE) };
        let b = Rect { max: b.max - vec2(0., down * 2.), ..b };
        let mut p = ui.painter();
        if dark {
            // Set off from the white ones, whatever color those have.
            p.fill(Rect { min: b.min - vec2(1.5, 0.), max: b.max + vec2(1.5, 1.5) }, 5., Color::black(0.45));
        }
        p.fill(b, if dark { 4. } else { 6. }, rest.lerp(lit, h).lerp(accent, on));
        if root == own {
            let c = if dark { WHITE } else { Color::hex(0x4b4957) };
            p.fill(Rect::from_center_size(vec2(b.center().x, b.bottom() - 9.), vec2(5., 5.)), Corner::Capsule, c.lerp(ink, on))
        }
    }
    ui.ctx.set_negative(negative);
    picked
}

/// `−  +2  +`. Returns −1 or 1 for the button that was pressed.
pub fn steps(ui: &mut Ui, a: Rect, shown: &str, changed: bool, names: [&str; 2], can: [bool; 2]) -> Option<i8> {
    let side = a.height();
    let mut picked = None;
    for (n, at, i, by) in [(0, 0., Icon::Minus, -1), (1, a.width() - side, Icon::Plus, 1)] {
        let enabled = ui.enabled;
        ui.enabled &= can[n];
        if icon(ui, ("step", n), sub(a, at, 0., side, side), i, names[n], false) {
            picked = Some(by)
        }
        ui.enabled = enabled
    }
    center(ui, a.shrink2(vec2(side, 0.)), shown, 15., Weight::Semibold, if changed { WHITE } else { MUTED });
    picked
}
pub fn stepper(ui: &mut Ui, a: Rect, value: i8) -> Option<i8> {
    let names = [tr("A semitone lower"), tr("A semitone higher")];
    steps(ui, a, &signed(value), value != 0, names, [value > -MAX_TRANSPOSE, value < MAX_TRANSPOSE]).map(|by| value + by)
}

impl Desk {
    pub fn key_menu_id() -> Id {
        Id::new("key-menu")
    }
    /// The song that plays, if it is one that can be moved into another key when played here.
    pub fn adjustable(&self) -> Option<&Track> {
        let t = self.audio.now_playing.as_ref()?;
        (t.narration.is_none() && Transpose::moves(&t.uri)).then_some(t)
    }
    /// The song that plays on this computer, if it can be moved into another key.
    pub fn movable(&self) -> Option<&Track> {
        self.adjustable().filter(|_| self.remote_target().is_none())
    }
    /// How many semitones the song that plays here is moved.
    pub fn transposed(&self, uri: &str) -> i8 {
        self.movable().filter(|t| t.uri == uri).map_or(0, |t| self.extra.transpose.of(&t.uri))
    }
    pub fn change_transpose(&mut self, change: impl FnOnce(&mut Transpose)) {
        change(&mut self.extra.transpose);
        self.player.set_transpose(self.extra.transpose.clone());
        self.save()
    }
    /// Whether one of the two menus of the song is open.
    pub fn song_menu_open(ctx: &Context) -> bool {
        ctx.popup_open(Self::key_menu_id()) || ctx.popup_open(Self::tempo_menu_id()) || ctx.popup_open(Self::mix_menu_id())
    }
    /// The song such a menu is for, what it grows out of and where it goes while it is shown: above
    /// the tempo and the key, which show what a press does. It stays there while they get wider and move.
    pub fn song_menu_at(&mut self, ctx: &mut Context, id: Id, tall: f32, menu: fn(&mut View) -> &mut SongMenu) -> Option<(Track, PopupFrom, Vec2)> {
        let from = menu(&mut self.v).from?;
        if !popup_shown(ctx, id) {
            menu(&mut self.v).left = None;
            return None;
        }
        // It goes with the song, still showing it. Only what can be moved has something to choose.
        let Some(song) = self.movable().cloned() else {
            ctx.set_popup(id, false);
            return None;
        };
        let a = match from {
            PopupFrom::Fill { rect, .. } => rect,
            _ => Rect::default(),
        };
        // The key is below the tempo, and both menus are at the same height.
        let above = if id == Self::key_menu_id() || menu(&mut self.v).more { 26. } else { 9. };
        let left = *menu(&mut self.v).left.get_or_insert(a.left() - 24.);
        Some((song, from, vec2(left, a.top() - above - tall)))
    }
    /// The key of what plays, next to what opened it: the key on the bar or the menu of the player.
    pub fn key_menu(&mut self, ctx: &mut Context) {
        let id = Self::key_menu_id();
        let known = self.movable().and_then(|t| self.tempo(&t.uri)).is_some_and(|t| MusicKey::camelot(&t.key).is_some());
        let Some((song, from, at)) = self.song_menu_at(ctx, id, if known { 250. } else { 152. }, |v| &mut v.key_menu) else { return };
        let own = self.tempo(&song.uri).and_then(|t| MusicKey::camelot(&t.key));
        let shift = self.extra.transpose.of(&song.uri);
        let every = self.extra.transpose.all != 0 && !self.extra.transpose.songs.contains_key(&song.uri);
        let mut picked = None;
        let mut all = every;
        popup_at(ctx, id, from, Some(at), SongMenu::WIDTH, |ui| {
            let line = |ui: &mut Ui, h: f32| row(ui, h).shrink2(vec2(8., 0.));
            let a = line(ui, 48.);
            let now = own.map(|key| key.moved(shift));
            let title = now.map_or_else(|| tr("Key").to_string(), MusicKey::name);
            text(ui, sub(a, 0., 4., a.width() - 52., 24.), &title, 17., Weight::Bold, WHITE);
            let about = match own {
                Some(key) if shift != 0 => tf("Recorded in {key}", &[("key", &key.name())]),
                Some(_) => tr("As recorded").to_string(),
                None => tr("The key of this song is not known").to_string(),
            };
            text(ui, sub(a, 0., 26., a.width() - 52., 18.), &about, 12.5, Weight::Regular, MUTED);
            if let (Some(key), Some(t)) = (now, self.tempo(&song.uri)) {
                let shown = self.key_color(moved(t, shift));
                let w = mixer::key_chip_width(ui, &key.place());
                mixer::key_chip(ui, sub(a, a.width() - w, 7., w, 17.), &shown)
            }
            if let (Some(key), Some(now)) = (own, now) {
                let a = line(ui, 96.);
                picked = piano(ui, sub(a, 0., 2., a.width(), 90.), key.root, now).map(|root| way(key.root, root))
            }
            let a = line(ui, 44.);
            let auto = tr("Auto");
            let w = button_width(ui, auto, 13., 15., 72.);
            if chip(ui, "auto", sub(a, 0., 6., w, 32.), auto, 13., shift == 0) {
                picked = Some(0)
            }
            picked = picked.or(stepper(ui, sub(a, a.width() - 116., 5., 116., 34.), shift));
            let a = line(ui, 40.);
            text(ui, sub(a, 0., 0., a.width() - 60., 40.), tr("For all songs"), 14., Weight::Medium, WHITE);
            let r = ui.in_rect("all", sub(a, a.width() - 52., 6., 52., 28.), |ui| {
                ui.enabled &= shift != 0;
                ui.add(Toggle::new(&mut all).scale(0.86).tint(accent_color()))
            });
            ui.ctx.access_label(r.id, tr("For all songs"))
        });
        let uri = song.uri.as_str();
        match picked.filter(|n| *n != shift) {
            // What holds for all songs is changed for all of them.
            Some(n) if every => self.change_transpose(|t| t.all = n),
            Some(n) => self.change_transpose(|t| t.set(uri, n)),
            None if all && !every => self.change_transpose(|t| {
                t.all = shift;
                t.songs.remove(uri);
            }),
            None if every && !all => self.change_transpose(|t| {
                t.all = 0;
                t.set(uri, shift)
            }),
            None => (),
        }
    }
    /// Spotify colors the places on the wheel. Another song may tell the color of this one.
    pub fn key_color(&self, mut t: Tempo) -> Tempo {
        if t.color.is_none() {
            t.color = self.mixer.tempos.values().find(|o| o.key == t.key).and_then(|o| o.color)
        }
        t
    }
    /// Semitones for all songs, and a way back for those with an amount of their own.
    pub fn transpose_settings(&mut self, ui: &mut Ui) {
        if let Some(b) = self.setting(ui, tr("Transpose all songs")) {
            let all = self.extra.transpose.all;
            if let Some(n) = stepper(ui, b, all) {
                self.change_transpose(|t| t.all = n)
            }
            if self.v.settings_query.trim().is_empty() {
                para(ui, tr("In semitones, the tempo stays the same. Press the key next to a song on the player to change only that one."))
            }
        }
        let own = self.extra.transpose.songs.len();
        if own == 0 {
            return;
        }
        if let Some(b) = self.setting(ui, tr("Songs with a key of their own")) {
            let label = format!("{} ({own})", tr("Reset"));
            if pill(ui, "transpose-reset", b, &label, Some(Icon::Undo), false) {
                self.change_transpose(|t| t.songs.clear())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_know_their_place_on_the_wheel() {
        for (place, name) in [("8A", "A minor"), ("8B", "C major"), ("11A", "F♯ minor"), ("5A", "C minor"), ("1B", "B major"), ("12B", "E major"), ("4B", "A♭ major"), ("1A", "G♯ minor")] {
            let key = MusicKey::camelot(place).unwrap_or_else(|| panic!("{place}"));
            assert_eq!((key.name().as_str(), key.place().as_str()), (name, place));
        }
        for n in 1..=12 {
            for letter in ['A', 'B'] {
                let place = format!("{n}{letter}");
                let key = MusicKey::camelot(&place).unwrap();
                assert_eq!(key.place(), place);
                assert_eq!(key.moved(12), key);
                assert_eq!(key.moved(5).moved(-5), key);
            }
        }
        for wrong in ["", "A", "0A", "13B", "8C", "8"] {
            assert_eq!(MusicKey::camelot(wrong), None, "{wrong}");
        }
    }
    #[test]
    fn a_key_is_reached_the_shorter_way() {
        assert_eq!((way(9, 0), way(0, 9), way(0, 6), way(6, 0), way(4, 4)), (3, -3, 6, 6, 0));
        let t = Tempo { bpm: 143., key: "11A".into(), color: Some(0xff00ff) };
        assert_eq!(moved(&t, 2), Tempo { bpm: 143., key: "1A".into(), color: None });
        assert_eq!(moved(&t, 0), t);
        assert_eq!((signed(-3), signed(0), signed(12)), ("−3".into(), "0".into(), "+12".into()));
    }
}
