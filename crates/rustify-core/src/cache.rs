//! On-disk cache for decrypted Ogg audio files.

use crate::error::SpotifyError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

const DEFAULT_MAX_BYTES: u64 = 512 * 1024 * 1024;
/// Unfinished files that were not written to for this long belong to a download
/// that was cut off by a crash or a kill.
const STALE_TMP: Duration = Duration::from_secs(60 * 60);

#[derive(Clone, Debug)]
pub struct AudioCache {
    dir: PathBuf,
    max_bytes: u64,
}

impl AudioCache {
    /// Default cache directory: `%LOCALAPPDATA%\rustify\cache\audio`
    /// (or `$RUSTIFY_CACHE/audio` when set).
    pub fn default_dir() -> Self {
        let base = if let Ok(p) = std::env::var("RUSTIFY_CACHE") {
            PathBuf::from(p)
        } else {
            crate::user_data::data_dir().join("cache")
        };
        Self {
            dir: base.join("audio"),
            max_bytes: DEFAULT_MAX_BYTES,
        }
    }

    pub fn new(dir: impl Into<PathBuf>, max_bytes: u64) -> Self {
        Self {
            dir: dir.into(),
            max_bytes,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    fn key(uri: &str) -> String {
        let raw = uri.strip_prefix("spotify:track:").unwrap_or(uri);
        let clean: String = raw
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        format!("{clean}.{}", crate::spclient::audio_quality().cache_tag())
    }

    fn data_path(&self, uri: &str) -> PathBuf {
        self.dir.join(format!("{}.ogg", Self::key(uri)))
    }

    fn format_path(&self, uri: &str) -> PathBuf {
        self.dir.join(format!("{}.fmt", Self::key(uri)))
    }

    /// Keep a handle to the same file even if the cache is pruned during playback.
    pub fn open(&self, uri: &str) -> Option<(u32, fs::File)> {
        let file = fs::File::open(self.data_path(uri)).ok()?;
        if file.metadata().ok()?.len() < 64 {
            return None;
        }
        let format = fs::read_to_string(self.format_path(uri))
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(1);
        Some((format, file))
    }

    pub fn get(&self, uri: &str) -> Option<(u32, Vec<u8>)> {
        use std::io::Read;
        let (format, mut file) = self.open(uri)?;
        let mut data = Vec::new();
        file.read_to_end(&mut data).ok()?;
        Some((format, data))
    }

    /// Writes the decrypted file atomically and prunes old entries above the
    /// configured cache limit.
    pub fn put(&self, uri: &str, format: u32, data: &[u8]) -> Result<(), SpotifyError> {
        if data.len() < 64 {
            return Ok(());
        }
        let entry = self.begin(uri, format)?;
        std::io::Write::write_all(&mut &entry.file, data)?;
        entry.commit()
    }

    /// Starts an entry that is filled while it is being played. It only shows
    /// up in the cache after [`CacheEntry::commit`].
    pub fn begin(&self, uri: &str, format: u32) -> Result<CacheEntry, SpotifyError> {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(&self.dir)?;
        let data = self.data_path(uri);
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let tmp = data.with_extension(format!("{}-{serial}.tmp", std::process::id()));
        let file = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&tmp)?;
        Ok(CacheEntry {
            cache: self.clone(),
            file,
            tmp,
            data,
            info: self.format_path(uri),
            format,
        })
    }

    /// Marks an entry as just used, so pruning drops the ones that were not
    /// played for the longest time first.
    pub fn touch(&self, uri: &str) {
        if let Ok(file) = fs::File::options().append(true).open(self.data_path(uri)) {
            let _ = file.set_modified(SystemTime::now());
        }
    }

    pub fn remove(&self, uri: &str) {
        let _ = fs::remove_file(self.data_path(uri));
        let _ = fs::remove_file(self.format_path(uri));
    }

    fn prune(&self) {
        let mut entries: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        let Ok(read) = fs::read_dir(&self.dir) else {
            return;
        };
        let mut total = 0u64;
        for entry in read.flatten() {
            let path = entry.path();
            let kind = path.extension().and_then(|e| e.to_str());
            if !matches!(kind, Some("ogg" | "tmp")) {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if kind == Some("tmp") {
                if modified.elapsed().is_ok_and(|age| age > STALE_TMP) {
                    let _ = fs::remove_file(&path);
                }
                continue;
            }
            total = total.saturating_add(meta.len());
            entries.push((modified, meta.len(), path));
        }
        if total <= self.max_bytes {
            return;
        }
        entries.sort_by_key(|(t, _, _)| *t);
        for (_, len, path) in entries {
            if total <= self.max_bytes {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
                let fmt = path.with_extension("fmt");
                let _ = fs::remove_file(fmt);
            }
        }
    }
}

/// A cache file being written. Dropping it without a commit deletes it.
pub struct CacheEntry {
    cache: AudioCache,
    file: fs::File,
    tmp: PathBuf,
    data: PathBuf,
    info: PathBuf,
    format: u32,
}

impl CacheEntry {
    /// Another handle to the unfinished file. It stays valid after the commit.
    pub fn file(&self) -> std::io::Result<fs::File> {
        self.file.try_clone()
    }

    pub fn commit(self) -> Result<(), SpotifyError> {
        // The format goes first: a crash in between leaves a harmless note, not
        // audio labelled with the wrong format.
        let info = self.tmp.with_extension("fmt.tmp");
        fs::write(&info, self.format.to_string())?;
        fs::rename(&info, &self.info)?;
        fs::rename(&self.tmp, &self.data)?;
        self.cache.prune();
        Ok(())
    }
}

impl Drop for CacheEntry {
    fn drop(&mut self) {
        // Already renamed after a commit, and the name is never reused.
        let _ = fs::remove_file(&self.tmp);
    }
}

#[allow(dead_code)]
pub fn cache_age(path: &Path) -> Option<Duration> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    modified.elapsed().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_prune() {
        let dir = std::env::temp_dir().join(format!(
            "rustify-cache-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        let cache = AudioCache::new(&dir, 1024);
        let uri = "spotify:track:abc123";
        let data = vec![7u8; 512];
        cache.put(uri, 1, &data).unwrap();
        assert_eq!(cache.get(uri).map(|(f, d)| (f, d.len())), Some((1, 512)));
        let (_, mut reader) = cache.open(uri).unwrap();
        cache.remove(uri);
        assert!(cache.open(uri).is_none());
        let mut read = Vec::new();
        std::io::Read::read_to_end(&mut reader, &mut read).unwrap();
        assert_eq!(read, data);
        drop(reader);
        let _ = fs::remove_dir_all(&dir);
    }

    fn temp_cache(name: &str, max_bytes: u64) -> AudioCache {
        let dir = std::env::temp_dir().join(format!("rustify-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        AudioCache::new(&dir, max_bytes)
    }

    fn age(path: &Path, secs: u64) {
        let file = fs::File::options().append(true).open(path).unwrap();
        file.set_modified(SystemTime::now() - Duration::from_secs(secs))
            .unwrap();
    }

    #[test]
    fn pruning_drops_the_least_recently_played_entry() {
        let cache = temp_cache("lru", 1000);
        for (i, uri) in ["a", "b"].into_iter().enumerate() {
            cache.put(uri, 1, &[1; 400]).unwrap();
            age(&cache.data_path(uri), 100 - i as u64 * 10);
        }
        // "a" was written first but played last.
        cache.touch("a");
        cache.put("c", 1, &[1; 400]).unwrap();
        assert!(cache.open("a").is_some() && cache.open("c").is_some());
        assert!(cache.open("b").is_none() && !cache.format_path("b").exists());
        let _ = fs::remove_dir_all(cache.dir());
    }

    #[test]
    fn unfinished_entries_stay_hidden_and_get_cleaned_up() {
        let cache = temp_cache("begin", 1000);
        let entry = cache.begin("a", 22).unwrap();
        assert!(cache.open("a").is_none());
        let file = entry.file().unwrap();
        std::io::Write::write_all(&mut &file, &[5; 100]).unwrap();
        entry.commit().unwrap();
        assert_eq!(cache.get("a"), Some((22, vec![5; 100])));

        // An abandoned download leaves nothing, a killed one is removed later.
        drop(cache.begin("b", 1).unwrap());
        let old = cache.dir().join("killed.auto.1-1.tmp");
        let new = cache.dir().join("active.auto.1-2.tmp");
        fs::write(&old, [0; 5]).unwrap();
        fs::write(&new, [0; 5]).unwrap();
        age(&old, 2 * 60 * 60);
        cache.put("c", 1, &[1; 100]).unwrap();
        assert!(!old.exists() && new.exists());
        assert_eq!(fs::read_dir(cache.dir()).unwrap().count(), 5);
        let _ = fs::remove_dir_all(cache.dir());
    }
}
