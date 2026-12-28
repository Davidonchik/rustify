//! The Appearance tab of the Themes page: what the theme in use lets people change, and what holds for
//! every theme. A theme names its settings in a list. They are drawn here, and kept under its name.
use super::*;
use crate::pages::TEXT;
use library::{setting_row, settings_hit_any, settings_mark, slider_in, toggle_in};
use serde_json::Value;

/// One setting of a theme. All words are in English, and translated where they are shown.
pub struct Setting {
    /// The name it is kept under, which must not change later.
    pub key: &'static str,
    pub label: &'static str,
    /// A sentence below it, or nothing.
    pub note: &'static str,
    pub kind: Kind,
}
pub enum Kind {
    /// Whether it is on before anybody touches it.
    Switch(bool),
    /// One of a few words. The first one is usual.
    Choice(&'static [&'static str]),
    Slider { least: f32, most: f32, usual: f32, unit: &'static str },
    /// Anything else. It draws its lines itself, and keeps what they change.
    Own(fn(&mut Desk, &mut Ui)),
}
impl Setting {
    pub const fn switch(key: &'static str, label: &'static str, on: bool) -> Self {
        Self { key, label, note: "", kind: Kind::Switch(on) }
    }
    pub const fn choice(key: &'static str, label: &'static str, words: &'static [&'static str]) -> Self {
        Self { key, label, note: "", kind: Kind::Choice(words) }
    }
    pub const fn slider(key: &'static str, label: &'static str, (least, most): (f32, f32), usual: f32, unit: &'static str) -> Self {
        Self { key, label, note: "", kind: Kind::Slider { least, most, usual, unit } }
    }
    pub const fn own(key: &'static str, label: &'static str, draw: fn(&mut Desk, &mut Ui)) -> Self {
        Self { key, label, note: "", kind: Kind::Own(draw) }
    }
    pub const fn note(self, note: &'static str) -> Self {
        Self { note, ..self }
    }
}
/// What a theme lets people change, in the order it is shown in. Corners and sizes come below that by
/// themselves.
pub fn settings_of(skin: Skin) -> &'static [Setting] {
    match skin {
        Skin::Glass => glass::SETTINGS,
        Skin::Spotify => spotify::SETTINGS,
        Skin::Apple => apple::SETTINGS,
    }
}

impl Extras {
    /// The theme in use, by the name that its settings are kept under.
    pub fn worn(&self) -> &'static str {
        themes::official(self.skin.unwrap_or_default())
    }
    /// The color theme chosen for the theme in use. Leave a Windows choice intact on other systems.
    pub fn color_theme(&self) -> Option<&str> {
        self.theme_colors.get(self.worn()).map(String::as_str).filter(|id| cfg!(windows) || *id != themes::WINDOWS)
    }
    pub fn windows_colors(&self) -> bool {
        self.color_theme() == Some(themes::WINDOWS)
    }
    /// Picks the color theme of the theme in use. Without one the theme has its own colors.
    pub fn set_color_theme(&mut self, id: Option<&str>) {
        match id.filter(|id| !id.is_empty()) {
            Some(id) => {
                self.theme_colors.insert(self.worn().into(), id.into());
            }
            None => {
                self.theme_colors.remove(self.worn());
            }
        }
    }
    /// Colors chosen for the interface elements of the theme in use. Without any it keeps its own colors.
    pub fn palette(&self) -> Option<&crate::css::ThemeColors> {
        self.palettes.get(self.worn())
    }
    /// Changes the element colors of the theme in use. An empty set leaves them to the theme.
    pub fn set_palette(&mut self, colors: crate::css::ThemeColors) {
        if colors.is_empty() {
            self.palettes.remove(self.worn());
        } else {
            self.palettes.insert(self.worn().into(), colors);
        }
    }
    fn theme_setting(&self, key: &str) -> Option<(&'static Kind, Option<&Value>)> {
        let setting = settings_of(self.skin.unwrap_or_default()).iter().find(|s| s.key == key)?;
        Some((&setting.kind, self.theme_settings.get(self.worn()).and_then(|all| all.get(key))))
    }
    /// Whether this switch of the theme in use is on. One that only other themes have is off.
    pub fn theme_switch(&self, key: &str) -> bool {
        let Some((Kind::Switch(usual), kept)) = self.theme_setting(key) else { return false };
        kept.and_then(Value::as_bool).unwrap_or(*usual)
    }
    /// The word that is chosen, in English.
    pub fn theme_choice(&self, key: &str) -> &'static str {
        let Some((Kind::Choice(words), kept)) = self.theme_setting(key) else { return "" };
        let kept = kept.and_then(Value::as_str);
        words.iter().find(|w| Some(**w) == kept).or(words.first()).copied().unwrap_or("")
    }
    pub fn theme_number(&self, key: &str) -> f32 {
        let Some((Kind::Slider { least, most, usual, .. }, kept)) = self.theme_setting(key) else { return 0. };
        kept.and_then(Value::as_f64).map_or(*usual, |v| (v as f32).clamp(*least, *most))
    }
    /// `None` takes back what was changed.
    pub fn set_theme_setting(&mut self, key: &str, value: Option<Value>) {
        let all = self.theme_settings.entry(self.worn().into()).or_default();
        match value {
            Some(value) => all.insert(key.into(), value),
            None => all.remove(key),
        };
    }
    /// What was changed about the glass of the theme in use.
    pub fn glass(&self) -> glass::GlassStyle {
        self.glasses.get(self.worn()).copied().unwrap_or_default()
    }
    pub fn glass_mut(&mut self) -> &mut glass::GlassStyle {
        self.glasses.entry(self.worn().into()).or_default()
    }
    /// Whether anything about the theme in use is not as it comes.
    fn theme_changed(&self) -> bool {
        let id = self.worn();
        self.theme_settings.get(id).is_some_and(|all| !all.is_empty()) || self.shapes.get(id).is_some_and(|all| !all.is_empty()) || self.glass() != Default::default()
    }
    fn reset_theme(&mut self) {
        let id = self.worn();
        self.theme_settings.remove(id);
        self.shapes.remove(id);
        self.glasses.remove(id);
    }
}

impl Desk {
    /// Goes to the tab with the settings of the theme.
    pub fn adjust_theme(&mut self) {
        self.visit(Route::Themes);
        (self.themes.adjusting, self.themes.from_top) = (true, true)
    }
    pub fn appearance(&mut self, ui: &mut Ui) {
        // What is searched for in the settings hides nothing here.
        let query = std::mem::take(&mut self.v.settings_query);
        let w = ui.available_width().min(TEXT);
        ui.vertical(w, |ui| {
            ui.spacing = 8.;
            let skin = self.extra.skin.unwrap_or_default();
            section_title(ui, Skin::ALL.iter().find(|s| s.0 == skin).map_or("", |s| s.1));
            self.say(ui, tr("These settings belong to the theme in use. Every theme has its own."));
            self.theme_settings(ui);
            ui.space(18.);
            self.shape_editor(ui, skin);
            if self.extra.theme_changed() {
                ui.space(6.);
                if action(ui, tr("Reset theme settings"), Icon::Undo, false) {
                    self.extra.reset_theme();
                    self.dress(ui.ctx);
                    self.save()
                }
            }
            ui.space(18.);
            section_title(ui, tr("For every theme"));
            self.look_of_all(ui);
            ui.space(18.);
            section_title(ui, tr("Performance"));
            self.performance(ui)
        });
        self.v.settings_query = query;
        ui.space(12.)
    }
    /// What the search of the settings finds of all that.
    pub fn found_appearance(&mut self, ui: &mut Ui) {
        self.theme_settings(ui);
        self.shape_editor(ui, self.extra.skin.unwrap_or_default());
        self.look_of_all(ui);
        self.performance(ui)
    }
    fn theme_settings(&mut self, ui: &mut Ui) {
        for s in settings_of(self.extra.skin.unwrap_or_default()) {
            self.theme_line(ui, s)
        }
    }
    /// One setting of the theme in use, if it has one with this name.
    pub fn theme_setting(&mut self, ui: &mut Ui, key: &str) {
        if let Some(s) = settings_of(self.extra.skin.unwrap_or_default()).iter().find(|s| s.key == key) {
            self.theme_line(ui, s)
        }
    }
    fn theme_line(&mut self, ui: &mut Ui, s: &'static Setting) {
        if let Kind::Own(draw) = s.kind {
            return draw(self, ui);
        }
        if !self.finds(&[s.label, s.note]) {
            return;
        }
        let label = tr(s.label);
        // Keep the gallery still under the pointer. The system palette temporarily
        // replaces artwork without changing the saved background preferences.
        if self.extra.windows_colors() && matches!(s.key, "background" | "blurred-artwork" | "cover-color") {
            let value = if s.key == "background" { tr("Windows") } else { tr("Off") };
            let b = setting_row(ui, label, library::control_width(ui));
            right(ui, b, value, 14., Weight::Medium, muted_color());
            return;
        }
        let (mut new, mut done) = (None, true);
        match s.kind {
            Kind::Switch(_) => {
                let on = self.extra.theme_switch(s.key);
                let a = setting_row(ui, label, 52.);
                new = toggle_in(ui, a, label, on).then(|| Some(Value::from(!on)))
            }
            Kind::Choice(words) => {
                let labels: Vec<_> = words.iter().map(|w| tr(w)).collect();
                let size = library::choice_width(ui, &labels);
                let b = setting_row(ui, label, size);
                let chosen = self.extra.theme_choice(s.key);
                let mut at = words.iter().position(|w| *w == chosen).unwrap_or(0);
                if ui.in_rect(s.key, b, |ui| ui.add(Segmented::new(&mut at, &labels).width(b.width()))).changed() {
                    new = words.get(at).map(|w| Some(Value::from(*w)))
                }
            }
            Kind::Slider { least, most, usual, unit } => {
                let b = setting_row(ui, label, library::control_width(ui));
                let now = self.extra.theme_number(s.key);
                let (value, ended) = slider_in(ui, b, s.key, label, now, least..=most, unit, now != usual);
                (new, done) = (value.map(|v| v.map(Value::from)), ended)
            }
            Kind::Own(_) => (),
        }
        self.say(ui, tr(s.note));
        let changed = new.is_some();
        if let Some(value) = new {
            self.extra.set_theme_setting(s.key, value);
            ui.ctx.request_repaint()
        }
        if done && (changed || matches!(s.kind, Kind::Slider { .. })) {
            self.save()
        }
    }
    /// Whether the search of the settings leaves a line with these words. It counts as found then.
    fn finds(&self, words: &[&str]) -> bool {
        let query = self.v.settings_query.trim();
        if query.is_empty() {
            return true;
        }
        let words: Vec<_> = words.iter().copied().filter(|w| !w.is_empty()).collect();
        let found = settings_hit_any(query, &words);
        if found {
            settings_mark()
        }
        found
    }
    /// A sentence below a setting. The search leaves it out.
    fn say(&self, ui: &mut Ui, s: &str) {
        if !s.is_empty() && self.v.settings_query.trim().is_empty() {
            ui.styled_text(s, TextStyle::new(14.).wrap(ui.available_width()), muted_color());
        }
    }
    fn look_of_all(&mut self, ui: &mut Ui) {
        if self.finds(&["Zoom level", "zoom", "scale"]) {
            self.zoom_level(ui)
        }
        if icons::TO_CHOOSE && self.finds(&["App icon", "icon", "logo", "Glass", "Dark", "Graphite", "Silver", "Midnight", "Classic"]) {
            self.app_icon(ui)
        }
        if self.setting_switch(ui, tr("Library as covers only"), self.extra.compact) {
            let next = !self.extra.compact;
            self.fold_library(next)
        }
        let labels = ArtworkQuality::ALL.map(|q| tr(q.label()));
        if let Some(b) = self.setting_of(ui, tr("Artwork quality"), &labels) {
            let mut quality = self.extra.artwork as usize;
            if ui.in_rect("artwork-quality", b, |ui| ui.add(Segmented::new(&mut quality, &labels).width(b.width()))).changed() {
                self.set_artwork(ui.ctx, ArtworkQuality::ALL[quality])
            }
        }
        self.say(
            ui,
            match self.extra.artwork {
                ArtworkQuality::Low => tr("Loads the smallest covers. Saves traffic and memory, but looks soft."),
                ArtworkQuality::Default => tr("Loads covers as large as they are shown."),
                ArtworkQuality::Highest => tr("Loads the original of large covers, up to 700 KB each."),
            },
        )
    }
    fn performance(&mut self, ui: &mut Ui) {
        const LIMITS: [FpsLimit; 3] = [FpsLimit::Fps60, FpsLimit::Fps90, FpsLimit::Adaptive];
        let labels = [tr("60 fps"), tr("90 fps"), tr("Adaptive")];
        if let Some(b) = self.setting_of(ui, tr("Frame rate limit"), &labels) {
            let mut limit = LIMITS.iter().position(|l| *l == self.extra.fps_limit).unwrap_or(2);
            if ui.in_rect("fps-limit", b, |ui| ui.add(Segmented::new(&mut limit, &labels).width(b.width()))).changed() {
                self.extra.fps_limit = LIMITS[limit];
                self.save()
            }
        }
        self.say(ui, tr("Adaptive follows the display refresh rate."));
        if self.setting_switch(ui, tr("Automatic performance"), !self.extra.no_tune) {
            self.extra.no_tune ^= true;
            self.pace = Default::default();
            self.save()
        }
        self.say(ui, tr("Measures how busy motion keeps the graphics card and the processor, and leaves out what you can’t see: first frames above 60 per second, then the finest light in the glass."));
        if self.setting_switch(ui, tr("Energy saver, 30 fps"), self.extra.eco) {
            self.extra.eco ^= true;
            self.save()
        }
        if self.setting_switch(ui, tr("Reduce motion"), self.extra.reduce) {
            self.extra.reduce ^= true;
            self.save()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{lookup, Language};
    use std::collections::HashSet;

    #[test]
    fn every_setting_of_a_theme_can_be_kept_and_read() {
        for (skin, theme) in Skin::ALL {
            let mut keys = HashSet::new();
            for s in settings_of(skin) {
                assert!(keys.insert(s.key) && s.key.chars().all(|c| c.is_ascii_lowercase() || c == '-'), "{theme}: {}", s.key);
                let mut words = vec![s.label];
                words.extend(Some(s.note).filter(|n| !n.is_empty()));
                match s.kind {
                    Kind::Choice(all) => {
                        assert!(all.len() > 1, "{theme}: {}", s.key);
                        words.extend(all)
                    }
                    Kind::Slider { least, most, usual, .. } => assert!(least <= usual && usual <= most, "{theme}: {}", s.key),
                    _ => (),
                }
                for (word, language) in words.iter().flat_map(|w| Language::ALL.into_iter().skip(1).map(move |l| (w, l))) {
                    assert!(lookup(language, word).is_some(), "{theme}: {word:?} has no translation, {language:?}")
                }
            }
        }
    }
    #[test]
    fn themes_keep_their_settings_apart() {
        let mut e = Extras { skin: Some(Skin::Glass), ..Default::default() };
        assert!(e.theme_switch("blurred-artwork") && e.theme_choice("background") == "From the music");
        e.set_theme_setting("blurred-artwork", Some(false.into()));
        e.set_theme_setting("background", Some("From the theme".into()));
        e.glass_mut().blur = Some(10);
        e.skin = Some(Skin::Spotify);
        assert_eq!((e.theme_number("cover-color"), e.theme_choice("background"), e.glass()), (100., "", Default::default()));
        e.set_theme_setting("cover-color", Some(40f32.into()));
        let mut e: Extras = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
        assert_eq!(e.theme_number("cover-color"), 40.);
        e.set_theme_setting("cover-color", None);
        assert_eq!(e.theme_number("cover-color"), 100.);
        e.skin = Some(Skin::Glass);
        assert!(!e.theme_switch("blurred-artwork") && e.theme_choice("background") == "From the theme" && e.glass().blur == Some(10));
        assert!(e.theme_changed());
        e.reset_theme();
        assert!(!e.theme_changed() && e.theme_switch("blurred-artwork") && e.theme_choice("background") == "From the music" && e.glass().blur.is_none());
        // Another version may have kept something else under these names.
        let odd = r#"{ "skin": "Glass", "theme_settings": { "liquid-glass": { "blurred-artwork": "no", "background": [7] }, "of-tomorrow": { "a": null } } }"#;
        let e: Extras = serde_json::from_str(odd).unwrap();
        assert!(e.theme_switch("blurred-artwork") && e.theme_choice("background") == "From the music");
    }
}
