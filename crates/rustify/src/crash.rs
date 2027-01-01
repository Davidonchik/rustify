//! Crash reports that stay on this machine.
//!
//! Every panic, on any thread, and every start-up failure leaves one file in `crashes/` inside the
//! data directory. The file holds the build, the system, where it happened, and a backtrace. It is
//! never sent anywhere: the user attaches it to an issue by hand. Account names, home folders,
//! tokens, passwords and the like are masked before anything is written, and only the newest
//! `KEEP` reports are kept.
use std::{
    backtrace::Backtrace,
    fs::{self, OpenOptions},
    io::{self, Write},
    panic::PanicHookInfo,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{SystemTime, UNIX_EPOCH},
};

/// How many reports stay in the folder. The oldest go first.
pub const KEEP: usize = 20;
/// A report never grows past this, so a loop of panics cannot fill the disk.
const MAX_REPORT: usize = 64 * 1024;
/// Keeps reports from several panics at once from overwriting each other.
static WRITE: Mutex<()> = Mutex::new(());
/// The graphics card, which is known only once the window exists.
static GPU: OnceLock<String> = OnceLock::new();

/// What a report is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Panic,
    Startup,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Panic => "panic",
            Kind::Startup => "startup",
        }
    }
}

/// The folder where reports go.
pub fn dir() -> PathBuf {
    rustify_core::user_data::data_dir().join("crashes")
}

/// Puts the hook in place. Call it first thing in `main`, before anything else can panic.
/// The default hook still runs afterwards, so the terminal keeps its message.
pub fn install() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = record_panic(&dir(), info);
        previous(info);
    }));
}

/// Remembers the graphics card. Only the first value counts.
pub fn note_gpu(description: &str) {
    // Called every frame, so the text is cleaned up only the first time.
    if GPU.get().is_none() {
        let _ = GPU.set(clean_line(description, 160));
    }
}

/// One line for the debug info text: how many reports are saved and the newest file name. Names
/// only, no folder, so the text stays safe to paste.
pub fn status() -> String {
    status_in(&dir())
}

fn status_in(dir: &Path) -> String {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map(|read| {
            read.flatten()
                .filter(|e| is_report(&e.path()))
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    match names.last() {
        None => "none saved".into(),
        Some(newest) => format!("{} saved, newest {newest}", names.len()),
    }
}

/// Writes a report about a start-up failure next to the panics.
pub fn record_startup(error: &str) -> Option<PathBuf> {
    write_report(
        &dir(),
        Kind::Startup,
        &Facts {
            thread: "main".into(),
            location: None,
            message: error.into(),
            backtrace: Backtrace::force_capture().to_string(),
        },
    )
    .ok()
}

/// What a report is made of, before it is cleaned up.
pub struct Facts {
    pub thread: String,
    pub location: Option<String>,
    pub message: String,
    pub backtrace: String,
}

fn record_panic(dir: &Path, info: &PanicHookInfo<'_>) -> io::Result<PathBuf> {
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "panic with a payload that is not text".into());
    let location = info
        .location()
        .map(|l| format!("{}:{}:{}", short_path(l.file()), l.line(), l.column()));
    let thread = std::thread::current()
        .name()
        .unwrap_or("unnamed")
        .to_owned();
    write_report(
        dir,
        Kind::Panic,
        &Facts {
            thread,
            location,
            message,
            backtrace: Backtrace::force_capture().to_string(),
        },
    )
}

/// Writes one report and trims the folder. Returns the file it wrote.
pub fn write_report(dir: &Path, kind: Kind, facts: &Facts) -> io::Result<PathBuf> {
    let _guard = WRITE.lock().unwrap_or_else(|e| e.into_inner());
    fs::create_dir_all(dir)?;
    let now = unix_now();
    let (y, mo, d, h, mi, s) = civil(now);
    let stamp = format!("{y:04}-{mo:02}-{d:02}");
    let text = render(
        kind,
        facts,
        &format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC"),
    );
    let path = next_free(dir, &stamp)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    file.write_all(text.as_bytes())?;
    file.sync_all().ok();
    rotate(dir, KEEP);
    Ok(path)
}

/// The text of a report, with everything private masked.
pub fn render(kind: Kind, facts: &Facts, when: &str) -> String {
    let mut out = String::new();
    let mut line = |name: &str, value: &str| out.push_str(&format!("{name}: {value}\n"));
    line("kind", kind.label());
    line("time", when);
    line("version", &crate::debug_info::build());
    line(
        "os",
        &format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
    );
    line(
        "system",
        &clean_line(&crate::debug_info::system_summary(), 400),
    );
    line(
        "gpu",
        GPU.get().map(String::as_str).unwrap_or("not known yet"),
    );
    line("thread", &clean_line(&facts.thread, 80));
    line("location", facts.location.as_deref().unwrap_or("none"));
    out.push_str("message:\n");
    out.push_str(&clean_text(&facts.message, 4000));
    out.push_str("\n\nbacktrace:\n");
    out.push_str(&clean_text(&facts.backtrace, MAX_REPORT / 2));
    out.push('\n');
    let mut out = clean_text(&out, MAX_REPORT);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Deletes the oldest reports, keeping `keep`. Only files named like reports are touched.
pub fn rotate(dir: &Path, keep: usize) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let mut names: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_report(p))
        .collect();
    names.sort();
    let extra = names.len().saturating_sub(keep);
    for old in names.into_iter().take(extra) {
        let _ = fs::remove_file(old);
    }
}

fn is_report(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("crash-") && n.ends_with(".log"))
}

/// `crash-2026-12-28-001.log`, numbered from 001 for each day. The number is taken only when the
/// file can be created, so two reports never share one.
fn next_free(dir: &Path, day: &str) -> io::Result<PathBuf> {
    let prefix = format!("crash-{day}-");
    let highest = fs::read_dir(dir)?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            name.strip_prefix(&prefix)?
                .strip_suffix(".log")?
                .parse::<u32>()
                .ok()
        })
        .max()
        .unwrap_or(0);
    let mut n = highest + 1;
    loop {
        let path = dir.join(format!("{prefix}{n:03}.log"));
        if !path.exists() {
            return Ok(path);
        }
        n += 1;
    }
}

/// Masks the folders and names that identify a person, and the values after secret words.
fn clean_text(text: &str, limit: usize) -> String {
    let mut out = String::new();
    for raw in text.lines() {
        let line = mask_secrets(&mask_places(raw));
        if out.len() + line.len() + 1 > limit {
            out.push_str("[report cut here]\n");
            break;
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn clean_line(text: &str, limit: usize) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let mut s = mask_secrets(&mask_places(flat.trim()));
    if s.chars().count() > limit {
        s = s.chars().take(limit).collect::<String>() + "…";
    }
    s
}

/// The folders and the account name, each with the placeholder it becomes in a report.
fn places() -> Vec<(String, &'static str)> {
    let mut list = Vec::new();
    for var in ["HOME", "USERPROFILE"] {
        if let Ok(value) = std::env::var(var) {
            list.push((value.clone(), "<home>"));
            list.push((value.replace('\\', "/"), "<home>"));
            list.push((value.replace('/', "\\"), "<home>"));
        }
    }
    if let Ok(value) = std::env::var("LOCALAPPDATA") {
        list.push((value, "<local>"));
    }
    list.push((
        rustify_core::user_data::data_dir()
            .to_string_lossy()
            .into_owned(),
        "<data>",
    ));
    for var in ["USER", "USERNAME", "LOGNAME"] {
        if let Ok(value) = std::env::var(var) {
            list.push((value, "<user>"));
        }
    }
    list.retain(|(what, _)| what.len() >= 3);
    list
}

/// Replaces the folders and the account name with placeholders. A name is replaced only as a
/// whole word, so a user called `user` does not hide every `user_data` in a backtrace.
fn mask_places(line: &str) -> String {
    mask_places_with(line, &places())
}

fn mask_places_with(line: &str, places: &[(String, &str)]) -> String {
    let mut out = line.to_owned();
    for (what, with) in places {
        out = replace_whole(&out, what, with);
    }
    out
}

fn replace_whole(text: &str, what: &str, with: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(what) {
        let before = rest[..at].chars().next_back();
        let end = at + what.len();
        let after = rest[end..].chars().next();
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        out.push_str(&rest[..at]);
        if word(before) || word(after) {
            out.push_str(what);
        } else {
            out.push_str(with);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

const SECRET_WORDS: [&str; 9] = [
    "token",
    "secret",
    "password",
    "passwd",
    "authorization",
    "bearer",
    "cookie",
    "api_key",
    "apikey",
];

/// A secret word followed by `=`, `:` or a quote (or, for `Bearer`, a space) has its value hidden:
/// `access_token=abc&x=1` becomes `access_token=<hidden>&x=1`. A value ends at a space, `&`, `,`,
/// `;` or a quote. Names such as `token_store::load` are not followed by a separator, so they stay.
fn mask_secrets(line: &str) -> String {
    let lower = line.to_ascii_lowercase();
    let mut spans: Vec<(usize, usize)> = Vec::new();
    for word in SECRET_WORDS {
        let mut from = 0;
        while let Some(found) = lower[from..].find(word) {
            let end = from + found + word.len();
            from = end;
            let next = line[end..].chars().next();
            let split = matches!(next, Some('=' | ':' | '"' | '\''))
                || (word == "bearer" && next == Some(' '));
            if !split {
                continue;
            }
            let rest = &line[end..];
            let lead = rest.len() - rest.trim_start_matches(['=', ':', ' ', '"', '\'']).len();
            let start = end + lead;
            let stop = line[start..]
                .find([' ', '&', ',', ';', '"', '\''])
                .map_or(line.len(), |i| start + i);
            if stop > start {
                spans.push((start, stop));
            }
        }
    }
    if spans.is_empty() {
        return line.to_owned();
    }
    spans.sort_unstable();
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    for (start, stop) in spans {
        if start < at {
            continue;
        }
        out.push_str(&line[at..start]);
        out.push_str("<hidden>");
        at = stop;
    }
    out.push_str(&line[at..]);
    out
}

/// Keeps the end of a path inside the project, or only the file name for anything else.
fn short_path(path: &str) -> String {
    let normal = path.replace('\\', "/");
    match normal.rfind("crates/") {
        Some(at) => normal[at..].to_owned(),
        None => normal.rsplit('/').next().unwrap_or(&normal).to_owned(),
    }
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Year, month, day, hour, minute and second in UTC, for a count of seconds since 1970.
fn civil(secs: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (
        y,
        m,
        d,
        (rest / 3600) as u32,
        (rest % 3600 / 60) as u32,
        (rest % 60) as u32,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "rustify-crash-{name}-{}-{nanos}",
            std::process::id()
        ))
    }

    fn facts(message: &str) -> Facts {
        Facts {
            thread: "worker".into(),
            location: Some("crates/rustify/src/library.rs:10:5".into()),
            message: message.into(),
            backtrace: "   0: rustify::library::load\n   1: rustify::main".into(),
        }
    }

    #[test]
    fn report_has_build_thread_place_and_backtrace() {
        let dir = scratch("fields");
        let path = write_report(&dir, Kind::Panic, &facts("index out of range")).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        for needle in [
            "kind: panic",
            "version: ",
            "os: ",
            "gpu: ",
            "thread: worker",
            "library.rs:10:5",
            "index out of range",
            "backtrace:",
            "rustify::library::load",
        ] {
            assert!(text.contains(needle), "missing {needle:?} in\n{text}");
        }
        assert!(path
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("crash-"));
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn real_backtrace_is_captured() {
        let text = render(
            Kind::Startup,
            &Facts {
                thread: "main".into(),
                location: None,
                message: "boom".into(),
                backtrace: Backtrace::force_capture().to_string(),
            },
            "now",
        );
        assert!(text.contains("backtrace:\n") && text.len() > 200, "{text}");
        assert!(text.contains("kind: startup"));
    }

    #[test]
    fn secrets_and_places_never_reach_the_report() {
        let secret_line = "request failed: access_token=AQD9xyz123secret&expires=3600";
        let masked = mask_secrets(secret_line);
        assert!(!masked.contains("AQD9xyz123"), "{masked}");
        assert!(
            masked.contains("access_token=<hidden>")
                || masked.contains("access_token<hidden>")
                || masked.contains("access_token:<hidden>"),
            "{masked}"
        );
        assert!(mask_secrets("Authorization: Bearer abc.def").contains("<hidden>"));
        assert_eq!(mask_secrets("plain message"), "plain message");

        let dir = scratch("privacy");
        let text = render(Kind::Panic, &facts("cannot read C:\\Users\\zebediah\\Music\\song.flac, password=hunter2 and refresh_token: rt-99"), "now");
        assert!(
            !text.contains("hunter2") && !text.contains("rt-99"),
            "{text}"
        );
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn folders_and_account_names_are_masked_as_words() {
        let places = [
            ("/home/zebedia".to_string(), "<home>"),
            ("zebedia".to_string(), "<user>"),
        ];
        let masked = mask_places_with(
            "open /home/zebedia/Music/x.flac by zebedia, not zebediaX",
            &places,
        );
        assert_eq!(masked, "open <home>/Music/x.flac by <user>, not zebediaX");
        // A short account name that is also part of a module name stays readable.
        let kept = mask_places_with(
            "rustify::user_data::load",
            &[("user".to_string(), "<user>")],
        );
        assert_eq!(kept, "rustify::user_data::load");
    }

    #[test]
    fn secret_values_are_hidden_but_names_stay() {
        assert_eq!(
            mask_secrets("refresh_token: rt-99"),
            "refresh_token: <hidden>"
        );
        assert_eq!(mask_secrets("at token_store::load"), "at token_store::load");
        let auth = mask_secrets("Authorization: Bearer abc.def");
        assert!(
            !auth.contains("abc.def") && auth.starts_with("Authorization: <hidden>"),
            "{auth}"
        );
        assert_eq!(
            mask_secrets("access_token=AQD9&expires=3600"),
            "access_token=<hidden>&expires=3600"
        );
    }

    #[test]
    fn oldest_reports_are_removed() {
        let dir = scratch("rotate");
        let mut written = Vec::new();
        for i in 0..(KEEP + 5) {
            let path = dir.join(format!("crash-2026-12-28-{:03}.log", i + 1));
            fs::create_dir_all(&dir).unwrap();
            fs::write(&path, format!("report {i}")).unwrap();
            written.push(path);
        }
        fs::write(dir.join("notes.txt"), "keep me").unwrap();
        rotate(&dir, KEEP);
        let left: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .collect();
        assert_eq!(
            left.iter().filter(|n| n.starts_with("crash-")).count(),
            KEEP
        );
        assert!(
            !dir.join("crash-2026-12-28-001.log").exists(),
            "oldest must go"
        );
        assert!(
            dir.join("crash-2026-12-28-025.log").exists(),
            "newest must stay"
        );
        assert!(dir.join("notes.txt").exists(), "other files are not ours");
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn repeated_panics_get_their_own_files() {
        let dir = scratch("repeat");
        let a = write_report(&dir, Kind::Panic, &facts("first")).unwrap();
        let b = write_report(&dir, Kind::Panic, &facts("second")).unwrap();
        assert_ne!(a, b);
        assert!(fs::read_to_string(&a).unwrap().contains("first"));
        assert!(fs::read_to_string(&b).unwrap().contains("second"));
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn unwritable_folder_is_an_error_not_a_panic() {
        let file = scratch("blocked");
        fs::write(&file, "not a folder").unwrap();
        let result = write_report(&file.join("crashes"), Kind::Panic, &facts("x"));
        assert!(result.is_err());
        fs::remove_file(file).ok();
    }

    #[test]
    fn oversized_report_is_cut() {
        let big = "x".repeat(MAX_REPORT * 2);
        let text = render(Kind::Panic, &facts(&big), "now");
        assert!(text.len() <= MAX_REPORT + 64, "{}", text.len());
        assert!(text.contains("[report cut here]"));
    }

    #[test]
    fn status_names_the_newest_report_only() {
        let dir = scratch("status");
        assert_eq!(status_in(&dir), "none saved");
        write_report(&dir, Kind::Panic, &facts("one")).unwrap();
        write_report(&dir, Kind::Panic, &facts("two")).unwrap();
        let line = status_in(&dir);
        assert!(
            line.starts_with("2 saved, newest crash-") && line.ends_with("-002.log"),
            "{line}"
        );
        assert!(
            !line.contains('/') && !line.contains('\\'),
            "no folder in the line: {line}"
        );
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn dates_are_right() {
        assert_eq!(civil(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(civil(1_700_000_000), (2023, 11, 14, 22, 13, 20));
    }
}
