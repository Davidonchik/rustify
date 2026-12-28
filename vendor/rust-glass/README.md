# rust-glass 0.4.0 for Rustify

Local source for the Cargo patch in `../../Cargo.toml`, based on
[MasterKPG/rust-glass at 92ca11a5](https://github.com/MasterKPG/rust-glass/tree/92ca11a5902f4804cac4dda4d287b0f44c18914d/crates/rust-glass).
The upstream MIT and Apache 2.0 licenses are included. The package fields
inherited from the original workspace are set directly in Cargo.toml.

Taken over from 0.5.0

- Menus, combo boxes and context menus take over the glass of their control and
  give it back (`widgets/popup.rs`). They move on plain springs: the drop, the
  bulge and the push of 0.5.0 are left out on purpose.
- Thumbs change shape with their speed, and presses, scrolling past an end and
  slowly moving text behave the same at every frame rate.
- Changes far apart are drawn in up to four areas, and a frame drawn in part
  equals one drawn in full.
- `Quality::Auto` leaves out the frames in which the GPU clocks up.
- A lost graphics device is replaced (`Host::restore` in `app.rs`).

The look of the glass is still that of 0.4.0: the material, the lens, the press
light and the layout rules of 0.5.0 are left out on purpose.

Changes of our own

- `theme.rs` and `context.rs` allow keyboard navigation without a focus ring.
  The appearance cache forgets old backdrop statistics on theme changes,
  including when a panel has been hidden.
- `widgets/thumb.rs` remembers the thumb width at pointer down, keeps the
  grab offset and computes the destination from the release event. Tab bars,
  segments, sliders and switches use the same gesture handling.
- Tab and segment tap timing applies only to the lens. Native input, the
  frame clock and the rest of the interface remain untouched.

Run `cargo test --manifest-path vendor/rust-glass/Cargo.toml -- --include-ignored`
from the root of Rustify after updating.

