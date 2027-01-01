<p align="center">
  <img src="assets/rustify_logo.png" width="104" alt="Rustify logo">
</p>

<h1 align="center">Rustify</h1>

<p align="center">
  <strong>English</strong>
  &nbsp;·&nbsp;
  <a href="README_RU.md">Русский</a>
</p>

<p align="center">
  <strong>An independent native Spotify client written in Rust — its own playback engine, catalog, and Liquid Glass UI.</strong>
</p>

<p align="center">
  <a href="https://github.com/Davidonchik/rustify/releases/latest"><img src="https://img.shields.io/github/v/release/Davidonchik/rustify?style=flat-square&label=release" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20Linux%20%7C%20macOS-5A67D8?style=flat-square" alt="Platforms: Windows, Linux, macOS">
  <img src="https://img.shields.io/badge/Rust-2021-000000?style=flat-square&logo=rust&logoColor=white" alt="Rust 2021">
  <a href="LICENSE">MIT + Rustify License</a> · <a href="docs/licensing-v1/THIRD-PARTY-NOTICES.md">Component licenses</a>
  <a href="https://buymeacoffee.com/Davidonchik"><img src="https://img.shields.io/badge/Buy%20Me%20a%20Coffee-FFDD00?style=flat-square&amp;logo=buymeacoffee&amp;logoColor=black" alt="Buy Me a Coffee"></a>
  <a href="https://t.me/rustify_official"><img src="https://img.shields.io/badge/Telegram-@rustify__official-26A5E4?style=flat-square&amp;logo=telegram&amp;logoColor=white" alt="Telegram: @rustify_official"></a>
</p>

<p align="center">
  <a href="#download"><strong>Download</strong></a>
  &nbsp;·&nbsp;
  <a href="https://buymeacoffee.com/Davidonchik"><strong>Buy me a coffee</strong></a>
  &nbsp;·&nbsp;
  <a href="https://t.me/rustify_official">Telegram</a>
  &nbsp;·&nbsp;
  <a href="LINUX.md">Linux notes</a>
  &nbsp;·&nbsp;
  <a href="MACOS.md">macOS notes</a>
</p>

<p align="center">
  <img src="docs/screenshots/home.png" alt="Rustify home screen" width="100%">
</p>

Rustify is not affiliated with Spotify AB. Playback, login, catalog, caching, and audio processing are implemented in this project; the app does not require the official Spotify client to be installed.

## Screenshots

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/artist.png" alt="Artist page — Juno Vale">
      <br>
      <sub><b>Artist pages</b> — top tracks, albums, singles, bio and verified badges</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/equalizer.png" alt="Equalizer — 6-band Basic mode with Underwater effect">
      <br>
      <sub><b>Equalizer &amp; effects</b> — 6/12 bands, presets, auto preamp, limiter, spectrum and effects</sub>
    </td>
  </tr>
</table>

## Download

<!-- downloads:start -->
<table align="center">
  <tr>
    <td align="center" valign="top" width="30%">
      <br>
      <img src="docs/downloads/windows.svg" width="60" alt=""><br>
      <strong>Windows</strong><br>
      <sub>x64 · Setup</sub><br><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-windows-x86_64-Setup.exe"><img src="docs/downloads/download.svg" width="154" alt="Download Rustify for Windows"></a>
      <br><br>
      <a href="#windows-installation">How to install</a>
    </td>
    <td align="center" valign="top" width="30%">
      <br>
      <img src="docs/downloads/macos.svg" width="60" alt=""><br>
      <strong>macOS</strong><br>
      <sub>Apple silicon &amp; Intel · 12+</sub><br><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-macos-universal.dmg"><img src="docs/downloads/download.svg" width="154" alt="Download Rustify for macOS (DMG)"></a>
      <br><br>
      <a href="MACOS.md#running-on-a-mac">First launch</a>
    </td>
    <td align="center" valign="top" width="40%">
      <br>
      <img src="docs/downloads/linux.svg" width="60" alt=""><br>
      <strong>Linux</strong><br>
      <sub>x86_64 · glibc 2.39+</sub><br><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify_0.2.4_amd64.deb"><b>Ubuntu / Debian</b> · DEB</a><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify-0.2.4-1.x86_64.rpm"><b>Fedora</b> · RPM</a><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify-0.2.4-1-x86_64.pkg.tar.zst"><b>Arch / Manjaro</b> · PKG</a><br>
      <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-x86_64.AppImage"><b>Other distros</b> · AppImage</a>
    </td>
  </tr>
</table>

<p align="center">
  <a href="https://github.com/Davidonchik/rustify/releases/tag/v0.2.4">Rustify 0.2.4</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-windows-x86_64.exe">Windows portable</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-macos-universal.zip">macOS ZIP</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify-0.2.4-linux-x86_64.tar.gz">Linux tar.gz</a>
  &nbsp;·&nbsp; <a href="https://github.com/Davidonchik/rustify/releases/download/v0.2.4/SHA256SUMS.txt">SHA-256 checksums</a>
</p>

<details>
<summary><strong>Linux terminal commands</strong> · Download and install by distribution</summary>

Choose one block. The packages add Rustify to your application menu. AppImage runs from the folder where you save it.

**Ubuntu 24.04+ / Debian 13+**

```sh
curl -fLO https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify_0.2.4_amd64.deb &&
sudo apt install ./rustify_0.2.4_amd64.deb
```

**Fedora**

```sh
curl -fLO https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify-0.2.4-1.x86_64.rpm &&
sudo dnf install ./rustify-0.2.4-1.x86_64.rpm
```

**Arch Linux / Manjaro**

```sh
curl -fLO https://github.com/Davidonchik/rustify/releases/download/v0.2.4/rustify-0.2.4-1-x86_64.pkg.tar.zst &&
sudo pacman -U ./rustify-0.2.4-1-x86_64.pkg.tar.zst
```

**AppImage** · No root access required

```sh
curl -fLo Rustify.AppImage https://github.com/Davidonchik/rustify/releases/download/v0.2.4/Rustify-0.2.4-x86_64.AppImage &&
chmod +x Rustify.AppImage &&
./Rustify.AppImage
```

For a per-user installation, extract the Linux tar.gz and run `./install.sh` inside the extracted folder. See the [Linux guide](LINUX.md) for runtime dependencies and build instructions.

</details>
<!-- downloads:end -->

### NixOS / Nix (flake)

> Before redistributing a build, check the [component terms](docs/licensing-v1/THIRD-PARTY-NOTICES.md).

For authorized development only, Nix requires explicit permission to evaluate an unfree package.

```sh
nix run github:Davidonchik/rustify
```

Install it into your profile:

```sh
nix profile install github:Davidonchik/rustify
```

Or add it as a flake input:

```nix
inputs.rustify.url = "github:Davidonchik/rustify";
# ...
environment.systemPackages = [ inputs.rustify.packages.${pkgs.system}.default ];
```

The `.deb`, `.rpm`, Arch, AppImage, and `.tar.gz` downloads remain the standard Linux packages for other distributions.

### Linux package repositories

Rustify also includes packaging and release automation for Linux repositories and desktop stores:

- **AUR:** automatic publication is disabled.
- **Flatpak / Flathub:** `io.github.davidonchik.Rustify`, with a `.flatpak` bundle attached to each GitHub Release and a checkout-based manifest in `packaging/flatpak/`
- **Snap Store:** `rustify` from `snap/snapcraft.yaml`, with a `.snap` bundle attached to each release and store upload only after distribution approval and credential setup
- **Nix / NixOS:** unfree package for authorized development

The packages share the desktop entry, icon, and AppStream metainfo for `io.github.davidonchik.Rustify`. See [LINUX.md](LINUX.md#package-repositories-and-stores) for packaging and distribution requirements.

## Features

- OAuth device-flow login;
- Home with filters, search, library, playlists, albums, artists, and podcasts;
- Podcasts at half to three times their speed, which go on where you stopped;
- queue, shuffle, Smart Shuffle with similar songs, repeat, autoplay, and smooth track transitions;
- Incremental playback of Ogg Vorbis, FLAC, and local files with a small audio buffer and a disk cache;
- all songs equally loud, like in Spotify, with the levels Loud, Normal and Quiet;
- Basic/Pro equalizer (6/12 bands), presets, auto preamp, limiter, spectrum, and effects: Underwater, Underwater Wave, Lo-Fi, Telephone, Echo, Chorus, Reverb;
- Three versions of the interface, Spotify, Liquid Glass and Apple Music, chosen on the first start and on the **Themes** page;
- 39 languages, and the first start picks the one your system is in;
- [Themes](#themes): three themes, a gallery of color themes made by people, and CSS for changes of your own;
- Mix: songs of a playlist or an album blend into each other on the beat, with tempo, key and an editor for every transition;
- Songs in another key or at another tempo, each without changing the other: press the BPM or the key on the player;
- Lyrics from Spotify and LRCLIB, highlighted by word, by line, or as a fill;
- Furigana above kanji, and Japanese, Korean and Chinese lyrics in Latin letters, worked out offline;
- Canvas and Discord Rich Presence with a built-in application;
- system media keys and headphone controls: SMTC on Windows, MPRIS2 on Linux, Now Playing on macOS;
- shortcuts of your choice, in Rustify and in other windows: turn on **Settings → Keyboard → Shortcuts in other windows**;
- Spotify DJ for eligible Premium accounts: open DJ beside the volume slider, then type a request, pick a suggestion, or let DJ choose. The button that sends a request also stops it while DJ is still thinking. DJ's spoken introductions bypass the music equalizer. Use **Skip speech** to skip one introduction or **Auto-skip voice** to skip all of them;
- [Spotify Connect (beta)](#spotify-connect-beta) for two-way playback control and device switching;
- GitHub Releases auto-updates in an iOS-style sheet: **Update Now / Not Now**, download progress/pause, and SHA-256 verification;
- one running copy: launching Rustify again brings the open window forward, and reinstalling closes it automatically;
- Windows: per-user installer and portable `.exe`; Linux: `.deb`, `.rpm`, `.pkg.tar.zst`, AppImage, `.tar.gz`, Flatpak, Snap, AUR, and NixOS/Nix flake; macOS: universal `.dmg` and `.zip`.

## Themes

**Themes** in the side panel, or the palette in the bar of the Spotify version, shows the gallery:

- **Themes** are whole looks: where things are, how they are drawn and how they move. They are written in Rust and part of the app. Spotify and Liquid Glass are ours, and Apple Music by [Glongq](https://github.com/Glongq) looks and works like the app on a Mac, light or dark. A press on a card opens its page with pictures, and **Use theme** on the picture puts it on. Every theme has settings of its own on the **Appearance** tab, such as its glass, corners and sizes, next to the zoom level and the performance.
- **Color themes** only change colors. Each theme keeps the colors chosen for it; **Default** goes back to the colors of the theme. In Liquid Glass the background comes from the music, or from the color theme if you like that better.

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/themes.png" alt="Themes — whole looks and the color theme gallery">
      <br>
      <sub><b>Themes</b> — Spotify, Liquid Glass and Apple Music, with the gallery of color themes</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/colors.png" alt="Color themes — each theme keeps its own palette">
      <br>
      <sub><b>Color themes</b> — each theme keeps its own palette; edit one or start your own</sub>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/appearance.png" alt="Theme settings — corners, sizes and options for each theme">
      <br>
      <sub><b>Theme settings</b> — corners, sizes, glass and the options of each theme</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/apple-music.png" alt="Apple Music theme">
      <br>
      <sub><b>Apple Music</b> — light or dark, with its own layout and controls</sub>
    </td>
  </tr>
</table>

**New color theme** starts one of your own with the colors you have now. You change them on its page, and **Suggest for everyone** there puts it on GitHub. A new theme is a pull request with Rust code and comes to everybody with the next version. **Copy guide for an AI** copies what an assistant needs to know for either. See [themes/README.md](themes/README.md).

**Custom CSS** at the end of the page is for changes of your own that lie over every theme.

Rustify loads the gallery and its pictures from this repository when you open the page. Its files only hold numbers and colors and cannot run code or load anything.

## Discord Rich Presence

Open the Discord desktop app and enable **Settings → Discord Rich Presence → Share listening activity** in Rustify. Rustify uses its registered Discord application (`1583970475883626640`) through [Discord's desktop RPC](https://docs.discord.com/developers/discord-social-sdk/development-guides/setting-rich-presence#rich-presence-without-authentication). No bot token or separate launcher is needed.

The activity shows the title, artist, and playback progress. For public Spotify tracks and episodes, click the title or cover art to open Spotify. The **GitHub** button opens the [Rustify repository](https://github.com/Davidonchik/rustify). Discord only shows this button to other viewers. Pausing or stopping playback clears the activity. Resuming restores it at the current track position. Discord's Activity Privacy settings control who can see it.

**Show in Discord as** chooses whose activity Discord shows:

- **Rustify** (default): the activity described above. Spotify Connect uses a private session then, so Spotify's own card does not appear next to it.
- **Spotify**: the usual Spotify activity, which services like Lanyard read too. Rustify sends nothing to Discord itself. Link Spotify in Discord under **Connections**, turn on showing it as your status there, and keep Spotify Connect (beta) on in Rustify.

Completed plays can appear in Spotify listening history, Last.fm, and Wrapped with either choice.

## Spotify Connect (beta)

Sign in to the same Spotify account on both devices and enable **Settings → Playback → Spotify Connect (beta)** in Rustify.

- To control Rustify from your phone, select **Rustify** in Spotify’s device picker.
- To control another device from Rustify, start playback on that device and use Rustify’s player bar.
- To move playback, open **Devices** in the player bar and choose a device.
- To play something else in Rustify than in the Spotify app, turn off **Sync with Connect** at the bottom of the same panel. It is the same switch as in the settings.

Remote volume control depends on the device. If the slider is disabled, adjust the volume on the device playing the music.

## Proxy

Choose the proxy in **Settings → Proxy**, or with **Proxy settings** on the sign-in screen:

- **Auto** (default) uses the system proxy on Windows and macOS, and the `HTTPS_PROXY` and `ALL_PROXY` variables on every system. It does not read PAC scripts or a system proxy that is SOCKS only.
- **No proxy** always connects directly.
- **HTTP**, **SOCKS4**, and **SOCKS5** need a host and a port. HTTP and SOCKS5 also take a username and password. A SOCKS5 proxy looks up host names itself; with SOCKS4 your system does.

**Apply and reconnect** stops playback and running downloads, and connects to Spotify again. The choice covers everything Rustify loads, including Spotify Connect and updates. The password is stored like your sign-in: encrypted on Windows and macOS, in a file only you can read on Linux.

## Windows installation

Run the portable `.exe` directly or use **Setup** to install Rustify for your Windows account.

Open **Setup** or choose **Settings → Install Rustify** in a portable copy. The default folder is `%LOCALAPPDATA%\Programs\Rustify`. Click the free space indicator to switch drives, or use **Browse** to choose a folder. The bar shows how much space is in use. Setup adds a Start menu shortcut and, by default, a desktop shortcut. Rustify opens automatically when installation finishes. You can delete the downloaded installer afterwards.

Updates replace `Rustify.exe` in place and show a short list of changes once on Home. Reinstalling closes any open Rustify window before replacing the app, and launching Rustify while it is already open brings that window forward. To remove the app, use **Settings → Apps → Installed apps** in Windows. Uninstalling keeps your local data and sign-in. Sign out first if you want to remove the saved Rustify session.

## Platforms

| OS | Build / run |
| --- | --- |
| Windows | `cargo build --locked --release --workspace`, then run `target\release\Rustify.exe`. Run `.\scripts\package-windows.ps1` to create both downloads in `dist\windows`. |
| Linux | Build from source with `cargo build --release --workspace`; dependencies and run notes are in [LINUX.md](LINUX.md) |
| macOS | The GitHub Actions workflow `.github/workflows/release.yml` builds universal `.app`/`.dmg`/`.zip` bundles; see [MACOS.md](MACOS.md) |

## Building from source

> Before redistributing a build, check the [component terms](docs/licensing-v1/THIRD-PARTY-NOTICES.md).

You need Rust (edition 2021) and the system audio/graphics libraries:

- Linux: `libasound2-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libx11-dev`, `libvulkan-dev`, `libssl-dev`, `build-essential`, `pkg-config`;
- macOS: Xcode Command Line Tools (CI uses `macos-15-intel`);
- Windows: MSVC toolchain and Windows SDK.

```sh
cargo build --release --workspace
cargo test --offline --workspace
```

## Support

Rustify is a free, independent project. If you find it useful, you can support development on [Buy Me a Coffee](https://buymeacoffee.com/Davidonchik).

## Community

Updates and discussion: [Telegram — @rustify_official](https://t.me/rustify_official).

## Data and privacy

On Windows, Rustify can use the login of the official Spotify app, so you may be signed in without typing a code. It does this when you have not signed in to Rustify yet, when both apps have the same account, and when Spotify has ended Rustify's own login. For this it reads `%LOCALAPPDATA%\Spotify\dbrts`. It never changes that file, and the login is sent to Spotify only. After you sign out of Rustify, it stays signed out until you sign in again.

Spotify Connect is enabled by default. It registers this installation with Spotify and shares playback state, including the current Spotify track, position, volume, and upcoming tracks. Local files are excluded. You can turn it off in **Settings → Playback** or under the devices.

When Connect is enabled, Rustify also reports completed plays to Spotify (recently played / play history, stream summaries, and listening-activity presence) so Recents, Last.fm and stats match the official client. It sends two playback events plus resume-point and presence updates per play, not the full desktop telemetry stream.

Rustify keeps a local `connect.log` in its data directory for troubleshooting. It records timestamps, connection and playback events, status codes, and retry delays. It resets at 64 KiB and excludes tokens, device IDs, and track details.

Tokens and settings are stored locally:

- Windows: `%LOCALAPPDATA%\rustify`
- Linux: `~/.local/share/rustify` (`$XDG_DATA_HOME/rustify`)
- macOS: `~/Library/Application Support/rustify`

Tokens, keys, and `session.json` are never committed to the repository.

## Code signing

Windows releases can be signed only under an approved plan for the included components. Check the actual package signature and the [signing policy](CODE_SIGNING.md).

## Limitations

- Widevine / MP4 video tracks (music videos, video podcasts) are not supported;
- audiobooks on a free account may require Premium (PlayPlay license 403);
- Connect is experimental. Remote queue reordering, local network pairing, and Jam are unavailable;
- Spotify DJ plays spoken introductions between tracks.

## License and third-party resources

The Rustify base and ordinary fixes are under [MIT](LICENSE). Keep the copyright and permission notices. The [Rustify Public Source and Binary License v1.0](docs/licensing-v1/LICENSE.md) covers the original contributions listed in Schedule A.1, currently the PlayPlay engine in `crates/rustify-core/src/playplay/block.rs`, `crates/rustify-core/src/playplay/mod.rs` and `crates/rustify-core/src/playplay/winvm.rs`, and `crates/rustify/src/winter.rs` and `crates/rustify/src/winter/snow.rs`. Personal noncommercial builds and use are permitted. Porting these modules or distributing copies, including builds containing them, requires written permission unless independently authorized. See [licensing history](docs/LICENSING.md).

Distributed builds include separate components such as the PlayPlay snapshot and tables derived from the Spotify 1.3.14.3042 Windows client, Onest-based fonts under SIL OFL 1.1, Symphonia components under MPL 2.0, IPADIC and Unihan data. Check the [component licenses](docs/licensing-v1/THIRD-PARTY-NOTICES.md) before redistributing builds.

Rustify is an independent, unofficial client. Spotify does not develop or sponsor this project. The MIT grant gives no rights to Spotify services, trademarks or content.

### Licensing and permissions

Use the [official Rustify contact form](https://contact.rustify.fearlink.cc/) to request written permission, verify a grant or send a formal notice. A request alone grants no permission.

Use **Settings → View license** or `Rustify --license` to save the documents. `rustify-cli --license` prints them.
