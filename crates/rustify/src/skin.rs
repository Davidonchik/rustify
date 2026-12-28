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
        Skin::Deezer => {
            let panel = Color::hex(0x131217);
            let card = Color::hex(0x242426);
            p.fill(a, 6., Color::hex(0));
            // Sidebar on the left.
            p.fill(at(2., 2., 20., 43.), 2., panel);
            p.fill(at(4., 4.4, 8.4, 1.8), 0.8, Color::hex(0xf2eef7));
            p.fill(at(20., 4.2, 1.4, 1.4), 0.3, Color::white(0.55));
            for n in 0..2 {
                p.fill(at(4., 9.2 + n as f32 * 3.6, 1.6, 1.6), 0.8, Color::white(0.7));
                p.fill(at(6.6, 9.8 + n as f32 * 3.6, 7., 1.3), 0.6, Color::white(0.62));
            }
            p.fill(at(4., 17.2, 5., 0.9), 0.4, Color::white(0.36));
            p.fill(at(3., 19.6, 18., 3.8), 1., card);
            for n in 0..4 {
                let y = 19.6 + n as f32 * 4.2;
                let (tone, mark) = if n == 0 { (Color::hex(0xad47ff), Color::hex(0xad47ff)) } else { (Color::white(0.5), Color::white(0.42)) };
                if n > 0 {
                    p.fill(at(4., y + 0.6, 1.8, 1.8), 0.9, tone);
                    p.fill(at(7., y + 1.1, 8.5 - n as f32, 1.2), 0.6, mark);
                } else {
                    p.fill(at(4., y + 0.6, 1.8, 1.8), 0.9, Color::hex(0xad47ff));
                    p.fill(at(7., y + 1.1, 9., 1.2), 0.6, Color::hex(0xf4edff));
                }
            }
            p.fill(at(4., 38., 5., 0.9), 0.4, Color::white(0.36));
            p.fill(at(20.6, 37.7, 1.2, 1.2), 0.3, Color::white(0.5));
            p.fill(at(4., 40.2, 3.2, 3.2), 0.7, Color::hex(0x340261));
            p.fill(at(8.4, 41.2, 7., 1.2), 0.6, Color::white(0.55));
            p.fill(at(4., 44.6, 3.2, 3.2), 0.7, Color::hex(0xfac4a8));
            p.fill(at(8.4, 45.6, 6., 1.2), 0.6, Color::white(0.55));
            // Top bar of the page.
            p.fill(at(25., 3., 10., 0.8), 0.4, Color::white(0.2));
            p.fill(at(31., 4.2, 1.8, 1.8), 0.9, Color::hex(0xad47ff));
            p.fill(at(27., 3., 22., 4.6), 1.4, card);
            p.fill(at(29., 4.9, 1.4, 1.4), 0.7, Color::white(0.6));
            p.fill(at(31.6, 5.2, 12., 1.2), 0.6, Color::white(0.38));
            p.fill(at(95., 4.2, 3.4, 3.4), Corner::Capsule, Color::hex(0x6f5a8c));
            // Page title, chips and covers.
            p.fill(at(25., 10.4, 13., 2.6), 1., Color::WHITE);
            p.fill(at(39.4, 10.8, 3.4, 2.2), 0.7, card);
            p.fill(at(76., 10.2, 21., 3.4), 1.6, Color::WHITE.fade(0.12));
            p.stroke(at(76., 10.2, 21., 3.4), 1.6, 0.8, Color::white(0.3));
            p.fill(at(25., 15.4, 6.4, 2.8), Corner::Capsule, Color::hex(0x523968));
            for n in 1..4 {
                let w = [7.2, 7.6, 9.6][n - 1];
                let x = 25. + 6.4 + 2.4 + [0., 7.2, 14.8][n - 1];
                p.fill(at(x, 15.4, w, 2.8), Corner::Capsule, Color::hex(0x0a0a0b));
                p.stroke(at(x, 15.4, w, 2.8), Corner::Capsule, 0.7, Color::white(0.32));
            }
            let colors = [Color::hex(0x340261), Color::hex(0xfac4a8), Color::hex(0xfac4a8), Color::hex(0xfac4a8), Color::hex(0x5a8f2b), Color::hex(0x7a2f3a), Color::hex(0xdd3b32), Color::hex(0x9b8c7a)];
            for (n, c) in colors.into_iter().enumerate() {
                let x = 25. + (n % 4) as f32 * 15.9;
                let row = (n / 4) as f32;
                let y = 20.6 + row * 15.2;
                if y > 44. {
                    continue;
                }
                p.fill(at(x, y, 13.6, 11.4), 1.1, c);
                if n == 0 {
                    p.fill(at(x + 4., y + 2.4, 5.4, 5.4), Corner::Capsule, Color::hex(0xb56bff));
                } else if n < 4 {
                    p.fill(at(x + 4.4, y + 3.2, 4.8, 4.8), 1., Color::hex(0x7e3524));
                    p.fill(at(x + 5.4, y + 4.4, 2.8, 2.4), 0.6, c);
                }
                p.fill(at(x + 0.4, y + 12.4, 10.4, 1.4), 0.6, Color::white(0.78));
                p.fill(at(x + 0.4, y + 14.3, 6.2, 1.1), 0.5, Color::white(0.38));
            }
            // Player along the bottom.
            p.fill(at(2., 47.4, 96., 11.2), 1.6, panel);
            p.fill(at(2., 47.4, 96., 0.4), 0., Color::white(0.09));
            p.fill(at(4.4, 49.2, 7.4, 7.4), 1., Color::hex(0xb9c7a6));
            p.fill(at(13.2, 50.4, 9., 1.3), 0.6, Color::WHITE);
            p.fill(at(13.2, 52.6, 6., 1.1), 0.5, Color::white(0.45));
            p.fill(at(21., 51.6, 1.6, 1.6), Corner::Capsule, Color::hex(0xad47ff));
            p.fill(at(47.4, 49.2, 1.2, 1.4), 0.3, Color::white(0.75));
            p.fill(at(49.6, 49.2, 1.4, 1.4), 0.3, Color::white(0.75));
            p.fill(at(50.5, 49.2, 0.6, 1.4), 0.2, Color::white(0.75));
            p.fill(at(53.6, 49.2, 1.4, 1.4), 0.3, Color::white(0.75));
            p.fill(at(54.5, 49.2, 0.6, 1.4), 0.2, Color::white(0.75));
            p.fill(at(56.6, 49.2, 1.2, 1.4), 0.3, Color::white(0.75));
            p.fill(at(53., 47., 4.6, 4.6), Corner::Capsule, Color::hex(0xad47ff));
            p.fill(at(54.4, 48.1, 1.6, 1.8), 0.2, Color::hex(0xf5e9ff));
            p.fill(at(44., 54.4, 22., 0.7), 0.3, Color::white(0.2));
            p.fill(at(44., 54.4, 13., 0.7), 0.3, Color::hex(0xad47ff));
            p.fill(at(78., 50.4, 1.4, 1.4), Corner::Capsule, Color::white(0.72));
            p.fill(at(82., 49.6, 1.6, 1.6), 0.3, Color::white(0.72));
            p.fill(at(86., 49.6, 1.6, 1.6), 0.3, Color::white(0.72));
            p.fill(at(90., 50.6, 2.6, 1.2), 0.3, Color::white(0.72));
            p.fill(at(92., 50., 1.2, 2.4), 0.4, Color::white(0.72));
            p.fill(at(94.4, 50.6, 1.6, 1.2), 0.3, Color::white(0.72));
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
            Skin::Deezer => tr("Looks like the desktop app. Lightest on the GPU."),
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
    let old = user_data::read_settings(path);
    let mut all = old.as_ref().and_then(|b| serde_json::from_slice::<serde_json::Map<_, _>>(b).ok()).unwrap_or_else(|| {
        // What cannot be read is kept, like [`Desk::new`] does.
        if old.is_some() {
            let _ = std::fs::copy(path, path.with_extension("json.bak"));
        }
        Default::default()
    });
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
    store_to(&path, Skin::Glass);
    assert_eq!(std::fs::read(path.with_extension("json.bak")).unwrap(), b"{ damaged");
    let _ = std::fs::remove_dir_all(&dir);
}
