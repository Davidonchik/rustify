//! What Spotify answers, written into files for a look at it. Each is asked for by a variable with the name
//! of its file, such as `RUSTIFY_LEADS_REPORT`, and is written next to Home, which does not wait. No tokens.
use super::*;

impl Jobs {
    /// Answers of Spotify in the files that these variables name. Next to the page, which does not wait.
    pub fn write_reports(&self) {
        let asked = |name: &str| std::env::var_os(name);
        let (new, radio, podcasts) = (asked("RUSTIFY_NEW_REPORT"), asked("RUSTIFY_RADIO_REPORT"), asked("RUSTIFY_PODCAST_REPORT"));
        let (feeds, leads) = (asked("RUSTIFY_FEED_REPORT"), asked("RUSTIFY_LEADS_REPORT"));
        let moods = asked("RUSTIFY_MOODS_REPORT");
        if new.is_none() && radio.is_none() && podcasts.is_none() && feeds.is_none() && leads.is_none() && moods.is_none() {
            return;
        }
        let j = self.clone();
        tokio::spawn(async move {
            let (pf, sp) = (Pathfinder::new(j.api.clone()), SpClient::new(j.api.clone()));
            if let Some(to) = new {
                let _ = std::fs::write(to, pf.report_new().await.to_string());
            }
            if let Some(to) = feeds {
                let user = (!j.user.is_empty()).then_some(j.user.as_str());
                let library = load_library_v3(&pf, user).await.map(|l| l.items).unwrap_or_default();
                let of = |kind| library.iter().filter(move |i| i.kind == kind).take(3).map(|i| i.uri.clone());
                let mut uris: Vec<String> = of(LibraryKind::Album).chain(of(LibraryKind::Artist)).chain(of(LibraryKind::Playlist)).collect();
                if let Ok(s) = load_search(&pf, "Release Radar").await {
                    uris.extend(s.playlists.into_iter().take(1).map(|c| c.uri))
                }
                let _ = std::fs::write(to, rustify_core::feed::report(&pf, &uris).await.to_string());
            }
            if let Some(to) = moods {
                let user = (!j.user.is_empty()).then_some(j.user.as_str());
                let _ = std::fs::write(to, report_moods(&sp, &j.api, user).await);
            }
            if let Some(to) = leads {
                let _ = std::fs::write(to, report_leads(&pf, &sp).await);
            }
            if let Some(to) = radio {
                let user = (!j.user.is_empty()).then_some(j.user.as_str());
                let _ = std::fs::write(to, j.report_radio(&sp, &pf, user).await);
            }
            if let Some(to) = podcasts {
                let mut out = Vec::new();
                for name in ["Overtalk Overtake lab", "Huberman Lab", "The Daily"] {
                    if let Some(c) = load_search(&pf, name).await.ok().and_then(|s| s.podcasts.into_iter().next()) {
                        out.push(podcast::report(&pf, &sp, &c.uri).await)
                    }
                }
                let _ = std::fs::write(to, serde_json::Value::from(out).to_string());
            }
        });
    }
    /// What Spotify answers when the radio of a few artists is asked for in both ways, and how long that
    /// takes. Only counts, addresses and errors.
    async fn report_radio(&self, sp: &SpClient, pf: &Pathfinder, user: Option<&str>) -> String {
        let mut out = String::new();
        let library = load_library_v3(pf, user).await.map(|l| l.items).unwrap_or_default();
        let artists = library.iter().filter(|i| i.kind == LibraryKind::Artist).map(|i| i.uri.clone()).take(4);
        for uri in artists.chain(["spotify:artist:4Z8W4fKeB5YxbusRsdQVPb".to_owned()]) {
            let mut at = Instant::now();
            let mut say = |what: &str, s: String| {
                out += &format!("{uri} {what}: {s} ({} ms)\n", at.elapsed().as_millis());
                at = Instant::now()
            };
            let page = load_artist(pf, &uri).await;
            let seed = page.as_ref().ok().and_then(|p| p.top_tracks.first()).map(|t| t.uri.clone()).unwrap_or_default();
            say("page", page.map_or_else(|e| format!("{e:?}"), |p| format!("{} songs, featuring {:?}", p.top_tracks.len(), p.featuring.iter().map(|c| (&c.title, &c.subtitle, &c.uri)).collect::<Vec<_>>())));
            say("autoplay context", sp.autoplay_context(&uri, &seed).await.map_or_else(|e| format!("{e:?}"), |c| format!("{} with {} songs", c.uri, c.tracks.len())));
            say("autoplay songs", load_autoplay(sp, &self.api, &uri, &seed).await.map_or_else(|e| format!("{e:?}"), |t| format!("{} songs", t.len())));
            let credits = load_track_credits(pf, &seed).await;
            say("credits", credits.map_or_else(|e| format!("{e:?}"), |c| format!("{:?}", c.groups)));
            let list = sp.radio_playlist(&uri).await;
            say("radio playlist", format!("{list:?}"));
            say("ignored songs", sp.ignored_songs(user.unwrap_or("")).await.map_or_else(|e| format!("{e:?}"), |s| s.len().to_string()));
            if let Ok(list) = list {
                say("radio songs", load_playlist_for(sp, &self.api, &list, user).await.map_or_else(|e| format!("{e:?}"), |p| format!("{:?}, {} songs", p.title, p.tracks.len())))
            }
        }
        out
    }
}

/// The chips above the liked songs, with how many songs each one finds. No titles.
async fn report_moods(sp: &SpClient, api: &ApiClient, user: Option<&str>) -> String {
    let moods = match sp.liked_moods().await {
        Ok(m) => m,
        Err(e) => return format!("{e:?}"),
    };
    let songs = match load_liked_songs_for(sp, api, user).await {
        Ok(l) => l.tracks,
        Err(e) => return format!("{moods:?}\n{e:?}"),
    };
    let uris: Vec<String> = songs.into_iter().map(|t| t.uri).filter(|u| u.starts_with("spotify:track:")).collect();
    let at = Instant::now();
    let mut tags = HashMap::new();
    for batch in uris.chunks(rustify_core::moods::TAG_BATCH) {
        match sp.tags(batch).await {
            Ok(t) => tags.extend(t),
            Err(e) => return format!("{moods:?}\n{e:?}"),
        }
    }
    let mut out = format!("{} songs, {} with tags, {} ms\n", uris.len(), tags.values().filter(|t| !t.is_empty()).count(), at.elapsed().as_millis());
    for m in &moods {
        out += &format!("{:?} {:?}: {}\n", m.title, m.query, tags.values().filter(|t| m.wanted().fits(t)).count())
    }
    out
}

/// What is behind the tiles of the search, the shelves of Home and those of an artist: titles, counts and
/// how long each took.
async fn report_leads(pf: &Pathfinder, sp: &SpClient) -> String {
    let mut out = String::new();
    let genre = |r: Result<GenrePage, SpotifyError>| match r {
        Err(e) => format!("{e:?}"),
        Ok(g) => {
            let sections = g.sections.iter().map(|s| format!("\n    {:?} {} of {}, {} tiles, whole {}, related {}, {}", s.shelf.title, s.shelf.cards.len(), s.shelf.total, s.tiles.len(), s.whole, s.related, s.shelf.uri));
            format!("{:?}, {} sections{}", g.title, g.sections.len(), sections.collect::<String>())
        }
    };
    let tiles = load_browse(pf).await.unwrap_or_default();
    out += &format!("{} tiles: {:?}\n", tiles.len(), tiles.iter().map(|t| (&t.title, &t.uri)).collect::<Vec<_>>());
    let mut section = None;
    for (n, t) in tiles.iter().enumerate() {
        let at = Instant::now();
        let page = match Route::link(&t.uri) {
            Some(Route::Genre(u)) => load_genre(pf, &u).await,
            other => {
                out += &format!("{:?} leads to {other:?}\n", t.title);
                continue;
            }
        };
        section = section.or_else(|| page.as_ref().ok()?.sections.iter().find(|s| s.shelf.total > s.shelf.cards.len()).map(|s| s.shelf.uri.clone()));
        let ms = at.elapsed().as_millis();
        // All of it for the first ones, and only what is wrong with the others.
        if n < 12 || page.is_err() {
            out += &format!("tile {:?} ({ms} ms): {}\n", t.title, genre(page))
        } else {
            out += &format!("tile {:?} ({ms} ms): {} sections\n", t.title, page.map_or(0, |p| p.sections.len()))
        }
    }
    if let Some(u) = section {
        let at = Instant::now();
        let page = genre(load_genre(pf, &u).await);
        out += &format!("section ({} ms): {page}\n", at.elapsed().as_millis())
    }
    for s in load_home(pf, "").await.map(|h| h.sections).unwrap_or_default() {
        let at = Instant::now();
        let all = match Route::whole(&s) {
            Some(Route::Section(u)) => load_home_section(pf, &u).await.map_or_else(|e| format!("{e:?}"), |a| format!("{:?} with {}", a.title, a.cards.len())),
            Some(Route::Genre(u)) => genre(load_genre(pf, &u).await),
            other => format!("{other:?}"),
        };
        out += &format!("home {:?} {} of {} ({} ms) {}: {all}\n", s.title, s.cards.len(), s.total, at.elapsed().as_millis(), s.uri)
    }
    // Authors are only found by a search.
    let mut authors = Vec::new();
    for name in ["Stephen King", "Agatha Christie", "Michelle Obama"] {
        match load_search(pf, name).await {
            Ok(s) => {
                out += &format!("search {name:?}: {} authors\n", s.authors.len());
                authors.extend(s.authors.into_iter().take(1))
            }
            Err(e) => out += &format!("search {name:?}: {e:?}\n"),
        }
    }
    for a in authors {
        let page = load_author(sp, pf, &a.uri).await;
        out += &format!("author {:?}: about {} letters, {}\n", a.title, page.as_ref().map_or(0, |p| p.about.len()), genre(page))
    }
    let artist = "spotify:artist:4Z8W4fKeB5YxbusRsdQVPb";
    if let Ok(a) = load_artist(pf, artist).await {
        out += &format!("artist page: appears on {}, related {}, featuring {}\n", a.appears_on.len(), a.related.len(), a.featuring.len())
    }
    for shelf in [ArtistShelf::AppearsOn, ArtistShelf::Related, ArtistShelf::Featuring] {
        out += &format!("{shelf:?}: {}\n", load_artist_shelf(pf, artist, shelf).await.map_or_else(|e| format!("{e:?}"), |(name, c, cut)| format!("{name}, {}{}", c.len(), if cut { " cut" } else { "" })))
    }
    if let Ok(s) = load_search(pf, "Huberman Lab").await {
        if let Some(c) = s.podcasts.first() {
            if let Ok(show) = podcast::load_show(pf, &c.uri, 0, 1).await {
                for (name, uri) in &show.show.topics {
                    out += &format!("topic {name:?} {uri}: {:?}\n", Route::link(uri));
                    if let Some(Route::Genre(u)) = Route::link(uri) {
                        out += &format!("  {}\n", genre(load_genre(pf, &u).await))
                    }
                }
            }
        }
    }
    out
}
