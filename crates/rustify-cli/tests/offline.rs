use std::process::Command;

#[test]
fn local_commands_work_without_a_spotify_session() {
    let dir = std::env::temp_dir().join(format!("rustify-cli-offline-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut wav = b"RIFF".to_vec();
    wav.extend(38u32.to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data");
    wav.extend(2u32.to_le_bytes());
    wav.extend([0, 0]);
    std::fs::write(dir.join("silent.wav"), wav).unwrap();
    for (args, expected) in [(vec!["local-list"], "local files: 0"), (vec!["decode-any", "silent.wav"], "frames=1")] {
        let output = Command::new(env!("CARGO_BIN_EXE_rustify-cli"))
            .args(args).current_dir(&dir)
            .env("HOME", &dir).env("XDG_DATA_HOME", &dir).env("LOCALAPPDATA", &dir)
            .env("SPOTIFY_DBRTS", dir.join("absent")).env_remove("SPOTIFY_ACCESS_TOKEN")
            .env_remove("SPOTIFY_TOKEN_FILE").output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        assert!(String::from_utf8_lossy(&output.stdout).contains(expected));
    }
    std::fs::remove_dir_all(dir).unwrap();
}
