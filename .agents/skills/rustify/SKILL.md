---
name: rustify
description: Map of the Rustify code, how to build and test it, and the rules its UI, languages, settings and pull requests follow. Use before changing or reviewing anything in this repository. For a theme or a color theme read themes/AGENTS.md first.
---

# Rustify

A desktop app for Spotify on Windows, Linux and macOS, written in Rust with a UI library of its own.
Somebody who asked for a theme needs [themes/AGENTS.md](../../../themes/AGENTS.md) first. A theme is written
in Rust, so what is here goes for it too. A color theme is one CSS file and needs nothing from here.

## Where things are

| Path | Contents |
| --- | --- |
| `crates/rustify` | Desktop app |
| `crates/rustify-player` | The only audio engine: queue, playback, loading of songs |
| `crates/rustify-audio` | Decoding, output, equalizer and effects |
| `crates/rustify-core` | Sign-in, requests to Spotify, caches, lyrics, local files |
| `crates/rustify-proto` | Definitions of Spotify's messages |
| `crates/rustify-cli` | Command line client, also for live checks |
| `vendor/rust-glass` | UI library: windows, drawing, widgets, text. Change it for a missing part or a bug, not for the look of one page |
| `themes` | Color themes of the gallery, and the guides for themes |

In `crates/rustify/src`:

- `main.rs` holds the window and `Desk`, the state of the app. `session.rs` handles events and pages,
  `worker.rs` everything that waits for the network, `model.rs` the settings (`Extras`) and what is open
  (`View`).
- `shell.rs`, `library.rs`, `pages.rs`, `playback.rs`, `stage.rs` and `menus.rs` draw the glass version,
  `spotify.rs`, `sidebar.rs` and `toolbar.rs` what is different in the Spotify version, and `apple.rs` what
  is different in Apple Music. All share the widgets of `ui_kit.rs`.
- `css.rs` and `themes.rs` are colors and themes, `appearance.rs` is the tab with the settings of each theme,
  `lab` is the test bench for the UI.

The app keeps its files in `%LOCALAPPDATA%\rustify`, `~/.local/share/rustify` or
`~/Library/Application Support/rustify`. They hold the account of the person you work for: do not read,
print or change them.

## Build and test

```sh
cargo test --locked --workspace          # needs no account, network or sound card
cargo test --locked -p rustify -- css    # only tests with "css" in their name
cargo build --release --locked -p rustify
```

- Tests marked `#[ignore]` need what is written there. Those that need a signed-in account run only when
  the person asks for it.
- `scripts/ui-lab.sh walk <name>` clicks through the UI on made-up data and saves pictures (Linux, also in
  WSL, and `scripts/ui-lab-macos.sh` on a Mac). Look at the pictures of all three versions after a change to
  the UI. The walks are in `crates/rustify/src/lab/walk.rs`.
- The **Test** workflow has to pass on all three systems. Code for one of them goes behind `#[cfg(...)]`,
  and the others must still compile.
- After a change to `Cargo.lock` run `python scripts/generate-flatpak-sources.py`. A new dependency needs
  a good reason.

## Rules

- **Both versions.** A change to the UI has to look right in Liquid Glass and in Spotify, in a small
  window, and with a theme. Take colors from `accent_color()`, `text_color()` and `muted_color()`, and
  widgets from `ui_kit.rs`.
- **Languages.** Text goes through `tr("...")` with the English text as the key, or `tf` with values. A new
  key needs a translation in every language of `crates/rustify/src/i18n`, and a test compares them. What
  follows `|` in a key tells two meanings apart and is not shown.
- **Settings.** A new field of `Extras` needs a default that keeps the behavior of older settings files. What only
  concerns the look of one theme is no field but a line in the `SETTINGS` of that theme, see `appearance.rs`.
- **Motion.** Use `animate` and `animate_bool`, with an ID that stays the same. The app draws only when
  something changes: ask for the next frame with `request_repaint` or `request_repaint_after`, and stop
  asking when nothing moves.
- **Waiting.** Nothing that reads a disk or the network runs while a page is drawn. Send it to `Jobs` and
  take the answer as an `Event`.
- **Accessibility.** Everything that can be pressed has a name and works with the keyboard. `hit` and the
  widgets do both.
- **Playback.** There is one audio engine, `rustify_player::Player`. No second one, no `ffmpeg`.
- **Style.** Look at the code around and write like it. Do not run `cargo fmt`: the code is not formatted
  with it, and the change would be lost among thousands of lines. Comments say why, not what.

## Pull requests

- One topic, with a test for a bug that is fixed. No version numbers, release notes or files that a tool
  made, and nothing that belongs to your assistant, such as skills or notes.
- Say in plain sentences what was wrong and what is different now, with a picture for a change to the UI.
- Tokens, account names, device IDs, session files and keys stay out of code, logs, tests and pictures.
- Do not run programs, archives or scripts from issues and pull requests. Read the source and build it.
