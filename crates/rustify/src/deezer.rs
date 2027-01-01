//! Deezer's dark, flat interface.
use super::*;

pub const SETTINGS: &[appearance::Setting] = &[];

impl Desk {
    pub fn deezer_layout(&mut self, ctx: &mut Context) {
        self.spotify_layout(ctx)
    }

    pub fn deezer_top_bar(&mut self, ctx: &mut Context, a: Rect, shown: f32) {
        region(ctx, "deezer-top", a, |ui| {
            ui.opacity = shown;
            let end = chrome::buttons(ui.ctx, self.v.fullscreen).width();
            self.history_buttons(ui, sub(a, 12., 16., 72., 32.));
            let x = 96.;
            let available = (a.width() - end - 56. - x - 8.).max(0.);
            if available >= 40. {
                ui.in_rect("find", sub(a, x, 8., available, 48.), |ui| {
                    let old = std::mem::replace(&mut ui.ctx.theme.control_height, 48.);
                    self.search_box(ui, available, tr("What do you want to play?"));
                    ui.ctx.theme.control_height = old;
                });
            }
            let avatar = sub(a, a.width() - end - 48., 12., 40., 40.);
            self.me(ui, avatar);
            ui.painter().fill(sub(a, 0., a.height() - 1., a.width(), 1.), 0., muted_color().fade(0.13));
        });
    }

    pub fn deezer_shelf(&mut self, ui: &mut Ui) {
        let a = ui.available();
        text(ui, sub(a, 16., 8., a.width() - 64., 42.), "Rustify", 25., Weight::Black, text_color());
        if icon(ui, "fold-deezer", sub(a, a.width() - 44., 10., 36., 36.), Icon::PanelClose, tr("Collapse Your Library"), false) {
            self.fold_library(true);
        }
        if a.height() < 470. {
            let body = Rect { min: vec2(a.left(), a.top() + 56.), max: a.max };
            ui.in_rect("deezer-library-small", body, |ui| self.shelf(ui));
            return;
        }
        let w = a.width() - 16.;
        let mut y = 58.;
        for (glyph, name, route) in [
            (Icon::Home, "Home", Route::home()),
            (Icon::Search, "Search", Route::Search(String::new())),
        ] {
            let on = if name == "Search" { matches!(self.route, Route::Search(_)) } else { matches!(self.route, Route::Home(_)) };
            if deezer_nav(ui, sub(a, 8., y, w, 38.), glyph, name, on) {
                self.visit(route);
            }
            y += 42.;
        }
        y += 8.;
        text(ui, sub(a, 16., y, w - 16., 24.), tr("Library"), 12., Weight::Semibold, muted_color());
        y += 28.;
        for (glyph, name, kind) in [
            (Icon::Listing, "Playlists", 0),
            (Icon::Music, "Albums", 1),
            (Icon::User, "Artists", 2),
        ] {
            let on = self.route == Route::library() && self.v.kind == Some(kind);
            if deezer_nav(ui, sub(a, 8., y, w, 38.), glyph, name, on) {
                self.v.kind = Some(kind);
                self.visit(Route::library());
            }
            y += 40.;
        }
        if deezer_nav(ui, sub(a, 8., y, w, 38.), Icon::Folder, "Local files", self.route == Route::Files) {
            self.visit(Route::Files);
        }
        y += 48.;
        let heading = sub(a, 16., y, w - 60., 28.);
        let (all, hover) = hit(ui, "all-library", heading, tr("Your Library"));
        text(ui, heading, tr("Your Library"), 12., Weight::Semibold, muted_color().lerp(text_color(), hover));
        if all.clicked() {
            self.v.kind = None;
            self.visit(Route::library());
        }
        if icon(ui, "create-deezer", sub(a, a.width() - 44., y, 32., 28.), Icon::Plus, tr("Create playlist or folder"), false) {
            self.popup(ui.ctx, menus::Menu::Create);
        }
        y += 32.;
        let bottom = (a.bottom() - 42.).max(a.top() + y);
        self.items(ui, Rect { min: vec2(a.left(), a.top() + y), max: vec2(a.right(), bottom) }, false);
        let foot = sub(a, 8., a.height() - 40., w - 42., 36.);
        if deezer_nav(ui, foot, Icon::Palette, "Themes", matches!(self.route, Route::Themes | Route::Theme(_))) {
            self.visit(Route::Themes);
        }
        if icon(ui, "deezer-settings", sub(a, a.width() - 42., a.height() - 40., 36., 36.), Icon::Gear, tr("Settings"), self.route == Route::Settings) {
            self.visit(Route::Settings);
        }
    }
}

fn deezer_nav(ui: &mut Ui, a: Rect, glyph: Icon, label: &'static str, on: bool) -> bool {
    let (r, h) = hit(ui, label, a, tr(label));
    let active = ui.ctx.animate_bool(r.id.with("selected"), on, Tuning::SNAP).clamp(0., 1.);
    let fill = css::active().surface_bg.unwrap_or_else(|| Color::white(0.08));
    ui.painter().fill(a, 8., fill.fade(active.max(h * 0.55)));
    let color = muted_color().lerp(text_color(), h.max(active));
    ui.painter().icon(vec2(a.left() + 18., a.center().y), 19., glyph, color.lerp(accent_color(), active));
    text(ui, sub(a, 36., 0., a.width() - 44., a.height()), tr(label), 14.5, Weight::Semibold, color);
    r.clicked()
}

#[test]
fn deezer_skin_round_trips_and_keeps_its_colors() {
    let skin = serde_json::to_string(&Skin::Deezer).unwrap();
    assert_eq!(serde_json::from_str::<Skin>(&skin).unwrap(), Skin::Deezer);
    let colors = css::resolve_in(css::CustomTheme::default(), Skin::Deezer);
    assert_eq!(colors.bg_top, Some(Color::BLACK));
    assert_eq!(colors.accent, Some(Color::hex(0xad47ff)));
    assert_eq!(colors.play_color, Some(Color::WHITE));
    let custom = css::CustomTheme { accent: Some(Color::hex(0x123456)), ..Default::default() };
    assert_eq!(css::resolve_in(custom, Skin::Deezer).accent, custom.accent);
}
