# Rustify 0.2.4

Changes since [v0.2.3](https://github.com/Davidonchik/rustify/releases/tag/v0.2.3).

## What’s new

- **Winter mode** adds falling snow that settles on controls. You can turn it off in Settings.
- **Shared playlists** refresh while you keep the page open, without overwriting newer local edits.
- **Lower memory use** when you search, switch pages or minimize the player.

## Playback and playlists

- Fixed a stall that could prevent playback from moving to the next song.
- Playlist Mix reads more transition settings from Spotify and keeps local overrides across restarts.
- Fixed missing artwork in local files with older ID3 picture tags.

## Interface and memory

- Snow falls away as you use the controls. The New Year greeting appears once from January 1 through January 7, 2027, in your local time zone. In subsequent years it appears on January 1.
- Search history keeps fewer full result sets in memory. Going back to an older search can reload it.
- Inactive artwork and closed popups release memory sooner. Minimized windows discard video frames, including late arrivals.
- Updated graphics initialization and recovery on Windows. The bundled Rustify Sans fonts are derived from Onest under the SIL Open Font License 1.1.

## Licensing and installation

Rustify uses [MIT for the base and the Rustify Public Source and Binary License v1.0 for contributions in Schedule A.1](https://github.com/Davidonchik/rustify/blob/v0.2.4/LICENSE). Personal noncommercial builds and use are permitted. Redistribution of covered code or binaries containing it requires authorization. Bundled resources, fonts and other components retain their own licenses, including noncommercial terms for certain resources. See THIRD-PARTY-NOTICES.md in the release. Save the documents via Settings → View license or print them with `rustify-cli --license`.

For a published build, verify the filenames and SHA-256 digests against [RUSTIFY-RELEASE.json](https://github.com/Davidonchik/rustify/releases/download/v0.2.4/RUSTIFY-RELEASE.json). That record is available only upon publication. Local test builds and CI artifacts are unofficial.
