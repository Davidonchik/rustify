# Rustify 0.2.3

A focused update after 0.2.2: Canvas in every theme, playlist mixes synced from Spotify, tempo targets in BPM, and fixes across playback, Connect, downloads and the interface.

## What’s new

- **Canvas in every theme:** the Now Playing view shows the track’s Canvas video behind its header in Spotify, Liquid Glass and Apple Music, with the title and artists over it and a smooth fade into the panel.
- **Playlist Mix sync:** playlists with Mix enabled on Spotify bring their custom transitions into Rustify, and your own changes stay on this computer.
- **Tempo targets:** switch every song at once between percent and a target BPM, including from Auto.
- **Queue and window:** remove songs from the user queue, and Rustify remembers its window size and position between launches.

## Interface and themes

- The song details view now has the Canvas header, Lyrics preview, a compact About the artist card with follow button, Credits and Next in queue.
- Liquid Glass stays dark over bright covers instead of turning white on the glass panels.
- Check marks and plus buttons use each theme’s own symbols everywhere.
- Scroll bars stay clear of covers and rows, wheel scrolling stops bouncing at list edges, and Themes is aligned with Settings.
- The active Mix button is highlighted without a glow, the player bar leaves room for the quality line, and the library loading spinner is centered.
- Hover no longer passes through an overlay to the page below it.
- macOS finds Xcode 26+ for layered icons and treats miniaturized windows as minimized.

## Playback and Connect

- Tracks that stall while loading are skipped, and the load timeout only counts while waiting for a track.
- The sleep timer pauses a loading track when it expires, and track endings are caught even between sleep-timer polls.
- The current position is kept when no next track can play; unplayable tracks are skipped in the upcoming queue.
- Autoplay joins the queue without a context, shuffle repeat shows each queue position once, and removing queue items works from the user queue.
- When the last track ends, the playback position is preserved, including when the duration is unknown.
- Connect keeps a play from disappearing when a song is paused, moved or cut off, evicts stale tracks from the transfer cache, and keeps pending requests and metadata lookups in flight.
- Failed Connect lookups are retried, refused formats expire, and GraphQL errors and empty replies are rejected.
- 5.1 audio downmixes now include the center and surround channels.
- Starting a song while Rustify was hidden restores the window.
- Playback no longer crashes on AMD GPUs at startup; startup stages are recorded in the GPU trace for crash reports.

## Downloads, files and fixes

- Download exports keep Unicode file names within the filename byte limit, publish without replacing another file, and leave partial exports untouched.
- Removing downloads runs in a worker and saves the manifest before deleting offline audio.
- The selected download quality is used for cache lookups, and replacing a pinned file keeps the previous copy if the replacement fails.
- Local files show embedded cover art.
- OpenLyrics files are identified by their XML root, and XML character references are preserved.
- Lyrics word endings are found only where a word tag can end.
- Date added sorting respects UTC offsets and rejects invalid dates.
- Search continues loading tracks after a video-only page.
- Library refreshes Liked Songs changed on other devices, rejects incomplete saved status replies, and keeps saved playlist state in the list.
- Playlist editing keeps the reported total while previewing and keeps contributors with their rows.
- Settings keep damaged files when their backup fails.
- The CLI requires an explicit playlist visibility and rejects invalid playlist move destinations.
- Windows release builds can be signed through SignPath.

## Updating

Choose **Update Now** when prompted or open **Settings → Check for updates**. This works from 0.2.1 and earlier releases with the built-in updater.

> **Fork update-link limitation:** the Windows 0.2.3 fix build in this repository does not patch the built-in update link. It still uses the original `Davidonchik/rustify` release feed. Unless the original repository owner adds these fixes upstream, Rustify 0.2.4 and newer can still crash on the affected AMD Dx12 path.

## Downloads

| Platform | Files |
| --- | --- |
| Windows x64 | `Rustify-0.2.3-windows-x86_64-Setup.exe` (installer) or `Rustify-0.2.3-windows-x86_64.exe` (portable) |
| macOS 12+ (Apple Silicon and Intel) | `Rustify-0.2.3-macos-universal.dmg` or `.zip` |
| Linux x86_64 (glibc 2.39+) | `.deb`, `.rpm`, Arch `.pkg.tar.zst`, AppImage, Flatpak, Snap, `.tar.gz`, or the standalone binary |
| NixOS / Nix | `nix run github:Davidonchik/rustify` or `nix profile install github:Davidonchik/rustify` |

The macOS app is ad-hoc signed. See the [macOS guide](https://github.com/Davidonchik/rustify/blob/v0.2.3/MACOS.md#running-on-a-mac) for first-launch instructions.

[Full changelog](https://github.com/Davidonchik/rustify/compare/v0.2.2...v0.2.3) · [License and third-party resources](https://github.com/Davidonchik/rustify/tree/v0.2.3#license-and-third-party-resources)
