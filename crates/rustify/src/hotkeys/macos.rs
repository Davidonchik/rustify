//! The hot keys of Carbon. They are the ones that need no permission from the listener.
use super::*;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

type Ref = *mut c_void;

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
struct HotKeyId {
    signature: u32,
    id: u32,
}

type Handler = extern "C" fn(Ref, Ref, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetApplicationEventTarget() -> Ref;
    fn InstallEventHandler(target: Ref, handler: Handler, count: usize, types: *const EventType, data: *mut c_void, out: *mut Ref) -> i32;
    fn RemoveEventHandler(handler: Ref) -> i32;
    fn GetEventParameter(event: Ref, name: u32, kind: u32, actual_kind: *mut u32, size: usize, actual_size: *mut usize, data: *mut c_void) -> i32;
    fn RegisterEventHotKey(code: u32, modifiers: u32, id: HotKeyId, target: Ref, options: u32, out: *mut Ref) -> i32;
    fn UnregisterEventHotKey(key: Ref) -> i32;

    static kTISPropertyUnicodeKeyLayoutData: Ref;
    static kTISNotifySelectedKeyboardInputSourceChanged: Ref;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> Ref;
    fn TISGetInputSourceProperty(source: Ref, key: Ref) -> Ref;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(layout: *const u8, code: u16, action: u16, modifiers: u32, keyboard: u32, options: u32, dead: *mut u32, max: usize, len: *mut usize, text: *mut u16) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataGetBytePtr(data: Ref) -> *const u8;
    fn CFRelease(object: Ref);
    fn CFNotificationCenterGetDistributedCenter() -> Ref;
    fn CFNotificationCenterAddObserver(center: Ref, observer: *const c_void, called: Notified, name: Ref, object: Ref, suspended: isize);
    fn CFNotificationCenterRemoveObserver(center: Ref, observer: *const c_void, name: Ref, object: Ref);
}

type Notified = extern "C" fn(Ref, *mut c_void, Ref, Ref, Ref);
/// Also while another program is in front, which is when these keys are for.
const AT_ONCE: isize = 4;

const SIGNATURE: u32 = u32::from_be_bytes(*b"Rstf");
const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const HOT_KEY_PRESSED: u32 = 5;
const DIRECT_OBJECT: u32 = u32::from_be_bytes(*b"----");
const HOT_KEY_ID: u32 = u32::from_be_bytes(*b"hkid");
const NOT_HANDLED: i32 = -9874;
const COMMAND: u32 = 1 << 8;
const SHIFT: u32 = 1 << 9;
const OPTION: u32 = 1 << 11;
const CONTROL: u32 = 1 << 12;

/// Lives on the main thread, like everything of the window.
pub struct Listener {
    handler: Ref,
    state: *mut State,
}

struct State {
    keys: Keys,
    held: Vec<Ref>,
    report: Report,
}

impl State {
    /// Asks for all keys, where they are in the layout in use now.
    fn register(&mut self) {
        self.free();
        let letters = letters();
        let mut taken = vec![];
        for (n, (action, s)) in self.keys.iter().enumerate() {
            let held = [(s.control, CONTROL), (s.command, COMMAND), (s.alt, OPTION), (s.shift, SHIFT)];
            let mods = held.into_iter().filter(|h| h.0).map(|h| h.1).sum();
            let mut key = null_mut();
            let id = HotKeyId { signature: SIGNATURE, id: n as u32 };
            let code = letters.iter().find(|l| Key::Char(l.0) == s.key).map(|l| l.1).or_else(|| code(s.key));
            if code.is_some_and(|code| unsafe { RegisterEventHotKey(code.into(), mods, id, GetApplicationEventTarget(), 0, &mut key) } == 0) {
                self.held.push(key)
            } else {
                taken.push(*action)
            }
        }
        self.report.status(Status::Ready { taken })
    }
    fn free(&mut self) {
        for key in self.held.drain(..) {
            unsafe { UnregisterEventHotKey(key) };
        }
    }
}

/// Runs on the main thread, when the listener switches to another layout.
extern "C" fn layout_changed(_: Ref, state: *mut c_void, _: Ref, _: Ref, _: Ref) {
    unsafe { &mut *state.cast::<State>() }.register()
}

impl Listener {
    pub fn configure(&self) -> bool {
        false
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        unsafe {
            CFNotificationCenterRemoveObserver(CFNotificationCenterGetDistributedCenter(), self.state.cast(), kTISNotifySelectedKeyboardInputSourceChanged, null_mut());
            RemoveEventHandler(self.handler);
            Box::from_raw(self.state).free()
        }
    }
}

pub fn kept_by_desktop() -> bool {
    false
}

/// Runs on the main thread, when the system hands it a pressed key.
extern "C" fn pressed(_: Ref, event: Ref, state: *mut c_void) -> i32 {
    let mut id = HotKeyId::default();
    let got = unsafe { GetEventParameter(event, DIRECT_OBJECT, HOT_KEY_ID, null_mut(), size_of::<HotKeyId>(), null_mut(), (&raw mut id).cast()) };
    // The state is there for as long as the handler is.
    let state = unsafe { &*state.cast::<State>() };
    match state.keys.get(id.id as usize) {
        Some((action, _)) if got == 0 && id.signature == SIGNATURE => {
            state.report.press(*action);
            0
        }
        _ => NOT_HANDLED,
    }
}

pub fn start(keys: Keys, report: Report) -> Option<Listener> {
    let state = Box::into_raw(Box::new(State { keys, held: vec![], report }));
    let mut handler = null_mut();
    let kind = EventType { class: KEYBOARD, kind: HOT_KEY_PRESSED };
    unsafe {
        if InstallEventHandler(GetApplicationEventTarget(), pressed, 1, &kind, state.cast(), &mut handler) != 0 {
            drop(Box::from_raw(state));
            return None;
        }
        (*state).register();
        CFNotificationCenterAddObserver(CFNotificationCenterGetDistributedCenter(), state.cast(), layout_changed, kTISNotifySelectedKeyboardInputSourceChanged, null_mut(), AT_ONCE);
    }
    Some(Listener { handler, state })
}

/// Where the letters are in the layout in use, or in the last one with Latin letters.
fn letters() -> Vec<(char, u16)> {
    let mut found = vec![];
    unsafe {
        let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
        if source.is_null() {
            return found;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        let layout = if data.is_null() { null() } else { CFDataGetBytePtr(data) };
        // The highest number of a character key is 50.
        for code in 0..=50u16 {
            let (mut dead, mut len, mut text) = (0, 0, [0u16; 4]);
            // 3 asks what is on the key, 1 leaves accents out.
            if layout.is_null() || UCKeyTranslate(layout, code, 3, 0, LMGetKbdType().into(), 1, &mut dead, text.len(), &mut len, text.as_mut_ptr()) != 0 {
                continue;
            }
            match char::from_u32(text[0].into()) {
                Some(c) if len == 1 && c.is_ascii_lowercase() => found.push((c, code)),
                _ => {}
            }
        }
        CFRelease(source)
    }
    found
}

/// The virtual key, for characters by their place on a US keyboard.
fn code(key: Key) -> Option<u16> {
    Some(match key {
        Key::Space => 49,
        Key::Backspace => 51,
        Key::Delete => 117,
        Key::Left => 123,
        Key::Right => 124,
        Key::Down => 125,
        Key::Up => 126,
        Key::Home => 115,
        Key::End => 119,
        Key::PageUp => 116,
        Key::PageDown => 121,
        Key::F(n @ 1..=20) => [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90][n as usize - 1],
        Key::Char(c) => place(c)?.1.into(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_code_of_its_own() {
        let codes: Vec<_> = all_keys().map(|k| code(k).unwrap_or_else(|| panic!("{k:?}"))).collect();
        assert!((1..codes.len()).all(|n| !codes[..n].contains(&codes[n])));
    }

    #[test]
    fn another_layout_asks_for_the_keys_again() {
        let report = Report { pressed: channel().0, status: Default::default(), waker: None };
        let status = report.status.clone();
        let Some(listener) = start(vec![(Action::GlobalPlay, Shortcut::parse("Ctrl+Alt+Shift+F19").unwrap())], report) else { return };
        let first = status.lock().unwrap().clone();
        assert!(matches!(first, Status::Ready { .. }));
        *status.lock().unwrap() = Status::Waiting;
        layout_changed(null_mut(), listener.state.cast(), null_mut(), null_mut(), null_mut());
        assert_eq!(*status.lock().unwrap(), first, "the old ones are not in the way");
        drop(listener);
        assert_eq!(std::sync::Arc::strong_count(&status), 1);
    }
}
