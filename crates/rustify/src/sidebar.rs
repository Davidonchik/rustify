//! The Spotify sidebar and the Now Playing view shared with Liquid Glass and the Apple Music sheet.
use super::*;
use changes::Change;
use menus::Menu;
use rust_glass::{geometry::lerp, paint::Feather};
use spotify::{card_color, panel_color};

const WIDTH: f32 = 378.;
const NARROWEST: f32 = 252.;
/// What is left of the panel when it is closed, and that under the pointer.
pub const STRIP: f32 = 36.;
pub const PEEK: f32 = 46.8;
/// How much of the song shows through there.
const PEEK_SHOWN: f32 = 0.16;
/// How long the song takes to its place when the panel opens.
const OPENS: f64 = 0.2;
/// From the edge of the panel to its cards. Scroll bars lie on the edge itself.
const PAD: f32 = 14.4;
/// Rows reach this much further out than their covers.
const ROW_PAD: f32 = 7.2;
const HEAD: f32 = 57.6;
const SONG: f32 = 87.;
const ROW: f32 = 57.6;
const COVER: f32 = 43.2;
const GAP: f32 = 14.4;
const TEXT: f32 = 14.4;
const SMALL: f32 = 12.6;
/// The corners of a card, and of what fills it up to its edge.
const CARD: f32 = 7.2;
const PLAYED: usize = 50;
/// The card with lyrics, as tall as in Spotify, and how much taller it gets.
const LYRICS_TALL: f32 = 159.;
const LYRICS_GROWS: f32 = 2.5;

/// Glass panels show through the cards.
fn raised() -> Color {
    if css::spotify() {
        card_color()
    } else if css::apple() {
        Color::white(0.075)
    } else {
        Color::black(0.24)
    }
}
fn card_radius() -> f32 {
    if css::spotify() || css::apple() { CARD } else { 16. }
}
/// The ground of the lyrics: the color of the cover, as dark as light text needs.
fn lyrics_ground(cover: Color) -> Color {
    let (hue, sat, value) = cover.to_hsv();
    Color::from_hsv(hue, if sat > 0.15 { (sat * 1.25).min(1.) } else { sat }, (value * 0.6).clamp(0.2, 0.38))
}

/// Contributors by name with all their roles, the most important first.
fn credit_rows(c: &TrackCredits) -> Vec<CreditPerson> {
    let mut out: Vec<CreditPerson> = Vec::new();
    for p in c.groups.iter().flat_map(|g| &g.people) {
        match out.iter_mut().find(|o| o.name == p.name) {
            Some(o) => {
                if !p.role.is_empty() && !o.role.split(" • ").any(|r| r == p.role) {
                    if !o.role.is_empty() {
                        o.role.push_str(" • ")
                    }
                    o.role.push_str(&p.role)
                }
                o.uri = o.uri.take().or_else(|| p.uri.clone())
            }
            None => out.push(p.clone()),
        }
    }
    out.truncate(3);
    out
}
/// How far a title that is `over` wider than its place has moved `t` seconds after the pointer came.
fn slide_at(t: f32, over: f32) -> f32 {
    let (wait, run) = (0.6, over / 40.);
    let t = t % (2. * (wait + run));
    if t < wait + run { ((t - wait) * 40.).clamp(0., over) } else { over - ((t - 2. * wait - run) * 40.).clamp(0., over) }
}
/// One line that runs under a soft edge, and moves while the pointer is on it.
fn sliding_text(ui: &mut Ui, key: &str, a: Rect, s: &str, size: f32, on_picture: bool) {
    let l = ui.layout_text(s, &TextStyle::new(size).weight(Weight::Bold));
    let y = (a.center().y - l.size.y * 0.5).round();
    let over = l.size.x - a.width();
    if over <= 0.5 {
        ui.painter().text(vec2(a.left(), y), &l, text_color());
        return;
    }
    let id = ui.make_id((key, s));
    let on = !ui.ctx.theme.reduce_motion && ui.pointer_in(a);
    let (since, mut x): (f64, f32) = ui.ctx.try_get(id).unwrap_or((ui.ctx.time, 0.));
    let since = if on { since } else { ui.ctx.time };
    x = if on { slide_at((ui.ctx.time - since) as f32, over + 14.) } else { x * (-14. * ui.ctx.dt).exp() };
    if x < 0.3 && !on {
        x = 0.
    }
    if on || x > 0. {
        ui.ctx.request_repaint()
    }
    ui.ctx.set(id, (since, x));
    let clip = ui.clip;
    ui.clip = clip.intersect(a);
    if !css::spotify() || css::see_through() || on_picture {
        // Nothing can be painted over the end of it on glass.
        let was = ui.mask;
        let soft = Feather { left: 16. * (x / 16.).min(1.), right: 16., ..Feather::default() };
        ui.mask = ui.painter().add_mask(a, 0., false, soft);
        ui.painter().text(vec2(a.left() - x, y), &l, text_color());
        (ui.mask, ui.clip) = (was, clip);
        return;
    }
    ui.painter().text(vec2(a.left() - x, y), &l, text_color());
    let edge = |x| rect(x, a.top(), 16., a.height());
    let left = (x / 16.).min(1.);
    let panel = panel_color();
    ui.painter().gradient(edge(a.right() - 16.), 0., panel.fade(0.), panel, vec2(1., 0.));
    ui.painter().gradient(edge(a.left()), 0., panel.fade(left), panel.fade(0.), vec2(1., 0.));
    ui.clip = clip
}
/// Where the menu button of a row is.
fn row_menu(b: Rect) -> Rect {
    Rect::from_center_size(vec2(b.right() - 22.8, b.center().y), Vec2::splat(30.))
}
/// Whether the last press on a row meant its menu button.
fn on_menu(ui: &Ui, b: Rect) -> bool {
    ui.ctx.input.pointer.is_some_and(|p| row_menu(b).contains(p))
}

/// How tall the Canvas behind the Now Playing view is on a panel `w` wide and `h` high.
fn now_hero_height(w: f32, h: f32) -> f32 {
    let ratio = if css::apple() { 1.28 } else { 1.30 };
    (w * ratio).min((h * 0.88).max(96.)).min(h)
}
/// Whether the pointer is on this part of the panel, eased.
fn side_hover(ui: &mut Ui, id: &str, a: Rect) -> f32 {
    let on = ui.enabled && ui.pointer_in(a);
    ui.ctx.animate_bool(Id::new(id), on, Tuning::SNAP).clamp(0., 1.)
}
impl Desk {
    /// Draws `views` over one another, the last one on top.
    fn side_views(&mut self, ui: &mut Ui, a: Rect, views: [Option<(u8, f32)>; 2], draw: impl Fn(&mut Self, &mut Ui, u8)) {
        let (layer, id, clip, mask, surface, opacity) = (ui.layer, ui.id, ui.clip, ui.mask, ui.surface, ui.opacity);
        for (n, (view, shown)) in views.into_iter().enumerate().filter_map(|(n, v)| Some((n, v?))) {
            let mut u = Ui::new(ui.ctx, layer, id.with(("side-view", view)), a);
            u.clip = clip.intersect(a);
            u.mask = mask;
            u.surface = surface;
            u.opacity = opacity * shown;
            u.enabled = n == 1;
            u.spacing = 0.;
            draw(self, &mut u, view)
        }
    }
    /// Width of the panel when it is open.
    pub fn side_width(&self) -> f32 {
        if self.extra.side_width > 0. { self.extra.side_width.clamp(NARROWEST, WIDTH) } else { WIDTH }
    }
    /// The closed panel. The song shines through it under the pointer, and a press opens it.
    pub fn side_strip(&mut self, ui: &mut Ui, a: Rect, peek: f32) {
        if peek > 0.005 {
            let b = rect(a.left(), a.top(), self.side_width(), a.height());
            self.side_views(ui, b, [Some((3, PEEK_SHOWN * peek.min(1.))), None], |d, ui, _| d.side_view(ui, Pane::Details))
        }
        let (r, h) = hit(ui, "show", a, tr("Show Now Playing view"));
        ui.painter().icon(a.center(), 16., Icon::ChevronLeft, muted_color().lerp(text_color(), h));
        self.v.side_peek = r.hovered;
        if r.clicked() {
            self.v.side_peek = false;
            self.flip(Pane::Details)
        }
    }
    /// The gap between the page and the panel. It shows a line while it can be dragged.
    pub fn side_edge(&mut self, ctx: &mut Context, side: Rect) {
        let gap = self.look.gap;
        let id = Id::new("side-edge");
        let a = rect(side.left() - gap, side.top(), gap, side.height());
        let layer = ctx.layer(id, Order::Bar);
        let r = ctx.interact(id, a, ctx.screen, layer, Sense::Drag);
        let mut to = ctx.take_access_number(id).map(|w| w as f32);
        if r.pressed {
            self.v.side_pull = side.width()
        } else if r.held && r.delta.x != 0. {
            self.v.side_pull -= r.delta.x;
            to = Some(self.v.side_pull)
        } else if r.focused && ctx.input.take_key(Key::Left) {
            to = Some(side.width() + 20.)
        } else if r.focused && ctx.input.take_key(Key::Right) {
            to = Some(side.width() - 20.)
        }
        if let Some(w) = to {
            self.extra.side_width = w.round().clamp(NARROWEST, WIDTH);
            ctx.request_repaint()
        }
        if r.released || to.is_some() && !r.held {
            self.save()
        }
        if r.hovered || r.held {
            ctx.cursor = rust_glass::context::Cursor::ResizeHorizontal
        }
        let mut ui = Ui::new(ctx, layer, id, a);
        let t = ui.ctx.animate_bool(id.with("hover"), r.hovered || r.held, Tuning::SNAP);
        let line = Rect::from_center_size(a.center(), vec2(1., a.height()));
        ui.painter().fill(line, 0., Color::white(0.49 * t));
        ui.focus_ring(id, line, 4.);
        if let Some(n) = ui.access(id, rust_glass::accessibility::Role::Slider, a) {
            n.label(tr("Panel width")).numeric(side.width().into(), NARROWEST.into(), WIDTH.into(), None);
        }
        ui.focusable(id)
    }
    /// What is open next to the page: the song that plays, the queue, or devices.
    pub fn side_panel(&mut self, ui: &mut Ui) {
        const PANES: [Pane; 5] = [Pane::Queue, Pane::Connect, Pane::AudioOutput, Pane::Details, Pane::Friends];
        let code = |p: Pane| PANES.iter().position(|x| *x == p).unwrap_or(3) as u8;
        let now = ui.ctx.time;
        if self.v.pane_seen != Some(self.v.pane) {
            self.v.pane_prev = self.v.pane_seen;
            self.v.pane_at = now;
            self.v.pane_seen = Some(self.v.pane)
        }
        let t = if self.extra.reduce { 1. } else { ((now - self.v.pane_at) / motion::secs(Move::Panel, OPENS)).clamp(0., 1.) as f32 };
        let mut a = ui.available();
        if self.v.pane_prev.is_none() {
            // It comes from where the strip was.
            a = a.translate(vec2((a.width() - PEEK) * (1. - t) * (1. - t), 0.))
        }
        if t >= 1. {
            self.v.pane_prev = None
        } else {
            ui.ctx.request_repaint()
        }
        let t = t * t * (3. - 2. * t);
        let old = self.v.pane_prev.map(|p| (code(p), 1. - t));
        let shown = if old.is_some() { t } else { 1. };
        self.side_views(ui, a, [old, Some((code(self.v.pane), shown))], |d, ui, n| d.side_view(ui, PANES[n as usize]))
    }
    fn side_view(&mut self, ui: &mut Ui, pane: Pane) {
        let a = ui.available();
        let head = sub(a, PAD, 0., a.width() - 2. * PAD, HEAD);
        let body = Rect { min: vec2(a.left(), a.top() + HEAD), max: a.max };
        if pane == Pane::Friends {
            self.friends_panel(ui, head, body);
            return;
        }
        if pane == Pane::Details {
            self.now_panel(ui, a, HEAD);
            return;
        }
        if icon(ui, "close", Rect::from_center_size(vec2(a.right() - 26., head.center().y), Vec2::splat(28.)), Icon::Close, tr("Close panel"), false) {
            self.v.pane = Pane::None
        }
        if pane == Pane::Queue {
            return self.queue_view(ui, head, body);
        }
        let title = if pane == Pane::Connect { tr("Devices") } else { tr("Audio output") };
        text(ui, sub(head, 0., 0., head.width() - 36., HEAD), title, TEXT, Weight::Bold, WHITE);
        ui.in_rect("body", body.shrink2(vec2(PAD, 0.)), |ui| {
            ui.spacing = 12.;
            if pane == Pane::Connect { self.connect_pane(ui) } else { self.devices(ui) }
        });
    }

    // ----- queue -----

    fn queue_view(&mut self, ui: &mut Ui, head: Rect, body: Rect) {
        let mut x = head.left();
        for (i, label) in [tr("Queue"), tr("Recently played")].into_iter().enumerate() {
            let w = ui.ctx.measure(label, SMALL, Weight::Bold).x;
            let a = rect(x, head.top() + 8., w, HEAD - 16.);
            let (r, h) = hit(ui, ("queue-tab", i), a, label);
            let on = ui.ctx.animate_bool(r.id.with("on"), self.v.queue_tab == i as u8, Tuning::SNAP).clamp(0., 1.);
            text(ui, a.expand2(vec2(1., 0.)).translate(vec2(1., 0.)), label, SMALL, Weight::Bold, muted_color().lerp(text_color(), h.max(on)));
            ui.painter().fill(rect(x, head.top() + 43., w, 1.8), 0.9, if css::see_through() { accent_color() } else { SPOTIFY_GREEN }.fade(on));
            if r.clicked() {
                self.pick_queue_tab(ui.ctx, i as u8)
            }
            x += w + 22.
        }
        self.queue_tabs(ui, body, |d, ui, n| if n == 0 { d.up_next(ui) } else { d.played_view(ui) })
    }
    /// Whether the sheet with the queue begins with the song that plays, as Spotify shows it.
    pub fn song_first(&self) -> bool {
        css::apple() && self.extra.theme_switch("spotify-player")
    }
    /// Shows what comes next (0) or what was played (1).
    pub fn pick_queue_tab(&mut self, ctx: &Context, tab: u8) {
        if self.v.queue_tab != tab {
            self.v.queue_tab = tab;
            self.v.queue_tab_at = ctx.time
        }
    }
    /// How much the tab that was picked last is there already.
    pub fn queue_tab_shown(&self, ctx: &mut Context) -> f32 {
        let t = if self.extra.reduce { 1. } else { ((ctx.time - self.v.queue_tab_at) / 0.16).clamp(0., 1.) as f32 };
        if t < 1. {
            ctx.request_repaint()
        }
        t
    }
    /// The one of the two that is picked, which fades in over the other one.
    pub fn queue_tabs(&mut self, ui: &mut Ui, body: Rect, draw: impl Fn(&mut Self, &mut Ui, u8)) {
        let (t, tab) = (self.queue_tab_shown(ui.ctx), self.v.queue_tab);
        let old = (t < 1.).then_some((1 - tab, 1. - t));
        self.side_views(ui, body, [old, Some((tab, t))], draw)
    }
    fn up_next(&mut self, ui: &mut Ui) {
        panel_scroll(ui).id("next").fade(4., 12.).show(ui, |ui| {
            ui.spacing = 0.;
            if let Some(song) = self.audio.now_playing.clone() {
                side_title(ui, tr("Now playing"), 42.);
                let b = row(ui, ROW);
                let (r, h) = hit(ui, "current", b, item_title(&song.uri, &song.title));
                self.side_row(ui, b, &recent_item_from_track(&song), song.explicit, h, true);
                self.v.right_targets.push((b, Menu::track(song.clone(), None)));
                if r.secondary_clicked || r.clicked() && on_menu(ui, b) {
                    self.popup(ui.ctx, Menu::track(song, None))
                } else if r.clicked() {
                    self.toggle()
                }
            }
            if self.audio.upcoming.is_empty() {
                side_title(ui, tr("Nothing up next"), 52.);
                let a = row(ui, 20.);
                text(ui, sub(a, ROW_PAD, 0., a.width() - 2. * ROW_PAD, 20.), tr("Right-click a song to queue it"), SMALL, Weight::Regular, MUTED)
            }
            self.queue_groups(ui);
            ui.space(12.)
        })
    }
    /// What was played on this computer, or by the account as long as that is nothing.
    pub fn played_items(&mut self) -> Vec<RecentItem> {
        if !self.extra.played.is_empty() {
            return self.extra.played.clone();
        }
        let key = Route::Recents(0);
        self.ensure(&key);
        match self.pages.get(&key).map(AsRef::as_ref) {
            Some(Page::Recent(r)) => r.items.iter().filter(|i| i.kind == EntityKind::Track).cloned().collect(),
            _ => Vec::new(),
        }
    }
    pub fn nothing_played(&mut self) -> bool {
        self.extra.played.is_empty() && self.played_items().is_empty()
    }
    /// Asks once for the artists of songs that were played before their pages were kept.
    pub fn know_played(&mut self) {
        if !std::mem::replace(&mut self.v.played_known, true) {
            let uris: Vec<String> = self.extra.played.iter().filter(|i| i.artists.is_empty() && i.uri.starts_with("spotify:track:")).map(|i| i.uri.clone()).collect();
            if !uris.is_empty() {
                self.jobs.played(uris)
            }
        }
    }
    /// Plays one of those, or pauses it.
    pub fn play_played(&mut self, ctx: &mut Context, i: &RecentItem) {
        if self.audio.now_playing.as_ref().is_some_and(|t| t.uri == i.uri) {
            self.toggle()
        } else if rustify_core::dj::is_uri(&i.uri) {
            self.toggle_dj(ctx);
        } else {
            match Route::link(&i.uri) {
                Some(route) => self.play_route(ctx, route),
                None => self.open(ctx, &i.uri),
            }
        }
    }
    /// The menu of one of those.
    pub fn played_menu(&self, i: &RecentItem) -> Menu {
        self.card_target(&Card { uri: i.uri.clone(), kind: i.kind, title: i.title.clone(), subtitle: i.subtitle.clone(), art: i.art.clone(), color: i.color, round: false, track: None })
    }
    fn played_view(&mut self, ui: &mut Ui) {
        let items = self.played_items();
        panel_scroll(ui).id("played").fade(4., 12.).show(ui, |ui| {
            ui.spacing = 0.;
            if items.is_empty() {
                side_title(ui, tr("Nothing played yet"), 42.);
                let a = row(ui, 20.);
                text(ui, sub(a, ROW_PAD, 0., a.width() - 2. * ROW_PAD, 20.), tr("What you play shows up here"), SMALL, Weight::Regular, MUTED)
            }
            for (n, i) in items.iter().enumerate() {
                let b = row(ui, ROW);
                if !b.intersects(&ui.clip) {
                    continue;
                }
                let (r, h) = hit(ui, ("played", n), b, item_title(&i.uri, &i.title));
                let on = self.audio.now_playing.as_ref().is_some_and(|t| t.uri == i.uri);
                self.side_row(ui, b, i, false, h, on);
                let menu = self.played_menu(i);
                self.v.right_targets.push((b, menu.clone()));
                if r.secondary_clicked || r.clicked() && on_menu(ui, b) {
                    self.popup(ui.ctx, menu)
                } else if r.clicked() {
                    self.play_played(ui.ctx, i)
                }
            }
            ui.space(12.)
        })
    }
    /// Cover, title and artists of a song. The pointer brings its play and menu buttons.
    pub fn side_row(&mut self, ui: &mut Ui, b: Rect, i: &RecentItem, explicit: bool, h: f32, on: bool) {
        ui.painter().fill(b, 3.6, Color::white(0.1 * h));
        let art = Rect::from_center_size(vec2(b.left() + ROW_PAD + COVER * 0.5, b.center().y), Vec2::splat(COVER));
        self.cover(ui, art, &i.art, false, Icon::Music);
        if h > 0.01 {
            let glyph = if on && self.audio.is_on() { Icon::Pause } else { Icon::Play };
            on_color(ui, |ui| {
                ui.painter().fill(art, 3.6, Color::black(0.5 * h));
                ui.painter().icon(art.center(), 20., glyph, WHITE.fade(h))
            });
            ui.painter().icon(row_menu(b).center(), 20., Icon::Ellipsis, muted_color().fade(h))
        }
        if self.audio.is_suggested(&i.uri) {
            suggested_badge(ui, art)
        }
        let x = ROW_PAD + 54.5;
        let w = b.width() - x - lerp(8., 42., h);
        text(ui, sub(b, x, 8.8, w, 20.), item_title(&i.uri, &i.title), TEXT, Weight::Medium, if on { accent_color() } else { WHITE });
        let e = if explicit { explicit_badge(ui, sub(b, x, 30.2, 17., 18.)) } else { 0. };
        text(ui, sub(b, x + e, 30.2, w - e, 18.), &i18n::subtitle(&strip_html(&i.subtitle)), SMALL, Weight::Regular, muted_color().lerp(text_color(), h))
    }
    /// Keeps the song that has just begun for the list of played ones.
    pub fn remember_played(&mut self) {
        let Some(t) = self.audio.now_playing.as_ref().filter(|t| self.audio.is_playing() && t.uri != self.v.played_last) else { return };
        self.v.played_last = t.uri.clone();
        if t.narration.is_some() || local_files::is_local_uri(&t.uri) || self.extra.played.first().is_some_and(|p| p.uri == t.uri) {
            return;
        }
        self.extra.played.insert(0, RecentItem { added_at: session::iso(session::now_ms()), ..recent_item_from_track(t) });
        self.extra.played.truncate(PLAYED);
        self.save()
    }

    // ----- the song that plays -----

    /// The song on the sheet of the Apple Music version, with the lists of the queue at its end.
    pub fn song_view(&mut self, ui: &mut Ui) {
        self.now_panel(ui, ui.available(), 46.);
    }
    pub(super) fn now_panel(&mut self, ui: &mut Ui, a: Rect, top: f32) {
        let hover = side_hover(ui, "side-hover", a);
        let body = Rect { min: vec2(a.left(), a.top() + top), max: a.max };
        ui.in_rect("now", body, |ui| {
            ui.clip = ui.clip.intersect(a);
            if !css::apple() {
                let radius = if css::spotify() { spotify::corner() } else { self.look.radius };
                ui.mask = ui.painter().add_mask(a, radius, false, Feather::default());
            }
            self.now_playing_view(ui, a, hover)
        });
        if css::spotify() || css::apple() {
            let head = sub(a, PAD, (top - HEAD) * 0.5, a.width() - 2. * PAD, HEAD);
            if self.canvas_ready() {
                on_color(ui, |ui| self.now_head(ui, a, head, hover));
            } else {
                self.now_head(ui, a, head, hover);
            }
        }
    }
    /// The Canvas filling the top of the Now Playing panel behind its content.
    fn now_backdrop(&mut self, ui: &mut Ui, hero: Rect) {
        if !hero.intersects(&ui.clip) {
            return;
        }
        if !css::apple() && !css::spotify() {
            // A uniform tint for white type; the glass shows through below the artist names.
            let mask = ui.mask;
            ui.mask = ui.painter().add_mask(hero, 0., false, Feather { bottom: 24., ..Default::default() });
            self.movie.draw_with(ui, hero, 0., self.audio.is_playing(), 0., Feather::default());
            ui.painter().fill(hero, 0., Color::black(0.43));
            ui.mask = mask;
            return;
        }
        if !css::apple() {
            // Fade the Canvas and its darkening into the panel at the foot, as Spotify does.
            let feather = Feather { bottom: hero.height() * 0.18, ..Default::default() };
            self.movie.draw_with(ui, hero, 0., self.audio.is_playing(), 0., feather);
            let mask = ui.painter().add_mask(hero, 0., false, feather);
            let shade = hero.height() * 0.38;
            let low = rect(hero.left(), hero.bottom() - shade, hero.width(), shade);
            ui.painter().with_mask(mask, |p| {
                p.gradient(low, 0., Color::black(0.), Color::black(0.72), vec2(0., 1.));
            });
            return;
        }
        let feather = Feather { bottom: hero.height() * 0.11, ..Default::default() };
        let mask = ui.mask;
        ui.mask = ui.painter().add_mask(hero, 0., false, feather);
        self.movie.draw(ui, hero, 0., self.audio.is_playing());
        ui.painter().gradient(hero, 0., Color::black(0.), Color::black(0.72), vec2(0., 1.));
        ui.painter().gradient(rect(hero.left(), hero.top(), hero.width(), 96.), 0., Color::black(0.5), Color::black(0.), vec2(0., 1.));
        ui.mask = mask;
    }

    /// Where the music comes from. The pointer on the panel brings the buttons. In the Apple Music version
    /// those of this line wait until it is on the line.
    fn now_head(&mut self, ui: &mut Ui, a: Rect, head: Rect, h: f32) {
        let y = head.center().y;
        let h = if css::apple() { side_hover(ui, "side-head-hover", rect(a.left(), a.top(), a.width(), 2. * (y - a.top()))) } else { h };
        let place = |x: f32| Rect::from_center_size(vec2(x, y), Vec2::splat(28.));
        let label = if self.audio.context_label.is_empty() { tr("Now playing").to_string() } else { self.audio.context_label.clone() };
        let x = lerp(0., 25.2, h);
        let w = head.width() - x - lerp(0., 66., h);
        let link = Route::link(&self.audio.context_uri);
        let size = ui.ctx.measure(&label, TEXT, Weight::Bold).x.min(w);
        let line = sub(head, x, 0., w, HEAD);
        if link.is_some() {
            let (r, on) = hit(ui, "context", rect(line.left(), y - 11., size, 22.), &label);
            ui.painter().fill(rect(line.left(), y + 8.5, size, 1.), 0., text_color().fade(on));
            if let Some(route) = link.filter(|_| r.clicked()) {
                self.v.expanded = false;
                self.go(route)
            }
        }
        text(ui, line, &label, TEXT, Weight::Bold, WHITE);
        if h < 0.01 {
            return;
        }
        let before = ui.opacity;
        ui.opacity *= h;
        if icon(ui, "hide", place(a.left() + 21.), Icon::Sidebar, tr("Hide Now Playing view"), false) {
            self.v.pane = Pane::None
        }
        if let Some(t) = self.audio.now_playing.clone() {
            if icon(ui, "song", place(a.right() - 59.), Icon::Ellipsis, tr("Song options"), false) {
                self.popup(ui.ctx, if css::apple() { Menu::Short(Box::new(t), None) } else { Menu::track(t, None) })
            }
            if icon(ui, "expand", place(a.right() - 30.), Icon::ArrowsOut, tr("Expand player"), false) {
                self.expand_player()
            }
        }
        ui.opacity = before
    }
    fn now_playing_view(&mut self, ui: &mut Ui, panel: Rect, hover: f32) {
        let Some(song) = self.audio.now_playing.clone() else {
            state(ui, Icon::Music, tr("Nothing playing"), tr("Details appear when a song plays"), None);
            return;
        };
        let lead = song.artists.iter().find(|a| a.uri.starts_with("spotify:artist:")).map(|a| Route::item(&a.uri));
        if let Some(r) = &lead {
            self.ensure(r)
        }
        let catalog = song.uri.starts_with("spotify:track:");
        if catalog && self.v.side_credits.0 != song.uri {
            self.v.side_credits = (song.uri.clone(), None);
            self.jobs.credits(song.uri.clone())
        }
        let top = ui.available().top() - panel.top();
        let page = ui.make_id("scroll");
        let canvas = self.canvas_ready();
        let (clip, mask) = (ui.clip, ui.mask);
        let scroll = ScrollArea::new().id("scroll").content_width(panel.width() - 2. * PAD);
        let scroll = if css::apple() { scroll.fade(4., 12.) } else { scroll };
        scroll.show(ui, |ui| {
            ui.spacing = 0.;
            let w = ui.available_width();
            let a = if canvas {
                let height = now_hero_height(panel.width(), panel.height());
                let a = row(ui, (height - top - SONG - if css::apple() { 24. } else { 0. }).max(0.));
                // Use this frame's scroll position. Only the video extends behind the fixed header.
                let hero = rect(panel.left(), a.top() - top, panel.width(), height);
                let body = (ui.clip, ui.mask);
                (ui.clip, ui.mask) = (clip, mask);
                on_color(ui, |ui| self.now_backdrop(ui, hero));
                (ui.clip, ui.mask) = body;
                rect(panel.left(), a.top(), panel.width(), a.height())
            } else {
                let a = row(ui, w);
                self.now_art(ui, a);
                a
            };
            if css::apple() {
                let name = song.album.as_ref().map_or(&song.title, |al| &al.name);
                let r = hit(ui, "source-cover", a, name).0;
                self.v.right_targets.push((a.intersect(ui.clip), Menu::Short(Box::new(song.clone()), None)));
                if r.clicked() {
                    self.open_own(ui.ctx, &song)
                } else if r.secondary_clicked {
                    self.popup(ui.ctx, Menu::Short(Box::new(song.clone()), None))
                }
            } else if hit(ui, "show", a, tr("Expand player")).0.clicked() {
                self.expand_player()
            }
            if canvas {
                on_color(ui, |ui| self.now_song_block(ui, &song, catalog, hover, true));
                if css::apple() {
                    ui.space(14.);
                }
            } else {
                self.now_song_block(ui, &song, catalog, hover, false);
            }
            self.lyrics_card(ui, &song, page);
            if css::apple() {
                let a = row(ui, apple::PILLS);
                self.pills_apple(ui, a);
                ui.space(GAP)
            }
            let artist = lead.as_ref().and_then(|r| self.pages.get(r).cloned());
            if let Some(Page::Artist(p)) = artist.as_deref() {
                self.artist_card(ui, p);
                ui.space(GAP)
            }
            if !song.artists.is_empty() {
                self.credits_card(ui, &song);
                ui.space(GAP)
            }
            if css::apple() {
                return self.lists_apple(ui);
            }
            if let Some(next) = self.audio.upcoming.first().cloned() {
                self.next_card(ui, &next.track);
                ui.space(GAP)
            }
        })
    }
    /// The title, artists and buttons of the song that plays, at the top of the Now Playing view.
    fn now_song_block(&mut self, ui: &mut Ui, song: &Track, catalog: bool, hover: f32, on_picture: bool) {
        let w = ui.available_width();
        let a = row(ui, SONG);
        let title = if song.title.is_empty() { tr("Untitled") } else { item_title(&song.uri, &song.title) };
        let join = if self.can_join(song) { 32.6 } else { 0. };
        let line = sub(a, 0., 12., w - join - lerp(30., 70., if catalog { hover } else { 0. }), 32.);
        sliding_text(ui, "title", line, title, 21.6, on_picture);
        if css::apple() {
            // It leads to the album of the song, as the cover does. The line above the cover leads to
            // where the song plays from.
            let wide = ui.ctx.measure(title, 21.6, Weight::Bold).x.min(line.width());
            let b = sub(line, 0., 0., wide, 32.);
            let (r, h) = hit(ui, "source-title", b, title);
            self.v.right_targets.push((b.intersect(ui.clip), Menu::Short(Box::new(song.clone()), None)));
            ui.painter().fill(sub(line, 0., 29., wide, 1.), 0., text_color().fade(h));
            if r.clicked() {
                self.open_own(ui.ctx, song)
            } else if r.secondary_clicked {
                self.popup(ui.ctx, Menu::Short(Box::new(song.clone()), None))
            }
        }
        let mut by = sub(a, 0., 43., line.width(), 18.);
        if song.explicit && !css::spotify() && !css::apple() {
            by.min.x += explicit_badge(ui, sub(by, 0., 0., 17., by.height()));
        }
        if on_picture && !css::apple() {
            self.artist_line_in(ui, ui.make_id("by"), by, song, SMALL, Weight::Medium, Color::white(0.92));
        } else {
            self.artist_line(ui, ui.make_id("by"), by, song, SMALL);
        }
        let place = |x: f32| Rect::from_center_size(vec2(a.right() - x, a.top() + 38.6), Vec2::splat(30.));
        if catalog && hover > 0.01 {
            let before = ui.opacity;
            ui.opacity *= hover;
            if icon(ui, "share", place(43.6 + join), Icon::Share, tr("Share"), false) {
                menus::copy(ui.ctx, &song.uri)
            }
            ui.opacity = before
        }
        self.heart_spotify(ui, "like", place(11.), song, 1., on_picture && !css::apple());
        self.join_button(ui, "join", place(43.6), song);
    }
    /// The preview follows playback; the wheel still scrolls the panel. On the Apple sheet
    /// it can also expand in place.
    fn lyrics_card(&mut self, ui: &mut Ui, song: &Track, page: Id) {
        let key = Route::Lyrics(song.uri.clone());
        if !song.uri.starts_with("spotify:track:") {
            return;
        }
        self.ensure(&key);
        if !matches!(self.pages.get(&key).map(AsRef::as_ref), Some(Page::Lyrics(l)) if !l.lines.is_empty()) {
            return;
        }
        let preview = !css::apple();
        let open = !preview && self.v.lyrics_card_open;
        let t = if preview { 0. } else { ui.ctx.animate_bool(Id::new("lyrics-card"), open, motion::tune(Move::Panel, shell::SLIDE)).clamp(0., 1.) };
        let a = row(ui, (LYRICS_TALL * lerp(1., LYRICS_GROWS, t)).round());
        ui.space(GAP);
        if !a.intersects(&ui.clip) {
            return;
        }
        let ground = lyrics_ground(self.cover_color(Some((&song.art, song.color))));
        on_color(ui, |ui| {
            let label = if preview && i18n::current() == i18n::Language::English { "Lyrics preview" } else { tr("Lyrics") };
            ui.painter().fill(a, card_radius(), ground);
            let right = if preview { PAD } else { 84. };
            text(ui, sub(a, PAD, 13.6, a.width() - PAD - right, 22.), label, TEXT, Weight::Bold, Color::WHITE);
            let lines = Rect { min: a.min + vec2(PAD - 6., 42.), max: a.max - vec2(PAD - 6., PAD) };
            self.verse_card(ui, lines, song, self.audio.position_ms, open);
            ui.ctx.scroll_area_axes(page, a.intersect(ui.clip), ui.layer, false, true);
            if preview {
                if hit(ui, "lyrics-preview", a, label).0.clicked() {
                    if self.v.expanded {
                        self.v.pane = Pane::None;
                        self.show_mode(1)
                    } else {
                        self.flip(Pane::Lyrics)
                    }
                }
                return;
            }
            // Both open the big player with the lyrics, the first one on the whole screen. They are
            // there while the pointer is on the card.
            let near = ui.enabled && ui.pointer_in(a);
            let shown = ui.ctx.animate_bool(Id::new("lyrics-buttons"), near, Tuning::SNAP).clamp(0., 1.);
            let before = ui.opacity;
            ui.opacity *= shown;
            for (x, i, label, full) in [(61.3, Icon::Expand, tr("Full screen"), true), (25.3, Icon::ArrowsOut, tr("Expand player"), false)] {
                if shown < 0.01 {
                    break;
                }
                let at = Rect::from_center_size(vec2(a.right() - x, a.top() + 25.3), Vec2::splat(28.));
                if icon(ui, ("lyrics-open", full), at, i, label, false) {
                    self.flip(Pane::Lyrics);
                    if full {
                        self.full_screen();
                        // Escape leads back to this card, and not to the big player in the window.
                        self.v.fullscreen_once = true
                    }
                }
            }
            ui.opacity = before;
            let label = if open { tr("Show less") } else { tr("Show more") };
            let w = ui.ctx.measure(label, SMALL, Weight::Bold).x + 30.;
            let b = rect(a.right() - 12.3 - w, a.bottom() - 13.7 - 30., w, 30.);
            let (r, h) = hit(ui, "lyrics-more", b, label);
            let d = press(ui, &r);
            ui.painter().fill(b.expand(h * 0.6 - d), Corner::Capsule, Color::gray(lerp(0.93, 1., h)));
            center(ui, b, label, SMALL, Weight::Bold, Color::BLACK);
            if r.clicked() {
                self.v.lyrics_card_open ^= true
            }
        })
    }
    /// The title of a card and the link on its right. Returns whether that was pressed.
    fn card_head(&mut self, ui: &mut Ui, a: Rect, title: &str, link: Option<&str>) -> bool {
        ui.painter().fill(a, card_radius(), raised());
        let line = sub(a, PAD, 17.4, a.width() - 2. * PAD, 22.);
        let size = link.map_or(0., |l| ui.ctx.measure(l, SMALL, Weight::Bold).x + 1.);
        text(ui, sub(line, 0., 0., line.width() - size - 8., 22.), title, TEXT, Weight::Bold, WHITE);
        link.is_some_and(|l| link_text_ex(ui, ("more", title), sub(line, line.width() - size, 0., size, 22.), l, SMALL, Weight::Bold, MUTED).0)
    }
    fn artist_card(&mut self, ui: &mut Ui, p: &ArtistPage) {
        let w = ui.available_width();
        const PORTRAIT: f32 = 72.;
        let portrait_top = 2. * PAD + 20.;
        let photo = if css::apple() { (w * 0.665).round() } else { portrait_top + PORTRAIT + 4. };
        let bio = strip_html(&p.bio);
        let bio = (!bio.is_empty()).then(|| clamp(ui, &bio, SMALL, Weight::Regular, w - 2. * PAD, 3));
        let on = self.saved(&p.uri);
        let button = follow_width(ui, on);
        let listeners = tf("{count} monthly listeners", &[("count", &format_count(p.monthly_listeners))]);
        // In a narrow panel this takes more than one line.
        let listeners = clamp(ui, &listeners, TEXT, Weight::Regular, w - 2. * PAD - button - 10., 3);
        let more = (listeners.size.y - 20.).max(0.);
        let a = row(ui, photo + 81. + more + bio.as_ref().map_or(0., |l| l.size.y + 20.));
        ui.painter().fill(a, card_radius(), raised());
        let pic = sub(a, 0., 0., w, photo);
        if css::apple() {
            // Only its upper corners are round. The lower ones lie outside of the clip.
            let clip = ui.clip;
            ui.clip = clip.intersect(pic);
            let (whole, quality) = (sub(a, 0., 0., w, photo + CARD), self.extra.artwork);
            self.photo_of(ui, whole, CARD, &p.art, w.max(whole.height()), quality, |ui| {
                ui.painter().icon(pic.center(), photo * 0.44, Icon::User, muted_color())
            });
            ui.clip = clip;
            on_color(ui, |ui| {
                ui.painter().gradient(sub(a, 0., 0., w, 72.), CARD, Color::black(0.55), Color::black(0.), vec2(0., 1.));
                text(ui, sub(a, PAD, 12., w - 2. * PAD, 22.), tr("About the artist"), TEXT, Weight::Bold, WHITE)
            });
        } else {
            text(ui, sub(a, PAD, 13.6, w - 2. * PAD, 22.), tr("About the artist"), TEXT, Weight::Bold, WHITE);
            self.cover(ui, sub(a, PAD, portrait_top, PORTRAIT, PORTRAIT), &p.art, true, Icon::User);
        }
        let menu = Menu::artist(ArtistRef { name: p.name.clone(), uri: p.uri.clone() });
        let r = hit(ui, "about", pic, tr("About the artist")).0;
        if r.clicked() {
            self.open_artist_modal(&p.uri, ui.ctx.time)
        } else if r.secondary_clicked {
            self.popup(ui.ctx, menu.clone())
        }
        let b = sub(a, PAD, photo, w - 2. * PAD, 81.);
        if follow_button(ui, "follow", vec2(b.right(), b.top() + 55.7 + more * 0.5), true, on).1 {
            self.follow(ui.ctx, &p.uri, &p.name, !on)
        }
        let name = ui.ctx.measure(&p.name, TEXT, Weight::Bold).x.min(b.width() - 24.);
        let (open, asked) = link_text_ex(ui, "artist", sub(b, 0., 13.4, name + 1., 22.), &p.name, TEXT, Weight::Bold, WHITE);
        if open {
            self.v.expanded = false;
            self.open(ui.ctx, &p.uri)
        } else if asked {
            self.popup(ui.ctx, menu)
        }
        if p.verified {
            verified_badge(ui, vec2(b.left() + name + 12., b.top() + 24.4), 14.)
        }
        ui.painter().text(vec2(b.left(), (b.top() + 55.7 + more * 0.5 - listeners.size.y * 0.5).round()), &listeners, muted_color());
        if let Some(l) = bio {
            ui.painter().text(vec2(b.left(), b.top() + 82. + more), &l, muted_color())
        }
    }
    fn follow(&mut self, ctx: &mut Context, uri: &str, name: &str, on: bool) {
        let art = match self.pages.get(&Route::item(uri)).map(AsRef::as_ref) {
            Some(Page::Artist(p)) => p.art.clone(),
            _ => ImageSet::default(),
        };
        let item = LibraryItem { name: name.into(), uri: uri.into(), kind: LibraryKind::Artist, art, ..Default::default() };
        self.change(ctx, Change::Save(item, on))
    }
    fn credits_card(&mut self, ui: &mut Ui, song: &Track) {
        let known = self.v.side_credits.1.as_ref().filter(|_| self.v.side_credits.0 == song.uri);
        let mut people = known.map(credit_rows).unwrap_or_default();
        if people.is_empty() {
            // Until Spotify answers, and where it knows nothing more.
            let role = |n| if n == 0 { tr("Main artist") } else { tr("Featured artist") };
            let artists = song.artists.iter().take(3).enumerate();
            people = artists.map(|(n, a)| CreditPerson { name: a.name.clone(), role: role(n).into(), uri: Some(a.uri.clone()) }).collect()
        }
        let a = row(ui, 68. + 54. * people.len() as f32);
        let all = song.uri.starts_with("spotify:track:").then(|| tr("Show all"));
        if self.card_head(ui, a, tr("Credits"), all) {
            self.open_credits(ui.ctx, song.clone())
        }
        for (n, p) in people.iter().enumerate() {
            let b = sub(a, PAD, 61. + 54. * n as f32, a.width() - 2. * PAD, 44.);
            let uri = p.uri.as_deref().filter(|u| credits::performs(song, u));
            let mut w = b.width();
            if let Some(uri) = uri.filter(|u| song.artists.iter().any(|a| a.uri == *u)) {
                let on = self.saved(uri);
                let (size, pressed) = follow_button(ui, ("credit-follow", n), vec2(b.right(), b.top() + 21.), true, on);
                if pressed {
                    self.follow(ui.ctx, uri, &p.name, !on)
                }
                w -= size + 10.
            }
            let name = sub(b, 0., 0., w, 22.);
            match uri {
                Some(uri) => {
                    let (open, menu) = link_text_ex(ui, ("credit", n), name, &p.name, TEXT, Weight::Medium, WHITE);
                    if open {
                        self.v.expanded = false;
                        self.open(ui.ctx, uri)
                    } else if menu {
                        self.popup(ui.ctx, Menu::artist(ArtistRef { name: p.name.clone(), uri: uri.into() }))
                    }
                }
                None => text(ui, name, &p.name, TEXT, Weight::Medium, WHITE),
            }
            text(ui, sub(b, 0., 22., w, 18.), &p.role, SMALL, Weight::Regular, MUTED)
        }
    }
    fn next_card(&mut self, ui: &mut Ui, t: &Track) {
        let a = row(ui, 122.);
        if self.card_head(ui, a, tr("Next in queue"), Some(tr("Open queue"))) {
            self.v.queue_tab = 0;
            self.v.pane = Pane::Queue
        }
        let b = sub(a, ROW_PAD, 50.5, a.width() - 2. * ROW_PAD, ROW);
        let (r, h) = hit(ui, "next", b, item_title(&t.uri, &t.title));
        self.side_row(ui, b, &recent_item_from_track(t), t.explicit, h, false);
        self.v.right_targets.push((b, Menu::track(t.clone(), None)));
        if r.secondary_clicked || r.clicked() && on_menu(ui, b) {
            self.popup(ui.ctx, Menu::track(t.clone(), None))
        } else if r.clicked() {
            self.play_next_up(ui.ctx, 0)
        }
    }
}
/// The title of a group of rows. The first row begins 16 points under its middle.
pub fn side_title(ui: &mut Ui, s: &str, h: f32) -> Rect {
    let a = row(ui, h);
    let line = sub(a, ROW_PAD, h - 27., a.width() - 2. * ROW_PAD, 22.);
    text(ui, line, s, TEXT, Weight::Bold, WHITE);
    line
}
pub const ROW_HEIGHT: f32 = ROW;
/// Whether a press on the row `b` was on its menu button.
pub fn pressed_menu(ui: &Ui, b: Rect) -> bool {
    on_menu(ui, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contributor_is_listed_once_with_all_roles() {
        let p = |name: &str, role: &str, uri: Option<&str>| CreditPerson { name: name.into(), role: role.into(), uri: uri.map(Into::into) };
        let group = |people| CreditGroup { name: String::new(), people };
        let c = TrackCredits {
            groups: vec![
                group(vec![p("Lowx", "Main Artist", None), p("Ann", "", None)]),
                group(vec![p("Lowx", "Producer", Some("spotify:artist:a")), p("Lowx", "Producer", None), p("Ann", "Composer", None)]),
                group(vec![p("Bo", "Remixer", None), p("Cy", "Engineer", None)]),
            ],
            ..Default::default()
        };
        let rows = credit_rows(&c);
        let rows: Vec<_> = rows.iter().map(|p| (p.name.as_str(), p.role.as_str(), p.uri.as_deref())).collect();
        assert_eq!(rows, [("Lowx", "Main Artist • Producer", Some("spotify:artist:a")), ("Ann", "Composer", None), ("Bo", "Remixer", None)]);
    }
    #[test]
    fn a_long_title_waits_at_both_ends() {
        let over = 80.;
        assert_eq!((slide_at(0., over), slide_at(0.6, over)), (0., 0.));
        assert!((slide_at(1.6, over) - 40.).abs() < 0.01);
        assert_eq!((slide_at(2.6, over), slide_at(3.1, over)), (over, over));
        assert!((slide_at(4.2, over) - 40.).abs() < 0.01);
        assert!(slide_at(5.19, over) < 1.);
    }
}
