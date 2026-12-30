//! The Crimson Glass version of the window: built on top of the full Liquid Glass layout
//! engine with a deep near-black frosted glass palette, subtle top ambient crimson glow, and
//! tuned crimson accents.
use super::*;

/// Theme-specific settings shown under Themes > Appearance.
pub const SETTINGS: &[appearance::Setting] = &[
    appearance::Setting::switch("ambient-glow", "Ambient glow", true),
    appearance::Setting::switch("mood-chips", "Mood chips", true),
    appearance::Setting::switch("collapsible-rail", "Compact rail", false),
    appearance::Setting::own("glass", "Glass", Desk::glass_settings),
];

impl Desk {
    /// Main layout entry point for Crimson Glass, called from `shell.rs`.
    /// Uses the full Liquid Glass layout engine so every page, library view,
    /// player bar, queue, lyrics, settings, and overlay works identically.
    pub fn crimson_glass_layout(&mut self, ctx: &mut Context) {
        let screen = ctx.screen;
        let g = self.extra.glass();
        self.backdrop(ctx, g);
        if self.extra.theme_switch("ambient-glow") {
            let glow = css::active().bg_glow.unwrap_or_else(|| accent_color().alpha(0.18));
            let top_band = Rect::from_min_size(screen.min, vec2(screen.width(), 240.));
            ctx.background().gradient(top_band, 0., glow, Color::TRANSPARENT, vec2(0., 1.));
        }
        self.layout(ctx);
    }
}
