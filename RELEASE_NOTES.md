# Rustify 0.2.1

The first stable version since 0.1.8. It has everything from 0.2.0-alpha.1 and what was added and fixed after it. There is no 0.2.0.

## What’s new

- **Two looks and a gallery of themes:** choose between Spotify and Liquid Glass, and put on themes and color themes that people share. New ones arrive in the gallery without an update of Rustify. You can also make your own in the app and see every change at once.
- **Mix and songs in another key:** songs of a playlist blend into each other on the beat, with an editor for every transition, and go on into the songs autoplay adds. Any song can play up to 12 semitones higher or lower at the same tempo.
- **Downloads, lyrics and devices:** keep playlists and albums for offline, and follow the lyrics word by word. Give your devices names, or turn off “Sync with Connect” under Devices to play something else in Rustify than in the Spotify app.
- **39 languages:** English, Russian, Polish, German and Spanish have company now, from Portuguese for Brazil and for Portugal to Japanese, Turkish, Ukrainian, Arabic and Hindi. Rustify starts in the language of your system, and Settings has the whole list.

## Interface

- The Spotify version has the sidebar, profiles, now-playing view and scroll bars of the desktop app.
- Liquid Glass has a player over the whole width, search and navigation above every page, and settings for transparency, blur, refraction, edges and corners.
- Menus grow out of their button and flow back into it. Covers and lyrics move to their places instead of jumping.
- DJ is a conversation with ideas to pick from, and its button stops a request that is still running.
- Every shortcut can be changed, and eight of them can work in other windows on Windows, macOS, X11 and Wayland.
- Genres and the categories of Browse have pages with their playlists, and a genre in the search results can be played right there.
- Settings have a search, a zoom level and colors for single elements.
- Drag an album, a playlist, an artist or a podcast into the library to save it.
- In Liquid Glass the panel on the right can be made wider and narrower too, and corners follow one set of radii.
- The new languages are Arabic, Bulgarian, Chinese (simplified and traditional), Croatian, Czech, Danish, Dutch, Estonian, Filipino, Finnish, French, Greek, Hebrew, Hindi, Hungarian, Indonesian, Italian, Japanese, Korean, Latvian, Lithuanian, Malay, Norwegian, Portuguese (Brazil and Portugal), Romanian, Serbian, Slovak, Swedish, Thai, Turkish, Ukrainian and Vietnamese. If something reads wrong in yours, [tell us](https://github.com/Davidonchik/rustify/issues).

## Music and lyrics

- Lyrics from Spotify and LRCLIB light up by word, by line or as a fill, with overlapping voices, furigana above kanji, and Japanese, Korean and Chinese in Latin letters.
- Lyrics follow the sound you hear. On Windows they were a tenth of a second ahead of it, also after a click on a line.
- Lines of lyrics that are timed wrong are put where they are sung when other records of the song agree on it.
- The player shows tempo, key and the audio format of a song. A part of it can be repeated from A to B.
- Drop audio files on the window to add them to your library. Tags are read from the files, also in Windows-1251.
- Damaged music files no longer crash the app, and saved songs open in other players.
- A broken theme or lyrics of an absurd length no longer freeze the window.
- Podcasts start with the oldest episode, in an order you can change, and playlists can have a cover of your own.

## Faster and lighter

- Automatic performance draws fewer frames and simpler glass when motion takes too much of the graphics card or the processor. It is on by default.
- A window closed to the tray gives its memory back: 2 to 5 MB instead of 114 MB in the Task Manager on the computer we measured.
- After a driver update or crash the window goes on with a new graphics device.

## Systems

- **Windows:** buttons on the taskbar preview, covers in the media controls, full screen over the taskbar, and a proxy setting that also works on the other systems.
- **macOS:** covers in Now Playing, a clear title bar, and the sign-in kept in the Keychain.
- **Linux:** sound through PipeWire and PulseAudio, volume over MPRIS2, the clipboard on Wayland, and Flatpak and Snap packages.
- Discord can show either Rustify or your usual Spotify activity.
- Setup, updates, the tray and local files got many fixes from several rounds of testing.

## Thanks

To everyone whose code is in this version: @aldinal21, @Asnalstan, @carlxwj, @Cynredox, @Erorr40, @InferTop4ik, @Iv44n, @l-limon-l, @nytrek, @spiderkarasXD, @Terru03, @TryCoffee, @xaliazhar and @xxnetme.

## Updating

Choose **Update Now** when prompted or open **Settings → Check for updates**. This works from 0.1.8 and from 0.2.0-alpha.1.

## Downloads

| Platform | Files |
| --- | --- |
| Windows x64 | `Rustify-0.2.1-windows-x86_64-Setup.exe` (installer) or `Rustify-0.2.1-windows-x86_64.exe` (portable) |
| macOS 12+ (Apple Silicon and Intel) | `Rustify-0.2.1-macos-universal.dmg` or `.zip` |
| Linux x86_64 (glibc 2.39+) | `.deb`, `.rpm`, Arch `.pkg.tar.zst`, AppImage, Flatpak, Snap, `.tar.gz`, or the standalone binary |
| NixOS / Nix | `nix run github:Davidonchik/rustify` or `nix profile install github:Davidonchik/rustify` |

The macOS app is ad-hoc signed. See the [macOS guide](https://github.com/Davidonchik/rustify/blob/v0.2.1/MACOS.md#running-on-a-mac) for first-launch instructions.

[Full changelog](https://github.com/Davidonchik/rustify/compare/v0.1.8...v0.2.1) · [License and third-party resources](https://github.com/Davidonchik/rustify/tree/v0.2.1#license-and-third-party-resources)
