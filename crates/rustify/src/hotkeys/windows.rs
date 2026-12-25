//! `RegisterHotKey`.
use super::*;
use std::thread::JoinHandle;
use ::windows::Win32::{
    Foundation::{LPARAM, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub struct Listener {
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl Listener {
    pub fn configure(&self) -> bool {
        false
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let told = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        // Waits, so that the keys are free when they are asked for again.
        if let (Ok(()), Some(join)) = (told, self.join.take()) {
            let _ = join.join();
        }
    }
}

pub fn kept_by_desktop() -> bool {
    false
}

/// Hotkeys come as messages to the thread that registered them, so they get one of their own.
pub fn start(keys: Keys, report: Report) -> Option<Listener> {
    let (ready_tx, ready) = channel();
    let join = std::thread::Builder::new()
        .name("hotkeys".into())
        .spawn(move || unsafe {
            let mut msg = MSG::default();
            // Makes the message queue, which has to be there before anyone posts to it.
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            let mut taken = Vec::new();
            for (id, (action, s)) in keys.iter().enumerate() {
                let mut mods = HOT_KEY_MODIFIERS(0);
                for (held, m) in [(s.command, MOD_CONTROL), (s.alt, MOD_ALT), (s.shift, MOD_SHIFT), (!action.repeats(), MOD_NOREPEAT)] {
                    if held {
                        mods |= m
                    }
                }
                if !code(s.key).is_some_and(|key| RegisterHotKey(None, id as i32, mods, key.into()).is_ok()) {
                    taken.push(*action)
                }
            }
            report.status(Status::Ready { taken });
            let _ = ready_tx.send(GetCurrentThreadId());
            // 0 is WM_QUIT and -1 an error.
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                if msg.message == WM_HOTKEY {
                    if let Some((action, _)) = keys.get(msg.wParam.0) {
                        report.press(*action)
                    }
                }
            }
            for id in 0..keys.len() {
                let _ = UnregisterHotKey(None, id as i32);
            }
        })
        .ok()?;
    Some(Listener { thread: ready.recv().ok()?, join: Some(join) })
}

/// The virtual key.
fn code(key: Key) -> Option<u16> {
    Some(match key {
        Key::Space => VK_SPACE.0,
        Key::Backspace => VK_BACK.0,
        Key::Delete => VK_DELETE.0,
        Key::Left => VK_LEFT.0,
        Key::Right => VK_RIGHT.0,
        Key::Up => VK_UP.0,
        Key::Down => VK_DOWN.0,
        Key::Home => VK_HOME.0,
        Key::End => VK_END.0,
        Key::PageUp => VK_PRIOR.0,
        Key::PageDown => VK_NEXT.0,
        Key::F(n @ 1..=24) => VK_F1.0 + n as u16 - 1,
        // These have the same number in every layout.
        Key::Char(c) if c.is_ascii_alphanumeric() => c.to_ascii_uppercase() as u16,
        Key::Char(c) => match unsafe { MapVirtualKeyW(place(c)?.0.into(), MAPVK_VSC_TO_VK) } {
            0 => return None,
            key => key as u16,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn every_key_has_a_code_of_its_own() {
        let codes: Vec<_> = all_keys().map(|k| code(k).unwrap_or_else(|| panic!("{k:?}"))).collect();
        assert!((1..codes.len()).all(|n| !codes[..n].contains(&codes[n])));
    }

    #[test]
    #[ignore = "presses keys on this computer"]
    fn pressed_keys_arrive() {
        let keys = || vec![(Action::GlobalPlay, Shortcut::parse("Ctrl+Alt+Shift+F24").unwrap()), (Action::GlobalMute, Shortcut::parse("Ctrl+Alt+Shift+;").unwrap())];
        let press = |key: u16| {
            let held = [VK_CONTROL, VK_MENU, VK_SHIFT, VIRTUAL_KEY(key)];
            let event = |k: &VIRTUAL_KEY, up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
            let events: Vec<_> = held.iter().map(|k| event(k, false)).chain(held.iter().rev().map(|k| event(k, true))).collect();
            assert_eq!(unsafe { SendInput(&events, size_of::<INPUT>() as i32) }, 8);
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
        for _ in 0..2 {
            let first = Hotkeys::start(keys(), None);
            assert_eq!(first.status(), Status::Ready { taken: vec![] });
            for (key, action) in [(Key::F(24), Action::GlobalPlay), (Key::Char(';'), Action::GlobalMute)] {
                press(code(key).unwrap());
                assert_eq!(wait(&first), Some(action));
            }
            let second = Hotkeys::start(keys(), None);
            assert_eq!(second.status(), Status::Ready { taken: vec![Action::GlobalPlay, Action::GlobalMute] });
        }
    }
}
