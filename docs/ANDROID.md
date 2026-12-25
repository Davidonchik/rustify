# Android port: plan

Goal: the Rustify look on a phone, using the same `rust-glass` renderer.

## Scope

- `crates/rustify-mobile` depends on `rust-glass`, `rustify-audio`, `rustify-playplay`,
  `rustify-core` and `tokio`. It must not depend on `rustify-player` (the desktop
  player service with its own queue/prefetch logic).
- `crates/rustify-playplay` is the standalone PlayPlay decryption engine, shared by both
  `rustify-core` (desktop streaming) and `rustify-mobile` (Android).
- Audio source: files on the device **and** online Spotify streams via `rustify-core`
  (SpClient + PlayPlay decryption). The preview uses made-up tracks and generated covers.
- The desktop app must keep building and behaving as before.

## Layout

| Path | Role |
|---|---|
| `vendor/rust-glass` | Android window lifecycle, touch scrolling, fonts, safe area |
| `crates/rustify-mobile` | Phone UI (`lib.rs`), Windows preview (`main.rs`), `android_main` |
| `android/` | Gradle project, manifest, build script |

Contracts between the parts:

- `rust_glass::run_android(app: AndroidApp, options: Options, ui: impl App + 'static) -> Result<(), String>`
- `Context::safe_area() -> Insets` in points, with `top`, `right`, `bottom`, `left`; zero on desktop.
- The native library is `librustify_mobile.so`; the application id is `io.github.bourdon94m.rustify.mobile`.

## Milestones

1. **Preview**: phone-sized window on Windows plus PNG renders: Home, Library, Search, full player.
2. **Prototype**: the same UI in an APK, with finger scrolling and pause/resume. Measure frame
   times on a real phone; decide here whether to continue with `rust-glass` or move to Compose.
3. **Audio**: local files, foreground service, MediaSession, audio focus.
4. **Streaming**: online playback via SpClient (device-code login, fetch, PlayPlay decrypt, decode).
5. **Screens**: settings, equalizer, queue, lyrics; Android keyboard and file picker.
