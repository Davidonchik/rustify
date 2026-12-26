//! Shortcuts that work while another window has the focus. Every system has its own way to ask for them.
use crate::shortcuts::{Action, Shortcut};
use rust_glass::{context::Waker, input::Key};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as imp;
#[cfg(target_os = "macos")]
use macos as imp;
#[cfg(windows)]
use windows as imp;

// Android and other targets: no global shortcuts, the listener never starts.
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod none {
    use super::{Keys, Report};

    pub struct Listener;

    impl Listener {
        pub fn configure(&self) -> bool {
            false
        }
    }

    pub fn start(_keys: Keys, _report: Report) -> Option<Listener> {
        None
    }

    pub fn kept_by_desktop() -> bool {
        false
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
use none as imp;

/// Actions with the keys they shall have.
pub type Keys = Vec<(Action, Shortcut)>;

/// What became of the keys.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub enum Status {
    /// The desktop has not answered yet, or asks the listener.
    #[default]
    Waiting,
    /// They work, except for those another program has.
    Ready { taken: Vec<Action> },
    /// They work, and the desktop decides which keys they are. It calls them this.
    Desktop(Vec<(Action, String)>),
    /// The listener or the desktop said no.
    Refused,
    /// This desktop has no way to ask.
    Missing,
}

pub struct Hotkeys {
    pressed: Receiver<Action>,
    status: Arc<Mutex<Status>>,
    listener: Option<imp::Listener>,
}

impl Hotkeys {
    /// Takes the keys until it is dropped.
    pub fn start(keys: Keys, waker: Option<Waker>) -> Self {
        let (tx, pressed) = channel();
        let status = Arc::new(Mutex::new(Status::default()));
        let report = Report { pressed: tx, status: status.clone(), waker };
        let listener = imp::start(keys, report.clone());
        if listener.is_none() {
            report.status(Status::Missing)
        }
        Self { pressed, status, listener }
    }

    /// What a system would say, without asking one.
    #[cfg(all(test, feature = "lab"))]
    pub fn fake(status: Status) -> Self {
        Self { pressed: channel().1, status: Arc::new(Mutex::new(status)), listener: None }
    }

    pub fn next(&self) -> Option<Action> {
        self.pressed.try_recv().ok()
    }

    pub fn status(&self) -> Status {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    /// Opens the window of the desktop where the keys are changed, when it has one.
    pub fn configure(&self) -> bool {
        self.listener.as_ref().is_some_and(imp::Listener::configure)
    }
}

/// Whether the desktop keeps the keys: it asks the listener for them, and they are changed there.
pub fn kept_by_desktop() -> bool {
    imp::kept_by_desktop()
}

/// How a listener tells the window what happens.
#[derive(Clone)]
struct Report {
    pressed: Sender<Action>,
    status: Arc<Mutex<Status>>,
    waker: Option<Waker>,
}

impl Report {
    fn press(&self, action: Action) {
        let _ = self.pressed.send(action);
        self.wake()
    }

    fn status(&self, status: Status) {
        if let Ok(mut s) = self.status.lock() {
            *s = status
        }
        self.wake()
    }

    fn wake(&self) {
        if let Some(waker) = &self.waker {
            waker.wake()
        }
    }
}

/// Character keys of a US keyboard, with the number their place has for Windows and Linux, and the
/// one it has for macOS.
const PLACES: [(char, u8, u8); 47] = [
    ('1', 2, 18),
    ('2', 3, 19),
    ('3', 4, 20),
    ('4', 5, 21),
    ('5', 6, 23),
    ('6', 7, 22),
    ('7', 8, 26),
    ('8', 9, 28),
    ('9', 10, 25),
    ('0', 11, 29),
    ('-', 12, 27),
    ('=', 13, 24),
    ('q', 16, 12),
    ('w', 17, 13),
    ('e', 18, 14),
    ('r', 19, 15),
    ('t', 20, 17),
    ('y', 21, 16),
    ('u', 22, 32),
    ('i', 23, 34),
    ('o', 24, 31),
    ('p', 25, 35),
    ('[', 26, 33),
    (']', 27, 30),
    ('a', 30, 0),
    ('s', 31, 1),
    ('d', 32, 2),
    ('f', 33, 3),
    ('g', 34, 5),
    ('h', 35, 4),
    ('j', 36, 38),
    ('k', 37, 40),
    ('l', 38, 37),
    (';', 39, 41),
    ('\'', 40, 39),
    ('`', 41, 50),
    ('\\', 43, 42),
    ('z', 44, 6),
    ('x', 45, 7),
    ('c', 46, 8),
    ('v', 47, 9),
    ('b', 48, 11),
    ('n', 49, 45),
    ('m', 50, 46),
    (',', 51, 43),
    ('.', 52, 47),
    ('/', 53, 44),
];

/// The numbers of the place a character has.
fn place(c: char) -> Option<(u8, u8)> {
    PLACES.iter().find(|p| p.0 == c).map(|p| (p.1, p.2))
}

/// Every key that a shortcut can have.
#[cfg(test)]
fn all_keys() -> impl Iterator<Item = Key> {
    let named = [Key::Space, Key::Backspace, Key::Delete, Key::Left, Key::Right, Key::Up, Key::Down, Key::Home, Key::End, Key::PageUp, Key::PageDown];
    named.into_iter().chain((1..=20).map(Key::F)).chain(PLACES.iter().map(|p| Key::Char(p.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_is_there_once() {
        for (n, a) in PLACES.iter().enumerate() {
            assert!(PLACES[..n].iter().all(|b| a.0 != b.0 && a.1 != b.1 && a.2 != b.2), "{a:?}");
        }
    }
}
