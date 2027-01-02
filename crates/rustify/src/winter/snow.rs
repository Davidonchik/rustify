// SPDX-FileCopyrightText: 2026-2027 Davidonchik
// SPDX-License-Identifier: LicenseRef-Rustify-1.0
// See Schedule A.1 in docs/licensing-v1/LICENSE.md.
//! A short height field per visible ledge, in the widget's local coordinates.
//! No window-size bitmap, hit testing, or dependence on accessible labels.
use super::*;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Control {
    Play,
    Previous,
    Next,
    Seek,
    Slider,
    Other,
}

#[derive(Clone, Copy)]
enum Shape {
    Rim(f32), // corner radius in layout points
    Switch,
    Disc,
    Glyph(Icon),
    Track { value: f32, knob: f32 },
}

#[derive(Clone, Copy)]
struct Surface {
    id: Id,
    area: Rect,
    shape: Shape,
    kind: Control,
    shake: bool,
    clip: Rect,
    layer: usize,
    mask: u32,
    opacity: f32,
}

impl Surface {
    fn radius(self) -> f32 {
        let half = 0.5 * self.area.height().min(self.area.width());
        match self.shape {
            Shape::Disc | Shape::Switch => half,
            Shape::Rim(r) => r.min(half),
            _ => 0.,
        }
    }

    // Snow slides off steep sides. On round buttons a cap follows the upper arc,
    // not the rectangular area that receives pointer events.
    fn span(self) -> (f32, f32) {
        let inset = self.radius() * 0.40;
        (self.area.left() + inset, self.area.width() - 2. * inset)
    }

    fn base(self, x: f32) -> f32 {
        let b = self.area;
        let r = self.radius();
        let dx = ((x - b.center().x).abs() - (b.width() * 0.5 - r)).max(0.);
        let y = b.top() + r - (r * r - dx * dx).max(0.).sqrt();
        let Shape::Glyph(icon) = self.shape else {
            return y;
        };
        let t = (x - b.left()) / b.width();
        let slope = match icon {
            Icon::Play => t,
            Icon::Backward | Icon::SkipBack => 1. - (t * 2.).fract(),
            Icon::Forward | Icon::SkipForward => (t * 2.).fract(),
            Icon::Volume | Icon::VolumeLow | Icon::VolumeX => 1. - t,
            _ => 0.25 * (t - 0.5).abs(),
        };
        y + slope * b.height() * 0.33
    }

    fn handle(self) -> Option<(f32, f32)> {
        if let Shape::Track { value, knob } = self.shape {
            let (left, w) = self.span();
            Some((
                left + knob + value.clamp(0., 1.) * (w - 2. * knob).max(0.),
                knob,
            ))
        } else {
            None
        }
    }

    fn max_depth(self) -> f32 {
        match self.shape {
            Shape::Track { .. } => 2.2,
            Shape::Glyph(_) => 3.2,
            Shape::Switch | Shape::Disc => 4.7,
            Shape::Rim(_) => (self.area.width().sqrt() * 0.44).clamp(3.2, 10.5),
        }
    }
}

type Surfaces = Rc<RefCell<Vec<Surface>>>;

fn register(ui: &mut Ui, id: Id, area: Rect, shape: Shape, kind: Control, shake: bool) {
    if !ui.enabled || ui.opacity < 0.05 || area.width() < 7. || area.height() <= 0. {
        return;
    }
    let clip = ui.clip.intersect(ui.ctx.screen);
    if !area.intersects(&clip) || area.top() < clip.top() - 0.5 {
        return;
    }
    if let Some(list) = ui.ctx.try_get::<Surfaces>(Id::new("weather")) {
        list.borrow_mut().push(Surface {
            id,
            area,
            shape,
            kind,
            shake,
            clip,
            layer: ui.layer,
            mask: ui.mask,
            opacity: ui.opacity,
        });
    }
}

pub fn ledge(ui: &mut Ui, a: Rect, radius: f32) {
    register(
        ui,
        ui.make_id("snow-rim"),
        a,
        Shape::Rim(radius),
        Control::Other,
        false,
    );
}

pub fn field(ui: &mut Ui, r: &Response, a: Rect, radius: f32) {
    register(
        ui,
        r.id,
        a,
        Shape::Rim(radius),
        Control::Other,
        r.pressed || r.clicked() || r.changed(),
    );
}

pub fn button_snow(ui: &mut Ui, r: &Response) {
    // Toggle allocates two points of padding above and below its drawn track.
    register(
        ui,
        r.id,
        r.rect.shrink2(vec2(0., 2.)),
        Shape::Switch,
        Control::Other,
        r.pressed || r.changed(),
    );
}

pub fn icon_snow(ui: &mut Ui, r: &Response, icon: Icon, size: f32) {
    let kind = match icon {
        Icon::Play | Icon::Pause => Control::Play,
        Icon::Backward | Icon::SkipBack => Control::Previous,
        Icon::Forward | Icon::SkipForward => Control::Next,
        _ => Control::Other,
    };
    let disc = kind == Control::Play && size >= r.rect.height();
    let (a, shape) = if disc {
        (r.rect, Shape::Disc)
    } else {
        // Bare glyphs have no rectangular button behind them. Only let snow rest
        // on the ink, never on a transparent touch target or a menu's ellipsis.
        if !matches!(
            icon,
            Icon::Volume
                | Icon::VolumeLow
                | Icon::VolumeX
                | Icon::Play
                | Icon::Pause
                | Icon::Backward
                | Icon::Forward
                | Icon::SkipBack
                | Icon::SkipForward
                | Icon::Repeat
                | Icon::RepeatOne
                | Icon::Shuffle
                | Icon::SmartShuffle
                | Icon::TrackDetails
                | Icon::MusicQueue
                | Icon::Lyrics
                | Icon::Connect
        ) {
            return;
        }
        let width = match icon {
            Icon::Play | Icon::Pause | Icon::Volume | Icon::VolumeLow | Icon::VolumeX => 0.50,
            _ => 0.76,
        };
        (
            Rect::from_center_size(r.rect.center(), vec2(width * size, 0.64 * size)),
            Shape::Glyph(icon),
        )
    };
    register(ui, r.id, a, shape, kind, r.pressed || r.clicked());
}

pub fn rail(ui: &mut Ui, r: &Response, value: f32, volume: bool, scale: f32) {
    let flat = ui.ctx.theme.flat.is_some();
    let b = Rect::from_center_size(
        r.rect.center(),
        vec2(r.rect.width(), if flat { 4. } else { 7.2 * scale }),
    );
    register_track(
        ui,
        r,
        b,
        value,
        volume,
        if flat { 6. } else { 18.5 * scale },
    );
}

pub fn track(ui: &mut Ui, r: &Response, b: Rect, value: f32, volume: bool) {
    register_track(ui, r, b, value, volume, 0.);
}

fn register_track(ui: &mut Ui, r: &Response, b: Rect, value: f32, volume: bool, knob: f32) {
    register(
        ui,
        r.id,
        b,
        Shape::Track { value, knob },
        if volume {
            Control::Slider
        } else {
            Control::Seek
        },
        r.held || r.pressed || r.changed() || r.released,
    );
}

#[derive(Default)]
struct Bank {
    cells: Vec<Cell>,
    width: f32,
    seen: u64,
    handle: Option<f32>,
}

#[derive(Default, Clone, Copy)]
struct Cell {
    depth: f32,
    limit: f32,
}

struct Particle {
    at: Vec2,
    velocity: Vec2,
    life: f32,
    size: f32,
}

fn wave(seed: u64, x: f32) -> f32 {
    let i = seed.wrapping_add(x.floor() as u64);
    let a = noise(i);
    a + (noise(i.wrapping_add(1)) - a) * smooth(x.fract())
}

impl Bank {
    fn resize(&mut self, s: Surface) {
        let (_, width) = s.span();
        if (self.width - width).abs() < 0.75 && !self.cells.is_empty() {
            return;
        }
        self.width = width;
        let step = (width / 45.).clamp(2.2, 7.);
        let count = (width / step).ceil().clamp(4., 400.) as usize + 1;
        let old = std::mem::take(&mut self.cells);
        let seed = s.id.0;
        // The large drifts, smaller wind ripples and individual clumps have
        // independent wavelengths. Never stretch a single pattern across a panel.
        self.cells = (0..count)
            .map(|i| {
                let t = i as f32 / (count - 1) as f32;
                let x = width * t;
                let u = (width / 3.).clamp(5., 40.);
                let drift = wave(seed, x / (2.8 * u));
                let ripple = wave(seed ^ 3217, x / u);
                let detail = wave(seed ^ 671, x / 5.);
                let taper = smooth(x.min(width - x) / (width * 0.25).min(14.));
                // Wind scours bare patches and deposits larger, rounded drifts on
                // broad ledges. Small controls keep a thinner, continuous cap.
                let ridge = 0.47 * drift + 0.35 * ripple + 0.18 * detail;
                let profile = if width > 64. && matches!(s.shape, Shape::Rim(_)) {
                    0.06 + 1.24 * smooth((ridge - 0.27) / 0.49)
                } else {
                    0.25 + 0.87 * ridge
                };
                let mut limit = s.max_depth() * profile * taper;
                if matches!(
                    s.shape,
                    Shape::Glyph(
                        Icon::Pause
                            | Icon::Backward
                            | Icon::Forward
                            | Icon::SkipBack
                            | Icon::SkipForward
                    )
                ) && (t - 0.5).abs() < 0.095
                {
                    limit = 0.;
                }
                let depth = if old.is_empty() {
                    limit * 0.63
                } else {
                    // Preserve dents across resizes.
                    let at = t * (old.len() - 1) as f32;
                    let a = old[at.floor() as usize].depth;
                    let b = old[at.ceil() as usize].depth;
                    (a + (b - a) * at.fract()).min(limit)
                };
                Cell { depth, limit }
            })
            .collect()
    }

    fn update(
        &mut self,
        s: Surface,
        dt: f32,
        still: bool,
        shaken: bool,
        powder: &mut Vec<Particle>,
    ) {
        self.resize(s);
        let (left, width) = s.span();
        let step = width / (self.cells.len() - 1) as f32;
        let handle = s.handle();
        let mut shake = s.shake || shaken;
        let sweep = handle.map(|(x, r)| {
            let old = self.handle.replace(x).unwrap_or(x);
            shake |= (x - old).abs()
                > if s.kind == Control::Seek {
                    (width * 0.035).max(6.)
                } else {
                    0.1
                };
            let reach = r + 7.;
            (
                old.min(x) - reach,
                old.max(x) + reach,
                (x - old).clamp(-25., 25.),
            )
        });
        for (i, c) in self.cells.iter_mut().enumerate() {
            let x = left + i as f32 * step;
            if still {
                c.depth = c.limit;
                continue;
            }
            if shake && sweep.is_none_or(|(a, b, _)| x >= a && x <= b) {
                let key = s.id.0.wrapping_add(i as u64 * 13);
                let wind = sweep.map_or(0., |(_, _, speed)| speed);
                let drift = (x - s.area.center().x) / width;
                if c.depth > 0.55 && powder.len() < 220 {
                    powder.push(Particle {
                        at: vec2(x, s.base(x) - c.depth * 0.6),
                        velocity: vec2(
                            wind * 1.6 + drift * 52. + 52. * (noise(key) - 0.5),
                            -10. - 52. * noise(key ^ 817),
                        ),
                        life: 0.36 + noise(key ^ 32) * 0.36,
                        size: (c.depth * 0.58).clamp(0.85, 2.4),
                    });
                }
                c.depth = 0.;
            } else {
                let speed =
                    (0.32 + 0.18 * c.limit) * (0.72 + 0.48 * noise(s.id.0.wrapping_add(i as u64)));
                c.depth = (c.depth + dt * speed).min(c.limit);
            }
        }
    }

    fn catch(&mut self, s: Surface, from: Vec2, to: Vec2, r: f32) -> bool {
        let (left, w) = s.span();
        if to.x < left || to.x > left + w || !s.clip.contains(to) {
            return false;
        }
        let i = (((to.x - left) / w) * (self.cells.len() - 1) as f32).round() as usize;
        let c = &mut self.cells[i];
        if c.limit <= 0. || s.handle().is_some_and(|(x, k)| (x - to.x).abs() < k + 1.) {
            return false;
        }
        let y = s.base(to.x) - c.depth;
        if from.y <= y && to.y >= y {
            c.depth = (c.depth + r * 0.72).min(c.limit);
            return true;
        }
        false
    }

    fn draw(&self, p: &mut Painter, s: Surface, ice: Color, shade: Color) {
        let (left, w) = s.span();
        let step = w / (self.cells.len() - 1) as f32;
        let handle = s.handle();
        // Paint the entire contact shadow before the snow, otherwise every
        // segment leaves a dark seam across the one immediately before it.
        for shadow in [true, false] {
            let mut prev = None;
            for (i, cell) in self.cells.iter().enumerate() {
                let x = left + step * i as f32;
                let mut h = cell.depth;
                if let Some((at, r)) = handle {
                    h *= smooth(((x - at).abs() - r) / 4.);
                }
                let y = s.base(x);
                if let Some((px, py, ph)) = prev {
                    let height: f32 = (ph + h) * 0.5;
                    if height > 0.22 {
                        let opacity = smooth(height / 1.2) * s.opacity;
                        let shift = if shadow { 0.72 } else { 0. };
                        let c = if shadow { shade } else { ice };
                        let a = vec2(px, py - ph * 0.49 + shift);
                        let b = vec2(x, y - h * 0.49 + shift);
                        p.line(a, b, height, c.fade(opacity));
                        if !shadow && h > 3.8 {
                            let top = vec2(x, y - h * 0.88);
                            p.line(
                                vec2(px, py - ph * 0.88),
                                top,
                                1.1,
                                Color::white(0.74 * opacity * ice.a),
                            );
                            // Soft overhang on the lee side of a tall drift.
                            if h > ph && noise(s.id.0.wrapping_add(i as u64)) > 0.74 {
                                dot(p, vec2(x, y - 0.8), h.min(7.) * 0.38, ice.fade(opacity));
                            }
                        }
                    }
                }
                prev = Some((x, y, h));
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Weather {
    pub(super) level: f32,
    last: Option<f64>,
    time: f32,
    pending: Option<Control>,
    surfaces: Surfaces,
    banks: HashMap<Id, Bank>,
    flakes: Vec<Vec2>,
    powder: Vec<Particle>,
    collecting: bool,
    pub front: Option<usize>,
}

impl Weather {
    #[cfg(all(test, feature = "lab"))]
    pub fn shedding(&self) -> bool {
        !self.powder.is_empty()
    }
    pub fn shake(&mut self, control: Control) {
        self.pending = Some(control);
    }

    pub fn start(&mut self, ctx: &mut Context, enabled: bool) {
        self.collecting = enabled || self.level > 0. || !self.powder.is_empty();
        if self.collecting {
            ctx.set(Id::new("weather"), self.surfaces.clone());
        }
    }

    pub fn paint(&mut self, ctx: &mut Context, on: bool) {
        let pending = self.pending.take();
        if !self.collecting {
            self.front = None;
            self.last = None;
            return;
        }
        let visible = ctx.take::<Surfaces>(Id::new("weather"));
        let mut surfaces = visible.borrow_mut();
        let still = ctx.theme.reduce_motion;
        let dt = self
            .last
            .replace(ctx.time)
            .map_or(0., |last| (ctx.time - last).clamp(0., 0.08) as f32);
        if still {
            self.level = if on { 1. } else { 0. };
            self.powder.clear();
        } else {
            self.level = (self.level + dt * if on { 1.25 } else { -1.65 }).clamp(0., 1.);
        }
        let alpha = smooth(self.level);
        let screen = ctx.screen;
        let layer = ctx.layer(Id::new("snowfall"), Order::Popover);
        let negative = ctx.set_negative(false);
        let light = negative || text_color().luma() < 0.45;
        let accent = accent_color();
        let ice = Color::hex(0xe4f6ff).lerp(accent, if light { 0.16 } else { 0.05 });
        let shade = Color::hex(if light { 0x709ab4 } else { 0x73a0bd }).lerp(accent, 0.12);
        let moving = ctx.input.focused && !still;
        if moving {
            self.time = (self.time + dt).rem_euclid(TAU * 100.);
        }
        let step = if moving { dt } else { 0. };
        // Give the window sill its own profile, independent of the player above it.
        surfaces.push(Surface {
            id: Id::new("snow-sill"),
            area: rect(screen.left(), screen.bottom(), screen.width(), 1.),
            shape: Shape::Rim(0.),
            kind: Control::Other,
            shake: false,
            clip: screen,
            layer,
            mask: 0,
            opacity: 0.72,
        });
        surfaces.retain(|&s| {
            let bank = self.banks.entry(s.id).or_default();
            if bank.seen == ctx.frame {
                return false;
            }
            bank.seen = ctx.frame;
            bank.update(s, step, still, pending == Some(s.kind), &mut self.powder);
            true
        });
        self.banks.retain(|_, b| b.seen == ctx.frame);
        if alpha > 0. {
            for &s in surfaces.iter() {
                let mut p = ctx.painter(s.layer, s.clip);
                p.mask = s.mask;
                self.banks[&s.id].draw(&mut p, s, ice.fade(alpha), shade.fade(0.82 * alpha));
            }
            if !still {
                let density = if ctx.quality == Quality::Low {
                    16500.
                } else {
                    7900.
                };
                let count = (screen.width() * screen.height() / density).clamp(14., 210.) as usize;
                let mut p = ctx.painter(layer, screen);
                let color = if light { shade } else { ice };
                self.fall(&mut p, &surfaces, screen, step, count, color.fade(alpha));
            }
        }
        surfaces.clear();
        let powder_layer = if let Some(front) = self.front.take() {
            front
        } else {
            layer
        };
        self.powder.retain_mut(|f| {
            f.life -= dt;
            if f.life <= 0. {
                return false;
            }
            f.velocity.y += 595. * dt;
            f.at += f.velocity * dt;
            let c = if light { shade } else { ice };
            // Layers are per frame. Powder continues falling even after a widget disappears.
            let mut p = ctx.painter(powder_layer, screen);
            dot(&mut p, f.at, f.size, c.fade((f.life * 3.).min(1.)));
            true
        });
        ctx.set_negative(negative);
        if !on && self.level == 0. {
            self.banks.clear();
            self.flakes.clear();
        }
        if moving && (on || self.level > 0. || !self.powder.is_empty()) {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
    }

    fn fall(
        &mut self,
        p: &mut Painter,
        surfaces: &[Surface],
        screen: Rect,
        dt: f32,
        count: usize,
        c: Color,
    ) {
        let (w, h) = (screen.width(), screen.height());
        self.flakes.truncate(count);
        while self.flakes.len() < count {
            let i = self.flakes.len() as u64 + 1;
            self.flakes.push(vec2(noise(i * 59) * w, noise(i * 73) * h));
        }
        let t = self.time;
        for (i, pos) in self.flakes.iter_mut().enumerate() {
            let k = i as u64 + 1;
            let z = noise(k * 19);
            let phase = noise(k * 31) * TAU;
            let sway = 9. * (t * 0.68 + phase).sin() + 6. * (t * 0.27 + phase * 2.).cos();
            let from = *pos;
            *pos += vec2(4. + sway, 14. + z * z * 42.) * dt;
            pos.x = (pos.x + 8.).rem_euclid(w + 16.) - 8.;
            let r = 0.76 + z * z * 1.72;
            // A foreground layer passes the top row, otherwise full-width ledges
            // would eventually intercept every flake above the playback controls.
            let landed = dt > 0.
                && i % 3 != 0
                && surfaces.iter().any(|&s| {
                    let y = s.area.top();
                    if (s.area.width() > w * 0.42 && i % 3 == 1 && y < h * 0.75)
                        || pos.y < y - 11.
                        || from.y > y + 18.
                    {
                        return false;
                    }
                    self.banks
                        .get_mut(&s.id)
                        .is_some_and(|b| b.catch(s, from, *pos, r))
                });
            if landed || pos.y > h + 8. {
                *pos = vec2(
                    noise(k * 61 ^ (t * 50.) as u64) * w,
                    -7. - noise(k * 37) * 40.,
                );
                continue;
            }
            let tint = c.fade(0.20 + 0.52 * z);
            match i % 17 {
                0 | 7 => crystal(p, *pos, 3.2 + r * 1.85, phase + t * (0.18 + z * 0.42), tint),
                9 => {
                    let axis = direction(phase - t * 0.36) * r;
                    p.line(*pos - axis, *pos + axis, 1.25, tint);
                    dot(p, *pos, r * 0.74, tint);
                }
                4 if z > 0.55 => {
                    dot(p, *pos, r * 1.7, tint.fade(0.17));
                    dot(p, *pos, r, tint);
                }
                _ => dot(p, *pos, r, tint),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface(shape: Shape, w: f32) -> Surface {
        Surface {
            id: Id::new("test"),
            area: rect(0., 40., w, 44.),
            shape,
            kind: Control::Other,
            shake: false,
            clip: Rect::EVERYTHING,
            layer: 0,
            mask: 0,
            opacity: 1.,
        }
    }

    #[test]
    fn cap_follows_curve_and_resizes() {
        let disc = surface(Shape::Disc, 44.);
        let (from, w) = disc.span();
        assert_eq!(disc.base(22.), 40.);
        assert!(disc.base(from) > 40. && from > 0.);
        assert!((disc.base(from) - disc.base(from + w)).abs() < 0.001);
        let mut bank = Bank::default();
        bank.resize(disc);
        let small = bank.cells.len();
        let ledge = surface(Shape::Rim(20.), 700.);
        bank.resize(ledge);
        assert!(bank.cells.len() > small);
        let mut powder = vec![];
        bank.update(ledge, 0.02, false, true, &mut powder);
        assert!(!powder.is_empty());
        bank.resize(surface(Shape::Rim(20.), 320.));
        assert!(bank.cells.iter().all(|c| c.depth == 0.));
    }

    #[test]
    fn sweep_clears_only_the_crossed_section_then_refills() {
        let rail = |value| Surface {
            kind: Control::Seek,
            ..surface(Shape::Track { value, knob: 6. }, 400.)
        };
        let mut bank = Bank::default();
        let mut powder = vec![];
        bank.update(rail(0.25), 0.016, false, false, &mut powder);
        bank.update(rail(0.251), 0.016, false, false, &mut powder);
        assert!(powder.is_empty());
        bank.update(rail(0.63), 0.016, false, false, &mut powder);
        assert!(!powder.is_empty());
        assert!(powder.iter().all(|f| (88.0..=266.0).contains(&f.at.x)));
        let n = bank.cells.len();
        assert_eq!(bank.cells[n / 2].depth, 0.);
        assert!(bank.cells[n / 8].depth > 0. && bank.cells[7 * n / 8].depth > 0.);
        for _ in 0..200 {
            bank.update(rail(0.63), 0.033, false, false, &mut powder);
        }
        assert_eq!(bank.cells[n / 2].depth, bank.cells[n / 2].limit);
        assert!(bank.cells[n / 2].depth > 0.);
    }

    #[test]
    fn landing_adds_snow_only_on_the_visible_rim() {
        let s = surface(Shape::Switch, 58.);
        let mut bank = Bank::default();
        bank.resize(s);
        let i = bank.cells.len() / 2;
        let h = bank.cells[i].depth;
        assert!(!bank.catch(s, vec2(0., 30.), vec2(0., 45.), 1.));
        assert!(bank.catch(s, vec2(29., 30.), vec2(29., 45.), 1.));
        assert!(bank.cells[i].depth > h && bank.cells[i].depth <= bank.cells[i].limit);
        let mut powder = vec![];
        bank.update(s, 0., true, true, &mut powder);
        assert!(powder.is_empty());
    }
}
