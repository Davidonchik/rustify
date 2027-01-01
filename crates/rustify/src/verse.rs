//! The drawer and the stage share the playback timeline and highlight settings.
use super::*;
use rust_glass::{
    text::TextLayout,
    animation::Spring,
    widgets::scroll::{restore_scroll_offset, scroll_to},
};
use rustify_core::readings::{self, LineReading};
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use sung::{look_of, looks, rest, rows, Row};

/// Kana above the words, in em of the line.
const RUBY: f32 = 0.42;
/// Part of the panel on the right that stays free below the last line in the Apple Music version. The
/// lyrics cannot be scrolled further than that.
const PANEL_REST: f32 = 0.3;
/// Lines are this much further apart where kana stand between them.
const RUBY_LEADING: f32 = 1.5;

/// The player tells its position 40 times a second, which light that moves over a letter shows.
/// This goes on evenly in between.
fn clock(ui: &mut Ui, pos: u64, playing: bool) -> u64 {
    let (id, time) = (ui.make_id("clock"), ui.ctx.time);
    let ms = match ui.ctx.try_get::<(f64, f64)>(id) {
        Some((ms, at)) if playing => steady(ms, (time - at) * 1000., pos as f64),
        _ => pos as f64,
    };
    ui.ctx.set(id, (ms, time));
    ms as u64
}
/// A covered surface can miss all frames, so a frame number alone does not
/// tell whether the lyrics have just come into view.
fn lyrics_reappeared(last: Option<(u64, f64)>, frame: u64, time: f64, playing: bool) -> bool {
    last.is_none_or(|(f, at)| f.saturating_add(1) < frame || playing && time - at > 0.75)
}

fn steady(shown: f64, passed: f64, told: f64) -> f64 {
    let off = told - shown - passed;
    // After a seek the player waits at one place until that is heard, and so does this.
    if off.abs() > 250. { told } else { (shown + passed + off * 0.12).min(told + 60.).max(shown) }
}

/// Asks for the next frame of words that light up, in `ms` and not before `least`.
pub fn next_light(ctx: &mut Context, ms: u64, least: Duration) {
    match Duration::from_millis(ms).max(least) {
        Duration::ZERO => ctx.request_repaint(),
        wait => ctx.request_repaint_after(wait),
    }
}
impl Desk {
    /// The least time between two frames of them.
    pub fn light_gap(&self) -> Duration {
        if self.extra.eco { Duration::from_millis(33) } else { self.pace.calm() }
    }
}

/// A line with what stands above and below it.
struct Stack {
    main: Rc<TextLayout>,
    /// Where what stands below begins.
    base: f32,
    /// First and last byte, where it goes, and the kana.
    ruby: Vec<(usize, usize, Vec2, Rc<TextLayout>)>,
    /// The words in Latin letters, and below them what they mean.
    under: [Option<Rc<TextLayout>>; 2],
    height: f32,
}
impl Stack {
    fn new(ui: &mut Ui, words: &str, reading: Option<&LineReading>, meaning: Option<&String>, show: [bool; 2], style: &TextStyle) -> Self {
        let size = style.size;
        let kana = reading.map_or(&[][..], |r| if show[0] { &r.ruby } else { &[] });
        let main = ui.layout_text(words, &if kana.is_empty() { *style } else { style.leading(RUBY_LEADING) });
        let small = TextStyle::new(size * RUBY).weight(Weight::Bold);
        let mut ruby = Vec::with_capacity(kana.len());
        for r in kana {
            let Some((a, b)) = main.span(r.start, r.end) else { continue };
            let l = ui.layout_text(&r.text, &small);
            let (_, top, height) = main.caret(r.start);
            ruby.push((r.start, r.end, vec2((a + b - l.size.x) * 0.5, top + height * 0.5 - size * 0.46 - l.size.y), l))
        }
        let below = TextStyle { size: (size * 0.52).max(12.), weight: Weight::Semibold, ..*style };
        let under = [reading.map(|r| &r.roman).filter(|_| show[1]), meaning];
        let under = under.map(|text| text.filter(|t| !t.is_empty()).map(|t| ui.layout_text(t, &below)));
        // The last line has no kana below it that need room.
        let base = main.size.y.max(size) - if ruby.is_empty() { 0. } else { size * 0.24 };
        let height = base + under.iter().flatten().map(|l| l.size.y).sum::<f32>();
        Self { main, base, ruby, under, height }
    }
}

/// Whether a song may be in another language than the app.
fn foreign(l: &lyrics::Lyrics) -> bool {
    let short = |tag: &str| tag.split(['-', '_']).next().unwrap_or(tag).to_ascii_lowercase();
    let own = l.language.as_deref().is_some_and(|language| short(language) == short(i18n::current().tag()));
    !own && l.lines.iter().any(|l| l.words.contains(char::is_alphabetic))
}

/// Three dots that light up one after the other until the singing goes on.
fn dots(ui: &mut Ui, at: Vec2, size: f32, part: f32, shown: f32, dim: Color, still: bool) {
    let r = size * 0.14;
    for k in 0..3 {
        let x = (part * 3. - k as f32).clamp(0., 1.);
        let hop = if still { 0. } else { (x * std::f32::consts::PI).sin() };
        let c = at + vec2((k as f32 - 1.) * size * 0.46, -hop * size * 0.14);
        let r = r * (1. + hop * 0.22) * shown;
        ui.painter().fill(Rect::from_center_size(c, Vec2::splat(r * 2.)), r, dim.lerp(WHITE, x * x * (3. - 2. * x)).fade(shown))
    }
}

/// A quiet switch below the lyrics.
fn chip(ui: &mut Ui, key: &str, a: Rect, label: &str, on: bool) -> bool {
    let (r, h) = hit(ui, key, a, label);
    let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP).clamp(0., 1.);
    let gel = PressEffect::update(ui.ctx, &r, 1.);
    let corner = button_corner(gel.rect.height());
    let mut p = ui.painter();
    p.fill(gel.rect, corner, Color::white(0.08 + 0.07 * h + 0.17 * t));
    touch_light(&mut p, &gel, corner, 0.2);
    button_words(ui, a.expand2(vec2(4., 0.)), &gel, label, None, 12., Weight::Semibold, Color::white(0.62 + 0.38 * h.max(t)));
    r.clicked()
}

impl Desk {
    /// How the lines of a song are read, once that is worked out.
    fn readings(&mut self, uri: &str, l: &lyrics::Lyrics) -> Option<Arc<Vec<LineReading>>> {
        let (furigana, latin) = readings::wanted(l.lines.iter().map(|l| l.words.as_str()));
        if !(furigana && !self.extra.no_furigana || latin && self.extra.lyric_latin) {
            return None;
        }
        if let Some(found) = self.v.readings.get(uri) {
            return found.clone();
        }
        if self.v.readings.len() >= 60 {
            self.v.readings.clear()
        }
        self.v.readings.insert(uri.to_owned(), None);
        self.jobs.readings(uri.to_owned(), l.lines.iter().map(|l| l.words.clone()).collect());
        None
    }
    /// What the lines of a song mean, once Google has said that. It is asked only if somebody wants to know.
    fn meanings(&mut self, l: &lyrics::Lyrics) -> Option<Arc<Vec<String>>> {
        if !self.extra.lyric_translated || !foreign(l) {
            return None;
        }
        let mut words = std::hash::DefaultHasher::new();
        l.lines.iter().for_each(|l| l.words.hash(&mut words));
        let key = (words.finish(), i18n::current());
        if let Some(found) = self.v.meanings.get(&key) {
            return found.clone();
        }
        if self.v.meanings.len() >= 60 {
            self.v.meanings.clear()
        }
        self.v.meanings.insert(key, None);
        self.jobs.meanings(key, l.lines.iter().map(|l| l.words.clone()).collect());
        None
    }
    /// Who wrote the lyrics down and translated them, and how they can be read.
    fn verse_foot(&mut self, ui: &mut Ui, a: Rect, l: &lyrics::Lyrics, meanings: Option<&[String]>, flat: bool) {
        let provider = l.provider_display_name.as_deref().or(l.provider.as_deref()).unwrap_or(tr("Lyrics"));
        let both = format!("{provider} · Google Translate");
        let (furigana, latin) = readings::wanted(l.lines.iter().map(|l| l.words.as_str()));
        let chips = [
            (furigana, tr("Furigana"), &mut self.extra.no_furigana, false),
            (latin, tr("Romanization"), &mut self.extra.lyric_latin, true),
            (foreign(l), tr("Translation"), &mut self.extra.lyric_translated, true),
        ];
        let chips: Vec<_> = chips.into_iter().filter(|c| c.0).map(|c| (c.1, ui.ctx.measure(c.1, 12., Weight::Semibold).x, c.2, c.3)).collect();
        let (count, words) = (chips.len() as f32, chips.iter().map(|c| c.1).sum::<f32>());
        // In a narrow panel the words get closer to the edges of their chips, and then smaller.
        let room = a.width() - 6. * (count - 1.).max(0.);
        let edges = ((room - words) / count.max(1.)).clamp(12., 20.);
        let scale = ((room - edges * count) / words.max(1.)).min(1.);
        let taken = a.width() - room + words * scale + edges * count;
        let (size, color) = if flat { (13., Color::white(0.7)) } else { (12., MUTED) };
        let mut gap = if chips.is_empty() { 0. } else { 6. };
        let [short, long] = [provider, &both].map(|name| ui.ctx.measure(name, size, Weight::Medium).x + 2.);
        let room = a.width() - taken - gap - 12.;
        // Google has its place before it is asked, so no button moves away when somebody presses it.
        let google = foreign(l) && long <= room;
        let mut wide = if google { long } else { short };
        if wide > room {
            // Two letters of the name say nothing.
            (wide, gap) = if room > 48. { (room, gap) } else { (0., 0.) }
        }
        let mut x = if flat { 6. } else { (a.width() - wide - gap - taken) * 0.5 };
        let translated = google && meanings.is_some_and(|m| m.iter().any(|m| !m.is_empty()));
        let (name, own) = if translated { (&both[..], long) } else { (provider, short.min(wide)) };
        if wide > 0. {
            text(ui, sub(a, if flat { x } else { x + wide - own }, 0., own, a.height()), name, size, Weight::Medium, color)
        }
        x = if flat { a.width() - taken } else { x + wide + gap };
        let mut pressed = false;
        for (label, words, flag, on) in chips {
            let w = words * scale + edges;
            if chip(ui, label, sub(a, x, a.height() * 0.5 - 12., w, 24.), label, *flag == on) {
                *flag ^= true;
                pressed = true
            }
            x += w + 6.
        }
        if pressed {
            // What Google did not answer is asked for again.
            self.v.meanings.retain(|_, m| m.as_ref().is_none_or(|m| !m.is_empty()));
            self.save()
        }
    }
    pub fn verse(&mut self, ui: &mut Ui, a: Rect, song: &Track, pos: u64, big: bool) {
        self.verse_in(ui, a, song, pos, big, None)
    }
    /// The preview starts with the current line. The expandable Apple Music card centers it
    /// and supports seeking when open.
    pub fn verse_card(&mut self, ui: &mut Ui, a: Rect, song: &Track, pos: u64, open: bool) {
        self.verse_in(ui, a, song, pos, false, Some(open))
    }
    fn verse_in(&mut self, ui: &mut Ui, a: Rect, song: &Track, pos: u64, big: bool, card: Option<bool>) {
        let key = Route::Lyrics(song.uri.clone());
        if song.uri.starts_with("spotify:track:") {
            self.ensure(&key)
        }
        let page = self.pages.get(&key).cloned();
        let Some(Page::Lyrics(l)) = page.as_deref() else {
            if self.loading.contains_key(&key) {
                spinner(ui, a.center(), 1.);
                return;
            }
            if css::apple() {
                return Self::no_lyrics_apple(ui, a);
            }
            center(ui, a, tr("Lyrics unavailable"), 21., Weight::Bold, WHITE);
            if song.uri.starts_with("spotify:track:")
                && pill(
                    ui,
                    "retry",
                    Rect::from_center_size(a.center() + vec2(0., 54.), vec2(112., 36.)),
                    tr("Retry"),
                    Some(Icon::Refresh),
                    false,
                )
            {
                self.reload(key)
            }
            return;
        };
        let found = self.readings(&song.uri, l);
        let meanings = self.meanings(l);
        let show = [!self.extra.no_furigana, self.extra.lyric_latin];
        let synced = l.sync_type != "UNSYNCED";
        let playing = self.audio.is_playing();
        let width = a.width().min(1380.);
        // Something that slides in is a fraction of a point wider in one frame than in the next. The lines
        // must not be laid out anew for that.
        let wide_id = ui.make_id(("verse-width", big, card.is_some()));
        let laid_width = ui.ctx.try_get::<f32>(wide_id).filter(|w| (w - width).abs() < 1.).unwrap_or(width);
        ui.ctx.set(wide_id, laid_width);
        // Left aligned on the color of the cover, and what is sung stays white.
        let flat = big && css::spotify();
        let preview = card.is_some() && !css::apple();
        // Large and on the left, everything but the line that is sung faint.
        let music = big && css::apple();
        // Black text needs a cover that is bright enough, and the big player is dark at the bottom.
        let dark = self.v.expanded || css::see_through() || self.cover_color(Some((&song.art, song.color))).luma() < 0.36;
        let size = if flat {
            (laid_width * 0.034).clamp(24., 48.)
        } else if music {
            (laid_width * 0.062).clamp(26., 46.)
        } else if big {
            (laid_width * 0.045).clamp(29., 64.)
        } else if card.is_some() && !preview {
            18.
        } else {
            20.
        } * [0.85, 1., 1.16][self.extra.lyric_size.min(2)];
        let centered = big && !flat && !music;
        // How far down the line that is sung stands.
        let full = a.height() - if card.is_some() { 0. } else { 34. };
        let panel = css::apple() && !big;
        let focus = if preview { 0. } else if card.is_some() { 0.5 } else if music { 0.36 } else if panel { 0.3 } else { 0.5 };
        let wrap = if preview { (laid_width - 12.) / 1.065 } else { laid_width * if big { 0.83 } else { 0.90 } };
        let style = TextStyle::new(size).weight(Weight::Bold).wrap(wrap).align(if centered {
            TextAlign::Center
        } else if l.is_rtl {
            TextAlign::Right
        } else {
            TextAlign::Left
        });
        let small_style = TextStyle { size: size * 0.72, weight: Weight::Semibold, ..style };
        let b = rect(a.center().x - width * 0.5, a.top(), width, full);
        let paper = card.map(|_| self.cover_color(Some((&song.art, song.color))).lerp(Color::WHITE, 0.72));
        let done = ui.in_rect(("verse", &song.uri, big, card.is_some()), b, |ui| {
            let now = clock(ui, pos, playing).saturating_add_signed(self.extra.offset as i64);
            let source = (Arc::as_ptr(page.as_ref().unwrap()) as usize, found.as_ref().map_or(0, |r| Arc::as_ptr(r) as usize), meanings.as_ref().map_or(0, |m| Arc::as_ptr(m) as usize));
            let metric = ui.make_id(("metric", wrap.to_bits(), size.to_bits(), source, show, song.duration_ms));
            // What moves is kept apart from that, so it goes on when the lines are laid out anew.
            let id = ui.make_id(("motion", source.0));
            let frame = ui.ctx.frame;
            // The song went on while the lines were not shown. They come at their place, instead of going there
            // while the panel or the player around them still moves.
            let time = ui.ctx.time;
            let previous: Option<(u64, f64)> = ui.ctx.try_get(id.with("last-drawn"));
            let new_view = previous.is_none_or(|(f, _)| f.saturating_add(1) < frame);
            let fresh = lyrics_reappeared(previous, frame, time, playing);
            ui.ctx.set(id.with("last-drawn"), (frame, time));
            let pad = size * if preview { 0.58 } else { 0.78 };
            let voice_gap = size * 0.24;
            let reading = |i: usize| found.as_ref().and_then(|r| r.get(i));
            let meaning = |i: usize| meanings.as_ref().and_then(|m| m.get(i));
            // The rows and how high they are while they are shown.
            let laid: Rc<Vec<(Row, f32)>> = ui.ctx.try_get(metric).unwrap_or_else(|| {
                let height = |r: &Row| match r.line {
                    Some(i) => {
                        let mut h = Stack::new(ui, &l.lines[i].words, reading(i), meaning(i), show, &style).height;
                        for (j, _) in &r.also {
                            h += voice_gap + Stack::new(ui, &l.lines[*j].words, reading(*j), meaning(*j), show, &small_style).height;
                        }
                        h
                    }
                    None => size * 1.28,
                };
                let heights: Vec<f32> = rows(l, song.duration_ms).iter().map(height).collect();
                let v = Rc::new(rows(l, song.duration_ms).into_iter().zip(heights).map(|(r, h)| (r, h + pad)).collect::<Vec<_>>());
                ui.ctx.set(metric, v.clone());
                v
            });
            if laid.is_empty() {
                return false;
            }
            let active = if synced { laid.partition_point(|r| r.0.from <= now).checked_sub(1) } else { None };
            let fade = (b.height() * 0.22).min(size * 2.7);
            // Dots take no room before and after their time.
            let height = |n: usize| if laid[n].0.line.is_some() || active == Some(n) { laid[n].1 } else { 0. };
            let (lead, tail) = if synced { (if css::apple() { fade * 0.3 } else { (b.height() - size - pad).max(0.) * focus }, (b.height() - laid.last().unwrap().1).max(0.) * (1. - focus)) } else { (0., 0.) };
            // The preview can move even the last line to the top. The expandable card
            // leaves room for its button instead.
            let (lead, tail) = if preview { (0., b.height()) } else if card.is_some() { (0., 46.) } else { (lead, if panel { b.height() * PANEL_REST } else { tail }) };
            let manual = ui.make_id("manual");
            if card.is_none() && ui.ctx.input.scroll.y != 0. && ui.pointer_in(b) {
                ui.ctx.set(manual, ui.ctx.time + 3.)
            }
            // Lyrics that come into sight are at their line already and have it lit. Only one that
            // comes next rolls and lights up.
            if fresh {
                // A slow frame while the user is scrolling is not proof the
                // view was hidden. Keep their short manual-scroll grace period.
                if new_view || ui.ctx.try_get::<f64>(manual).is_none_or(|at| at <= time) {
                    ui.ctx.set(manual, 0f64);
                }
                for n in 0..laid.len() {
                    ui.ctx.set(id.with(("focus", n)), Spring::new((active == Some(n)) as u8 as f32))
                }
            }
            let resume = ui.ctx.try_get::<f64>(manual).unwrap_or(0.);
            let n = active.unwrap_or(0);
            // The line and the layout it was scrolled to.
            let last = ui.ctx.try_get::<(usize, Id)>(id.with("last")).filter(|l| !fresh && l.1 == metric).map(|l| l.0);
            // While a card grows the line goes along with its middle.
            let grown = card.is_some() && ui.ctx.try_get::<f32>(id.with("height")).is_some_and(|h| h != b.height());
            ui.ctx.set(id.with("height"), b.height());
            let follow = synced && ui.ctx.time >= resume && (last != Some(n) || resume > 0. || grown);
            if follow {
                let y = (lead + (0..n).map(height).sum::<f32>() + (height(n) - b.height()) * focus).max(0.);
                // The last lines light up where they are.
                let end = lead + (0..laid.len()).map(height).sum::<f32>() + tail - b.height();
                let y = if panel { y.min(end.max(0.)) } else { y };
                if last.is_none() || grown {
                    restore_scroll_offset(ui, "lines", vec2(0., y));
                    ui.ctx.request_repaint()
                } else {
                    scroll_to(ui, "lines", vec2(0., y))
                }
                ui.ctx.set(id.with("last"), (n, metric));
                ui.ctx.set(manual, 0f64)
            }
            let mode = if preview || self.extra.reduce { LyricMode::Line } else { self.extra.lyric_mode };
            let tint = song.color.map(Color::hex).unwrap_or(accent_color()).lerp(WHITE, 0.80);
            let mut next = laid.get(active.map_or(0, |n| n + 1)).map(|r| r.0.from.saturating_sub(now).max(1));
            let mut wake = |ms: u64| next = Some(next.map_or(ms, |n| n.min(ms)));
            // Two bars next to each other, that of the page and one here, are one too many.
            let above = if card.is_some() { 6. } else if css::apple() { fade * 0.5 } else { fade };
            let below = if preview { 28. } else if card.is_some() { 44. } else { fade };
            ScrollArea::new().id("lines").speed(motion::speed(Move::Lyrics)).bars(!css::apple() && card.is_none()).height(b.height()).fade(above, below).show(ui, |ui| {
                ui.spacing = 0.;
                ui.space(lead);
                for (n, (line, full)) in laid.iter().enumerate() {
                    let on = active == Some(n);
                    let lit = ui.ctx.animate_bool(id.with(("focus", n)), on, motion::tune(Move::Lyrics, Tuning::new(0.42, 0.86))).clamp(0., 1.);
                    let r = row(ui, if line.line.is_some() { *full } else { full * lit });
                    if !ui.clip.intersects(&r) {
                        continue;
                    }
                    let distance = ((r.center().y - b.center().y) / b.height()).abs();
                    let shade = |sung: bool, h: f32| {
                        if !synced {
                            WHITE
                        } else if css::apple() {
                            Color::white((0.36 - distance * 0.34).clamp(0.12, 0.36) + 0.2 * h)
                        } else if flat {
                            match (sung, dark) {
                                (true, _) => Color::white(if css::see_through() { 0.8 } else { 0.7 }),
                                (_, true) => Color::white(if css::see_through() { 0.5 } else { 0.42 }),
                                _ => Color::black(0.62),
                            }
                            .lerp(WHITE, h)
                        } else {
                            tint.fade((0.43 - distance * 0.78).clamp(0.16, 0.43)).lerp(WHITE, h * 0.24)
                        }
                    };
                    // Lines grow from here.
                    let origin = vec2(
                        if centered {
                            b.center().x
                        } else if l.is_rtl {
                            b.right() - 8.
                        } else {
                            b.left() + 6.
                        },
                        r.center().y,
                    );
                    let Some(i) = line.line else {
                        if lit > 0.02 {
                            let side = if centered { 0. } else if l.is_rtl { -0.6 } else { 0.6 };
                            let part = now.saturating_sub(line.from) as f32 / (line.until - line.from).max(1) as f32;
                            dots(ui, origin + vec2(side * size, 0.), size, part, lit, shade(false, 0.), self.extra.reduce);
                            if on {
                                wake(if self.extra.reduce { 100 } else { 0 })
                            }
                        }
                        continue;
                    };
                    let voices = std::iter::once((i, &line.words, &style))
                        .chain(line.also.iter().map(|(j, words)| (*j, words, &small_style)));
                    let mut voice_y = r.top() + pad * 0.5;
                    for (j, vwords, vstyle) in voices {
                        let text = &l.lines[j].words;
                        let stack = Stack::new(ui, text, reading(j), meaning(j), show, vstyle);
                        let Stack { main, base, ruby, under, height } = stack;
                        let vr = rect(r.left(), voice_y, r.width(), height);
                        voice_y += height + voice_gap;
                        let (pressed, h) = if card == Some(false) {
                            (false, 0.)
                        } else {
                            let (r, h) = hit(ui, j, vr, text);
                            (r.clicked(), h)
                        };
                        if pressed && synced {
                            self.seek_active(l.lines[j].start_ms.saturating_add_signed(-(self.extra.offset as i64)));
                            ui.ctx.set(manual, 0.01f64)
                        }
                        let distance = ((vr.center().y - b.center().y) / b.height()).abs();
                        let shade = |sung: bool, h: f32| {
                            if let Some(paper) = paper {
                                if preview {
                                    return paper.fade(if synced && active.is_some() && !on { 0.55 } else { 1. });
                                }
                                paper.fade(if sung { 0.4 } else if synced && active.is_some() { 0.9 } else { 1. }).lerp(WHITE, h * 0.5)
                            } else if !synced {
                                WHITE
                            } else if css::apple() {
                                Color::white((0.36 - distance * 0.34).clamp(0.12, 0.36) + 0.2 * h)
                            } else if flat {
                                match (sung, dark) {
                                    (true, _) => Color::white(if css::see_through() { 0.8 } else { 0.7 }),
                                    (_, true) => Color::white(if css::see_through() { 0.5 } else { 0.42 }),
                                    _ => Color::black(0.62),
                                }
                                .lerp(WHITE, h)
                            } else {
                                tint.fade((0.43 - distance * 0.78).clamp(0.16, 0.43)).lerp(WHITE, h * 0.24)
                            }
                        };
                        let origin = vec2(origin.x, vr.center().y);
                        let left = |x: &TextLayout| origin.x - x.size.x * if centered { 0.5 } else if l.is_rtl { 1. } else { 0. };
                        let at = vec2(left(&main), vr.center().y - height * 0.5);
                        let scale = 1. + if self.extra.reduce { 0. } else { lit * if flat { 0.07 } else if big { 0.12 } else { 0.065 } };
                        let dim = shade(active.is_some_and(|x| n < x), h);
                        let bright = if preview { dim } else { dim.lerp(WHITE, if on { 1. } else { lit.max(if flat { 0. } else { h * 0.5 }) }) };
                        // The last letters settle while the next line begins.
                        if synced && mode != LyricMode::Line && (on || lit > 0.01) {
                            let mut looks = looks(vwords, text, &main, now, l.is_rtl, mode == LyricMode::Word);
                            if !on {
                                for l in &mut looks {
                                    (l.1.lift, l.1.grow) = (l.1.lift * lit, l.1.grow * lit)
                                }
                            }
                            ui.painter().text_sung(at, &main, [dim, bright], scale, origin, |byte| look_of(&looks, byte));
                            for (start, end, to, kana) in &ruby {
                                // Kana go with the kanji they stand over.
                                let word = &text[*start..*end];
                                let count = word.chars().count();
                                let below = |byte: usize| {
                                    let x = kana.span(byte, byte + 1).map_or(0., |s| (s.0 + s.1) * 0.5 / kana.size.x.max(1.));
                                    let n = ((x * count as f32) as usize).min(count - 1);
                                    start + word.char_indices().nth(n).map_or(0, |c| c.0)
                                };
                                ui.painter().text_sung(at + *to, kana, [dim, bright], scale, origin, |byte| look_of(&looks, below(byte)).beside(to.x, RUBY))
                            }
                            if let Some(ms) = rest(vwords, now).filter(|_| on) {
                                wake(ms)
                            }
                        } else {
                            ui.painter().text_scaled(at, &main, bright, scale, origin);
                            for (_, _, to, kana) in &ruby {
                                ui.painter().text_scaled(at + *to, kana, bright, scale, origin)
                            }
                        }
                        let mut y = at.y + base;
                        for l in under.iter().flatten() {
                            ui.painter().text_scaled(vec2(left(l), y), l, dim.lerp(WHITE, lit).fade(0.72), scale, origin);
                            y += l.size.y
                        }
                    }
                }
                ui.space(tail);
            });
            if let Some(ms) = next.filter(|_| synced && playing) {
                next_light(ui.ctx, ms, self.light_gap())
            }
            true
        });
        if !done {
            center(ui, a, tr("Instrumental"), 22., Weight::Bold, MUTED);
            return;
        }
        if card.is_some() {
            return;
        }
        self.verse_foot(ui, rect(b.left(), a.top() + full + 6., width, 26.), l, meanings.as_ref().map(|m| &m[..]), flat || css::apple())
    }
}

#[test]
fn lyrics_catch_up_after_a_compositor_stops_drawing() {
    assert!(lyrics_reappeared(None, 1, 0., true));
    assert!(!lyrics_reappeared(Some((2, 1.)), 3, 1.13, true));
    assert!(lyrics_reappeared(Some((2, 1.)), 3, 6., true));
    assert!(lyrics_reappeared(Some((2, 1.)), 4, 1.13, true));
    assert!(!lyrics_reappeared(Some((2, 1.)), 3, 6., false));
}

#[test]
fn visible_unfocused_lyrics_still_request_the_next_frame() {
    use rust_glass::input::Event;
    let mut ctx = Context::new();
    for (time, focused) in [(1., true), (2., false)] {
        ctx.begin_frame(vec2(100., 100.), 1., time, &[Event::Focus(focused)]);
        next_light(&mut ctx, 35, Duration::from_millis(16));
        let at = ctx.repaint_deadline().expect("lyrics ask for a frame");
        assert!(((at - time) * 1000. - 35.).abs() < 0.1);
        ctx.end_frame();
    }
}

#[test]
fn the_clock_runs_evenly_and_jumps_with_a_seek() {
    // Told every 25 ms, shown every 7.
    let (mut shown, mut steps) = (1000f64, Vec::new());
    for n in 1..200 {
        let told = 1000. + ((n * 7) / 25 * 25) as f64;
        let next = steady(shown, 7., told);
        steps.push(next - shown);
        shown = next
    }
    assert!((shown - 2393.).abs() < 25., "{shown}");
    assert!(steps[20..].iter().all(|s| (4. ..10.).contains(s)), "{steps:?}");
    assert_eq!(steady(5000., 7., 90_000.), 90_000.);
    assert_eq!(steady(5000., 7., 4900.), 5000., "never backwards for a little");
}

#[test]
#[ignore = "requires a graphics adapter"]
fn render_lyric_progress() {
    struct Demo;
    impl App for Demo {
        fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
            let a = ctx.screen;
            ctx.background().fill(a, 0., Color::hex(0x191927));
            region(ctx, "steps", a, |ui| {
                let line = lyrics::LyricLine { words: "Rustify".into(), ..Default::default() };
                let words = sung::words(&line, 1000);
                let layout = ui.layout_text(&line.words, &TextStyle::new(44.).weight(Weight::Bold));
                for (i, ms) in [0, 250, 500, 2000].into_iter().enumerate() {
                    let p = vec2(236., 92. + 65. * i as f32);
                    let looks = looks(&words, &line.words, &layout, ms, false, false);
                    ui.painter().text_sung(p - layout.size * 0.5, &layout, [WHITE.fade(0.39), WHITE], 1., p, |byte| look_of(&looks, byte));
                }
            });
        }
    }
    let mut host = rust_glass::headless::Headless::new(472, 340, 1.).unwrap();
    host.settle(&mut Demo, 0.5);
    let frame = host.pixels();
    if let Some(path) = std::env::var_os("RUSTIFY_TEST_PREVIEW") {
        image::save_buffer(path, &frame, 472, 340, image::ColorType::Rgba8).unwrap();
    }
    let light = |y: usize| {
        frame[472 * 4 * y..472 * 4 * (y + 60)]
            .chunks_exact(4)
            .map(|p| p[0] as u64)
            .sum::<u64>()
    };
    assert!(light(62) < light(127) && light(127) < light(192) && light(192) < light(257));
}
