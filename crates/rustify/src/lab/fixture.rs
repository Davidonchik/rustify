//! An offline catalog: invented artists, plus data that is broken on purpose.
//!
//! Active only while `RUSTIFY_FIXTURE` names a folder with `art/*.jpg` in it, so a `lab`
//! build without the variable still talks to Spotify. Paste one of the `BAD_*` links into
//! search to open a failing, endless, empty, malformed or very long page.
use super::*;

pub const BAD_OFFLINE: &str = "spotify:album:offline";
pub const BAD_ENDLESS: &str = "spotify:album:endless";
pub const BAD_EMPTY: &str = "spotify:playlist:empty";
pub const BAD_FIELDS: &str = "spotify:album:broken";
pub const BAD_HUGE: &str = "spotify:playlist:huge";
/// A page of the catalog shows up after this long, so loading states can be seen.
const LATENCY: Duration = Duration::from_millis(320);
const LONG: &str = "The Unreasonably Long Name of an Interlude That Became the Closing Track (Live at the Old Observatory, 2025 Remaster)";

/// Id, name, portrait, monthly listeners.
const ARTISTS: &[(&str, &str, &str, u64)] = &[
    ("vera", "Vera Lund", "p_vera", 4_218_604),
    ("ferry", "Night Ferry", "ferry", 911_020),
    ("oda", "Ода", "p_ode", 386_114),
    ("harbor", "Pale Harbor", "p_teo", 152_877),
    ("mikro", "Mikro Sonata", "p_kess", 64_310),
    ("quiet", "Тихий час", "p_mint", 1_204_551),
    ("juno", "Juno Vale", "p_juno", 9_840_233),
    ("teo", "Teo Marsh", "p_teo", 730_412),
    ("rain", "雨宿り", "rain", 88_401),
    ("loop", "Loop Collective", "lime", 2_013_998),
];
type Record = (&'static str, &'static str, &'static str, u32, &'static str, &'static [&'static str]);
/// Id (also the cover), title, artist id, color, year, tracks.
const ALBUMS: &[Record] = &[
    ("water", "Long Way Down to Water", "vera", 0xb06a4e, "2026", &["Low Sun", "Long Way Down to Water", "Harbour Glass", "Salt on the Door", "Everything We Kept", "Tidal Year", "Slow Machines", "A Room Facing East", "Undertow", "Evening, Finally"]),
    ("ferry", "Last Crossing", "ferry", 0x1b5a63, "2025", &["Deck Lights", "Cabin 412", "Fog Signal", "The Other Shore", "Engines Below", "Passengers", "Return Ticket", LONG]),
    ("oda", "Ода", "oda", 0xc2352b, "2026", &["Громче", "Ключи под ковриком", "Двор", "Никому не говори", "Пока не рассвело", "Последняя электричка", "Север", "Ода"]),
    ("harbor", "Contour Lines", "harbor", 0x8b8a86, "2024", &["Isobar", "Paper Coast", "Elevation", "Soft Edges", "Blue Ink", "Survey"]),
    ("mikro", "Études for Small Rooms", "mikro", 0x7f6a3c, "2023", &["Étude for Kettle and Window", "Étude for Two Chairs", "Radiator", "Stairwell, 4 a.m.", "Étude for a Door Left Open"]),
    ("quiet", "Тихий час", "quiet", 0xb7768a, "2025", &["Комната", "Плед", "Половина шестого", "Не звони", "Сонный трамвай", "Тише воды"]),
    ("arcade", "Glass Arcade", "juno", 0x5c4bb8, "2026", &["Coin Slot", "Glass Arcade", "Second Player", "High Score", "Continue?", "Attract Mode", "Insert Name"]),
    ("towers", "Violet Towers", "juno", 0x55309c, "2024", &["Lift", "Violet Towers", "Nobody on the Roof", "Antenna", "Late Checkout"]),
    ("hills", "Ochre", "teo", 0xb8702f, "2025", &["Dry Season", "Gravel", "Ochre", "Water Tower", "Two Dogs", "Porch Light"]),
    ("rain", "雨宿り", "rain", 0x2a3478, "2022", &["雨宿り", "傘の下", "窓", "三月の駅", "さよなら信号"]),
    ("lime", "LOOP 04", "loop", 0x9aad2a, "2026", &["Loop A", "Loop B", "Loop C (Extended)", "Locked Groove"]),
    ("ember", "Ember, Ember", "vera", 0x8c1220, "2023", &["Match", "Ember, Ember", "Red Room", "Smoke Signals", "Ash Wednesday"]),
];
/// The radio of everybody.
pub const RADIO: &str = "spotify:playlist:m_late";
/// Id (also the cover), title, owner, description.
const PLAYLISTS: &[(&str, &str, &str, &str)] = &[
    ("m_road", "Дорога домой", "You", "Электричка, наушники, последний свет за окном."),
    ("m_rain", "Rain on the window", "Spotify", "Slow guitars, soft drums and nowhere to be. Cover: Amayadori. The first half is for the walk home, the second for the kitchen with the lamp on, and the last three songs are for whoever is still awake. New ones come in every Friday, and the old ones leave without saying anything."),
    ("m_kitchen", "Kitchen radio", "You", ""),
    ("m_gym", "No skips, no drops", "Loop Collective", "Forty minutes at 132 BPM."),
    ("m_late", "Past midnight", "Spotify", "For when the building has gone quiet."),
];
const LYRICS: &[&str] = &[
    "The kettle clicks, the windows shine", "I leave the hallway light behind", "The road is thin, the hour is late",
    "The river doesn't mind the wait", "", "It's a long way down to water", "A long way down to you",
    "I count the steps, I lose the number", "And start again from two", "", "Your coat still hangs behind the door",
    "The salt has drawn a map on the floor", "I fold it small and take it along", "In case the tide has got it wrong", "",
    "It's a long way down to water", "A long way down to you", "And every lamp along the harbour", "Is burning halfway through",
    "", "So leave the gate, I know the way", "I've walked it every night this year",
];

fn dir() -> Option<PathBuf> {
    std::env::var_os("RUSTIFY_FIXTURE").map(PathBuf::from)
}
pub fn active() -> bool {
    dir().is_some()
}
/// Bytes of a cover named by a `fixture:` url. `None` leaves the url to the network.
pub fn image(url: &str) -> Option<Vec<u8>> {
    std::fs::read(dir()?.join("art").join(url.strip_prefix("fixture:")?)).ok()
}
fn art(name: &str) -> ImageSet {
    let url = format!("fixture:{name}.jpg");
    ImageSet { sources: vec![ImageSource { url, width: Some(640), height: Some(640) }] }
}
fn artist_ref(id: &str) -> ArtistRef {
    let name = ARTISTS.iter().find(|a| a.0 == id).map_or("", |a| a.1);
    ArtistRef { uri: format!("spotify:artist:{id}"), name: name.into() }
}
fn album_tracks(a: &Record) -> Vec<Track> {
    let by = artist_ref(a.2);
    a.5.iter()
        .enumerate()
        .map(|(i, title)| {
            // A fixed scramble keeps durations and play counts varied but identical on every run.
            let n = a.0.bytes().map(u64::from).sum::<u64>() * 7919 + i as u64 * 104_729;
            let mut artists = vec![by.clone()];
            if i % 5 == 3 {
                artists.push(artist_ref(ARTISTS[(n % 10) as usize].0));
            }
            artists.dedup();
            Track {
                uri: format!("spotify:track:{}{i}", a.0),
                title: title.to_string(),
                artist_names: artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "),
                artists,
                album: Some(AlbumRef { uri: format!("spotify:album:{}", a.0), name: a.1.into() }),
                duration_ms: 131_000 + n % 190_000,
                art: art(a.0),
                color: Some(a.3),
                playable: true,
                explicit: i == 2,
                track_number: i as u32 + 1,
                // One album has a second disc.
                disc_number: if a.0 == "ferry" && i > 3 { 2 } else { 1 },
                playcount: Some(48_000 + n * 131 % 31_000_000),
                ..Default::default()
            }
        })
        .collect()
}
pub fn all_tracks() -> Vec<Track> {
    ALBUMS.iter().flat_map(album_tracks).collect()
}
/// Every `step`-th track, so each playlist mixes albums in its own order.
fn mix(step: usize, len: usize) -> Vec<Track> {
    let all = all_tracks();
    (0..len).map(|i| all[(i * step + step) % all.len()].clone()).collect()
}
fn card(uri: String, kind: EntityKind, title: &str, subtitle: &str, cover: &str) -> Card {
    Card { uri, kind, title: title.into(), subtitle: subtitle.into(), release_date: String::new(), art: art(cover), color: None, round: kind == EntityKind::Artist, track: None }
}
fn album_card(a: &Record) -> Card {
    card(format!("spotify:album:{}", a.0), EntityKind::Album, a.1, &artist_ref(a.2).name, a.0)
}
fn artist_card(a: &(&str, &str, &str, u64)) -> Card {
    card(format!("spotify:artist:{}", a.0), EntityKind::Artist, a.1, "Artist", a.2)
}
fn list_card(p: &(&str, &str, &str, &str)) -> Card {
    card(format!("spotify:playlist:{}", p.0), EntityKind::Playlist, p.1, if p.2 == "You" { "Playlist" } else { p.2 }, p.0)
}
fn show_card(id: &str, name: &str, by: &str) -> Card {
    card(format!("spotify:show:{id}"), EntityKind::Other, name, by, id)
}
fn whats_new_fixture() -> Vec<Card> {
    let release = |id: &str, kind: &str, day: &str| {
        let album = ALBUMS.iter().find(|a| a.0 == id).expect("album in the fixture");
        Card { subtitle: format!("{kind} \u{2022} {}", artist_ref(album.2).name), release_date: day.into(), ..album_card(album) }
    };
    let episode = Card {
        uri: "spotify:episode:fixture-1".into(),
        kind: EntityKind::Other,
        title: "The Last Crossing".into(),
        subtitle: "Episode \u{2022} Night Ferry".into(),
        release_date: "2026-12-29T00:00:00Z".into(),
        art: art("ferry"),
        color: None,
        round: false,
        track: None,
    };
    vec![
        episode,
        release("water", "Album", "2026-12-26T00:00:00Z"),
        release("arcade", "Single", "2026-06-18T00:00:00Z"),
        release("lime", "EP", "2025-11-07T00:00:00Z"),
    ]
}
fn home(facet: &str) -> HomeData {
    let chips = [("", "All"), ("music-chip", "Music"), ("podcasts-chip", "Podcasts"), ("audiobooks-chip", "Audiobooks")]
        .map(|(id, label)| HomeChip { id: id.into(), label: label.into() })
        .to_vec();
    let section = |title: &str, cards: Vec<Card>| HomeSection { title: title.into(), uri: format!("spotify:section:{}", title.to_lowercase().replace(' ', "-")), total: cards.len(), cards, ..Default::default() };
    let shows = vec![show_card("pod_city", "Город говорит", "Студия на Лесной"), show_card("pod_slow", "Медленно", "Анна Рейн"), show_card("book", "The Lighthouse Inventory", "Read by Tom Ashe")];
    let sections = match facet {
        "podcasts-chip" => vec![section("Your shows", shows)],
        "audiobooks-chip" => Vec::new(),
        WHATS_NEW => vec![section("", whats_new_fixture())],
        _ => vec![
            section("", vec![
                Card { art: ImageSet::default(), ..card(LIKED.into(), EntityKind::Playlist, "Liked Songs", "64 songs", "") },
                list_card(&PLAYLISTS[0]), album_card(&ALBUMS[0]), artist_card(&ARTISTS[6]), list_card(&PLAYLISTS[1]),
                shows[0].clone(), album_card(&ALBUMS[1]), list_card(&PLAYLISTS[2]),
            ]),
            section("Made for you", (0..7).map(|i| {
                let cover = ["m_late", "m_road", "p_juno", "m_kitchen", "badge", "m_gym", "p_vera"][i];
                card(format!("spotify:playlist:mix{i}"), EntityKind::Playlist, &format!("Daily Mix {}", i + 1), "Vera Lund, Ода, Juno Vale and more", cover)
            }).collect()),
            section("Jump back in", ALBUMS.iter().rev().map(album_card).collect()),
            // Where Spotify has it, which is how the page of new music finds it.
            HomeSection { uri: "spotify:section:0JQ5DAnM3wGh0gz1MXnukB".into(), ..section("New releases for you", ALBUMS.iter().filter(|a| a.4 == "2026").map(album_card).collect()) },
            section("Your favorite artists", ARTISTS.iter().map(artist_card).collect()),
            section("Shows to try", shows),
        ],
    };
    HomeData { greeting: "Good evening".into(), chips, sections }
}
fn library() -> LibraryV3 {
    let item = |uri: String, kind, name: &str, subtitle: &str, cover: &str, pinned| LibraryItem { uri, kind, name: name.into(), subtitle: subtitle.into(), art: if cover.is_empty() { ImageSet::default() } else { art(cover) }, pinned, ..Default::default() };
    let mut items = vec![
        item(LIKED_SONGS_URI.into(), LibraryKind::LikedSongs, "Liked Songs", "64 songs", "", true),
        item("spotify:your-episodes".into(), LibraryKind::YourEpisodes, "Your Episodes", "3 new", "pod_city", true),
        item("spotify:user:mira:folder:trips".into(), LibraryKind::Folder, "Поездки", "4 playlists", "", false),
    ];
    for p in PLAYLISTS {
        items.push(item(format!("spotify:playlist:{}", p.0), LibraryKind::Playlist, p.1, p.2, p.0, p.0 == "m_road"));
    }
    for (album, artist) in ALBUMS.iter().zip(ARTISTS) {
        items.push(LibraryItem { year: album.4.parse().ok(), ..item(format!("spotify:album:{}", album.0), LibraryKind::Album, album.1, &artist_ref(album.2).name, album.0, false) });
        items.push(item(format!("spotify:artist:{}", artist.0), LibraryKind::Artist, artist.1, "", artist.2, false));
    }
    items.push(item("spotify:show:pod_slow".into(), LibraryKind::Show, "Медленно", "Анна Рейн", "pod_slow", false));
    items.push(item("spotify:show:book".into(), LibraryKind::Audiobook, "The Lighthouse Inventory", "Tom Ashe", "book", false));
    items.push(item(BAD_EMPTY.into(), LibraryKind::Playlist, "Новый плейлист", "You", "", false));
    // Played in the order they stand in and saved in another. Folders and what is pinned have no dates.
    for (n, i) in items.iter_mut().enumerate().filter(|(_, i)| !i.pinned && i.kind != LibraryKind::Folder) {
        i.played_at = format!("2026-{:02}-{:02}T19:00:00Z", 11 - n / 28, 28 - n % 28);
        i.added_at = format!("2025-{:02}-11T08:00:00Z", 1 + n * 5 % 12);
    }
    LibraryV3 { total_count: items.len() as u64, items }
}
/// Where the previews of a page are.
fn feed(kind: &str, id: &str) -> Option<rustify_core::feed::FeedLink> {
    Some(rustify_core::feed::FeedLink { uri: format!("spotify:watch-feed:{kind}:{id}"), art: ImageSet::default() })
}
/// Six songs at first and three more behind them. Every second one has a picture of a video.
pub fn previews(offset: u64) -> (Vec<rustify_core::feed::Preview>, Option<u64>) {
    let all = all_tracks().into_iter().step_by(3).enumerate().map(|(n, track)| {
        let face = track.artists.first().and_then(|a| ARTISTS.iter().find(|f| a.uri.ends_with(f.0)));
        rustify_core::feed::Preview {
            audio: Some(format!("fixture:{n}")),
            canvas: None,
            tags: ["shoegaze", "alternative rock", "dreamo"][n % 4..].iter().map(|t| rustify_core::feed::FeedTag { title: t.to_string(), uri: format!("spotify:watch-feed:discovery-feed:{t}") }).collect(),
            still: if n % 2 == 1 { track.art.clone() } else { ImageSet::default() },
            lead: face.map(|f| rustify_core::feed::FeedArtist { artist: artist_ref(f.0), art: art(f.2), listeners: Some(f.3) }),
            track,
        }
    });
    if offset == 0 { (all.take(6).collect(), Some(6)) } else { (all.skip(6).take(3).collect(), None) }
}
/// Silence, as the sound of a preview.
pub fn sound() -> Option<Vec<u8>> {
    std::fs::read(dir()?.join("silence.ogg")).ok()
}
fn list(uri: &str, title: &str, owner: &str, description: &str, cover: Option<&str>, tracks: Vec<Track>) -> Page {
    Page::List(PlaylistPage {
        uri: uri.into(),
        title: title.into(),
        owner: owner.into(),
        owner_id: owner.to_lowercase(),
        description: description.into(),
        art: cover.map(art).unwrap_or_default(),
        color: tracks.first().and_then(|t| t.color),
        uids: (0..tracks.len()).map(|i| format!("uid{i}")).collect(),
        members: Vec::new(),
        added_by: Vec::new(),
        total_tracks: tracks.len() as u64,
        total_ms: tracks.iter().map(|t| t.duration_ms).sum(),
        tracks,
        feed: if owner == "You" { None } else { feed("playlist", uri) },
        made_for: if owner == "Spotify" { "Mira".into() } else { String::new() },
        public: Some(true),
        members: Vec::new(),
        added_by: Vec::new(),
    })
}
fn album(id: &str) -> Option<Page> {
    let a = ALBUMS.iter().find(|a| a.0 == id)?;
    let tracks = album_tracks(a);
    let by = artist_ref(a.2);
    Some(Page::Album(AlbumPage {
        uri: format!("spotify:album:{id}"),
        title: a.1.into(),
        artist_names: by.name.clone(),
        artists: vec![by],
        art: art(id),
        color: Some(a.3),
        total_ms: tracks.iter().map(|t| t.duration_ms).sum(),
        tracks,
        year: a.4.into(),
        album_type: "ALBUM".into(),
        copyright: format!("© {} Small Hours Records", a.4),
        feed: feed("album", id),
        ..Default::default()
    }))
}
fn artist(id: &str) -> Option<Page> {
    let a = ARTISTS.iter().find(|a| a.0 == id)?;
    let own: Vec<&Record> = ALBUMS.iter().filter(|r| r.2 == id).collect();
    let mut top: Vec<Track> = own.iter().flat_map(|r| album_tracks(r)).collect();
    top.sort_by_key(|t| std::cmp::Reverse(t.playcount));
    top.truncate(10);
    let bio = format!("{} records at home, mostly at night, and releases an album when there is one. The live band is five people and a borrowed organ.", a.1);
    Some(Page::Artist(ArtistPage {
        uri: format!("spotify:artist:{id}"),
        name: a.1.into(),
        bio_html: bio.clone(),
        bio,
        monthly_listeners: a.3,
        followers: a.3 / 3,
        art: art(a.2),
        // Not everybody has a banner.
        header_art: if id == "teo" { ImageSet::default() } else { art(own.first().map_or(a.2, |r| r.0)) },
        related: ARTISTS.iter().filter(|r| r.0 != id).map(artist_card).collect(),
        appears_on: ALBUMS.iter().filter(|r| r.2 != id).take(3).map(album_card).collect(),
        latest: own.first().map(|r| album_card(r)),
        featuring: PLAYLISTS.iter().filter(|p| p.2 == "Spotify").map(list_card).collect(),
        feed: feed("artist", id),
        releases: ALBUMS
            .iter()
            .enumerate()
            .map(|(n, r)| {
                let kind = if n < 4 && r.2 != id { "Single" } else { "Album" };
                let facts = ReleaseFacts { kind: kind.into(), year: r.4.parse().ok(), date: format!("{}-07-17", r.4), songs: Some(r.5.len() as u64) };
                (format!("spotify:album:{}", r.0), facts)
            })
            .collect(),
        color: own.first().map(|r| r.3),
        top_tracks: top,
        albums: own.iter().map(|r| album_card(r)).collect(),
        singles: ALBUMS.iter().take(4).map(album_card).collect(),
        popular: ALBUMS.iter().take(1).chain(own.iter().rev().copied()).map(album_card).collect(),
        verified: a.3 > 500_000,
        ..Default::default()
    }))
}
fn show(id: &str) -> Page {
    let (name, by, book) = match id {
        "pod_slow" => ("Медленно", "Анна Рейн", false),
        "book" => ("The Lighthouse Inventory", "Tom Ashe", true),
        _ => ("Город говорит", "Студия на Лесной", false),
    };
    let topics = ["Кто рисует схемы метро", "Почему дворы звучат по-разному", "Ночная смена в пекарне", "Архив забытых вывесок", "Река подо льдом", "Последний трамвайный диспетчер"];
    let uri = format!("spotify:show:{id}");
    let mut episodes: Vec<_> = topics.iter().enumerate().map(|(i, t)| podcast::Episode {
        uri: format!("spotify:episode:{id}{i}"),
        name: if book { format!("Chapter {}", i + 1) } else { t.to_string() },
        show_uri: uri.clone(),
        show_name: name.into(),
        publisher: by.into(),
        description: "Разговор с людьми, которые держат город на своих местах.\n\nСегодня в студии трое гостей. Один двадцать лет ведёт журнал поломок, другая знает по имени каждого дежурного, а третий просто живёт напротив и всё видит из окна.\n\nВ конце выпуска читаем письма: почему в центре стало тише, кому писать про фонари и что делать, если под окном поселились грачи.\n\nСпасибо, что слушаете!".into(),
        transcript: Some("fixture".into()),
        duration_ms: 1_500_000 + i as u64 * 377_000,
        release_date: format!("2026-1{}-0{}T06:00:00Z", i % 3, i + 1),
        // One of them was begun, and one played to its end.
        played_ms: if i == 3 { 1_900_000 } else { 0 },
        finished: i == 1,
        art: art(id),
        playable: true,
        ..Default::default()
    }).collect();
    if !book {
        episodes.sort_by(|a, b| a.release_date.cmp(&b.release_date));
    }
    let tracks = episodes.iter().map(|e| e.as_track()).collect();
    let trailer = podcast::Episode { uri: format!("spotify:episode:{id}0"), name: "Город говорит: о чём это".into(), duration_ms: 53_000, art: art(id), playable: true, show_uri: uri.clone(), show_name: name.into(), ..Default::default() };
    let topics = ["Society", "Hobbies", "Technology"].map(|t| (t.to_string(), format!("spotify:genre:{t}")));
    let show = podcast::Show { rating: Some((4.87, 1230)), topics: topics.into(), trailer: (!book).then(|| Box::new(trailer)), uri, name: name.into(), publisher: by.into(), description: "Каждую среду одна история про город: кто его чинит, рисует, озвучивает и включает по утрам.".into(), art: art(id), playable: true, is_audiobook: book, is_podcast: !book, ..Default::default() };
    Page::Show(ShowPage { show, total_episodes: episodes.len() as u64, episodes, next_offset: None }, tracks)
}
/// The artist, who wrote and played most of it, and others with pages of their own.
pub fn credits(uri: &str) -> rustify_core::catalog::TrackCredits {
    use rustify_core::catalog::{CreditGroup, CreditPerson, TrackCredits};
    let lead = all_tracks().into_iter().find(|t| t.uri == uri).and_then(|t| t.artists.first().cloned()).unwrap_or_default();
    let who = |name: &str, role: &str| CreditPerson { name: name.into(), role: role.into(), uri: Some("spotify:artist:teo".into()) };
    let own = |role: &str| CreditPerson { name: lead.name.clone(), role: role.into(), uri: Some(lead.uri.clone()) };
    let group = |name: &str, people| CreditGroup { name: name.into(), people };
    TrackCredits {
        groups: vec![
            group("Artist", vec![own("Main Artist")]),
            group("Composition & Lyrics", vec![who("Струй Максим Никитович", "Composer"), who("Струй Максим Никитович", "Lyricist"), who("Клименко Данил Константинович", "Composer")]),
            group("Production & Engineering", vec![own("Producer"), who("Chris Blair", "Mastering Engineer")]),
            group("Performers", vec![own("Guitar")]),
        ],
        sources: vec!["Small Hours Records".into()],
    }
}
/// An hour of two people.
pub fn transcript() -> podcast::Transcript {
    let lines = ["Добрый вечер, это «Город говорит».", "Сегодня говорим о том, что мы слышим каждый день и давно не замечаем. Начнём с самого простого: как звучит двор, в котором никого нет.", "Он никогда не бывает пустым. Всегда есть лифт, вентиляция, чей-то телевизор."];
    let parts = (0..600).map(|n| podcast::Said {
        start_ms: n * 6000,
        text: if n % 5 == 0 { format!("Спикер {}", n / 5 % 2 + 1) } else { lines[n as usize % 3].into() },
        is_speaker: n % 5 == 0,
    });
    podcast::Transcript { by_author: false, parts: parts.collect() }
}
/// What the search field offers while one types.
pub fn suggestions(q: &str) -> Option<rustify_core::catalog::Suggestions> {
    let q_low = q.to_lowercase();
    let tracks = all_tracks();
    let near = |s: &str| s.to_lowercase().contains(&q_low);
    let words = tracks.iter().map(|t| t.title.to_lowercase()).filter(|t| t.starts_with(&q_low)).take(3).collect();
    let who = ARTISTS.iter().map(artist_card).filter(|c| near(&c.title)).map(|c| (RecentItem { subtitle: "Artist".into(), ..recent_item_from_card(&c) }, false));
    let songs = tracks.iter().filter(|t| near(&t.title)).map(|t| (RecentItem { subtitle: format!("Track · {}", t.artist_names), ..recent_item_from_track(t) }, t.explicit));
    Some(rustify_core::catalog::Suggestions { query: q.into(), words, items: who.chain(songs).take(9).collect() })
}
fn search(q: &str) -> Page {
    let q = q.to_lowercase();
    let has = |s: &str| s.to_lowercase().contains(&q);
    let tracks: Vec<Track> = all_tracks().into_iter().filter(|t| has(&t.title) || has(&t.artist_names)).collect();
    let artists: Vec<Card> = ARTISTS.iter().filter(|a| has(a.1)).map(artist_card).collect();
    // Spotify answers the name of a genre with the genre.
    let Page::Browse(genres) = browse() else { unreachable!() };
    let genre = genres.iter().find(|g| g.title.to_lowercase() == q);
    let genre = genre.map(|g| Card { art: g.art.clone(), ..card(g.uri.clone(), EntityKind::Other, &g.title, "Genre", "") });
    let data = SearchData {
        query: q.clone(),
        top: genre.map(TopResult::Card).or_else(|| artists.first().cloned().map(TopResult::Card)).or_else(|| tracks.first().cloned().map(TopResult::Track)),
        albums: ALBUMS.iter().filter(|a| has(a.1) || has(&artist_ref(a.2).name)).map(album_card).collect(),
        playlists: if tracks.is_empty() { Vec::new() } else { PLAYLISTS.iter().map(list_card).collect() },
        artists,
        tracks,
        ..Default::default()
    };
    Page::Search(data)
}
fn browse() -> Page {
    Page::Browse(
        [("Indie", 0xb06a4e, "water"), ("Electronic", 0x5c4bb8, "arcade"), ("Ambient", 0x4f8f7c, "mint"), ("Русский рок", 0xc2352b, "oda"), ("Jazz", 0xb8702f, "hills"), ("Focus", 0x1b5a63, "ferry"), ("Sleep", 0x55309c, "towers"), ("City pop", 0x2a3478, "rain")]
            .map(|(t, color, c)| BrowseCard { uri: format!("spotify:genre:{c}"), title: t.into(), color, art: art(c) })
            .to_vec(),
    )
}
/// The page of a genre with every kind of section, or one of its sections alone.
fn genre(uri: &str) -> GenrePage {
    let Page::Browse(tiles) = browse() else { return GenrePage::default() };
    let shelf = |title: &str, cards: Vec<Card>| HomeSection { title: title.into(), uri: format!("spotify:section:{}", title.to_lowercase().replace(' ', "-")), total: 20, cards, ..Default::default() };
    let lists: Vec<Card> = PLAYLISTS.iter().map(list_card).collect();
    if uri.starts_with("spotify:section:") {
        let cards = lists.into_iter().chain(ALBUMS.iter().map(album_card)).collect();
        return GenrePage { title: "Popular playlists".into(), sections: vec![GenreSection { shelf: shelf("Popular playlists", cards), whole: true, ..Default::default() }], ..Default::default() };
    }
    let (title, color) = tiles.iter().find(|t| t.uri == uri).map_or(("Genre".to_string(), None), |t| (t.title.clone(), Some(t.color)));
    let sections = vec![
        GenreSection { shelf: shelf("Popular playlists", lists), ..Default::default() },
        GenreSection { shelf: shelf("New releases", ALBUMS.iter().map(album_card).collect()), ..Default::default() },
        GenreSection { shelf: shelf("Browse more", Vec::new()), tiles: tiles.clone(), whole: true, ..Default::default() },
        GenreSection { tiles, related: true, ..Default::default() },
    ];
    GenrePage { title, color, sections, ..Default::default() }
}
fn recents() -> Page {
    let cards = ALBUMS.iter().map(album_card).chain(PLAYLISTS.iter().map(list_card)).chain(ARTISTS.iter().map(artist_card));
    let mut items: Vec<RecentItem> = cards.map(|c| recent_item_from_card(&c)).collect();
    // One song on repeat, and the album it is from.
    let (song, album) = (recent_item_from_track(&all_tracks()[1]), items[0].clone());
    for (at, item) in [(0, &song), (3, &song), (4, &album), (8, &song)] {
        items.insert(at, item.clone())
    }
    for (i, item) in items.iter_mut().enumerate() {
        item.added_at = format!("2026-12-{:02}T19:00:00Z", 22 - i as u32 / 3)
    }
    Page::Recent(RecentsPage { total_count: items.len() as u64, items, next_offset: None })
}
fn words(uri: &str) -> Page {
    let timed = uri.ends_with("water1");
    let line = |(i, w): (usize, &&str)| {
        let start_ms = 9_000 + i as u64 * 5_400;
        let begins = w.char_indices().filter(|(at, _)| *at == 0 || w[..*at].ends_with(' '));
        let syllables = begins.enumerate().filter(|_| timed).map(|(n, (start, _))| lyrics::Syllable { start, start_ms: start_ms + n as u64 * 560, end_ms: None }).collect();
        lyrics::LyricLine { start_ms, words: w.to_string(), syllables, ..Default::default() }
    };
    let lines = LYRICS.iter().enumerate().map(line).collect();
    Page::Lyrics(lyrics::Lyrics { sync_type: if timed { "LINE_SYNCED" } else { "UNSYNCED" }.into(), lines, provider_display_name: Some("Rustify fixtures".into()), ..Default::default() })
}
fn build(r: &Route) -> Option<Page> {
    let item = |u: &str| -> Option<Page> {
        let id = u.rsplit(':').next()?;
        match u {
            LIKED => return Some(list(LIKED, "Liked Songs", "You", "", None, mix(11, 64))),
            BAD_EMPTY => return Some(list(u, "Новый плейлист", "You", "", None, Vec::new())),
            BAD_HUGE => return Some(list(u, "Everything, shuffled", "You", "", Some("m_late"), mix(17, 3000))),
            BAD_FIELDS => {
                let blank = Track { uri: "spotify:track:blank".into(), playable: true, ..Default::default() };
                return Some(Page::Album(AlbumPage { uri: u.into(), tracks: vec![blank.clone(), Track { title: LONG.into(), ..blank }], ..Default::default() }));
            }
            _ => (),
        }
        match u.split(':').nth(1)? {
            "album" => album(id),
            "artist" => artist(id),
            "show" => Some(show(id)),
            "episode" => match show("pod_city") { Page::Show(s, _) => s.episodes.into_iter().next().map(Page::Episode), _ => None },
            "track" => all_tracks().into_iter().find(|t| t.uri == u).map(Page::Track),
            _ => match PLAYLISTS.iter().find(|p| p.0 == id) {
                Some(p) => Some(list(u, p.1, p.2, p.3, Some(p.0), mix(5 + id.len(), 34))),
                None => Some(list(u, "Daily Mix", "Spotify", "Vera Lund, Ода, Juno Vale and more", Some("m_late"), mix(13, 50))),
            },
        }
    };
    match r {
        Route::Home(f) => Some(Page::Home(home(f))),
        Route::Search(q) if q.is_empty() => Some(browse()),
        Route::Search(q) => Some(search(q)),
        Route::Library(f) if f.is_empty() => Some(Page::Library(library())),
        Route::Library(_) => Some(Page::Library(LibraryV3 { items: library().items.into_iter().filter(|i| i.kind == LibraryKind::Playlist).collect(), total_count: 4 })),
        Route::Item(u, _) => item(u),
        Route::Cards(_) => None,
        Route::Genre(u) => Some(Page::Genre(genre(u))),
        Route::Author(_) => {
            let books = vec![show_card("book", "The Lighthouse Inventory", "Read by Tom Ashe")];
            let sections = vec![GenreSection { shelf: HomeSection { total: 1, cards: books, ..Default::default() }, whole: true, ..Default::default() }];
            Some(Page::Genre(GenrePage { title: "Tom Ashe".into(), about: "Writes about lamps, and about who puts them out.".into(), sections, ..Default::default() }))
        }
        Route::Section(uri) if home("").sections.iter().any(|s| s.uri == *uri) => {
            let s = home("").sections.into_iter().find(|s| s.uri == *uri)?;
            Some(Page::Cards(CardPage { title: s.title, cards: s.cards, ..Default::default() }))
        }
        Route::Section(_) => Some(Page::Cards(CardPage { title: "Whole shelf".into(), cards: ALBUMS.iter().map(album_card).chain(PLAYLISTS.iter().map(list_card)).collect(), ..Default::default() })),
        Route::Shelf(u, shelf) => {
            let cards = match shelf {
                ArtistShelf::Albums | ArtistShelf::Singles | ArtistShelf::Compilations => match item(u) {
                    Some(Page::Artist(a)) => match shelf {
                        ArtistShelf::Albums => a.albums,
                        ArtistShelf::Singles => a.singles,
                        ArtistShelf::Compilations => a.compilations,
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                },
                _ => ARTISTS.iter().map(artist_card).collect(),
            };
            Some(Page::Cards(CardPage { title: pages::shelf_title(*shelf, "Vera Lund"), cards, ..Default::default() }))
        }
        Route::Records(u) => match item(u) {
            Some(Page::Artist(a)) => Some(Page::Records(a)),
            _ => None,
        },
        Route::Recents(_) => Some(recents()),
        Route::Profile | Route::Settings => Some(Page::Profile(actions::UserProfile { uri: "spotify:user:mira".into(), username: "mira".into(), display_name: "Mira".into(), avatar: art("avatar"), ..Default::default() })),
        Route::Lyrics(u) => Some(words(u)),
        Route::User(u) => Some(Page::User(UserProfileView {
            uri: u.clone(),
            username: "loop".into(),
            display_name: "Loop Collective".into(),
            image: art("lime"),
            followers: 1_204,
            following: 38,
            location: "Tbilisi".into(),
            is_verified: true,
            bio: "Four people, two drum machines. New loops on Fridays.".into(),
            public_playlists: PLAYLISTS.iter().map(list_card).collect(),
            total_public_playlists: PLAYLISTS.len() as u64,
            recent_artists: ARTISTS.iter().take(6).map(artist_card).collect(),
            ..Default::default()
        })),
        Route::Files | Route::Themes | Route::Theme(_) => None,
    }
}
const MOODS: [&str; 16] = ["Fast", "Sad", "Aggressive", "Energetic", "Rap", "Alternative Pop", "Dark", "Alternative Rock", "Happy", "Chill", "Indie", "Melancholic", "Party", "Acoustic", "Dream Pop", "Electronic"];
pub fn moods() -> Vec<rustify_core::moods::Mood> {
    MOODS.iter().map(|m| rustify_core::moods::Mood { title: (*m).into(), query: format!("tags contains {}", m.to_lowercase()) }).collect()
}
/// Three of those for each song, the same on every run.
pub fn tags(uris: &[String]) -> HashMap<String, Vec<String>> {
    let of = |u: &String| {
        let n = u.bytes().fold(7usize, |n, b| n.wrapping_mul(31).wrapping_add(b as usize));
        [n, n / 7, n / 77].map(|n| MOODS[n % MOODS.len()].to_lowercase()).to_vec()
    };
    uris.iter().map(|u| (u.clone(), of(u))).collect()
}
/// A tempo between 118 and 133 and some key for each song, the same on every run.
pub fn tempos(uris: &[String]) -> HashMap<String, rustify_core::mix::Tempo> {
    let of = |u: &String| {
        let n = u.bytes().fold(7u32, |n, b| n.wrapping_mul(31).wrapping_add(b as u32));
        rustify_core::mix::Tempo { bpm: 118. + (n % 16) as f32, key: format!("{}{}", n / 16 % 12 + 1, if n % 2 == 0 { "A" } else { "B" }), color: None }
    };
    uris.iter().map(|u| (u.clone(), of(u))).collect()
}
pub fn grid(uri: &str) -> rustify_core::mix::Grid {
    let beat = 60_000. / tempos(&[uri.into()])[uri].bpm;
    let length = all_tracks().iter().find(|t| t.uri == uri).map_or(180_000, |t| t.duration_ms) as f32;
    let beats = (0..(length / beat) as usize).map(|n| ((n as f32 * beat) as u32, n % 4 == 0)).collect();
    let wave = (0..(length / 25.) as usize).map(|n| {
        let (kick, slow) = (1. - (n as f32 * 25. / beat).fract(), 0.6 + 0.4 * (n as f32 * 0.004).sin());
        [(230. * kick * slow) as u8, (120. * slow) as u8, 60]
    });
    rustify_core::mix::Grid { beats, wave: wave.collect() }
}
/// Answers a route from the fixtures. `None` means fixtures are off and the network applies.
pub async fn page(r: &Route) -> Option<Result<Page, SpotifyError>> {
    if !active() || *r == Route::Files {
        return None;
    }
    if r.uri() == BAD_ENDLESS {
        std::future::pending::<()>().await;
    }
    tokio::time::sleep(LATENCY).await;
    let offline = || SpotifyError::Io(std::io::Error::other("fixture: offline"));
    Some(if r.uri() == BAD_OFFLINE { Err(offline()) } else { build(r).ok_or_else(offline) })
}

#[test]
fn every_linked_page_exists() {
    let Page::Home(h) = build(&Route::home()).unwrap() else { panic!("home") };
    for c in h.sections.iter().flat_map(|s| &s.cards) {
        let route = Route::link(&c.uri).unwrap_or_else(|| panic!("no route for {}", c.uri));
        assert!(build(&route).is_some(), "{}", c.uri);
    }
    let uris: HashSet<_> = all_tracks().into_iter().map(|t| t.uri).collect();
    assert_eq!(uris.len(), all_tracks().len());
}
