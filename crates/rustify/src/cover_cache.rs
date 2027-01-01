//! On-disk LRU cache for remote cover art. Keeps reloads fast without holding
//! decoded RGBA images in RAM.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DISK_BUDGET: u64 = 256 * 1024 * 1024;
const MAX_ENTRY: u64 = 16 * 1024 * 1024;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
static WRITES: AtomicU64 = AtomicU64::new(0);

fn cache_root() -> PathBuf {
    if let Ok(p) = std::env::var("RUSTIFY_CACHE") {
        PathBuf::from(p)
    } else {
        rustify_core::user_data::data_dir().join("cache")
    }
}

pub fn dir() -> PathBuf {
    cache_root().join("covers")
}

fn key(url: &str) -> String {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in url.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}.img")
}

fn load_at(dir: &Path, url: &str) -> Option<Vec<u8>> {
    let path = dir.join(key(url));
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_ENTRY {
        return None;
    }
    let bytes = fs::read(&path).ok()?;
    // What was used last is the last to go. Once a day is often enough for that.
    if meta.modified().is_ok_and(|t| t.elapsed().is_ok_and(|age| age > DAY)) {
        let _ = fs::File::options().write(true).open(&path).and_then(|f| f.set_modified(SystemTime::now()));
    }
    Some(bytes)
}

fn store_at(dir: &Path, url: &str, bytes: &[u8], do_prune: bool) {
    if bytes.is_empty() || bytes.len() as u64 > MAX_ENTRY || fs::create_dir_all(dir).is_err() {
        return;
    }
    let name = key(url);
    let tmp = dir.join(format!("{name}.tmp-{}", std::process::id()));
    let path = dir.join(name);
    if fs::write(&tmp, bytes).is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    if fs::rename(&tmp, &path).is_err() {
        let _ = fs::remove_file(&tmp);
        return;
    }
    if do_prune {
        prune_at(dir, DISK_BUDGET);
    }
}

pub fn load(url: &str) -> Option<Vec<u8>> {
    load_at(&dir(), url)
}

/// Drops a file that turned out to be no picture, so that it is loaded again.
pub fn forget(url: &str) {
    let _ = fs::remove_file(dir().join(key(url)));
}

pub fn store(url: &str, bytes: &[u8]) {
    let prune_now = WRITES.fetch_add(1, Ordering::Relaxed) % 8 == 7;
    store_at(&dir(), url, bytes, prune_now);
}

fn entries(dir: &Path) -> Vec<(SystemTime, u64, PathBuf)> {
    let Ok(read) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if ext != "img" {
            // Left behind by a Rustify that was closed while it wrote.
            if ext.starts_with("tmp-") && meta.modified().is_ok_and(|t| t.elapsed().is_ok_and(|age| age > DAY)) {
                let _ = fs::remove_file(path);
            }
            continue;
        }
        if meta.is_file() {
            out.push((meta.modified().unwrap_or(UNIX_EPOCH), meta.len(), path));
        }
    }
    out
}

fn prune_at(dir: &Path, budget: u64) {
    let mut list = entries(dir);
    let mut total = list.iter().map(|(_, len, _)| *len).sum::<u64>();
    if total <= budget {
        return;
    }
    list.sort_by_key(|(time, _, _)| *time);
    for (_, len, path) in list {
        if total <= budget * 9 / 10 {
            break;
        }
        if fs::remove_file(&path).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

fn bytes_in(dir: &Path) -> std::io::Result<u64> {
    let mut total = 0u64;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("img") {
            total = total.saturating_add(entry.metadata()?.len());
        }
    }
    Ok(total)
}

fn clear_in(dir: &Path) -> std::io::Result<u64> {
    let mut removed = 0u64;
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if ext == "img" || ext.starts_with("tmp-") {
            let len = entry.metadata().map(|m| m.len()).unwrap_or(0);
            match fs::remove_file(path) {
                Ok(()) => removed = removed.saturating_add(len),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => return Err(e),
            }
        }
    }
    Ok(removed)
}

pub fn bytes() -> std::io::Result<u64> {
    bytes_in(&dir())
}

pub fn clear() -> std::io::Result<u64> {
    clear_in(&dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_cache_roundtrip_and_clear() {
        let dir = std::env::temp_dir().join(format!(
            "rustify-cover-cache-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        assert!(load_at(&dir, "https://example.invalid/a.jpg").is_none());
        store_at(&dir, "https://example.invalid/a.jpg", b"cover-a", false);
        store_at(&dir, "https://example.invalid/b.jpg", b"cover-b", false);
        assert_eq!(
            load_at(&dir, "https://example.invalid/a.jpg").as_deref(),
            Some(&b"cover-a"[..])
        );
        assert_eq!(bytes_in(&dir).unwrap(), 14);
        prune_at(&dir, 10);
        let bytes_before_clear = bytes_in(&dir).unwrap();
        assert!(bytes_before_clear <= 9);
        assert_eq!(clear_in(&dir).unwrap(), bytes_before_clear);
        assert_eq!(bytes_in(&dir).unwrap(), 0);
        // A directory in place of a cover cannot be unlinked as a file, even as root.
        fs::create_dir(dir.join("stuck.img")).unwrap();
        assert!(clear_in(&dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_cover_that_is_looked_at_stays() {
        let dir = std::env::temp_dir().join(format!("rustify-cover-lru-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let age = |name: String, days: u32| {
            let file = fs::File::options().write(true).open(dir.join(name)).unwrap();
            file.set_modified(SystemTime::now() - DAY * days).unwrap()
        };
        for (url, days) in [("old", 9), ("older", 8), ("new", 7)] {
            store_at(&dir, url, b"cover", false);
            age(key(url), days)
        }
        for (name, days) in [("a.img.tmp-1", 2), ("b.img.tmp-2", 0)] {
            fs::write(dir.join(name), b"half").unwrap();
            age(name.into(), days)
        }
        assert!(load_at(&dir, "old").is_some());
        prune_at(&dir, 12);
        assert_eq!(["old", "older", "new"].map(|u| load_at(&dir, u).is_some()), [true, false, true]);
        assert_eq!(["a.img.tmp-1", "b.img.tmp-2"].map(|n| dir.join(n).exists()), [false, true]);
        let _ = fs::remove_dir_all(&dir);
    }
}
