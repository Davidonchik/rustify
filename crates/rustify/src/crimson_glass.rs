//! The Crimson Glass version of the window: built on top of the full Liquid Glass layout
//! engine with a deep near-black frosted glass palette, subtle top ambient crimson glow,
//! an original geometric crimson emblem, and a bottom-edge crimson progress indicator.
use super::*;

/// Theme-specific settings shown under Themes > Appearance.
pub const SETTINGS: &[appearance::Setting] = &[
    appearance::Setting::switch("ambient-glow", "Ambient glow", true),
    appearance::Setting::switch("mood-chips", "Mood chips", true),
    appearance::Setting::switch("collapsible-rail", "Compact rail", false),
    appearance::Setting::own("glass", "Glass", Desk::glass_settings),
];

/// Draws an original geometric crimson emblem (concentric ring + minimal play mark) using
/// dynamic theme colors. Zero third-party logos or trademarks.
pub fn draw_emblem(p: &mut rust_glass::paint::Painter<'_>, center: Vec2, radius: f32) {
    let accent = accent_color();
    let fg = text_color();
    let outer = Rect::from_center_size(center, vec2(radius * 2., radius * 2.));
    let inner = Rect::from_center_size(center, vec2(radius * 1.44, radius * 1.44));
    p.fill(outer, Corner::Capsule, accent);
    p.fill(inner, Corner::Capsule, Color::rgba(0., 0., 0., 0.72));
    p.stroke(inner, Corner::Capsule, 1.5, accent.alpha(0.85));
    let r = radius * 0.34;
    let bar = Rect::from_center_size(vec2(center.x + r * 0.1, center.y), vec2(r * 0.9, r * 0.9));
    p.fill(bar, 2., fg);
}

impl Desk {
    /// Main layout entry point for Crimson Glass, called from `shell.rs`.
    /// Uses the full Liquid Glass layout engine so every page, library view,
    /// player bar, queue, lyrics, settings, and overlay works identically,
    /// layered with Crimson Glass's ambient glow, emblem, and bottom-edge accent bar.
    pub fn crimson_glass_layout(&mut self, ctx: &mut Context, g: ImageId) {
        let screen = ctx.screen;
        self.backdrop(ctx, g);
        if self.extra.theme_switch("ambient-glow") {
            let glow = css::active().bg_glow.unwrap_or_else(|| accent_color().alpha(0.18));
            let top_band = Rect::from_min_size(screen.min, vec2(screen.width(), 240.));
            ctx.background().gradient(top_band, 0., glow, Color::TRANSPARENT, vec2(0., 1.));
        }
        self.layout(ctx);

        // Subtle Crimson Glass signature: bottom-edge hairline accent bar
        let bar = Rect::from_min_size(vec2(screen.min.x, screen.max.y - 2.), vec2(screen.width(), 2.));
        ctx.background().fill(bar, 0., accent_color().alpha(0.75));
    }
}
