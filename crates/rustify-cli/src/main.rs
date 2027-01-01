use rustify_audio::{decode_audio, DecodedAudio};
use rustify_core::playplay::PlayPlayEngine;
use rustify_core::{ApiClient, AuthSession, Pathfinder, SpClient};
use rustify_proto::graphql;

mod online;

fn usage() -> ! {
    eprintln!(
        "usage:\n  rustify-cli --license\n  rustify-cli login-device [scope]\n  rustify-cli login-status\n  rustify-cli logout\n  rustify-cli whoami\n  rustify-cli profile\n  rustify-cli mix <spotify:track:id>\n  rustify-cli lyrics <track-uri>\n  rustify-cli canvas <track-uri> [out.mp4]\n  rustify-cli recents [limit]\n  rustify-cli playlist <id|spotify:playlist:...>\n  rustify-cli playlist-full <playlist-uri>\n  rustify-cli liked\n  rustify-cli track <spotify:track:...>\n  rustify-cli episode <spotify:episode:...>\n  rustify-cli show <spotify:show:...> [limit]\n  rustify-cli search <query>\n  rustify-cli home [facet]\n  rustify-cli browse\n  rustify-cli album <spotify:album:...>\n  rustify-cli artist <spotify:artist:...>\n  rustify-cli library\n  rustify-cli like <uri>...\n  rustify-cli unlike <uri>...\n  rustify-cli in-library <uri>...\n  rustify-cli follow <username>...\n  rustify-cli unfollow <username>...\n  rustify-cli following <user-uri>...\n  rustify-cli library-full\n  rustify-cli playlist-create <name>\n  rustify-cli playlist-delete <playlist-uri>\n  rustify-cli playlist-rename <playlist-uri> <name>\n  rustify-cli playlist-add <playlist-uri> <item-uri>... [--top]\n  rustify-cli playlist-remove <playlist-uri> <track-uri>\n  rustify-cli playlist-move <playlist-uri> <uid> <top|bottom>\n  rustify-cli playlist-public <playlist-uri> <true|false>\n  rustify-cli folder-create <name>\n  rustify-cli folder-rename <folder-uri> <name>\n  rustify-cli folder-delete <folder-uri>\n  rustify-cli discord-test <details> <state> [seconds]\n  rustify-cli stream-test <track-or-episode-uri> [seconds] [seek_ms]\n  rustify-cli local-scan <folder>...\n  rustify-cli local-list\n  rustify-cli decode-any <audio-file>\n  rustify-cli player-test <track-or-playlist-uri> [seconds] [seek_ms]\n  rustify-cli query <operationName> [variables-json]\n  rustify-cli queries [filter]\n  rustify-cli audio <track-uri> [out.ogg]\n  rustify-cli play <track-uri> [seconds]\n  rustify-cli play-file <in.ogg> [seconds]\n  rustify-cli decrypt-file <encrypted> <license-response> <out>\n  rustify-cli decode-ogg <in.ogg> [out.wav]"
    );
    std::process::exit(2);
}

fn playlist_visibility(value: Option<&str>) -> Option<bool> {
    value?.parse().ok()
}

#[test]
fn playlist_visibility_must_be_explicit() {
    assert_eq!(playlist_visibility(Some("true")), Some(true));
    assert_eq!(playlist_visibility(Some("false")), Some(false));
    assert_eq!(playlist_visibility(None), None);
    assert_eq!(playlist_visibility(Some("flase")), None);
}

fn write_wav(path: &str, audio: &DecodedAudio) -> std::io::Result<()> {
    use std::io::Write;
    let channels = audio.channels.max(1);
    let sample_rate = audio.sample_rate;
    let data_len = (audio.samples.len() * 2) as u32;
    let mut out = std::fs::File::create(path)?;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + data_len).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&channels.to_le_bytes())?;
    out.write_all(&sample_rate.to_le_bytes())?;
    let byte_rate = sample_rate * channels as u32 * 2;
    out.write_all(&byte_rate.to_le_bytes())?;
    out.write_all(&(channels * 2).to_le_bytes())?;
    out.write_all(&16u16.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&data_len.to_le_bytes())?;
    for &s in &audio.samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.write_all(&v.to_le_bytes())?;
    }
    Ok(())
}

async fn fetch_decrypted_ogg(
    sp: &SpClient,
    uri: &str,
) -> Result<(u32, Vec<u8>), rustify_core::SpotifyError> {
    sp.fetch_decrypted_ogg(uri).await
}

fn play_ogg_bytes(data: &[u8], seconds: f64) -> Result<(), std::io::Error> {
    let audio = decode_audio(data).map_err(std::io::Error::other)?;
    println!(
        "decoded sample_rate={} channels={} frames={} duration_ms={}",
        audio.sample_rate,
        audio.channels,
        audio.frames(),
        audio.duration_ms()
    );
    let player =
        rustify_audio::Player::play(&audio.samples, audio.sample_rate, audio.channels)
            .map_err(std::io::Error::other)?;
    if seconds > 0.0 {
        std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
        println!(
            "played position_ms={} total_ms={} finished={}",
            player.position_ms(),
            player.total_ms(),
            player.is_finished()
        );
        return Ok(());
    }
    while !player.is_finished() {
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    println!("finished position_ms={}", player.position_ms());
    Ok(())
}

fn move_position(value: Option<&str>) -> Option<rustify_core::actions::PlaylistPosition> {
    use rustify_core::actions::PlaylistPosition;
    match value? {
        "top" => Some(PlaylistPosition::Top),
        "bottom" => Some(PlaylistPosition::Bottom),
        _ => None,
    }
}

#[test]
fn playlist_moves_need_a_destination() {
    use rustify_core::actions::PlaylistPosition;
    assert!(matches!(move_position(Some("top")), Some(PlaylistPosition::Top)));
    assert!(matches!(move_position(Some("bottom")), Some(PlaylistPosition::Bottom)));
    assert!(move_position(None).is_none());
    assert!(move_position(Some("tpo")).is_none());
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    use rustify_core::licensing as terms;
    if args.first().is_some_and(|s| s == "--license") {
        for (name, body) in terms::DOCUMENTS {
            println!("\n--- {name} ---\n{body}");
        }
        return;
    }
    if args.is_empty() {
        usage();
    }
    if args[0] == "discord-test" {
        use rustify_core::discord;
        let details = args.get(1).map(String::as_str).unwrap_or("Rustify");
        let state = args.get(2).map(String::as_str).unwrap_or("Test activity");
        let secs = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(2);
        let client_id = discord::configured_client_id().expect("Discord application ID");
        let presence = discord::spawn_with_client_id(&client_id, discord::configured_asset());
        presence.set(discord::DiscordActivity::now(details, state));
        let until = std::time::Instant::now() + std::time::Duration::from_secs(8);
        while !presence.connected() {
            if std::time::Instant::now() >= until {
                presence.clear();
                eprintln!("Discord did not acknowledge the activity for {client_id}");
                std::process::exit(1);
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        println!("Discord accepted the activity for {client_id}");
        std::thread::sleep(std::time::Duration::from_secs(secs));
        presence.clear();
        std::thread::sleep(std::time::Duration::from_millis(300));
        return;
    }
    if args[0] == "queries" {
        let filter = args.get(1).map(|s| s.to_lowercase()).unwrap_or_default();
        for d in graphql::DEFS {
            if filter.is_empty() || d.name.to_lowercase().contains(&filter) {
                println!("{}\t{}\t{}", d.name, d.op, d.hash);
            }
        }
        return;
    }

    if args[0] == "decode-ogg" {
        if args.len() < 2 {
            usage();
        }
        let data = match std::fs::read(&args[1]) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("read: {e}");
                std::process::exit(1);
            }
        };
        match decode_audio(&data) {
            Ok(audio) => {
                println!(
                    "sample_rate={} channels={} frames={} duration_ms={}",
                    audio.sample_rate,
                    audio.channels,
                    audio.frames(),
                    audio.duration_ms()
                );
                if let Some(out) = args.get(2) {
                    if let Err(e) = write_wav(out, &audio) {
                        eprintln!("wav: {e}");
                        std::process::exit(1);
                    }
                    println!("wrote wav {out}");
                }
            }
            Err(e) => {
                eprintln!("decode error: {e}");
                std::process::exit(1);
            }
        }
        return;
    }

    if args[0] == "decrypt-file" {
        if args.len() < 4 {
            usage();
        }
        let result: Result<(), Box<dyn std::error::Error>> = (|| {
            let mut data = std::fs::read(&args[1])?;
            let license = std::fs::read(&args[2])?;
            let mut engine = PlayPlayEngine::new()?;
            let key = engine.derive(&license)?;
            engine.init_cipher(&key)?;
            let total = data.len();
            engine.decrypt(0, &mut data)?;
            std::fs::write(&args[3], &data)?;
            println!(
                "decrypted {} bytes -> {} (magic {:02x?})",
                total,
                args[3],
                &data[..data.len().min(16)]
            );
            Ok(())
        })();
        if let Err(e) = result {
            eprintln!("error: {e}");
            std::process::exit(1);
        }
        return;
    }

    if args[0] == "logout" {
        match rustify_core::login::logout() {
            Ok(()) => {
                println!("Device-login session removed (dbrts untouched).");
                return;
            }
            Err(e) => {
                eprintln!("logout error: {e}");
                std::process::exit(1);
            }
        }
    }

    if args[0] == "login-status" {
        match rustify_core::login::load_stored_session() {
            None => {
                println!("stored session: none (device login not approved yet)");
                return;
            }
            Some(s) => {
                println!(
                    "stored session: refresh_len={} scope={} username_present={}",
                    s.refresh_token.len(),
                    s.scope.as_deref().unwrap_or(""),
                    s.username.is_some()
                );
                match rustify_core::login::refresh_stored_session().await {
                    Ok(info) => println!(
                        "refresh_stored: ok expires_in={} rotated={} (persisted)",
                        info.expires_in,
                        info.rotated
                    ),
                    Err(e) => println!("refresh_stored: error {e}"),
                }
                return;
            }
        }
    }

    if args[0] == "login-device" {
        let scope = args
            .get(1)
            .map(String::as_str)
            .unwrap_or(rustify_core::login::DEFAULT_SCOPES);
        let shown = std::cell::Cell::new(false);
        match rustify_core::await_device_login(scope, |code, status| {
            if status == "pending" && !shown.get() {
                shown.set(true);
                eprintln!(
                    "Open {} and enter code {} (or open {}). Waiting for approval...",
                    code.verification_uri, code.user_code, code.verification_uri_complete
                );
            }
        })
        .await
        {
            Ok(_) => {
                println!("Login complete; session stored locally.");
                return;
            }
            Err(e) => {
                eprintln!("login error: {e}");
                std::process::exit(1);
            }
        }
    }

    let result: Result<(), rustify_core::SpotifyError> = match args[0].as_str() {
        "local-scan" => {
            // They are saved, so they have to mean the same from any other folder.
            let folders: Vec<std::path::PathBuf> = args[1..]
                .iter()
                .map(|path| {
                    let full = std::path::absolute(path).unwrap_or_else(|_| path.into());
                    let up = full.components().any(|c| c == std::path::Component::ParentDir);
                    if up { full.canonicalize().unwrap_or(full) } else { full }
                })
                .collect();
            if folders.is_empty() {
                usage();
            }
            let result: Result<(), rustify_core::SpotifyError> = (|| {
                let (files, missed) = rustify_core::local_files::scan_and_register(&folders)?;
                if let Some(e) = missed {
                    eprintln!("local-scan: not every folder could be read: {e}");
                }
                let mut prefs = rustify_core::user_data::load_preferences();
                for f in &folders {
                    if rustify_core::local_files::is_audio_file(f) && !f.is_dir() {
                        prefs.add_local_file(f);
                    } else {
                        prefs.add_local_folder(f.to_string_lossy().into_owned());
                    }
                }
                rustify_core::user_data::save_preferences(&prefs)?;
                println!("local-scan: registered {} file(s) total", files.len());
                for f in files.iter().take(5) {
                    println!(
                        "  {} — {} ({} ms) [{}]",
                        f.artist,
                        f.title,
                        f.duration_ms,
                        f.uri
                    );
                }
                Ok(())
            })();
            result
        }
        "local-list" => {
            let files = rustify_core::local_files::load_registry();
            println!("local files: {}", files.len());
            for f in files.iter().take(20) {
                println!(
                    "  {} — {} ({} ms) [{}]",
                    f.artist,
                    f.title,
                    f.duration_ms,
                    f.uri
                );
            }
            return;
        }
        "decode-any" => {
            let path = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let result: Result<(), rustify_core::SpotifyError> = (|| {
                let audio = rustify_audio::decode_file(std::path::Path::new(path))
                    .map_err(std::io::Error::other)?;
                println!(
                    "decoded sample_rate={} channels={} frames={} duration_ms={}",
                    audio.sample_rate,
                    audio.channels,
                    audio.frames(),
                    audio.duration_ms()
                );
                Ok(())
            })();
            result
        }
        "play-file" => {
            let path = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let seconds: f64 = args
                .get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0);
            let result: Result<(), rustify_core::SpotifyError> = (|| {
                let data = std::fs::read(path)?;
                play_ogg_bytes(&data, seconds)?;
                Ok(())
            })();
            result
        }
        _ => online::run(&args).await,
    };

    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}
