//! X11 lets a program grab keys. On Wayland the desktop has to be asked for them.
use super::*;

mod portal;
mod x11;

pub enum Listener {
    Grabs(#[allow(dead_code, reason = "frees the keys when it is dropped")] x11::Listener),
    Portal(portal::Listener),
}

impl Listener {
    pub fn configure(&self) -> bool {
        matches!(self, Self::Portal(p) if p.configure())
    }
}

pub fn kept_by_desktop() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|name| !name.is_empty())
}

pub fn start(keys: Keys, report: Report) -> Option<Listener> {
    if kept_by_desktop() {
        portal::start(keys, report).map(Listener::Portal)
    } else {
        x11::start(keys, report).map(Listener::Grabs)
    }
}

/// The name X11 and the desktops have for a key, and its number.
fn keysym(key: Key) -> Option<(String, u32)> {
    let (name, sym) = match key {
        Key::Space => ("space", 0x20),
        Key::Backspace => ("BackSpace", 0xff08),
        Key::Delete => ("Delete", 0xffff),
        Key::Home => ("Home", 0xff50),
        Key::Left => ("Left", 0xff51),
        Key::Up => ("Up", 0xff52),
        Key::Right => ("Right", 0xff53),
        Key::Down => ("Down", 0xff54),
        Key::PageUp => ("Page_Up", 0xff55),
        Key::PageDown => ("Page_Down", 0xff56),
        Key::End => ("End", 0xff57),
        Key::F(n @ 1..=24) => return Some((format!("F{n}"), 0xffbd + u32::from(n))),
        Key::Char(c) => {
            let name = match c {
                '-' => "minus",
                '=' => "equal",
                '[' => "bracketleft",
                ']' => "bracketright",
                '\\' => "backslash",
                ';' => "semicolon",
                '\'' => "apostrophe",
                ',' => "comma",
                '.' => "period",
                '/' => "slash",
                '`' => "grave",
                c if c.is_ascii_alphanumeric() => return Some((c.into(), c.into())),
                _ => return None,
            };
            (name, c.into())
        }
        _ => return None,
    };
    Some((name.into(), sym))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_has_a_name_of_its_own() {
        let names: Vec<_> = all_keys().map(|k| keysym(k).unwrap_or_else(|| panic!("{k:?}"))).collect();
        for (n, a) in names.iter().enumerate() {
            assert!(names[..n].iter().all(|b| a.0 != b.0 && a.1 != b.1), "{a:?}");
        }
    }
}
