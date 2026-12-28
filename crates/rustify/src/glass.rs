//! What the listener changes about the glass in the settings, and the settings of Liquid Glass.
use super::*;
use appearance::Setting;

pub const SETTINGS: &[Setting] = &[
    Setting::own("glass", "Glass", Desk::glass_settings),
    Setting::choice("background", "Background of the window", &["From the music", "From the theme"]),
    Setting::switch("blurred-artwork", "Blurred artwork", true),
    Setting::choice("backdrop", "Background", &["Canvas", "Gradient", "Cover"]).note("Canvas falls back to the gradient when a track has none."),
];
const MOST_BLUR: f32 = 56.;

/// Everything is in percent. `None` is what the interface, or the listener's own style, says.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct GlassStyle {
    pub clear: Option<u8>,
    pub blur: Option<u8>,
    /// How much the edge bends and shines. 50 is as usual.
    pub bend: Option<u8>,
    pub shine: Option<u8>,
    /// Up to 0.2.1 the corners of the panels were here too. [`Self::take_radius`] is the way out.
    #[serde(skip_serializing)]
    pub round: Option<u8>,
}
/// Name, field, and the percentage while the field is empty.
type Slot = (&'static str, fn(&mut GlassStyle) -> &mut Option<u8>, fn(&Theme) -> f32);

impl GlassStyle {
    pub const PRESETS: [(&'static str, Self); 3] = [
        ("Clear|glass", Self { clear: Some(100), blur: Some(20), bend: Some(75), shine: Some(65), round: None }),
        ("Default|glass", Self { clear: None, blur: None, bend: None, shine: None, round: None }),
        ("Tinted|glass", Self { clear: Some(15), blur: Some(80), bend: Some(35), shine: Some(40), round: None }),
    ];
    pub const SLIDERS: [Slot; 4] = [
        ("Transparency", |g| &mut g.clear, |t| (1. - t.glass_tint) * 100.),
        ("Blur", |g| &mut g.blur, |t| t.thick.blur / MOST_BLUR * 100.),
        ("Refraction", |g| &mut g.bend, |_| css::active().refraction.unwrap_or(1.) * 50.),
        ("Edge highlights", |g| &mut g.shine, |_| css::active().edge_light.unwrap_or(1.) * 50.),
    ];
    /// Moves the corners on to where the shape of a theme is kept, in pixels.
    pub fn take_radius(&mut self) -> Option<f32> {
        self.round.take().map(|p| (4. + part(p) * 38.).round())
    }
    /// Takes over what a style sheet said about the glass, where nothing was changed here.
    pub fn take(&mut self, new: &css::CustomTheme, usual: &css::CustomTheme) {
        let tint = |t: &css::CustomTheme| t.glass_tint.or(t.glass_opacity).map(|v| (1. - v) * 100.);
        let blur = |t: &css::CustomTheme| t.blur.map(|v| v / MOST_BLUR * 100.);
        for (field, new, usual) in [
            (&mut self.clear, tint(new), tint(usual)),
            (&mut self.blur, blur(new), blur(usual)),
            (&mut self.bend, new.refraction.map(|v| v * 50.), Some(50.)),
            (&mut self.shine, new.edge_light.map(|v| v * 50.), Some(50.)),
        ] {
            let new = new.filter(|v| usual.is_none_or(|u| (u - v).abs() > 0.5));
            *field = field.or(new.map(|v| v.clamp(0., 100.).round() as u8))
        }
    }
    /// Comes after the listener's own style, so that the sliders work with one too.
    pub fn apply(&self, ctx: &mut Context) {
        let theme = &mut ctx.theme;
        if let Some(p) = self.clear {
            theme.glass_tint = 1. - part(p)
        }
        if let Some(p) = self.blur {
            theme.thick.blur = part(p) * MOST_BLUR;
            theme.regular.blur = theme.thick.blur * 0.75
        }
        let own = css::active();
        let [bend, shine] = [(self.bend, own.refraction), (self.shine, own.edge_light)].map(|(p, own)| p.map(|p| part(p) * 2.).or(own).unwrap_or(1.));
        for (m, usual) in [(&mut theme.thick, Material::THICK), (&mut theme.regular, Material::REGULAR)] {
            m.refraction = usual.refraction * bend;
            m.outer_refraction = usual.outer_refraction * bend;
            m.dispersion = usual.dispersion * bend;
            m.rim = usual.rim * shine;
            m.rim_base = usual.rim_base * shine;
            m.light_spill = usual.light_spill * shine;
            m.inner_glow = usual.inner_glow * shine
        }
    }
}
fn part(percent: u8) -> f32 {
    percent.min(100) as f32 / 100.
}

#[test]
fn untouched_glass_is_the_usual_one() {
    let mut ctx = Context::default();
    ctx.theme.thick.blur = Look::default().blur;
    let before = ctx.theme.clone();
    GlassStyle::default().apply(&mut ctx);
    assert_eq!(ctx.theme, before);
    let (_, clear) = GlassStyle::PRESETS[0];
    clear.apply(&mut ctx);
    assert_eq!(ctx.theme.glass_tint, 0.);
    assert!(ctx.theme.thick.blur < before.thick.blur && ctx.theme.thick.refraction > before.thick.refraction);
    // What was changed is taken back again, also when the program did not start in between.
    GlassStyle::default().apply(&mut ctx);
    assert_eq!(ctx.theme.thick.refraction, before.thick.refraction);
    let saved = serde_json::to_string(&clear).unwrap();
    assert_eq!(serde_json::from_str::<GlassStyle>(&saved).unwrap(), clear);
}
