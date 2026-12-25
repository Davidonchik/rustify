//! `org.freedesktop.portal.GlobalShortcuts`: KDE Plasma, GNOME 48 and Hyprland have it. The desktop
//! shows the shortcuts to the listener once, and remembers the keys they chose there.
use super::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use zbus::blocking::{connection::Builder, Connection, MessageIterator};
use zbus::message::{Flags, Type};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::{MatchRule, Message};

const APP: &str = "io.github.davidonchik.Rustify";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SHORTCUTS: &str = "org.freedesktop.portal.GlobalShortcuts";

type Options<'a> = HashMap<&'a str, Value<'a>>;
type Bound = Vec<(String, HashMap<String, OwnedValue>)>;

pub struct Listener {
    conn: Connection,
    /// The session, once the desktop can show its window for it.
    session: Arc<OnceLock<OwnedObjectPath>>,
}

impl Listener {
    pub fn configure(&self) -> bool {
        let Some(session) = self.session.get() else { return false };
        // The answer may come only when the window is closed, so nobody waits for it.
        Message::method_call(PATH, "ConfigureShortcuts")
            .and_then(|m| m.destination(PORTAL)?.interface(SHORTCUTS)?.with_flags(Flags::NoReplyExpected)?.build(&(session, "", Options::new())))
            .and_then(|m| self.conn.send(&m))
            .is_ok()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        // The session ends with its connection, and so does the thread.
        let _ = self.conn.clone().close();
    }
}

pub fn start(keys: Keys, report: Report) -> Option<Listener> {
    let conn = Builder::session().ok()?.build().ok()?;
    let session = Arc::new(OnceLock::new());
    let (bus, found) = (conn.clone(), session.clone());
    std::thread::Builder::new()
        .name("hotkeys".into())
        .spawn(move || {
            if let Err(status) = listen(&bus, keys, &report, &found) {
                report.status(status)
            }
        })
        .ok()?;
    Some(Listener { conn, session })
}

/// Runs until the connection is closed. An error is what the settings say then.
fn listen(conn: &Connection, keys: Keys, report: &Report, found: &OnceLock<OwnedObjectPath>) -> Result<(), Status> {
    // Outside of Flatpak the desktop does not know who is asking. Older ones guess it from how the program was started.
    let _ = conn.call_method(Some(PORTAL), PATH, Some("org.freedesktop.host.portal.Registry"), "Register", &(APP, Options::new()));
    let missing = |_| Status::Missing;
    let version = conn.call_method(Some(PORTAL), PATH, Some("org.freedesktop.DBus.Properties"), "Get", &(SHORTCUTS, "version")).map_err(missing)?;
    let version: u32 = version.body().deserialize::<Value>().ok().and_then(|v| v.try_into().ok()).unwrap_or(1);
    let rule = MatchRule::builder().msg_type(Type::Signal).sender(PORTAL).map_err(missing)?.build();
    let mut signals = MessageIterator::for_match_rule(rule, conn, None).map_err(missing)?;

    let token = |name| Options::from([("handle_token", Value::from(name))]);
    let mut options = token("rustify_session");
    options.insert("session_handle_token", "rustify".into());
    let created = ask(conn, &mut signals, "CreateSession", &(options,))?;
    let session = created.get("session_handle").and_then(|s| s.downcast_ref::<&str>().ok()).and_then(|s| OwnedObjectPath::try_from(s).ok()).ok_or(Status::Missing)?;

    // All of them, or the listener could not give keys to the others there.
    let wanted: Vec<_> = Action::all(true)
        .map(|action| {
            let mut about = Options::from([("description", crate::i18n::tr(action.label()).into())]);
            if let Some((_, s)) = keys.iter().find(|k| k.0 == action) {
                about.insert("preferred_trigger", trigger(*s).into());
            }
            (action.name(), about)
        })
        .collect();
    let bound = ask(conn, &mut signals, "BindShortcuts", &(&session, wanted, "", token("rustify_bind")))?;
    let named = |bound: Bound| {
        let name = |about: &HashMap<String, OwnedValue>| about.get("trigger_description").and_then(|t| t.downcast_ref::<&str>().ok()).unwrap_or_default().to_owned();
        Status::Desktop(bound.iter().filter_map(|(id, about)| Some((Action::named(id)?, name(about)))).collect())
    };
    let bound = bound.get("shortcuts").and_then(|b| b.try_clone().ok()).and_then(|b| Bound::try_from(b).ok()).unwrap_or_default();
    if version >= 2 {
        let _ = found.set(session.clone());
    }
    report.status(named(bound));

    let mut held = Held::default();
    for signal in signals {
        let Ok(signal) = signal else { break };
        let body = signal.body();
        match signal.header().member().map(|m| m.as_str()) {
            Some(member @ ("Activated" | "Deactivated")) => {
                if let Ok((at, id, ..)) = body.deserialize::<(ObjectPath, &str, u64, HashMap<&str, Value>)>() {
                    if let Some(action) = Action::named(id).filter(|_| at == *session) {
                        if member == "Activated" { held.down(action, report) } else { held.up() }
                    }
                }
            }
            Some("ShortcutsChanged") => {
                if let Ok((at, bound)) = body.deserialize::<(ObjectPath, Bound)>() {
                    if at == *session {
                        report.status(named(bound))
                    }
                }
            }
            Some("Closed") if signal.header().path() == Some(&*session) => return Err(Status::Refused),
            _ => {}
        }
    }
    Ok(())
}

/// The desktop says when keys go down and when they come up. In between the volume has to go on.
#[derive(Default)]
struct Held {
    /// Counts what the desktop said, so that a thread knows that its keys are not held any more.
    now: Arc<AtomicU32>,
    /// Some desktops may never say that keys came up, and then nothing goes on by itself.
    comes_up: bool,
}

impl Held {
    fn down(&self, action: Action, report: &Report) {
        report.press(action);
        let mine = self.now.fetch_add(1, Ordering::Relaxed) + 1;
        if !self.comes_up || !action.repeats() {
            return;
        }
        let (now, report) = (self.now.clone(), report.clone());
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(450));
            while now.load(Ordering::Relaxed) == mine {
                report.press(action);
                std::thread::sleep(Duration::from_millis(70))
            }
        });
    }
    fn up(&mut self) {
        self.comes_up = true;
        self.now.fetch_add(1, Ordering::Relaxed);
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.now.fetch_add(1, Ordering::Relaxed);
    }
}

/// Calls a method that answers with a signal, and waits for that.
fn ask<B>(conn: &Connection, signals: &mut MessageIterator, method: &str, body: &B) -> Result<HashMap<String, OwnedValue>, Status>
where
    B: serde::Serialize + zbus::zvariant::DynamicType,
{
    let reply = conn.call_method(Some(PORTAL), PATH, Some(SHORTCUTS), method, body).map_err(|_| Status::Missing)?;
    let request: OwnedObjectPath = reply.body().deserialize().map_err(|_| Status::Missing)?;
    for signal in signals {
        let Ok(signal) = signal else { break };
        let header = signal.header();
        if header.member().is_some_and(|m| m == "Response") && header.path() == Some(&*request) {
            let (code, results): (u32, HashMap<String, OwnedValue>) = signal.body().deserialize().map_err(|_| Status::Missing)?;
            return if code == 0 { Ok(results) } else { Err(Status::Refused) };
        }
    }
    Err(Status::Missing)
}

/// Keys as the specification for shortcuts writes them.
fn trigger(s: Shortcut) -> String {
    let held = [(s.command, "CTRL+"), (s.alt, "ALT+"), (s.shift, "SHIFT+")];
    held.into_iter().filter(|h| h.0).map(|h| h.1).chain(keysym(s.key).as_ref().map(|k| k.0.as_str())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn keys_are_written_as_desktops_read_them() {
        for (keys, written) in [("Ctrl+Alt+Shift+Space", "CTRL+ALT+SHIFT+space"), ("Alt+[", "ALT+bracketleft"), ("Shift+F9", "SHIFT+F9"), ("Ctrl+PageUp", "CTRL+Page_Up")] {
            assert_eq!(trigger(Shortcut::parse(keys).unwrap()), written);
        }
    }

    /// A desktop that gives every shortcut but one its keys.
    struct Desktop {
        asked: Sender<String>,
        no: bool,
    }

    impl Desktop {
        fn respond(conn: &zbus::Connection, options: &HashMap<String, OwnedValue>, code: u32, results: Options<'static>) -> OwnedObjectPath {
            let token: String = options["handle_token"].try_clone().unwrap().try_into().unwrap();
            let path = OwnedObjectPath::try_from(format!("{PATH}/request/1/{token}")).unwrap();
            let (conn, to) = (conn.clone(), path.clone());
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(50));
                zbus::block_on(conn.emit_signal(None::<&str>, &to, "org.freedesktop.portal.Request", "Response", &(code, results))).unwrap()
            });
            path
        }
    }

    #[zbus::interface(name = "org.freedesktop.portal.GlobalShortcuts")]
    impl Desktop {
        #[zbus(property, name = "version")]
        fn version(&self) -> u32 {
            2
        }
        fn create_session(&self, #[zbus(connection)] conn: &zbus::Connection, options: HashMap<String, OwnedValue>) -> OwnedObjectPath {
            Self::respond(conn, &options, 0, Options::from([("session_handle", format!("{PATH}/session/1/rustify").into())]))
        }
        fn bind_shortcuts(&self, #[zbus(connection)] conn: &zbus::Connection, session: OwnedObjectPath, shortcuts: Bound, _parent: String, options: HashMap<String, OwnedValue>) -> OwnedObjectPath {
            let bound: Vec<_> = shortcuts
                .iter()
                .filter(|s| s.0 != "GlobalMute")
                .filter_map(|(id, about)| Some((id.clone(), String::try_from(about.get("preferred_trigger")?.try_clone().unwrap()).unwrap())))
                .map(|(id, keys)| (id, HashMap::from([("trigger_description".to_owned(), Value::from(format!("Press {keys}")))])))
                .collect();
            self.asked.send(format!("{} for {session}", shortcuts.len())).unwrap();
            Self::respond(conn, &options, u32::from(self.no), Options::from([("shortcuts", bound.into())]))
        }
        fn configure_shortcuts(&self, session: OwnedObjectPath, _parent: String, _options: HashMap<String, OwnedValue>) {
            self.asked.send(format!("configure {session}")).unwrap()
        }
    }

    /// `dbus-run-session cargo test -p rustify -- --ignored portal`
    #[test]
    #[ignore = "needs a D-Bus session without a desktop"]
    fn a_desktop_gives_the_keys() {
        let wait = |what: &str, done: &mut dyn FnMut() -> bool| {
            let end = Instant::now() + Duration::from_secs(5);
            while !done() {
                assert!(Instant::now() < end, "{what}");
                std::thread::sleep(Duration::from_millis(5))
            }
        };
        let run = || {
            let keys: Keys = [(Action::GlobalPlay, "Ctrl+Alt+Shift+Space"), (Action::GlobalMute, "Ctrl+Alt+M")].map(|(a, s)| (a, Shortcut::parse(s).unwrap())).to_vec();
            let (tx, pressed) = channel();
            let report = Report { pressed: tx, status: Default::default(), waker: None };
            let (status, listener) = (report.status.clone(), start(keys, report).expect("a session bus"));
            Hotkeys { pressed, status, listener: Some(super::super::Listener::Portal(listener)) }
        };
        let h = run();
        wait("nobody answers", &mut || h.status() == Status::Missing);
        assert!(!h.configure());
        let session = format!("{PATH}/session/1/rustify");
        for no in [true, false] {
            let (tx, asked) = channel();
            let desktop = Builder::session().unwrap().serve_at(PATH, Desktop { asked: tx, no }).unwrap().name(PORTAL).unwrap().build().unwrap();
            let h = run();
            wait("an answer", &mut || h.status() != Status::Waiting);
            assert_eq!(asked.try_recv(), Ok(format!("8 for {session}")), "those without keys can get some there");
            if no {
                assert_eq!(h.status(), Status::Refused);
                desktop.close().unwrap();
                continue;
            }
            assert_eq!(h.status(), Status::Desktop(vec![(Action::GlobalPlay, "Press CTRL+ALT+SHIFT+space".into())]));
            assert!(h.configure());
            let mut last = String::new();
            wait("the window for the keys", &mut || asked.try_recv().map(|a| last = a).is_ok());
            assert_eq!(last, format!("configure {session}"));

            let at = ObjectPath::try_from(session.as_str()).unwrap();
            let other = ObjectPath::try_from("/another/session").unwrap();
            for (at, id) in [(&other, "GlobalNext"), (&at, "Nonsense"), (&at, "GlobalPlay")] {
                desktop.emit_signal(None::<&str>, PATH, SHORTCUTS, "Activated", &(at, id, 1u64, Options::new())).unwrap();
            }
            let mut pressed = None;
            wait("a key", &mut || {
                pressed = h.next();
                pressed.is_some()
            });
            assert_eq!((pressed, h.next()), (Some(Action::GlobalPlay), None));

            // The volume goes on while its keys are held, once this desktop has said that keys come up.
            let say = |member: &str, id: &str| desktop.emit_signal(None::<&str>, PATH, SHORTCUTS, member, &(&at, id, 1u64, Options::new())).unwrap();
            for (id, more) in [("GlobalLouder", false), ("GlobalLouder", true), ("GlobalMute", false)] {
                say("Activated", id);
                std::thread::sleep(Duration::from_millis(900));
                say("Deactivated", id);
                std::thread::sleep(Duration::from_millis(200));
                let n = std::iter::from_fn(|| h.next()).count();
                assert!(if more { n > 3 } else { n == 1 }, "{id}: {n}");
                std::thread::sleep(Duration::from_millis(200));
                assert_eq!(h.next(), None, "{id} came up");
            }

            let changed = vec![("GlobalPlay", Options::from([("trigger_description", "F9".into())]))];
            desktop.emit_signal(None::<&str>, PATH, SHORTCUTS, "ShortcutsChanged", &(&at, changed)).unwrap();
            wait("the new name", &mut || h.status() == Status::Desktop(vec![(Action::GlobalPlay, "F9".into())]));
            let status = h.status.clone();
            drop(h);
            wait("the end of the thread", &mut || Arc::strong_count(&status) == 1);
        }
    }
}
