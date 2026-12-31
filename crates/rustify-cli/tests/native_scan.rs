#![cfg(unix)]

use std::{ffi::OsStr, os::unix::ffi::OsStrExt, process::Command};

#[test]
fn scan_roots_keep_their_native_names() {
    let dir = std::env::temp_dir().join(format!("rustify-scan-paths-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let song = dir.join(OsStr::from_bytes(b"single-\xff.wav"));
    let folder = dir.join("music");
    std::fs::create_dir_all(&folder).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_rustify-cli"))
        .arg("local-scan").arg(&song).arg(&folder).current_dir(&dir)
        .env("HOME", &dir).env("XDG_DATA_HOME", &dir)
        .env("SPOTIFY_DBRTS", dir.join("absent")).env("SPOTIFY_ACCESS_TOKEN", "test")
        .output().unwrap();
    assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
    let base = if cfg!(target_os = "macos") { dir.join("Library/Application Support") } else { dir.clone() };
    let path = base.join("rustify/prefs.json");
    let prefs = rustify_core::user_data::load_preferences_from(&path);
    assert_eq!(prefs.local_files, [song]);
    assert_eq!(prefs.local_folders, [folder]);
    std::fs::remove_dir_all(dir).unwrap();
}
