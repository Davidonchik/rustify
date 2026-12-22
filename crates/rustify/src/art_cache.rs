//! Covers on disk, as downloaded. Spotify names an image after its content, so
//! an address never changes its picture and a stored file never goes stale.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        OnceLock,
    },
    time::SystemTime,
};

const MAX_BYTES: u64 = 96 * 1024 * 1024;
/// Written bytes between two checks of the total size.
const CHECK_EVERY: u64 = 8 * 1024 * 1024;

pub struct ArtCache {
    dir: PathBuf,
    max: u64,
    unchecked: AtomicU64,
}

/// The cache next to the audio one.
pub fn shared() -> &'static ArtCache {
    static CACHE: OnceLock<ArtCache> = OnceLock::new();
    CACHE.get_or_init(|| {
        let audio = rustify_core::AudioCache::default_dir();
        ArtCache::new(audio.dir().with_file_name("covers"), MAX_BYTES)
    })
}

impl ArtCache {
    pub fn new(dir: PathBuf, max: u64) -> Self {
        Self {
            dir,
            max,
            // The first write of a session checks what earlier ones left.
            unchecked: AtomicU64::new(CHECK_EVERY),
        }
    }

    /// File name for an address, or `None` if it must not be stored: only
    /// Spotify's own image servers name pictures after their content.
    fn path(&self, url: &str) -> Option<PathBuf> {
        let rest = url.strip_prefix("https://")?;
        let (host, path) = rest.split_once('/')?;
        let spotify = host.ends_with(".scdn.co") || host.ends_with(".spotifycdn.com");
        // Upper case would clash on file systems that ignore case.
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "/-_.".contains(c);
        (spotify && !path.is_empty() && rest.len() < 180 && rest.chars().all(plain))
            .then(|| self.dir.join(format!("{}.img", rest.replace('/', "+"))))
    }

    pub fn get(&self, url: &str) -> Option<Vec<u8>> {
        let path = self.path(url)?;
        let data = fs::read(&path).ok()?;
        // Pruning goes by age; a cover that is still in use stays young.
        let old = fs::metadata(&path)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age.as_secs() > 24 * 60 * 60));
        if old {
            if let Ok(file) = fs::File::options().append(true).open(&path) {
                let _ = file.set_modified(SystemTime::now());
            }
        }
        Some(data)
    }

    pub fn put(&self, url: &str, data: &[u8]) {
        static SERIAL: AtomicU64 = AtomicU64::new(0);
        let Some(path) = self.path(url) else { return };
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        let tmp = self
            .dir
            .join(format!("{}-{serial}.tmp", std::process::id()));
        let saved = fs::create_dir_all(&self.dir)
            .and_then(|_| fs::write(&tmp, data))
            .and_then(|_| fs::rename(&tmp, &path));
        if saved.is_err() {
            let _ = fs::remove_file(&tmp);
            return;
        }
        let len = data.len() as u64;
        if self.unchecked.fetch_add(len, Ordering::Relaxed) + len >= CHECK_EVERY {
            self.unchecked.store(0, Ordering::Relaxed);
            self.prune();
        }
    }

    pub fn remove(&self, url: &str) {
        if let Some(path) = self.path(url) {
            let _ = fs::remove_file(path);
        }
    }

    fn files(&self) -> io::Result<Vec<(SystemTime, u64, PathBuf)>> {
        if !self.dir.is_dir() {
            return Ok(Vec::new());
        }
        let ours = |p: &Path| p.extension().is_some_and(|e| e == "img" || e == "tmp");
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            // Another thread may have removed it meanwhile.
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_file() && ours(&entry.path()) {
                let at = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                files.push((at, meta.len(), entry.path()));
            }
        }
        Ok(files)
    }

    fn prune(&self) {
        let Ok(mut files) = self.files() else { return };
        let mut total: u64 = files.iter().map(|f| f.1).sum();
        files.sort();
        for (_, len, path) in files {
            if total <= self.max {
                break;
            }
            if fs::remove_file(path).is_ok() {
                total -= len;
            }
        }
    }

    pub fn size(&self) -> io::Result<u64> {
        Ok(self.files()?.iter().map(|f| f.1).sum())
    }

    pub fn clear(&self) -> io::Result<()> {
        for (_, _, path) in self.files()? {
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn cache(name: &str, max: u64) -> ArtCache {
        let dir = std::env::temp_dir().join(format!("rustify-art-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        ArtCache::new(dir, max)
    }

    #[test]
    fn stores_spotify_covers_only() {
        let cache = cache("urls", 1 << 20);
        let cover = "https://i.scdn.co/image/ab67616d00004851a0b1";
        assert!(cache.get(cover).is_none());
        cache.put(cover, b"cover");
        assert_eq!(cache.get(cover).unwrap(), b"cover");
        assert_eq!(cache.size().unwrap(), 5);
        for url in [
            "http://i.scdn.co/image/ab",
            "https://i.scdn.co/image/ab?size=1",
            "https://i.scdn.co/image/AB",
            "https://i.scdn.co/",
            "https://example.com/image/ab",
            "https://evilscdn.co/image/ab",
            "https://i.scdn.co\\..\\x",
        ] {
            assert!(cache.path(url).is_none(), "{url}");
        }
        // Every accepted name stays inside the directory.
        let odd = cache.path("https://i.scdn.co/../../x").unwrap();
        assert_eq!(odd.parent().unwrap(), cache.dir);
        cache.remove(cover);
        assert!(cache.get(cover).is_none());
        let _ = fs::remove_dir_all(&cache.dir);
    }

    #[test]
    fn drops_the_oldest_covers_when_full() {
        let cache = cache("prune", 250);
        let url = |i: u32| format!("https://i.scdn.co/image/{i}");
        for i in 0..3 {
            cache.put(&url(i), &[0; 100]);
            let file = fs::File::options()
                .append(true)
                .open(cache.path(&url(i)).unwrap())
                .unwrap();
            let age = Duration::from_secs(1000 - 100 * i as u64);
            file.set_modified(SystemTime::now() - age).unwrap();
        }
        cache.prune();
        assert!(cache.get(&url(0)).is_none());
        assert!(cache.get(&url(1)).is_some() && cache.get(&url(2)).is_some());
        cache.clear().unwrap();
        assert_eq!(cache.size().unwrap(), 0);
        let _ = fs::remove_dir_all(&cache.dir);
    }
}
