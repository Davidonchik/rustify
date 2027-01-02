# Rustify for Linux

Download a package for x86_64 from [Releases](https://github.com/Davidonchik/rustify/releases/latest).
See the [installation commands](https://github.com/Davidonchik/rustify#download) for Debian, Fedora, Arch, and AppImage.

The AppImage and the plain program have no installer, so at the first start they write their own desktop entry and icon to `~/.local/share`. Without it a Wayland desktop such as KDE shows its default picture instead of the Rustify icon. If you delete the program, the entry disappears from the menu.

> The base uses [MIT](LICENSE). The [Rustify Public Source and Binary License v1.0](docs/licensing-v1/LICENSE.md) permit personal noncommercial builds and restrict redistribution. Review the [separate component terms](docs/licensing-v1/THIRD-PARTY-NOTICES.md) before redistribution.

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

## Package repositories and stores

Rustify ships packages for the common Linux distribution and desktop app
channels. The existing `.deb`, `.rpm`, Arch `.pkg.tar.zst`, AppImage, and
`.tar.gz` assets stay on GitHub Releases; Flatpak and Snap bundles are attached
to the same release and covered by `SHA256SUMS.txt`.

### Arch Linux

Use the official Arch package. The optional [binary recipe](packaging/aur/PKGBUILD.in) is a template for an authorized packaging operator. It requires the exact published Linux tarball digest and a reviewed channel. It does not rebuild source. Publication is disabled.

### Flatpak

The local manifest builds the checked-out tree, including its matching legal documents. Use the official GitHub bundle for installation. External builds and store distribution require their own rights review and source pinning. See the [packaging notes](packaging/flatpak/README.md).

Flatpak permissions in the manifest cover network, Wayland/X11, PulseAudio,
GPU (`dri`), MPRIS, read-only `xdg-music`, and the Discord IPC socket. The
folder picker relies on `zenity`/`kdialog` from the host; it is not bundled in
the Flatpak sandbox.

### Snap Store

`snap/snapcraft.yaml` builds a strictly confined `core24` snap named `rustify`
using the GNOME extension (desktop, Wayland/X11, OpenGL, audio playback, MPRIS,
network, home, and removable-media interfaces). It installs `Rustify`,
`rustify-cli`, the desktop entry, AppStream metainfo, icon, and license/docs,
and uses the Rust snapcraft plugin with the stable toolchain.

```sh
# Local build on Linux (needs snapcraft):
snapcraft pack
sudo snap install --dangerous rustify_<version>_amd64.snap

# After the snap is published:
sudo snap install rustify
```

The Snap Store job requires separate distribution approval and store credentials. The Nix package includes resources with noncommercial restrictions. See the [release checklist](docs/LICENSING.md).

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
- shortcuts in other windows, off until you turn them on in **Settings → Keyboard**. On X11 Rustify holds the keys
  itself. On Wayland the desktop does, through the GlobalShortcuts portal (KDE Plasma, GNOME 48 and later, Hyprland):
  it asks once, and a press on a line in the settings opens its own window for the keys where it has one;
- closing to the tray, on any bar with a StatusNotifier tray. Without one, closing quits. Starting Rustify again
  brings a hidden window back. A few seconds after closing, everything that only a window needs leaves the memory.
  The app id and X11 class for window rules are `io.github.davidonchik.Rustify`;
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
