//! A built-in palette. Only its ID is stored, never a copy of the user's Windows colors.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Device {
    pub light: bool,
    accent: u32,
}

impl Device {
    pub fn card(self) -> Rc<Theme> {
        Rc::new(Theme { id: WINDOWS.into(), colors: self.palette(), ..Default::default() })
    }

    pub fn for_editor(self) -> CustomTheme {
        Self { light: false, ..self }.palette()
    }

    #[cfg(windows)]
    pub fn read() -> Option<Self> {
        #[cfg(all(test, feature = "lab"))]
        if let Some((light, accent)) = TEST_COLORS.get() {
            return Some(Self { light, accent });
        }
        native::windows_colors().map(|(light, accent)| Self { light, accent })
    }

    #[cfg(not(windows))]
    pub fn read() -> Option<Self> {
        None
    }

    pub fn palette(self) -> CustomTheme {
        // The painter turns neutral colors around in light mode. Encode opaque colors
        // in that same space, including accents close enough to grey to be inverted.
        let encode = |c: Color| if self.light { c.in_negative() } else { c };
        let neutral = |level| encode(Color::gray(level));
        let tint = Color::hex(self.accent);
        let surface = |level, amount| encode(neutral(level).lerp(tint, amount));
        let top = surface(0.055, 0.045);
        let panel = surface(0.105, 0.045);
        let button = surface(0.17, 0.055);
        let text = neutral(0.98);
        // Keep the Windows hue. Very dark accents disappear on charcoal, and some
        // Windows yellows are nearly invisible on a light panel.
        let accent = (0..=32).map(|i| tint.lerp(text, i as f32 / 32.))
            .find(|&c| contrast(c, encode(button)) >= 4.5).unwrap_or(text);
        let accent = Some(encode(accent));
        let ink = Some(Color::BLACK);
        let text = Some(encode(text));
        CustomTheme {
            bg_top: Some(top),
            bg_bottom: Some(surface(0.04, 0.018)),
            bg_glow: Some(Color::TRANSPARENT),
            wallpaper_opacity: Some(0.),
            accent, text, ink,
            muted: Some(Color::gray(0.76)),
            faint: Some(Color::gray(0.64)),
            icon_color: Some(Color::gray(0.84)),
            surface_bg: Some(panel),
            surface_bg_bottom: Some(panel),
            button_bg: Some(button),
            button_bg_bottom: Some(button),
            button_hover_bg: Some(surface(0.22, 0.06)),
            button_color: text,
            button_active_bg: accent,
            button_active_bg_bottom: accent,
            button_active_color: ink,
            play_bg: accent,
            play_bg_bottom: accent,
            play_color: ink,
            ..Default::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_is_a_fixed_choice_and_leaves_no_file_or_mode_behind() {
        let device = Device { light: true, accent: 0x166782 };
        let card = device.card();
        let all = Themes { device: Some(device), system: Some(card.clone()), only_mine: true, ..Default::default() };
        let state = all.state(&card, WINDOWS);
        assert!(state.here && state.on && state.fixed && !state.own && !is_id(WINDOWS));
        assert_eq!(all.listed()[1].id, WINDOWS);
        let mut e = Extras { skin: Some(Skin::Glass), ..Default::default() };
        e.set_color_theme(Some(WINDOWS));
        e.skin = Some(Skin::Spotify);
        assert_eq!(e.color_theme(), None);
        e.skin = Some(Skin::Glass);
        let back: Extras = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(back.windows_colors(), cfg!(windows));
        assert_eq!(back.theme_colors.get("liquid-glass").unwrap(), WINDOWS);
        css::set_skin(Skin::Glass);
        css::set_backdrop(false, false);
        css::set_windows_theme(card.colors, true);
        let mut ctx = Context::new();
        css::apply_to_context(&mut ctx, ACCENT);
        assert!(ctx.negative() && css::active().wallpaper_alpha() == 0.);
        css::set_theme(CustomTheme::default(), true);
        css::apply_to_context(&mut ctx, ACCENT);
        assert!(!ctx.negative() && css::active().wallpaper_alpha() == 1.);
        assert_eq!(back.theme_choice("background"), "From the music");
    }

    #[test]
    fn a_copy_of_windows_colors_is_readable_as_a_standalone_css_theme() {
        for accent in [0x000000, 0x0078d4, 0xffffff] {
            let css = editor::snapshot(Device { light: true, accent }.for_editor());
            let theme = Theme::read("copy", &css);
            assert!(theme.has_colors());
            assert!(theme.pale(theme.colors).is_empty(), "{:?}", theme.pale(theme.colors));
        }
    }

    #[test]
    fn windows_contrast_survives_extreme_accents_in_all_skins() {
        for light in [false, true] {
            let shown = |c: Option<Color>| {
                let c = c.unwrap();
                if light { c.in_negative() } else { c }
            };
            for accent in [0x000000, 0xffffff, 0x777777, 0x0078d4, 0xffcc00, 0x778195, 0x660099, 0xe81123] {
                let colors = Device { light, accent }.palette();
                for (skin, _) in Skin::ALL {
                    let t = css::resolve_in(colors, skin);
                    for ground in [t.bg_top, t.bg_bottom, t.surface_bg, t.button_bg, t.panel.or(t.bg_top)] {
                        for label in [t.text, t.muted, t.accent] {
                            assert!(contrast(shown(label), shown(ground)) >= 4.5, "{skin:?} {light} {accent:x}");
                        }
                    }
                    assert!(contrast(shown(t.play_color), shown(t.play_bg)) >= 4.5);
                    assert!(contrast(shown(t.button_active_color), shown(t.button_active_bg)) >= 4.5);
                    assert_eq!(t.wallpaper_alpha(), 0.);
                }
            }
        }
    }
}
