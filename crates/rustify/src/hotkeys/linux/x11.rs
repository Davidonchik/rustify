//! `XGrabKey` on the root window.
use super::*;
use std::sync::Arc;
use std::thread::JoinHandle;
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::{xproto::*, Event};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

pub struct Listener {
    conn: Arc<RustConnection>,
    window: Window,
    join: Option<JoinHandle<()>>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        let bye = ClientMessageEvent::new(32, self.window, AtomEnum::WM_NAME, [0u32; 5]);
        let told = self.conn.send_event(false, self.window, EventMask::NO_EVENT, bye).is_ok() && self.conn.flush().is_ok();
        // Waits, so that the keys are free when they are asked for again.
        if let (true, Some(join)) = (told, self.join.take()) {
            let _ = join.join();
        }
    }
}

/// Modifiers a shortcut can have. Caps Lock and Num Lock count as modifiers for X11 too, but not here.
const SHIFT: u16 = 1;
const CAPS_LOCK: u16 = 1 << 1;
const CONTROL: u16 = 1 << 2;
const ALT: u16 = 1 << 3;
const NUM_LOCK: u16 = 1 << 4;

pub fn start(keys: Keys, report: Report) -> Option<Listener> {
    let (conn, screen) = RustConnection::connect(None).ok()?;
    let conn = Arc::new(conn);
    let root = conn.setup().roots.get(screen)?.root;
    // Nobody sees it. A message to it ends the wait for the next key.
    let window = conn.generate_id().ok()?;
    conn.create_window(COPY_DEPTH_FROM_PARENT, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, COPY_FROM_PARENT, &Default::default()).ok()?.check().ok()?;
    let x = conn.clone();
    let join = std::thread::Builder::new()
        .name("hotkeys".into())
        .spawn(move || {
            let mut grabbed = grab(&x, root, &keys, &report);
            let mut up = (0, 0);
            loop {
                match x.wait_for_event() {
                    Ok(Event::KeyPress(e)) => {
                        // A held key goes up and down again at the same moment.
                        let again = up == (e.detail, e.time);
                        let held = u16::from(e.state) & (CONTROL | ALT | SHIFT);
                        let action = grabbed.iter().find(|g| (g.0, g.1) == (e.detail, held)).map(|g| g.2);
                        if let Some(action) = action.filter(|a| !again || a.repeats()) {
                            report.press(action)
                        }
                    }
                    Ok(Event::KeyRelease(e)) => up = (e.detail, e.time),
                    // Another layout, where the keys may be in other places.
                    Ok(Event::MappingNotify(e)) if e.request != Mapping::POINTER => {
                        let _ = x.ungrab_key(Grab::ANY, root, ModMask::ANY);
                        grabbed = grab(&x, root, &keys, &report)
                    }
                    Ok(Event::ClientMessage(_)) | Err(_) => break,
                    _ => {}
                }
            }
            let _ = x.ungrab_key(Grab::ANY, root, ModMask::ANY);
            let _ = x.sync();
        })
        .ok()?;
    Some(Listener { conn, window, join: Some(join) })
}

/// Takes the keys and says which ones. The others are somebody else's.
fn grab(conn: &RustConnection, root: Window, keys: &Keys, report: &Report) -> Vec<(Keycode, u16, Action)> {
    let codes = codes(conn);
    let (mut grabbed, mut taken) = (Vec::new(), Vec::new());
    for (action, s) in keys {
        let mods = [(s.command, CONTROL), (s.alt, ALT), (s.shift, SHIFT)].into_iter().filter(|h| h.0).map(|h| h.1).sum::<u16>();
        let all = [0, CAPS_LOCK, NUM_LOCK, CAPS_LOCK | NUM_LOCK].map(|locks| ModMask::from(mods | locks));
        let try_all = |code| -> Result<(), ReplyError> {
            for held in all {
                conn.grab_key(false, root, held, code, GrabMode::ASYNC, GrabMode::ASYNC)?.check()?
            }
            Ok(())
        };
        match codes(s.key) {
            Some(code) if try_all(code).is_ok() => grabbed.push((code, mods, *action)),
            code => {
                // Those that were free do nothing here, and others may want them.
                for (code, held) in code.into_iter().flat_map(|code| all.map(|held| (code, held))) {
                    let _ = conn.ungrab_key(code, root, held);
                }
                taken.push(*action)
            }
        }
    }
    // What was let go is free before anybody hears of it.
    let _ = conn.sync();
    report.status(Status::Ready { taken });
    grabbed
}

/// Finds the key on the keyboard, in the layouts that are in use now.
fn codes(conn: &RustConnection) -> impl Fn(Key) -> Option<Keycode> {
    let (min, max) = (conn.setup().min_keycode, conn.setup().max_keycode);
    let map = conn.get_keyboard_mapping(min, max - min + 1).ok().and_then(|c| c.reply().ok());
    let (columns, syms) = map.map_or((1, Vec::new()), |m| (usize::from(m.keysyms_per_keycode).max(1), m.keysyms));
    move |key| {
        // The kernel's number of the key and 8, on every X server for Linux.
        let at = |c| place(c).map(|p| p.0 + 8);
        if let Key::Char(c) = key {
            if !c.is_ascii_alphabetic() {
                return at(c);
            }
        }
        let sym = keysym(key)?.1;
        let find = |column| syms.chunks_exact(columns).position(|s| s.get(column) == Some(&sym)).map(|n| min + n as u8);
        (0..columns).find_map(find).or_else(|| if let Key::Char(c) = key { at(c) } else { None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use x11rb::protocol::xtest::ConnectionExt as _;

    /// `xvfb-run cargo test -p rustify -- --ignored x11`
    #[test]
    #[ignore = "needs an X server"]
    fn pressed_keys_arrive() {
        let keys = || -> Keys { [(Action::GlobalPlay, "Ctrl+Alt+Shift+Space"), (Action::GlobalLouder, "Ctrl+Alt+P"), (Action::GlobalMute, "Alt+;"), (Action::GlobalNext, "F9")].map(|(a, s)| (a, Shortcut::parse(s).unwrap())).to_vec() };
        let run = |keys: Keys| {
            let (tx, pressed) = channel();
            let report = Report { pressed: tx, status: Default::default(), waker: None };
            let (status, listener) = (report.status.clone(), start(keys, report).expect("an X server"));
            let hotkeys = Hotkeys { pressed, status, listener: Some(super::super::Listener::Grabs(listener)) };
            let end = Instant::now() + Duration::from_secs(5);
            while hotkeys.status() == Status::Waiting && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(5))
            }
            hotkeys
        };
        let (conn, _) = RustConnection::connect(None).unwrap();
        let find = codes(&conn);
        let event = |kind, code: u8| conn.xtest_fake_input(kind, code, 0, x11rb::NONE, 0, 0, 0).unwrap().check().unwrap();
        let [ctrl, alt, shift, caps] = [37, 64, 50, 66];
        let press = |held: &[u8], key| {
            let all: Vec<u8> = held.iter().copied().chain(find(key)).collect();
            all.iter().for_each(|&c| event(KEY_PRESS_EVENT, c));
            all.iter().rev().for_each(|&c| event(KEY_RELEASE_EVENT, c));
        };
        let wait = |h: &Hotkeys| {
            let end = Instant::now() + Duration::from_secs(2);
            loop {
                match h.next() {
                    None if Instant::now() < end => std::thread::sleep(Duration::from_millis(5)),
                    found => return found,
                }
            }
        };
        // The first press gives the server the layout of this keyboard, which takes a moment.
        press(&[], Key::Home);
        std::thread::sleep(Duration::from_millis(300));
        for round in 0..2 {
            let first = run(keys());
            assert_eq!(first.status(), Status::Ready { taken: vec![] }, "round {round}");
            press(&[ctrl, alt, shift], Key::Space);
            assert_eq!(wait(&first), Some(Action::GlobalPlay));
            press(&[ctrl, alt], Key::Char('p'));
            assert_eq!(wait(&first), Some(Action::GlobalLouder));
            press(&[alt], Key::Char(';'));
            assert_eq!(wait(&first), Some(Action::GlobalMute));
            press(&[caps], Key::F(9));
            assert_eq!(wait(&first), Some(Action::GlobalNext), "with Caps Lock on");
            press(&[caps], Key::Home);
            // More or fewer modifiers are another shortcut.
            press(&[ctrl, alt], Key::Space);
            press(&[ctrl], Key::F(9));
            press(&[ctrl, alt], Key::Char('p'));
            assert_eq!(wait(&first), Some(Action::GlobalLouder));
            let second = run(keys());
            assert_eq!(second.status(), Status::Ready { taken: keys().iter().map(|k| k.0).collect() });
        }
        // Somebody else has one of the keys, but only with Num Lock on.
        let root = conn.setup().roots[0].root;
        let f9 = find(Key::F(9)).unwrap();
        let take = |held: u16| conn.grab_key(false, root, held.into(), f9, GrabMode::ASYNC, GrabMode::ASYNC).unwrap().check();
        take(NUM_LOCK).unwrap();
        let h = run(keys());
        assert_eq!(h.status(), Status::Ready { taken: vec![Action::GlobalNext] });
        take(0).expect("what does nothing is free again");
        conn.ungrab_key(f9, root, ModMask::ANY).unwrap().check().unwrap();
        drop(h);
        // A held key: only the volume goes on.
        let h = run(keys());
        for (held, key, more) in [(vec![ctrl, alt], Key::Char('p'), true), (vec![], Key::F(9), false)] {
            let code = find(key).unwrap();
            held.iter().for_each(|&c| event(KEY_PRESS_EVENT, c));
            event(KEY_PRESS_EVENT, code);
            std::thread::sleep(Duration::from_millis(1200));
            event(KEY_RELEASE_EVENT, code);
            held.iter().for_each(|&c| event(KEY_RELEASE_EVENT, c));
            std::thread::sleep(Duration::from_millis(100));
            let n = std::iter::from_fn(|| h.next()).count();
            assert!(if more { n > 3 } else { n == 1 }, "{key:?} came {n} times");
        }
    }
}
