use super::*;
use rust_glass::{context::HostCommand, paint::Feather, widgets::press::PressEffect};

/// Width and corners of the window about an artist in the Apple Music version, the part of the height
/// of the window that it takes at most, and the space on the left and right of what it says. These are
/// the sizes that the web version of Apple Music has.
pub const SHEET: f32 = 480.;
pub const SHEET_CORNER: f32 = 26.;
pub const SHEET_PART: f32 = 0.8;
pub const SHEET_PAD: f32 = 30.;

/// What a site is called that an artist links to.
fn site_name(name: &str) -> String {
    match name.to_ascii_uppercase().as_str() {
        "FACEBOOK" => tr("Facebook").to_string(),
        "INSTAGRAM" => tr("Instagram").to_string(),
        "TWITTER" | "X" => "X".to_string(),
        other => {
            let lower = other.to_lowercase();
            let mut c = lower.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => other.to_string(),
            }
        }
    }
}

impl Desk {
    pub fn open_artist_modal(&mut self, uri: &str, now: f64) {
        if !uri.starts_with("spotify:artist:") {
            return;
        }
        if self.v.artist_modal.as_ref().is_some_and(|m| m.uri == uri) {
            return;
        }
        self.ensure(&Route::item(uri));
        self.v.artist_modal = Some(ArtistModal {
            uri: uri.to_string(),
            gallery: 0,
            pending: None,
            dir: 1.,
            at: 0.,
            opened: now,
            closing_at: None,
        });
    }

    pub fn close_artist_modal(&mut self, now: f64) {
        if let Some(m) = self.v.artist_modal.as_mut() {
            if m.closing_at.is_none() {
                m.closing_at = Some(now);
            }
        }
    }

    fn modal_social_glyph(&self, ui: &mut Ui, a: Rect, name: &str, c: Color) {
        let upper = name.to_ascii_uppercase();
        let size = a.width().min(a.height());
        if upper == "FACEBOOK" {
            let mut p = ui.painter();
            p.fill(a.shrink(1.), Corner::Capsule, c);
            p.icon(a.center(), size, Icon::Facebook, Color::hex(0x08070c));
            return;
        }
        let icon = match upper.as_str() {
            "INSTAGRAM" => Icon::Instagram,
            "TWITTER" | "X" => Icon::BrandX,
            _ => Icon::Link,
        };
        ui.painter().icon(a.center(), size, icon, c);
    }

    fn modal_beta_lines(p: &ArtistPage, year: Option<u32>) -> Vec<(u8, String)> {
        let mut items: Vec<(u8, String)> = Vec::new();
        if p.verified || p.is_registered {
            items.push((
                0,
                tr("Spotify verified this artist's profile after confirming enough active fans and authentic activity. Learn more…").into(),
            ));
        }
        if p.release_count > 0 {
            let count = if p.release_count > 100 {
                tr("over 100").to_string()
            } else {
                p.release_count.to_string()
            };
            let text = match year {
                Some(y) => tf(
                    "Releasing music since {year}, with {count} albums, EPs, singles or remixes on Spotify worldwide.",
                    &[("year", &y.to_string()), ("count", &count)],
                ),
                None => tf(
                    "With {count} albums, EPs, singles or remixes available on Spotify worldwide.",
                    &[("count", &count)],
                ),
            };
            items.push((1, text));
        }
        if !p.editorial_playlists.is_empty() {
            let names = p.editorial_playlists.join(", ");
            items.push((
                2,
                tf(
                    "Spotify editors feature this artist on editorial playlists: {names}.",
                    &[("names", &names)],
                ),
            ));
        }
        if p.verified || p.is_registered {
            items.push((3, tr("Profile verified by Spotify for Artists.").into()));
        }
        items
    }

    fn modal_beta(&mut self, ui: &mut Ui, p: &ArtistPage, year: Option<u32>, width: f32) {
        let items = Self::modal_beta_lines(p, year);
        if items.is_empty() {
            return;
        }
        let inner_w = (width - 32.).max(80.);
        let text_w = (inner_w - 32.).max(40.);
        let gap = 10.;
        let head_h = 34.;
        let style = TextStyle::new(13.5).wrap(text_w);
        let mut heights = Vec::new();
        let mut total = 16. + head_h + 8.;
        for (_, text) in &items {
            let h = ui.layout_text(text, &style).size.y.max(20.);
            heights.push(h);
            total += h + gap;
        }
        total = total - gap + 16.;
        let area = row(ui, total);
        surface(ui, area, 18., 0.08);
        ui.in_rect(("artist-beta", &p.uri), area.shrink(16.), |ui| {
            ui.spacing = 0.;
            let head = row(ui, head_h);
            let hw = ui
                .ctx
                .measure(tr("Artist information"), 16.5, Weight::Bold)
                .x;
            text(
                ui,
                sub(head, 0., 0., hw + 4., head_h),
                tr("Artist information"),
                16.5,
                Weight::Bold,
                WHITE,
            );
            let badge = sub(head, hw + 10., 7., 42., 20.);
            ui.painter().fill(badge, 7., Color::white(0.16));
            center(ui, badge, tr("Beta"), 11.5, Weight::Semibold, MUTED);
            ui.space(8.);
            let count = items.len();
            for (idx, ((kind, line), h)) in items.iter().zip(heights).enumerate() {
                let b = row(ui, h);
                let ic = sub(b, 0., 1., 22., 22.);
                match kind {
                    0 | 3 => verified_badge(ui, ic.center(), 20.),
                    1 => {
                        ui.painter().icon(ic.center(), 18., Icon::Music, accent_color());
                    }
                    _ => {
                        ui.painter().icon(ic.center(), 18., Icon::Library, accent_color());
                    }
                }
                ui.in_rect(
                    ("artist-beta-text", idx),
                    sub(b, 30., 0., text_w, h),
                    |ui| {
                        ui.styled_text(line, TextStyle::new(13.5).wrap(text_w), MUTED);
                    },
                );
                if idx + 1 < count {
                    ui.space(gap);
                }
            }
        });
    }

    fn modal_bio(
        &mut self,
        ui: &mut Ui,
        p: &ArtistPage,
        width: f32,
        year: Option<u32>,
    ) -> Option<String> {
        let mut clicked = None;
        if !p.bio_html.is_empty() {
            let layout = bio_layout(ui, &p.bio_html, width, 14.);
            let area = row(ui, layout.height);
            clicked = draw_bio(
                ui,
                ui.make_id(("artist-bio", &p.uri)),
                area.min,
                &layout,
                14.,
                MUTED,
            );
        } else if !p.bio.is_empty() {
            ui.styled_text(&p.bio, TextStyle::new(14.).wrap(width), MUTED);
        }
        if p.bio_type.eq_ignore_ascii_case("AUTOBIOGRAPHY") {
            ui.space(6.);
            let b = row(ui, 28.);
            self.cover(ui, sub(b, 0., 2., 24., 24.), &p.art, true, Icon::User);
            text(
                ui,
                sub(b, 34., 0., (b.width() - 34.).max(40.), 28.),
                &tf("Published by {name}", &[("name", &p.name)]),
                13.5,
                Weight::Medium,
                MUTED,
            );
        }
        ui.space(10.);
        self.modal_beta(ui, p, year, width);
        clicked
    }

    fn modal_left(&mut self, ui: &mut Ui, p: &ArtistPage, width: f32) {
        let num_big = |ui: &mut Ui, value: u64, label: &str| {
            let b = row(ui, 62.);
            text(
                ui,
                sub(b, 0., 0., b.width(), 38.),
                &format_count(value),
                30.,
                Weight::Bold,
                WHITE,
            );
            text(
                ui,
                sub(b, 0., 37., b.width(), 22.),
                label,
                13.5,
                Weight::Medium,
                MUTED,
            );
        };
        ui.spacing = 0.;
        if p.followers > 0 {
            num_big(ui, p.followers, tr("Followers"));
            ui.space(12.);
        }
        if p.monthly_listeners > 0 {
            num_big(ui, p.monthly_listeners, tr("Monthly listeners"));
            ui.space(14.);
        }
        if !p.top_cities.is_empty() {
            for city in &p.top_cities {
                let b = row(ui, 44.);
                let place = if city.country.is_empty() {
                    city.city.clone()
                } else {
                    format!("{}, {}", city.city, city.country)
                };
                text(
                    ui,
                    sub(b, 0., 0., b.width(), 22.),
                    &place,
                    14.,
                    Weight::Semibold,
                    WHITE,
                );
                text(
                    ui,
                    sub(b, 0., 21., b.width(), 20.),
                    &tf(
                        "{count} listeners",
                        &[("count", &format_count(city.listeners))],
                    ),
                    12.5,
                    Weight::Regular,
                    MUTED,
                );
            }
            ui.space(8.);
        }
        if !p.external_links.is_empty() {
            for link in &p.external_links {
                let label = site_name(&link.name);
                let b = row(ui, 36.);
                let (r, h) = hit(ui, ("artist-social", &link.url), b, &label);
                let c = WHITE.lerp(accent_color(), h);
                self.modal_social_glyph(ui, sub(b, 0., 5., 24., 24.), &link.name, c);
                text(
                    ui,
                    sub(b, 34., 0., (b.width() - 36.).max(40.), 36.),
                    &label,
                    14.5,
                    Weight::Semibold,
                    c,
                );
                if h > 0.01 {
                    let x = b.left() + 34.;
                    let w = ui.ctx.measure(&label, 14.5, Weight::Semibold).x;
                    ui.painter().line(
                        vec2(x, b.center().y + 12.),
                        vec2(x + w, b.center().y + 12.),
                        1.2,
                        accent_color().fade(h.min(1.)),
                    );
                }
                if r.clicked() {
                    ui.ctx
                        .host_commands
                        .push(HostCommand::OpenUrl(link.url.clone()));
                }
            }
            ui.space(8.);
        }
        let b = row(ui, 36.);
        if pill(
            ui,
            ("artist-report", &p.uri),
            sub(b, 0., 0., 112., 36.),
            tr("Report"),
            Some(Icon::Flag),
            false,
        ) {
            ui.ctx.host_commands.push(HostCommand::OpenUrl(
                "https://support.spotify.com/content-policy-reporting/".into(),
            ));
        }
        let _ = width;
    }

    /// A picture that fills `a`, also upside down.
    fn sheet_photo(&mut self, ui: &mut Ui, a: Rect, art: &ImageSet, alpha: f32, flipped: bool) {
        let Some((id, born, aspect, _)) = self.art.picture(ui.ctx, &self.jobs, art, a.width(), self.extra.artwork) else {
            return;
        };
        let seen = if ui.ctx.theme.reduce_motion { 1. } else { ((ui.ctx.time - born) * 5.5 * motion::rate(Move::Covers)).clamp(0., 1.) as f32 };
        if seen < 1. {
            ui.ctx.request_repaint()
        }
        let aspect = aspect.max(0.01);
        let uv = if aspect > 1. { rect((1. - 1. / aspect) * 0.5, 0., 1. / aspect, 1.) } else { rect(0., (1. - aspect) * 0.5, 1., aspect) };
        let uv = if flipped { Rect { min: vec2(uv.left(), uv.bottom()), max: vec2(uv.right(), uv.top()) } } else { uv };
        ui.painter().image(a, 0., id, uv, Color::WHITE.fade(alpha * seen))
    }
    /// The window about an artist in the Apple Music version: their picture melts into its color, with
    /// the name on it, facts in two columns, and what is known about them.
    fn artist_sheet(&mut self, ctx: &mut Context, mut m: ArtistModal) {
        let (now, closing) = (ctx.time, m.closing_at.is_some());
        let t = match m.closing_at {
            _ if self.extra.reduce => if closing { 0. } else { 1. },
            Some(closed) => 1. - stage::phase(now, closed, 0.3),
            None => stage::phase(now, m.opened, 0.3),
        }
        .clamp(0., 1.);
        if closing && t <= 0.001 {
            self.v.artist_modal = None;
            return;
        }
        if t < 1. {
            ctx.request_repaint()
        }
        let light = ctx.set_negative(false);
        let screen = ctx.screen;
        let w = SHEET.min(screen.width() - 32.);
        // As tall as what is in it, once that is known.
        let tall = Id::new(("artist-sheet-tall", &m.uri));
        let most = screen.height() * SHEET_PART;
        let h = ctx.try_get::<f32>(tall).map_or(most, |h| h.min(most));
        let area = Rect::from_center_size(screen.center() - vec2(0., 20. * (1. - t)), vec2(w, h));
        let block = ctx.layer(Id::new("artist-modal-scrim"), Order::Modal);
        ctx.interact(Id::new("artist-modal-block"), screen, screen, block, Sense::Click);
        ctx.painter(block, screen).fill(screen, 0., Color::black(0.45 * t));
        let mut close = !closing && ctx.pressed_outside(area);
        let mut nav = None;
        let route = Route::item(&m.uri);
        let page = self.pages.get(&route).cloned();
        let artist = match page.as_deref() {
            Some(Page::Artist(p)) => Some(p),
            _ => None,
        };
        let mut photos: Vec<&ImageSet> = Vec::new();
        if let Some(p) = artist {
            photos.extend(&p.gallery);
            if photos.is_empty() {
                photos.extend([&p.header_art, &p.art].into_iter().find(|a| !a.sources.is_empty()))
            }
            if p.release_count > 8 && !self.v.artist_years.contains_key(&p.uri) {
                self.v.artist_years.insert(p.uri.clone(), None);
                self.jobs.artist_year(p.uri.clone(), p.release_count)
            }
        }
        let count = photos.len();
        m.gallery = m.gallery.min(count.saturating_sub(1));
        let hex = photos.get(m.gallery).and_then(|a| self.art.color(a)).or(artist.and_then(|p| p.color)).unwrap_or(0x3a3a3c);
        let (hue, sat, value) = Color::hex(hex).to_hsv();
        let ground = Color::from_hsv(hue, sat.min(0.7), value.clamp(0.16, 0.4));
        ctx.clear_focus_list();
        Panel::new(("artist-sheet", m.opened.to_bits()), area).presence(t).order(Order::Popup).padding(0.).corner(SHEET_CORNER).show(ctx, |ui| {
            const SCROLL: &str = "artist-sheet-scroll";
            ui.opacity = t;
            let full = ui.available();
            ui.mask = ui.painter().add_mask(full, SHEET_CORNER, false, Feather::default());
            ui.clip = full;
            ui.painter().fill(full, 0., ground);
            let zone = rect(full.left(), full.top(), w, w);
            // The picture stays while the text goes over it, and is gone after half its height.
            let gone = (rust_glass::widgets::scroll::scroll_position(ui, SCROLL).y / (w * 0.5)).clamp(0., 1.);
            if let Some(art) = photos.get(m.gallery).copied() {
                let soft = ui.ctx.quality != Quality::Low;
                let haze = |ui: &mut Ui, a: Rect, radius: f32| {
                    if radius > 0.5 {
                        ui.painter().glass(&Glass::new(a, 0., Material::blur(radius)))
                    }
                };
                if soft {
                    // Below it goes on upside down, too soft to make anything out.
                    self.sheet_photo(ui, zone, art, 1., false);
                    self.sheet_photo(ui, rect(zone.left(), zone.bottom(), w, w), art, 1., true);
                    haze(ui, full, apple::PHOTO_BLUR * 0.74);
                    ui.painter().fill(full, 0., ground.alpha(0.5));
                    ui.painter().fill(full, 0., Color::black(0.14 + 0.3 * gone))
                }
                let ease = if self.extra.reduce { 1. } else { stage::phase(now, m.at, 0.26) };
                if ease < 1. {
                    ui.ctx.request_repaint()
                }
                let whole = ui.mask;
                ui.mask = ui.painter().add_mask(zone, 0., false, Feather { bottom: w * 0.5, ..Feather::default() });
                if ease < 1. && count > 1 {
                    let old = if m.dir > 0. { m.gallery + count - 1 } else { m.gallery + 1 } % count;
                    self.sheet_photo(ui, zone, photos[old], 1. - gone, false)
                }
                self.sheet_photo(ui, zone, art, ease * (1. - gone), false);
                if soft && gone > 0. && gone < 1. {
                    haze(ui, zone, apple::PHOTO_BLUR * 0.41 * gone)
                }
                ui.mask = whole
            }
            ScrollArea::new().id(SCROLL).fade(56., 56.).show(ui, |ui| {
                ui.spacing = 0.;
                let Some(p) = artist else {
                    lower(ui);
                    if let Some(why) = self.errors.get(&route).copied() {
                        if state(ui, Icon::WifiOff, tr("Couldn’t open this page"), why, Some((tr("Try again"), Icon::Refresh))) {
                            self.errors.remove(&route);
                            self.reload(route.clone())
                        }
                    } else {
                        self.ensure(&route);
                        spinner(ui, full.center(), t)
                    }
                    return;
                };
                let top = ui.next_pos().y;
                ui.space(if count > 0 { w * 0.68 } else { 54. });
                nav = self.sheet_text(ui, p);
                ui.space(42.);
                let whole = ui.next_pos().y - top;
                ui.ctx.set(tall, whole)
            });
            if count > 1 && gone < 0.3 {
                let near = ui.ctx.input.pointer.is_some_and(|p| zone.contains(p));
                let shown = ui.ctx.animate_bool(Id::new("artist-sheet-arrows"), near, Tuning::SNAP).clamp(0., 1.);
                let opacity = std::mem::replace(&mut ui.opacity, t * shown);
                for (key, i, x, label, step) in [("photo-prev", Icon::ChevronLeft, 32., tr("Previous photo"), -1isize), ("photo-next", Icon::ChevronRight, w - 32., tr("Next photo"), 1)] {
                    let Some(to) = m.gallery.checked_add_signed(step).filter(|n| *n < count) else { continue };
                    let at = vec2(full.left() + x, full.top() + w * 0.36);
                    ui.painter().fill(Rect::from_center_size(at, Vec2::splat(34.)), Corner::Capsule, Color::black(0.35));
                    if apple::glyph(ui, key, at, 18., i, label, 0.85, false).clicked() && !closing {
                        (m.gallery, m.dir, m.at) = (to, step as f32, now)
                    }
                }
                ui.opacity = opacity
            }
            close |= apple::glyph(ui, "close", vec2(full.left() + 29., full.top() + 25.), 16., Icon::Close, tr("Close"), 0.9, false).clicked()
        });
        ctx.set_negative(light);
        if let Some(uri) = nav.filter(|_| !closing) {
            self.v.artist_modal = None;
            self.v.pane = Pane::None;
            self.v.expanded = false;
            self.open(ctx, &uri);
            return;
        }
        if close && m.closing_at.is_none() {
            m.closing_at = Some(now)
        }
        self.v.artist_modal = Some(m)
    }
    /// The name of an artist and all that is known, below each other. Returns what was clicked in it.
    fn sheet_text(&mut self, ui: &mut Ui, p: &ArtistPage) -> Option<String> {
        let wide = ui.available_width() - 2. * SHEET_PAD;
        let quiet = Color::white(0.62);
        let title = clamp(ui, &p.name, 26., Weight::Bold, wide - if p.verified { 30. } else { 0. }, 2);
        let b = row(ui, title.size.y + 10.);
        ui.painter().text(vec2(b.left() + SHEET_PAD, b.top()), &title, Color::WHITE);
        if p.verified && title.size.y < 50. {
            verified_badge(ui, vec2(b.left() + SHEET_PAD + title.size.x + 16., b.top() + title.size.y * 0.5), 18.)
        }
        let mut facts = Vec::new();
        if p.monthly_listeners > 0 {
            facts.push((tr("Monthly listeners").to_owned(), format_count(p.monthly_listeners)))
        }
        if p.followers > 0 {
            facts.push((tr("Followers").to_owned(), format_count(p.followers)))
        }
        for c in &p.top_cities {
            let place = if c.country.is_empty() { c.city.clone() } else { format!("{}, {}", c.city, c.country) };
            facts.push((place, tf("{count} listeners", &[("count", &format_count(c.listeners))])))
        }
        for pair in facts.chunks(2) {
            let b = row(ui, 46.);
            let half = (wide - 20.) * 0.5;
            for (n, (label, value)) in pair.iter().enumerate() {
                let x = SHEET_PAD + n as f32 * (half + 20.);
                text(ui, sub(b, x, 0., half, 18.), label, 13., Weight::Regular, quiet);
                text(ui, sub(b, x, 18., half, 18.), value, 13., Weight::Regular, Color::WHITE)
            }
        }
        if !p.external_links.is_empty() {
            // As many next to each other as fit.
            let (mut x, mut b) = (0., row(ui, 30.));
            for link in &p.external_links {
                let name = site_name(&link.name);
                let w = (ui.ctx.measure(&name, 13., Weight::Regular).x + 22.).min(wide);
                if x > 0. && x + w > wide {
                    (x, b) = (0., row(ui, 30.))
                }
                let a = sub(b, SHEET_PAD + x, 0., w, 24.);
                let (r, h) = hit(ui, ("site", &link.url), a, &name);
                ui.painter().fill(a, 12., Color::white(0.16 + 0.1 * h));
                center(ui, a, &name, 13., Weight::Regular, Color::WHITE);
                if r.clicked() {
                    ui.ctx.host_commands.push(HostCommand::OpenUrl(link.url.clone()))
                }
                x += w + 6.
            }
        }
        ui.space(22.);
        let heading = |ui: &mut Ui, s: &str| {
            let b = row(ui, 32.);
            text(ui, sub(b, SHEET_PAD, 0., wide, 22.), s, 17., Weight::Bold, Color::WHITE)
        };
        let mut clicked = None;
        if !p.bio_html.is_empty() || !p.bio.is_empty() {
            heading(ui, tr("About"));
            if p.bio_html.is_empty() {
                let l = ui.layout_text(&p.bio, &TextStyle::new(15.).wrap(wide));
                let b = row(ui, l.size.y);
                ui.painter().text(b.min + vec2(SHEET_PAD, 0.), &l, Color::WHITE)
            } else {
                let l = bio_layout(ui, &p.bio_html, wide, 15.);
                let b = row(ui, l.height);
                let id = ui.make_id(("artist-bio", &p.uri));
                clicked = draw_bio(ui, id, b.min + vec2(SHEET_PAD, 0.), &l, 15., Color::WHITE)
            }
            if p.bio_type.eq_ignore_ascii_case("AUTOBIOGRAPHY") {
                let b = row(ui, 34.);
                self.cover(ui, sub(b, SHEET_PAD, 8., 24., 24.), &p.art, true, Icon::User);
                text(ui, sub(b, SHEET_PAD + 32., 8., wide - 32., 24.), &tf("Published by {name}", &[("name", &p.name)]), 13., Weight::Regular, quiet)
            }
            ui.space(26.)
        }
        let year = self.v.artist_years.get(&p.uri).and_then(|y| *y).or(p.early_year);
        let known = Self::modal_beta_lines(p, year);
        if !known.is_empty() {
            heading(ui, tr("Artist information"));
            for (_, line) in &known {
                let l = ui.layout_text(line, &TextStyle::new(13.).wrap(wide));
                let b = row(ui, l.size.y + 8.);
                ui.painter().text(b.min + vec2(SHEET_PAD, 0.), &l, quiet)
            }
            ui.space(8.)
        }
        let b = row(ui, 20.);
        if link_text_ex(ui, "report", sub(b, SHEET_PAD, 0., wide, 20.), tr("Report"), 13., Weight::Medium, quiet).0 {
            ui.ctx.host_commands.push(HostCommand::OpenUrl("https://support.spotify.com/content-policy-reporting/".into()))
        }
        clicked
    }

    pub fn artist_modal(&mut self, ctx: &mut Context) {
        let Some(mut m) = self.v.artist_modal.clone() else {
            return;
        };
        if css::apple() {
            return self.artist_sheet(ctx, m);
        }
        let screen = ctx.screen;
        let w = (screen.width() - 96.).clamp(540., 880.);
        let h = (screen.height() - 76.).clamp(480., 760.);
        let area = Rect::from_center_size(screen.center(), vec2(w, h));
        let reduce = self.extra.reduce;
        let now = ctx.time;
        let closing = m.closing_at.is_some();
        let t = if reduce {
            if closing {
                0.
            } else {
                1.
            }
        } else if let Some(closed) = m.closing_at {
            (1. - stage::phase(now, closed, 0.20)).clamp(0., 1.)
        } else {
            stage::phase(now, m.opened, 0.24)
        };
        if closing && t <= 0.001 {
            self.v.artist_modal = None;
            return;
        }
        if t < 1. {
            ctx.request_repaint();
        }
        let block = ctx.layer(Id::new("artist-modal-scrim"), Order::Modal);
        ctx.interact(
            Id::new("artist-modal-block"),
            screen,
            screen,
            block,
            Sense::Click,
        );
        {
            let mut p = ctx.painter(block, screen);
            if !reduce && t > 0.01 {
                p.blur(screen, 0., 16. * t);
            }
            p.fill(screen, 0., Color::black(0.46 * t));
        }
        let outside = !closing && ctx.pressed_outside(area);
        let mut close = outside;
        let mut nav: Option<String> = None;
        let panel_rect = area.scale_from_center(1. - 0.05 * (1. - t), 1. - 0.05 * (1. - t));
        ctx.clear_focus_list();
        Panel::new(("artist-modal", m.opened.to_bits()), panel_rect)
            .presence(t)
            .order(Order::Popup)
            .padding(0.)
            .corner(30.)
            .show(ctx, |ui| {
                ui.opacity = t;
                let full = ui.available();
                ui.painter().gradient(
                    full,
                    30.,
                    Color::hex(0x17161e).fade(0.78),
                    Color::hex(0x050507).fade(0.86),
                    vec2(0.18, 1.),
                );
                ui.painter().stroke(full, 30., 1., Color::white(0.14));
                let route = Route::item(&m.uri);
                let page = self.pages.get(&route).cloned();
                let artist = match page.as_deref() {
                    Some(Page::Artist(p)) => Some(p),
                    _ => None,
                };
                // Header strip: artist name + verified badge on the left,
                // red traffic-light close button on the right (outside photos).
                let head = rect(full.left() + 26., full.top() + 9., full.width() - 96., 34.);
                if let Some(p) = artist {
                    let name_w = ui
                        .ctx
                        .measure(&p.name, 16.5, Weight::Bold)
                        .x
                        .min(head.width() - 8.);
                    text(
                        ui,
                        sub(head, 0., 0., name_w + 4., 34.),
                        &p.name,
                        16.5,
                        Weight::Bold,
                        WHITE,
                    );
                    if p.verified && name_w + 26. <= head.width() {
                        verified_badge(ui, vec2(head.left() + name_w + 13., head.center().y), 18.);
                    }
                }
                let xb = rect(full.right() - 46., full.top() + 9., 34., 34.);
                let (xr, xh) = hit(ui, "artist-modal-close", xb, tr("Close"));
                let xd = press(ui, &xr);
                {
                    let mut p = ui.painter();
                    p.fill(
                        xb.shrink(9. - 2. * xh.min(1.) + xd),
                        Corner::Capsule,
                        Color::hex(0xff6968),
                    );
                    if xh > 0.02 {
                        p.icon(xb.center(), 12., Icon::Close, INK.fade(xh.min(1.)));
                    }
                }
                if xr.clicked() && !closing {
                    close = true;
                }
                let image_h = (full.height() * 0.43).clamp(220., 340.);
                let img_area = rect(
                    full.left() + 20.,
                    full.top() + 52.,
                    full.width() - 40.,
                    (image_h - 52.).max(120.),
                );
                ui.painter().fill(img_area, 22., Color::black(0.98));
                ui.painter().stroke(img_area, 22., 1., Color::white(0.07));
                ui.clip = img_area;
                if let Some(p) = artist {
                    if p.release_count > 8 && !self.v.artist_years.contains_key(&p.uri) {
                        self.v.artist_years.insert(p.uri.clone(), None);
                        self.jobs.artist_year(p.uri.clone(), p.release_count);
                    }
                    let mut images: Vec<ImageSet> = p.gallery.clone();
                    if images.is_empty() {
                        if !p.header_art.sources.is_empty() {
                            images.push(p.header_art.clone());
                        } else {
                            images.push(p.art.clone());
                        }
                    }
                    let count = images.len().max(1);
                    if let Some(target) = m.pending.take() {
                        m.gallery = target % count;
                    }
                    m.gallery %= count;
                    let now = ui.ctx.time;
                    let ease = if reduce {
                        1.
                    } else {
                        stage::phase(now, m.at, 0.26)
                    };
                    if ease < 1. {
                        ui.ctx.request_repaint();
                    }
                    let old_idx = if m.dir > 0. {
                        (m.gallery + count - 1) % count
                    } else {
                        (m.gallery + 1) % count
                    };
                    let saved = ui.clip;
                    if ease < 1. && count > 1 {
                        ui.clip = saved.intersect(img_area);
                        let prev = ui.opacity;
                        ui.opacity = prev * (1. - ease);
                        self.cover_plain(
                            ui,
                            img_area.translate(vec2(-m.dir * 52. * ease, 0.)),
                            &images[old_idx],
                            Icon::User,
                        );
                        ui.opacity = prev * ease;
                        self.cover_plain(
                            ui,
                            img_area.translate(vec2(m.dir * 52. * (1. - ease), 0.)),
                            &images[m.gallery],
                            Icon::User,
                        );
                        ui.opacity = prev;
                    } else {
                        self.cover_plain(ui, img_area, &images[m.gallery], Icon::User);
                    }
                    ui.clip = saved;
                } else {
                    spinner(ui, img_area.center(), t);
                    ui.clip = full;
                }
                ui.clip = full;
                if let Some(p) = artist {
                    // Gallery arrows — dark glass capsules; hidden at the ends
                    // and animated in/out as neighbouring screenshots exist.
                    let count = p.gallery.len().max(1);
                    if count > 1 {
                        let current = m.pending.unwrap_or(m.gallery).min(count - 1);
                        let available = [current > 0, current + 1 < count];
                        for (i, ic, side, x) in [
                            (0usize, Icon::ChevronLeft, img_area.left() + 30., -1f32),
                            (1, Icon::ChevronRight, img_area.right() - 30., 1f32),
                        ] {
                            let live = available[i];
                            let vis = ui
                                .ctx
                                .animate_bool(
                                    ui.make_id(("artist-gallery-arrow", i)),
                                    live,
                                    Tuning::new(0.20, 1.0),
                                )
                                .clamp(0., 1.);
                            if live || (vis > 0.01 && vis < 0.999) {
                                ui.ctx.request_repaint();
                            }
                            if vis <= 0.01 {
                                continue;
                            }
                            let center = vec2(side + x * 10. * (1. - vis), img_area.center().y);
                            let b = Rect::from_center_size(
                                center,
                                Vec2::splat(42. * (0.72 + 0.28 * vis)),
                            );
                            let (mut r, mut gel) = (None, None);
                            if live {
                                let (resp, _) = hit(
                                    ui,
                                    ("artist-gallery", i),
                                    b,
                                    if i == 0 {
                                        tr("Previous photo")
                                    } else {
                                        tr("Next photo")
                                    },
                                );
                                gel = Some(PressEffect::update(ui.ctx, &resp, vis));
                                r = Some(resp);
                            }
                            let base_opacity = ui.opacity;
                            ui.opacity = base_opacity * vis;
                            let (b, scale) = gel.as_ref().map_or((b, 1.), |g| (g.rect, g.scale));
                            let mut glass = Glass::new(b, Corner::Capsule, ui.ctx.theme.thick);
                            ui.ctx.prepare_glass(ui.make_id(("artist-gallery-glass", i)), &mut glass, false);
                            if let Some(gel) = &gel {
                                gel.apply(&mut glass)
                            }
                            let mut p = ui.painter();
                            p.glass(&glass);
                            p.icon(b.center(), 19. * scale, ic, WHITE);
                            drop(p);
                            ui.opacity = base_opacity;
                            if r.is_some_and(|r| r.clicked()) && !closing {
                                let n = current as i32 + if i == 0 { -1 } else { 1 };
                                if n >= 0 && (n as usize) < count {
                                    m.pending = Some(n as usize);
                                    m.dir = if i == 0 { -1. } else { 1. };
                                    m.at = ui.ctx.time;
                                }
                            }
                        }
                    }
                }
                // Details body with a clear gap under the gallery.
                let body_top = img_area.bottom() + 20.;
                let body = rect(
                    full.left() + 26.,
                    body_top,
                    full.width() - 52.,
                    (full.bottom() - body_top - 18.).max(80.),
                );
                ui.in_rect(("artist-modal-body", &m.uri), body, |ui| {
                    ScrollArea::new()
                        .id("artist-modal-scroll")
                        .fade(6., 20.)
                        .show(ui, |ui| {
                            let w = ui.available_width();
                            ui.spacing = 0.;
                            if let Some(p) = artist {
                                let year = self
                                    .v
                                    .artist_years
                                    .get(&p.uri)
                                    .and_then(|y| *y)
                                    .or(p.early_year);
                                if w >= 620. {
                                    let left_w = 188.;
                                    let gap = 26.;
                                    let right_w = w - left_w - gap;
                                    let (layer, id, clip, mask, opacity, surface) =
                                        (ui.layer, ui.id, ui.clip, ui.mask, ui.opacity, ui.surface);
                                    let top = ui.next_pos().y;
                                    let mut lui = Ui::new(
                                        ui.ctx,
                                        layer,
                                        id.with("artist-modal-left"),
                                        rect(ui.max_rect.min.x, top, left_w, 4000.),
                                    );
                                    lui.clip = clip;
                                    lui.mask = mask;
                                    lui.opacity = opacity;
                                    lui.surface = surface;
                                    self.modal_left(&mut lui, p, left_w);
                                    let left_h = lui.used().height();
                                    let mut rui = Ui::new(
                                        ui.ctx,
                                        layer,
                                        id.with("artist-modal-right"),
                                        rect(ui.max_rect.min.x + left_w + gap, top, right_w, 4000.),
                                    );
                                    rui.clip = clip;
                                    rui.mask = mask;
                                    rui.opacity = opacity;
                                    rui.surface = surface;
                                    if let Some(u) = self.modal_bio(&mut rui, p, right_w, year) {
                                        if !closing {
                                            nav = Some(u);
                                        }
                                    }
                                    let right_h = rui.used().height();
                                    ui.allocate(vec2(w, left_h.max(right_h) + 8.));
                                } else {
                                    if let Some(u) = self.modal_bio(ui, p, w, year) {
                                        if !closing {
                                            nav = Some(u);
                                        }
                                    }
                                    ui.space(18.);
                                    self.modal_left(ui, p, w);
                                }
                            } else if let Some(why) = self.errors.get(&Route::item(&m.uri)).copied() {
                                lower(ui);
                                if state(
                                    ui,
                                    Icon::WifiOff,
                                    tr("Couldn’t open this page"),
                                    why,
                                    Some((tr("Try again"), Icon::Refresh)),
                                ) {
                                    let r = Route::item(&m.uri);
                                    self.errors.remove(&r);
                                    self.reload(r);
                                }
                            } else if !self.loading.contains_key(&Route::item(&m.uri)) {
                                self.ensure(&Route::item(&m.uri));
                                spinner(ui, ui.available().center(), t);
                            } else {
                                spinner(ui, ui.available().center(), t);
                            }
                        });
                });
            });
        if let Some(uri) = nav {
            self.v.artist_modal = None;
            self.v.pane = Pane::None;
            self.v.expanded = false;
            self.open(ctx, &uri);
        } else {
            if close && m.closing_at.is_none() {
                m.closing_at = Some(now);
            }
            self.v.artist_modal = Some(m);
        }
    }
}
