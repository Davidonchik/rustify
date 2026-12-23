//! Color variants of the five-bar app icon, drawn from one shape for the
//! window, taskbar, tray and settings.
use rust_glass::prelude::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub struct AppIcon {
    /// Saved in the settings file. Never rename it.
    pub id: &'static str,
    /// English name, translated with `tr`.
    pub name: &'static str,
    /// Top and bottom color of the tile.
    pub tile: (Color, Color),
    /// Top and bottom color of the bars.
    pub bars: (Color, Color),
}

const LIGHT: (Color, Color) = (Color::hex(0xf8f0ff), Color::hex(0xf8f0ff));

const fn icon(id: &'static str, name: &'static str, top: u32, bottom: u32) -> AppIcon {
    AppIcon {
        id,
        name,
        tile: (Color::hex(top), Color::hex(bottom)),
        bars: LIGHT,
    }
}

/// The first one is built into the executable as well (`assets/rustify.ico`).
pub const ICONS: &[AppIcon] = &[
    icon("original", "Original", 0x4b249c, 0x6a43da),
    icon("lagoon", "Lagoon", 0x27a9cf, 0x5a62d6),
    icon("sunset", "Sunset", 0xf07a3c, 0xc22f74),
    icon("forest", "Forest", 0x1f9d6b, 0x0c5557),
    icon("ruby", "Ruby", 0xdb3d4e, 0x7d143f),
    icon("gold", "Gold", 0xd9921a, 0x9a4a12),
    AppIcon {
        id: "midnight",
        name: "Midnight",
        tile: (Color::hex(0x1b2036), Color::hex(0x0a0c16)),
        bars: (Color::hex(0x54daf4), Color::hex(0x838ee9)),
    },
    AppIcon {
        id: "snow",
        name: "Snow",
        tile: (Color::hex(0xffffff), Color::hex(0xdde2f1)),
        bars: (Color::hex(0x4b249c), Color::hex(0x6a43da)),
    },
];

/// Shape on a 64 unit tile: corner radius, bar half width and, for each bar,
/// the half length between its round ends.
const CORNER: f32 = 18.;
const BAR: f32 = 3.2;
const LENGTHS: [f32; 5] = [6., 12., 18., 10., 5.];

static SELECTED: AtomicUsize = AtomicUsize::new(0);
static CHANGED: AtomicBool = AtomicBool::new(false);

fn position(id: Option<&str>) -> usize {
    ICONS.iter().position(|i| Some(i.id) == id).unwrap_or(0)
}

pub fn selected() -> &'static AppIcon {
    &ICONS[SELECTED.load(Ordering::Relaxed).min(ICONS.len() - 1)]
}

/// Selects a saved icon. Unknown ids use the first one.
pub fn select(id: Option<&str>) {
    let next = position(id);
    if SELECTED.swap(next, Ordering::Relaxed) != next {
        CHANGED.store(true, Ordering::Relaxed);
    }
}

/// Whether the window and tray still show the previous icon.
pub fn take_changed() -> bool {
    CHANGED.swap(false, Ordering::Relaxed)
}

impl AppIcon {
    /// Straight-alpha RGBA pixels of a square icon.
    pub fn render(&self, size: u32) -> Vec<u8> {
        const SAMPLES: u32 = 4;
        let step = 64. / (size * SAMPLES) as f32;
        let mut rgba = Vec::with_capacity((size * size * 4) as usize);
        for y in 0..size {
            for x in 0..size {
                let (mut tile, mut bar) = (0u32, 0u32);
                for n in 0..SAMPLES * SAMPLES {
                    let px = ((x * SAMPLES + n % SAMPLES) as f32 + 0.5) * step - 32.;
                    let py = ((y * SAMPLES + n / SAMPLES) as f32 + 0.5) * step - 32.;
                    let edge = 32. - CORNER;
                    let corner = (px.abs() - edge).max(0.).hypot((py.abs() - edge).max(0.));
                    if corner <= CORNER {
                        tile += 1;
                        bar += LENGTHS.iter().enumerate().any(|(i, h)| {
                            (px - (i as f32 - 2.) * 10.).hypot((py.abs() - h).max(0.)) <= BAR
                        }) as u32;
                    }
                }
                let t = (y as f32 + 0.5) / size as f32;
                let along = ((t * 64. - 32.) / (2. * (LENGTHS[2] + BAR)) + 0.5).clamp(0., 1.);
                let c = self.tile.0.lerp(self.tile.1, t).lerp(
                    self.bars.0.lerp(self.bars.1, along),
                    bar as f32 / tile.max(1) as f32,
                );
                let alpha = tile as f32 / (SAMPLES * SAMPLES) as f32;
                rgba.extend([c.r, c.g, c.b, alpha].map(|v| (v * 255.).round() as u8));
            }
        }
        rgba
    }

    /// A Windows icon file with every common size, stored as PNG.
    #[cfg(windows)]
    pub fn ico(&self) -> Option<Vec<u8>> {
        const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
        let mut head = vec![0, 0, 1, 0, SIZES.len() as u8, 0];
        let mut body = Vec::new();
        for size in SIZES {
            let mut png = Vec::new();
            image::RgbaImage::from_raw(size, size, self.render(size))?
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .ok()?;
            // The size byte is 0 for 256 pixels.
            head.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
            head.extend((png.len() as u32).to_le_bytes());
            head.extend(((6 + 16 * SIZES.len() + body.len()) as u32).to_le_bytes());
            body.extend(png);
        }
        head.extend(body);
        Some(head)
    }

    pub fn paint(&self, ui: &mut Ui, a: Rect) {
        let k = a.width() / 64.;
        let mut p = ui.painter();
        p.gradient(a, CORNER * k, self.tile.0, self.tile.1, vec2(0., 1.));
        for (i, h) in LENGTHS.iter().enumerate() {
            let bar = Rect::from_center_size(
                a.center() + vec2((i as f32 - 2.) * 10. * k, 0.),
                vec2(2. * BAR * k, 2. * (h + BAR) * k),
            );
            p.gradient(bar, Corner::Capsule, self.bars.0, self.bars.1, vec2(0., 1.));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn icon_file_lists_readable_images() {
        let ico = ICONS[0].ico().unwrap();
        assert_eq!(ico[..6], [0, 0, 1, 0, 7, 0]);
        for (i, size) in [16u32, 24, 32, 48, 64, 128, 256].into_iter().enumerate() {
            let at = 6 + 16 * i;
            let number =
                |n: usize| u32::from_le_bytes(ico[at + n..at + n + 4].try_into().unwrap()) as usize;
            let (len, start) = (number(8), number(12));
            let png = image::load_from_memory(&ico[start..start + len]).unwrap();
            assert_eq!((png.width(), png.height()), (size, size));
        }
    }

    #[test]
    fn icons_have_unique_ids_and_transparent_corners() {
        for (i, icon) in ICONS.iter().enumerate() {
            assert_eq!(position(Some(icon.id)), i);
            for size in [16u32, 64] {
                let rgba = icon.render(size);
                assert_eq!(rgba.len(), (size * size * 4) as usize);
                assert_eq!(rgba[3], 0, "{} corner", icon.id);
                let middle = ((size * size / 2 + size / 2) * 4) as usize;
                assert_eq!(rgba[middle + 3], 255, "{} middle", icon.id);
            }
        }
        assert_eq!(position(None), 0);
        assert_eq!(position(Some("removed")), 0);
    }
}
