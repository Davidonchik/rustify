//! The choice between the two versions of the interface, on the first start and in Settings.
use super::*;
use rust_glass::accessibility::Role;

/// A version in a few strokes.
fn preview(ui: &mut Ui, a: Rect, skin: Skin) {
    on_color(ui, |ui| preview_dark(ui, a, skin))
}
fn preview_dark(ui: &mut Ui, a: Rect, skin: Skin) {
    let k = a.width() / 100.;
    let at = |x: f32, y: f32, w: f32, h: f32| sub(a, x * k, y * k, w * k, h * k);
    let line = Color::white(0.32);
    let mut p = ui.painter();
    match skin {
        Skin::Spotify => {
            let panel = Color::hex(0x121212);
            p.fill(a, 6., Color::hex(0));
            p.fill(at(40., 2.5, 26., 4.), Corner::Capsule, Color::hex(0x2a2a2a));
            p.fill(at(34., 2.5, 4., 4.), Corner::Capsule, Color::hex(0x2a2a2a));
            p.fill(at(2., 9., 20., 40.), 3., panel);
            p.fill(at(24., 9., 74., 40.), 3., panel);
            p.gradient(at(24., 9., 74., 22.), 3., Color::hex(0x3f6db5), panel, vec2(0., 1.));
            p.fill(at(28., 13., 13., 13.), 2., Color::hex(0x8fb4e8));
            p.fill(at(44., 19., 30., 5.), 2., Color::WHITE);
            p.fill(at(28., 29., 5., 5.), Corner::Capsule, Color::hex(0x1ed760));
            for n in 0..3 {
                p.fill(at(28., 37. + n as f32 * 4., 40., 1.4), 1., line);
            }
            for n in 0..5 {
                p.fill(at(4., 12. + n as f32 * 7., 5., 5.), 1.5, Color::hex(0x3a3a3a));
                p.fill(at(11., 13.8 + n as f32 * 7., 8., 1.4), 1., line);
            }
            p.fill(at(36., 55.5, 28., 1.), 1., line);
            p.fill(at(48., 50.7, 3.6, 3.6), Corner::Capsule, Color::WHITE);
            p.fill(at(3., 51., 6., 6.), 1.5, Color::hex(0x8fb4e8));
        }
        Skin::Apple => {
            p.fill(a, 6., Color::hex(0x1c2a3a));
            p.fill(at(0., 0., 22., 60.), 6., Color::white(0.07));
            for n in 0..6 {
                p.fill(at(4., 11. + n as f32 * 5.6, 2.6, 2.6), 1., apple::BLUE);
                p.fill(at(8.5, 11.6 + n as f32 * 5.6, 9., 1.4), 1., line);
            }
            // Whoever is signed in, at the bottom.
            p.fill(at(3.4, 52.4, 3.8, 3.8), Corner::Capsule, Color::hex(0x568ae0));
            p.fill(at(8.5, 53.6, 9., 1.4), 1., line);
            p.fill(at(27., 7., 18., 18.), 2., Color::hex(0x568ae0));
            p.fill(at(49., 10., 26., 3.), 1., Color::WHITE);
            p.fill(at(49., 15., 18., 2.), 1., line);
            p.fill(at(49., 20., 13., 4.4), Corner::Capsule, Color::WHITE);
            for n in 0..4 {
                p.fill(at(27., 30. + n as f32 * 5., 66., 0.4), 0., line);
                p.fill(at(27., 31.8 + n as f32 * 5., 28., 1.4), 1., line);
            }
            p.fill(at(36., 50., 50., 6.4), Corner::Capsule, Color::hex(0x4a586d));
            p.fill(at(40., 51.8, 2.6, 2.6), Corner::Capsule, Color::WHITE);
        }
        Skin::Glass => {
            let glass = Color::white(0.15);
            p.gradient(a, 6., Color::hex(0x6d55b8), Color::hex(0x1b1a3a), vec2(0.4, 1.));
            p.fill(at(3., 3., 22., 42.), 5., glass);
            p.fill(at(28., 3., 8., 4.), Corner::Capsule, glass);
            p.fill(at(44., 3., 36., 4.), Corner::Capsule, Color::white(0.24));
            p.fill(at(93., 3., 4., 4.), Corner::Capsule, Color::hex(0xe7beff));
            p.fill(at(28., 12., 13., 13.), 3., Color::hex(0xe7beff));
            p.fill(at(44., 14., 28., 4.), 2., Color::WHITE);
            for n in 0..5 {
                if n < 4 {
                    p.fill(at(28., 29. + n as f32 * 4.4, 52., 1.4), 1., line);
                }
                p.fill(at(6., 6. + n as f32 * 7.6, 5., 5.), 1.5, Color::white(0.24));
                p.fill(at(13., 7.8 + n as f32 * 7.6, 9., 1.4), 1., line);
            }
            p.fill(at(3., 48., 94., 9.), 5., Color::white(0.24));
            p.fill(at(4.5, 49.5, 6., 6.), 2., Color::hex(0xe7beff));
            p.fill(at(47.3, 49.8, 5.4, 5.4), Corner::Capsule, Color::WHITE);
            p.fill(at(78., 51.8, 15., 1.4), 1., line);
        }
        Skin::CrimsonGlass => {
            p.fill(a, 6., Color::hex(0x09090d));
            p.fill(at(0., 0., 22., 50.), 4., Color::white(0.06));
            p.fill(at(7.5, 6.5, 7., 7.), Corner::Capsule, Color::hex(0xff2e4c));
            p.fill(at(32., 4., 36., 5.), Corner::Capsule, Color::white(0.14));
            p.fill(at(26., 14., 54., 18.), 4., Color::white(0.08));
            p.fill(at(0., 51., 84., 9.), 2., Color::white(0.08));
            p.fill(at(0., 51., 34., 1.5), 0., Color::hex(0xff2e4c));
        }
    }
}
/// Width of one of the versions in `w`.
fn card_width(w: f32) -> f32 {
    let n = Skin::ALL.len() as f32;
    (w - 16. * (n - 1.)) / n
}
/// How tall [`cards`] are when they get `w`.
pub fn cards_height(w: f32) -> f32 {
    (card_width(w) - 24.) * 0.6 + 106.
}
/// All versions next to each other. Returns the one that was pressed.
pub fn cards(ui: &mut Ui, a: Rect, on: Option<Skin>) -> Option<Skin> {
    let w = card_width(a.width());
    let mut picked = None;
    for (n, (skin, name)) in Skin::ALL.into_iter().enumerate() {
        let b = sub(a, n as f32 * (w + 16.), 0., w, a.height());
        let what = match skin {
            Skin::Spotify => tr("Looks like the desktop app. Lightest on the GPU."),
            Skin::Glass => tr("Blurred glass over the artwork."),
            Skin::Apple => tr("Looks like Music on a Mac."),
            Skin::CrimsonGlass => tr("Stream-first glass layout with a collapsible rail."),
        };
        let (r, h) = hit_line(ui, ("skin", n), b, name);
        if let Some(node) = ui.ctx.access_edit(r.id) {
            node.label = format!("{name}. {what}");
            // Nothing is chosen on the first start.
            if on.is_some() {
                node.role = Role::RadioButton;
                node.toggled(on == Some(skin));
            }
        }
        let t = ui.ctx.animate_bool(r.id.with("on"), on == Some(skin), Tuning::SNAP);
        ui.painter().fill(b, 12., Color::white(0.06 + 0.05 * h));
        ui.painter().stroke(b, 12., 2., accent_color().fade(t.max(h * 0.5)));
        let pic = sub(b, 12., 12., w - 24., (w - 24.) * 0.6);
        preview(ui, pic, skin);
        text(ui, sub(b, 14., pic.height() + 20., w - 28., 24.), name, 16., Weight::Bold, WHITE);
        let l = clamp(ui, what, 13., Weight::Regular, w - 28., 3);
        ui.painter().text(vec2(b.left() + 14., pic.bottom() + 34.), &l, muted_color());
        if r.clicked() {
            picked = Some(skin)
        }
    }
    picked
}
/// The first thing a new listener sees.
pub fn choose(ctx: &mut Context) -> Option<Skin> {
    let s = ctx.screen;
    let w = (s.width() - 64.).min(1040.);
    let h = cards_height(w);
    let area = Rect::from_center_size(s.center(), vec2(w, h + 104.));
    region(ctx, "choose-skin", area, |ui| {
        let (title, note) = (tr("How should Rustify look?"), tr("You can switch at any time on the Themes page."));
        let (a, b) = (sub(area, 0., 0., w, 44.), sub(area, 0., 48., w, 24.));
        mark_heading(ui, a, title);
        center_snug(ui, a, title, 32., Weight::Bold, WHITE);
        if let Some(n) = ui.access(ui.make_id("note"), Role::Label, b) {
            n.label(note);
        }
        center_snug(ui, b, note, 15., Weight::Regular, MUTED);
        cards(ui, sub(area, 0., 104., w, h), None)
    })
}
/// Remembers the choice of somebody who has not signed in yet. Afterwards [`Desk::save`] does.
pub fn store(skin: Skin) {
    store_to(&user_data::data_dir().join("interface.json"), skin)
}

fn store_to(path: &std::path::Path, skin: Skin) {
    let mut all: serde_json::Map<String, serde_json::Value> =
        user_data::read_json_settings(path).unwrap_or_default();
    all.insert("skin".into(), serde_json::json!(skin));
    let _ = user_data::write_settings(path, serde_json::Value::Object(all).to_string().as_bytes());
}

impl Desk {
    pub fn set_skin(&mut self, ctx: &mut Context, skin: Skin) {
        self.use_theme_named(ctx, themes::official(skin))
    }
    pub fn show_skin(&mut self, ctx: &mut Context, skin: Skin) {
        self.extra.skin = Some(skin);
        css::set_skin(skin);
        css::set_colors(self.extra.palette().copied().unwrap_or_default());
        fonts(ctx, skin);
        self.look = Look::of(skin);
        self.look.apply(ctx);
        if apple::Place::of(&self.route).is_some() {
            // Only that version has these pages.
            self.switch(Route::home())
        }
        // Only one of the two keeps blurred covers.
        self.art.clear(ctx);
        ctx.close_popups();
        // The page this was chosen on would vanish under them.
        if self.v.pane == Pane::Lyrics {
            self.v.pane = Pane::None
        }
        ctx.request_repaint()
    }
}

#[test]
fn a_choice_before_signing_in_keeps_the_other_settings() {
    let dir = std::env::temp_dir().join(format!("rustify-skin-test-{}", std::process::id()));
    let path = dir.join("interface.json");
    let _ = std::fs::remove_dir_all(&dir);
    let read = || serde_json::from_slice::<serde_json::Value>(&std::fs::read(&path).unwrap()).unwrap();

    store_to(&path, Skin::Glass);
    assert_eq!(read(), serde_json::json!({ "skin": Skin::Glass }));
    std::fs::write(&path, r#"{ "zoom": 1, "of a later version": [2] }"#).unwrap();
    store_to(&path, Skin::Spotify);
    assert_eq!(read(), serde_json::json!({ "skin": Skin::Spotify, "zoom": 1, "of a later version": [2] }));
    let extra: Extras = serde_json::from_value(read()).unwrap();
    assert_eq!((extra.skin, extra.zoom, extra.lyric_size), (Some(Skin::Spotify), 1, 1));
    assert_eq!(serde_json::from_str::<Extras>("{}").unwrap().skin, None, "older settings ask once");

    std::fs::write(&path, "{ damaged").unwrap();
    let backup = path.with_extension("json.bak");
    std::fs::create_dir(&backup).unwrap();
    store_to(&path, Skin::Glass);
    assert_eq!(std::fs::read(&path).unwrap(), b"{ damaged");
    std::fs::remove_dir(&backup).unwrap();
    store_to(&path, Skin::Glass);
    assert_eq!(std::fs::read(path.with_extension("json.bak")).unwrap(), b"{ damaged");
    let _ = std::fs::remove_dir_all(&dir);
}
