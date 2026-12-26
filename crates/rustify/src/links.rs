use crate::{connect::jam, model::Route};
use std::sync::Mutex;

const FLAG: &str = "--open";
pub const LONGEST: usize = 2048;

static WAITING: Mutex<Option<String>> = Mutex::new(None);
static CALL: Mutex<Option<Call>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    pub link: String,
    pub user: String,
    pub is_request: bool,
}

#[derive(Default)]
pub struct Calls {
    seen: std::collections::VecDeque<String>,
}

impl Calls {
    const FRESH: u64 = 10 * 60;

    pub fn pick(&mut self, last: &[rustify_core::messages::Latest], me: &str, now: u64) -> Option<Call> {
        let mut found: Option<(u64, Call)> = None;
        for m in last {
            if m.user == me || now.saturating_sub(m.sent) > Self::FRESH || self.seen.contains(&m.id) {
                continue;
            }
            let Some(link) = m.words.split_whitespace().filter_map(clean).find(|l| jam::is_link(l)) else { continue };
            self.seen.push_back(m.id.clone());
            if self.seen.len() > 50 {
                self.seen.pop_front();
            }
            if found.as_ref().is_none_or(|(sent, _)| *sent < m.sent) {
                found = Some((m.sent, Call { link, user: m.user.clone(), is_request: m.is_request }))
            }
        }
        found.map(|(_, call)| call)
    }
}

pub fn call(call: Call) {
    *CALL.lock().unwrap_or_else(|e| e.into_inner()) = Some(call);
    crate::tray::wake()
}

pub fn take_call() -> Option<Call> {
    CALL.lock().unwrap_or_else(|e| e.into_inner()).take()
}

pub fn clean(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.len() > LONGEST || raw.contains(|c: char| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let raw = raw.strip_prefix("spotify:").filter(|rest| rest.starts_with("https://")).unwrap_or(raw);
    let link = if raw.starts_with("https://") {
        raw.to_owned()
    } else {
        let path = raw.strip_prefix("spotify:")?.split(['?', '#']).next()?;
        format!("spotify:{}", path.trim_matches('/').replace('/', ":"))
    };
    (jam::is_link(&link) || Route::link(&link).is_some()).then_some(link)
}

pub fn from_args(mut args: impl Iterator<Item = std::ffi::OsString>) -> Option<String> {
    (args.nth(1)? == FLAG).then(|| args.next().and_then(|link| link.into_string().ok()).unwrap_or_default())
}

pub fn put(raw: &str) -> bool {
    let Some(link) = clean(raw) else { return false };
    *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = Some(link);
    crate::tray::wake();
    true
}

pub fn take() -> Option<String> {
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).take()
}

#[cfg(windows)]
pub use system::{clear_for, enable, is_default};

#[cfg(windows)]
mod system {
    use super::FLAG;
    use std::{io, path::Path};
    use windows::{
        core::{w, HSTRING, PCWSTR, PWSTR},
        Win32::UI::{
            Shell::{AssocQueryStringW, SHChangeNotify, ShellExecuteW, ASSOCF_IS_PROTOCOL, ASSOCSTR_PROGID, SHCNE_ASSOCCHANGED, SHCNF_IDLIST},
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    };
    use windows_registry::CURRENT_USER;

    const NAME: &str = "Rustify";
    const PROG_ID: &str = "Rustify.Link";
    const CLASSES: &str = r"Software\Classes";
    const APPS: &str = r"Software\RegisteredApplications";

    fn command(exe: &Path) -> io::Result<String> {
        let exe = exe.to_str().ok_or(io::ErrorKind::InvalidInput)?;
        Ok(format!("\"{exe}\" {FLAG} \"%1\""))
    }

    fn registered(classes: &str, exe: &Path) -> bool {
        CURRENT_USER
            .open(format!(r"{classes}\{PROG_ID}\shell\open\command"))
            .and_then(|key| key.get_string(""))
            .ok()
            .and_then(|value| Some(value.strip_prefix('"')?.split_once('"')?.0.to_owned()))
            .is_some_and(|path| crate::setup::same_target(Path::new(&path), exe))
    }

    fn register(classes: &str, apps: &str, exe: &Path) -> io::Result<()> {
        let command = command(exe)?;
        let root = format!(r"{classes}\{PROG_ID}");
        let icon = format!("\"{}\",0", exe.display());
        let class = CURRENT_USER.create(&root)?;
        class.set_string("", "Spotify")?;
        class.set_string("URL Protocol", "")?;
        class.create("DefaultIcon")?.set_string("", &icon)?;
        class.create(r"shell\open\command")?.set_string("", &command)?;
        let about = class.create("Capabilities")?;
        about.set_string("ApplicationName", NAME)?;
        about.set_string("ApplicationDescription", NAME)?;
        about.set_string("ApplicationIcon", &icon)?;
        about.create("UrlAssociations")?.set_string("spotify", PROG_ID)?;
        CURRENT_USER.create(apps)?.set_string(NAME, format!(r"{root}\Capabilities"))?;
        Ok(())
    }

    fn unregister(classes: &str, apps: &str, exe: &Path) -> io::Result<()> {
        if !registered(classes, exe) {
            return Ok(());
        }
        if let Ok(key) = CURRENT_USER.options().write().open(apps) {
            let _ = key.remove_value(NAME);
        }
        CURRENT_USER.remove_tree(format!(r"{classes}\{PROG_ID}"))?;
        Ok(())
    }

    fn changed() {
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
    }

    pub fn is_default() -> bool {
        let mut id = [0u16; 128];
        let mut len = id.len() as u32;
        let found = unsafe { AssocQueryStringW(ASSOCF_IS_PROTOCOL, ASSOCSTR_PROGID, w!("spotify"), PCWSTR::null(), Some(PWSTR(id.as_mut_ptr())), &mut len) };
        found.is_ok()
            && String::from_utf16_lossy(&id[..(len as usize).saturating_sub(1).min(id.len())]) == PROG_ID
            && std::env::current_exe().is_ok_and(|exe| registered(CLASSES, &exe))
    }

    pub fn enable() -> io::Result<()> {
        register(CLASSES, APPS, &std::env::current_exe()?)?;
        changed();
        let page = HSTRING::from(format!("ms-settings:defaultapps?registeredAppUser={NAME}"));
        unsafe { ShellExecuteW(None, w!("open"), &page, None, None, SW_SHOWNORMAL) };
        Ok(())
    }

    pub fn clear_for(exe: &Path) -> io::Result<()> {
        unregister(CLASSES, APPS, exe)?;
        changed();
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_the_copy_that_took_the_links_gives_them_back() -> io::Result<()> {
            let root = format!(r"Software\RustifyTest-{}", uuid::Uuid::new_v4());
            let (classes, apps) = (format!(r"{root}\Classes"), format!(r"{root}\Apps"));
            let ours = Path::new(r"D:\Muzyka i filmy\Rustify.exe");
            let other = Path::new(r"C:\Rustify\Rustify.exe");
            assert!(!registered(&classes, ours));
            register(&classes, &apps, ours)?;
            assert!(registered(&classes, ours) && !registered(&classes, other));
            let about = CURRENT_USER.open(&apps)?.get_string(NAME)?;
            assert_eq!(CURRENT_USER.open(format!(r"{about}\UrlAssociations"))?.get_string("spotify")?, PROG_ID);
            unregister(&classes, &apps, other)?;
            assert!(registered(&classes, ours));
            unregister(&classes, &apps, ours)?;
            assert!(!registered(&classes, ours) && CURRENT_USER.open(&apps)?.get_string(NAME).is_err());
            CURRENT_USER.remove_tree(&root)?;
            Ok(())
        }

        #[test]
        fn the_command_keeps_the_link_in_one_piece() {
            assert_eq!(command(Path::new(r"C:\a b\Rustify.exe")).unwrap(), r#""C:\a b\Rustify.exe" --open "%1""#);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_invitation_in_the_chats_calls_once() {
        let said = |id: &str, user: &str, words: &str, sent: u64| rustify_core::messages::Latest {
            id: id.into(),
            user: user.into(),
            words: words.into(),
            sent,
            is_request: false,
        };
        let jam = "https://open.spotify.com/socialsession/abc";
        let mut calls = Calls::default();
        let last = [
            said("1", "ann", "come here", 5000),
            said("2", "me", jam, 5000),
            said("3", "ben", jam, 4000),
            said("4", "eve", "https://example.com/socialsession/abc", 5000),
        ];
        assert_eq!(calls.pick(&last, "me", 5010), None);
        let last = [said("5", "ann", &format!("come! {jam}?si=1"), 5000)];
        let call = calls.pick(&last, "me", 5010).unwrap();
        assert_eq!((call.user.as_str(), call.link.as_str()), ("ann", "https://open.spotify.com/socialsession/abc?si=1"));
        assert_eq!(calls.pick(&last, "me", 5020), None);
        assert!(calls.pick(&[said("6", "ann", "spotify:socialsession:abc", 5030)], "me", 5020).is_some());
    }

    #[test]
    fn links_of_every_form_are_understood() {
        for (raw, link) in [
            ("spotify:track:abc", "spotify:track:abc"),
            ("spotify:track:abc?si=1#x", "spotify:track:abc"),
            ("spotify://album/abc/", "spotify:album:abc"),
            ("spotify:/playlist/abc?si=1", "spotify:playlist:abc"),
            ("spotify:socialsession:Tok-en_1?si=x", "spotify:socialsession:Tok-en_1"),
            ("spotify://socialsession/Tok", "spotify:socialsession:Tok"),
            ("spotify:https://open.spotify.com/album/abc?si=x", "https://open.spotify.com/album/abc?si=x"),
            ("https://open.spotify.com/socialsession/Tok", "https://open.spotify.com/socialsession/Tok"),
        ] {
            assert_eq!(clean(raw).as_deref(), Some(link), "{raw}");
        }
        assert!(jam::is_link("spotify:socialsession:Tok"));
        let long = format!("spotify:track:{}", "a".repeat(LONGEST));
        for raw in ["", "spotify:", "spotify://", "spotify:track", "file:///c:/a.exe", "https://example.com/socialsession/a", "spotify:track:a b", "--install", &long] {
            assert_eq!(clean(raw), None, "{raw}");
        }
    }

    #[test]
    fn only_the_first_argument_can_open_a_link() {
        let args = |all: &[&str]| from_args(all.iter().map(Into::into).collect::<Vec<std::ffi::OsString>>().into_iter());
        assert_eq!(args(&["r.exe", "--open", "spotify:track:a", "--install"]).as_deref(), Some("spotify:track:a"));
        assert_eq!(args(&["r.exe", "--open"]).as_deref(), Some(""));
        assert_eq!(args(&["r.exe", "--autostart", "--open"]), None);
        assert_eq!(args(&["r.exe"]), None);
    }
}
