//! What can be changed on the page of a theme: its shape, which the settings keep, or the colors of a color
//! theme of the listener's own, which are in its file.
use super::*;
use library::{color_row, setting_row};

/// What the sizes of [`css::SIZES`] are called, in their order. The last two of them are not here: the
/// settings of the glass have them.
pub(super) const SIZES: [&str; css::SIZES.len() - 2] = [
    "Corners of the panels",
    "Corners of buttons",
    "Corners of covers",
    "Space between panels",
    "Width of the library",
    "Height of a song",
    "Size of covers",
    "Space between covers",
];
type Picked = (&'static str, &'static str, fn(&CustomTheme) -> Option<Color>, Color);
/// Name, variable, field, and what it is in a version that says nothing about it.
const COLORS: [Picked; 13] = [
    ("Accent", "--accent", |t| t.accent, ACCENT),
    ("Text", "--text", |t| t.text, WHITE),
    ("Muted text", "--muted", |t| t.muted, MUTED),
    ("Icons", "--icon-color", |t| t.icon_color, MUTED),
    ("Background", "--bg-top", |t| t.bg_top, css::USUAL_BG[0]),
    ("Background at the bottom", "--bg-bottom", |t| t.bg_bottom, css::USUAL_BG[1]),
    ("Panels and cards", "--surface-bg", |t| t.surface_bg, Color::hex(0x3c3650)),
    ("Buttons", "--button-bg", |t| t.button_bg, Color::hex(0x4a4163)),
    ("Button text", "--button-color", |t| t.button_color, WHITE),
    ("Active buttons", "--button-active-bg", |t| t.button_active_bg, Color::BLUE),
    ("Active button text", "--button-active-color", |t| t.button_active_color, WHITE),
    ("Play button", "--play-bg", |t| t.play_bg, WHITE),
    ("Play icon", "--play-color", |t| t.play_color, INK),
];

/// The style sheet with spaces where its comments are, so that every place in it stays the same.
pub(super) fn without_comments(css: &str) -> String {
    let (mut out, mut at) = (css.as_bytes().to_vec(), 0);
    while let Some(from) = css[at..].find("/*").map(|n| at + n) {
        at = css[from + 2..].find("*/").map_or(css.len(), |n| from + n + 4);
        out[from..at].fill(b' ')
    }
    String::from_utf8(out).unwrap_or_default()
}
/// Takes a declaration out, with its semicolon and the line it is on.
pub(super) fn cut(css: &mut String, from: usize, end: usize) {
    let line = css[..from].trim_end_matches([' ', '\t']).trim_end_matches('\n').len();
    let end = end + css[end..].starts_with(';') as usize;
    css.replace_range(line..end, "")
}
/// The style sheet with another value for a variable. `None` takes it out.
fn with_var(css: &str, var: &str, value: Option<&str>) -> String {
    let plain = without_comments(css);
    let mut found = Vec::new();
    for (from, _) in plain.match_indices(var) {
        // Neither the start of a longer name nor `var(--name)`.
        let whole = plain[..from].trim_end().ends_with(['{', ';']) && plain[from + var.len()..].trim_start().starts_with(':');
        if whole {
            let end = plain[from..].find([';', '}']).map_or(plain.len(), |n| from + n);
            found.push((from, end, plain[end..].starts_with(';')))
        }
    }
    let mut out = css.to_owned();
    for (from, end, closed) in found.iter().rev() {
        match value {
            Some(value) => out.replace_range(from..end, &format!("{var}: {value}{}", if *closed { "" } else { " " })),
            None => cut(&mut out, *from, *end),
        }
    }
    let Some(value) = value.filter(|_| found.is_empty()) else { return out };
    // Behind everything else, so that it holds.
    let last = plain.rfind('{').filter(|n| plain[..*n].trim_end().ends_with(":root") && plain[*n..].trim_end().ends_with('}'));
    match last {
        Some(open) => {
            let end = open + plain[open..].find('}').unwrap_or(0);
            let end = out[..end].trim_end().len();
            let stop = if plain[..end].trim_end().ends_with([';', '{']) { "" } else { ";" };
            out.replace_range(end.., &format!("{stop}\n  {var}: {value};\n}}\n"))
        }
        None => out = format!("{}\n:root {{\n  {var}: {value};\n}}\n", out.trim_end()),
    }
    out
}
fn with_name(css: &str, name: &str) -> String {
    let name: String = name.replace("*/", "").chars().filter(|c| !c.is_control()).take(32).collect();
    let Some(at) = css.find("@name").map(|n| n + 5) else { return format!("/**\n * @name {name}\n */\n{css}") };
    let rest = &css[at..];
    let end = [rest.find('\n'), rest.find("*/")].into_iter().flatten().min().unwrap_or(rest.len());
    let gap = if rest[end..].starts_with("*/") { " " } else { "" };
    format!("{} {name}{gap}{}", &css[..at], &rest[end..])
}
fn written(c: Color) -> String {
    let hex = format!("#{:06x}", c.to_hex() & 0xffffff);
    if c.a < 0.995 { format!("{hex}{:02x}", (c.a * 255.).round() as u8) } else { hex }
}

impl Desk {
    /// Shows a change at once. The file follows when nothing has moved for a moment.
    fn edit_theme(&mut self, ctx: &mut Context, theme: &Theme, css: String) {
        let new = Rc::new(Theme::read(&theme.id, &css));
        if let Some(mine) = self.themes.mine.iter_mut().find(|t| t.id == new.id) {
            *mine = new.clone()
        }
        self.themes.draft = Some((new, ctx.time));
        if self.in_use(theme) == theme.id {
            self.dress(ctx);
        }
    }
    /// Writes down what was changed.
    pub(super) fn save_draft(&mut self, ctx: &mut Context) {
        let Some((_, at)) = &self.themes.draft else { return };
        if ctx.time - at < 0.3 || ctx.input.down {
            ctx.request_repaint_after(Duration::from_millis(100));
            return;
        }
        if let Some((theme, _)) = self.themes.draft.take() {
            if user_data::write_settings(&file(&theme.id), theme.css.as_bytes()).is_err() {
                ctx.toast(Some(Icon::Warning), tr("Couldn’t write to the themes folder"))
            }
        }
    }
    /// Corners and sizes of the theme that is on.
    pub(super) fn shape_editor(&mut self, ui: &mut Ui, skin: Skin) {
        section_title(ui, tr("Shape|theme"));
        let usual = OFFICIAL.iter().find(|o| o.1 == skin).map(|o| Theme::read(o.0, o.2).colors.sizes()).unwrap_or_default();
        let own = shape(&self.extra).sizes();
        let (mut change, mut done) = (None, false);
        for (n, name) in SIZES.into_iter().enumerate() {
            let (var, _, least, most) = css::SIZES[n];
            // The panels, the sidebar and the lines of Music have sizes that belong together.
            if skin == Skin::Apple && !matches!(var, "--button-radius" | "--cover-radius" | "--cover-size" | "--cover-space") {
                continue;
            }
            // The settings of the glass have a slider for this one, which goes before.
            let round = self.extra.glass.radius().filter(|_| n == 0 && skin == Skin::Glass);
            let usual = usual[n].unwrap_or(least);
            let now = round.or(own[n]).unwrap_or(usual);
            let b = setting_row(ui, tr(name), (ui.available_width() * 0.47).clamp(190., 266.));
            let mut value = now;
            let r = ui.in_rect(var, sub(b, 0., 1., b.width() - 78., 32.), |ui| {
                let slider = Slider::new(&mut value, least..=most).step(1.);
                ui.add(slider.scale(0.59).width(ui.available_width()).tint(accent_color()).track_color(Color::white(0.18)))
            });
            ui.ctx.access_label(r.id, tr(name));
            right(ui, sub(b, b.width() - 78., 0., 48., 34.), &format!("{value:.0} px"), 13., Weight::Medium, MUTED);
            if r.changed() {
                change = Some((n, Some(value.round())))
            }
            // A drag is written down when it ends.
            done |= r.released || r.changed() && !r.held;
            if (now - usual).abs() > 0.4 && icon(ui, (var, "reset"), sub(b, b.width() - 28., 3., 28., 28.), Icon::Undo, tr("Reset"), false) {
                (change, done) = (Some((n, None)), true)
            }
        }
        if let Some((n, value)) = change {
            if n == 0 && skin == Skin::Glass {
                self.extra.glass.round = None
            }
            let sizes = self.extra.shapes.entry(official(skin).into()).or_default();
            match value {
                Some(value) => sizes.insert(css::SIZES[n].0.into(), value),
                None => sizes.remove(css::SIZES[n].0),
            };
            self.dress(ui.ctx);
        }
        if done {
            self.save()
        }
    }
    /// Name and colors of a color theme.
    pub(super) fn color_editor(&mut self, ui: &mut Ui, theme: &Theme) {
        let mut css = None;
        para(ui, tr("What you change here is saved and shown at once. The file of the theme can do even more."));
        ui.space(4.);
        let b = setting_row(ui, tr("Name"), (ui.available_width() * 0.47).clamp(190., 266.));
        let naming = self.themes.naming.as_ref().filter(|(id, _)| *id == theme.id);
        let mut name = naming.map_or_else(|| theme.name.clone(), |n| n.1.clone());
        let r = ui.in_rect("theme-name", b, |ui| ui.add(TextEdit::new(&mut name).width(b.width())));
        ui.ctx.access_label(r.id, tr("Name"));
        self.v.editing |= r.focused;
        if r.changed() && !name.trim().is_empty() {
            css = Some(with_name(&theme.css, name.trim()))
        }
        self.themes.naming = r.focused.then(|| (theme.id.clone(), name));

        ui.space(10.);
        section_title(ui, tr("Colors|theme"));
        let shown = css::resolve(self.themes.colors(theme));
        for (label, var, field, usual) in COLORS {
            let own = field(&theme.colors);
            let mut value = own.map(|c| c.to_hex() & 0xffffff);
            if color_row(ui, label, tr(label), &mut value, field(&shown).unwrap_or(usual)) {
                // How clear it is stays as it was.
                let value = value.map(|hex| written(Color { a: own.map_or(1., |c| c.a), ..Color::hex(hex) }));
                css = Some(with_var(&theme.css, var, value.as_deref()))
            }
        }
        if let Some(css) = css {
            self.edit_theme(ui.ctx, theme, css)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_variable_is_changed_where_it_is() {
        let css = "/** @name A\n --accent: old */\n:root {\n  --accent: #ff0000; /* --accent: x; */\n  --accent-color: red;\n  --radius: 4px\n}\n.a { color: var(--accent) }\n";
        let new = with_var(css, "--accent", Some("#00ff00"));
        assert_eq!(new, css.replace("#ff0000", "#00ff00"));
        assert_eq!(with_var(&new, "--accent", Some("#ff0000")), css);
        let new = with_var(css, "--radius", Some("9px"));
        assert_eq!(css::parse_css_with_stats(&new).0.radius, Some(9.), "{new}");
        let new = with_var(css, "--accent", None);
        assert!(!new.contains("#ff0000") && new.contains("--accent-color: red") && new.contains("var(--accent)"), "{new}");
        // New ones come last. There may be no place for them yet.
        for css in [css, "", ":root{}", ":root { --gap: 9px }", ":root { --gap: 9px; }\n", "/* only words"] {
            let new = with_var(css, "--muted", Some("#123456"));
            let (theme, _) = css::parse_css_with_stats(&new);
            assert_eq!(theme.muted, Some(Color::hex(0x123456)).filter(|_| !css.starts_with("/* only")), "{new}");
            assert_eq!(theme.gap, css.contains("--gap").then_some(9.), "{new}");
            assert_eq!(new.matches('{').count(), new.matches('}').count());
        }
    }
    #[test]
    fn a_theme_gets_another_name() {
        for css in ["/**\n * @name My theme\n * @author me\n */\n:root { --gap: 9px }", "/** @name Rainy Night */\n:root { --gap: 9px }", ":root { --gap: 9px }"] {
            let theme = Theme::read("a", &with_name(css, "Ночь */ 2"));
            assert_eq!((theme.name.as_str(), theme.colors.gap), ("Ночь  2", Some(9.)), "{}", theme.css);
            assert_eq!(theme.author, if css.contains("@author") { "me" } else { "" });
        }
    }
    #[test]
    fn every_picked_color_reaches_its_field() {
        for (label, var, field, _) in COLORS {
            let c = Color { a: 0.4, ..Color::hex(0x3366cc) };
            let css = with_var("", var, Some(&written(c)));
            let there = field(&css::parse_css_with_stats(&css).0).unwrap_or_else(|| panic!("{label}"));
            assert_eq!((there.to_hex() & 0xffffff, (there.a * 10.).round()), (0x3366cc, 4.), "{label}");
        }
        assert!(css::SIZES[SIZES.len()..].iter().map(|s| s.0).eq(["--refraction", "--edge-light"]));
    }
}
