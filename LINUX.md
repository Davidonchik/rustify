# Rustify for Linux

Download a package for x86_64 from [Releases](https://github.com/Davidonchik/rustify/releases/latest).
See the [installation commands](https://github.com/Davidonchik/rustify#download) for Debian, Fedora, Arch, and AppImage.

## Building from source

You need Rust (edition 2021), `pkg-config`, and the development packages:

```sh
sudo apt install build-essential pkg-config libasound2-dev libssl-dev \
  libxkbcommon-dev libwayland-dev libx11-dev libvulkan-dev libzstd-dev zlib1g-dev
cargo build --locked --release --workspace
./target/release/Rustify
```

Prebuilt packages are published to GitHub Releases by
`.github/workflows/release.yml`. You can also build them locally:

```sh
sudo apt install rpm libarchive-tools file curl zstd
bash scripts/package-linux.sh
# outputs in dist/linux: .deb, .rpm, Arch .pkg.tar.zst, AppImage, .tar.gz,
# raw binary for the in-app updater, and SHA256SUMS.txt
```

## Runtime dependencies (Ubuntu/Debian)

```sh
sudo apt install libasound2t64 libssl3t64 libxkbcommon0 libwayland-client0 \
  libx11-6 libvulkan1 libzstd1 zlib1g zenity xdg-utils
```

## Data

Settings, session, and cache: `~/.local/share/rustify` (`$XDG_DATA_HOME/rustify`).
Login uses the in-app OAuth device flow; the Windows Spotify session and
`dbrts` are not used on Linux.

## What works

- catalog, search, library, playlists, likes, queue, autoplay, and lyrics;
- Spotify Connect (beta): control playback and switch devices from the player bar;
- Ogg/FLAC/local file playback through PipeWire or PulseAudio, and straight through ALSA (`cpal`) where neither runs.
  Mixers and visualizers find the stream by `application.name` and `node.name` (`Rustify`) and `media.role` (`music`);
  `media.name` is the song;
- Basic/Pro equalizer and effects Underwater, Underwater Wave, Lo-Fi, Telephone, Echo, Chorus, Reverb;
- glass UI (Vulkan via wgpu, Wayland/X11 via winit);
- media keys and headphone controls via MPRIS2 (`org.mpris.MediaPlayer2.rustify`):
  Play/Pause/Next/Previous/Stop/Seek and track metadata for desktop widgets and panels;
- closing to the tray, on any bar with a StatusNotifier tray. Without one, closing quits. Starting Rustify again
  brings a hidden window back. The app id and X11 class for window rules are `rustify`;
- opening links via `xdg-open` and folder picking via `zenity`/`kdialog`;
- Discord Rich Presence via Unix sockets (`$XDG_RUNTIME_DIR`/`$TMPDIR`/`/tmp`).

## If the sound crackles

PipeWire needs realtime priority to deliver sound on time. Without it, any load on the CPU tears holes into the
sound of every app, not only of Rustify. Check with `journalctl --user -b -u pipewire | grep mod.rt`: if it says
`Realtime scheduling disabled`, install `rtkit` and log in again.

## Limitations

- Canvas video (MP4) is not decoded yet (stub instead of Windows Media Foundation);
- Widevine / MP4 video tracks are not supported;
- CI packages are built on Ubuntu 24.04 (glibc ≥ 2.39); local builds require the glibc of the build distribution.
