//! Covers drawn by code, and the blurred wallpaper each one casts behind the pages.

use std::path::Path;

use rust_glass::prelude::*;

use crate::library::{Kind, Library, UNKNOWN_ALBUM};

const COVER: usize = 384;
const WALL: usize = 64;
/// The brightest a wallpaper gets, from 0 to 1. Grey text stays readable over it.
const WALL_LIGHT: f32 = 0.34;

type Rgb = [f32; 3];

fn rgb(hex: u32) -> Rgb {
    [16, 8, 0].map(|s| ((hex >> s) & 255) as f32 / 255.0)
}
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0.0, 1.0))
}
/// Coverage of a shape whose signed distance is `d`, one pixel of softening.
fn fill(d: f32) -> f32 {
    (0.5 - d * COVER as f32).clamp(0.0, 1.0)
}

/// Three colours per cover: ground, second ground and figure.
const PALETTES: [[u32; 3]; 12] = [
    [0x10204f, 0x2bb3c0, 0xf4f1de],
    [0x1a0b2e, 0x7b4dff, 0xffb4a2],
    [0x2b1055, 0xd6336c, 0xffd6a5],
    [0x3a1c0f, 0xe8871e, 0xfff1d0],
    [0x061a40, 0x3a6ea5, 0xc0d6ff],
    [0x0f2e22, 0x4f9d69, 0xf0ead2],
    [0x0b0c2a, 0xc0367e, 0x66e3ff],
    [0x14213d, 0x5c677d, 0xe5e5e5],
    [0x6d2e46, 0xf4a261, 0xfff3e2],
    [0x240046, 0xff5d8f, 0xf9f871],
    [0x1d2d44, 0x748cab, 0xf0ebd8],
    [0x3c1874, 0xb388ff, 0xffffff],
];

/// The colour of the point `(x, y)` of cover `n`, both from 0 to 1.
fn shade(n: usize, liked: bool, x: f32, y: f32) -> Rgb {
    let [a, b, c] = PALETTES[n % PALETTES.len()].map(rgb);
    let ground = mix(a, b, (x * 0.35 + y * 0.9) - 0.1);
    if liked {
        return mix(rgb(0x4b23b8), rgb(0xd8b4ff), (x + y) * 0.5);
    }
    match n % 6 {
        // A sun setting into stripes.
        0 => {
            let sun = fill((x - 0.5).hypot(y - 0.46) - 0.27);
            let cut = if y > 0.46 {
                fill(((y * 16.0).fract() - (y - 0.46) * 1.9).max(-0.5) / -16.0)
            } else {
                0.0
            };
            let out = mix(ground, mix(c, b, (y - 0.2) * 1.6), sun * (1.0 - cut));
            mix(out, a, fill(0.74 - y) * 0.75)
        }
        // Rings around an off-centre point.
        1 => {
            let d = (x - 0.68).hypot(y - 0.34);
            let ring = fill(((d * 9.0).fract() - 0.5).abs() / 9.0 - 0.012);
            let out = mix(ground, c, ring * (1.0 - d * 1.05));
            mix(out, c, fill(d - 0.075))
        }
        // Two discs that overlap.
        2 => {
            let one = fill((x - 0.38).hypot(y - 0.42) - 0.26);
            let two = fill((x - 0.62).hypot(y - 0.58) - 0.26);
            let out = mix(mix(ground, c, one), b, two * 0.82);
            mix(out, a, one * two * 0.55)
        }
        // Ridges.
        3 => {
            let mut out = ground;
            out = mix(out, c, fill((x - 0.7).hypot(y - 0.27) - 0.11));
            for k in 0..3 {
                let k = k as f32;
                let top = 0.5
                    + k * 0.14
                    + 0.09
                        * ((x * (5.0 + k * 2.0) + k * 2.3).sin() * 0.6
                            + (x * 13.0 + k).sin() * 0.25);
                out = mix(out, mix(b, a, 0.3 + k * 0.33), fill(top - y));
            }
            out
        }
        // Waves.
        4 => {
            let v = y * 11.0 + (x * 7.0 + y * 3.0).sin() * 0.85;
            let line = fill((v.fract() - 0.5).abs() / 11.0 - 0.016);
            mix(ground, c, line * fill((x - 0.5).hypot(y - 0.5) - 0.34))
        }
        // Diagonal bars.
        _ => {
            let u = (x + y) * 0.707;
            let v = (x - y) * 0.707;
            let mut out = ground;
            for (k, (at, len)) in [(0.44, 0.22), (0.58, 0.33), (0.72, 0.19), (0.86, 0.28)]
                .into_iter()
                .enumerate()
            {
                let d =
                    ((u - at - 0.02).abs() - 0.036).max((v - (k as f32 - 1.5) * 0.05).abs() - len);
                out = mix(out, if k % 2 == 0 { c } else { mix(c, b, 0.6) }, fill(d));
            }
            out
        }
    }
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn cover(n: usize, liked: bool) -> Vec<Rgb> {
    let mut out = Vec::with_capacity(COVER * COVER);
    for y in 0..COVER {
        for x in 0..COVER {
            out.push(shade(
                n,
                liked,
                (x as f32 + 0.5) / COVER as f32,
                (y as f32 + 0.5) / COVER as f32,
            ));
        }
    }
    out
}

/// A cover averaged into a few cells, blurred, dimmed and given back some colour.
fn wall(cover: &[Rgb]) -> Vec<u8> {
    let cell = COVER / WALL;
    let mut px: Vec<Rgb> = (0..WALL * WALL)
        .map(|i| {
            let (cx, cy) = (i % WALL, i / WALL);
            let mut sum = [0.0; 3];
            for y in 0..cell {
                for x in 0..cell {
                    let p = cover[(cy * cell + y) * COVER + cx * cell + x];
                    (0..3).for_each(|k| sum[k] += p[k]);
                }
            }
            sum.map(|v| v / (cell * cell) as f32)
        })
        .collect();
    // Three box blurs come close to a Gaussian.
    for _ in 0..3 {
        for step in [1, WALL] {
            let from = px.clone();
            for (i, p) in px.iter_mut().enumerate() {
                let (at, start) = if step == 1 {
                    (i % WALL, i - i % WALL)
                } else {
                    (i / WALL, i % WALL)
                };
                let mut sum = [0.0; 3];
                for d in 0..11 {
                    let j = (at + d).saturating_sub(5).min(WALL - 1);
                    (0..3).for_each(|k| sum[k] += from[start + j * step][k]);
                }
                *p = sum.map(|v| v / 11.0);
            }
        }
    }
    let luma = |p: &Rgb| 0.299 * p[0] + 0.587 * p[1] + 0.114 * p[2];
    let max = px.iter().map(luma).fold(0.01, f32::max);
    let dim = WALL_LIGHT / max;
    // The violet of the desktop background, so that a cold cover still looks like Rustify.
    let base = rgb(0x2b2348);
    px.iter()
        .flat_map(|p| {
            let l = luma(p);
            let vivid = p.map(|v| (l + (v - l) * 1.4) * dim.min(1.6));
            let [r, g, b] = mix(vivid, base, 0.2);
            [byte(r), byte(g), byte(b), 255]
        })
        .collect()
}

/// The largest side of an embedded cover that is read, so that one file cannot take all memory.
const MAX_SIDE: u32 = 4096;

/// The cover of a file, cut square and brought to the size of the others.
fn embedded(path: &std::path::Path) -> Option<Vec<Rgb>> {
    let data = rustify_audio::probe_embedded_cover(path)?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let side = COVER as u32;
    let square = reader
        .decode()
        .ok()?
        .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
        .into_rgb8();
    Some(
        square
            .pixels()
            .map(|p| p.0.map(|v| v as f32 / 255.0))
            .collect(),
    )
}

/// The pixels of one collection, ready to upload.
pub struct Picture {
    cover: Vec<u8>,
    wall: Vec<u8>,
}

fn picture(c: &[Rgb]) -> Picture {
    Picture {
        cover: c
            .iter()
            .flat_map(|p| [byte(p[0]), byte(p[1]), byte(p[2]), 255])
            .collect(),
        wall: wall(c),
    }
}

/// The pictures of a library.
pub struct Pictures {
    /// One for every collection, then Liked Songs, then those of single files.
    pub list: Vec<Picture>,
    /// The picture each track wears.
    pub tracks: Vec<usize>,
}

/// An album wears the first cover found in its files, the other collections are drawn. Files
/// that name no album only share a list, so each of them wears its own cover. Slow with files:
/// not for the thread that draws.
pub fn pictures(library: &Library) -> Pictures {
    worn(library, embedded)
}

/// The pictures without reading any file, for a window that opens on a library already read.
pub fn drawn(library: &Library) -> Pictures {
    worn(library, |_| None)
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
/// The cover of one file as RGBA, `COVER` pixels square, drawn if it has none. Slow.
pub fn artwork(path: &Path, album: usize) -> Vec<u8> {
    picture(&embedded(path).unwrap_or_else(|| cover(album, false))).cover
}

pub fn from_jpeg(data: &[u8]) -> Option<Picture> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(data))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    let side = COVER as u32;
    let square = reader
        .decode()
        .ok()?
        .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
        .into_rgb8();
    let rgb: Vec<Rgb> = square
        .pixels()
        .map(|p| p.0.map(|v| v as f32 / 255.0))
        .collect();
    Some(picture(&rgb))
}

fn worn(library: &Library, embedded: fn(&Path) -> Option<Vec<Rgb>>) -> Pictures {
    let file = |t: usize| library.tracks[t].path.as_deref();
    let mut tracks: Vec<usize> = library.tracks.iter().map(|t| t.album).collect();
    let mut own = Vec::new();
    let mut list: Vec<Picture> = (0..=library.liked())
        .map(|n| {
            let album = library.collections.get(n).filter(|c| c.kind == Kind::Album);
            let found = album.and_then(|c| {
                if c.name != UNKNOWN_ALBUM || c.tracks.len() == 1 {
                    return c.tracks.iter().filter_map(|&t| file(t)).find_map(embedded);
                }
                for &t in &c.tracks {
                    if let Some(cover) = file(t).and_then(embedded) {
                        tracks[t] = library.liked() + 1 + own.len();
                        own.push(picture(&cover));
                    }
                }
                None
            });
            picture(&found.unwrap_or_else(|| cover(n, n == library.liked())))
        })
        .collect();
    list.append(&mut own);
    Pictures { list, tracks }
}

impl Picture {
    pub fn cover(&self) -> &[u8] {
        &self.cover
    }
}

#[derive(Default)]
pub struct Art {
    covers: Vec<ImageId>,
    walls: Vec<ImageId>,
    /// The picture of Liked Songs, which gets a heart.
    liked: usize,
    tracks: Vec<usize>,
    shown: Option<usize>,
    before: Option<usize>,
    since: f64,
}

impl Art {
    /// Uploads the pictures of a library, in place of those of the one before.
    pub fn load(&mut self, ctx: &mut Context, liked: usize, pictures: Pictures) {
        for id in self.covers.drain(..).chain(self.walls.drain(..)) {
            ctx.remove_image(id);
        }
        self.shown = None;
        self.before = None;
        self.liked = liked;
        self.tracks = pictures.tracks;
        for p in pictures.list {
            self.covers
                .push(ctx.add_image(COVER as u32, COVER as u32, p.cover));
            self.walls
                .push(ctx.add_image(WALL as u32, WALL as u32, p.wall));
        }
    }

    /// The picture track `t` wears.
    pub fn of(&self, t: usize) -> usize {
        self.tracks.get(t).copied().unwrap_or(0)
    }

    /// Number of pictures currently loaded.
    pub fn picture_count(&self) -> usize {
        self.covers.len()
    }

    /// Appends new pictures and maps new tracks to absolute picture indices.
    pub fn extend(
        &mut self,
        ctx: &mut Context,
        pictures: Vec<Picture>,
        new_track_arts: Vec<usize>,
    ) {
        for p in pictures {
            self.covers
                .push(ctx.add_image(COVER as u32, COVER as u32, p.cover));
            self.walls
                .push(ctx.add_image(WALL as u32, WALL as u32, p.wall));
        }
        self.tracks.extend(new_track_arts);
    }

    pub fn extend_single(&mut self, ctx: &mut Context, track_index: usize, pic: Picture) {
        let pic_index = self.covers.len();
        self.covers
            .push(ctx.add_image(COVER as u32, COVER as u32, pic.cover));
        self.walls
            .push(ctx.add_image(WALL as u32, WALL as u32, pic.wall));
        while self.tracks.len() <= track_index {
            self.tracks.push(0);
        }
        self.tracks[track_index] = pic_index;
    }

    /// Paints picture `n`, that of collection `n` or of [`Art::of`] a track, into `a`.
    pub fn paint(&self, ui: &mut Ui, a: Rect, n: usize, radius: f32) {
        let Some(&id) = self.covers.get(n) else { return };
        let mut p = ui.painter();
        p.image(a, radius, id, rect(0.0, 0.0, 1.0, 1.0), Color::WHITE);
        if n == self.liked {
            p.icon(a.center(), a.width() * 0.46, Icon::Heart, Color::WHITE);
        }
    }

    /// Paints the wallpaper of collection `n` behind `area`, fading over from the last one.
    pub fn wallpaper(&mut self, ctx: &mut Context, n: usize) {
        if self.shown != Some(n) {
            self.before = self.shown;
            self.shown = Some(n);
            self.since = ctx.time;
        }
        let t = match self.before {
            Some(_) => ((ctx.time - self.since) * 2.2).clamp(0.0, 1.0) as f32,
            None => 1.0,
        };
        if t < 1.0 {
            ctx.request_repaint();
        }
        let area = ctx.screen.expand(64.0);
        if let Some(old) = self.before.filter(|_| t < 1.0) {
            self.paint_wall(&mut ctx.background(), area, old, 1.0);
        }
        self.paint_wall(&mut ctx.background(), area, n, t);
    }

    /// The wallpaper of `n`, stretched over `area`.
    pub fn paint_wall(&self, p: &mut rust_glass::Painter, area: Rect, n: usize, alpha: f32) {
        let Some(&id) = self.walls.get(n) else { return };
        let uv = rect(0.06, 0.02, 0.88, 0.96);
        p.image(area, 0.0, id, uv, Color::WHITE.fade(alpha));
        // Darker towards the bottom, as on desktop.
        let night = Color::hex(0x090911);
        p.gradient(
            area,
            0.0,
            night.fade(0.0),
            night.fade(0.55 * alpha),
            vec2(0.5, 1.0),
        );
    }
}
