//! The Spotify version of the window: a bar with the search on top, panels on black below it, and
//! the player along the bottom. Pages, menus and dialogs are shared with the glass version and look
//! at [`css::spotify`] where they differ.
use super::*;
use menus::Menu;
use pages::Head;
use rust_glass::{geometry::lerp, paint::Feather};
use shell::{PAGE_MIN, RAIL, SLIDE};

const TOP: f32 = 64.;
const BAR: f32 = 80.;
/// From the edge of the page panel to what is on it.
pub const SIDE: f32 = 24.;
pub const PANEL: Color = Color::hex(0x121212);
pub const RAISED: Color = Color::hex(0x1f1f1f);
const HOVERED: Color = Color::hex(0x2a2a2a);
const BLACK: Color = Color::hex(0);

/// Size of the cover in a page head that is `w` wide.
pub fn head_cover(w: f32) -> f32 {
    // Content in the Spotify skin matches its desktop sizes at the physical pixels
    // of the layout (the window supplies the larger interface points).
    if w < 600. { 115. } else if w < 860. { 162. } else { 208. }
}
fn slab(id: &str, a: Rect) -> Panel {
    let plain = Material { tint: Some(PANEL), shadow: 0., ..Material::REGULAR };
    Panel::new(id, a).padding(0.).corner(8.).material(plain)
}

impl Desk {
    pub fn spotify_layout(&mut self, ctx: &mut Context) {
        let (t, s) = (self.look, ctx.screen);
        let gap = t.gap;
        self.v.library_typing = false;
        let strip = if self.v.fullscreen { 0. } else { chrome::top_inset(34.) };
        let song = self.audio.now_playing.clone();
        let mix_editor = self.mixer.editor.is_some();
        let (mix_t, mix_full) = if mix_editor { self.mix_panel_motion(ctx) } else { (0., 0.) };
        // Lyrics take the place of the page, everything else opens next to it.
        let pane_mode = !mix_editor && !matches!(self.v.pane, Pane::None | Pane::Lyrics);
        let lyrics_mode = !mix_editor && self.v.pane == Pane::Lyrics;
        if pane_mode {
            self.v.last_pane = self.v.pane;
        }
        // The song that plays leaves a strip at the edge of the window when it is closed.
        let strip_mode = song.is_some() && !pane_mode && !mix_editor;
        let peek = ctx.animate_bool(Id::new("side-peek"), strip_mode && self.v.side_peek, Tuning::SMOOTH).max(0.);
        let closed = if strip_mode { lerp(sidebar::STRIP, sidebar::PEEK, peek) } else { 0. };
        let most = s.width() - 3. * gap - PAGE_MIN - if song.is_some() { sidebar::STRIP } else { 0. };
        let (edge, room) = self.fit_library(ctx, most, pane_mode || mix_editor);
        let slide = |ctx: &mut Context, name: &str, on: bool| ctx.animate_bool(Id::new(name), on, SLIDE).clamp(0., 1.);
        let fold = slide(ctx, "library-fold", self.v.rail);
        let expand = slide(ctx, "expand", self.v.expanded);

        let (top, bottom) = (strip + TOP, s.bottom() - BAR);
        let h = bottom - top;
        let shelf = rect(gap, top, lerp(self.library_width(room), RAIL, fold), h);
        // Without room for a page next to it the side panel lies on top of the page.
        let side_w = self.side_width();
        let covers = s.width() - RAIL - side_w - 4. * gap < PAGE_MIN;
        let side = Rect { min: vec2(s.right() - gap - side_w, lerp(top, strip + gap, expand)), max: vec2(s.right() - gap, lerp(bottom, s.bottom() - gap, expand)) };
        let max_mix = (s.width() - shelf.right() - 3. * gap - 310.).clamp(296., 560.);
        let panel_w = self.mixer.panel_width.unwrap_or(s.width() * 0.23).clamp(296., max_mix);
        let base_mix = Rect {
            min: vec2(s.right() - gap - panel_w * mix_t, top),
            max: vec2(s.right() - gap, bottom),
        };
        let full_mix = Rect { min: vec2(gap, top), max: vec2(s.right() - gap, bottom) };
        let mix_rect = Rect {
            min: vec2(lerp(base_mix.min.x, full_mix.min.x, mix_full), lerp(base_mix.min.y, full_mix.min.y, mix_full)),
            max: vec2(lerp(base_mix.max.x, full_mix.max.x, mix_full), lerp(base_mix.max.y, full_mix.max.y, mix_full)),
        };
        let full_page = mix_editor && mix_full >= 0.999;
        let overlay = mix_editor && base_mix.left() - shelf.right() - 2. * gap < 310.;
        let right = if full_page || overlay {
            s.right()
        } else if mix_editor {
            base_mix.left()
        } else if pane_mode && !covers {
            side.left()
        } else {
            s.right() - closed
        };
        let main = Rect { min: vec2(shelf.right() + gap, top), max: vec2(right - gap, bottom) };
        self.v.floating = [Rect { min: vec2(0., bottom), max: s.max }, if covers && pane_mode && !mix_editor { side } else { Rect::default() }];

        if expand < 0.999 {
            self.top_bar(ctx, rect(0., strip, s.width(), TOP), 1. - expand);
            if !full_page {
                slab("library", shelf).presence(1. - expand).show(ctx, |ui| {
                    ui.clip = ui.clip.intersect(shelf);
                    if fold > 0.5 { self.spotify_rail(ui) } else { self.spotify_shelf(ui) }
                });
                self.library_edge(ctx, shelf, edge, room);
            } else {
                self.dj_button(rect(-99., -99., 32., 32.));
            }
        } else {
            self.dj_button(rect(-99., -99., 32., 32.));
        }
        if !full_page {
            let search_body = matches!(&self.route, Route::Search(q) if !q.is_empty());
            let body = if css::spotify() && !search_body {
                main
            } else {
                main.shrink2(vec2(if css::spotify() { SIDE + 24. } else { SIDE }, 0.))
            };
            match song.as_ref().filter(|_| lyrics_mode) {
                Some(song) => self.lyrics_page(ctx, main, song, 1. - expand),
                None => self.content(ctx, body, (1. - expand * 2.).max(0.), (SIDE, 32.), (0., 0.), 1., 0.),
            }
            // After the page, whose scroll position it follows. It lies in the background all the same.
            self.page_panel(ctx, main, 1. - expand);
            self.profile_sticky(ctx, main, 1. - expand);
            self.v.page_targets = self.v.right_targets.len();
        } else {
            self.v.page_targets = 0;
        }
        if mix_editor && mix_t > 0.001 && expand < 0.999 {
            if mix_full < 0.001 && mix_t >= 0.999 {
                let handle = rect(mix_rect.left() - gap, top, gap, h);
                let layer = ctx.layer(Id::new("mix-width"), Order::Bar);
                let r = ctx.interact(Id::new("mix-resize"), handle, s, layer, Sense::Drag);
                if r.hovered || r.held {
                    ctx.cursor = rust_glass::context::Cursor::ResizeHorizontal;
                    ctx.painter(layer, s).fill(handle.shrink2(vec2((gap - 3.) / 2., 8.)), 2., Color::white(0.38));
                }
                if r.held && !r.pressed {
                    self.mixer.panel_width = Some((panel_w - r.delta.x).clamp(296., max_mix));
                }
            }
            slab("mix-panel", mix_rect).presence(mix_t).padding(0.).show(ctx, |ui| {
                ui.clip = ui.clip.intersect(mix_rect);
                self.spotify_mix_editor(ui);
            });
        }
        if expand < 0.999 {
            let bar = self.v.floating[0];
            region(ctx, "player", bar, |ui| {
                ui.opacity = 1. - expand;
                self.spotify_bar(ui, bar)
            });
        }
        if expand > 0.001 {
            let color = self.cover_color(song.as_ref().map(|t| (&t.art, t.color)));
            ctx.background().gradient(s, 0., color.lerp(BLACK, 0.35).fade(expand), color.lerp(BLACK, 0.82).fade(expand), vec2(0., 1.));
            let right = if pane_mode { side.left() } else { s.right() };
            self.stage(ctx, Rect { min: vec2(SIDE, strip + 16.), max: vec2(right - SIDE, s.bottom() - 16.) }, expand)
        }
        if pane_mode {
            slab("inspector", side).show(ctx, |ui| self.side_panel(ui));
            if !covers && expand < 0.001 {
                self.side_edge(ctx, side)
            }
        } else {
            self.v.pane_seen = None;
            if strip_mode && expand < 0.5 {
                // It goes on beyond the window, so only its left corners are round.
                let a = Rect { min: vec2(s.right() - closed, top), max: vec2(s.right(), bottom) };
                slab("inspector", Rect { max: a.max + vec2(24., 0.), ..a }).presence(1. - expand).show(ctx, |ui| self.side_strip(ui, a, peek));
            } else {
                self.v.side_peek = false
            }
        }
        self.recent_searches(ctx);
        self.library_menu(ctx);
        self.more_menu(ctx, f32::MAX)
    }
    /// The color Spotify picked for a cover, or its average, dark enough for white text.
    pub fn cover_color(&self, art: Option<(&ImageSet, Option<u32>)>) -> Color {
        let hex = art.and_then(|(art, color)| color.or_else(|| self.art.color(art))).unwrap_or(0x535353);
        let (hue, sat, value) = Color::hex(hex).to_hsv();
        Color::from_hsv(hue, sat, value.clamp(0.25, 0.62))
    }
    /// Compact sticky title bar that fades in over the page as a profile scrolls.
    fn profile_sticky(&mut self, ctx: &mut Context, main: Rect, shown: f32) {
        if shown < 0.5 {
            return;
        }
        let name = match self.pages.get(&self.route).map(AsRef::as_ref) {
            Some(Page::User(p)) if !p.display_name.is_empty() => p.display_name.clone(),
            Some(Page::User(p)) if !p.username.is_empty() => p.username.clone(),
            Some(Page::User(_)) => tr("Listener").to_string(),
            _ => return,
        };
        let header = SIDE + 6. + head_cover(main.width() - 2. * SIDE) + 22.;
        let start = header - 10.;
        let end = header + 70.;
        let scroll = self.v.page_scroll;
        let title_t = ((scroll - start) / (end - start)).clamp(0., 1.);
        // The darkening comes in from the first scroll and is already solid by the
        // halfway point to where the name starts to appear.
        let shade_t = (scroll / (start * 0.5).max(1.)).clamp(0., 1.);
        if title_t <= 0.001 && shade_t <= 0.001 {
            return;
        }
        if title_t < 1. || shade_t < 1. {
            ctx.request_repaint();
        }
        let ease = |x: f32| x * x * (3. - 2. * x);
        let shade = ease(shade_t);
        let title_t = ease(title_t);
        let height = 58.;
        let bar = Rect { min: vec2(main.left(), main.top()), max: vec2(main.right(), main.top() + height) };
        let layer = ctx.layer(Id::new("profile-sticky"), Order::Bar);
        {
            // Square corners over the rounded page top, so no gaps show around it.
            ctx.painter(layer, ctx.screen)
                .fill(bar, 0., Color::hex(0x202020).fade(shown * shade));
        }
        if title_t <= 0.001 {
            return;
        }
        let mut ui = Ui::new(ctx, layer, Id::new("profile-sticky-ui"), bar);
        ui.clip = bar;
        ui.opacity = shown * title_t;
        ui.spacing = 0.;
        let title = Rect {
            min: vec2(main.left() + SIDE + 24., main.top()),
            max: vec2(main.right() - SIDE - 24., main.top() + height),
        };
        text(&mut ui, title, &name, 21.5, Weight::Bold, WHITE);
    }
    /// The panel under the page, tinted by the page down to where its songs begin.
    fn page_panel(&mut self, ctx: &mut Context, a: Rect, shown: f32) {
        let page = self.pages.get(&self.route).cloned();
        let art = match page.as_deref() {
            Some(Page::List(p)) => Some(&p.art),
            Some(Page::Album(p)) => Some(&p.art),
            Some(Page::Artist(p)) => Some(&p.art),
            Some(Page::Track(t)) => Some(&t.art),
            Some(Page::Show(p, _)) => Some(&p.show.art),
            Some(Page::Episode(e)) => Some(&e.art),
            Some(Page::User(p)) => Some(&p.image),
            _ => None,
        };
        let home = matches!(self.route, Route::Home(_));
        let (tint, head) = match (art, page.as_deref()) {
            (Some(_), Some(p)) if p.playback().is_some_and(|p| p.1 == LIKED) => (Color::hex(0x5038a0), SIDE * 2. + head_cover(a.width() - 2. * SIDE)),
            (Some(art), Some(p)) => (self.cover_color(Some((art, p.color()))), SIDE * 2. + head_cover(a.width() - 2. * SIDE)),
            _ if home => (self.cover_color(self.audio.now_playing.as_ref().map(|t| (&t.art, t.color))).lerp(PANEL, 0.45), 0.),
            _ => (PANEL, 0.),
        };
        let mut channel = |n: u8, v: f32| ctx.animate(Id::new(("page-tint", n)), v, Tuning::SMOOTH);
        let tint = Color::rgb(channel(0, tint.r), channel(1, tint.g), channel(2, tint.b));
        let scrolled = self.v.page_scroll;
        // In the background, which is below the page whichever of the two was drawn first.
        let mut p = ctx.background();
        p.fill(a, 8., PANEL.fade(shown));
        let inside = p.add_mask(a, 8., false, Feather::default());
        p.with_mask(inside, |p| {
            let mut shade = |y: f32, h: f32, from: Color, to: Color| {
                let b = sub(a, 0., y - scrolled, a.width(), h);
                if b.intersects(&a) {
                    p.gradient(b, 0., from.fade(shown), to.fade(shown), vec2(0., 1.))
                }
            };
            let half = tint.lerp(BLACK, 0.5);
            if matches!(page.as_deref(), Some(Page::User(_))) && head > 0. {
                // Spotify's profile header is a grey gradient that ends in a sharp edge,
                // with the dark page colour fading in below it.
                let header = SIDE + 6. + head_cover(a.width() - 2. * SIDE) + 22.;
                shade(0., header, Color::hex(0x565656), Color::hex(0x2b2b2b));
                shade(header, 230., Color::hex(0x202020), PANEL);
            } else if head > 0. {
                shade(0., head + 1., tint, half);
                shade(head, 233., half, PANEL)
            } else {
                shade(0., 332., tint, PANEL)
            }
        })
    }
    fn top_bar(&mut self, ctx: &mut Context, a: Rect, shown: f32) {
        region(ctx, "top-bar", a, |ui| {
            ui.opacity = shown;
            let w = a.width();
            self.history_buttons(ui, sub(a, 12., 16., 72., 32.));
            let field = (w * 0.36).clamp(220., 474.);
            let x = ((w - field - 56.) * 0.5).max(96.);
            let b = sub(a, x, 8., 48., 48.);
            let (r, h) = hit(ui, "Home", b, tr("Home"));
            let on = matches!(self.route, Route::Home(_));
            ui.painter().fill(b.expand(h), Corner::Capsule, RAISED.lerp(HOVERED, h));
            ui.painter().icon(b.center(), 24., Icon::Home, if on { text_color() } else { muted_color().lerp(text_color(), h) });
            if r.clicked() {
                self.visit(Route::home())
            }
            ui.in_rect("find", sub(a, x + 56., 8., field, 48.), |ui| {
                let usual = std::mem::replace(&mut ui.ctx.theme.control_height, 48.);
                self.search_box(ui, field, tr("What do you want to play?"));
                ui.ctx.theme.control_height = usual
            });
            let mut x = w - 44.;
            self.me(ui, sub(a, x, 16., 32., 32.));
            for (i, label, route) in [(Icon::Folder, "Local files", Route::Files), (Icon::Download, "Downloads", Route::Downloads), (Icon::Clock, "Recents", Route::Recents(0))] {
                x -= 40.;
                if icon(ui, label, sub(a, x, 14., 36., 36.), i, tr(label), self.route == route) {
                    self.visit(route)
                }
            }
            self.dj_button(sub(a, x - 42., 14., 36., 36.))
        })
    }
    fn spotify_shelf(&mut self, ui: &mut Ui) {
        let a = ui.available();
        let w = a.width() - 32.;
        let shift = self.spotify_download_header(ui, a);
        let b = sub(a, 16., 12. + shift, w, 40.);
        let title = tr("Your Library");
        let name = ui.ctx.measure(title, 16., Weight::Bold).x + 36.;
        let (create, create_w) = (tr("Create"), ui.ctx.measure(tr("Create"), 14., Weight::Semibold).x + 48.);
        let words = w >= name + create_w + 8.;
        let size = if words { create_w } else { 32. };
        let (r, h) = hit(ui, "fold", sub(b, 0., 0., name.min(w - size - 8.), 40.), tr("Show covers only"));
        let c = muted_color().lerp(text_color(), h);
        ui.painter().icon(vec2(b.left() + 12., b.center().y), 24., Icon::Library, c);
        text(ui, sub(b, 32., 0., w - size - 40., 40.), title, 16., Weight::Bold, WHITE);
        if r.clicked() {
            self.fold_library(true)
        }
        let c = sub(b, w - size, 4., size, 32.);
        let pressed = if words { pill(ui, "create", c, create, Some(Icon::Plus), false) } else { icon(ui, "create", c, Icon::Plus, tr("Create playlist or folder"), false) };
        if pressed {
            self.popup(ui.ctx, Menu::Create)
        }
        let y = 72. + shift + self.kinds(ui, sub(a, 16., 64. + shift, w, 28.));
        let c = sub(a, 16., y, w, 36.);
        if self.v.library_search {
            self.library_field(ui, sub(c, 0., 0., w - 76., 36.));
            if icon(ui, "close-search", sub(c, w - 68., 2., 32., 32.), Icon::Close, tr("Close"), false) {
                self.search_library(ui.ctx, false)
            }
        } else {
            if icon(ui, "search", sub(c, -4., 2., 32., 32.), Icon::Search, tr("Search in Library"), false) {
                self.search_library(ui.ctx, true)
            }
            let sort = LibrarySort::ALL[self.extra.library_sort as usize].1;
            right(ui, sub(c, 40., 0., w - 76., 36.), tr(sort), 14., Weight::Regular, MUTED)
        }
        self.sort_button(ui, sub(c, w - 32., 2., 32., 32.), tr("Sort and view"));
        self.items(ui, Rect { min: vec2(a.left(), a.top() + y + 40.), max: a.max }, false)
    }
    fn spotify_rail(&mut self, ui: &mut Ui) {
        let a = ui.available();
        let b = sub(a, a.width() * 0.5 - 20., 12., 40., 40.);
        if icon(ui, "unfold", b, Icon::Library, tr("Open library"), false) {
            self.fold_library(false)
        }
        let shift = self.spotify_rail_download(ui, a);
        self.items(ui, Rect { min: vec2(a.left(), a.top() + 60. + shift), max: a.max }, true)
    }
    fn lyrics_page(&mut self, ctx: &mut Context, a: Rect, song: &Track, shown: f32) {
        let color = self.cover_color(Some((&song.art, song.color)));
        region(ctx, "lyrics-page", a, |ui| {
            ui.opacity = shown;
            ui.painter().fill(a, 8., color);
            let pad = if a.width() < 700. { 24. } else { 64. };
            self.verse(ui, a.shrink2(vec2(pad, 16.)), song, self.audio.position_ms, true);
            if icon(ui, "close-lyrics", sub(a, a.width() - 48., 12., 36., 36.), Icon::Close, tr("Close panel"), false) {
                self.v.pane = Pane::None
            }
        })
    }
    fn spotify_bar(&mut self, ui: &mut Ui, a: Rect) {
        let w = a.width();
        let speaking = self.audio.now_playing.as_ref().is_some_and(|t| t.narration.is_some());
        if speaking {
            self.v.seek = None;
        }
        let side = w * 0.3;
        let art = sub(a, 12., 12., 56., 56.);
        self.now_cover(ui, art);
        let r = hit(ui, "expand", art, tr("Expand player")).0;
        if r.clicked() {
            if self.editing_mix() {
                self.request_mix_action(mixer::MixAction::ExpandPlayer, ui.ctx);
            } else {
                self.expand_player()
            }
        } else if r.secondary_clicked {
            self.song_menu(ui.ctx)
        }
        let song = self.audio.now_playing.clone();
        let tempo = song.as_ref().filter(|t| t.narration.is_none() && t.uri.starts_with("spotify:track:")).and_then(|t| {
            if let Some(tempo) = self.tempo(&t.uri).cloned() {
                return Some(tempo);
            }
            let audio = self.audio.clone();
            let ahead = audio.upcoming.iter().map(|i| i.track.uri.as_str());
            self.want_tempos(&t.uri, audio.upcoming.len(), ahead.chain([t.uri.as_str()]));
            None
        });
        self.track_line_tempo(ui, sub(a, 80., 20., side - 88., 48.), 14., tempo.as_ref());
        let mid = (w * 0.4).min(722.);
        self.transport(ui, vec2(a.center().x, a.top() + 27.), 0.78);
        if !speaking {
            self.progress(ui, sub(a, (w - mid) * 0.5, 45., mid, 32.));
        }
        // The volume slider takes 134 more pixels from the right-hand tools, so
        // only draw it when the timeline still clears them by a small gap.
        let loud = w - 348. - (w + mid) * 0.5 >= 8.;
        let mut x = w - 44.;
        self.more_button(ui, sub(a, x, 23., 34., 34.), loud);
        x -= 34.;
        if icon(ui, "full-screen", sub(a, x, 23., 34., 34.), Icon::ArrowsOut, tr("Full screen"), false) {
            if self.editing_mix() {
                self.request_mix_action(mixer::MixAction::FullScreen, ui.ctx);
            } else {
                self.full_screen()
            }
        }
        if loud {
            x -= 134.;
            self.volume(ui, sub(a, x, 23., 128., 34.))
        }
        for (i, label, pane) in [(Icon::Connect, "Devices", Pane::Connect), (Icon::MusicQueue, "Queue", Pane::Queue), (Icon::Lyrics, "Lyrics", Pane::Lyrics)] {
            x -= 34.;
            if icon(ui, label, sub(a, x, 23., 34., 34.), i, tr(label), self.v.pane == pane) {
                if self.editing_mix() {
                    self.request_mix_action(mixer::MixAction::Panel(pane), ui.ctx);
                } else {
                    self.flip(pane)
                }
            }
        }
    }
    // ----- page heads -----

    /// Cover, kind and name of a page, the name as large as it fits. Returns the `below` points
    /// under the name.
    pub fn poster(&mut self, ui: &mut Ui, (art, round, fallback): (&ImageSet, bool, Icon), kind: &str, title: &str, verified: bool, below: f32) -> Rect {
        let z = head_cover(ui.available_width());
        let a = row(ui, z);
        self.hero_cover(ui, sub(a, 0., 0., z, z), art, round, fallback);
        let b = Rect { min: vec2(a.left() + z + 24., a.top()), max: a.max };
        let w = b.width();
        let sizes = if z > 180. { [86., 65., 43.] } else if z > 130. { [58., 43., 29.] } else { [36., 29., 22.] };
        let one = sizes.into_iter().find(|s| ui.ctx.measure(title, *s, Weight::Black).x <= w);
        let l = clamp(ui, title, one.unwrap_or(sizes[2]), Weight::Black, w, if one.is_some() { 1 } else { 2 });
        let y = a.bottom() - below - l.size.y;
        ui.painter().text(vec2(b.left(), y.round()), &l, text_color());
        let mut x = 0.;
        if verified {
            verified_badge(ui, vec2(b.left() + 11., y - 12.), 22.);
            x = 30.
        }
        text(ui, rect(b.left() + x, y - 13., w - x, 22.), kind, 12.5, Weight::Medium, WHITE);
        rect(b.left(), a.bottom() - below, w, below)
    }
    pub fn spotify_head(&mut self, ui: &mut Ui, h: &Head, order: Option<&[usize]>) {
        let uri = h.rows.uri;
        let kind = match uri.split(':').nth(1) {
            Some("album") => tr("Album"),
            Some("artist") => tr("Artist"),
            Some("show") => tr("Podcast"),
            Some("track") => tr("Song"),
            _ => tr("Playlist"),
        };
        let w = ui.available_width() - head_cover(ui.available_width()) - 24.;
        let about = (!h.text.is_empty() && kind == tr("Playlist")).then(|| clamp(ui, &h.text, 12.5, Weight::Regular, w, 2));
        let tall = about.as_ref().map_or(0., |l| l.size.y + 6.);
        let icon = if h.liked { Icon::Heart } else { Icon::Music };
        let b = self.poster(ui, (h.art, h.round, icon), kind, h.title, h.verified, 32. + tall);
        if let Some(l) = about {
            ui.painter().text(b.min + vec2(0., 4.), &l, muted_color())
        }
        let line = sub(b, 0., b.height() - 26., w, 24.);
        let mut x = 0.;
        let mixed = h.rows.own.filter(|_| self.mixes(uri));
        if mixed.is_some() && w > 210. {
            if let Some(Page::Profile(user)) = self.pages.get(&Route::Profile).cloned().as_deref() {
                let name = if user.display_name.is_empty() { tr("You") } else { &user.display_name };
                self.cover(ui, sub(line, 0., 0., 24., 24.), &user.avatar, true, Icon::User);
                let by = tr("Mixed by");
                let intro = ui.ctx.measure(by, 12.5, Weight::Regular).x + 5.;
                text(ui, sub(line, 28., 0., intro, 24.), by, 12.5, Weight::Regular, MUTED);
                let left = 28. + intro;
                let width = ui.ctx.measure(name, 12.5, Weight::Bold).x.min((w - left) * 0.6);
                if link_text_ex(ui, "mixer", sub(line, left, 0., width + 1., 24.), name, 12.5, Weight::Bold, WHITE).0 {
                    self.go(Route::User(format!("spotify:user:{}", user.username)));
                }
                x = left + width;
            }
        } else if !h.artists.is_empty() {
            let names: Vec<_> = h.artists.iter().map(|a| a.name.as_str()).collect();
            x = ui.ctx.measure(&names.join(", "), 12.5, Weight::Bold).x.min(w * 0.6);
            let t = Track { artists: h.artists.to_vec(), ..Default::default() };
            self.artist_line_in(ui, ui.make_id("by"), sub(line, 0., 0., x + 2., 24.), &t, 12.5, Weight::Bold, WHITE);
        } else if !h.owner.is_empty() {
            x = ui.ctx.measure(h.owner, 12.5, Weight::Bold).x.min(w * 0.6);
            if link_text_ex(ui, "owner", sub(line, 0., 0., x + 1., 24.), h.owner, 12.5, Weight::Bold, WHITE).0 {
                self.go(Route::User(format!("spotify:user:{}", h.owner_id)))
            }
        }
        let more = if x > 0. && !h.facts.is_empty() { " • " } else { "" };
        let facts = if let Some(list) = mixed {
            let secs = list.total_ms.saturating_add(500) / 1000;
            if (1..3600).contains(&secs) {
                let duration = tf("{m} min {s} sec", &[("m", &(secs / 60).to_string()), ("s", &(secs % 60).to_string())]);
                format!("{}, {duration}", h.facts[0])
            } else {
                h.facts.join(", ")
            }
        } else {
            h.facts.join(" • ")
        };
        text(ui, sub(line, x, 0., w - x, 24.), &format!("{more}{facts}"), 12.5, Weight::Regular, WHITE);
        ui.space(SIDE * 2.);
        let a = row(ui, 56.);
        self.v.head_actions = a;
        self.actions(ui, a, h, order);
        ui.space(12.)
    }
}
