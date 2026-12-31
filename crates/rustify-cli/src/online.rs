use super::*;

pub(super) async fn run(args: &[String]) -> Result<(), rustify_core::SpotifyError> {
    let session = match AuthSession::from_default().await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("auth: {e}");
            std::process::exit(1);
        }
    };
    let api = ApiClient::from_session(&session);

    match args[0].as_str() {
        "whoami" => {
            let result: Result<(), rustify_core::SpotifyError> = async {
                let token = session.token().await?;
                let found = rustify_core::login::fetch_current_username(&token).await;
                match found {
                    Some(name) => println!("profile: resolved len={}", name.len()),
                    None => println!("profile: not resolved"),
                }
                Ok(())
            }
            .await;
            result
        }
        "profile" => {
            let result: Result<(), rustify_core::SpotifyError> = async {
                let p = rustify_core::actions::load_profile(&api).await?;
                println!(
                    "profile: username_len={} display_len={} uri_len={} account_id={} avatar_sources={} color={:?}",
                    p.username.len(),
                    p.display_name.len(),
                    p.uri.len(),
                    p.account_id.is_some(),
                    p.avatar.sources.len(),
                    p.avatar_color
                );
                Ok(())
            }
            .await;
            result
        }
        "liked" => {
            let sp = SpClient::new(api.clone());
            let viewer = session.username();
            let result: Result<(), rustify_core::SpotifyError> = async {
                let t0 = std::time::Instant::now();
                let page =
                    rustify_core::catalog::load_liked_songs_for(&sp, &api, viewer.as_deref())
                        .await?;
                println!(
                    "liked songs: title={:?} uri={} tracks={}/{} owner={:?} art_sources={} total_ms={} time_ms={}",
                    page.title,
                    page.uri,
                    page.tracks.len(),
                    page.total_tracks,
                    page.owner,
                    page.art.sources.len(),
                    page.total_ms,
                    t0.elapsed().as_millis()
                );
                for (i, t) in page.tracks.iter().take(3).enumerate() {
                    println!("  {}. {} — {} ({} ms)", i + 1, t.title, t.artist_names, t.duration_ms);
                }
                Ok(())
            }
            .await;
            result
        }
        "lyrics" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let result: Result<(), rustify_core::SpotifyError> = async {
                let l = rustify_core::lyrics::load_lyrics(&api, uri).await?;
                println!(
                    "lyrics: sync_type={} lines={} from={:?} provider={:?} language={:?} rtl={}",
                    l.sync_type,
                    l.lines.len(),
                    l.provider_display_name,
                    l.provider,
                    l.language,
                    l.is_rtl
                );
                for line in &l.lines {
                    let last = line.syllables.last().map_or(String::new(), |s| format!(" ({} words, last at {}ms)", line.syllables.len(), s.start_ms));
                    println!("  {}ms: {}{last}", line.start_ms, line.words);
                }
                Ok(())
            }
            .await;
            result
        }
        "mix" => {
            let uri = args.get(1).cloned().unwrap_or_else(|| usage());
            let sp = SpClient::new(api.clone());
            let result: Result<(), rustify_core::SpotifyError> = async {
                println!("tempo: {:?}", sp.tempos(std::slice::from_ref(&uri)).await?.get(&uri));
                let grid = sp.grid(&uri).await?;
                let bars: Vec<_> = grid.beats.iter().filter(|b| b.1).map(|b| b.0).collect();
                println!("beats: {} in {} bars, which begin at {:?} ms ... {:?} ms", grid.beats.len(), bars.len(), &bars[..bars.len().min(4)], bars.last());
                println!("waveform: {} steps, loudest {:?}", grid.wave.len(), grid.wave.iter().flatten().max());
                Ok(())
            }
            .await;
            result
        }
        "canvas" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let out = args.get(2).map(String::as_str);
            let pf = Pathfinder::new(api.clone());
            let result: Result<(), rustify_core::SpotifyError> = async {
                match rustify_core::canvas::load_canvas(&pf, uri).await? {
                    None => println!("canvas: none"),
                    Some(info) => {
                        println!(
                            "canvas: kind={} uri={} file_id={:?} url={:?}",
                            info.kind, info.uri, info.file_id, info.url
                        );
                        if let Some(path) = out {
                            let bytes = rustify_core::canvas::download_canvas(&api, &info).await?;
                            std::fs::write(path, &bytes)?;
                            println!("saved canvas {} bytes -> {}", bytes.len(), path);
                        }
                    }
                }
                Ok(())
            }
            .await;
            result
        }
        "recents" => {
            let limit: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(10);
            let pf = Pathfinder::new(api);
            let result: Result<(), rustify_core::SpotifyError> = async {
                let page = rustify_core::catalog::load_recents(&pf, 0, limit).await?;
                println!(
                    "recents: items={} total={} next_offset={:?}",
                    page.items.len(),
                    page.total_count,
                    page.next_offset
                );
                for it in page.items.iter().take(5) {
                    println!(
                        "  {:?} {} — {} [{}] art={}",
                        it.kind,
                        it.title,
                        it.subtitle,
                        it.added_at,
                        it.art.sources.len()
                    );
                }
                Ok(())
            }
            .await;
            result
        }
        "episode" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let pf = Pathfinder::new(api);
            let result: Result<(), rustify_core::SpotifyError> = async {
                let ep = rustify_core::podcast::load_episode(&pf, uri).await?;
                println!(
                    "episode: name={:?} duration_ms={} show={:?} show_uri={} playable={} media_types={:?} video={} art={}",
                    ep.name,
                    ep.duration_ms,
                    ep.show_name,
                    ep.show_uri,
                    ep.playable,
                    ep.media_types,
                    ep.is_video,
                    ep.art.sources.len()
                );
                Ok(())
            }
            .await;
            result
        }
        "show" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let limit: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(5);
            let pf = Pathfinder::new(api);
            let result: Result<(), rustify_core::SpotifyError> = async {
                let page = rustify_core::podcast::load_show(&pf, uri, 0, limit).await?;
                println!(
                    "show: name={:?} publisher={:?} type={} media={} audiobook={} episodes={}/{:?} next={:?}",
                    page.show.name,
                    page.show.publisher,
                    if page.show.is_audiobook { "audiobook" } else { "podcast" },
                    page.show.media_type,
                    page.show.is_audiobook,
                    page.episodes.len(),
                    page.total_episodes,
                    page.next_offset
                );
                for ep in page.episodes.iter().take(3) {
                    println!("  {} ({} ms) video={} playable={}", ep.name, ep.duration_ms, ep.is_video, ep.playable);
                }
                Ok(())
            }
            .await;
            result
        }
        "stream-test" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let secs: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
            let seek_ms: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            let sp = SpClient::new(api.clone());
            let pf = Pathfinder::new(api.clone());
            let result: Result<(), rustify_core::SpotifyError> = async {
                let duration_hint = if uri.starts_with("spotify:episode:") {
                    rustify_core::podcast::load_episode(&pf, uri).await?.duration_ms
                } else if uri.starts_with("spotify:track:") {
                    rustify_core::catalog::load_track(&pf, uri).await?.duration_ms
                } else {
                    0
                };
                let (format, data) = sp.fetch_decrypted_ogg_cached(&uri, None).await?;
                println!(
                    "stream-test: format={} bytes={} duration_hint_ms={}",
                    format,
                    data.len(),
                    duration_hint
                );
                let player = rustify_audio::Player::play_stream(data, duration_hint)
                    .map_err(std::io::Error::other)?;
                std::thread::sleep(std::time::Duration::from_millis(700));
                if seek_ms > 0 {
                    player.seek_ms(seek_ms).map_err(std::io::Error::other)?;
                    std::thread::sleep(std::time::Duration::from_millis(500));
                }
                std::thread::sleep(std::time::Duration::from_secs(secs));
                println!(
                    "stream state: position_ms={} total_ms={} finished={}",
                    player.position_ms(),
                    player.total_ms(),
                    player.is_finished()
                );
                Ok(())
            }
            .await;
            result
        }
        "playlist-mix" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let sp = SpClient::new(api.clone());
            let result: Result<(), rustify_core::SpotifyError> = async {
                let mix = sp.playlist_mix(uri).await?;
                println!("playlist-mix: mixed={} transitions={}", mix.mixed, mix.transitions.len());
                for t in mix.transitions.iter().take(10) {
                    println!("  {} -> {} start={:?} bars={}", t.from, t.to, t.transition.start_ms, t.transition.bars);
                }
                Ok(())
            }
            .await;
            result
        }
        "playlist-full" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let sp = SpClient::new(api.clone());
            let viewer = session.username();
            let result: Result<(), rustify_core::SpotifyError> = async {
                let t0 = std::time::Instant::now();
                let page = rustify_core::catalog::load_playlist_for(
                    &sp,
                    &api,
                    uri,
                    viewer.as_deref(),
                )
                .await?;
                println!(
                    "playlist-full: title={:?} uri={} tracks={}/{} uids={} owner={:?} art_sources={} total_ms={} time_ms={}",
                    page.title,
                    page.uri,
                    page.tracks.len(),
                    page.total_tracks,
                    page.uids.len(),
                    page.owner,
                    page.art.sources.len(),
                    page.total_ms,
                    t0.elapsed().as_millis()
                );
                if !page.uids.is_empty() {
                    let sample: Vec<String> = page
                        .uids
                        .iter()
                        .take(3)
                        .enumerate()
                        .map(|(i, u)| format!("{i}:{u}"))
                        .collect();
                    println!("uids[0..3]: {}", sample.join(" "));
                }
                Ok(())
            }
            .await;
            result
        }
        "like" | "unlike" | "in-library" => {
            let uris: Vec<String> = args[1..].to_vec();
            if uris.is_empty() {
                usage();
            }
            let result: Result<(), rustify_core::SpotifyError> = async {
                match args[0].as_str() {
                    "like" => {
                        rustify_core::actions::like_tracks(&api, &uris).await?;
                        println!("liked {} item(s)", uris.len());
                    }
                    "unlike" => {
                        rustify_core::actions::unlike_tracks(&api, &uris).await?;
                        println!("unliked {} item(s)", uris.len());
                    }
                    _ => {
                        let res = rustify_core::actions::are_in_library(&api, &uris).await?;
                        for (u, saved) in res {
                            println!("{} saved={}", u, saved);
                        }
                    }
                }
                Ok(())
            }
            .await;
            result
        }
        "follow" | "unfollow" => {
            let users: Vec<String> = args[1..].to_vec();
            if users.is_empty() {
                usage();
            }
            let result: Result<(), rustify_core::SpotifyError> = async {
                if args[0] == "follow" {
                    rustify_core::actions::follow_users(&api, &users).await?;
                    println!("followed {} user(s)", users.len());
                } else {
                    rustify_core::actions::unfollow_users(&api, &users).await?;
                    println!("unfollowed {} user(s)", users.len());
                }
                Ok(())
            }
            .await;
            result
        }
        "playlist-create" => {
            let name = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let username = session.username().unwrap_or_default();
            let result: Result<(), rustify_core::SpotifyError> = async {
                let uri = rustify_core::actions::create_playlist(
                    &api,
                    &username,
                    name,
                    rustify_core::actions::RootlistPosition::Top,
                )
                .await?;
                println!("created {}", uri);
                Ok(())
            }
            .await;
            result
        }
        "playlist-delete" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let username = session.username().unwrap_or_default();
            let result: Result<(), rustify_core::SpotifyError> = async {
                rustify_core::actions::delete_playlist(&api, &username, uri).await?;
                println!("deleted {}", uri);
                Ok(())
            }
            .await;
            result
        }
        "playlist-rename" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let name = args.get(2).map(String::as_str).unwrap_or_else(|| usage());
            let result: Result<(), rustify_core::SpotifyError> = async {
                rustify_core::actions::update_playlist_metadata(
                    &api,
                    uri,
                    rustify_core::actions::PlaylistMetadataUpdate {
                        name: Some(name),
                        ..Default::default()
                    },
                )
                .await?;
                println!("renamed {}", uri);
                Ok(())
            }
            .await;
            result
        }
        "playlist-add" => {
            let playlist = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let mut items: Vec<String> = args[2..].to_vec();
            let top = items.last().map(|s| s == "--top").unwrap_or(false);
            if top {
                items.pop();
            }
            if items.is_empty() {
                usage();
            }
            let pos = if top {
                rustify_core::actions::PlaylistPosition::Top
            } else {
                rustify_core::actions::PlaylistPosition::Bottom
            };
            let result: Result<(), rustify_core::SpotifyError> = async {
                rustify_core::actions::add_to_playlist(&api, playlist, &items, pos, None).await?;
                println!("added {} item(s) to {}", items.len(), playlist);
                Ok(())
            }
            .await;
            result
        }
        "playlist-remove" => {
            let playlist = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let track = args.get(2).map(String::as_str).unwrap_or_else(|| usage());
            let result: Result<(), rustify_core::SpotifyError> = async {
                let n = rustify_core::actions::remove_track_from_playlist(&api, playlist, track)
                    .await?;
                println!("removed {} item(s) from {}", n, playlist);
                Ok(())
            }
            .await;
            result
        }
        "playlist-move" => {
            let playlist = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let uid = args.get(2).map(String::as_str).unwrap_or_else(|| usage());
            let pos = move_position(args.get(3).map(String::as_str)).unwrap_or_else(|| usage());
            let result: Result<(), rustify_core::SpotifyError> = async {
                rustify_core::actions::move_playlist_items(
                    &api,
                    playlist,
                    &[uid.to_string()],
                    pos,
                )
                .await?;
                println!("moved uid in {}", playlist);
                Ok(())
            }
            .await;
            result
        }
        "playlist-public" => {
            let playlist = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let public = playlist_visibility(args.get(2).map(String::as_str)).unwrap_or_else(|| usage());
            let username = session.username().unwrap_or_default();
            let result: Result<(), rustify_core::SpotifyError> = async {
                rustify_core::actions::set_playlist_public(&api, &username, playlist, public)
                    .await?;
                println!("set public={} on {}", public, playlist);
                Ok(())
            }
            .await;
            result
        }
        "folder-create" => {
            let name = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let username = session.username().unwrap_or_default();
            let result: Result<(), rustify_core::SpotifyError> = async {
                let uri = rustify_core::actions::create_folder(
                    &api,
                    &username,
                    name,
                    rustify_core::actions::RootlistPosition::Top,
                )
                .await?;
                println!("created folder {}", uri);
                Ok(())
            }
            .await;
            result
        }
        "folder-rename" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let name = args.get(2).map(String::as_str).unwrap_or_else(|| usage());
            let username = session.username().unwrap_or_default();
            let result: Result<(), rustify_core::SpotifyError> = async {
                rustify_core::actions::rename_folder(&api, &username, uri, name).await?;
                println!("renamed folder {}", uri);
                Ok(())
            }
            .await;
            result
        }
        "folder-delete" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let username = session.username().unwrap_or_default();
            let result: Result<(), rustify_core::SpotifyError> = async {
                rustify_core::actions::delete_folder(&api, &username, uri).await?;
                println!("deleted folder {}", uri);
                Ok(())
            }
            .await;
            result
        }
        "following" => {
            let uris: Vec<String> = args[1..].to_vec();
            if uris.is_empty() {
                usage();
            }
            let result: Result<(), rustify_core::SpotifyError> = async {
                for (u, following) in rustify_core::actions::is_following_users(&api, &uris).await? {
                    println!("{} following={}", u, following);
                }
                Ok(())
            }
            .await;
            result
        }
        "library-full" => {
            let pf = Pathfinder::new(api);
            let viewer = session.username();
            let result: Result<(), rustify_core::SpotifyError> = async {
                let t0 = std::time::Instant::now();
                let lib = rustify_core::catalog::load_library_v3(&pf, viewer.as_deref()).await?;
                let mut liked = 0;
                let mut playlists = 0;
                let mut artists = 0;
                let mut albums = 0;
                let mut folders = 0;
                let mut other = 0;
                for item in &lib.items {
                    use rustify_core::catalog::LibraryKind::*;
                    match item.kind {
                        LikedSongs | YourEpisodes => liked += 1,
                        Playlist => playlists += 1,
                        Artist => artists += 1,
                        Album => albums += 1,
                        Folder => folders += 1,
                        _ => other += 1,
                    }
                }
                println!(
                    "library-full: items={}/{} liked_or_episodes={} playlists={} artists={} albums={} folders={} other={} time_ms={}",
                    lib.items.len(),
                    lib.total_count,
                    liked,
                    playlists,
                    artists,
                    albums,
                    folders,
                    other,
                    t0.elapsed().as_millis()
                );
                for item in lib.items.iter().filter(|i| !matches!(i.kind, rustify_core::catalog::LibraryKind::Playlist)).take(6) {
                    println!("  kind={:?} name_len={} subtitle={:?} art_sources={} pinned={} count={:?}", item.kind, item.name.len(), item.subtitle, item.art.sources.len(), item.pinned, item.count);
                }
                Ok(())
            }
            .await;
            result
        }
        "playlist" => {
            let id = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let sp = SpClient::new(api);
            match sp.playlist_v2_json(id).await {
                Ok(v) => {
                    let name = v
                        .get("attributes")
                        .and_then(|a| a.get("name"))
                        .and_then(|n| n.as_str())
                        .unwrap_or("?");
                    let len = v.get("length").and_then(|n| n.as_u64()).unwrap_or(0);
                    println!("playlist: {name} ({len} items)");
                    if let Some(items) = v
                        .get("contents")
                        .and_then(|c| c.get("items"))
                        .and_then(|i| i.as_array())
                    {
                        for (i, item) in items.iter().take(10).enumerate() {
                            let uri = item.get("uri").and_then(|u| u.as_str()).unwrap_or("?");
                            println!("  {:>2}. {}", i + 1, uri);
                        }
                    }
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
        "track" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let pf = Pathfinder::new(api);
            match pf.get_track(uri).await {
                Ok(v) => {
                    let t = v
                        .get("data")
                        .and_then(|d| d.get("trackUnion"))
                        .cloned()
                        .unwrap_or_default();
                    println!(
                        "track: {} ({}) duration_ms={}",
                        t.get("name").and_then(|n| n.as_str()).unwrap_or("?"),
                        t.get("uri").and_then(|n| n.as_str()).unwrap_or("?"),
                        t.get("duration")
                            .and_then(|d| d.get("totalMilliseconds"))
                            .and_then(|n| n.as_u64())
                            .unwrap_or(0)
                    );
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
        "audio" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let out = args.get(2).map(String::as_str).unwrap_or("track.ogg");
            let sp = SpClient::new(api);
            let result: Result<(), rustify_core::SpotifyError> = async {
                let (format, data) = fetch_decrypted_ogg(&sp, uri).await?;
                std::fs::write(out, rustify_core::downloads::playable_ogg(&data))?;
                println!(
                    "decrypted format={} bytes={} -> {} (magic {:02x?})",
                    format,
                    data.len(),
                    out,
                    &data[..data.len().min(16)]
                );
                Ok(())
            }
            .await;
            result
        }
        "play" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let seconds: f64 = args
                .get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or(0.0);
            let sp = SpClient::new(api);
            let result: Result<(), rustify_core::SpotifyError> = async {
                let (format, data) = fetch_decrypted_ogg(&sp, uri).await?;
                eprintln!("fetched+decrypted format={} bytes={}", format, data.len());
                if data.len() > 40 * 1024 * 1024 {
                    let player = rustify_audio::Player::play_stream(
                        std::sync::Arc::new(data),
                        0,
                    )
                    .map_err(std::io::Error::other)?;
                    if seconds > 0.0 {
                        std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
                        println!(
                            "played position_ms={} total_ms={} finished={}",
                            player.position_ms(),
                            player.total_ms(),
                            player.is_finished()
                        );
                    } else {
                        while !player.is_finished() {
                            std::thread::sleep(std::time::Duration::from_millis(200));
                        }
                        println!("finished position_ms={}", player.position_ms());
                    }
                } else {
                    play_ogg_bytes(&data, seconds)?;
                }
                Ok(())
            }
            .await;
            result
        }
        "search" => {
            let query = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let pf = Pathfinder::new(api);
            let result: Result<(), rustify_core::SpotifyError> = async {
                let s = rustify_core::catalog::load_search(&pf, query).await?;
                let top = match &s.top {
                    Some(rustify_core::catalog::TopResult::Card(c)) => format!("{}: {}", "Entity", c.title),
                    Some(rustify_core::catalog::TopResult::Track(t)) => format!("Track: {}", t.title),
                    None => "none".into(),
                };
                println!(
                    "search '{query}': top=[{top}] tracks={} artists={} albums={} playlists={}",
                    s.tracks.len(),
                    s.artists.len(),
                    s.albums.len(),
                    s.playlists.len()
                );
                Ok(())
            }
            .await;
            result
        }
        "home" => {
            let facet = args.get(1).map(String::as_str).unwrap_or("");
            let pf = Pathfinder::new(api);
            let result: Result<(), rustify_core::SpotifyError> = async {
                let h = rustify_core::catalog::load_home(&pf, facet).await?;
                let cards: usize = h.sections.iter().map(|s| s.cards.len()).sum();
                println!(
                    "home(facet='{facet}'): {:?} sections={} cards={}",
                    h.greeting,
                    h.sections.len(),
                    cards
                );
                Ok(())
            }
            .await;
            result
        }
        "browse" => {
            let pf = Pathfinder::new(api);
            let result: Result<(), rustify_core::SpotifyError> = async {
                let cards = rustify_core::catalog::load_browse(&pf).await?;
                println!("browseAll: {} categories", cards.len());
                Ok(())
            }
            .await;
            result
        }
        "album" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let pf = Pathfinder::new(api);
            let result: Result<(), rustify_core::SpotifyError> = async {
                let a = rustify_core::catalog::load_album(&pf, uri).await?;
                println!(
                    "album: {} — {} ({}, {} tracks, {})",
                    a.title,
                    a.artist_names,
                    a.album_type,
                    a.tracks.len(),
                    rustify_core::catalog::format_duration_long(a.total_ms)
                );
                Ok(())
            }
            .await;
            result
        }
        "artist" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let pf = Pathfinder::new(api);
            let result: Result<(), rustify_core::SpotifyError> = async {
                let a = rustify_core::catalog::load_artist(&pf, uri).await?;
                println!(
                    "artist: {} monthlyListeners={} topTracks={} albums={} singles={}",
                    a.name,
                    a.monthly_listeners,
                    a.top_tracks.len(),
                    a.albums.len(),
                    a.singles.len()
                );
                Ok(())
            }
            .await;
            result
        }
        "library" => {
            let username = session.username().unwrap_or_default();
            let result: Result<(), rustify_core::SpotifyError> = async {
                let lib = rustify_core::catalog::load_account_library(&api, &username).await?;
                println!(
                    "library: liked={:?} ({} tracks, owner={:?}, art_sources={}) playlists={}",
                    lib.liked_songs.title,
                    lib.liked_songs.length,
                    lib.liked_songs.owner,
                    lib.liked_songs.art.sources.len(),
                    lib.playlists.len()
                );
                for (i, p) in lib.playlists.iter().take(20).enumerate() {
                    println!(
                        "  {:>2}. {} — owner={:?} tracks={} art_sources={} uri={}",
                        i + 1,
                        p.title,
                        p.owner,
                        p.length,
                        p.art.sources.len(),
                        p.uri
                    );
                }
                Ok(())
            }
            .await;
            result
        }
        "player-test" => {
            let uri = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let seconds: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(4);
            let seek_ms: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
            let player = rustify_player::Player::spawn(session.clone());
            let result: Result<(), rustify_core::SpotifyError> = async {
                let api2 = ApiClient::from_session(&session);
                let pf = Pathfinder::new(api2.clone());
                if uri.starts_with("spotify:playlist:")
                    || uri == rustify_core::catalog::COLLECTION_TRACKS_URI
                {
                    let sp = SpClient::new(api2.clone());
                    let p = rustify_core::catalog::load_playlist(&sp, &api2, uri).await?;
                    println!("context {} ({} tracks)", p.title, p.tracks.len());
                    player.play_context(p.title, p.uri, p.tracks, 0);
                } else if uri.starts_with("spotify:episode:") {
                    let ep = rustify_core::podcast::load_episode(&pf, uri).await?;
                    println!("episode {} ({} ms)", ep.name, ep.duration_ms);
                    player.play_context(ep.name.clone(), uri.to_string(), vec![ep.as_track()], 0);
                } else if rustify_core::local_files::is_local_uri(uri) {
                    let t = rustify_core::local_files::track_for_uri(uri).ok_or_else(|| {
                        rustify_core::SpotifyError::Status {
                            status: 0,
                            body: "local file uri not registered; run local-scan".into(),
                        }
                    })?;
                    println!("local {} — {} ({} ms)", t.artist_names, t.title, t.duration_ms);
                    player.play_track(t);
                } else {
                    let t = rustify_core::catalog::load_track(&pf, uri).await?;
                    player.play_track(t);
                }
                tokio::time::sleep(std::time::Duration::from_millis(2500)).await;
                if seek_ms > 0 {
                    player.seek_ms(seek_ms);
                    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
                }
                tokio::time::sleep(std::time::Duration::from_secs(seconds)).await;
                let st = player.snapshot();
                println!(
                    "state: loading={} playing={} paused={} pos={}ms dur={}ms err={:?} fmt={:?} now={} upcoming={} ctx={} shuffle={} repeat={:?}",
                    st.audio_loading,
                    st.playing,
                    st.paused,
                    st.position_ms,
                    st.duration_ms,
                    st.error,
                    st.format_label,
                    st.now_playing.as_ref().map(|t| t.title.clone()).unwrap_or_default(),
                    st.upcoming.len(),
                    st.context_label,
                    st.shuffle,
                    st.repeat
                );
                Ok(())
            }
            .await;
            player.stop();
            result
        }
        "query" => {
            let name = args.get(1).map(String::as_str).unwrap_or_else(|| usage());
            let def = match graphql::find(name) {
                Some(d) => d,
                None => {
                    eprintln!("unknown query {name} (use `queries` to list)");
                    std::process::exit(2);
                }
            };
            let vars: serde_json::Value = args
                .get(2)
                .map(|s| serde_json::from_str(s).expect("variables must be JSON"))
                .unwrap_or_else(|| serde_json::json!({}));
            let pf = Pathfinder::new(api);
            match pf.query(def.name, def.hash, vars).await {
                Ok(v) => {
                    println!("{}", serde_json::to_string_pretty(&v).unwrap());
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
        _ => usage(),
    }
}
