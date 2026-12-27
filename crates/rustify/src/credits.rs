use super::*;
use artist_modal::{SHEET, SHEET_CORNER, SHEET_PAD, SHEET_PART};
use rust_glass::context::HostCommand;

#[derive(Clone, Default)]
pub struct Modal {
    pub track: Track,
    pub data: Option<TrackCredits>,
    pub error: bool,
    pub opened: f64,
    pub closing: Option<f64>,
}

/// Whether `uri` is one of the artists of the song. Spotify has a page for composers and others too, but
/// mostly there is nothing on it, so in Music only the names of the artists lead anywhere.
pub fn performs(t: &Track, uri: &str) -> bool {
    uri.starts_with("spotify:artist:") && (!css::apple() || t.artists.iter().any(|a| a.uri == uri))
}
impl Desk {
    pub fn open_credits(&mut self, ctx: &mut Context, track: Track) {
        if track.uri.is_empty() {
            return;
        }
        self.v.credits = Some(Modal {
            track: track.clone(),
            opened: ctx.time,
            ..Default::default()
        });
        self.jobs.credits(track.uri.clone());
        ctx.request_repaint();
    }

    pub fn credits_modal(&mut self, ctx: &mut Context) {
        let Some(mut m) = self.v.credits.take() else {
            return;
        };
        let reduce = self.extra.reduce;
        let now = ctx.time;
        let closing = m.closing.is_some();
        let t = if reduce {
            if closing {
                0.
            } else {
                1.
            }
        } else if let Some(closed) = m.closing {
            (1. - stage::phase(now, closed, 0.20)).clamp(0., 1.)
        } else {
            stage::phase(now, m.opened, 0.24)
        };
        if closing && t <= 0.001 {
            return;
        }
        if t < 1. {
            ctx.request_repaint();
        }
        let screen = ctx.screen;
        // As large as the window about an artist there, and as tall as what is in it, once that is known.
        let (w, h) = if css::apple() {
            let most = screen.height() * SHEET_PART;
            (SHEET.min(screen.width() - 32.), ctx.try_get::<f32>(Self::credits_tall(&m)).unwrap_or(260.).min(most))
        } else {
            ((screen.width() - 80.).clamp(480., 680.), (screen.height() - 110.).clamp(420., 640.))
        };
        let area = Rect::from_center_size(screen.center(), vec2(w, h));
        let block = ctx.layer(Id::new("credits-scrim"), Order::Modal);
        ctx.interact(
            Id::new("credits-block"),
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
            p.fill(screen, 0., Color::black(0.44 * t));
        }
        let outside = !closing && ctx.pressed_outside(area);
        let escape = ctx.input.take_key(Key::Escape);
        let mut close = outside || escape;
        let mut retry = false;
        let mut open_uri: Option<String> = None;
        let panel_rect = area.scale_from_center(1. - 0.05 * (1. - t), 1. - 0.05 * (1. - t));
        ctx.clear_focus_list();
        if css::apple() {
            Panel::new(("credits-modal", m.opened.to_bits()), panel_rect).presence(t).order(Order::Popup).padding(0.).corner(SHEET_CORNER).show(ctx, |ui| {
                ui.opacity = t;
                let full = ui.available();
                ScrollArea::new().id("credits-list").fade(48., 48.).show(ui, |ui| {
                    ui.spacing = 0.;
                    let top = ui.next_pos().y;
                    ui.space(54.);
                    (open_uri, retry) = self.credits_text(ui, &m);
                    ui.space(30.);
                    let whole = ui.next_pos().y - top;
                    ui.ctx.set(Self::credits_tall(&m), whole)
                });
                close |= apple::glyph(ui, "credits-close", vec2(full.left() + 29., full.top() + 25.), 16., Icon::Close, tr("Close"), 0.9, false).clicked()
            });
            return self.credits_done(ctx, m, open_uri, retry, close);
        }
        Panel::new(("credits-modal", m.opened.to_bits()), panel_rect)
            .presence(t)
            .order(Order::Popup)
            .padding(24.)
            .corner(30.)
            .show(ctx, |ui| {
                ui.opacity = t;
                let full = ui.available();
                let head = row(ui, 38.);
                text(
                    ui,
                    sub(head, 0., 0., head.width() - 48., 38.),
                    tr("Credits"),
                    23.,
                    Weight::Bold,
                    WHITE,
                );
                if icon(
                    ui,
                    "credits-close",
                    sub(head, head.width() - 38., 0., 38., 38.),
                    Icon::Close,
                    tr("Close"),
                    false,
                ) {
                    close = true;
                }
                let title_row = row(ui, 25.);
                text(ui, title_row, item_title(&m.track.uri, &m.track.title), 16., Weight::Semibold, WHITE);
                let artist_row = row(ui, 22.);
                text(
                    ui,
                    artist_row,
                    i18n::label(&m.track.artist_names),
                    13.5,
                    Weight::Regular,
                    MUTED,
                );
                ui.space(5.);
                if !m.track.uri.starts_with("spotify:track:") {
                    let a = row(ui, 72.);
                    center(
                        ui,
                        a,
                        tr("Credits are available for Spotify tracks."),
                        14.,
                        Weight::Regular,
                        MUTED,
                    );
                    return;
                }
                let Some(data) = m.data.as_ref() else {
                    if m.error {
                        let a = row(ui, 56.);
                        center(
                            ui,
                            a,
                            tr("Credits unavailable"),
                            17.,
                            Weight::Semibold,
                            WHITE,
                        );
                        let r = row(ui, 44.);
                        if pill(
                            ui,
                            "credits-retry",
                            Rect::from_center_size(r.center(), vec2(112., 36.)),
                            tr("Retry"),
                            Some(Icon::Refresh),
                            false,
                        ) {
                            retry = true;
                        }
                        ui.space(8.);
                    } else {
                        spinner(ui, full.center() + vec2(0., 40.), 1.);
                    }
                    return;
                };
                if data.groups.is_empty() {
                    let a = row(ui, 72.);
                    center(
                        ui,
                        a,
                        tr("No credits available"),
                        15.,
                        Weight::Regular,
                        MUTED,
                    );
                    return;
                }
                let list_h = (ui.available_height() - 28.).max(120.);
                ScrollArea::new()
                    .id("credits-list")
                    .height(list_h)
                    .fade(8., 20.)
                    .show(ui, |ui| {
                        ui.spacing = 0.;
                        for (gi, group) in data.groups.iter().enumerate() {
                            ui.space(if gi == 0 { 4. } else { 10. });
                            let gh = row(ui, 24.);
                            text(ui, gh, &group.name, 12.5, Weight::Bold, accent_color());
                            for (pi, person) in group.people.iter().enumerate() {
                                let b = row(ui, 38.);
                                let key = ("credit-row", gi, pi);
                                let clickable = person.uri.as_deref().is_some_and(|u| performs(&m.track, u));
                                let (r, h) = hit(ui, key, b, &person.name);
                                ui.painter().fill(b, 11., Color::white(0.075 * h));
                                let name_color = if clickable {
                                    muted_color().lerp(WHITE, h).lerp(accent_color(), h * 0.45)
                                } else {
                                    WHITE
                                };
                                text(
                                    ui,
                                    sub(b, 12., 0., b.width() * 0.55, 38.),
                                    &person.name,
                                    14.5,
                                    Weight::Semibold,
                                    name_color,
                                );
                                if !person.role.is_empty() {
                                    let rr =
                                        sub(b, b.width() * 0.56, 0., b.width() * 0.44 - 12., 38.);
                                    let l = ui.layout_text(
                                        &person.role,
                                        &TextStyle::new(13.5).weight(Weight::Regular),
                                    );
                                    let x = (rr.right() - l.size.x).max(rr.left());
                                    ui.painter().text(
                                        vec2(x, rr.center().y - l.size.y * 0.5),
                                        &l,
                                        MUTED,
                                    );
                                }
                                if clickable && r.clicked() {
                                    open_uri = person.uri.clone();
                                }
                            }
                        }
                        if !data.sources.is_empty() {
                            ui.space(10.);
                            let s = row(ui, 24.);
                            text(
                                ui,
                                s,
                                &tf(
                                    "Source: {sources}",
                                    &[("sources", &data.sources.join(" · "))],
                                ),
                                12.5,
                                Weight::Regular,
                                FAINT,
                            );
                        }
                    });
            });
        self.credits_done(ctx, m, open_uri, retry, close)
    }
    /// What the window about the credits was asked for in this frame.
    fn credits_done(&mut self, ctx: &mut Context, mut m: Modal, open_uri: Option<String>, retry: bool, mut close: bool) {
        let closing = m.closing.is_some();
        if let Some(uri) = open_uri {
            close = true;
            self.v.expanded = false;
            self.open(ctx, &uri);
        }
        if retry {
            self.jobs.credits(m.track.uri.clone());
            m.data = None;
            m.error = false;
            self.v.credits = Some(m);
            return;
        }
        if close && !closing {
            m.closing = Some(ctx.time);
        }
        self.v.credits = Some(m);
    }
    fn credits_tall(m: &Modal) -> Id {
        Id::new(("credits-tall", &m.track.uri))
    }
    /// The song and who made it, laid out like the facts about an artist. Returns the artist who was
    /// clicked, and whether to ask once more.
    fn credits_text(&mut self, ui: &mut Ui, m: &Modal) -> (Option<String>, bool) {
        let wide = ui.available_width() - 2. * SHEET_PAD;
        let (mut open, mut retry) = (None, false);
        let title = clamp(ui, item_title(&m.track.uri, &m.track.title), 26., Weight::Bold, wide, 2);
        let b = row(ui, title.size.y + 4.);
        ui.painter().text(vec2(b.left() + SHEET_PAD, b.top()), &title, text_color());
        let b = row(ui, 22.);
        text(ui, sub(b, SHEET_PAD, 0., wide, 22.), i18n::label(&m.track.artist_names), 15., Weight::Regular, MUTED);
        ui.space(24.);
        let say = |ui: &mut Ui, s: &str| {
            let b = row(ui, 60.);
            center(ui, b, s, 15., Weight::Regular, MUTED)
        };
        match &m.data {
            _ if !m.track.uri.starts_with("spotify:track:") => say(ui, tr("Credits are available for Spotify tracks.")),
            None if m.error => {
                say(ui, tr("Credits unavailable"));
                let b = row(ui, 40.);
                retry = pill(ui, "credits-retry", Rect::from_center_size(b.center(), vec2(112., 36.)), tr("Retry"), Some(Icon::Refresh), false)
            }
            None => {
                let b = row(ui, 90.);
                spinner(ui, b.center(), 1.)
            }
            Some(data) if data.groups.is_empty() => say(ui, tr("No credits available")),
            Some(data) => {
                for (n, group) in data.groups.iter().enumerate() {
                    let b = row(ui, 32.);
                    text(ui, sub(b, SHEET_PAD, 0., wide, 22.), &group.name, 17., Weight::Bold, WHITE);
                    for (i, (name, roles, uri)) in by_name(&group.people).into_iter().enumerate() {
                        let b = row(ui, 44.);
                        let place = sub(b, SHEET_PAD, 0., wide, 20.);
                        match uri.filter(|u| performs(&m.track, u)) {
                            Some(uri) => {
                                if link_text_ex(ui, ("credit", n, i), place, name, 15., Weight::Medium, WHITE).0 {
                                    open = Some(uri.to_owned())
                                }
                            }
                            None => text(ui, place, name, 15., Weight::Medium, WHITE),
                        }
                        text(ui, sub(b, SHEET_PAD, 19., wide, 18.), &roles, 13., Weight::Regular, MUTED)
                    }
                    ui.space(14.)
                }
                if !data.sources.is_empty() {
                    let line = tf("Source: {sources}", &[("sources", &data.sources.join(" · "))]);
                    let l = ui.layout_text(&line, &TextStyle::new(13.).wrap(wide));
                    let b = row(ui, l.size.y);
                    ui.painter().text(b.min + vec2(SHEET_PAD, 0.), &l, MUTED);
                    ui.space(16.)
                }
                let label = tr("Report error");
                let w = ui.ctx.measure(label, 13., Weight::Semibold).x + 28.;
                let b = row(ui, 32.);
                if chip(ui, "credits-report", sub(b, SHEET_PAD, 0., w.min(wide), 32.), label, 13., false) {
                    ui.ctx.host_commands.push(HostCommand::OpenUrl("https://support.spotify.com/artists/article/song-credits/".into()))
                }
            }
        }
        (open, retry)
    }
}

/// Everybody once with all that they did, in the order they come.
fn by_name(people: &[CreditPerson]) -> Vec<(&str, String, Option<&str>)> {
    let mut out: Vec<(&str, String, Option<&str>)> = Vec::new();
    for p in people {
        match out.iter_mut().find(|o| o.0 == p.name) {
            Some(o) if !p.role.is_empty() => {
                o.1 += if o.1.is_empty() { "" } else { ", " };
                o.1 += &p.role
            }
            Some(_) => (),
            None => out.push((&p.name, p.role.clone(), p.uri.as_deref())),
        }
    }
    out
}
#[test]
fn in_music_only_artists_of_the_song_lead_anywhere() {
    let p = |name: &str, role: &str| CreditPerson { name: name.into(), role: role.into(), uri: Some(format!("spotify:artist:{name}")) };
    let people = [p("a", "Composer"), p("b", "Author"), p("a", "Lyricist")];
    let rows = by_name(&people);
    assert_eq!(rows.iter().map(|r| (r.0, r.1.as_str())).collect::<Vec<_>>(), [("a", "Composer, Lyricist"), ("b", "Author")]);
    let t = Track { artists: vec![ArtistRef { name: "b".into(), uri: "spotify:artist:b".into() }], ..Default::default() };
    css::set_skin(Skin::Apple);
    let in_music = (performs(&t, "spotify:artist:b"), performs(&t, "spotify:artist:a"));
    css::set_skin(Skin::Glass);
    assert!(performs(&t, "spotify:artist:a") && !performs(&t, "spotify:user:a"), "elsewhere everybody does");
    assert_eq!(in_music, (true, false));
}
