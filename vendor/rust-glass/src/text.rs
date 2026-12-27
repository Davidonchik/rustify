//! Text layout. Text uses the interface font of the platform, shaped by
//! cosmic-text. Layouts are cached, so laying out the same text every frame
//! is cheap.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

use cosmic_text::{
    Align as CtAlign, Attrs, Buffer, CacheKey, CacheKeyFlags, Fallback, Family, FontSystem, Metrics,
    PlatformFallback, Shaping, SwashCache, SwashContent, Weight as CtWeight, Wrap, fontdb,
};
use unicode_script::{Script, UnicodeScript};

use crate::geometry::{Vec2, vec2};
use crate::icon::Icon;

pub(crate) const ATLAS_SIZE: u32 = 2048;
/// The glyph atlas grows to this size before it is ever cleared.
pub(crate) const MAX_ATLAS_SIZE: u32 = 4096;
pub(crate) const SPRITE_ATLAS_SIZE: u32 = 1024;

fn is_cyrillic(c: char) -> bool {
    matches!(
        c as u32,
        0x0400..=0x052F | 0x1C80..=0x1C8F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F | 0x1E030..=0x1E08F
    )
}

/// Hebrew, Arabic and the other letters that are read from the right.
fn is_rtl(c: char) -> bool {
    matches!(
        c as u32,
        0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF
    )
}

/// Letters that an interface font for Latin and Cyrillic does not have, and the language they are
/// written in where one letter looks different in several.
type Letters = (Script, &'static str);

/// What draws a part of a text.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Own,
    Cyrillic,
    Other(Letters),
}

/// The language whose forms of the shared Chinese characters fit `text`: kana and Hangul tell it,
/// otherwise the language of the interface does.
fn han_language(text: &str, locale: &str) -> &'static str {
    let has = |all: &[Script]| text.chars().any(|c| all.contains(&c.script()));
    if has(&[Script::Hiragana, Script::Katakana]) {
        return "ja";
    }
    if has(&[Script::Hangul]) {
        return "ko";
    }
    ["ja", "ko", "zh-HK", "zh-TW"].into_iter().find(|l| locale.starts_with(l)).unwrap_or("zh-CN")
}

/// Cuts `text` where another font draws it. Marks and punctuation of other scripts stay with their letters.
fn parts(text: &str, locale: &str) -> Vec<(std::ops::Range<usize>, Part)> {
    let mut han = None;
    let belongs = |c: char| matches!(c as u32, 0x0590..=0x1FFF | 0x2E80..=0xFFEF) && c.script() == Script::Common;
    let mut out: Vec<(std::ops::Range<usize>, Part)> = Vec::new();
    for (i, c) in text.char_indices() {
        let end = i + c.len_utf8();
        let part = if is_cyrillic(c) {
            Part::Cyrillic
        } else if (c as u32) < 0x0370 {
            Part::Own
        } else {
            match c.script() {
                Script::Hiragana | Script::Katakana => Part::Other((Script::Han, "ja")),
                Script::Hangul => Part::Other((Script::Hangul, "ko")),
                Script::Han | Script::Bopomofo => {
                    Part::Other((Script::Han, *han.get_or_insert_with(|| han_language(text, locale))))
                }
                Script::Latin | Script::Unknown => Part::Own,
                Script::Common | Script::Inherited => match out.last() {
                    Some((_, p @ Part::Other(_))) if c.script() == Script::Inherited || belongs(c) => p.clone(),
                    _ => Part::Own,
                },
                script => Part::Other((script, "")),
            }
        };
        match out.last_mut() {
            Some((range, p)) if *p == part => range.end = end,
            Some((range, Part::Own)) if matches!(part, Part::Other(_)) => {
                // An opening bracket goes with what follows it.
                let from = range.start + text[range.clone()].trim_end_matches(belongs).len();
                if from == range.start {
                    out.pop();
                } else {
                    range.end = from;
                }
                out.push((from..end, part));
            }
            _ => out.push((i..end, part)),
        }
    }
    out
}

/// Families for such letters, the best first. The names of all systems are together: only its own are there.
fn families((script, language): Letters, locale: &str) -> Vec<&'static str> {
    let good: &[&str] = match (script, language) {
        (Script::Han, "ja") => &["Yu Gothic UI", "Hiragino Sans", "Noto Sans CJK JP", "Noto Sans JP", "Source Han Sans JP"],
        (Script::Han, "ko") | (Script::Hangul, _) => &["Malgun Gothic", "Apple SD Gothic Neo", "Noto Sans CJK KR", "Noto Sans KR", "NanumGothic"],
        (Script::Han, "zh-HK") => &["Microsoft JhengHei UI", "PingFang HK", "Noto Sans CJK HK", "Noto Sans HK", "Noto Sans CJK TC"],
        (Script::Han, "zh-TW") => &["Microsoft JhengHei UI", "PingFang TC", "Noto Sans CJK TC", "Noto Sans TC"],
        (Script::Han, _) => &["Microsoft YaHei UI", "PingFang SC", "Noto Sans CJK SC", "Noto Sans SC", "WenQuanYi Micro Hei"],
        (Script::Arabic, _) => &["Segoe UI", "Geeza Pro", "Noto Sans Arabic"],
        (Script::Hebrew, _) => &["Segoe UI", "Arial Hebrew", "Noto Sans Hebrew"],
        (Script::Thai, _) => &["Leelawadee UI", "Thonburi", "Noto Sans Thai"],
        (Script::Devanagari, _) => &["Nirmala UI", "Kohinoor Devanagari", "Noto Sans Devanagari"],
        (Script::Greek, _) => &["Segoe UI", "Helvetica Neue", "Noto Sans", "Inter"],
        _ => &[],
    };
    let platform = PlatformFallback;
    let locale = if language.is_empty() { locale } else { language };
    good.iter().chain(platform.script_fallback(script, locale)).chain(platform.common_fallback()).copied().collect()
}

/// Font weight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Weight {
    /// 400.
    #[default]
    Regular,
    /// 500.
    Medium,
    /// 600.
    Semibold,
    /// 700.
    Bold,
    /// 900, for very large titles.
    Black,
}

impl Weight {
    fn value(self) -> u16 {
        match self {
            Weight::Regular => 400,
            Weight::Medium => 500,
            Weight::Semibold => 600,
            Weight::Bold => 700,
            Weight::Black => 900,
        }
    }
}

/// Horizontal alignment of wrapped lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum TextAlign {
    /// Lines start at the left edge.
    #[default]
    Left,
    /// Lines are centered.
    Center,
    /// Lines end at the right edge.
    Right,
}

/// How text is set: size, weight, font and wrapping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    /// Font size in points.
    pub size: f32,
    /// Font weight.
    pub weight: Weight,
    /// Use the monospace font.
    pub mono: bool,
    /// Wrap lines at this width in points. `None` keeps one line.
    pub wrap: Option<f32>,
    /// Alignment of wrapped lines.
    pub align: TextAlign,
    /// Distance between lines, as a multiple of the usual one.
    pub leading: f32,
}

impl TextStyle {
    /// Creates a regular, unwrapped style of `size` points.
    pub fn new(size: f32) -> Self {
        Self { size, weight: Weight::Regular, mono: false, wrap: None, align: TextAlign::Left, leading: 1.0 }
    }
    /// Sets the weight.
    pub fn weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }
    /// Uses the monospace font.
    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }
    /// Wraps lines at `width` points.
    pub fn wrap(mut self, width: f32) -> Self {
        self.wrap = Some(width);
        self
    }
    /// Sets the alignment of wrapped lines.
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }
    /// Moves lines apart by a multiple of their usual distance.
    pub fn leading(mut self, leading: f32) -> Self {
        self.leading = leading;
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Glyph {
    /// UTF-8 start of the shaped cluster, including preceding source lines.
    pub start: usize,
    /// Pen position in points, relative to the layout origin. `y` is the baseline.
    pub pos: Vec2,
    font: fontdb::ID,
    glyph: u16,
    weight: CtWeight,
    flags: CacheKeyFlags,
}

/// What letters that are shaped together take of a line.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Cell {
    /// Byte range in the source text.
    pub start: usize,
    pub end: usize,
    pub left: f32,
    pub right: f32,
    /// Read from right to left.
    pub rtl: bool,
}

impl Cell {
    /// Where the caret is before the letters and after them.
    fn edges(&self) -> (f32, f32) {
        if self.rtl { (self.right, self.left) } else { (self.left, self.right) }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Line {
    pub top: f32,
    pub height: f32,
    /// Byte range in the source text.
    pub start: usize,
    pub end: usize,
    /// In the order of the bytes, which text in two directions does not have on the screen.
    pub cells: Vec<Cell>,
    /// The paragraph starts on the right.
    pub rtl: bool,
}

impl Line {
    fn empty(top: f32, height: f32, at: usize) -> Self {
        Self { top, height, start: at, end: at, cells: Vec::new(), rtl: false }
    }
    /// Where the caret before byte `index` is.
    fn caret(&self, index: usize) -> f32 {
        match self.cells.iter().rev().find(|c| c.start <= index) {
            Some(c) if index >= c.end => c.edges().1,
            Some(c) => c.edges().0,
            None => self.cells.first().map_or(0.0, |c| c.edges().0),
        }
    }
}

/// Text that has been shaped and laid out. Paint it with
/// [`Painter::text`](crate::Painter::text).
#[derive(Clone, Debug)]
pub struct TextLayout {
    /// Size of the laid out text in points.
    pub size: Vec2,
    /// Font size it was laid out at.
    pub font_size: f32,
    pub(crate) glyphs: Vec<Glyph>,
    pub(crate) lines: Vec<Line>,
    #[cfg(feature = "marks")]
    pub(crate) text: Rc<str>,
}

impl TextLayout {
    /// Returns the caret before byte `index` as `(x, top, height)`.
    pub fn caret(&self, index: usize) -> (f32, f32, f32) {
        for (i, l) in self.lines.iter().enumerate() {
            let last = i + 1 == self.lines.len();
            if index <= l.end || last {
                let next_starts_here = !last && self.lines[i + 1].start == index && index == l.end;
                if next_starts_here {
                    continue;
                }
                return (l.caret(index), l.top, l.height);
            }
        }
        (0.0, 0.0, self.font_size * 1.3)
    }

    /// Left and right end of what lies between two bytes, on the line the first of them is on.
    pub fn span(&self, start: usize, end: usize) -> Option<(f32, f32)> {
        let line = self.lines.iter().find(|l| l.start <= start && start < l.end)?;
        let cells = line.cells.iter().filter(|c| (start..end).contains(&c.start));
        cells.fold(None, |found, c| {
            let (a, b) = found.unwrap_or((f32::MAX, f32::MIN));
            Some((a.min(c.left), b.max(c.right)))
        })
    }

    /// What lies between two bytes as (left, right, top, height). A line with text in two directions
    /// can have several pieces.
    pub(crate) fn pieces(&self, start: usize, end: usize) -> Vec<(f32, f32, f32, f32)> {
        let mut out: Vec<(f32, f32, f32, f32)> = Vec::new();
        for l in &self.lines {
            let from = out.len();
            let mut cells: Vec<&Cell> = l.cells.iter().filter(|c| c.start < end && start < c.end).collect();
            cells.sort_by(|a, b| a.left.total_cmp(&b.left));
            for c in cells {
                match out[from..].last_mut() {
                    Some(p) if c.left <= p.1 + 0.5 => p.1 = p.1.max(c.right),
                    _ => out.push((c.left, c.right, l.top, l.height)),
                }
            }
        }
        out
    }

    /// Whether the paragraph around byte `index` starts on the right.
    pub(crate) fn rtl(&self, index: usize) -> bool {
        self.lines.iter().rev().find(|l| l.start <= index).is_some_and(|l| l.rtl)
    }

    /// Returns the byte index closest to `point`.
    pub fn hit(&self, point: Vec2) -> usize {
        let p = point;
        let Some(line) = self.lines.iter().find(|l| p.y < l.top + l.height).or(self.lines.last()) else {
            return 0;
        };
        let distance = |c: &Cell| (c.left - p.x).max(p.x - c.right).max(0.0);
        let Some(c) = line.cells.iter().min_by(|a, b| distance(a).total_cmp(&distance(b))) else {
            return line.start;
        };
        let (before, after) = c.edges();
        if (before - p.x).abs() <= (after - p.x).abs() { c.start } else { c.end }
    }
}

/// Where a rasterized glyph lives in its atlas.
#[derive(Clone, Copy, Debug)]
pub(crate) struct AtlasEntry {
    pub uv: [f32; 4],
    pub offset: Vec2,
    pub size: Vec2,
    pub color: bool,
}

pub(crate) struct AtlasUpload {
    pub color: bool,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

struct Shelf {
    size: u32,
    x: u32,
    y: u32,
    row: u32,
}

impl Shelf {
    fn new(size: u32) -> Self {
        Self { size, x: 1, y: 1, row: 0 }
    }
    fn allocate(&mut self, w: u32, h: u32) -> Option<(u32, u32)> {
        if self.x + w + 1 > self.size {
            self.x = 1;
            self.y += self.row + 1;
            self.row = 0;
        }
        if self.y + h + 1 > self.size || w + 2 > self.size {
            return None;
        }
        let at = (self.x, self.y);
        self.x += w + 1;
        self.row = self.row.max(h);
        Some(at)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Glyph(CacheKey),
    Icon(Icon, u32),
    /// The arrows of shuffle after so many steps.
    Arrows(u32, u32),
}

/// What draws one glyph, see [`TextEngine::faces`].
#[cfg(feature = "marks")]
pub struct Face {
    /// Byte of the text it stands for.
    pub start: usize,
    /// No font has it, so there is only an empty box.
    pub missing: bool,
    /// Name of the font.
    pub family: String,
    /// Its weight. An interface with one that is bold needs bold ones everywhere.
    pub weight: u16,
    /// Upper and lower edge of what is painted, below the top of the text.
    pub ink: Option<(f32, f32)>,
}

/// Lays out text and keeps the fonts. Reach it through
/// [`Context::text`](crate::Context::text).
pub struct TextEngine {
    pub(crate) fonts: FontSystem,
    swash: SwashCache,
    buffer: Buffer,
    /// Layouts by key, with the frame and time they were last used.
    layouts: HashMap<u64, (Rc<TextLayout>, u64, f64)>,
    retention: f64,
    time: f64,
    atlas: HashMap<Key, Option<AtlasEntry>>,
    shelf: Shelf,
    sprite_shelf: Shelf,
    pub(crate) uploads: Vec<AtlasUpload>,
    /// Family name of the interface font. Change it after
    /// [`TextEngine::add_font`] to use your own font.
    pub sans: String,
    /// Family name for Cyrillic runs of the interface font. Empty lets the
    /// platform fallback cover them.
    pub sans_cyrillic: String,
    /// Family name of the display font for big titles (falls back to `sans`).
    pub title: String,
    /// Family name for Cyrillic runs of the display font.
    pub title_cyrillic: String,
    /// Family name of the monospace font.
    pub mono: String,
    /// The interface font has every weight, as the system font of macOS does. Otherwise it is
    /// taken to have only a regular and a bold one.
    all_weights: bool,
    /// Family and weight for letters that the interface font lacks, by the weight asked for.
    others: HashMap<(Letters, u16, bool), Option<(Rc<str>, u16)>>,
    frame: u64,
    full: bool,
    ppp: f32,
    /// Width and height of the glyph atlas in pixels.
    pub(crate) atlas_size: u32,
    /// The atlases were emptied since the renderer last uploaded, so what it
    /// shows from the last frame is no longer valid.
    pub(crate) atlas_reset: bool,
    grown: bool,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    /// Loads the system fonts and picks the interface font of the platform.
    pub fn new() -> Self {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        let has =
            |db: &fontdb::Database, name: &str| db.faces().any(|f| f.families.iter().any(|x| x.0 == name));
        let pick =
            |db: &fontdb::Database, names: &[&str]| names.iter().find(|n| has(db, n)).map(|n| n.to_string());
        // The platform's own interface font, so text matches other native apps.
        let sans = pick(
            &db,
            &[
                "SF Pro Text",
                ".SF NS",
                "Inter",
                "Segoe UI Variable",
                "Segoe UI",
                "Cantarell",
                "Noto Sans",
                "DejaVu Sans",
                "Arial",
            ],
        )
        .unwrap_or_else(|| "sans-serif".into());
        let mono = pick(
            &db,
            &["SF Mono", "Cascadia Mono", "Consolas", "JetBrains Mono", "Menlo", "DejaVu Sans Mono"],
        )
        .unwrap_or_else(|| "monospace".into());
        let mut fonts = FontSystem::new_with_locale_and_db("en-US".into(), db);
        let buffer = Buffer::new(&mut fonts, Metrics::new(16.0, 20.0));
        Self {
            fonts,
            swash: SwashCache::new(),
            buffer,
            layouts: HashMap::new(),
            atlas: HashMap::new(),
            shelf: Shelf::new(ATLAS_SIZE),
            sprite_shelf: Shelf::new(SPRITE_ATLAS_SIZE),
            uploads: Vec::new(),
            title: sans.clone(),
            sans,
            sans_cyrillic: String::new(),
            title_cyrillic: String::new(),
            mono,
            all_weights: false,
            others: HashMap::new(),
            frame: 0,
            full: false,
            ppp: 1.0,
            retention: 30.0,
            time: 0.0,
            atlas_size: ATLAS_SIZE,
            atlas_reset: false,
            grown: false,
        }
    }

    /// Adds a font file. Its family becomes available by name.
    pub fn add_font(&mut self, bytes: Vec<u8>) {
        self.fonts.db_mut().load_font_data(bytes);
        self.others.clear();
        self.layouts.clear();
    }

    /// Sets the language of the interface, such as `ja`, `ko` or `zh-TW`. It
    /// decides which font draws characters that Chinese, Japanese and Korean
    /// share. The default is `en-US`.
    pub fn set_locale(&mut self, locale: &str) {
        if self.fonts.locale() == locale {
            return;
        }
        let empty = FontSystem::new_with_locale_and_db(String::new(), fontdb::Database::new());
        let (_, db) = std::mem::replace(&mut self.fonts, empty).into_locale_and_db();
        self.fonts = FontSystem::new_with_locale_and_db(locale.into(), db);
        self.buffer = Buffer::new(&mut self.fonts, Metrics::new(16.0, 20.0));
        self.others.clear();
        self.layouts.clear();
    }

    /// Whether there is a font family of this name.
    pub fn has_family(&mut self, name: &str) -> bool {
        self.fonts.db().faces().any(|f| f.families.iter().any(|x| x.0 == name))
    }

    /// Switches the interface to one family for text and titles in every script. `all_weights`
    /// tells that it has more than a regular and a bold weight.
    pub fn set_family(&mut self, name: &str, all_weights: bool) {
        if self.sans == name && self.title == name && self.all_weights == all_weights {
            return;
        }
        self.sans = name.into();
        self.title = name.into();
        self.sans_cyrillic.clear();
        self.title_cyrillic.clear();
        self.all_weights = all_weights;
        self.others.clear();
        self.layouts.clear();
    }

    /// Switches to a family with a separate one for titles, and others for Cyrillic.
    pub fn set_families(&mut self, sans: &str, title: &str, sans_cyrillic: &str, title_cyrillic: &str) {
        let same = self.sans == sans && self.title == title && self.sans_cyrillic == sans_cyrillic && self.title_cyrillic == title_cyrillic;
        if same && !self.all_weights {
            return;
        }
        self.sans = sans.into();
        self.title = title.into();
        self.sans_cyrillic = sans_cyrillic.into();
        self.title_cyrillic = title_cyrillic.into();
        self.all_weights = false;
        self.others.clear();
        self.layouts.clear();
    }

    /// Keeps layouts that are not drawn for at least `keep`. A layout is
    /// dropped only when both this time and 240 frames have passed since it
    /// was last used. The default is 30 seconds.
    pub fn set_retention(&mut self, keep: std::time::Duration) {
        self.retention = keep.as_secs_f64();
    }

    /// Number of laid out texts in the cache.
    pub fn cached_layouts(&self) -> usize {
        self.layouts.len()
    }

    /// Drops everything but the fonts themselves. The next renderer starts with an empty atlas.
    pub(crate) fn forget(&mut self) {
        let empty = FontSystem::new_with_locale_and_db(String::new(), fontdb::Database::new());
        let (locale, db) = std::mem::replace(&mut self.fonts, empty).into_locale_and_db();
        self.fonts = FontSystem::new_with_locale_and_db(locale, db);
        self.buffer = Buffer::new(&mut self.fonts, Metrics::new(16.0, 20.0));
        self.swash = SwashCache::new();
        self.layouts = HashMap::new();
        self.atlas = HashMap::new();
        self.uploads = Vec::new();
        self.atlas_size = ATLAS_SIZE;
        // The next frame empties what is left.
        self.full = true;
    }

    pub(crate) fn begin_frame(&mut self, ppp: f32, time: f64) {
        self.frame += 1;
        self.time = time;
        if ppp != self.ppp {
            self.ppp = ppp;
            self.layouts.clear();
            self.full = true;
        }
        if self.full {
            // Start over with an empty atlas; visible glyphs are rasterized again
            // during this frame.
            self.full = false;
            self.atlas.clear();
            self.shelf = Shelf::new(self.atlas_size);
            self.sprite_shelf = Shelf::new(SPRITE_ATLAS_SIZE);
            self.uploads.clear();
            self.atlas_reset = true;
        }
        if self.frame.is_multiple_of(240) {
            let (f, now, keep) = (self.frame, self.time, self.retention);
            // A budget keeps text that changes all the time, such as a clock,
            // from filling memory while the time limit has not passed.
            let keep = if self.layouts.len() > 20_000 { 0.0 } else { keep };
            self.layouts.retain(|_, v| f - v.1 < 240 || now - v.2 < keep);
        }
    }

    /// Lays out `text` in `style`. Results are cached.
    pub fn layout(&mut self, text: &str, style: &TextStyle) -> Rc<TextLayout> {
        let st = style;
        let mut h = std::hash::DefaultHasher::new();
        text.hash(&mut h);
        st.size.to_bits().hash(&mut h);
        st.weight.hash(&mut h);
        st.mono.hash(&mut h);
        st.wrap.map(f32::to_bits).hash(&mut h);
        st.align.hash(&mut h);
        st.leading.to_bits().hash(&mut h);
        let key = h.finish();
        if let Some((l, used, at)) = self.layouts.get_mut(&key) {
            (*used, *at) = (self.frame, self.time);
            return l.clone();
        }
        let l = Rc::new(self.shape(text, st));
        self.layouts.insert(key, (l.clone(), self.frame, self.time));
        l
    }

    /// The font for letters such as `c` and the weight it has nearest to `weight`. Nothing where `own`, the
    /// interface font, has them itself. cosmic-text only takes fonts of exactly the weight asked for, and any
    /// font there is when the good ones do not have it.
    fn font_for(&mut self, letters: Letters, c: char, own: &str, weight: u16, display: bool) -> Option<(Rc<str>, u16)> {
        if let Some(known) = self.others.get(&(letters, weight, display)) {
            return known.clone();
        }
        let names = families(letters, self.fonts.locale());
        let found = std::iter::once(own).chain(names).find_map(|name| {
            let of_family = |f: &&fontdb::FaceInfo| f.style == fontdb::Style::Normal && f.families.iter().any(|x| x.0 == name);
            let mut faces: Vec<_> = self
                .fonts
                .db()
                .faces()
                .filter(of_family)
                .map(|f| (f.stretch.to_number().abs_diff(5), f.weight.0.abs_diff(weight), f.weight.0, f.id))
                .collect();
            faces.sort_unstable_by_key(|f| (f.0, f.1, f.2));
            faces.into_iter().find_map(|(_, _, has, id)| {
                let font = self.fonts.get_font(id, CtWeight(weight))?;
                let font = font.as_swash();
                if font.charmap().map(c) == 0 {
                    return None;
                }
                let axis = font.variations().find(|v| v.tag() == u32::from_be_bytes(*b"wght"));
                Some((name, axis.map_or(has, |v| weight.clamp(v.min_value() as u16, v.max_value() as u16))))
            })
        });
        let found = found.filter(|(name, _)| *name != own).map(|(name, weight)| (name.into(), weight));
        self.others.insert((letters, weight, display), found.clone());
        found
    }

    fn shape(&mut self, text: &str, st: &TextStyle) -> TextLayout {
        let ppp = self.ppp;
        let px = st.size * ppp;
        let line_h = (px * 1.28 * st.leading).round();
        let display = !st.mono
            && st.size >= 19.0
            && matches!(st.weight, Weight::Bold | Weight::Black)
            && !self.title.is_empty();
        let family = if st.mono {
            self.mono.clone()
        } else if display {
            self.title.clone()
        } else {
            self.sans.clone()
        };
        let weight = match st.weight {
            Weight::Black if self.all_weights => 800,
            w if self.all_weights => w.value(),
            Weight::Medium => 400,
            Weight::Semibold => 700,
            Weight::Black if display => 800,
            Weight::Black => 700,
            w => w.value(),
        };
        let mut attrs = Attrs::new().family(Family::Name(&family)).weight(CtWeight(weight));
        if display && st.weight == Weight::Black && !self.all_weights {
            // Spotify's large display headings use tighter tracking.
            attrs = attrs.letter_spacing(-0.04);
        }
        let cyrillic = if st.mono {
            ""
        } else if display {
            &self.title_cyrillic
        } else {
            &self.sans_cyrillic
        };
        let cyrillic = cyrillic.to_string();
        let plain = st.mono || text.chars().all(|c| (c as u32) < 0x0370);
        let parts = if plain { Vec::new() } else { parts(text, self.fonts.locale()) };
        let parts: Vec<_> = parts
            .into_iter()
            .map(|(range, part)| {
                let font = match part {
                    Part::Own => None,
                    Part::Cyrillic => (!cyrillic.is_empty()).then(|| (Rc::from(cyrillic.as_str()), weight)),
                    Part::Other(letters) => {
                        let first = text[range.clone()].chars().find(|c| !matches!(c.script(), Script::Common | Script::Inherited));
                        first.and_then(|c| self.font_for(letters, c, &family, weight, display))
                    }
                };
                (range, part == Part::Cyrillic, font)
            })
            .collect();
        let align = match st.align {
            TextAlign::Left => None,
            TextAlign::Center => Some(CtAlign::Center),
            TextAlign::Right => Some(CtAlign::Right),
        };
        let b = &mut self.buffer;
        b.set_metrics(Metrics::new(px, line_h));
        // Without wrapping cosmic-text loses a number that comes before the first letter read from
        // the right. With no width given such text stays on one line either way.
        let wraps = st.wrap.is_some() || text.chars().any(is_rtl);
        b.set_wrap(if wraps { Wrap::WordOrGlyph } else { Wrap::None });
        b.set_size(st.wrap.map(|w| w * ppp), None);
        if parts.iter().any(|p| p.2.is_some()) {
            let spans = parts.iter().map(|(range, cyrillic, font)| {
                let attrs = match font {
                    // The tight tracking is made for Latin and Cyrillic. Arabic letters would run into another.
                    Some((name, w)) if !cyrillic => Attrs::new().family(Family::Name(name)).weight(CtWeight(*w)),
                    Some((name, _)) => attrs.clone().family(Family::Name(name)),
                    None => attrs.clone(),
                };
                (&text[range.clone()], attrs)
            });
            b.set_rich_text(spans, &attrs, Shaping::Advanced, align);
        } else {
            b.set_text(text, &attrs, Shaping::Advanced, align);
        }
        b.shape_until_scroll(&mut self.fonts, false);

        // Byte offset of each source line in the full text.
        let mut line_start = vec![0usize];
        for (i, c) in text.char_indices() {
            if c == '\n' {
                line_start.push(i + 1);
            }
        }
        let mut glyphs = Vec::new();
        let mut lines: Vec<Line> = Vec::new();
        let mut width = 0f32;
        let mut last_line = None;
        for run in b.layout_runs() {
            last_line = Some(run.line_i);
            let base = line_start.get(run.line_i).copied().unwrap_or(0);
            let mut cells: Vec<Cell> = Vec::with_capacity(run.glyphs.len());
            let (mut start, mut end) = (usize::MAX, 0);
            for g in run.glyphs {
                glyphs.push(Glyph {
                    start: base + g.start,
                    pos: vec2(
                        (g.x + g.font_size * g.x_offset) / ppp,
                        (run.line_y + g.y - g.font_size * g.y_offset) / ppp,
                    ),
                    font: g.font_id,
                    glyph: g.glyph_id,
                    weight: g.font_weight,
                    flags: g.cache_key_flags,
                });
                let (left, right) = (g.x / ppp, (g.x + g.w) / ppp);
                match cells.last_mut() {
                    // An accent is a glyph of its own above its letter.
                    Some(c) if c.start == base + g.start => {
                        c.end = c.end.max(base + g.end);
                        (c.left, c.right) = (c.left.min(left), c.right.max(right));
                    }
                    _ => cells.push(Cell { start: base + g.start, end: base + g.end, left, right, rtl: g.level.is_rtl() }),
                }
                start = start.min(base + g.start);
                end = end.max(base + g.end);
            }
            // Glyphs that are read from the right come in that order too.
            let (first_x, last_x) = cells.iter().fold((0f32, 0f32), |(a, b), c| (a.min(c.left), b.max(c.right)));
            if start == usize::MAX {
                start = base;
                end = base;
            }
            cells.sort_by_key(|c| c.start);
            width = width.max(last_x - first_x);
            lines.push(Line { top: run.line_top / ppp, height: run.line_height / ppp, start, end, cells, rtl: run.rtl });
        }
        // cosmic-text lays out the empty line after a final newline itself;
        // add it only when it did not.
        if text.ends_with('\n') && last_line.is_none_or(|i| i + 1 < line_start.len()) {
            let top = lines.last().map_or(0.0, |l| l.top + l.height);
            lines.push(Line::empty(top, line_h / ppp, text.len()));
        }
        if lines.is_empty() {
            lines.push(Line::empty(0.0, line_h / ppp, 0));
        }
        if let (Some(w), true) = (st.wrap, st.align != TextAlign::Left) {
            width = w;
        } else if lines.iter().any(|l| l.rtl) {
            // Wrapped text that is read from the right hugs the right of the room it has. Its
            // block starts at the left like any other, no wider than its longest line.
            let left = lines.iter().flat_map(|l| &l.cells).map(|c| c.left).fold(f32::MAX, f32::min);
            if left > 0.0 && left < width {
                width -= left;
                glyphs.iter_mut().for_each(|g| g.pos.x -= left);
                for c in lines.iter_mut().flat_map(|l| &mut l.cells) {
                    (c.left, c.right) = (c.left - left, c.right - left);
                }
            }
        }
        let height = lines.last().map_or(line_h / ppp, |l| l.top + l.height);
        TextLayout {
            size: vec2(width, height),
            font_size: st.size,
            glyphs,
            lines,
            #[cfg(feature = "marks")]
            text: text.into(),
        }
    }

    /// The font of every glyph of `l`, to check that text looks right in all languages.
    #[cfg(feature = "marks")]
    pub fn faces(&mut self, l: &TextLayout) -> Vec<Face> {
        let px = l.font_size * self.ppp;
        let mut out = Vec::with_capacity(l.glyphs.len());
        for g in &l.glyphs {
            let (family, weight) = self.fonts.db().face(g.font).map(|f| (f.families.first().map_or(String::new(), |x| x.0.clone()), f.weight.0)).unwrap_or_default();
            let key = CacheKey::new(g.font, g.glyph, px, (0.0, 0.0), g.weight, g.flags).0;
            let ink = self.swash.get_image_uncached(&mut self.fonts, key).map(|i| i.placement).filter(|p| p.height > 0);
            let ink = ink.map(|p| (g.pos.y - p.top as f32 / self.ppp, g.pos.y + (p.height as f32 - p.top as f32) / self.ppp));
            out.push(Face { start: g.start, missing: g.glyph == 0, family, weight, ink });
        }
        out
    }

    /// Rasterize (or fetch) a glyph drawn at pixel position `pos`. Returns the
    /// entry plus the integer pixel origin.
    pub(crate) fn glyph(&mut self, g: &Glyph, px: f32, pos: Vec2) -> Option<(AtlasEntry, Vec2)> {
        // The part of a pixel is applied to the outline, whose y axis points
        // up. Given with y down, text that sinks slowly would rise within each
        // pixel and jump back at the next one.
        let (key, x, up) = CacheKey::new(g.font, g.glyph, px, (pos.x, -pos.y), g.weight, g.flags);
        let k = Key::Glyph(key);
        let origin = vec2(x as f32, -up as f32);
        if let Some(e) = self.atlas.get(&k) {
            return e.map(|e| (e, origin));
        }
        let entry = self.swash.get_image_uncached(&mut self.fonts, key).and_then(|img| {
            let p = img.placement;
            if p.width == 0 || p.height == 0 {
                return None;
            }
            let color = matches!(img.content, SwashContent::Color);
            let data = match img.content {
                SwashContent::SubpixelMask => img.data.as_chunks::<4>().0.iter().map(|c| c[1]).collect(),
                _ => img.data,
            };
            self.insert(color, p.width, p.height, &data, vec2(p.left as f32, -p.top as f32))
        });
        self.atlas.insert(k, entry);
        entry.map(|e| (e, origin))
    }

    /// Icon rasterized at `px` by `px` pixels.
    pub(crate) fn icon(&mut self, icon: Icon, px: u32) -> Option<AtlasEntry> {
        let k = Key::Icon(icon, px);
        if let Some(e) = self.atlas.get(&k) {
            return *e;
        }
        let (data, w, h) = icon.rasterize(px);
        let entry = self.insert(false, w, h, &data, Vec2::ZERO);
        self.atlas.insert(k, entry);
        entry
    }
    /// The arrows of shuffle on their way, for an icon of `px` pixels.
    pub(crate) fn arrows(&mut self, step: u32, px: u32) -> Option<AtlasEntry> {
        let k = Key::Arrows(step, px);
        if let Some(e) = self.atlas.get(&k) {
            return *e;
        }
        let (data, w, h) = crate::icon::shuffle::rasterize(step, px);
        let entry = self.insert(false, w, h, &data, Vec2::ZERO);
        self.atlas.insert(k, entry);
        entry
    }

    fn insert(&mut self, color: bool, w: u32, h: u32, data: &[u8], offset: Vec2) -> Option<AtlasEntry> {
        let mut place = if color { self.sprite_shelf.allocate(w, h) } else { self.shelf.allocate(w, h) };
        if place.is_none() && !color && self.atlas_size < MAX_ATLAS_SIZE {
            self.grow_atlas();
            place = self.shelf.allocate(w, h);
        }
        let size = if color { SPRITE_ATLAS_SIZE } else { self.atlas_size } as f32;
        let Some((x, y)) = place else {
            // Starting over makes room, except for a glyph larger than the
            // whole atlas, which would start it over in every frame.
            self.full |= w + 2 <= size as u32 && h + 2 <= size as u32;
            return None;
        };
        // Shelf leaves a one-texel gutter. On a repack the GPU texture still
        // contains the old pixels there. Clear the shared gutter as part of
        // this upload so linear filtering never samples a previous neighbor.
        let channels = if color { 4 } else { 1 };
        let row = w as usize * channels;
        let stride = row + 2 * channels;
        let mut padded = vec![0; stride * (h as usize + 2)];
        for (src, dst) in data.chunks_exact(row).zip(padded[stride..].chunks_exact_mut(stride)) {
            dst[channels..channels + row].copy_from_slice(src);
        }
        self.uploads.push(AtlasUpload {
            color, x: x - 1, y: y - 1, w: w + 2, h: h + 2, data: padded,
        });
        Some(AtlasEntry {
            uv: [x as f32 / size, y as f32 / size, (x + w) as f32 / size, (y + h) as f32 / size],
            offset,
            size: vec2(w as f32, h as f32),
            color,
        })
    }

    /// Doubles the glyph atlas instead of emptying it. Glyphs keep their
    /// pixels in the top left quarter; the renderer copies them over.
    fn grow_atlas(&mut self) {
        self.grown = true;
        self.atlas_size *= 2;
        self.shelf.size = self.atlas_size;
        for e in self.atlas.values_mut().flatten() {
            if !e.color {
                e.uv = e.uv.map(|v| v * 0.5);
            }
        }
    }

    /// The atlas grew during this frame.
    pub(crate) fn take_grown(&mut self) -> bool {
        std::mem::take(&mut self.grown)
    }

    /// The atlas overflowed during this frame; it is rebuilt on the next one.
    pub(crate) fn needs_rebuild(&self) -> bool {
        self.full
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a graphics adapter"]
    fn icon_edges_survive_atlas_reuse() {
        use crate::prelude::*;
        struct Buttons(bool);
        impl App for Buttons {
            fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
                if self.0 {
                    ctx.text.insert(false, 128, 24, &[255; 128 * 24], Vec2::ZERO);
                    return;
                }
                for (i, glyph) in [Icon::Play, Icon::Pause, Icon::ChevronLeft].into_iter().enumerate() {
                    let at = vec2(20.25 + 40. * i as f32, 20.25);
                    ctx.background().icon(at, 18.7, glyph, Color::WHITE);
                }
            }
        }
        let mut host = crate::headless::Headless::new(120, 40, 1.).unwrap();
        host.ctx.clear_color = Color::black(1.);
        host.step(&mut Buttons(false), 0.016, &[]);
        let clean = host.pixels();
        host.ctx.text.full = true;
        host.step(&mut Buttons(true), 0.016, &[]);
        host.ctx.text.full = true;
        host.step(&mut Buttons(false), 0.016, &[]);
        let changed = host.pixels().iter().zip(&clean).filter(|(a, b)| a != b).count();
        assert_eq!(changed, 0, "neighbor pixels leaked into the filtered icon");
    }

    #[test]
    fn a_text_is_cut_where_another_font_draws_it() {
        let cut = |s: &str, locale: &str| -> Vec<(String, Part)> {
            parts(s, locale).into_iter().map(|(r, p)| (s[r].to_string(), p)).collect()
        };
        let han = |l| Part::Other((Script::Han, l));
        assert_eq!(cut("Ода 2", "en-US"), [("Ода".into(), Part::Cyrillic), (" 2".into(), Part::Own)]);
        // Kana tells that the characters next to it are Japanese, whatever the language of the interface is.
        assert_eq!(cut("東京タワー", "zh-CN"), [("東京タワー".into(), han("ja"))]);
        assert_eq!(cut("東京", "ja"), [("東京".into(), han("ja"))]);
        assert_eq!(cut("東京", "en-US"), [("東京".into(), han("zh-CN"))]);
        // Brackets and marks stay with their letters, spaces and digits have the font of the interface.
        assert_eq!(cut("Mix「東京」。 5", "ja"), [("Mix".into(), Part::Own), ("「東京」。".into(), han("ja")), (" 5".into(), Part::Own)]);
        assert_eq!(cut("ที่", "th"), [("ที่".into(), Part::Other((Script::Thai, "")))]);
        assert_eq!(cut("“a” – …", "en-US").len(), 1);
    }

    /// Before, large titles in these scripts got any font that had the weight, sometimes two for one word.
    #[test]
    fn a_large_title_has_one_font_in_every_script() {
        for (locale, s) in [("ja", "東京タワー"), ("ja", "別々の音楽"), ("ko", "서울의밤"), ("zh-CN", "上一个"), ("zh-TW", "什麼"), ("el", "Ελλάδα"), ("he", "שלום"), ("ar", "مرحبا"), ("th", "สวัสดี"), ("hi", "नमस्ते")] {
            let mut t = TextEngine::new();
            t.set_locale(locale);
            let usual = t.layout(s, &TextStyle::new(14.0));
            let title = t.layout(s, &TextStyle::new(60.0).weight(Weight::Black));
            if usual.glyphs.iter().chain(&title.glyphs).any(|g| g.glyph == 0) {
                // No font on this system has it.
                continue;
            }
            let family = |g: &Glyph| t.fonts.db().face(g.font).unwrap().families[0].0.clone();
            let mut all: Vec<String> = usual.glyphs.iter().chain(&title.glyphs).map(family).collect();
            all.dedup();
            assert_eq!(all.len(), 1, "{s} in {all:?}");
        }
    }

    #[test]
    fn caret_and_hit_agree() {
        let mut t = TextEngine::new();
        let l = t.layout("Hello glass", &TextStyle::new(16.0));
        for i in 0..=11 {
            let (x, top, h) = l.caret(i);
            assert_eq!(l.hit(vec2(x, top + h * 0.5)), i);
        }
    }

    #[test]
    fn a_span_covers_its_bytes_and_stays_on_the_line() {
        let mut t = TextEngine::new();
        let l = t.layout("Hello glass\nab", &TextStyle::new(16.0));
        let (a, b) = l.span(6, 11).unwrap();
        assert_eq!((a, b), (l.caret(6).0, l.caret(11).0));
        assert_eq!(l.span(6, 14), l.span(6, 11));
        assert_eq!(l.span(12, 13).unwrap().0, 0.0);
        assert_eq!(l.span(14, 15), None);
        // From right to left the first letter is on the right.
        let l = t.layout("שלום", &TextStyle::new(16.0));
        assert!(l.span(0, 2).unwrap().0 > l.span(2, 4).unwrap().0);
    }

    #[test]
    fn the_caret_follows_the_direction_of_the_text() {
        let mut t = TextEngine::new();
        let l = t.layout("\u{5d0}", &TextStyle::new(16.0));
        assert!(l.rtl(0) && l.caret(0).0 > l.caret(2).0, "one letter starts on its right");
        let l = t.layout("\u{5e9}\u{5dc}\u{5d5}\u{5dd}", &TextStyle::new(16.0));
        for i in [0, 2, 4, 6, 8] {
            let (x, top, h) = l.caret(i);
            assert_eq!(l.hit(vec2(x, top + h * 0.5)), i);
            assert!(i == 0 || x < l.caret(i - 2).0);
        }
        assert_eq!(l.hit(vec2(-9.0, 1.0)), 8, "the text ends on the left");

        // Latin letters around it keep their order, so what is selected can be in two pieces.
        let l = t.layout("ab \u{5d0}\u{5d1} cd", &TextStyle::new(16.0));
        assert!(!l.rtl(0));
        assert_eq!(l.pieces(0, l.lines[0].end).len(), 1);
        assert_eq!(l.pieces(0, 5).len(), 2, "the first Hebrew letter is not next to the Latin ones");
        let (left, right) = l.span(3, 5).unwrap();
        assert_eq!(l.hit(vec2(right - 0.5, 1.0)), 3);
        assert_eq!(l.hit(vec2(left + 0.5, 1.0)), 5);
    }

    #[test]
    fn text_read_from_the_right_takes_the_room_of_its_letters() {
        let mut t = TextEngine::new();
        let ends = |l: &TextLayout| {
            let cells = || l.lines.iter().flat_map(|l| &l.cells);
            (cells().map(|c| c.left).fold(f32::MAX, f32::min), cells().map(|c| c.right).fold(0.0, f32::max))
        };
        for text in ["שלום עולם", "مرحبا بالعالم", "שלום Spotify 320"] {
            let st = TextStyle::new(16.0);
            let one = t.layout(text, &st);
            assert!(one.size.x > 60.0, "{text}: {:?}", one.size);
            assert!(ends(&one).0.abs() < 0.5 && (ends(&one).1 - one.size.x).abs() < 0.5, "{text}: {:?}", ends(&one));
            // With more room than it needs it is the same, and starts at the left as well.
            let roomy = t.layout(text, &st.wrap(500.0));
            assert!((roomy.size.x - one.size.x).abs() < 1.0 && ends(&roomy).0.abs() < 0.5, "{text}: {:?}", ends(&roomy));
            // Its lines keep to the right of each other.
            let two = t.layout(text, &st.wrap(one.size.x * 0.75));
            let right = |l: &Line| l.cells.iter().map(|c| c.right).fold(0.0, f32::max);
            assert!(two.lines.len() == 2 && (right(&two.lines[0]) - right(&two.lines[1])).abs() < 6.0, "{text}");
            let right = t.layout(text, &st.wrap(500.0).align(TextAlign::Right));
            assert!(right.size.x == 500.0 && (ends(&right).1 - 500.0).abs() < 1.0, "{text}");
        }
    }

    #[test]
    fn no_letter_is_lost_in_text_of_two_directions() {
        let mut t = TextEngine::new();
        for text in ["34 שירים • 2 שע", "34 شيء", "7 34 שיר", "2026", "Album • שלום 3", "שלום 34 abc", "12 abc שלום 5", "(34) שלום!"] {
            let l = t.layout(text, &TextStyle::new(14.0));
            let mut at: Vec<_> = l.lines.iter().flat_map(|l| &l.cells).map(|c| (c.start, c.end)).collect();
            at.sort_unstable();
            let whole = at.windows(2).all(|w| w[0].1 == w[1].0) && at[0].0 == 0 && at.last().unwrap().1 == text.len();
            assert!(whole && l.lines.len() == 1, "{text}: {at:?}");
        }
        let long = "34 שלום ".repeat(200);
        assert_eq!(t.layout(&long, &TextStyle::new(14.0)).lines.len(), 1, "it does not wrap on its own");
    }

    #[test]
    fn multi_line_offsets() {
        let mut t = TextEngine::new();
        let l = t.layout("ab\ncd", &TextStyle::new(16.0));
        assert_eq!(l.lines.len(), 2);
        assert_eq!(l.caret(3).1, l.lines[1].top);
        assert_eq!(l.hit(vec2(0.0, l.lines[1].top + 1.0)), 3);
    }

    #[test]
    fn caret_after_a_final_newline_sits_on_the_next_line() {
        let mut t = TextEngine::new();
        let l = t.layout("ab\n", &TextStyle::new(16.0));
        assert_eq!(l.lines.len(), 2);
        let typed = t.layout("ab\nc", &TextStyle::new(16.0));
        assert_eq!(l.caret(3).1, typed.caret(3).1);
        assert_eq!(l.size.y, typed.size.y);
    }

    #[test]
    fn the_locale_changes_without_losing_a_font() {
        let mut t = TextEngine::new();
        t.begin_frame(1.0, 0.0);
        let (st, faces) = (TextStyle::new(16.0), t.fonts.db().len());
        let wide = t.layout("Title 骨", &st).size.x;
        t.set_locale("ja");
        assert_eq!((t.fonts.locale(), t.fonts.db().len(), t.cached_layouts()), ("ja", faces, 0));
        assert!((t.layout("Title 骨", &st).size.x - wide).abs() < 4.0);
        t.set_locale("ja");
        assert_eq!(t.cached_layouts(), 1, "the same one changes nothing");
    }

    #[test]
    fn layout_is_cached() {
        let mut t = TextEngine::new();
        let a = t.layout("same", &TextStyle::new(14.0));
        let b = t.layout("same", &TextStyle::new(14.0));
        assert!(Rc::ptr_eq(&a, &b));
    }
}
