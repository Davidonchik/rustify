//! Painting: shapes, text, images, masks and glass. Widgets paint in points.
//! The draw list stores pixels, ready for the GPU.

use std::rc::Rc;

use bytemuck::{Pod, Zeroable};

use crate::color::Color;
use crate::geometry::{Rect, Vec2, lerp, smoothstep, vec2};
use crate::icon::Icon;
use crate::material::{Corner, Glass, Material};
use crate::text::{TextEngine, TextLayout};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub(crate) struct ShapeInst {
    pub rect: [f32; 4],
    pub uv: [f32; 4],
    pub color: [f32; 4],
    pub color2: [f32; 4],
    pub radius: [f32; 2],
    pub stroke: f32,
    pub soft: f32,
    pub clip: [f32; 4],
    pub kind: u32,
    pub mask: u32,
    pub power: f32,
    /// Turns a fill, a shadow or an image around its center, in radians.
    pub turn: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub(crate) struct MaskInst {
    pub rect: [f32; 4],
    pub radius: [f32; 2],
    pub power: f32,
    pub invert: f32,
    pub feather: [f32; 4],
    /// Number of the mask this one is combined with. 0 is none.
    pub parent: u32,
    /// Fade along the whole outline, inwards.
    pub soft: f32,
    pub pad: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub(crate) struct GShapeInst {
    pub center: [f32; 2],
    pub half: [f32; 2],
    pub radius: [f32; 2],
    pub power: f32,
    pub pad: f32,
    pub tint: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub(crate) struct GlassInst {
    pub bounds: [f32; 4],
    pub clip: [f32; 4],
    pub tint: [f32; 4],
    pub shape_start: u32,
    pub shape_count: u32,
    pub mask: u32,
    pub fuse: f32,
    pub inner_amount: f32,
    pub inner_height: f32,
    pub outer_amount: f32,
    pub outer_height: f32,
    pub dispersion: f32,
    pub blur: f32,
    pub magnify: f32,
    pub opacity: f32,
    pub face_lo: f32,
    pub face_hi: f32,
    pub saturation: f32,
    pub light_bend: f32,
    pub rim: f32,
    pub rim_width: f32,
    pub dark_edge: f32,
    pub light_spill: f32,
    pub inner_glow: f32,
    pub inner_shadow: f32,
    pub brightness: f32,
    pub rim_base: f32,
    pub pinch: f32,
    pub pinch_width: f32,
    pub origin: [f32; 2],
    pub shadow: f32,
    pub shadow_radius: f32,
    pub shadow_y: f32,
    pub shadow_tint: f32,
    pub glow_pos: [f32; 2],
    pub glow: f32,
    pub glow_radius: f32,
    /// The inside of the body drawn at half resolution, in pixels. Set by the
    /// renderer; empty when the glass is drawn at full resolution.
    pub interior: [f32; 4],
    pub gone: [f32; 4],
}

/// The blur radius from which on [`Material::veil`] has nothing to do, in points.
const VEIL_BLUR: f32 = 8.0;

const RRECT: u32 = 0;
const GLYPH: u32 = 1;
const SPRITE: u32 = 2;
const IMAGE: u32 = 3;
const NV12: u32 = 7;
const WAVES: u32 = 8;
pub(crate) const LEANING: u32 = 9;
pub(crate) const SOFT_IMAGE: u32 = 10;
const ARC: u32 = 4;
const LINE: u32 = 5;

/// Handle to an uploaded image. Index 0 is a white pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct ImageId(pub u32);

#[derive(Clone, Copy, Debug)]
pub(crate) enum Cmd {
    Shapes { start: u32, end: u32, image: ImageId },
    Glass { index: u32, probe: u32 },
}

#[derive(Default)]
pub(crate) struct LayerList {
    pub shapes: Vec<ShapeInst>,
    pub glasses: Vec<(GlassInst, Option<u64>)>,
    /// (is_glass, index, image)
    order: Vec<(bool, u32, ImageId)>,
}

/// Flattened frame, consumed by the renderer.
#[derive(Default)]
pub(crate) struct DrawData {
    pub shapes: Vec<ShapeInst>,
    pub glasses: Vec<GlassInst>,
    pub gshapes: Vec<GShapeInst>,
    pub masks: Vec<MaskInst>,
    pub cmds: Vec<Cmd>,
    /// Keys of measured elements, in probe order.
    pub probes: Vec<(u64, [f32; 4])>,
    pub clear: [f32; 4],
    pub light: [f32; 2],
    pub time: f32,
    pub ppp: f32,
    pub quality: crate::gpu::Quality,
}

/// Something that was painted, see [`Context::marks`](crate::Context::marks).
#[cfg(feature = "marks")]
#[derive(Clone, Debug)]
pub struct Mark {
    /// What it is.
    pub what: Painted,
    /// Bounds in points.
    pub rect: Rect,
    /// Nothing of it shows outside of this.
    pub clip: Rect,
    /// Its opacity, from 0 to 1.
    pub alpha: f32,
    /// The layer it is in. Only marks of one layer are in the order they were painted.
    pub layer: usize,
}
/// The kinds of a [`Mark`].
#[cfg(feature = "marks")]
#[derive(Clone, Debug)]
pub enum Painted {
    /// These words.
    Text(Rc<str>),
    /// An icon, by its name.
    Icon(&'static str),
    /// A fill, a picture or glass.
    Cover,
}

#[derive(Default)]
pub(crate) struct Paint {
    #[cfg(feature = "marks")]
    pub marks: Vec<Mark>,
    pub ppp: f32,
    pub layers: Vec<LayerList>,
    pub data: DrawData,
    /// Global material adjustments, from the theme.
    pub glass_tint: f32,
    pub reduce_transparency: bool,
    pub flat: Option<Color>,
    pub software: bool,
    pub increase_contrast: bool,
    /// See [`Context::set_negative`](crate::Context::set_negative).
    pub negative: bool,
}

/// A grey as bright as the other was dark. Colors stay what they are.
fn opposite(c: [f32; 4]) -> [f32; 4] {
    let [r, g, b, a] = c;
    if r.max(g).max(b) - r.min(g).min(b) > 0.15 {
        return c;
    }
    // A thin veil of black shows more than one of white.
    let a = if a < 0.3 && r > 0.5 { a * 0.7 } else { a };
    [1.0 - r, 1.0 - g, 1.0 - b, a]
}

impl Paint {
    pub fn begin(&mut self, ppp: f32) {
        self.ppp = ppp;
        #[cfg(feature = "marks")]
        self.marks.clear();
        for l in &mut self.layers {
            l.shapes.clear();
            l.glasses.clear();
            l.order.clear();
        }
        let d = &mut self.data;
        d.shapes.clear();
        d.glasses.clear();
        d.gshapes.clear();
        d.masks.clear();
        d.cmds.clear();
        d.probes.clear();
    }

    pub fn ensure_layer(&mut self, i: usize) {
        while self.layers.len() <= i {
            self.layers.push(LayerList::default());
        }
    }

    /// Concatenate layers in the given order.
    pub fn flatten(&mut self, order: &[usize]) {
        let d = &mut self.data;
        for &li in order {
            let l = &self.layers[li];
            for &(is_glass, idx, image) in &l.order {
                if is_glass {
                    let (g, key) = l.glasses[idx as usize];
                    let index = d.glasses.len() as u32;
                    d.glasses.push(g);
                    let probe = match key {
                        Some(k) => {
                            let s = d.gshapes[g.shape_start as usize];
                            d.probes.push((
                                k,
                                [
                                    s.center[0] - s.half[0],
                                    s.center[1] - s.half[1],
                                    s.center[0] + s.half[0],
                                    s.center[1] + s.half[1],
                                ],
                            ));
                            d.probes.len() as u32 - 1
                        }
                        None => u32::MAX,
                    };
                    d.cmds.push(Cmd::Glass { index, probe });
                } else {
                    let at = d.shapes.len() as u32;
                    d.shapes.push(l.shapes[idx as usize]);
                    if let Some(Cmd::Shapes { end, image: im, .. }) = d.cmds.last_mut()
                        && *end == at
                        && (*im == image || image.0 == u32::MAX || im.0 == u32::MAX)
                    {
                        *end += 1;
                        if im.0 == u32::MAX {
                            *im = image;
                        }
                    } else {
                        d.cmds.push(Cmd::Shapes { start: at, end: at + 1, image });
                    }
                }
            }
        }
        for c in &mut d.cmds {
            if let Cmd::Shapes { image, .. } = c
                && image.0 == u32::MAX
            {
                *image = ImageId(0);
            }
        }
    }
}

/// Marks a shape that does not care which image is bound.
pub(crate) const ANY_IMAGE: ImageId = ImageId(u32::MAX);

/// The largest corner radius of glass drawn as a plain surface.
pub(crate) const FLAT_RADIUS: f32 = 8.0;

/// Draws shapes, text, images and glass into one layer. Get one from
/// [`Ui::painter`](crate::Ui::painter) or
/// [`Context::painter`](crate::Context::painter). All positions are in points.
pub struct Painter<'a> {
    pub(crate) paint: &'a mut Paint,
    pub(crate) text: &'a mut TextEngine,
    /// The layer painted into.
    pub layer: usize,
    /// Nothing is painted outside this rectangle.
    pub clip: Rect,
    /// Mask applied to everything painted. 0 is none.
    pub mask: u32,
    /// Opacity of everything painted, from 0 to 1.
    pub opacity: f32,
    /// Inside [`Context::hidden`](crate::Context::hidden): nothing is painted.
    pub(crate) hidden: bool,
    /// See [`Painter::turned`].
    pub(crate) turn: f32,
}

/// How much of a cluster has the second color of [`Painter::text_sung`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lit {
    /// All of it, by this much.
    Part(f32),
    /// Up to `at`, in points from the left of the layout. The colors blend within `soft` points on
    /// both sides of it. Where that is negative the text is sung from right to left.
    Edge {
        /// Middle of the blend.
        at: f32,
        /// Half its width.
        soft: f32,
    },
}
/// How a cluster looks while it is sung, see [`Painter::text_sung`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sung {
    /// How much of it is sung.
    pub lit: Lit,
    /// How far it rises, in em.
    pub lift: f32,
    /// How much larger it is, around `center` on the baseline.
    pub grow: f32,
    /// In points from the left of the layout.
    pub center: f32,
}
impl Default for Sung {
    fn default() -> Self {
        Self { lit: Lit::Part(0.0), lift: 0.0, grow: 0.0, center: 0.0 }
    }
}
impl Sung {
    /// The same for a layout that lies `dx` points further to the right and is `size` times as large.
    pub fn beside(self, dx: f32, size: f32) -> Self {
        let lit = match self.lit {
            Lit::Edge { at, soft } => Lit::Edge { at: at - dx, soft },
            lit => lit,
        };
        Self { lit, lift: self.lift / size, center: self.center - dx, grow: self.grow }
    }
}

#[allow(missing_docs)]
#[derive(Default)]
pub struct Picture {
    shapes: Vec<(ShapeInst, ImageId)>,
    ppp: f32,
}

#[allow(missing_docs)]
#[derive(Clone, Debug)]
pub struct Shred {
    pub rect: Rect,
    pub column: i32,
    pub row: i32,
    shapes: Vec<u32>,
}

#[allow(missing_docs)]
impl Picture {
    pub fn clear(&mut self) {
        self.shapes.clear()
    }

    pub fn cut(&self, area: Rect, side: f32) -> Vec<Shred> {
        let s = self.ppp;
        let side = (side * s).round().max(1.0);
        let (x, y) = ((area.min.x * s).floor(), (area.min.y * s).floor());
        let columns = ((area.max.x * s - x) / side).ceil().max(0.0) as i32;
        let rows = ((area.max.y * s - y) / side).ceil().max(0.0) as i32;
        let mut found = vec![vec![]; (columns * rows) as usize];
        for (n, (shape, _)) in self.shapes.iter().enumerate() {
            let (r, c) = (shape.reach(), shape.clip);
            let first = |a: f32, b: f32, from: f32| (((a.max(b) - from) / side).floor() as i32).max(0);
            let last = |a: f32, b: f32, from: f32, most: i32| (((a.min(b) - from) / side).ceil() as i32).min(most);
            for row in first(r[1], c[1], y)..last(r[3], c[3], y, rows) {
                for column in first(r[0], c[0], x)..last(r[2], c[2], x, columns) {
                    found[(row * columns + column) as usize].push(n as u32)
                }
            }
        }
        let place = |n: i32| {
            let min = vec2(x + (n % columns) as f32 * side, y + (n / columns) as f32 * side);
            Rect { min: min * (1.0 / s), max: (min + Vec2::splat(side)) * (1.0 / s) }
        };
        found
            .into_iter()
            .enumerate()
            .filter(|(_, shapes)| !shapes.is_empty())
            .map(|(n, shapes)| Shred { rect: place(n as i32), column: n as i32 % columns, row: n as i32 / columns, shapes })
            .collect()
    }
}

impl ShapeInst {
    fn reach(&self) -> [f32; 4] {
        let r = self.rect;
        let e = if self.kind == RRECT { self.soft * 2.5 } else { 0.0 } + self.stroke;
        // The near side of a leaning one is larger.
        let e = if self.kind == LEANING { e + 0.25 * (r[2] - r[0]).max(r[3] - r[1]) } else { e };
        // The corners of a turned one reach further.
        let e = if self.turn != 0.0 { e * 1.5 + 0.5 * (r[2] - r[0]).max(r[3] - r[1]) } else { e };
        [r[0].min(r[2]) - e, r[1].min(r[3]) - e, r[0].max(r[2]) + e, r[1].max(r[3]) + e]
    }
}

/// How far the edges of a mask fade out, in points. 0 is a hard edge.
#[derive(Clone, Copy, Debug, Default)]
pub struct Feather {
    /// Fade at the left edge.
    pub left: f32,
    /// Fade at the top edge.
    pub top: f32,
    /// Fade at the right edge.
    pub right: f32,
    /// Fade at the bottom edge.
    pub bottom: f32,
}

impl Painter<'_> {
    #[allow(missing_docs)]
    pub fn painted(&self) -> usize {
        self.paint.layers[self.layer].order.len()
    }

    #[allow(missing_docs)]
    pub fn copy_since(&self, from: usize, to: &mut Picture) {
        let l = &self.paint.layers[self.layer];
        to.ppp = self.paint.ppp;
        to.shapes.extend(l.order[from..].iter().filter(|o| !o.0).map(|o| (l.shapes[o.1 as usize], o.2)))
    }

    #[allow(missing_docs)]
    pub fn move_since(&mut self, from: usize, to: &mut Picture) {
        self.copy_since(from, to);
        self.paint.layers[self.layer].order.truncate(from)
    }

    #[allow(missing_docs)]
    pub fn shred(&mut self, picture: &Picture, shred: &Shred, by: Vec2, size: f32, seen: f32) {
        if self.hidden || seen <= 0.0 || picture.ppp != self.paint.ppp {
            return;
        }
        let whole = self.px(self.clip);
        let cell = self.px(shred.rect);
        let (dx, dy) = (by.x * picture.ppp, by.y * picture.ppp);
        let less = (cell[2] - cell[0]) * 0.5 * (1.0 - size);
        for n in &shred.shapes {
            let (mut s, image) = picture.shapes[*n as usize];
            let c = s.clip;
            s.clip = [
                (c[0].max(cell[0] + less) + dx).max(whole[0]),
                (c[1].max(cell[1] + less) + dy).max(whole[1]),
                (c[2].min(cell[2] - less) + dx).min(whole[2]),
                (c[3].min(cell[3] - less) + dy).min(whole[3]),
            ];
            if s.clip[0] >= s.clip[2] || s.clip[1] >= s.clip[3] {
                continue;
            }
            for (at, by) in s.rect.iter_mut().zip([dx, dy, dx, dy]) {
                *at += by
            }
            s.mask = self.mask;
            s.color[3] *= seen * self.opacity;
            s.color2[3] *= seen * self.opacity;
            let l = &mut self.paint.layers[self.layer];
            l.order.push((false, l.shapes.len() as u32, image));
            l.shapes.push(s)
        }
    }

    fn px(&self, r: Rect) -> [f32; 4] {
        let s = self.paint.ppp;
        [r.min.x * s, r.min.y * s, r.max.x * s, r.max.y * s]
    }

    fn base(&self, r: Rect, color: Color) -> ShapeInst {
        ShapeInst {
            rect: self.px(r),
            uv: [0.0; 4],
            color: color.fade(self.opacity).to_array(),
            color2: color.fade(self.opacity).to_array(),
            radius: [0.0; 2],
            stroke: 0.0,
            soft: 0.0,
            clip: self.px(self.clip),
            kind: RRECT,
            mask: self.mask,
            power: 2.0,
            turn: 0.0,
        }
    }

    #[cfg(feature = "marks")]
    fn mark(&mut self, what: Painted, rect: Rect, alpha: f32) {
        self.paint.marks.push(Mark { what, rect, clip: self.clip, alpha, layer: self.layer })
    }

    fn push(&mut self, mut s: ShapeInst, image: ImageId) {
        if self.hidden || (s.color[3] <= 0.0 && s.color2[3] <= 0.0) {
            return;
        }
        #[cfg(feature = "marks")]
        if matches!(s.kind, RRECT | IMAGE | NV12 | SOFT_IMAGE) && s.stroke == 0.0 && s.soft == 0.0 {
            let [x0, y0, x1, y1] = s.rect.map(|v| v / self.paint.ppp);
            self.mark(Painted::Cover, Rect { min: vec2(x0, y0), max: vec2(x1, y1) }, s.color[3].max(s.color2[3]));
        }
        // Pictures and shadows are the same in light and dark.
        if self.paint.negative && s.soft == 0.0 && matches!(s.kind, RRECT | GLYPH | ARC | LINE) {
            (s.color, s.color2) = (opposite(s.color), opposite(s.color2));
        }
        if matches!(s.kind, RRECT | IMAGE) {
            s.turn = self.turn
        }
        let (r, c) = (s.reach(), s.clip);
        if r[2] < c[0] || r[3] < c[1] || r[0] > c[2] || r[1] > c[3] {
            return;
        }
        let l = &mut self.paint.layers[self.layer];
        l.order.push((false, l.shapes.len() as u32, image));
        l.shapes.push(s);
    }

    fn round(&self, s: &mut ShapeInst, r: Rect, corner: Corner) {
        let (rad, n) = corner.resolve(r.size());
        s.radius = [rad.x * self.paint.ppp, rad.y * self.paint.ppp];
        s.power = n;
    }

    /// Adds a mask and returns its number, for [`Painter::with_mask`]. Paint
    /// shows inside `rect`, or outside with `invert`. `feather` fades the
    /// edges of the rectangle.
    ///
    /// The new mask is combined with the painter's current mask, so content a
    /// widget masks for itself still fades at the edge of a scroll area.
    pub fn add_mask(&mut self, rect: Rect, corner: impl Into<Corner>, invert: bool, feather: Feather) -> u32 {
        let (rad, n) = corner.into().resolve(rect.size());
        let s = self.paint.ppp;
        let f = feather;
        let m = MaskInst {
            rect: self.px(rect),
            radius: [rad.x * s, rad.y * s],
            power: n,
            invert: invert as u32 as f32,
            feather: [f.left * s, f.top * s, f.right * s, f.bottom * s],
            parent: self.mask,
            soft: 0.,
            pad: [0; 2],
        };
        self.paint.data.masks.push(m);
        self.paint.data.masks.len() as u32
    }

    /// Like [`Painter::add_mask`], but fades by `soft` points along the whole
    /// outline, so that a round shape is as soft everywhere. A [`Feather`]
    /// only knows the straight sides.
    pub fn add_soft_mask(&mut self, rect: Rect, corner: impl Into<Corner>, soft: f32) -> u32 {
        let mask = self.add_mask(rect, corner, false, Feather::default());
        self.paint.data.masks[mask as usize - 1].soft = soft * self.paint.ppp;
        mask
    }

    /// Runs `f` with `mask` applied to everything it paints.
    pub fn with_mask(&mut self, mask: u32, f: impl FnOnce(&mut Painter)) {
        let old = std::mem::replace(&mut self.mask, mask);
        f(self);
        self.mask = old;
    }

    /// Fills a rectangle.
    pub fn fill(&mut self, rect: Rect, corner: impl Into<Corner>, color: Color) {
        let mut s = self.base(rect, color);
        self.round(&mut s, rect, corner.into());
        self.push(s, ANY_IMAGE);
    }

    /// Fills a rectangle with a linear gradient from `start` to `end`.
    /// `direction` is in coordinates where the rectangle runs from 0 to 1, so
    /// `vec2(0.0, 1.0)` goes from top to bottom.
    pub fn gradient(
        &mut self,
        rect: Rect,
        corner: impl Into<Corner>,
        start: Color,
        end: Color,
        direction: Vec2,
    ) {
        let mut s = self.base(rect, start);
        self.round(&mut s, rect, corner.into());
        s.color2 = end.fade(self.opacity).to_array();
        s.uv = [direction.x, direction.y, 0.0, 0.0];
        self.push(s, ANY_IMAGE);
    }

    /// Draws the outline of a rectangle, centered on its edge.
    pub fn stroke(&mut self, rect: Rect, corner: impl Into<Corner>, width: f32, color: Color) {
        let mut s = self.base(rect, color);
        self.round(&mut s, rect, corner.into());
        s.stroke = (width * self.paint.ppp).max(0.75);
        self.push(s, ANY_IMAGE);
    }

    /// Draws a soft shadow of a rectangle, blurred by `softness` points.
    pub fn shadow(&mut self, rect: Rect, corner: impl Into<Corner>, softness: f32, color: Color) {
        let mut s = self.base(rect, color);
        self.round(&mut s, rect, corner.into());
        s.soft = softness * self.paint.ppp;
        self.push(s, ANY_IMAGE);
    }

    /// Draws a line from `from` to `to` with round ends.
    pub fn line(&mut self, from: Vec2, to: Vec2, width: f32, color: Color) {
        let mut s = self.base(Rect { min: from, max: to }, color);
        s.stroke = (width * 0.5 * self.paint.ppp).max(0.35);
        s.kind = LINE;
        self.push(s, ANY_IMAGE);
    }

    /// Draws an arc with round ends around `center`. Angles are in radians,
    /// clockwise from the right. The color runs from `start_color` to
    /// `end_color` along the arc.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(
        &mut self,
        center: Vec2,
        radius: f32,
        width: f32,
        start: f32,
        sweep: f32,
        start_color: Color,
        end_color: Color,
    ) {
        let mut s = self.base(Rect::from_center_size(center, Vec2::splat(radius * 2.0)), start_color);
        s.color2 = end_color.fade(self.opacity).to_array();
        s.radius = [start, sweep.clamp(0.0, std::f32::consts::TAU)];
        s.stroke = width * 0.5 * self.paint.ppp;
        s.kind = ARC;
        self.push(s, ANY_IMAGE);
    }

    /// GPU backdrop. The caller supplies four smooth oscillators so that
    /// motion can pause independently of the renderer's global clock.
    pub fn waves(&mut self, rect: Rect, darkness: f32, motion: [f32; 4]) {
        let mut s = self.base(rect, Color::gray(darkness));
        s.kind = WAVES;
        s.uv = [0., 0., 1., 1.];
        s.color2 = motion;
        self.push(s, ANY_IMAGE);
    }

    /// Display only the visible luma rectangle of a streamed NV12 surface.
    pub fn video_nv12(&mut self, rect: Rect, image: ImageId, width: u32, height: u32) {
        let mut s = self.base(rect, Color::WHITE);
        s.uv = [0., 0., width as f32, height as f32];
        s.kind = NV12;
        self.push(s, image);
    }

    /// Draws the part `uv` (0 to 1 on both axes) of an image into `rect`,
    /// multiplied by `tint`.
    pub fn image(&mut self, rect: Rect, corner: impl Into<Corner>, image: ImageId, uv: Rect, tint: Color) {
        let mut s = self.base(rect, tint);
        self.round(&mut s, rect, corner.into());
        s.uv = [uv.min.x, uv.min.y, uv.max.x, uv.max.y];
        s.kind = IMAGE;
        self.push(s, image);
    }

    /// Draws an image as a plate that leans in space, by `lean.x` radians around its horizontal axis and
    /// by `lean.y` around its vertical one, seen from `eye` points away. A positive `lean.x` moves the
    /// upper edge back, and a positive `lean.y` the right one. A light lies on it, as strong as `glare`,
    /// that wanders while it leans by up to `most`.
    #[allow(clippy::too_many_arguments)]
    pub fn leaning(&mut self, rect: Rect, image: ImageId, uv: Rect, tint: Color, lean: Vec2, eye: f32, most: f32, glare: f32) {
        let mut s = self.base(rect, tint);
        s.uv = [uv.min.x, uv.min.y, uv.max.x, uv.max.y];
        s.color2 = [lean.x, lean.y, eye * self.paint.ppp, glare];
        s.radius = [most, 0.0];
        s.kind = LEANING;
        self.push(s, image);
    }

    /// Draws an image with progressive vertical blur, top dark scrim, and tint fade in one pass
    /// by sampling its GPU mipmap pyramid with bicubic filtering.
    ///
    /// - `tint`: page tint color (`tint.a` is the overall opacity of the drawn image).
    /// - `base_blur`, `bottom_blur`: uniform and lower-edge blur radii in points.
    /// - `blur_start`, `tint_start`: normalized vertical positions (`0..1`) where the bottom blur
    ///   and bottom tint gradient begin.
    /// - `fade`: uniform blend (`0..1`) toward `tint.rgb`.
    /// - `scrim_height`, `scrim_alpha`: top darkening gradient height in points and top opacity.
    #[allow(clippy::too_many_arguments)]
    pub fn soft_image(
        &mut self,
        rect: Rect,
        image: ImageId,
        uv: Rect,
        tint: Color,
        base_blur: f32,
        bottom_blur: f32,
        blur_start: f32,
        tint_start: f32,
        fade: f32,
        scrim_height: f32,
        scrim_alpha: f32,
    ) {
        if tint.a * self.opacity <= 0.0 {
            return;
        }
        let ppp = self.paint.ppp;
        let mut s = self.base(rect, tint);
        s.uv = [uv.min.x, uv.min.y, uv.max.x, uv.max.y];
        s.color2 = [base_blur.max(0.0) * ppp, bottom_blur.max(0.0) * ppp, blur_start, fade.clamp(0.0, 1.0)];
        s.radius = [scrim_height.max(0.0) * ppp, scrim_alpha.clamp(0.0, 1.0)];
        s.power = tint_start;
        s.kind = SOFT_IMAGE;
        self.push(s, image);
    }

    /// Turns the fills, gradients, outlines, shadows and images that `f` paints
    /// by `angle` radians to the right, each around its own center. The clip
    /// and the masks stay where they are, and so does everything else.
    pub fn turned(&mut self, angle: f32, f: impl FnOnce(&mut Painter)) {
        let old = std::mem::replace(&mut self.turn, angle);
        f(self);
        self.turn = old
    }

    /// Draws laid out text with its top left corner at `position`.
    pub fn text(&mut self, position: Vec2, layout: &Rc<TextLayout>, color: Color) {
        self.text_scaled(position, layout, color, 1.0, position);
    }

    /// Draws text scaled around `origin`. It is rasterized close to its final
    /// size, so it stays sharp while a control grows or shrinks.
    pub fn text_scaled(
        &mut self,
        position: Vec2,
        layout: &Rc<TextLayout>,
        color: Color,
        scale: f32,
        origin: Vec2,
    ) {
        self.text_sung(position, layout, [color; 2], scale, origin, |_| Sung::default());
    }

    /// Text that turns from the first color into the second while it is sung. `look` takes the
    /// UTF-8 offset of a cluster.
    pub fn text_sung(
        &mut self,
        position: Vec2,
        layout: &Rc<TextLayout>,
        colors: [Color; 2],
        scale: f32,
        origin: Vec2,
        look: impl Fn(usize) -> Sung,
    ) {
        let (pos, l, c, about) = (position, layout, colors[0], origin);
        if self.hidden || c.a.max(colors[1].a) * self.opacity <= 0.002 {
            return;
        }
        let ppp = self.paint.ppp;
        let moving = (scale - 1.0).abs() > 1e-3;
        let want = l.font_size * ppp * scale;
        let px = if moving { (want * 2.0).round().max(2.0) * 0.5 } else { l.font_size * ppp };
        let residual = if moving { want / px } else { 1.0 };
        let about_px = about * ppp;
        // Text wholly outside the clip is not rasterized at all, and glyphs
        // outside it are skipped before they reach the atlas.
        let clip = self.clip;
        let margin = l.font_size * scale.max(1.0) * 1.5;
        let corners = [pos, pos + l.size].map(|p| about + (p - about) * scale);
        let bounds = Rect { min: corners[0].min(corners[1]), max: corners[0].max(corners[1]) };
        if !bounds.expand(margin).intersects(&clip) {
            return;
        }
        #[cfg(feature = "marks")]
        self.mark(Painted::Text(l.text.clone()), bounds, c.a.max(colors[1].a) * self.opacity);
        let near = clip.expand(margin);
        // From points in the layout to pixels on the screen.
        let across = |x: f32| (about.x + (pos.x + x - about.x) * scale) * ppp;
        for g in &l.glyphs {
            let at_pt = about + (pos + g.pos - about) * scale;
            if !near.contains(at_pt) {
                continue;
            }
            // Baselines sit on whole pixels at rest. While scaled, the glyph
            // moves away from that same snapped place, so the text lands
            // exactly where it rests and never hops by a fraction of a pixel
            // when the scale reaches 1.
            let mut rest = (pos + g.pos) * ppp;
            rest.y = rest.y.round();
            let at = if moving { about_px + (rest - about_px) * scale } else { rest };
            let Some((e, o)) = self.text.glyph(g, px, at) else { continue };
            // Shift the already rasterized quad, keeping kerning, joins and
            // atlas keys unchanged as a cluster rises and settles.
            let sung = look(g.start);
            let mut min = if moving { at + (o - at + e.offset) * residual } else { o + e.offset };
            let mut max = min + e.size * residual;
            if sung.grow != 0.0 {
                let about = vec2(across(sung.center), at.y);
                (min, max) = (min + (min - about) * sung.grow, max + (max - about) * sung.grow);
            }
            min.y -= sung.lift * want;
            max.y -= sung.lift * want;
            let mut s = self.base(Rect::default(), c);
            s.rect = [min.x, min.y, max.x, max.y];
            s.uv = e.uv;
            s.kind = if e.color { SPRITE } else { GLYPH };
            match sung.lit {
                Lit::Part(part) if part > 0.0 => {
                    s.color = colors[0].lerp(colors[1], part.min(1.0)).fade(self.opacity).to_array();
                }
                Lit::Part(_) => (),
                Lit::Edge { at, soft } => {
                    let (x, reach) = (across(at), (soft.abs() * scale * ppp).max(0.5));
                    // On the left is what was sung, from right to left it is the other way round.
                    let [left, right] = if soft < 0.0 { colors } else { [colors[1], colors[0]] };
                    let pick = |c: Color| c.fade(self.opacity).to_array();
                    if x - reach >= max.x || e.color && x >= (min.x + max.x) * 0.5 {
                        s.color = pick(left);
                    } else if x + reach <= min.x || e.color {
                        s.color = pick(right);
                    } else {
                        // Glyphs don't use corner radii, so the edge and half its width go there.
                        (s.color, s.color2) = (pick(right), pick(left));
                        s.radius = [x, reach];
                    }
                }
            }
            self.push(s, ANY_IMAGE);
        }
    }

    /// Draws text centered in `rect`, scaled around the center.
    pub fn text_centered(&mut self, rect: Rect, layout: &Rc<TextLayout>, color: Color, scale: f32) {
        let pos = rect.center() - layout.size * 0.5;
        self.text_scaled(pos, layout, color, scale, rect.center());
    }

    /// Draws an icon `size` points wide, centered on `center`.
    pub fn icon(&mut self, center: Vec2, size: f32, icon: Icon, color: Color) {
        if self.hidden || !Rect::from_center_size(center, Vec2::splat(size)).intersects(&self.clip) {
            return;
        }
        #[cfg(feature = "marks")]
        self.mark(Painted::Icon(icon.name()), Rect::from_center_size(center, Vec2::splat(size)), color.a * self.opacity);
        let c = color;
        let want = size * self.paint.ppp;
        // Even pixel sizes; small residual scale while animating.
        let px = ((want / 2.0).round() * 2.0).max(4.0);
        let Some(e) = self.text.icon(icon, px as u32) else { return };
        let at = center * self.paint.ppp;
        let mut min = at - Vec2::splat(want * 0.5);
        if (want - px).abs() < 0.51 {
            min = vec2(min.x.round(), min.y.round());
        }
        let mut s = self.base(Rect::default(), c);
        s.rect = [min.x, min.y, min.x + want, min.y + want];
        s.uv = e.uv;
        s.kind = GLYPH;
        self.push(s, ANY_IMAGE);
    }

    /// [`Icon::Shuffle`] while its arrows go forward once and the next ones take their place, from 0
    /// to 1. At both ends it looks like the icon.
    pub fn shuffle(&mut self, center: Vec2, size: f32, part: f32, color: Color) {
        use crate::icon::shuffle;
        let step = (part.clamp(0.0, 1.0) * shuffle::STEPS as f32).round() as u32;
        if step == 0 || step == shuffle::STEPS {
            return self.icon(center, size, Icon::Shuffle, color);
        }
        if self.hidden || !Rect::from_center_size(center, Vec2::splat(size * 1.4)).intersects(&self.clip) {
            return;
        }
        // The same grid as that of the icon, so that nothing jumps when it stops.
        let want = size * self.paint.ppp;
        let px = ((want / 2.0).round() * 2.0).max(4.0);
        let Some(e) = self.text.arrows(step, px as u32) else { return };
        let mut min = center * self.paint.ppp - Vec2::splat(want * 0.5);
        if (want - px).abs() < 0.51 {
            min = vec2(min.x.round(), min.y.round());
        }
        let around = shuffle::margin(px as u32) as f32 * want / px;
        let mut s = self.base(Rect::default(), color);
        s.rect = [min.x - around, min.y - around, min.x + want + around, min.y + want + around];
        s.uv = e.uv;
        s.kind = GLYPH;
        self.push(s, ANY_IMAGE);
    }

    /// Blurs what is already painted under `rect` by `radius` points, on
    /// this layer and below. Use it to soften content while it appears or
    /// disappears. A radius below half a point does nothing.
    ///
    /// ```
    /// # use rust_glass::prelude::*;
    /// # fn f(ui: &mut Ui, appear: f32) {
    /// let rect = ui.allocate(vec2(200.0, 80.0));
    /// ui.label("Fading in");
    /// // Sharp once `appear` reaches 1.
    /// ui.painter().blur(rect, 12.0, 10.0 * (1.0 - appear));
    /// # }
    /// ```
    pub fn blur(&mut self, rect: Rect, corner: impl Into<Corner>, radius: f32) {
        if radius < 0.5 {
            return;
        }
        let opacity = std::mem::replace(&mut self.opacity, 1.0);
        self.glass(&Glass::new(rect, corner, Material::blur(radius)));
        self.opacity = opacity;
    }

    /// Glass as a plain surface, see [`Theme::flat`](crate::Theme::flat).
    fn flat_glass(&mut self, g: &Glass, face: Color) {
        const RADIUS: f32 = FLAT_RADIUS;
        let m = &g.material;
        let there = g.presence * g.opacity;
        // A lens only bends what is painted already. Without a color of its own nothing is left of it.
        let lens = m.glass_tint_response < 0.1;
        for sh in &g.shapes {
            let tint = sh.tint.or(m.tint);
            let color = match tint {
                Some(t) if lens => t.alpha(1.0),
                Some(t) => face.lerp(t.alpha(1.0), t.a),
                None if lens => continue,
                None => face,
            };
            let corner = match sh.corner {
                Corner::Radius(r) => Corner::Radius(r.min(RADIUS)),
                corner => corner,
            };
            // Controls lie flat, only what floats over the content casts a shadow.
            if m.shadow > 0.2 {
                let under = sh.rect.translate(vec2(0.0, m.shadow_y * 0.5));
                self.shadow(under, corner, m.shadow_radius, Color::black(0.5 * there));
            }
            self.fill(sh.rect, corner, color.fade(there));
        }
    }

    /// Paints a glass element. It bends and blurs everything painted before
    /// it, on this layer and below.
    pub fn glass(&mut self, g: &Glass) {
        if self.hidden || g.presence.min(g.opacity) <= 0.001 || g.shapes.is_empty() || self.opacity <= 0.001 {
            return;
        }
        if let Some(face) = self.paint.flat {
            return self.flat_glass(g, face);
        }
        #[cfg(feature = "marks")]
        if !self.paint.software {
            for sh in &g.shapes {
                self.mark(Painted::Cover, sh.rect, g.presence.min(g.opacity) * self.opacity);
            }
        }
        let s = self.paint.ppp;
        let m: &Material = &g.material;
        // WARP executes the blur pyramid and refraction on CPU. Keep the
        // original geometry, clipping, theme and input with a single tint pass.
        if self.paint.software {
            let base = Color::hex(0xf3f7ff).lerp(Color::hex(0x121e3a),g.darkness);
            for sh in &g.shapes {
                let lens = m.glass_tint_response < 0.1 || m.blur <= 0.01;
                let opacity = if lens { 0.10 } else if self.paint.reduce_transparency { 1.0 } else { 0.80 };
                let tint = sh.tint.or(m.tint).unwrap_or(base.alpha(opacity));
                let there = g.presence * g.opacity;
                self.fill(sh.rect, sh.corner, tint.fade(there));
                self.stroke(sh.rect, sh.corner, 1.0, Color::white(0.25 * there));
            }
            return;
        }
        // The setting runs from clear over the preset to fully tinted.
        let setting = self.paint.glass_tint.clamp(0.0, 1.0);
        let preset = crate::theme::Theme::DEFAULT_GLASS_TINT;
        let frost = ((setting - preset) / (1.0 - preset)).max(0.0) * m.glass_tint_response;
        let clear = ((preset - setting) / preset).max(0.0) * m.glass_tint_response;
        let solid_ui = if self.paint.reduce_transparency { m.glass_tint_response } else { 0.0 };
        let presence = g.presence * self.opacity;
        let start = self.paint.data.gshapes.len() as u32;
        let mut min_half = f32::MAX;
        for sh in &g.shapes {
            let size = sh.rect.size().max(Vec2::splat(0.5));
            let (rad, n) = sh.corner.resolve(size);
            let c = sh.rect.center();
            min_half = min_half.min(size.x.min(size.y) * 0.5);
            let tint = sh.tint.or(m.tint).unwrap_or(Color::TRANSPARENT);
            // Do not let a missing tint drag neighbours towards black.
            let tint = if tint.a <= 0.0 { m.tint.unwrap_or(Color::WHITE).alpha(0.0) } else { tint };
            // The white thumbs of switches and sliders are white on light surfaces too.
            let thumb = tint.luma() > 0.9;
            let tint = if self.paint.negative && !thumb { opposite(tint.to_array()) } else { tint.to_array() };
            self.paint.data.gshapes.push(GShapeInst {
                center: [c.x * s, c.y * s],
                half: [size.x * 0.5 * s, size.y * 0.5 * s],
                radius: [rad.x * s, rad.y * s],
                power: n,
                pad: 0.0,
                tint,
            });
        }
        // The curved part cannot be wider than the element, and the bend scales
        // with it so small controls keep the same look.
        let max_depth = min_half * 0.98;
        let k = (max_depth / m.depth.max(0.1)).min(1.0);
        let depth = m.depth * k;
        let refraction = m.refraction * k.max(0.35) * presence;

        let d = if self.paint.negative { 1.0 - g.darkness } else { g.darkness };
        let mut lo = lerp(m.light_range.0, m.dark_range.0, d);
        let mut hi = lerp(m.light_range.1, m.dark_range.1, d);
        let solid = (solid_ui * 0.9).max(frost * 0.72);
        let target = lerp(0.97, 0.13, d);
        if m.tint.is_none() {
            lo *= 1.0 - 0.05 * clear;
            hi = lerp(hi, 1.0, 0.25 * clear);
        }
        // The frost setting moves from clear to fully tinted.
        if m.tint.is_none() || m.tint_follow > 0.5 {
            lo = lerp(lo, target, solid);
            hi = lerp(hi, lerp(1.0, 0.18, d), solid);
        }
        let blur = m.blur * (1.0 + frost * 1.5) * (1.0 - 0.62 * clear) + 12.0 * solid_ui;
        let veil = m.veil * (1.0 - smoothstep(0.0, VEIL_BLUR, blur));
        lo = lerp(lo, lerp(0.94, 0.09, d), veil);
        hi = lerp(hi, lerp(1.0, 0.17, d), veil);
        let bounds = g.bounds();
        let grow = m.shadow_radius * 2.0 + m.shadow_y.abs() + 3.0;
        let shadow = (m.shadow * (1.0 + g.shadow_boost)).min(0.6);
        // Stronger edges, except on glass that has no edge at all.
        let hc = if self.paint.increase_contrast && m.rim > 0.0 { 0.5 } else { 0.0 };
        let c = bounds.center();
        // The light of a press covers small controls and stays a spot on
        // large ones.
        let (glow_at, glow) = g.glow.unwrap_or((c, 0.0));
        let glow_radius = (bounds.width().max(bounds.height()) * 0.5).clamp(22.0, 70.0);
        let inst = GlassInst {
            bounds: self.px(bounds.expand(grow + g.fuse * 0.3)),
            clip: self.px(self.clip),
            tint: [m.sideways, m.corner_dispersion, d, m.tint_follow],
            shape_start: start,
            shape_count: g.shapes.len() as u32,
            mask: self.mask,
            fuse: g.fuse * s,
            inner_amount: refraction * s,
            inner_height: depth * s,
            outer_amount: m.outer_refraction * k * presence * s,
            outer_height: m.outer_depth * k * s,
            dispersion: m.dispersion,
            blur: blur * s * presence.sqrt(),
            magnify: lerp(1.0, m.magnify, presence),
            opacity: presence,
            face_lo: lo,
            face_hi: hi,
            saturation: m.saturation,
            light_bend: g.light_bend,
            rim: (m.rim * lerp(1.0, 0.72, d)).min(1.0),
            rim_width: m.rim_width * s.max(1.0),
            dark_edge: (m.dark_edge + hc).min(0.9),
            light_spill: m.light_spill * presence,
            inner_glow: m.inner_glow * lerp(1.0, 0.6, d),
            inner_shadow: m.inner_shadow,
            brightness: g.brightness,
            rim_base: m.rim_base,
            pinch: m.pinch * k * presence * s,
            pinch_width: m.pinch_width * k * s,
            origin: [c.x * s, c.y * s],
            shadow: shadow * presence,
            shadow_radius: m.shadow_radius * s,
            shadow_y: m.shadow_y * s,
            shadow_tint: m.shadow_tint,
            glow_pos: [glow_at.x * s, glow_at.y * s],
            glow: glow * presence,
            glow_radius: glow_radius * s,
            interior: [0.0; 4],
            gone: [1.0 - g.opacity, 0.0, 0.0, 0.0],
        };
        let l = &mut self.paint.layers[self.layer];
        l.order.push((true, l.glasses.len() as u32, ImageId(0)));
        l.glasses.push((inst, g.stat_key));
    }
}
