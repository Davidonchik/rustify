# Rustify Linux packaging

Rustify's Linux desktop metadata lives in `packaging/linux/`. The files here are
the local Flatpak copies and must stay byte-identical to that directory
(`scripts/update-linux-packaging.py` keeps them in sync).

- App id: `io.github.davidonchik.Rustify`
- Runtime: `org.freedesktop.Platform` / `org.freedesktop.Sdk` 26.08
- Rust toolchain: `org.freedesktop.Sdk.Extension.rust-stable`
- Crates: `cargo-sources.json` (generated from `Cargo.lock`; the committed copy
  matches the repository lockfile, and `scripts/package-flatpak.sh`
  regenerates it for the current checkout)

## Build a local bundle

The manifest uses this checkout. Review the [Rustify Public Source and Binary License v1.0](../../docs/licensing-v1/LICENSE.md) before redistribution. Keep the [component notices](../../docs/licensing-v1/THIRD-PARTY-NOTICES.md) with the build.

```sh
bash scripts/package-flatpak.sh
# -> dist/linux/Rustify-<version>-x86_64.flatpak
```

The script generates `cargo-sources.json` from the checkout's `Cargo.lock` and
builds a temporary manifest that points at the local source directory. It needs
`flatpak`, `flatpak-builder`, and the SDK:

```sh
flatpak remote-add --user --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
flatpak install --user -y flathub \
  org.freedesktop.Platform//26.08 \
  org.freedesktop.Sdk//26.08 \
  org.freedesktop.Sdk.Extension.rust-stable//26.08
bash scripts/package-flatpak.sh
flatpak install --user ./dist/linux/Rustify-*-x86_64.flatpak
flatpak run io.github.davidonchik.Rustify
```

Install a designated official bundle with `flatpak install --user ./Rustify-<version>-x86_64.flatpak`.

## External distribution

This local manifest references the checkout. Do not copy it to a remote builder as-is. Any separate store submission needs documented authority for building and distribution, a pinned source revision, matching notices and its own release review.
