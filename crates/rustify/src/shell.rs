use super::*;
use menus::Menu;
impl Desk {
    fn keys(&mut self, ctx: &mut Context) {
        if !ctx.input.keys.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(30));
        }
        if ctx.input.take_key(Key::F11) {
            self.v.fullscreen ^= true;
            if self.v.fullscreen {
                if self.v.pane == Pane::Lyrics {
                    self.show_mode(1, ctx.time)
                }
                self.v.pane = Pane::None;
                self.v.expanded = true;
                self.v.stage.reset = true;
                self.v.stage.jump = false;
            }
        }
        if ctx.input.take_back() {
            self.history_back();
            return;
        }
        if ctx.input.take_forward() {
            self.history_forward();
            return;
        }
        if ctx.input.take_key(Key::Escape) {
            if self.updater.visible() {
                let now = ctx.time;
                self.updater.dismiss(now);
                ctx.set_focus(None)
            } else if self.v.artist_modal.is_some() {
                if self
                    .v
                    .artist_modal
                    .as_ref()
                    .is_some_and(|m| m.closing_at.is_none())
                {
                    let now = ctx.time;
                    self.close_artist_modal(now);
                }
                ctx.set_focus(None)
            } else if self.dj.open {
                self.dj_escape(ctx);
            } else if self.v.search_history_open {
                self.v.search_history_open = false;
                self.v.editing = false;
                ctx.set_focus(None)
            } else if self.v.editing {
                ctx.set_focus(None);
                self.v.editing = false
            } else if self.v.fullscreen {
                self.v.fullscreen = false
            } else if self.v.pane != Pane::None {
                self.v.pane = Pane::None
            } else {
                self.v.expanded = false
            }
            return;
        }
        if self.updater.visible() || self.dj.editing {
            return;
        }
        if self.v.artist_modal.is_some() {
            return;
        }
        let command = |ctx: &mut Context, k: Key| {
            let keys = &mut ctx.input.keys;
            let count = keys.len();
            keys.retain(|(key, m)| !(*key == k && m.command));
            keys.len() != count
        };
        if command(ctx, Key::Char('f')) || command(ctx, Key::Char('k')) {
            self.v.focus_search = true;
            self.v.expanded = false;
            if !matches!(self.route, Route::Search(_)) {
                self.go(Route::Search(String::new()))
            }
        }
        if self.v.editing {
            return;
        }
        if ctx.input.take_key(Key::Space) {
            self.toggle()
        }
        if ctx.input.take_key(Key::Char('l')) {
            if self.v.expanded {
                self.show_mode(if self.v.stage.mode == 1 { 0 } else { 1 }, ctx.time)
            } else {
                self.v.pane = if self.v.pane == Pane::Lyrics {
                    Pane::None
                } else {
                    Pane::Lyrics
                }
            }
        }
        if ctx.input.take_key(Key::Char('q')) {
            self.v.pane = if self.v.pane == Pane::Queue {
                Pane::None
            } else {
                Pane::Queue
            }
        }
        if command(ctx, Key::Left) {
            self.skip(-1)
        }
        if command(ctx, Key::Right) {
            self.skip(1)
        }
        if command(ctx, Key::Up) {
            self.set_volume_active((self.audio.volume + 0.05).min(1.))
        }
        if command(ctx, Key::Down) {
            self.set_volume_active((self.audio.volume - 0.05).max(0.))
        }
        if ctx.input.take_key(Key::Char('m')) {
            self.mute()
        }
    }
    pub fn shell(&mut self, ctx: &mut Context, g: ImageId) {
        self.v.right_targets.clear();
        let show_news = self.news.as_ref().is_some_and(|news| {
            news.visible()
                || (matches!(self.route, Route::Home(_))
                    && self.pages.contains_key(&self.route)
                    && self.v.loading_done.is_none()
                    && !self.v.expanded
                    && !self.v.editing
                    && !self.dj.open
                    && self.v.menu.is_none()
                    && !self.updater.visible()
                    && !ctx.any_active())
        });
        if show_news {
            ctx.set_focus(None);
        } else if self.v.menu.is_none() {
            self.keys(ctx);
        }
        self.v.editing = false;
        let a = ctx.screen;
        let w = a.width();
        let h = a.height();
        let p = self.pages.get(&self.route).cloned();
        let color = self
            .audio
            .now_playing
            .as_ref()
            .and_then(|t| t.color.or_else(|| self.art.color(&t.art)));
        let hint = p.as_deref().and_then(Page::color);
        let wall = self
            .audio
            .now_playing
            .as_ref()
            .map(|t| &t.art)
            .filter(|a| !a.sources.is_empty())
            .or_else(|| match p.as_deref() {
                Some(Page::Home(h)) => h
                    .sections
                    .iter()
                    .flat_map(|s| &s.cards)
                    .find(|c| !c.art.sources.is_empty())
                    .map(|c| &c.art),
                Some(Page::Artist(a)) => Some(&a.art),
                Some(Page::Album(a)) => Some(&a.art),
                Some(Page::List(a)) => Some(&a.art),
                Some(Page::User(p)) if !p.image.sources.is_empty() => Some(&p.image),
                _ => None,
            });
        self.art.wallpaper(
            ctx,
            wall.filter(|_| !self.extra.plain),
            g,
            hint.or(color).unwrap_or(0x9a60ac),
        );
        let top = if self.v.fullscreen { 12. } else { 42. };
        let compact_target = w < 1010. || self.extra.compact;
        let fold = ctx
            .animate_bool(Id::new("side-fold"), compact_target, Tuning::new(0.22, 1.0))
            .clamp(0., 1.);
        let wide_sw = (w * 0.184).clamp(216., 284.);
        let sw = wide_sw + (68. - wide_sw) * fold;
        let narrow = fold > 0.5;
        let bw = (w - 32.).min(1610.);
        let bar = rect((w - bw) * 0.5, h - 108., bw, 94.);
        let pane = ctx
            .animate_bool(Id::new("drawer"), self.v.pane != Pane::None, Tuning::SMOOTH)
            .clamp(0., 1.);
        let pw = (w * 0.28).clamp(314., 460.);
        let side = rect(16., top, sw, bar.top() - top - 14.);
        let left = side.right() + 24.;
        let main = rect(left, top + 59., w - left - 26., bar.top() - top - 68.);
        let body = rect(left, main.top(), main.width(), main.height());
        let transition = self.v.transition;
        let reveal = matches!(transition, Transition::Reveal);
        if reveal && self.v.entered < 0. {
            self.v.entered = ctx.time;
        }
        let t = if ctx.theme.reduce_motion || !reveal {
            0.
        } else {
            (1. - ((ctx.time - self.v.entered) as f32 / 0.29).clamp(0., 1.)).powi(3)
        };
        let slide = match transition {
            Transition::Slide(sign) | Transition::SlideX(sign)
                if !ctx.theme.reduce_motion =>
            {
                if self.v.transition_at < 0. {
                    self.v.transition_at = ctx.time;
                }
                let x = ((ctx.time - self.v.transition_at).max(0.) as f32 / 0.24).clamp(0., 1.);
                let ease_out = |v: f32| {
                    let v = v.clamp(0., 1.);
                    1. - (1. - v).powi(3)
                };
                let out = ease_out(x / 0.26);
                let inn = ease_out((x - 0.20) / 0.80);
                if x < 1. {
                    ctx.request_repaint();
                }
                Some((
                    sign,
                    out,
                    inn,
                    matches!(transition, Transition::SlideX(_)),
                ))
            }
            _ => None,
        };
        let (new_dx, new_dy, old_dx, old_dy, slide_a, old_a) = match slide {
            Some((sign, out, inn, true)) => (
                sign * 16. * (1. - inn),
                0.,
                -sign * 8. * out,
                0.,
                inn,
                1. - out,
            ),
            Some((sign, out, inn, false)) => (
                0.,
                sign * 12. * (1. - inn),
                0.,
                -sign * 8. * out,
                inn,
                1. - out,
            ),
            None => (0., 0., 0., 0., 1., 0.),
        };
        if t > 0. {
            ctx.request_repaint()
        }
        let expand = ctx
            .animate_bool(
                Id::new("full"),
                self.v.expanded,
                Tuning::new(if self.v.expanded { 0.53 } else { 0.31 }, 1.),
            )
            .clamp(0., 1.);
        let chrome = (1. - expand * 2.15).max(0.);
        if chrome > 0.001 {
            region(ctx, "content", body, |ui| {
                let clip = body.expand(42.);
                ui.clip = if reveal {
                    clip.scale_from_center(1. - 0.13 * t, 1. - 0.31 * t)
                } else {
                    clip
                };
                if let Some((_, _, inn, _)) = slide {
                    if old_a > 0.001 {
                        if let Some(old_route) = self.v.prev_route.clone() {
                            let old_page = self.v.prev_page.clone();
                            if old_page.is_some() || old_route == Route::Settings {
                                let base_opacity = (1. - t) * chrome;
                                ui.add_enabled(false, |ui| {
                                    ui.opacity = (base_opacity * old_a).clamp(0., 1.);
                                    ui.in_rect(
                                        &old_route,
                                        body.translate(vec2(old_dx, old_dy)),
                                        |ui| {
                                            ScrollArea::new()
                                                .id("page")
                                                .height(body.height())
                                                .fade(14., 36.)
                                                .insets(26., 40.)
                                                .show(ui, |ui| {
                                                    ui.spacing = 10.;
                                                    self.page(
                                                        ui,
                                                        &old_route,
                                                        old_page.as_deref(),
                                                    )
                                                })
                                        },
                                    )
                                });
                            }
                        }
                    }
                    if inn >= 1. {
                        self.v.prev_page = None;
                        self.v.prev_route = None;
                    }
                }
                ui.opacity = (1. - t) * chrome * slide_a;
                let route = self.route.clone();
                ui.in_rect(
                    &route,
                    body.translate(vec2(19. * t + new_dx, new_dy)),
                    |ui| {
                        ScrollArea::new()
                            .id("page")
                            .height(body.height())
                            .fade(14., 36.)
                            .insets(26., 40.)
                            .show(ui, |ui| {
                                ui.spacing = 10.;
                                self.page(ui, &route, p.as_deref())
                            })
                    },
                )
            });
            if let Some(done) = self.v.loading_done {
                let k = ((ctx.time - done) * 5.5) as f32;
                if k < 1. && !ctx.theme.reduce_motion {
                    region(ctx, "leaving", body, |ui| {
                        spinner(ui, body.center(), 1. - k)
                    })
                } else {
                    self.v.loading_done = None
                }
            }
            Panel::new("sidebar", side)
                .presence(chrome)
                .padding(11.)
                .corner(30.)
                .show(ctx, |ui| self.side(ui, narrow));
            self.toolbar(ctx, rect(left, top, main.width(), 52.), chrome);
        }
        if expand > 0.001 {
            let full = rect(16., top, w - 32., side.height());
            self.full(ctx, full, expand);
        }
        if pane > 0.001 {
            let y = if expand > 0.5 { top } else { main.top() };
            let area = rect(w - 16. - pw + (1. - pane) * 44., y, pw, side.bottom() - y);
            self.drawer(ctx, area, pane)
        }
        self.search_history(ctx, bar.top());
        Panel::new("player", bar)
            .padding(0.)
            .corner(33.)
            .show(ctx, |ui| self.bar(ui, bar));
        self.dj_panel(ctx);
        self.menu(ctx);
        self.credits_modal(ctx);
        self.artist_modal(ctx);
        if show_news {
            if self.news.as_mut().is_some_and(|news| news.show(ctx)) {
                self.news = None;
                ctx.request_repaint();
            }
        } else {
            self.updater.show(ctx, self.extra.reduce);
        }
        self.dj_dismiss(ctx);
    }
    fn search_history(&mut self, ctx: &mut Context, bottom: f32) {
        let mut allowed = self.v.search_history_open
            && !self.v.expanded
            && !self.v.fullscreen
            && self.v.pane == Pane::None
            && self.v.search_rect.width() > 1.;
        if self.v.search_history_open && !allowed {
            self.v.search_history_open = false;
        }
        let screen_w = ctx.screen.width();
        let search = self.v.search_rect;
        let items = self.history_items();
        let row_h = 64.;
        let pad = 14.;
        let pw = search.width().max(540.).min((screen_w - 32.).max(320.));
        let px = (search.center().x - pw * 0.5).clamp(16., (screen_w - 16. - pw).max(16.));
        let py = search.bottom() + 8.;
        let max_bottom = (bottom - 10.).max(py + 120.);
        let max_h = (max_bottom - py).max(150.);
        let natural = if items.is_empty() {
            pad * 2. + 28. + 6. + 48.
        } else {
            pad * 2. + 28. + 6. + items.len() as f32 * row_h + 6. + 36.
        };
        let ph = natural.min(max_h);
        let prect = rect(px, py, pw, ph);
        if allowed {
            let pointer_out = ctx
                .input
                .pointer
                .is_some_and(|p| ctx.input.pressed && !prect.contains(p) && !search.contains(p));
            let keyboard_blur =
                !self.v.editing && !ctx.input.down && !ctx.input.pressed && !ctx.input.released;
            if pointer_out || !ctx.input.focused || keyboard_blur {
                self.v.search_history_open = false;
                allowed = false;
                if pointer_out || keyboard_blur {
                    ctx.set_focus(None);
                }
            }
        }
        let open = allowed;
        let t = ctx.animate_bool(Id::new("search-history-open"), open, Tuning::SMOOTH);
        if t <= 0.001 {
            return;
        }
        let mut remove: Option<String> = None;
        let mut clear = false;
        let mut opened: Option<RecentItem> = None;
        let loading = self.v.history_loading;
        Panel::new("search-history", prect)
            .presence(t)
            .order(Order::Window)
            .padding(pad)
            .corner(26.)
            .show(ctx, |ui| {
                ui.opacity *= t;
                ui.spacing = 6.;
                let h = row(ui, 28.);
                text(ui, h, "Search history", 17., Weight::Bold, WHITE);
                if items.is_empty() {
                    let a = row(ui, 48.);
                    text(
                        ui,
                        a,
                        if loading {
                            "Loading history…"
                        } else {
                            "No recent searches yet."
                        },
                        14.,
                        Weight::Regular,
                        MUTED,
                    );
                } else {
                    let list_h = (ui.available_height() - 48.).max(30.);
                    ScrollArea::new()
                        .id("search-history-list")
                        .height(list_h)
                        .fade(4., 14.)
                        .show(ui, |ui| {
                            ui.spacing = 0.;
                            for (i, item) in items.iter().enumerate() {
                                let b = row(ui, row_h);
                                if !b.intersects(&ui.clip) {
                                    continue;
                                }
                                let (r, hover) =
                                    hit(ui, ("history-row", i, &item.uri), b, &item.title);
                                let inside = ui
                                    .ctx
                                    .input
                                    .pointer
                                    .is_some_and(|p| r.rect.contains(p) && ui.clip.contains(p));
                                ui.painter().fill(
                                    b,
                                    14.,
                                    Color::white(if inside { 1. } else { hover } * 0.09),
                                );
                                let round = item.kind == EntityKind::Artist
                                    || item.uri.starts_with("spotify:user:")
                                    || item.uri.starts_with("spotify:author:");
                                self.cover(
                                    ui,
                                    sub(b, 4., 6., 52., 52.),
                                    &item.art,
                                    round,
                                    Icon::Music,
                                );
                                text(
                                    ui,
                                    sub(b, 66., 9., (b.width() - 112.).max(80.), 25.),
                                    &item.title,
                                    15.5,
                                    Weight::Semibold,
                                    WHITE,
                                );
                                text(
                                    ui,
                                    sub(b, 66., 34., (b.width() - 112.).max(80.), 21.),
                                    &item.subtitle,
                                    13.,
                                    Weight::Regular,
                                    MUTED,
                                );
                                let xa = ui.ctx.animate_bool(
                                    ui.make_id(("history-x", i, &item.uri)),
                                    inside && open,
                                    Tuning::SNAP,
                                );
                                if open && (inside || xa > 0.01) {
                                    let old = ui.opacity;
                                    ui.opacity *= xa.clamp(0., 1.);
                                    if icon(
                                        ui,
                                        ("history-remove", i, &item.uri),
                                        sub(b, b.width() - 44., 14., 36., 36.),
                                        Icon::Close,
                                        "Remove from search history",
                                        false,
                                    ) {
                                        remove = Some(item.uri.clone());
                                    }
                                    ui.opacity = old;
                                }
                                if open && r.clicked() {
                                    opened = Some(item.clone());
                                }
                            }
                        });
                    let f = row(ui, 36.);
                    let (fr, fh) = hit(ui, "clear-search-history", f, "Clear search history");
                    ui.painter().fill(f, 12., Color::white(fh * 0.06));
                    ui.painter().icon(
                        vec2(f.left() + 15., f.center().y),
                        16.,
                        Icon::Trash,
                        MUTED.lerp(WHITE, fh),
                    );
                    text(
                        ui,
                        sub(f, 30., 0., f.width() - 34., 36.),
                        "Clear search history",
                        13.5,
                        Weight::Semibold,
                        MUTED.lerp(WHITE, fh),
                    );
                    if open && fr.clicked() {
                        clear = true;
                    }
                }
            });
        if let Some(uri) = remove {
            self.remove_history_item(&uri);
        }
        if clear {
            self.clear_history();
        }
        if let Some(item) = opened {
            self.v.search_history_open = false;
            self.v.editing = false;
            self.v.query.clear();
            ctx.set_focus(None);
            if Route::link(&item.uri).is_some() {
                self.open(ctx, &item.uri);
            } else {
                self.go(Route::Search(item.title));
            }
        }
    }

    fn toolbar(&mut self, ctx: &mut Context, a: Rect, chrome: f32) {
        let y = a.center().y;
        let x = a.left();
        Panel::new("history", rect(x, y - 21., 86., 42.))
            .presence(chrome)
            .corner(Corner::Capsule)
            .padding(0.)
            .show(ctx, |ui| {
                for (i, ic, label, enabled) in [
                    (0, Icon::ChevronLeft, "Back", !self.v.past.is_empty()),
                    (1, Icon::ChevronRight, "Forward", !self.v.forward.is_empty()),
                ] {
                    let b = rect(x + 3. + i as f32 * 40., y - 19., 38., 38.);
                    if !enabled {
                        ui.painter().icon(b.center(), 20., ic, Color::white(0.29))
                    } else if icon(ui, label, b, ic, label, false) {
                        if i == 0 {
                            self.history_back()
                        } else {
                            self.history_forward()
                        }
                    }
                }
            });
        let width = (a.width() - 230.).clamp(220., 500.);
        let search = rect(a.center().x - width * 0.5, y - 21., width, 42.);
        self.v.search_rect = search;
        Panel::new("search", search)
            .presence(chrome)
            .padding(3.)
            .corner(Corner::Capsule)
            .show(ctx, |ui| {
                let submit = ui.ctx.input.key(Key::Enter)
                    && !self.dj.editing
                    && matches!(self.route, Route::Search(_))
                    && self.v.menu.is_none();
                let r = ui.add(
                    TextEdit::new(&mut self.v.query)
                        .search()
                        .hint(if width < 365. {
                            "Search or paste a link"
                        } else {
                            "Search songs, artists, podcasts or paste a link"
                        })
                        .width(width - 6.),
                );
                if self.v.focus_search {
                    ui.ctx.set_focus(Some(r.id));
                    self.v.focus_search = false;
                    ui.ctx.request_repaint()
                }
                self.v.editing = r.focused;
                if r.focused {
                    if self.v.query.trim().is_empty() {
                        if !self.v.search_history_open {
                            self.v.search_history_open = true;
                            self.refresh_history(ui.ctx.time, false);
                        }
                    } else if r.changed {
                        self.v.search_history_open = false;
                    }
                }
                if r.changed {
                    self.v.search_at = Some(ui.ctx.time + 0.31)
                }
                if submit || self.v.search_at.is_some_and(|at| ui.ctx.time >= at) {
                    let q = self.v.query.trim().to_owned();
                    self.v.search_at = None;
                    self.v.search_history_open = false;
                    if let Some(route) = Route::link(&q) {
                        self.go(route);
                        ui.ctx.set_focus(None)
                    } else {
                        let r = Route::Search(q.clone());
                        if matches!(self.route, Route::Search(_)) {
                            self.route = r.clone();
                            self.v.transition = Transition::Reveal;
                            self.v.transition_at = -1.;
                            self.v.entered = -1.;
                            self.ensure(&r);
                        } else {
                            self.go(r)
                        }
                        if submit {
                            self.extra.remember(&q);
                            ui.ctx.set_focus(None)
                        }
                    }
                }
            });
        let b = rect(a.right() - 42., y - 21., 42., 42.);
        region(ctx, "tools", a, |ui| {
            ui.opacity = chrome;
            let (r, t) = hit(ui, "me", b, "Profile and settings");
            ui.painter().stroke(
                b.expand(2.),
                Corner::Capsule,
                1.,
                Color::white(0.3 + t * 0.6),
            );
            if let Some(p) = self.pages.get(&Route::Profile).cloned() {
                if let Page::Profile(user) = p.as_ref() {
                    self.cover(ui, b, &user.avatar, true, Icon::User)
                }
            } else {
                ui.painter().icon(b.center(), 23., Icon::User, WHITE)
            }
            if r.clicked() {
                if self.route != Route::Settings {
                    self.v.next_transition = Some(Transition::SlideX(1.0));
                }
                self.go(Route::Settings)
            }
        });
    }
    fn side(&mut self, ui: &mut Ui, narrow: bool) {
        let a = ui.available();
        ui.clip = ui.clip.intersect(a);
        let x = a.left();
        let w = a.width();
        let y = a.top();
        if narrow {
            logo(ui, rect(x + 8., y + 10., 30., 30.))
        }
        if !narrow {
            text(
                ui,
                rect(x + 12., y + 4., (w - 48.).max(0.), 40.),
                "Library",
                22.,
                Weight::Bold,
                WHITE,
            );
            if !self.extra.compact
                && icon(
                    ui,
                    "collapse",
                    rect(a.right() - 35., y + 9., 32., 32.),
                    Icon::ChevronLeft,
                    "Collapse sidebar",
                    false,
                )
            {
                self.extra.compact = true
            }
        } else if hit(ui, "expand-side", rect(x, y, w, 48.), "Expand sidebar")
            .0
            .clicked()
        {
            self.extra.compact = false
        }
        let links = [
            (
                Icon::Home,
                "Home",
                Route::home(),
                matches!(self.route, Route::Home(_)),
            ),
            (
                Icon::Search,
                "Search",
                Route::Search(String::new()),
                matches!(self.route, Route::Search(_)),
            ),
            (
                Icon::Library,
                "Your Library",
                Route::library(),
                matches!(self.route, Route::Library(_)),
            ),
            (
                Icon::Heart,
                "Liked Songs",
                Route::item(LIKED),
                self.route.uri() == LIKED,
            ),
            (
                Icon::Clock,
                "Recents",
                Route::Recents(0),
                matches!(self.route, Route::Recents(_)),
            ),
            (
                Icon::Folder,
                "Local Files",
                Route::Files,
                self.route == Route::Files,
            ),
        ];
        let step = if a.height() < 510. { 38. } else { 44. };
        let top = y + 64.;
        let active = links.iter().position(|v| v.3);
        let pos = ui.ctx.animate(
            ui.make_id("nav"),
            active.unwrap_or(0) as f32,
            Tuning::SMOOTH,
        );
        if active.is_some() {
            let b = rect(x, top + pos * step, w, step - 3.);
            surface(ui, b, 16., 0.8);
            ui.painter().fill(b, 16., accent_color().fade(0.11))
        }
        for (i, (ic, label, route, on)) in links.into_iter().enumerate() {
            let b = rect(x, top + i as f32 * step, w, step - 3.);
            if nav(ui, b, label, ic, on, narrow) {
                self.navigate_side(route, i);
                if ic == Icon::Search {
                    self.v.focus_search = true
                }
            }
        }
        let b = rect(x, a.bottom() - 42., w, 42.);
        if nav(
            ui,
            b,
            "Settings",
            Icon::Gear,
            self.route == Route::Settings,
            narrow,
        ) {
            self.navigate_side(Route::Settings, 7)
        }
        let y = top + step * 6. + 14.;
        if b.top() - y < 45. {
            return;
        }
        ui.painter()
            .fill(rect(x + 7., y, w - 14., 1.), 0., Color::white(0.1));
        if !narrow {
            text(
                ui,
                rect(x + 12., y + 12., w - 54., 32.),
                "SAVED",
                11.5,
                Weight::Bold,
                FAINT,
            )
        }
        if icon(
            ui,
            "create",
            rect(a.right() - 38., y + 10., 36., 36.),
            Icon::Plus,
            "Create",
            false,
        ) {
            self.popup(ui.ctx, Menu::Create)
        }
        if b.top() - y < 88. {
            return;
        }
        if let Some(p) = self.pages.get(&Route::library()).cloned() {
            if let Page::Library(lib) = p.as_ref() {
                ui.in_rect("playlists", rect(x, y + 50., w, b.top() - y - 54.), |ui| {
                    ScrollArea::new().fade(7., 20.).show(ui, |ui| {
                        ui.spacing = 2.;
                        for item in lib
                            .items
                            .iter()
                            .filter(|i| i.uri != LIKED && i.uri != LIKED_SONGS_URI)
                        {
                            let b = row(ui, 46.);
                            if !ui.clip.intersects(&b) {
                                continue;
                            }
                            let menu = Menu::library_item(item);
                            self.v.right_targets.push((b, menu.clone()));
                            let (r, h) = hit(ui, &item.uri, b, &item.name);
                            let on = self.route.uri() == item.uri;
                            ui.painter().fill(
                                b,
                                13.,
                                Color::white(if on { 0.14 } else { h * 0.08 }),
                            );
                            let cover = sub(b, 6., 6., 34., 34.);
                            if item.kind == LibraryKind::Folder {
                                ui.painter().icon(cover.center(), 24., Icon::Folder, ACCENT)
                            } else {
                                self.cover(
                                    ui,
                                    cover,
                                    &item.art,
                                    item.kind == LibraryKind::Artist,
                                    Icon::Music,
                                )
                            }
                            if !narrow {
                                text(
                                    ui,
                                    sub(b, 50., 0., w - 59., 46.),
                                    &item.name,
                                    14.,
                                    Weight::Medium,
                                    if on { WHITE } else { MUTED },
                                )
                            }
                            if r.clicked() {
                                let route = if item.kind == LibraryKind::YourEpisodes {
                                    Some(Route::item(&format!(
                                        "spotify:playlist:{YOUR_EPISODES_PLAYLIST_ID}"
                                    )))
                                } else {
                                    Route::link(&item.uri)
                                };
                                if let Some(route) = route {
                                    self.navigate_side(route, 6);
                                } else {
                                    self.open(ui.ctx, &item.uri)
                                }
                            }
                            if r.secondary_clicked {
                                let menu = Menu::library_item(item);
                                self.popup(ui.ctx, menu)
                            }
                        }
                    })
                })
            }
        }
    }
}
fn nav(ui: &mut Ui, b: Rect, label: &str, i: Icon, on: bool, narrow: bool) -> bool {
    let (r, h) = hit(ui, label, b, label);
    let d = press(ui, &r);
    let txt = text_color();
    let mut_c = muted_color();
    let acc = accent_color();
    let c = if on { txt } else { mut_c.lerp(txt, h) };
    let mut p = ui.painter();
    let hov_bg = css::active()
        .button_hover_bg
        .map(|bg| bg.fade(h * 0.6))
        .unwrap_or_else(|| Color::white(h * 0.08));
    p.fill(b.shrink(d * 2.), 15., hov_bg);
    p.icon(
        vec2(b.left() + 23., b.center().y),
        21. - d * 2.,
        i,
        if i == Icon::Heart {
            PINK
        } else if on {
            acc
        } else {
            c
        },
    );
    if narrow {
        if r.hovered {
            tooltip(ui.ctx, r.id, b, label)
        }
    } else {
        text(
            ui,
            sub(b, 46., 0., b.width() - 50., b.height()),
            label,
            15.5,
            Weight::Semibold,
            c,
        )
    }
    r.clicked()
}
