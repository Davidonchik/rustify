//! Made-up music. No file, no network: covers are drawn in [`crate::art`].

use crate::library::Kind;

pub struct Track {
    pub title: &'static str,
    pub artist: &'static str,
    /// Index into [`COLLECTIONS`] of the album, whose cover the track wears.
    pub album: usize,
    pub seconds: u32,
}

pub struct Collection {
    pub name: &'static str,
    /// The artist of an album, a short description of a playlist.
    pub by: &'static str,
    pub kind: Kind,
    pub tracks: &'static [usize],
}

pub const GENRES: &[(&str, u32)] = &[
    ("Electronic", 0x7b4dff),
    ("Indie", 0xe0567a),
    ("Ambient", 0x2f8f9d),
    ("Rock", 0xb3404a),
    ("Jazz", 0x3f6fc4),
    ("Folk", 0x4f8a52),
];

/// The genre of an album, for the search tiles.
pub fn genre(album: usize) -> &'static str {
    ["Electronic", "Ambient", "Indie", "Rock", "Jazz", "Folk"][album % 6]
}

const fn t(title: &'static str, artist: &'static str, album: usize, seconds: u32) -> Track {
    Track {
        title,
        artist,
        album,
        seconds,
    }
}

pub const TRACKS: &[Track] = &[
    t("Glass Tides", "Nova Harbor", 0, 214),
    t("Signal in the Fog", "Nova Harbor", 0, 187),
    t("Undertow Lights", "Nova Harbor", 0, 241),
    t("Harbor Sleeps", "Nova Harbor", 0, 198),
    t("Slow Orbit", "Paper Satellites", 1, 263),
    t("Apogee", "Paper Satellites", 1, 205),
    t("Cardboard Moons", "Paper Satellites", 1, 232),
    t("Telemetry for Two", "Paper Satellites", 1, 176),
    t("Violet Hour", "Mira Vale", 2, 194),
    t("Letters I Never Posted", "Mira Vale", 2, 222),
    t("Paper Lantern", "Mira Vale", 2, 181),
    t("Come Home Sideways", "Mira Vale", 2, 209),
    t("Static Bloom", "The Amber Static", 3, 230),
    t("Rust and Honey", "The Amber Static", 3, 201),
    t("Overdrive Summer", "The Amber Static", 3, 188),
    t("Last Exit Neon", "The Amber Static", 3, 256),
    t("Blue Room Waltz", "Juno Marlow", 4, 247),
    t("Midnight Espresso", "Juno Marlow", 4, 219),
    t("Rain on the Upright", "Juno Marlow", 4, 273),
    t("Quarter Past Blue", "Juno Marlow", 4, 192),
    t("Cedar Road", "Low Tide Club", 5, 203),
    t("Salt on the Window", "Low Tide Club", 5, 216),
    t("Orchard Fire", "Low Tide Club", 5, 184),
    t("The Long Way Down to the Water", "Low Tide Club", 5, 298),
];

const fn c(
    name: &'static str,
    by: &'static str,
    kind: Kind,
    tracks: &'static [usize],
) -> Collection {
    Collection {
        name,
        by,
        kind,
        tracks,
    }
}

/// The first six are the albums, in the order [`Track::album`] counts them.
pub const COLLECTIONS: &[Collection] = &[
    c(
        "Lighthouse Frequencies",
        "Nova Harbor",
        Kind::Album,
        &[0, 1, 2, 3],
    ),
    c("Low Earth", "Paper Satellites", Kind::Album, &[4, 5, 6, 7]),
    c("Violet Hour", "Mira Vale", Kind::Album, &[8, 9, 10, 11]),
    c(
        "Amber Signals",
        "The Amber Static",
        Kind::Album,
        &[12, 13, 14, 15],
    ),
    c(
        "After the Last Set",
        "Juno Marlow",
        Kind::Album,
        &[16, 17, 18, 19],
    ),
    c(
        "Shorelines",
        "Low Tide Club",
        Kind::Album,
        &[20, 21, 22, 23],
    ),
    c(
        "Night Drive",
        "Neon roads after dark",
        Kind::Playlist,
        &[0, 12, 5, 15, 2, 14, 8, 1],
    ),
    c(
        "Deep Focus",
        "Quiet enough to think",
        Kind::Playlist,
        &[4, 18, 3, 6, 19, 7, 16],
    ),
    c(
        "Sunday Slow",
        "Coffee and open windows",
        Kind::Playlist,
        &[20, 9, 17, 10, 21, 16],
    ),
    c(
        "Fresh Static",
        "Loud new favourites",
        Kind::Playlist,
        &[14, 13, 22, 1, 12],
    ),
    c(
        "Rainy Window Songs",
        "For grey afternoons",
        Kind::Playlist,
        &[18, 21, 11, 3, 23, 9],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_album_holds_its_own_tracks() {
        for (i, c) in COLLECTIONS.iter().enumerate() {
            assert!(c.tracks.iter().all(|&n| n < TRACKS.len()));
            assert!(c.kind != Kind::Album || c.tracks.iter().all(|&n| TRACKS[n].album == i));
        }
    }
}
