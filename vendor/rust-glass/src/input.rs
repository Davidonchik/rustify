//! Keyboard, pointer and text input.
//!
//! The window host turns platform events into [`Event`]s. The state of the
//! current frame is in [`Context::input`](crate::Context::input).

use std::collections::VecDeque;

use crate::accessibility::Action;
use crate::context::Id;
use crate::geometry::{Vec2, vec2};

/// A key that widgets react to. Letters arrive lowercase in [`Key::Char`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Key {
    Enter,
    Escape,
    Tab,
    Space,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    /// A function key, by its number.
    F(u8),
    /// A character key, lowercase.
    Char(char),
}

/// Modifier keys held during a key press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Shift.
    pub shift: bool,
    /// Control.
    pub ctrl: bool,
    /// Alt, or Option on macOS.
    pub alt: bool,
    /// The key for shortcuts: Command on macOS, Control elsewhere.
    pub command: bool,
    /// The key of the system: Windows or Super. Never on macOS, where it is
    /// Command.
    pub system: bool,
}

/// Something that happened since the last frame. Positions are in points.
#[derive(Clone, Debug)]
pub enum Event {
    /// The pointer moved to this position.
    PointerMoved(Vec2),
    /// The pointer left the window.
    PointerLeft,
    /// A finger touched the screen. It comes right before the [`Event::PointerDown`] of the touch,
    /// so a press by touch can be told from one by the mouse.
    TouchDown,
    /// The primary button or a touch went down.
    PointerDown,
    /// The primary button or a touch went up.
    PointerUp,
    /// The system took the press away, so it is no click.
    PointerCanceled,
    /// The secondary button went down.
    SecondaryDown,
    /// The mouse back (X1) button was pressed.
    Back,
    /// The mouse forward (X2) button was pressed.
    Forward,
    /// The wheel or touchpad scrolled by this many points.
    Scroll(Vec2),
    /// A key was pressed.
    Key(Key),
    /// The same key again, because it is held.
    Repeat(Key),
    /// The digit or symbol that a US keyboard has where the key of the next
    /// [`Event::Key`] is.
    Place(char),
    /// Text was typed.
    Text(String),
    /// The modifier keys changed.
    Modifiers(Modifiers),
    /// The window gained (`true`) or lost focus.
    Focus(bool),
    /// Text was pasted from the clipboard.
    Paste(String),
    /// Text an input method is composing and has not committed yet. The
    /// range is the cursor or selection inside it, in bytes. An empty string
    /// ends the composition.
    Preedit(String, Option<(usize, usize)>),
    /// A request from assistive technology, such as a screen reader.
    Access(Id, Action),
}

/// Text an input method is composing, shown at the caret of the focused
/// field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preedit {
    /// The text so far.
    pub text: String,
    /// The cursor or selection inside the text, in bytes.
    pub cursor: Option<(usize, usize)>,
}

/// A key or a piece of text. See [`Input::typing`].
#[derive(Clone, Debug)]
pub(crate) enum Typed {
    Key(Key, Modifiers),
    /// The flag is set for text from the clipboard.
    Text(String, bool),
}

/// Input state of the current frame.
#[derive(Clone, Debug, Default)]
pub struct Input {
    /// Pointer position, or `None` outside the window.
    pub pointer: Option<Vec2>,
    /// How far the pointer moved since the last frame.
    pub delta: Vec2,
    /// The primary button is down.
    pub down: bool,
    /// The primary button went down this frame.
    pub pressed: bool,
    /// The primary button went up this frame.
    pub released: bool,
    /// The press ended this frame without a click: the window lost focus, or the system took over
    /// the touch. `released` is set as well.
    pub canceled: bool,
    /// The secondary button went down this frame. A touch held still for
    /// [`LONG_PRESS_SECS`] counts too: that is the long press of a phone.
    pub secondary_clicked: bool,
    /// The mouse back button was pressed this frame.
    pub back: bool,
    /// The mouse forward button was pressed this frame.
    pub forward: bool,
    /// This frame's press is the second of a double click.
    pub double_clicked: bool,
    /// Where the last press started.
    pub press_origin: Vec2,
    /// Wheel movement this frame. Shift turns vertical movement sideways.
    pub scroll: Vec2,
    /// Keys pressed this frame. Widgets remove the ones they handle with
    /// [`Input::take_key`].
    pub keys: Vec<(Key, Modifiers)>,
    /// Keys of this frame come from one that is held.
    pub repeat: bool,
    /// The digit or symbol that a US keyboard has where the first key of this
    /// frame is, whatever the layout and the modifiers make of it.
    pub place: Option<char>,
    /// Text typed or pasted this frame.
    pub text: String,
    /// Modifier keys held now.
    pub modifiers: Modifiers,
    /// The window has keyboard focus.
    pub focused: bool,
    /// Text an input method is composing. Persists across frames.
    pub preedit: Option<Preedit>,
    last_press: f64,
    /// The press that is starting is by a finger.
    touch_press: bool,
    /// A finger press that can still become a long press.
    long_press_armed: bool,
    /// The press became a long press, so its release is no click.
    long_pressed: bool,
    /// When the press began, by the frame time.
    press_began: f64,
    /// Keys and text of this frame in the order they came.
    typed: Vec<Typed>,
    /// Events for the next frames, see [`Input::waits`].
    waiting: VecDeque<Event>,
}

/// How long a finger has to stay still for a long press.
pub const LONG_PRESS_SECS: f64 = 0.5;
/// How far a finger may move (in points) and still be holding still.
const LONG_PRESS_SLOP: f32 = 10.0;

impl Input {
    /// Creates the state of a focused window without input.
    pub fn new() -> Self {
        Self { focused: true, last_press: -10.0, ..Default::default() }
    }

    /// Starts a frame: clears what lasted one frame and applies `events`.
    pub(crate) fn begin(&mut self, events: &[Event], time: f64) {
        self.delta = Vec2::ZERO;
        self.pressed = false;
        self.released = false;
        self.canceled = false;
        self.secondary_clicked = false;
        self.back = false;
        self.forward = false;
        self.double_clicked = false;
        self.scroll = Vec2::ZERO;
        self.keys.clear();
        self.repeat = false;
        self.place = None;
        self.text.clear();
        self.typed.clear();
        let mut events: VecDeque<Event> = self.waiting.drain(..).chain(events.iter().cloned()).collect();
        while let Some(e) = events.pop_front() {
            if self.waits(&e) {
                events.push_front(e);
                break;
            }
            match e {
                Event::PointerMoved(p) => {
                    if let Some(old) = self.pointer {
                        self.delta += p - old;
                    }
                    self.pointer = Some(p);
                    if self.long_press_armed && (p - self.press_origin).length() > LONG_PRESS_SLOP {
                        self.long_press_armed = false;
                    }
                }
                Event::PointerLeft => {
                    if !self.down {
                        self.pointer = None;
                    }
                }
                Event::PointerDown => {
                    self.pressed = true;
                    self.down = true;
                    let p = self.pointer.unwrap_or(vec2(-1.0, -1.0));
                    self.double_clicked =
                        time - self.last_press < 0.35 && (p - self.press_origin).length() < 5.0;
                    self.last_press = if self.double_clicked { -10.0 } else { time };
                    self.press_origin = p;
                    self.long_press_armed = self.touch_press;
                    self.long_pressed = false;
                    self.press_began = time;
                }
                Event::TouchDown => self.touch_press = true,
                Event::PointerUp => {
                    self.released = true;
                    self.down = false;
                    // The release of a long press is not a click on what is under the finger.
                    self.canceled |= self.long_pressed;
                    self.long_press_armed = false;
                    self.touch_press = false;
                }
                Event::PointerCanceled => self.cancel(),
                Event::SecondaryDown => self.secondary_clicked = true,
                Event::Back => self.back = true,
                Event::Forward => self.forward = true,
                Event::Scroll(d) => self.scroll += d,
                Event::Place(c) if self.keys.is_empty() => self.place = Some(c),
                Event::Place(_) => {}
                Event::Key(k) => self.push_key(k, self.modifiers),
                Event::Repeat(k) => {
                    self.repeat = true;
                    self.push_key(k, self.modifiers)
                }
                Event::Text(t) => self.push_text(t, false),
                Event::Paste(t) => self.push_text(t, true),
                Event::Preedit(text, cursor) => {
                    self.preedit = (!text.is_empty()).then_some(Preedit { text, cursor });
                }
                Event::Access(..) => {}
                Event::Modifiers(m) => self.modifiers = m,
                Event::Focus(f) => {
                    self.focused = f;
                    if !f {
                        self.cancel();
                    }
                }
            }
        }
        self.waiting = events;
        if self.long_press_armed && self.down && time - self.press_began >= LONG_PRESS_SECS {
            self.long_press_armed = false;
            self.long_pressed = true;
            self.secondary_clicked = true;
        }
        // Shift turns a mouse wheel sideways.
        if self.modifiers.shift && self.scroll.x == 0.0 {
            self.scroll = vec2(self.scroll.y, 0.0);
        }
    }

    /// Whether `e` and all that follows is for the next frame. A frame has one pointer position, one
    /// press and one focused field, so what would change them comes after what was done with them.
    fn waits(&self, e: &Event) -> bool {
        let clicked = self.pressed || self.secondary_clicked || self.released && !self.canceled;
        match e {
            Event::PointerMoved(_) | Event::PointerLeft => clicked,
            Event::PointerDown => clicked || self.released || !self.typed.is_empty(),
            Event::PointerUp | Event::PointerCanceled | Event::Focus(false) => self.pressed,
            Event::Key(Key::Tab) | Event::Repeat(Key::Tab) => self.typed.iter().any(|t| !matches!(t, Typed::Key(Key::Tab, _))),
            // Keys belong to an input method while it composes.
            Event::Preedit(t, _) => !t.is_empty() && !self.keys.is_empty(),
            _ => false,
        }
    }

    pub(crate) fn push_key(&mut self, key: Key, modifiers: Modifiers) {
        self.keys.push((key, modifiers));
        self.typed.push(Typed::Key(key, modifiers));
    }

    pub(crate) fn push_text(&mut self, text: String, pasted: bool) {
        self.text.push_str(&text);
        self.typed.push(Typed::Text(text, pasted));
    }

    /// Keys and text of this frame in the order they came, without the keys that were taken.
    pub(crate) fn typing(&self) -> Vec<Typed> {
        let mut keys = self.keys.clone();
        let mut typed = self.typed.clone();
        typed.retain(|t| match t {
            Typed::Key(k, m) => match keys.iter().position(|x| *x == (*k, *m)) {
                Some(i) => {
                    keys.remove(i);
                    true
                }
                None => false,
            },
            Typed::Text(..) => true,
        });
        typed
    }

    /// Ends a press that is still held. One that was let go already stays a click.
    fn cancel(&mut self) {
        self.long_press_armed = false;
        self.touch_press = false;
        if self.down {
            self.down = false;
            self.released = true;
            self.canceled = true;
        }
    }

    /// The end of the press waits for the next frame.
    pub(crate) fn pending(&self) -> bool {
        self.waiting.iter().any(|e| matches!(e, Event::PointerUp | Event::PointerCanceled | Event::Focus(false)))
    }

    /// Another frame is needed to deliver everything.
    pub(crate) fn unfinished(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Returns `true` if `key` was pressed this frame and no widget took it.
    pub fn key(&self, key: Key) -> bool {
        self.keys.iter().any(|x| x.0 == key)
    }

    /// Returns `true` if `key` was pressed this frame, and removes it so
    /// widgets drawn later do not see it.
    pub fn take_key(&mut self, key: Key) -> bool {
        let n = self.keys.len();
        self.keys.retain(|x| x.0 != key);
        n != self.keys.len()
    }

    /// Returns `true` if the mouse back button was pressed this frame.
    pub fn take_back(&mut self) -> bool {
        std::mem::take(&mut self.back)
    }

    /// Returns `true` if the mouse forward button was pressed this frame.
    pub fn take_forward(&mut self) -> bool {
        std::mem::take(&mut self.forward)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch_down_at(x: f32, y: f32) -> Vec<Event> {
        vec![Event::TouchDown, Event::PointerMoved(vec2(x, y)), Event::PointerDown]
    }

    #[test]
    fn a_finger_held_still_is_a_long_press() {
        let mut i = Input::new();
        i.begin(&touch_down_at(50.0, 50.0), 1.0);
        assert!(!i.secondary_clicked, "not yet");
        i.begin(&[], 1.0 + LONG_PRESS_SECS);
        assert!(i.secondary_clicked, "after the hold time");
    }

    #[test]
    fn the_release_of_a_long_press_is_no_click() {
        let mut i = Input::new();
        i.begin(&touch_down_at(50.0, 50.0), 1.0);
        i.begin(&[], 2.0);
        i.begin(&[Event::PointerUp], 2.1);
        assert!(i.released && i.canceled, "released, but not clicked");
    }

    #[test]
    fn a_quick_tap_is_a_click_not_a_long_press() {
        let mut i = Input::new();
        i.begin(&[Event::TouchDown, Event::PointerMoved(vec2(50.0, 50.0)), Event::PointerDown, Event::PointerUp], 1.0);
        assert!(i.pressed && i.down, "the release waits for the next frame, as for a mouse click");
        assert!(!i.secondary_clicked);
        i.begin(&[], 1.1);
        assert!(i.released && !i.canceled, "a click");
        assert!(!i.secondary_clicked);
    }

    #[test]
    fn moving_the_finger_cancels_the_long_press() {
        let mut i = Input::new();
        i.begin(&touch_down_at(50.0, 50.0), 1.0);
        i.begin(&[Event::PointerMoved(vec2(80.0, 50.0))], 1.2);
        i.begin(&[], 2.0);
        assert!(!i.secondary_clicked, "the finger went away from where it pressed");
    }

    #[test]
    fn a_mouse_press_held_is_not_a_long_press() {
        let mut i = Input::new();
        i.begin(&[Event::PointerMoved(vec2(50.0, 50.0)), Event::PointerDown], 1.0);
        i.begin(&[], 3.0);
        assert!(!i.secondary_clicked);
        assert!(i.down);
    }

    #[test]
    fn a_mouse_press_after_a_touch_is_not_a_long_press() {
        let mut i = Input::new();
        i.begin(&touch_down_at(50.0, 50.0), 1.0);
        i.begin(&[Event::PointerUp], 1.1);
        i.begin(&[Event::PointerMoved(vec2(50.0, 50.0)), Event::PointerDown], 5.0);
        i.begin(&[], 6.0);
        assert!(!i.secondary_clicked);
    }

    #[test]
    fn click_within_one_frame_is_not_lost() {
        let mut i = Input::new();
        i.begin(&[Event::PointerMoved(vec2(1.0, 1.0)), Event::PointerDown, Event::PointerUp], 0.0);
        assert!(i.pressed && i.down && !i.released && i.pending());
        i.begin(&[], 0.016);
        assert!(!i.pressed && !i.down && i.released);
    }

    #[test]
    fn a_touch_keeps_its_place_until_the_click() {
        let at = vec2(1.0, 1.0);
        // Up in a later frame, and in the frame of the press.
        for same in [false, true] {
            let mut i = Input::new();
            let (down, up) = ([Event::PointerMoved(at), Event::PointerDown], [Event::PointerUp, Event::PointerLeft]);
            if same {
                i.begin(&[down, up].concat(), 0.0);
                i.begin(&[], 0.016);
            } else {
                i.begin(&down, 0.0);
                i.begin(&up, 0.1);
            }
            assert!(i.released && !i.canceled && i.pointer == Some(at) && i.unfinished(), "same frame: {same}");
            i.begin(&[], 0.2);
            assert!(!i.released && i.pointer.is_none() && !i.unfinished());
        }
    }

    #[test]
    fn a_press_that_loses_the_window_is_canceled() {
        for end in [Event::Focus(false), Event::PointerCanceled] {
            let mut i = Input::new();
            i.begin(&[Event::PointerMoved(vec2(1.0, 1.0)), Event::PointerDown], 0.0);
            i.begin(&[end], 0.1);
            assert!(i.released && i.canceled && !i.down);
            i.begin(&[], 0.2);
            assert!(!i.released && !i.canceled);
        }
        // Let go before: a click.
        let mut i = Input::new();
        i.begin(&[Event::PointerDown, Event::PointerUp, Event::Focus(false)], 0.0);
        i.begin(&[], 0.1);
        assert!(i.released && !i.canceled);
    }

    #[test]
    fn a_press_stays_where_it_was() {
        let (a, b) = (vec2(1.0, 1.0), vec2(50.0, 1.0));
        let mut i = Input::new();
        i.begin(&[Event::PointerMoved(a), Event::PointerDown, Event::PointerMoved(b), Event::PointerUp, Event::PointerMoved(a)], 0.0);
        assert!(i.pressed && i.pointer == Some(a) && i.pending());
        i.begin(&[], 0.1);
        assert!(i.released && i.pointer == Some(b) && i.delta == b - a);
        i.begin(&[], 0.2);
        assert!(!i.released && i.pointer == Some(a) && !i.unfinished());
    }

    #[test]
    fn two_clicks_in_one_frame_are_two() {
        let click = [Event::PointerDown, Event::PointerUp];
        let mut i = Input::new();
        i.begin(&[&[Event::PointerMoved(vec2(1.0, 1.0))][..], &click, &click].concat(), 0.0);
        let (mut presses, mut releases, mut doubles) = (0, 0, 0);
        for n in 1..9 {
            presses += i.pressed as u8;
            releases += i.released as u8;
            doubles += i.double_clicked as u8;
            i.begin(&[], n as f64 * 0.016);
        }
        assert_eq!((presses, releases, doubles), (2, 2, 1));
        assert!(!i.down && !i.unfinished());
    }

    #[test]
    fn taken_keys_leave_the_order_alone() {
        let mut i = Input::new();
        i.begin(&[Event::Key(Key::Left), Event::Text("a".into()), Event::Key(Key::Escape), Event::Text("b".into())], 0.0);
        i.take_key(Key::Escape);
        let told: Vec<_> = i.typing().iter().map(|t| match t {
            Typed::Key(k, _) => format!("{k:?}"),
            Typed::Text(t, _) => t.clone(),
        }).collect();
        assert_eq!(told, ["Left", "a", "b"]);
    }

    #[test]
    fn double_click() {
        let mut i = Input::new();
        for (t, want) in [(0.0, false), (0.2, true), (0.3, false)] {
            i.begin(&[Event::PointerMoved(vec2(1.0, 1.0)), Event::PointerDown], t);
            assert_eq!(i.double_clicked, want);
            i.begin(&[Event::PointerUp], t + 0.05);
        }
    }
}
