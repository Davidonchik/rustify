//! Renders the screens to PNG files in `target/mobile-shots/`, without a window.
//!
//! `cargo run -p rustify-mobile --release --example shots`

use std::path::PathBuf;

use rust_glass::headless::Headless;
use rust_glass::input::Event;
use rust_glass::{App, vec2};
use rustify_mobile::state::Tab;
use rustify_mobile::{Insets, Rustify};

/// Pixels per point of the phone rendered.
const SCALE: f32 = 2.625;

/// Brings the app to the screen to be rendered.
type Setup = fn(&mut Rustify);

/// A phone on its side: the camera cutout takes room at the left.
const LANDSCAPE: Insets = Insets {
    top: 24.0,
    right: 0.0,
    bottom: 20.0,
    left: 48.0,
};

/// `scroll` turns the wheel over the middle of the page, to show how a page ends.
fn shot(
    path: PathBuf,
    size: (f32, f32),
    insets: Insets,
    scroll: bool,
    set: impl FnOnce(&mut Rustify),
) -> Result<(), String> {
    let (w, h) = (
        (size.0 * SCALE).round() as u32,
        (size.1 * SCALE).round() as u32,
    );
    let mut host = Headless::new(w, h, SCALE)?;
    let mut app = Rustify::new();
    app.setup(&mut host.ctx);
    app.insets = insets;
    set(&mut app);
    host.settle(&mut app, 2.0);
    if scroll {
        let middle = vec2(size.0 * 0.5, size.1 * 0.5);
        host.step(&mut app, 1.0 / 60.0, &[Event::PointerMoved(middle)]);
        host.step(&mut app, 1.0 / 60.0, &[Event::Scroll(vec2(0.0, -5000.0))]);
        host.settle(&mut app, 3.0);
    }
    let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut png = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    png.set_color(png::ColorType::Rgba);
    png.set_depth(png::BitDepth::Eight);
    let mut writer = png.write_header().map_err(|e| e.to_string())?;
    writer
        .write_image_data(&host.pixels())
        .map_err(|e| e.to_string())?;
    println!("{}", path.display());
    Ok(())
}

fn main() -> Result<(), String> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/mobile-shots");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let screens: &[(&str, Setup)] = &[
        ("home", |_| {}),
        ("search", |a| a.nav.tab = Tab::Search),
        ("results", |a| {
            a.nav.tab = Tab::Search;
            a.query = "static".into();
        }),
        ("library", |a| a.nav.tab = Tab::Library),
        ("detail", |a| {
            a.nav.tab = Tab::Library;
            a.nav.open(6);
        }),
        ("empty", |a| {
            a.nav.tab = Tab::Search;
            a.query = "zzz".into();
        }),
        ("player", |a| {
            a.nav.player = true;
            a.playback.playing = true;
        }),
        ("queue", |a| {
            a.nav.player = true;
            a.nav.queue = true;
        }),
    ];
    for (size, insets, suffix) in [
        ((412.0, 915.0), Insets::PREVIEW, ""),
        ((360.0, 740.0), Insets::PREVIEW, "-small"),
        ((915.0, 412.0), LANDSCAPE, "-land"),
    ] {
        for &(name, set) in screens {
            shot(
                dir.join(format!("{name}{suffix}.png")),
                size,
                insets,
                false,
                set,
            )?;
        }
        // The last row of a page has to clear the floating bars.
        for &(name, set) in screens
            .iter()
            .filter(|s| ["home", "library", "detail"].contains(&s.0))
        {
            shot(
                dir.join(format!("{name}-end{suffix}.png")),
                size,
                insets,
                true,
                set,
            )?;
        }
    }
    Ok(())
}
