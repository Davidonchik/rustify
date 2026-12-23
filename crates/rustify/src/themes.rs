//! Built-in gradient color themes. A theme only fills in a [`CustomTheme`], so
//! every value from the user's custom CSS still takes precedence.
use crate::css::CustomTheme;
use rust_glass::prelude::*;

pub struct GradientTheme {
    /// Saved in the settings file. Never rename it.
    pub id: &'static str,
    /// English name, translated with `tr`.
    pub name: &'static str,
    pub from: Color,
    pub to: Color,
    /// Shapes scattered faintly over the page, for the seasonal themes.
    pub motif: &'static [Icon],
}

const fn theme(id: &'static str, name: &'static str, from: u32, to: u32) -> GradientTheme {
    GradientTheme {
        id,
        name,
        from: Color::hex(from),
        to: Color::hex(to),
        motif: &[],
    }
}

const fn seasonal(motif: &'static [Icon], base: GradientTheme) -> GradientTheme {
    GradientTheme { motif, ..base }
}

pub const THEMES: &[GradientTheme] = &[
    theme("lagoon", "Lagoon", 0x54daf4, 0x838ee9),
    theme("sunset", "Sunset", 0xffb36b, 0xf0629a),
    theme("aurora", "Aurora", 0x6ff0b4, 0x4fa8e8),
    theme("rose", "Rose", 0xffa8c9, 0xb48cf2),
    theme("ember", "Ember", 0xffc46b, 0xf0705a),
    theme("nebula", "Nebula", 0xc9a5ff, 0x6f8cff),
    theme("forest", "Forest", 0xb5e86b, 0x3fb58a),
    theme("gold", "Gold", 0xffe08a, 0xf2a254),
    theme("ocean", "Ocean", 0x5ee7ff, 0x4a8ff0),
    theme("mint", "Mint", 0xa8f5d8, 0x4fc7c0),
    theme("dusk", "Dusk", 0xff9e7d, 0x8f86f2),
    theme("candy", "Candy", 0xff9de2, 0x7fb8ff),
    theme("lavender", "Lavender", 0xe0c3fc, 0x8ec5fc),
    theme("peach", "Peach", 0xffd6a5, 0xff9aa2),
    theme("cherry", "Cherry", 0xff8fa3, 0xe8566f),
    theme("grape", "Grape", 0xd99bff, 0xa274f5),
    theme("tropic", "Tropic", 0xfff07c, 0x3fd0a4),
    theme("silver", "Silver", 0xe3e8f0, 0x9aa7bd),
    seasonal(
        &[Icon::FirTree, Icon::Snowflake, Icon::Star],
        theme("christmas", "Christmas", 0xff8a80, 0x4fc98a),
    ),
    seasonal(
        &[Icon::Snowflake],
        theme("winter", "Winter", 0xe6f6ff, 0x8ab8ff),
    ),
    seasonal(
        &[Icon::Sparkles, Icon::Star],
        theme("new-year", "New Year", 0xffe08a, 0x8c9bff),
    ),
    seasonal(
        &[Icon::Heart],
        theme("valentine", "Valentine", 0xffa3c4, 0xf0607f),
    ),
    seasonal(
        &[Icon::Egg, Icon::Flower],
        theme("easter", "Easter", 0xfff0a0, 0xc7a6ff),
    ),
    seasonal(
        &[Icon::Flower],
        theme("spring", "Spring", 0xffb3d1, 0x9be08a),
    ),
    seasonal(
        &[Icon::Sun],
        theme("summer", "Summer", 0xffe066, 0x39c6e6),
    ),
    seasonal(
        &[Icon::Leaf],
        theme("autumn", "Autumn", 0xffb457, 0xd9694a),
    ),
    seasonal(
        &[Icon::Pumpkin, Icon::Bat, Icon::Moon],
        theme("halloween", "Halloween", 0xffa14a, 0xa66bff),
    ),
];

/// The page is mixed with this so that text keeps a contrast of 4.5 to 1.
const SHADE: Color = Color::hex(0x080b18);

/// Opacity of the seasonal shapes.
pub const MOTIF_ALPHA: f32 = 0.1;

/// Bright colors and pages with shapes need more shade.
fn page(c: Color, motif: bool) -> Color {
    let light = 0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b;
    c.lerp(SHADE, 0.6 + 0.12 * light + if motif { 0.09 } else { 0. })
}

/// Finds a saved theme. Unknown ids use the default look.
pub fn find(id: Option<&str>) -> Option<&'static GradientTheme> {
    THEMES.iter().find(|t| Some(t.id) == id)
}

impl GradientTheme {
    pub fn colors(&self) -> CustomTheme {
        let (from, to) = (self.from, self.to);
        let motif = (!self.motif.is_empty()).then_some(self.motif);
        CustomTheme {
            motif,
            gradient: Some((from, to)),
            bg_top: Some(page(from, motif.is_some())),
            bg_bottom: Some(page(to, motif.is_some())),
            // The glow follows the artwork and would muddy the gradient.
            bg_glow: Some(from.fade(0.)),
            accent: Some(from),
            muted: Some(Color::hex(0xd3daeb)),
            faint: Some(Color::hex(0xbac4da)),
            ink: Some(Color::hex(0x0b1428)),
            button_active_bg: Some(from),
            button_active_bg_bottom: Some(to),
            play_bg: Some(from),
            play_bg_bottom: Some(to),
            ..CustomTheme::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: Color, b: Color) -> f32 {
        let light = |c: Color| {
            let f = |v: f32| {
                if v <= 0.04045 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * f(c.r) + 0.7152 * f(c.g) + 0.0722 * f(c.b)
        };
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn themes_have_unique_ids_and_readable_text() {
        for (i, theme) in THEMES.iter().enumerate() {
            assert!(THEMES[..i].iter().all(|t| t.id != theme.id));
            assert_eq!(find(Some(theme.id)).map(|t| t.id), Some(theme.id));
            let c = theme.colors();
            for bg in [c.bg_top.unwrap(), c.bg_bottom.unwrap()] {
                // Cards lighten the page by about a tenth.
                let shape = if theme.motif.is_empty() { 0. } else { MOTIF_ALPHA };
                let card = bg.lerp(Color::WHITE, shape).lerp(Color::WHITE, 0.105);
                assert!(contrast(crate::ui_kit::WHITE, card) >= 4.5, "{}", theme.id);
                assert!(contrast(c.muted.unwrap(), card) >= 4.5, "{}", theme.id);
                assert!(contrast(c.faint.unwrap(), bg) >= 4.5, "{}", theme.id);
            }
            for button in [theme.from, theme.to] {
                assert!(contrast(c.ink.unwrap(), button) >= 4.5, "{}", theme.id);
            }
        }
        assert!(find(None).is_none() && find(Some("removed")).is_none());
    }

    #[test]
    fn custom_css_overrides_the_theme() {
        let theme = THEMES[0].colors();
        assert_eq!(CustomTheme::default().or(theme), theme);
        let red = Color::hex(0xff0000);
        let css = CustomTheme {
            accent: Some(red),
            ..CustomTheme::default()
        };
        let mixed = css.or(theme);
        assert_eq!((mixed.accent, mixed.gradient), (Some(red), None));
        assert_eq!(mixed.bg_top, theme.bg_top);
    }
}
