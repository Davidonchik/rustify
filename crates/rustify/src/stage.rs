//! The big player, and what the inspector says about the song.
use super::*;
use changes::Change;
use menus::Menu;
use rust_glass::geometry::{lerp, smoothstep};
use std::sync::atomic::Ordering;
/// Height of the title and controls next to the big cover.
const DECK: f32 = 256.;
/// How the cover and the controls make room for the lyrics.
const ROOM: Tuning = Tuning::new(0.46, 1.);
#[derive(Default)]
pub struct Stage {
    /// 1 shows the lyrics next to the cover.
    pub mode: usize,
    /// Direction the listener skipped in, until the next track arrives.
    requested: i8,
    /// Where the player is once nothing around it moves, and the size of the window at that time.
    rest: (Rect, Vec2),
    /// The song of the lyrics, whether they are there, where, in which window, and since when.
    words: Option<(String, bool, Rect, Vec2, f64)>,
}
/// The big player below its first line, the room between its columns, and whether there is only one.
fn columns(a: Rect) -> (Rect, f32, bool) {
    let b = Rect { min: a.min + vec2(0., 52.), max: a.max - vec2(0., 12.) };
    (b, if b.width() < 760. { 28. } else { 48. }, b.width() < 560.)
}
/// Width of the column with the cover next to the lyrics.
fn cover_column(w: f32) -> f32 {
    (w * 0.36).clamp(256., 400.)
}
/// Where the lyrics are. Without room for both they take the place of the cover.
fn lyrics_place(a: Rect) -> Rect {
    let (b, gap, narrow) = columns(a);
    if narrow {
        return sub(b, 0., 0., b.width(), b.height() - DECK - 16.);
    }
    let x = cover_column(b.width()) + gap;
    sub(b, x, 0., b.width() - x, b.height())
}
pub(crate) fn phase(time: f64, start: f64, duration: f64) -> f32 {
    let x = ((time - start) / duration).clamp(0., 1.) as f32;
    1. - (1. - x).powi(3) * (1. + 3. * x)
}
impl Desk {
    pub fn skip(&mut self, step: i8) {
        self.v.winter.shake(if step < 0 { winter::Control::Previous } else { winter::Control::Next });
        self.v.stage.requested = step;
        if let Some(id) = self.remote_target().map(str::to_owned) {
            self.v.remote_ab.clear();
            self.connect.skip(&id, step);
        } else if step < 0 {
            self.player.previous()
        } else {
            self.player.next()
        }
    }
    pub fn show_mode(&mut self, mode: usize) {
        self.v.stage.mode = mode;
        if self.v.pane == Pane::Lyrics {
            self.v.pane = Pane::None
        }
    }
    pub fn track_transition(&mut self, ctx: &Context, next: &PlayerState) {
        if let Some(media) = &self.media {
            let step = media.direction.swap(0, Ordering::Relaxed);
            if step != 0 {
                self.v.stage.requested = step
            }
        }
        if self.audio.now_playing.as_ref().map(|t| &t.uri)
            != next.now_playing.as_ref().map(|t| &t.uri)
        {
            let sign = if self.v.stage.requested < 0 { -1. } else { 1. };
            self.v.stage.requested = 0;
            self.v.bar_old = self.audio.now_playing.clone();
            self.v.bar_old_format = self.audio.format_label.clone();
            self.v.bar_sign = sign;
            self.v.bar_since = ctx.time;
            self.v.seek = None
        } else if self.audio.position_ms > 2000 && next.position_ms < 500 {
            self.v.stage.requested = 0
        }
    }
    /// The big player: cover with its title and controls right beside it. Mode 1 adds the lyrics.
    /// `rest` is `area` once nothing around it moves any more.
    pub fn stage(&mut self, ctx: &mut Context, area: Rect, rest: Rect, t: f32) {
        let playing = self.audio.now_playing.clone();
        let words = self.v.stage.mode == 1 && playing.is_some();
        // What nobody has seen yet has nowhere to come from.
        let id = Id::new("stage-words");
        if t < 0.05 {
            ctx.set(id, Spring::new(words as u8 as f32))
        }
        let sung = ctx.animate_bool(id, words, ROOM).clamp(0., 1.);
        // While it closes, the lyrics stay where they were, unless the window changes too.
        if self.v.expanded || self.v.stage.rest.1 != ctx.screen.size() {
            self.v.stage.rest = (rest, ctx.screen.size())
        }
        match &playing {
            Some(song) if sung > 0. => self.stage_words(ctx, song, t * smoothstep(0.45, 1., sung)),
            _ => self.v.stage.words = None,
        }
        // By whole pixels, or icons and letters would tremble against each other.
        let ppp = ctx.pixels_per_point;
        let whole = move |v: Vec2| vec2((v.x * ppp).round(), (v.y * ppp).round()) / ppp;
        region(ctx, "stage", area.translate(whole(vec2(0., 12. * (1. - t)))), |ui| {
            ui.opacity = t;
            let a = ui.available();
            if icon(ui, "down", sub(a, 0., 0., 40., 40.), Icon::ChevronDown, tr("Close player"), false) {
                self.v.expanded = false;
                self.v.fullscreen = false
            }
            // The bar that has it otherwise is gone by now.
            if t > 0.5 && !css::spotify() && !self.v.fullscreen {
                self.dj_button(ui, sub(a, a.width() - 40., 0., 40., 40.))
            }
            let (label, uri) = (self.audio.context_label.clone(), self.audio.context_uri.clone());
            if !label.is_empty() && link_text_ex(ui, "from", sub(a, 48., 0., a.width() - 96., 40.), &self.source_line(), 14., Weight::Medium, MUTED).0 && !uri.is_empty() {
                self.v.expanded = false;
                self.open(ui.ctx, &uri)
            }
            let (b, gap, narrow) = columns(a);
            let (w, h) = (b.width(), b.height());
            // The cover above the controls, in a column of this width.
            let column = |col: f32, x: f32| {
                let z = col.min(h - DECK - 24.).max(80.);
                let top = (h - z - 24. - DECK) * 0.5;
                (sub(b, x * (col - z), top, z, z), sub(b, 0., top + z + 8., col, DECK))
            };
            let col = cover_column(w);
            let (art, deck) = if narrow {
                column(w, 0.5)
            } else {
                let z = (w * 0.46).min(h - 24.).min(640.);
                let deck = (w - z - gap).min(440.);
                let x = (w - z - gap - deck) * 0.5;
                // Most titles take one of the two lines, so the middle of the deck lies lower.
                (sub(b, x, (h - z) * 0.5, z, z), sub(b, x + z + gap, (h - DECK) * 0.5 - 16., deck, DECK))
            };
            let (small, low) = if narrow {
                let deck = w.min(480.);
                (art, sub(b, (w - deck) * 0.5, h - DECK, deck, DECK))
            } else {
                column(col, 0.)
            };
            // The controls go down first and then below the cover, so they never cross it.
            let (first, then) = (smoothstep(0., 0.6, sung), smoothstep(0.3, 1., sung));
            let art = art.lerp(&small, first);
            let at = whole(vec2(lerp(deck.left(), low.left(), then), lerp(deck.top(), low.top(), first)));
            let deck = Rect::from_min_size(at, vec2(lerp(deck.width(), low.width(), then), DECK));
            let gone = if narrow { first } else { 0. };
            if gone < 0.999 {
                ui.opacity = t * (1. - gone);
                self.stage_art(ui, art)
            }
            ui.opacity = t;
            self.deck(ui, deck)
        });
    }
    /// The lyrics of the big player. They have nothing to do with how the rest of it moves: they are
    /// in their place from the start, and only come into sight.
    fn stage_words(&mut self, ctx: &mut Context, song: &Track, shown: f32) {
        let rest = self.v.stage.rest.0;
        let place = lyrics_place(rest).snap(ctx.pixels_per_point);
        let there = self.pages.contains_key(&Route::Lyrics(song.uri.clone()));
        let (time, window) = (ctx.time, ctx.screen.size());
        let since = match &self.v.stage.words {
            // Another song or another place. They follow a window that is being resized.
            Some((uri, was, at, size, since)) => if *uri != song.uri || *was != there || *at != place && *size == window { time } else { *since },
            None => f64::NEG_INFINITY,
        };
        self.v.stage.words = Some((song.uri.clone(), there, place, window, since));
        let fresh = if self.extra.reduce { 1. } else { ((time - since) / 0.26).clamp(0., 1.) as f32 };
        if fresh < 1. {
            ctx.request_repaint()
        }
        let shown = shown * smoothstep(0., 1., fresh);
        let big = columns(rest).0.width() >= 760.;
        let pos = self.audio.position_ms;
        region(ctx, "stage-words", place, |ui| {
            if shown > 0.001 {
                ui.opacity = shown;
                self.verse(ui, place, song, pos, big)
            } else {
                // Loaded and laid out before they are needed.
                ui.hidden(|ui| self.verse(ui, place, song, pos, big))
            }
        })
    }
    /// Whether the current song has a Canvas loaded and switched on.
    pub fn canvas_ready(&self) -> bool {
        self.extra.canvas
            && !self.movie.frames.is_empty()
            && self.audio.now_playing.as_ref().is_some_and(|t| t.uri == self.movie.uri)
    }
    /// The Canvas of the current track when it has one and it is wanted, otherwise its cover.
    pub fn now_art(&mut self, ui: &mut Ui, a: Rect) {
        if self.canvas_ready() {
            self.movie.draw(ui, a, cover_radius(a.width()), self.audio.is_playing())
        } else {
            self.now_cover(ui, a)
        }
    }
    /// The artwork of the big player: a press plays or pauses.
    fn stage_art(&mut self, ui: &mut Ui, a: Rect) {
        self.now_art(ui, a);
        let r = hit(ui, "art", a, if self.audio.is_on() { tr("Pause") } else { tr("Play") }).0;
        if r.clicked() {
            self.toggle()
        } else if r.secondary_clicked {
            self.song_menu(ui.ctx)
        }
    }
    /// Title, artists, seek line, transport and tools, `DECK` high.
    fn deck(&mut self, ui: &mut Ui, a: Rect) {
        let w = a.width();
        let song = self.audio.now_playing.clone();
        let name = song.as_ref().map_or(tr("Nothing playing"), |t| {
            if t.title.is_empty() {
                tr("Untitled")
            } else {
                item_title(&t.uri, &t.title)
            }
        });
        let joins = song.as_ref().is_some_and(|t| self.can_join(t));
        let size = lerp(22., 28., ((w - 320.) / 80.).clamp(0., 1.)).round();
        let l = clamp(ui, name, size, Weight::Bold, w - if joins { 86. } else { 48. }, 2);
        // The title grows upwards, so everything under it stays put.
        ui.painter().text(vec2(a.left(), (a.top() + 72. - l.size.y).round()), &l, WHITE);
        let low = sub(a, 0., 76., w, 24.);
        if let Some(t) = &song {
            let about = sub(a, 0., 0., w, 100.);
            self.v.right_targets.push((about, Menu::track(t.clone(), None)));
            let low = if t.explicit {
                explicit_badge(ui, sub(low, 0., 0., 17., low.height()));
                sub(low, 24., 0., (low.width() - 24.).max(0.), low.height())
            } else {
                low
            };
            let menu = self.artist_line(ui, ui.make_id("stage-by"), low, t, 16.);
            if !menu
                && ui.ctx.input.secondary_clicked
                && ui.ctx.input.pointer.is_some_and(|p| about.contains(p))
                && !self.updater.visible()
                && self.v.artist_modal.is_none()
                && self.v.credits.is_none()
                && !self.dj.open
                && self.v.menu.is_none()
            {
                self.song_menu(ui.ctx)
            }
            self.heart(ui, "stage-like", sub(a, w - 38., 36., 38., 38.), t, 1.);
            self.join_button(ui, "stage-join", sub(a, w - 76., 36., 38., 38.), t)
        } else {
            text(ui, low, tr("Press play for Liked Songs"), 16., Weight::Regular, MUTED)
        }
        if song.as_ref().is_some_and(|t| t.narration.is_some()) {
            self.v.seek = None;
        } else {
            self.progress(ui, sub(a, -4., 112., w + 8., 32.));
        }
        self.transport(ui, vec2(a.center().x, a.top() + 176.), (w / 400.).clamp(0.72, 1.1));
        let y = 220.;
        self.volume(ui, sub(a, -6., y + 1., (w - 128.).min(170.), 34.));
        let words = self.v.stage.mode == 1;
        if icon(ui, "stage-words", sub(a, w - 108., y, 36., 36.), Icon::Lyrics, tr("Lyrics"), words) {
            self.show_mode(if words { 0 } else { 1 })
        }
        if icon(ui, "stage-next", sub(a, w - 72., y, 36., 36.), Icon::MusicQueue, tr("Queue"), self.v.pane == Pane::Queue) {
            self.flip(Pane::Queue)
        }
        self.more_button(ui, sub(a, w - 36., y, 36., 36.), true)
    }
    /// Song details on the Apple Music sheet.
    pub fn details(&mut self, ui: &mut Ui) {
        let Some(song) = self.audio.now_playing.clone() else {
            state(ui, Icon::Music, tr("Nothing playing"), tr("Details appear when a song plays"), None);
            return;
        };
        let lead = song.artists.iter().find(|a| a.uri.starts_with("spotify:artist:")).map(|a| Route::item(&a.uri));
        if let Some(r) = &lead {
            self.ensure(r)
        }
        let canvas = self.canvas_ready();
        panel_scroll(ui).id("about").fade(8., 22.).show(ui, |ui| {
            ui.spacing = 0.;
            let w = ui.available_width();
            if canvas {
                self.details_canvas(ui, &song, w);
            } else {
                let a = row(ui, w);
                self.now_art(ui, a);
                if hit(ui, "show", a, tr("Expand player")).0.clicked() {
                    self.expand_player()
                }
                ui.space(16.);
                let tools = if self.can_join(&song) { 74. } else { 40. };
                let l = clamp(ui, if song.title.is_empty() { tr("Untitled") } else { &song.title }, 20., Weight::Bold, w - tools, 2);
                let a = row(ui, l.size.y);
                ui.painter().text(a.min, &l, WHITE);
                self.heart(ui, "like", sub(a, w - 34., a.height() * 0.5 - 17., 34., 34.), &song, 1.);
                self.join_button(ui, "join", sub(a, w - 68., a.height() * 0.5 - 17., 34., 34.), &song);
                let a = row(ui, 24.);
                let a = if song.explicit {
                    explicit_badge(ui, sub(a, 0., 0., 17., a.height()));
                    sub(a, 24., 0., (a.width() - 24.).max(0.), a.height())
                } else {
                    a
                };
                self.artist_line(ui, ui.make_id("by"), a, &song, 14.);
            }
            if let Some(Page::Artist(p)) = lead.and_then(|r| self.pages.get(&r).cloned()).as_deref() {
                self.about(ui, p)
            }
            if song.artists.len() > 1 || song.uri.starts_with("spotify:track:") {
                ui.space(24.);
                self.people(ui, &song)
            }
            ui.space(12.)
        })
    }
    /// The video fills the cover, with the title and artists over it.
    fn details_canvas(&mut self, ui: &mut Ui, song: &Track, w: f32) {
        let a = row(ui, w);
        let radius = cover_radius(w);
        self.movie.draw(ui, a, radius, self.audio.is_playing());
        let low = rect(a.left(), a.top() + a.height() * 0.42, a.width(), a.height() * 0.58);
        let mask = ui.painter().add_mask(a, Corner::Radius(radius), false, Default::default());
        ui.painter().with_mask(mask, |p| p.gradient(low, 0., Color::black(0.), Color::black(0.78), vec2(0., 1.)));
        if hit(ui, "show", a, tr("Expand player")).0.clicked() {
            self.expand_player()
        }
        let inner = 14.;
        let heart = 34.;
        let tools = if self.can_join(song) { 2. * heart } else { heart };
        let title = if song.title.is_empty() { tr("Untitled") } else { item_title(&song.uri, &song.title) };
        let l = clamp(ui, title, 20., Weight::Bold, (w - 2. * inner - tools - 6.).max(48.), 2);
        let (x, right) = (a.left() + inner, a.right() - inner);
        let artist_y = a.bottom() - inner - 22.;
        let top = artist_y - l.size.y - 3.;
        let heart_at = rect(right - heart, top + 4., heart, heart);
        on_color(ui, |ui| {
            ui.painter().text(vec2(x.round(), top.round()), &l, WHITE);
            let row = rect(x, artist_y, right - x, 22.);
            let row = if song.explicit {
                let pad = explicit_badge(ui, sub(row, 0., 0., 17., row.height()));
                sub(row, pad, 0., (row.width() - pad).max(0.), row.height())
            } else {
                row
            };
            self.artist_line(ui, ui.make_id("by"), row, song, 14.);
            self.heart(ui, "like", heart_at, song, 1.);
            self.join_button(ui, "join", heart_at.translate(vec2(-heart, 0.)), song);
        });
    }
    fn about(&mut self, ui: &mut Ui, p: &ArtistPage) {
        ui.space(24.);
        section_title(ui, tr("About the artist"));
        ui.space(8.);
        let w = ui.available_width();
        let on = self.saved(&p.uri);
        let label = if on { tr("Following|done") } else { tr("Follow") };
        let follow = ui.ctx.measure(label, 13., Weight::Semibold).x + 26.;
        // The button goes below when the name needs its place.
        let below = ui.ctx.measure(&p.name, 16., Weight::Semibold).x + 1. > w - 76. - follow;
        let b = row(ui, if below { 92. } else { 56. });
        let pic = sub(b, 0., 0., 56., 56.);
        self.cover(ui, pic, &p.art, true, Icon::User);
        let name = sub(b, 68., 5., if below { w - 68. } else { w - 76. - follow }, 22.);
        let (open, menu) = link_text_ex(ui, "artist", name, &p.name, 16., Weight::Semibold, WHITE);
        if open {
            self.v.expanded = false;
            self.open(ui.ctx, &p.uri)
        } else if menu {
            self.popup(ui.ctx, Menu::artist(ArtistRef { uri: p.uri.clone(), name: p.name.clone() }))
        }
        let listeners = tf("{count} monthly listeners", &[("count", &format_count(p.monthly_listeners))]);
        text_snug(ui, sub(b, 68., 33., w - 68., 18.), &listeners, 12.5, Weight::Regular, MUTED);
        let follow = if below { sub(b, 68., 60., follow, 30.) } else { sub(b, w - follow, 1., follow, 30.) };
        if chip(ui, "follow", follow, label, 13., false) {
            let item = LibraryItem { name: p.name.clone(), uri: p.uri.clone(), kind: LibraryKind::Artist, art: p.art.clone(), ..Default::default() };
            self.change(ui.ctx, Change::Save(item, !on))
        }
        let bio = strip_html(&p.bio);
        if !bio.is_empty() {
            ui.space(10.);
            let l = clamp(ui, &bio, 13.5, Weight::Regular, w, 4);
            let a = row(ui, l.size.y);
            ui.painter().text(a.min, &l, MUTED)
        }
        let a = row(ui, 26.);
        if link_text_ex(ui, "read", a, tr("Read more"), 13., Weight::Semibold, WHITE).0 {
            self.open_artist_modal(&p.uri, ui.ctx.time)
        }
    }
    pub fn people(&mut self, ui: &mut Ui, song: &Track) {
        let a = row(ui, 32.);
        text(ui, a, tr("Credits"), if css::spotify() { 16. } else { section_size() }, Weight::Bold, WHITE);
        for (n, a) in song.artists.iter().enumerate() {
            let b = row(ui, 44.);
            let name = sub(b, 0., 4., b.width(), 20.);
            if a.uri.is_empty() {
                text(ui, name, &a.name, 14., Weight::Semibold, WHITE)
            } else {
                let (open, menu) = link_text_ex(ui, ("credit", n), name, &a.name, 14., Weight::Semibold, WHITE);
                if open {
                    self.v.expanded = false;
                    self.open(ui.ctx, &a.uri)
                } else if menu {
                    self.popup(ui.ctx, Menu::artist(a.clone()))
                }
            }
            text(ui, sub(b, 0., 24., b.width(), 18.), if n == 0 { tr("Main artist") } else { tr("Featured artist") }, 12.5, Weight::Regular, MUTED)
        }
        if song.uri.starts_with("spotify:track:") {
            let a = row(ui, 26.);
            if link_text_ex(ui, "all-credits", a, tr("All credits"), 13., Weight::Semibold, WHITE).0 {
                self.open_credits(ui.ctx, song.clone())
            }
        }
    }
}
