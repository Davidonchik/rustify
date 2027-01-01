# Contributing

By submitting original code to Rustify, you agree to license it under the [MIT License](LICENSE) and confirm that you have the right to do so. You retain your copyright. The [Rustify Public Source and Binary License v1.0](docs/licensing-v1/LICENSE.md) covers the original contributions listed in Schedule A.1. Obtain permission for public patches containing their restricted code. New contributions remain under their submitted terms unless explicitly agreed otherwise. Identify third-party code, data and assets and provide their sources, applicable licenses and notices. See the [distribution checklist](docs/LICENSING.md).

You need Rust 1.90 or newer and the libraries listed in
[Building from source](README.md#building-from-source).

```sh
cargo test --locked --workspace
```

The tests need no Spotify account, network, or sound card. Those marked
`#[ignore]` do, or need files named in the reason given there. The **Test**
workflow runs the others on Linux, Windows, and macOS for every push and pull
request.

| Path | Contents |
| --- | --- |
| `crates/rustify` | Desktop app |
| `crates/rustify-cli` | Command-line client |
| `crates/rustify-player` | Queue, playback, and track loading |
| `crates/rustify-audio` | Decoding, output, and effects |
| `crates/rustify-core` | Sign-in, Spotify requests, and the audio cache |
| `crates/rustify-proto` | Spotify message definitions |
| `vendor/rust-glass` | UI library |
| `themes` | Color themes of the gallery and the guides for themes, see its [README](themes/README.md) |

Please add a test for a bug you fix, and keep tokens, account names, and device
IDs out of issues and logs. New text in the app needs a translation in every
file of `crates/rustify/src/i18n`. If your own language is missing, copy a pair
of these files and add it in `i18n/mod.rs`.

On Linux, `scripts/ui-lab.sh walk` clicks through the interface on made-up data
and saves pictures of it, and `scripts/ui-lab.sh run` opens it in a window.

## With an AI assistant

- For a theme, which is written in Rust, or a color theme, which is a CSS file
  with colors, give it [themes/AGENTS.md](themes/AGENTS.md).
- For the rest of the code, give it the
  [Rustify skill](.agents/skills/rustify/SKILL.md). Assistants that know skills
  find it on their own. It has the map of the code and the rules a change has to
  follow.

Read what it wrote before you open the pull request, and try it in the app.

Releases are described in [MACOS.md](MACOS.md#building-with-github-actions).
