//! The drawer and the stage share the playback timeline and highlight settings.
use super::*;
use rust_glass::{
    text::TextLayout,
    animation::Spring,
    widgets::scroll::{restore_scroll_offset, scroll_to},
};
use rustify_core::readings::{self, LineReading};
use std::rc::Rc;
use sung::{look_of, looks, marks_backing, rest, rows, sides, Row, Side};

/// Kana above the words, in em of the line.
const RUBY: f32 = 0.42;
/// Part of the panel on the right that stays free below the last line in the Apple Music version. The
/// lyrics cannot be scrolled further than that.
const PANEL_REST: f32 = 0.3;
/// Lines are this much further apart where kana stand between them.
const RUBY_LEADING: f32 = 1.5;
/// Backing vocals against the line they are under, in size and in how much of it shows, as in Isle.
pub const BACKING_SIZE: f32 = 13. / 18.;
pub const BACKING_ALPHA: f32 = 0.7;
/// The two singers of a duet stand side by side where each gets this many em, else one below the other.
const COLUMN_EM: f32 = 9.;

/// The voices of a row from the top: each line with its backing vocals under it.
pub fn voices(row: &Row) -> impl Iterator<Item = (usize, bool, &[sung::Word])> {
    let lead = row.line.map(|i| (i, &row.words));
    lead.into_iter().chain(row.also.iter().map(|(j, w)| (*j, w))).flat_map(move |(j, words)| {
        let back = row.backing.iter().find(|b| b.0 == j).map(|b| (j, true, b.1.as_slice()));
        std::iter::once((j, false, words.as_slice())).chain(back)
    })
}
pub fn voice_text(l: &lyrics::Lyrics, line: usize, backing: bool) -> &str {
    match &l.lines[line].background {
        Some(back) if backing => &back.words,
        _ if backing => "",
        _ => &l.lines[line].words,
    }
}
/// Where each voice stands below the top of its row, and how high they are together. Every voice is
/// its column, height and how far it is shown.
pub fn stack_voices(voices: impl Iterator<Item = (usize, f32, f32)>, gap: f32) -> (Vec<f32>, f32) {
    let mut ends = [0f32; 3];
    let tops = voices
        .map(|(column, height, shown)| {
            let end = &mut ends[column];
            if *end > 0. {
                *end += gap * shown
            }
            let top = *end;
            *end += height * shown;
            top
        })
        .collect();
    (tops, ends.into_iter().fold(0., f32::max))
}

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

/// Every line, then the backing vocals of those that have them.
fn all_words(l: &lyrics::Lyrics) -> impl Iterator<Item = &str> + Clone {
    l.lines.iter().map(|l| l.words.as_str()).chain(l.lines.iter().filter_map(|l| l.background.as_ref()).map(|b| b.words.as_str()))
}

/// A line with what stands above and below it.
struct Stack {
    main: Rc<TextLayout>,
    /// Where what stands below begins.
    base: f32,
    /// First and last byte, where it goes, and the kana.
    ruby: Vec<(usize, usize, Vec2, Rc<TextLayout>)>,
    latin: Option<Rc<TextLayout>>,
    height: f32,
}
impl Stack {
    fn new(ui: &mut Ui, words: &str, reading: Option<&LineReading>, show: [bool; 2], style: &TextStyle) -> Self {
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
        let latin = reading.filter(|r| show[1] && !r.roman.is_empty()).map(|r| ui.layout_text(&r.roman, &below));
        // The last line has no kana below it that need room.
        let base = main.size.y.max(size) - if ruby.is_empty() { 0. } else { size * 0.24 };
        let height = base + latin.as_ref().map_or(0., |l| l.size.y);
        Self { main, base, ruby, latin, height }
    }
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
        let (furigana, latin) = readings::wanted(all_words(l));
        if !(furigana && !self.extra.no_furigana || latin && self.extra.lyric_latin) {
            return None;
        }
        // Not for lyrics that may still be replaced.
        if self.loading.contains_key(&Route::Lyrics(uri.to_owned())) {
            return None;
        }
        if let Some(found) = self.v.readings.get(uri) {
            return found.clone();
        }
        if self.v.readings.len() >= 60 {
            self.v.readings.clear()
        }
        self.v.readings.insert(uri.to_owned(), None);
        self.jobs.readings(uri.to_owned(), all_words(l).map(str::to_owned).collect());
        None
    }
    /// Who wrote the lyrics down, and how they can be read.
    fn verse_foot(&mut self, ui: &mut Ui, a: Rect, l: &lyrics::Lyrics, flat: bool) {
        let provider = l.provider_display_name.as_deref().or(l.provider.as_deref()).unwrap_or(tr("Lyrics"));
        let (furigana, latin) = readings::wanted(all_words(l));
        let chips = [(furigana, tr("Furigana"), &mut self.extra.no_furigana, false), (latin, tr("Romanization"), &mut self.extra.lyric_latin, true)];
        let chips: Vec<_> = chips.into_iter().filter(|c| c.0).map(|c| (c.1, ui.ctx.measure(c.1, 12., Weight::Semibold).x + 20., c.2, c.3)).collect();
        let taken = chips.iter().map(|c| c.1 + 6.).sum::<f32>();
        let (size, color) = if flat { (13., Color::white(0.7)) } else { (12., MUTED) };
        let wide = (ui.ctx.measure(provider, size, Weight::Medium).x + 2.).min((a.width() - taken - 12.).max(0.));
        let mut x = if flat { 6. } else { (a.width() - wide - taken) * 0.5 };
        text(ui, sub(a, x, 0., wide, a.height()), provider, size, Weight::Medium, color);
        x = if flat { a.width() - taken } else { x + wide };
        let mut pressed = false;
        for (label, w, flag, on) in chips {
            if chip(ui, label, sub(a, x + 6., a.height() * 0.5 - 12., w, 24.), label, *flag == on) {
                *flag ^= true;
                pressed = true
            }
            x += w + 6.
        }
        if pressed {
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
            let source = (Arc::as_ptr(page.as_ref().unwrap()) as usize, found.as_ref().map_or(0, |r| Arc::as_ptr(r) as usize));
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
            // Backing vocals are read after all the lines, see `all_words`.
            let reading_of = |j: usize, backing: bool| {
                reading(if backing { l.lines.len() + l.lines[..j].iter().filter(|x| x.background.is_some()).count() } else { j })
            };
            let side = sides(l);
            let duet = side.iter().any(|s| *s != Side::Full);
            // How much the line that is sung grows.
            let grow = if self.extra.reduce { 0. } else if flat { 0.07 } else if big { 0.12 } else { 0.065 };
            let gap = size * 0.9;
            let column = (wrap - gap) * 0.5 / (1. + grow);
            let columns = duet && column >= size * COLUMN_EM;
            // The edges the two singers keep to.
            let (edge_l, edge_r) = if centered { (b.center().x - wrap * 0.5, b.center().x + wrap * 0.5) } else { (b.left() + 6., b.right() - 8.) };
            // Whether a voice of a duet stands on the right.
            let on_right = |j: usize| (side[j] != Side::Full).then(|| (side[j] == Side::Right) != l.is_rtl);
            let column_of = |j: usize| match on_right(j) {
                Some(right) if columns => 1 + right as usize,
                _ => 0,
            };
            // A second voice is smaller, unless it is the other singer of a duet.
            let style_of = |j: usize, backing: bool, lead: bool| {
                let base = if backing {
                    TextStyle { size: size * BACKING_SIZE, ..style }
                } else if lead || side[j] != Side::Full {
                    style
                } else {
                    small_style
                };
                match on_right(j) {
                    Some(right) => base.wrap(if columns { column } else { wrap }).align(if right { TextAlign::Right } else { TextAlign::Left }),
                    None => base,
                }
            };
            // The rows and how high their voices are.
            let laid: Rc<Vec<(Row, Vec<f32>)>> = ui.ctx.try_get(metric).unwrap_or_else(|| {
                let v: Vec<(Row, Vec<f32>)> = rows(l, song.duration_ms)
                    .into_iter()
                    .map(|r| {
                        let heights = voices(&r)
                            .map(|(j, backing, _)| {
                                let words = voice_text(l, j, backing);
                                // A line that is only backing vocals takes no room of its own.
                                if words.is_empty() && !backing && l.lines[j].background.is_some() {
                                    return 0.;
                                }
                                Stack::new(ui, words, reading_of(j, backing), show, &style_of(j, backing, r.line == Some(j))).height
                            })
                            .collect();
                        (r, heights)
                    })
                    .collect();
                let v = Rc::new(v);
                ui.ctx.set(metric, v.clone());
                v
            });
            if laid.is_empty() {
                return false;
            }
            let active = if synced { laid.partition_point(|r| r.0.from <= now).checked_sub(1) } else { None };
            let fade = (b.height() * 0.22).min(size * 2.7);
            // Backing vocals come in when their line does.
            let begun = |j: usize| !synced || now >= l.lines[j].start_ms;
            // Where backing vocals are marked, a line can be sung on past the beginning of the next one.
            let marked = marks_backing(l);
            let still = |n: usize| synced && marked && active.is_some_and(|a| n < a && a - n <= 4) && laid[n].0.sung_until() > now;
            let stack = |n: usize, shown: &dyn Fn(usize, bool) -> f32| {
                let (row, heights) = &laid[n];
                stack_voices(voices(row).zip(heights).map(|((j, backing, _), h)| (column_of(j), *h, shown(j, backing))), voice_gap)
            };
            // How high a row is once everything in it has come.
            let full_height = |n: usize| match laid[n].0.line {
                Some(_) => stack(n, &|j, backing| if !backing || begun(j) { 1. } else { 0. }).1 + pad,
                None => size * 1.28 + pad,
            };
            // Dots take no room before and after their time.
            let height = |n: usize| if laid[n].0.line.is_some() || active == Some(n) { full_height(n) } else { 0. };
            let (lead, tail) = if synced { (if css::apple() { fade * 0.3 } else { (b.height() - size - pad).max(0.) * focus }, (b.height() - full_height(laid.len() - 1)).max(0.) * (1. - focus)) } else { (0., 0.) };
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
                    ui.ctx.set(id.with(("focus", n)), Spring::new((active == Some(n) || still(n)) as u8 as f32));
                    for (j, _) in &laid[n].0.backing {
                        ui.ctx.set(id.with(("back", *j)), Spring::new(begun(*j) as u8 as f32))
                    }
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
            let worded = l.has_word_timing();
            let tint = song.color.map(Color::hex).unwrap_or(accent_color()).lerp(WHITE, 0.80);
            let mut next = laid.get(active.map_or(0, |n| n + 1)).map(|r| r.0.from.saturating_sub(now).max(1));
            let mut wake = |ms: u64| next = Some(next.map_or(ms, |n| n.min(ms)));
            // Two bars next to each other, that of the page and one here, are one too many.
            let above = if card.is_some() { 6. } else if css::apple() { fade * 0.5 } else { fade };
            let below = if preview { 28. } else if card.is_some() { 44. } else { fade };
            ScrollArea::new().id("lines").speed(motion::speed(Move::Lyrics)).bars(!css::apple() && card.is_none()).height(b.height()).fade(above, below).show(ui, |ui| {
                ui.spacing = 0.;
                ui.space(lead);
                for (n, (line, _)) in laid.iter().enumerate() {
                    let on = active == Some(n) || still(n);
                    let lit = ui.ctx.animate_bool(id.with(("focus", n)), on, motion::tune(Move::Lyrics, Tuning::new(0.42, 0.86))).clamp(0., 1.);
                    // Backing vocals open the row as they come.
                    let opened: Vec<(usize, f32)> = line
                        .backing
                        .iter()
                        .map(|(j, _)| (*j, ui.ctx.animate_bool(id.with(("back", *j)), begun(*j), motion::tune(Move::Lyrics, Tuning::new(0.42, 0.86))).clamp(0., 1.)))
                        .collect();
                    let shown = |j: usize, backing: bool| if backing { opened.iter().find(|o| o.0 == j).map_or(0., |o| o.1) } else { 1. };
                    let (tops, high) = if line.line.is_some() { stack(n, &shown) } else { (Vec::new(), 0.) };
                    let r = row(ui, if line.line.is_some() { high + pad } else { (size * 1.28 + pad) * lit });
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
                    for ((j, backing, vwords), top) in voices(line).zip(tops) {
                        let text = voice_text(l, j, backing);
                        let reveal = shown(j, backing);
                        if on && !begun(j) {
                            wake(l.lines[j].start_ms - now)
                        }
                        if reveal <= 0.01 || text.is_empty() {
                            continue;
                        }
                        let vstyle = style_of(j, backing, j == i);
                        let stack = Stack::new(ui, text, reading_of(j, backing), show, &vstyle);
                        let Stack { main, base, ruby, latin, height } = stack;
                        let right = on_right(j);
                        let (left_edge, width) = match column_of(j) {
                            1 => (edge_l, (edge_r - edge_l - gap) * 0.5),
                            2 => ((edge_l + edge_r + gap) * 0.5, (edge_r - edge_l - gap) * 0.5),
                            _ => (r.left(), r.width()),
                        };
                        let vr = rect(left_edge, r.top() + pad * 0.5 + top, width, height * reveal);
                        let (pressed, h) = if card == Some(false) {
                            (false, 0.)
                        } else {
                            let (r, h) = if backing { hit(ui, ("backing", j), vr, text) } else { hit(ui, j, vr, text) };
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
                        // Each singer's lines grow from the edge they keep to.
                        let origin = vec2(right.map_or(origin.x, |right| if right { edge_r } else { edge_l }), vr.top() + height * 0.5);
                        let anchor = right.map_or(if centered { 0.5 } else if l.is_rtl { 1. } else { 0. }, |right| right as u8 as f32);
                        let left = |x: &TextLayout| origin.x - x.size.x * anchor;
                        let at = vec2(left(&main), vr.top());
                        let scale = 1. + lit * grow;
                        let dim = shade(active.is_some_and(|x| n < x), h);
                        let bright = if preview { dim } else { dim.lerp(WHITE, if on { 1. } else { lit.max(if flat { 0. } else { h * 0.5 }) }) };
                        // The other singer of a duet has not begun yet.
                        let bright = if duet && on && !backing && !begun(j) { dim } else { bright };
                        let alpha = if backing { BACKING_ALPHA * reveal } else { 1. };
                        let (dim, bright) = (dim.fade(alpha), bright.fade(alpha));
                        // The last letters settle while the next line begins.
                        let mode = match &l.lines[j].background {
                            Some(back) if backing => mode.for_line(back, worded),
                            _ => mode.for_line(&l.lines[j], worded),
                        };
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
                        if let Some(l) = &latin {
                            ui.painter().text_scaled(vec2(left(l), at.y + base), l, dim.lerp(WHITE.fade(alpha), lit).fade(0.72), scale, origin)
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
        self.verse_foot(ui, rect(b.left(), a.top() + full + 6., width, 26.), l, flat || css::apple())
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
