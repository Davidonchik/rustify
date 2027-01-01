//! What the graphics say while the program starts. Whoever is asked for this log after a crash has usually
//! opened Rustify again by then, so a new start goes below the ones before it.
use crate::{debug_info, model::civil_from_days, user_data};
use std::{env, fs, io::Write, path::Path, time::{SystemTime, UNIX_EPOCH}};

/// rust-glass adds to the file with this name.
const FILE: &str = "RUST_GLASS_STARTUP_TRACE";
/// Room for the last ten starts or more.
const MOST: usize = 64 * 1024;

/// Opens the part of this start. Comes before anything that draws.
pub fn begin() {
    if env::var_os(FILE).is_some() {
        return;
    }
    let path = user_data::data_dir().join("gpu-startup.log");
    begin_in(&path, &title(&debug_info::build(), SystemTime::now()));
    env::set_var(FILE, path);
}

/// Adds what only the program itself knows.
pub fn note(line: &str) {
    if let Some(path) = env::var_os(FILE) {
        append(path.as_ref(), line);
    }
}

fn title(build: &str, now: SystemTime) -> String {
    let now = now.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let (y, m, d) = civil_from_days(now / 86_400);
    let (h, min, s) = (now / 3600 % 24, now / 60 % 60, now % 60);
    format!("--- Rustify {build}, {y}-{m:02}-{d:02} {h:02}:{min:02}:{s:02} UTC")
}

fn append(path: &Path, line: &str) {
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

fn begin_in(path: &Path, title: &str) {
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    match fs::read(path) {
        Ok(log) if log.len() > MOST => {
            let _ = fs::write(path, newest(&log));
        }
        _ => {}
    }
    append(path, title);
}

/// As many of the last starts as there is room for. One that is too long itself only keeps its end.
fn newest(log: &[u8]) -> &[u8] {
    let end = &log[log.len().saturating_sub(MOST)..];
    let after = |mark: &[u8]| end.windows(mark.len()).position(|w| w == mark).map(|at| &end[at + 1..]);
    after(b"\n--- ").or_else(|| after(b"\n")).unwrap_or(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log() -> std::path::PathBuf {
        std::env::temp_dir().join(format!("rustify-startup-{}", uuid::Uuid::new_v4())).join("gpu-startup.log")
    }

    fn read_and_remove(path: &Path) -> String {
        let text = fs::read_to_string(path).unwrap();
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
        text
    }

    #[test]
    fn a_new_start_keeps_the_log_of_the_one_before() {
        let path = log();
        begin_in(&path, "--- first");
        append(&path, "pipeline shape");
        begin_in(&path, "--- second");
        assert_eq!(read_and_remove(&path), "--- first\npipeline shape\n--- second\n");
    }

    #[test]
    fn a_start_says_which_build_it_is_and_when() {
        let at = |s| title("main (12a09c8) 0.2.4 x86_64", UNIX_EPOCH + std::time::Duration::from_secs(s));
        assert_eq!(at(1_798_829_166), "--- Rustify main (12a09c8) 0.2.4 x86_64, 2027-01-01 18:46:06 UTC");
        assert_eq!(at(1_835_481_599), "--- Rustify main (12a09c8) 0.2.4 x86_64, 2028-02-29 23:59:59 UTC");
    }

    #[test]
    fn old_starts_leave_the_log_and_the_last_ones_stay_whole() {
        let path = log();
        let graphics = ["pipeline shape ok"; 500].join("\n");
        for start in 10..30 {
            begin_in(&path, &format!("--- start {start}"));
            append(&path, &graphics);
        }
        let text = read_and_remove(&path);
        assert!(text.len() < MOST + 2 * graphics.len(), "{} bytes", text.len());
        assert!(text.starts_with("--- start "), "{:?}", text.lines().next());
        assert!(text.ends_with(&format!("--- start 28\n{graphics}\n--- start 29\n{graphics}\n")));
    }

    #[test]
    fn of_a_start_that_wrote_too_much_the_end_stays() {
        let path = log();
        begin_in(&path, "--- endless");
        append(&path, &vec!["graphics lost"; MOST].join("\n"));
        append(&path, "the last words");
        begin_in(&path, "--- next");
        let text = read_and_remove(&path);
        assert!(text.len() < 2 * MOST, "{} bytes", text.len());
        assert!(text.starts_with("graphics lost\n"), "{:?}", text.lines().next());
        assert!(text.ends_with("\nthe last words\n--- next\n"));
    }
}
