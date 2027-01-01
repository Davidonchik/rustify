# PlayPlay resources

The PlayPlay engine source in `crates/rustify-core/src/playplay` is an original
Rustify contribution. `winvm.rs`, `block.rs` and `mod.rs` are licensed under
the Rustify Public Source and Binary License v1.0 as identified in Schedule
A.1 of `docs/licensing-v1/LICENSE.md`.

The engine uses resources produced locally for interoperability with the
user's own Spotify account:

- `data/win_playplay.bin` is a compressed snapshot of the key derive/init,
  seek and reseed routines and the static data pages they read, lifted from a
  locally installed Windows Spotify 1.3.14.3042 client. `winvm.rs` provides the
  interpreter that executes this snapshot.
- `data/win_tables.bin` contains the fixed transform tables extracted from the
  same client. `block.rs` implements the block transform in Rust.

No SpotiRip-Lossless code, data or notices are used. The snapshot and tables
contain material from the Spotify client; rights in that material remain with
its respective owners, and no Spotify license or commercial permission is
asserted. The snapshot and tables are separate from the MIT grant and the
Rustify Public Source and Binary License v1.0 and are not licensed under those
terms.

SHA-256 digests of the bundled resources:

- `data/win_playplay.bin`: `fec464bd90faa9b4e1a6cb1241ee309d37129e0ea24805526cbb77c6fd14f3ce`
- `data/win_tables.bin`: `9e6b45ff9be7e1f2785c1c8828d5f39b8dfdb3a49ff2a74c4216bf212b001195`
