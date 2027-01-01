//! Shortcuts in the window and in others, and how the listener changes them in the settings.
use super::*;
use crate::hotkeys::{self, Hotkeys, Status};
use crate::library::{settings_hit_any, settings_mark};
use rust_glass::input::{Input, Modifiers};
use std::collections::BTreeMap;

/// What a shortcut does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Play,
    Previous,
    Next,
    SeekBack,
    SeekAhead,
    Louder,
    Quieter,
    Mute,
    Shuffle,
    Repeat,
    Lyrics,
    Queue,
    Search,
    Find,
    Back,
    Forward,
    FullScreen,
    MiniPlayer,
    Larger,
    Smaller,
    UsualSize,
    // From here on they work in other windows too, and have keys of their own.
    GlobalPlay,
    GlobalPrevious,
    GlobalNext,
    GlobalLouder,
    GlobalQuieter,
    GlobalMute,
    GlobalSeekBack,
    GlobalSeekAhead,
}
/// Every action with its name and its usual keys.
const ACTIONS: [(Action, &str, &str); 29] = [
    (Action::Play, "Play or pause", "Space"),
    (Action::Previous, "Previous track", "Ctrl+Left"),
    (Action::Next, "Next track", "Ctrl+Right"),
    (Action::SeekBack, "5 seconds back", "Shift+Left"),
    (Action::SeekAhead, "5 seconds ahead", "Shift+Right"),
    (Action::Louder, "Volume up", "Ctrl+Up"),
    (Action::Quieter, "Volume down", "Ctrl+Down"),
    (Action::Mute, "Mute", "M"),
    (Action::Shuffle, "Shuffle", "Ctrl+S"),
    (Action::Repeat, "Repeat", "Ctrl+R"),
    (Action::Lyrics, "Lyrics", "L"),
    (Action::Queue, "Queue", "Q"),
    (Action::Search, "Search", "Ctrl+K"),
    (Action::Find, "Find in playlist", "Ctrl+F"),
    (Action::Back, "Back", "Alt+Left"),
    (Action::Forward, "Forward", "Alt+Right"),
    (Action::FullScreen, "Full screen", "F11"),
    (Action::MiniPlayer, "Mini player", "Ctrl+Shift+M"),
    (Action::Larger, "Zoom in", "Ctrl++"),
    (Action::Smaller, "Zoom out", "Ctrl+-"),
    (Action::UsualSize, "Default size", "Ctrl+0"),
    (Action::GlobalPlay, "Play or pause", "Ctrl+Alt+Shift+Space"),
    (Action::GlobalPrevious, "Previous track", "Ctrl+Alt+Shift+Left"),
    (Action::GlobalNext, "Next track", "Ctrl+Alt+Shift+Right"),
    (Action::GlobalLouder, "Volume up", "Ctrl+Alt+Shift+Up"),
    (Action::GlobalQuieter, "Volume down", "Ctrl+Alt+Shift+Down"),
    (Action::GlobalMute, "Mute", ""),
    (Action::GlobalSeekBack, "5 seconds back", ""),
    (Action::GlobalSeekAhead, "5 seconds ahead", ""),
];
impl Action {
    /// Those for the window, or those for other windows.
    pub fn all(global: bool) -> impl Iterator<Item = Self> {
        ACTIONS.iter().map(|a| a.0).filter(move |a| a.global() == global)
    }
    /// Works in other windows too.
    fn global(self) -> bool {
        self as usize >= Self::GlobalPlay as usize
    }
    pub fn label(self) -> &'static str {
        ACTIONS[self as usize].1
    }
    fn usual(self) -> Option<Shortcut> {
        Shortcut::parse(ACTIONS[self as usize].2)
    }
    /// Its name in the settings file and for the desktop, so a variant keeps the one it has.
    pub fn name(self) -> String {
        format!("{self:?}")
    }
    /// The global action with this name.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    pub fn named(name: &str) -> Option<Self> {
        Self::all(true).find(|a| a.name() == name)
    }
    /// Goes on while its keys are held.
    pub fn repeats(self) -> bool {
        matches!(self, Self::Previous | Self::Next | Self::SeekBack | Self::SeekAhead | Self::Louder | Self::Quieter | Self::Larger | Self::Smaller)
            || matches!(self, Self::GlobalLouder | Self::GlobalQuieter | Self::GlobalSeekBack | Self::GlobalSeekAhead)
    }
    /// Works in a text field too.
    fn while_typing(self) -> bool {
        matches!(self, Self::Search | Self::Find | Self::FullScreen | Self::Larger | Self::Smaller | Self::UsualSize)
    }
}

/// A key with the modifiers that are held for it. `command` is Control, or Command on macOS, which
/// has a `control` as well.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub key: Key,
    pub control: bool,
    pub command: bool,
    pub alt: bool,
    pub shift: bool,
}
const KEYS: [(Key, &str); 11] = [
    (Key::Space, "Space"),
    (Key::Backspace, "Backspace"),
    (Key::Delete, "Delete"),
    (Key::Left, "Left"),
    (Key::Right, "Right"),
    (Key::Up, "Up"),
    (Key::Down, "Down"),
    (Key::Home, "Home"),
    (Key::End, "End"),
    (Key::PageUp, "PageUp"),
    (Key::PageDown, "PageDown"),
];
impl Shortcut {
    fn new(key: Key, m: Modifiers) -> Self {
        let key = match key {
            // Plus takes Shift on most keyboards, so its key counts without it too.
            Key::Char('=') => Key::Char('+'),
            Key::Char('_') => Key::Char('-'),
            Key::Char(c) => Key::Char(c.to_lowercase().next().unwrap_or(c)),
            key => key,
        };
        // Other characters say already what Shift did.
        let shift = m.shift && !matches!(key, Key::Char(c) if !c.is_alphabetic());
        Self { key, control: control(m), command: m.command, alt: m.alt, shift }
    }
    /// One for other windows, or `None` when it would take away a key that people type with.
    /// The system knows keys and no characters, so digits and symbols go by their `place`.
    fn global(key: Key, place: Option<char>, m: Modifiers) -> Option<Self> {
        let key = match key {
            Key::Char(c) if !c.is_ascii_alphabetic() => Key::Char(place?),
            key => key,
        };
        let s = Self { shift: m.shift, key, ..Self::new(key, m) };
        (s.control || s.command || s.alt || matches!(key, Key::F(_))).then_some(s)
    }
    /// Reads what [`Self::text`] wrote.
    pub fn parse(s: &str) -> Option<Self> {
        let mut rest = s;
        let mut held = |name: &str| rest.strip_prefix(name).map(|r| rest = r).is_some();
        let (control, command, alt, shift) = (held("Control+"), held("Ctrl+"), held("Alt+"), held("Shift+"));
        let mut chars = rest.chars();
        let key = match (KEYS.iter().find(|k| k.1 == rest), chars.next(), chars.as_str()) {
            (Some(k), ..) => k.0,
            (_, Some('F'), n) if !n.is_empty() => Key::F(n.parse().ok().filter(|n| (1..=24).contains(n))?),
            (_, Some(c), "") => Key::Char(c.to_lowercase().next()?),
            _ => return None,
        };
        Some(Self { key, control, command, alt, shift })
    }
    /// How it is saved, the same on every system.
    fn text(self) -> String {
        let key = match self.key {
            Key::Char(c) => c.to_uppercase().collect(),
            Key::F(n) => format!("F{n}"),
            key => KEYS.iter().find(|k| k.0 == key).map_or("", |k| k.1).to_owned(),
        };
        let held = [(self.control, "Control+"), (self.command, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")];
        held.into_iter().filter(|h| h.0).map(|h| h.1).collect::<String>() + &key
    }
    /// The keys as they are called on the keyboard.
    fn caps(self) -> Vec<String> {
        let key = match self.key {
            Key::Space => tr("Space").to_owned(),
            Key::Left => "←".into(),
            Key::Right => "→".into(),
            Key::Up => "↑".into(),
            Key::Down => "↓".into(),
            Key::PageUp => "Page Up".into(),
            Key::PageDown => "Page Down".into(),
            Key::Char('-') => "−".into(),
            _ => Self { control: false, command: false, alt: false, shift: false, ..self }.text(),
        };
        held(self.control, self.command, self.alt, self.shift).chain([key]).collect()
    }
    /// A text field has no use for it.
    fn beside_text(self) -> bool {
        matches!(self.key, Key::F(_)) || self.command && matches!(self.key, Key::Char(c) if !"acvxyz".contains(c))
    }
}
/// What `command` and `alt` are called.
const NAMES: (&str, &str) = if cfg!(target_os = "macos") { ("Cmd", "Option") } else { ("Ctrl", "Alt") };
/// Names of modifiers that are held.
fn held(control: bool, command: bool, alt: bool, shift: bool) -> impl Iterator<Item = String> {
    [(control, "Control"), (command, NAMES.0), (alt, NAMES.1), (shift, "Shift")].into_iter().filter(|h| h.0).map(|h| h.1.to_owned())
}
/// Control where it is not the key for shortcuts.
fn control(m: Modifiers) -> bool {
    cfg!(target_os = "macos") && m.ctrl
}

/// What the listener changed. An empty text is an action without keys.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Shortcuts(BTreeMap<String, String>);
impl Shortcuts {
    fn of(&self, action: Action) -> Option<Shortcut> {
        match self.0.get(&action.name()) {
            Some(s) if s.is_empty() => None,
            Some(s) => Shortcut::parse(s).or(action.usual()),
            None => action.usual(),
        }
    }
    /// The keys of an action, one after the other.
    pub fn caps(&self, action: Action) -> Vec<String> {
        self.of(action).map_or_else(Vec::new, Shortcut::caps)
    }
    /// The keys of an action in one word, empty when it has none.
    pub fn label(&self, action: Action) -> String {
        self.caps(action).join("+")
    }
    fn action(&self, s: Shortcut) -> Option<Action> {
        // Every other app searches with this one.
        self.owner(s, false).or_else(|| (Shortcut::parse("Ctrl+F") == Some(s)).then_some(Action::Search))
    }
    fn owner(&self, s: Shortcut, global: bool) -> Option<Action> {
        // A later version may bring an action whose usual keys the listener gave to another.
        let own = |a: &Action| self.0.contains_key(&a.name());
        let find = |changed: bool| Action::all(global).find(|a| own(a) == changed && self.of(*a) == Some(s));
        find(true).or_else(|| find(false))
    }
    /// What other windows are asked for.
    pub fn global(&self) -> hotkeys::Keys {
        // The usual keys may belong to another action now.
        Action::all(true).filter_map(|a| Some((a, self.of(a)?))).filter(|(a, s)| self.owner(*s, true) == Some(*a)).collect()
    }
    /// Whether some of these actions have other keys than usual.
    fn changed(&self, global: bool) -> bool {
        Action::all(global).any(|a| self.of(a) != a.usual())
    }
    fn reset(&mut self, global: bool) {
        Action::all(global).for_each(|a| self.set(a, a.usual()))
    }
    fn set(&mut self, action: Action, s: Option<Shortcut>) {
        if s == action.usual() {
            self.0.remove(&action.name());
        } else {
            self.0.insert(action.name(), s.map(Shortcut::text).unwrap_or_default());
        }
    }
    /// Gives `action` these keys, and returns the action that had them. Keys for other windows do not
    /// reach this one, so an action here has to give them up as well.
    fn give(&mut self, action: Action, s: Shortcut) -> Option<Action> {
        let mut before = None;
        for global in [action.global(), !action.global()] {
            if let Some(a) = self.owner(s, global).filter(|a| *a != action) {
                self.set(a, None);
                before = before.or(Some(a))
            }
        }
        self.set(action, Some(s));
        before
    }
    /// Takes the next pressed shortcut among those `wanted`. In a text field only some work.
    pub fn take(&self, input: &mut Input, typing: bool, wanted: impl Fn(Action) -> bool) -> Option<Action> {
        let mut n = 0;
        while let Some(&(key, m)) = input.keys.get(n) {
            let s = Shortcut::new(key, m);
            match self.action(s).filter(|a| !m.system && wanted(*a) && (!typing || a.while_typing() && s.beside_text())) {
                Some(a) => {
                    input.keys.remove(n);
                    if !input.repeat || a.repeats() {
                        return Some(a);
                    }
                }
                None => n += 1,
            }
        }
        None
    }
}

const OTHER_WINDOWS: &str = "Shortcuts in other windows";
/// Height of a line, and the space between two.
const LINE: f32 = 40.;
const SPACE: f32 = 6.;

impl Desk {
    /// Does what the pressed shortcuts say.
    pub fn shortcuts(&mut self, ctx: &mut Context) {
        let typing = self.v.editing;
        let mut seconds = 0;
        while let Some(a) = self.extra.shortcuts.take(&mut ctx.input, typing, |a| matches!(a, Action::SeekBack | Action::SeekAhead)) {
            seconds += if a == Action::SeekBack { -5 } else { 5 }
        }
        self.seek_by(ctx, seconds * 1000);
        while let Some(a) = self.extra.shortcuts.take(&mut ctx.input, typing, |_| true) {
            self.act(ctx, a)
        }
    }
    fn act(&mut self, ctx: &mut Context, action: Action) {
        match action {
            Action::Play | Action::GlobalPlay => self.toggle(),
            Action::Previous | Action::GlobalPrevious => self.skip(-1),
            Action::Next | Action::GlobalNext => self.skip(1),
            Action::SeekBack | Action::SeekAhead => (),
            Action::GlobalSeekBack => self.seek_by(ctx, -5000),
            Action::GlobalSeekAhead => self.seek_by(ctx, 5000),
            Action::Louder | Action::GlobalLouder => self.set_volume_active((self.audio.volume + 0.05).min(1.)),
            Action::Quieter | Action::GlobalQuieter => self.set_volume_active((self.audio.volume - 0.05).max(0.)),
            Action::Mute | Action::GlobalMute => self.mute(),
            // The DJ decides the order of its set.
            Action::Shuffle | Action::Repeat if self.audio.context_uri == rustify_core::dj::URI => (),
            Action::Shuffle => self.toggle_shuffle_active(),
            Action::Repeat => self.cycle_repeat_active(),
            Action::Lyrics if self.v.expanded => self.show_mode(if self.v.stage.mode == 1 { 0 } else { 1 }),
            Action::Lyrics => self.flip(Pane::Lyrics),
            Action::Queue => self.flip(Pane::Queue),
            Action::Search => {
                // The big player hides the field.
                self.v.focus_search = true;
                self.v.expanded = false;
                self.v.fullscreen = false;
                // Not every page has room for the field there.
                if css::apple() && !matches!(self.route, Route::Search(_)) && !self.v.apple.asks {
                    self.go(Route::Search(String::new()))
                }
            }
            // Where a page has nothing to find in, this searches Spotify.
            Action::Find => {
                if !self.find_here(ctx) {
                    self.act(ctx, Action::Search)
                }
            }
            Action::Back => {
                ctx.close_popups();
                self.history_back()
            }
            Action::Forward => {
                ctx.close_popups();
                self.history_forward()
            }
            Action::FullScreen => {
                ctx.close_popups();
                self.full_screen()
            }
            Action::MiniPlayer => self.v.mini_requested |= self.can_mini_player(),
            Action::Larger => self.rescale(ctx, 1),
            Action::Smaller => self.rescale(ctx, -1),
            Action::UsualSize => self.rescale(ctx, 0),
        }
    }
    /// Does what was pressed in other windows, and asks the system for the keys again when they changed.
    pub fn pump_hotkeys(&mut self, ctx: &mut Context) {
        // While the listener presses new keys, the old ones have to come here like any other.
        let paused = self.v.recording.is_some() && !hotkeys::kept_by_desktop();
        let wanted = (self.extra.hotkeys && !paused).then(|| self.extra.shortcuts.global());
        if self.v.hotkeys_for != wanted {
            // The old ones are free before the new ones are asked for.
            self.hotkeys = None;
            self.hotkeys = wanted.clone().map(|keys| Hotkeys::start(keys, ctx.waker()));
            self.v.hotkeys_for = wanted
        }
        while let Some(action) = self.hotkeys.as_ref().and_then(Hotkeys::next) {
            self.act(ctx, action)
        }
    }
    /// Waits for the new keys of an action. Whatever takes the listener elsewhere ends it.
    pub fn record_shortcut(&mut self, ctx: &mut Context, action: Action) {
        let input = &mut ctx.input;
        if self.route != Route::Settings || self.v.expanded || input.pressed || input.secondary_clicked || !input.focused {
            self.v.recording = None;
            return;
        }
        for (key, m) in std::mem::take(&mut input.keys) {
            let s = Shortcut::new(key, m);
            let alone = !s.control && !s.command && !s.alt && !s.shift;
            match key {
                Key::Enter | Key::Tab => continue,
                Key::Escape => (),
                // Without it they would be other keys than the ones that were pressed.
                _ if m.system => {
                    let key = if cfg!(windows) { "Win" } else { "Super" };
                    ctx.toast(Some(Icon::Info), &tf("Shortcuts with {key} belong to the system", &[("key", key)]));
                    break;
                }
                Key::Backspace | Key::Delete if alone => self.extra.shortcuts.set(action, None),
                _ => {
                    let s = if action.global() { Shortcut::global(key, input.place, m) } else { Some(s) };
                    let Some(s) = s else {
                        let label = tf("For other windows it takes {a} or {b} with another key, or a function key", &[("a", NAMES.0), ("b", NAMES.1)]);
                        ctx.toast(Some(Icon::Info), &label);
                        break;
                    };
                    if let Some(other) = self.extra.shortcuts.give(action, s) {
                        let label = tf("{name} had these keys and has none now", &[("name", tr(other.label()))]);
                        ctx.toast(Some(Icon::Info), &label)
                    }
                }
            }
            self.v.recording = None;
            self.save();
            break;
        }
    }
    /// The part of the settings with all shortcuts, or what a search for `q` finds of it.
    pub fn shortcut_settings(&mut self, ui: &mut Ui, q: &str) {
        let mut lines = false;
        for global in [false, true] {
            if global {
                if self.setting_switch(ui, tr(OTHER_WINDOWS), self.extra.hotkeys) {
                    self.extra.hotkeys ^= true;
                    self.save()
                }
                if !self.extra.hotkeys {
                    break;
                }
            }
            let group = if global { OTHER_WINDOWS } else { "Keyboard shortcuts" };
            let keys = &self.extra.shortcuts;
            let label = |a| self.desktop_caps(a).map_or_else(|| keys.label(a), |caps| caps.join("+"));
            let actions: Vec<_> = Action::all(global).filter(|a| settings_hit_any(q, &[a.label(), &label(*a), "Keyboard", group])).collect();
            if actions.is_empty() {
                continue;
            }
            if !q.is_empty() {
                settings_mark();
                if global && !settings_hit_any(q, &[OTHER_WINDOWS]) {
                    // The switch above says it when it is there.
                    para(ui, tr(OTHER_WINDOWS))
                }
            }
            if !std::mem::replace(&mut lines, true) {
                para(ui, tr("Press a line to change its keys. Backspace leaves it without any, Esc keeps the old ones."));
                ui.space(4.)
            }
            if global && !self.hotkey_status(ui) {
                continue;
            }
            let id = ui.make_id(("shortcuts", global));
            ui.scope_id(id, |ui| self.shortcut_lines(ui, &actions, global));
        }
    }
    /// Says what the system made of the keys for other windows, and whether there are any to show.
    fn hotkey_status(&self, ui: &mut Ui) -> bool {
        let status = match &self.hotkeys {
            Some(h) => h.status(),
            // They are away while the listener chooses others.
            None => Status::Ready { taken: vec![] },
        };
        let label = match &status {
            Status::Ready { taken } if taken.is_empty() => return true,
            Status::Ready { taken } => {
                let keys: Vec<_> = taken.iter().map(|a| self.extra.shortcuts.label(*a)).collect();
                tf("Used by another program: {keys}", &[("keys", &keys.join(", "))])
            }
            Status::Desktop(_) => tr("Your desktop keeps these keys. Press a line to change them there.").into(),
            Status::Waiting => tr("Waiting for your desktop to allow the shortcuts").into(),
            Status::Refused => tr("Your desktop did not allow the shortcuts. Turn this off and on to ask again.").into(),
            Status::Missing => tr("Your desktop does not let programs have shortcuts in other windows").into(),
        };
        para(ui, &label);
        matches!(status, Status::Ready { .. } | Status::Desktop(_))
    }
    /// Actions with their keys. A press on one waits for others.
    fn shortcut_lines(&mut self, ui: &mut Ui, actions: &[Action], global: bool) {
        let spacing = std::mem::replace(&mut ui.spacing, SPACE);
        let w = ui.available_width();
        let columns = if w < 600. { 1 } else { 2 };
        let lines = actions.len().div_ceil(columns);
        let a = row(ui, lines as f32 * (LINE + SPACE) - SPACE);
        let half = (w - 12. * (columns - 1) as f32) / columns as f32;
        for (n, &action) in actions.iter().enumerate() {
            let b = sub(a, (n / lines) as f32 * (half + 12.), (n % lines) as f32 * (LINE + SPACE), half, LINE);
            self.shortcut_line(ui, b, action)
        }
        ui.spacing = spacing;
        let own = !global || !hotkeys::kept_by_desktop();
        if own && self.extra.shortcuts.changed(global) && action(ui, tr("Default keys"), Icon::Undo, false) {
            self.extra.shortcuts.reset(global);
            self.v.recording = None;
            self.save()
        }
    }
    /// What the desktop calls the keys of an action that it keeps.
    fn desktop_caps(&self, action: Action) -> Option<Vec<String>> {
        let Status::Desktop(bound) = self.hotkeys.as_ref().filter(|_| action.global())?.status() else { return None };
        Some(bound.into_iter().filter(|b| b.0 == action && !b.1.is_empty()).map(|b| b.1).collect())
    }
    fn shortcut_line(&mut self, ui: &mut Ui, b: Rect, action: Action) {
        let on = self.v.recording == Some(action);
        let desktop = self.desktop_caps(action);
        let there = desktop.is_some();
        let mut caps = desktop.unwrap_or_else(|| self.extra.shortcuts.caps(action));
        let name = tr(action.label());
        let keys = if caps.is_empty() { tr("No keys").to_owned() } else { caps.join("+") };
        let (r, h) = hit(ui, ("shortcut", action.label()), b, &format!("{name}, {keys}"));
        let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP);
        ui.painter().fill(b, 11., Color::white(0.044 + 0.05 * h));
        ui.painter().stroke(b, 11., 1.5, accent_color().fade(t));
        if on {
            let m = ui.ctx.input.modifiers;
            caps = held(control(m), m.command, m.alt, m.shift).collect()
        }
        let words = if on && caps.is_empty() { Some((tr("Press the new keys"), accent_color())) } else { caps.is_empty().then_some((tr("No keys"), MUTED)) };
        let mut x = b.width() - 9.;
        if let Some((words, color)) = words {
            x -= ui.ctx.measure(words, 13., Weight::Medium).x + 4.;
            text(ui, sub(b, x, 0., b.width() - x, LINE), words, 13., Weight::Medium, color)
        }
        for cap in caps.iter().rev() {
            let size = (ui.ctx.measure(cap, 12.5, Weight::Semibold).x + 14.).max(26.);
            x -= size;
            let key = sub(b, x, 8., size, 24.);
            ui.painter().fill(key, 6., Color::white(0.1));
            ui.painter().stroke(key, 6., 1., Color::white(0.12));
            center(ui, key, cap, 12.5, Weight::Semibold, WHITE);
            x -= 4.
        }
        text(ui, sub(b, 13., 0., x - 19., LINE), name, 14., Weight::Medium, WHITE);
        if r.clicked() && !there {
            self.v.recording = Some(action)
        } else if r.clicked() && !self.hotkeys.as_ref().is_some_and(Hotkeys::configure) {
            ui.ctx.toast(Some(Icon::Info), tr("Change these keys in the settings of your desktop"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Modifiers = Modifiers { shift: false, ctrl: false, alt: false, command: false, system: false };
    const CTRL: Modifiers = Modifiers { ctrl: !cfg!(target_os = "macos"), command: true, ..NONE };
    fn input(keys: &[(Key, Modifiers)]) -> Input {
        let mut input = Input::new();
        input.keys = keys.to_vec();
        input
    }

    #[test]
    fn usual_keys_are_all_there_and_none_is_used_twice() {
        for (n, a) in Action::all(false).chain(Action::all(true)).enumerate() {
            assert_eq!(a as usize, n);
            let Some(s) = a.usual() else {
                assert!(a.global() && ACTIONS[n].2.is_empty(), "{a:?}");
                continue;
            };
            assert_eq!(s.text(), ACTIONS[n].2);
            assert_eq!(Shortcuts::default().owner(s, a.global()), Some(a), "{a:?}");
        }
    }
    #[test]
    fn keys_for_other_windows_have_one_action_too() {
        let mut keys = Shortcuts::default();
        assert_eq!(keys.global().len(), 5);
        let s = Shortcut::parse("F11").unwrap();
        assert_eq!(keys.give(Action::GlobalMute, s), Some(Action::FullScreen), "they would not reach the window any more");
        assert_eq!((keys.action(s), keys.owner(s, true)), (None, Some(Action::GlobalMute)));
        assert_eq!(keys.give(Action::FullScreen, s), Some(Action::GlobalMute));
        assert_eq!((keys.action(s), keys.owner(s, true)), (Some(Action::FullScreen), None));
        keys.reset(true);
        let s = Shortcut::parse("Ctrl+Right").unwrap();
        assert_eq!(keys.give(Action::GlobalMute, s), Some(Action::Next));
        assert_eq!(keys.give(Action::GlobalPlay, s), Some(Action::GlobalMute));
        assert!(keys.global().contains(&(Action::GlobalPlay, s)) && keys.global().len() == 5);
        let first = Action::GlobalPlay.usual().unwrap();
        assert!(keys.action(first).is_none());
        assert!(keys.changed(true) && keys.changed(false));
        keys.reset(true);
        assert!(!keys.changed(true) && keys.changed(false));
        keys.reset(false);
        assert_eq!(keys, Shortcuts::default());
        assert_eq!(Action::named("GlobalPlay"), Some(Action::GlobalPlay));
        assert_eq!((Action::named("Play"), Action::named("")), (None, None));
    }
    #[test]
    fn keys_for_other_windows_leave_typing_alone() {
        let shift = Modifiers { shift: true, ..NONE };
        let both = Modifiers { shift: true, ..CTRL };
        let text = |key, place, m| Shortcut::global(key, place, m).map(Shortcut::text);
        for (key, place) in [(Key::Char('m'), None), (Key::Char('1'), Some('1')), (Key::Space, None), (Key::Left, None)] {
            assert_eq!((text(key, place, NONE), text(key, place, shift)), (None, None), "{key:?}");
        }
        assert_eq!(text(Key::F(9), None, NONE).as_deref(), Some("F9"));
        assert_eq!(text(Key::Char('!'), Some('1'), both).as_deref(), Some("Ctrl+Shift+1"));
        assert_eq!(text(Key::Char('+'), Some('='), both).as_deref(), Some("Ctrl+Shift+="));
        assert_eq!(text(Key::Char('\u{439}'), Some(';'), CTRL).as_deref(), Some("Ctrl+;"));
        assert_eq!(text(Key::Char('5'), None, CTRL), None, "the number pad has other keys");
        for keys in ["Ctrl+Shift+1", "Ctrl+Shift+=", "Ctrl+Alt+\\", "Control+Alt+Shift+P", "Ctrl++"] {
            assert_eq!(Shortcut::parse(keys).map(Shortcut::text).as_deref(), Some(keys));
        }
    }
    #[test]
    fn the_same_key_counts_however_it_is_typed() {
        let keys = Shortcuts::default();
        let pressed = |key, m| keys.take(&mut input(&[(key, m)]), false, |_| true);
        let shift = Modifiers { shift: true, ..CTRL };
        for (key, m) in [('+', CTRL), ('+', shift), ('=', CTRL)] {
            assert_eq!(pressed(Key::Char(key), m), Some(Action::Larger));
        }
        assert_eq!(pressed(Key::Char('f'), CTRL), Some(Action::Find));
        assert_eq!(pressed(Key::Char('k'), CTRL), Some(Action::Search));
        assert_eq!(pressed(Key::Char('m'), NONE), Some(Action::Mute));
        assert_eq!(pressed(Key::Char('m'), shift), Some(Action::MiniPlayer));
        assert_eq!(pressed(Key::Char('m'), CTRL), None);
        assert_eq!(pressed(Key::Char('m'), Modifiers { system: true, ..NONE }), None, "it is for the system");
    }
    #[test]
    fn keys_belong_to_one_action_and_survive_a_restart() {
        let mut keys = Shortcuts::default();
        let p = Shortcut::new(Key::Char('P'), NONE);
        assert_eq!(keys.give(Action::Play, p), None);
        assert_eq!(keys.give(Action::Next, Shortcut::new(Key::Char('m'), NONE)), Some(Action::Mute));
        let saved = serde_json::to_string(&keys).unwrap();
        assert_eq!(saved, r#"{"Mute":"","Next":"M","Play":"P"}"#);
        let keys: Shortcuts = serde_json::from_str(&saved).unwrap();
        let mut i = input(&[(Key::Space, NONE), (Key::Char('m'), NONE), (Key::Char('p'), NONE)]);
        assert_eq!([(); 3].map(|()| keys.take(&mut i, false, |_| true)), [Some(Action::Next), Some(Action::Play), None]);
        assert_eq!(i.keys, [(Key::Space, NONE)], "what is no shortcut stays for others");
        assert_eq!(keys.label(Action::Mute), "");
        // Something unreadable, or from a later version.
        let odd: Shortcuts = serde_json::from_str(r#"{"Play":"Hyper+?!","Dance":"D"}"#).unwrap();
        assert_eq!(odd.action(Shortcut::new(Key::Space, NONE)), Some(Action::Play));
    }
    #[test]
    fn usual_keys_are_not_kept_as_changes() {
        let mut keys = Shortcuts::default();
        keys.give(Action::Mute, Shortcut::new(Key::F(4), CTRL));
        assert_eq!(keys.label(Action::Mute), if cfg!(target_os = "macos") { "Cmd+F4" } else { "Ctrl+F4" });
        keys.give(Action::Mute, Shortcut::new(Key::Char('m'), NONE));
        assert_eq!(keys, Shortcuts::default());
    }
    #[test]
    fn letters_stay_text_in_a_text_field() {
        let mut keys = Shortcuts::default();
        keys.give(Action::Search, Shortcut::new(Key::Char('s'), NONE));
        keys.give(Action::FullScreen, Shortcut::new(Key::Char('v'), CTRL));
        let mut i = input(&[(Key::Char('s'), NONE), (Key::Char('v'), CTRL), (Key::Char('m'), NONE)]);
        assert_eq!(keys.take(&mut i, true, |_| true), None);
        assert_eq!(i.keys.len(), 3);
        assert_eq!(keys.take(&mut i, false, |_| true), Some(Action::Search));
    }
    #[test]
    fn a_held_key_switches_once() {
        let keys = Shortcuts::default();
        let mut i = input(&[(Key::Space, NONE), (Key::Up, CTRL)]);
        i.repeat = true;
        assert_eq!(keys.take(&mut i, false, |_| true), Some(Action::Louder));
        assert!(i.keys.is_empty());
    }
}
