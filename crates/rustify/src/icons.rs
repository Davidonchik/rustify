//! The icon of the app. The listener picks one, and the system shows it wherever it shows Rustify: on the
//! window, in the tray, and on what starts it. A Mac has a setting of its own for the look of all icons,
//! which `assets/macos/Rustify.icon` follows.
use super::*;
use rust_glass::{accessibility::Role, WindowIcon};
use std::cell::Cell;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AppIcon {
    /// The one of the program itself.
    #[default]
    Glass,
    Dark,
    Silver,
    Graphite,
    Midnight,
    /// From before 0.2.2.
    Classic,
}

/// One from a later version must not cost the listener all the other settings.
pub fn known<'de, D: serde::Deserializer<'de>>(from: D) -> Result<AppIcon, D::Error> {
    let name = <serde_json::Value as serde::Deserialize>::deserialize(from)?;
    Ok(serde_json::from_value(name).unwrap_or_default())
}

/// Whether there is a choice.
pub const TO_CHOOSE: bool = !cfg!(target_os = "macos");

impl AppIcon {
    pub const ALL: [(Self, &'static str); 6] = [
        (Self::Glass, "Glass"),
        (Self::Dark, "Dark"),
        (Self::Graphite, "Graphite"),
        (Self::Silver, "Silver"),
        (Self::Midnight, "Midnight"),
        (Self::Classic, "Classic"),
    ];

    /// A file with pictures of 16 to 256 pixels, from `scripts/app-icons.py`.
    fn ico(self) -> &'static [u8] {
        match self {
            Self::Glass => include_bytes!("../../../assets/rustify.ico"),
            Self::Dark => include_bytes!("../../../assets/icons/dark.ico"),
            Self::Silver => include_bytes!("../../../assets/icons/silver.ico"),
            Self::Graphite => include_bytes!("../../../assets/icons/graphite.ico"),
            Self::Midnight => include_bytes!("../../../assets/icons/midnight.ico"),
            Self::Classic => include_bytes!("../../../assets/icons/classic.ico"),
        }
    }
    /// 512 pixels.
    #[cfg(all(unix, any(target_os = "linux", test)))]
    fn large(self) -> &'static [u8] {
        match self {
            Self::Glass => include_bytes!("../../../assets/rustify_logo_512.png"),
            Self::Dark => include_bytes!("../../../assets/icons/dark.png"),
            Self::Silver => include_bytes!("../../../assets/icons/silver.png"),
            Self::Graphite => include_bytes!("../../../assets/icons/graphite.png"),
            Self::Midnight => include_bytes!("../../../assets/icons/midnight.png"),
            Self::Classic => include_bytes!("../../../assets/icons/classic.png"),
        }
    }
    /// The pictures in its file, the smallest first, with their sizes.
    fn pictures(self) -> impl Iterator<Item = (u32, &'static [u8])> {
        let ico = self.ico();
        let int = move |at: usize, bytes: usize| ico[at..at + bytes].iter().rev().fold(0, |n, b| n << 8 | *b as usize);
        (0..int(4, 2)).map(move |n| {
            let entry = 6 + n * 16;
            let from = int(entry + 12, 4);
            // 256 does not fit into the byte.
            ((ico[entry] as u32 + 255) % 256 + 1, &ico[from..from + int(entry + 8, 4)])
        })
    }
    /// The smallest picture with at least `size` pixels.
    pub fn picture(self, size: u32) -> WindowIcon {
        let (_, png) = self.pictures().find(|p| p.0 >= size).or_else(|| self.pictures().last()).expect("pictures in the icon");
        let image = image::load_from_memory(png).expect("a picture in the icon").into_rgba8();
        WindowIcon { width: image.width(), height: image.height(), rgba: image.into_raw() }
    }
}

static CHOSEN: AtomicU8 = AtomicU8::new(0);
/// One after the other, so that the last icon chosen stays.
static TURN: Mutex<()> = Mutex::new(());

pub fn chosen() -> AppIcon {
    let n = CHOSEN.load(Ordering::Relaxed);
    AppIcon::ALL.map(|i| i.0).into_iter().find(|i| *i as u8 == n).unwrap_or_default()
}

/// Sets the icon, also outside of the window.
pub fn set(icon: AppIcon) {
    CHOSEN.store(icon as u8, Ordering::Relaxed);
    if cfg!(test) || !TO_CHOOSE {
        return;
    }
    let _ = std::thread::Builder::new().name("rustify-icon".into()).spawn(move || {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        everywhere(chosen());
        tray::refresh_icon()
    });
}

/// Makes sure the desktop entry and icon exist before the window appears. On Wayland the desktop
/// matches the window only by these, so a first start or an AppImage has no icon until they are there.
pub fn prepare() {
    #[cfg(target_os = "linux")]
    if !cfg!(test) && !is_enclosed() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        everywhere(chosen());
    }
}

/// Gives the window the chosen icon, and again when that or the scale of the display changes.
pub fn follow(window: &Window) {
    type Shown = (rust_glass::winit::window::WindowId, AppIcon, u32);
    thread_local! {
        static SHOWN: Cell<Option<Shown>> = const { Cell::new(None) };
    }
    let now = (window.id(), chosen(), (window.scale_factor() * 100.) as u32);
    let before = SHOWN.replace(Some(now));
    if before != Some(now) {
        show(window, now.1)
    }
}

#[cfg(not(target_os = "macos"))]
fn window_icon(icon: AppIcon, size: f64) -> Option<rust_glass::winit::window::Icon> {
    let p = icon.picture(size.round() as u32);
    rust_glass::winit::window::Icon::from_rgba(p.rgba, p.width, p.height).ok()
}

#[cfg(windows)]
fn show(window: &Window, icon: AppIcon) {
    use rust_glass::winit::platform::windows::WindowExtWindows;
    let scale = window.scale_factor();
    window.set_window_icon(window_icon(icon, 16. * scale));
    // The taskbar shows this one, in 24 points.
    window.set_taskbar_icon(window_icon(icon, 24. * scale));
    tray::refresh_icon()
}

/// X11 only. Wayland takes the icon of the desktop entry.
#[cfg(not(any(windows, target_os = "macos")))]
fn show(window: &Window, icon: AppIcon) {
    window.set_window_icon(window_icon(icon, 64.))
}

#[cfg(target_os = "macos")]
fn show(_window: &Window, _icon: AppIcon) {}

/// Shortcuts have their icon from a file.
#[cfg(windows)]
fn everywhere(icon: AppIcon) {
    let Ok(exe) = std::env::current_exe() else { return };
    let dir = user_data::data_dir().join("icons");
    let file = (icon != AppIcon::default()).then(|| dir.join(format!("{icon:?}.ico").to_lowercase()));
    if let Some(file) = file.as_ref().filter(|f| std::fs::read(f).ok().as_deref() != Some(icon.ico())) {
        if std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(file, icon.ico())).is_err() {
            return;
        }
    }
    let _ = setup::install::show_icon(&exe, &dir, file.as_deref());
}

/// Whether the folders of the desktop are out of reach.
#[cfg(target_os = "linux")]
pub fn is_enclosed() -> bool {
    // A terminal in a snap passes its variables on to other programs.
    let snap = || std::env::var_os("SNAP").is_some_and(|dir| std::env::current_exe().is_ok_and(|exe| exe.starts_with(dir)));
    std::path::Path::new("/.flatpak-info").exists() || snap()
}
#[cfg(not(target_os = "linux"))]
pub fn is_enclosed() -> bool {
    false
}

/// The menu of apps, and the window on Wayland. A picture in the folder of the user stands in for the one of
/// the package.
#[cfg(target_os = "linux")]
fn everywhere(icon: AppIcon) {
    let data = user_data::data_dir();
    if let Some(base) = data.parent().filter(|p| p.is_absolute() && !is_enclosed()) {
        updater::place_entry(base);
        place(icon, &base.join("icons/hicolor"));
    }
}

#[cfg(all(unix, any(target_os = "linux", test)))]
fn place(icon: AppIcon, theme: &std::path::Path) -> bool {
    // The script notes this in every picture, and the old one is from before that.
    let ours = |png: &[u8]| png.windows(12).take(200).any(|w| w == b"Rustify icon") || png == AppIcon::Classic.large();
    let mut changed = false;
    let mut touched = Vec::new();
    for (size, png) in icon.pictures().chain([(512, icon.large())]) {
        // The theme has no such folders.
        if size == 20 || size == 40 {
            continue;
        }
        let dir = theme.join(format!("{size}x{size}/apps"));
        let file = dir.join(format!("{APP_ID}.png"));
        let there = std::fs::read(&file).ok();
        // Without a package this is where the usual one is.
        let wanted = icon != AppIcon::default() || size == 512 && there.is_some();
        let edit = match &there {
            // Somebody has put a picture of their own there.
            Some(old) if !ours(old) || wanted && old == png => false,
            Some(_) if !wanted => std::fs::remove_file(&file).is_ok(),
            None if !wanted => false,
            _ => std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&file, png)).is_ok(),
        };
        if edit {
            changed = true;
            touched.push(dir);
        }
    }
    if changed {
        // Desktops look at the time of the folders.
        let now = std::time::SystemTime::now();
        touched.into_iter().chain([theme.to_path_buf()]).for_each(|dir| {
            let _ = std::fs::File::open(dir).and_then(|d| d.set_modified(now));
        });
    }
    changed
}

#[cfg(not(any(windows, target_os = "linux")))]
fn everywhere(_icon: AppIcon) {}

impl Desk {
    /// All icons next to each other.
    pub fn app_icon(&mut self, ui: &mut Ui) {
        const TILE: f32 = 60.;
        let w = ui.available_width();
        let hint = if is_enclosed() { tr("The menu of apps keeps its icon, since this package can’t change it.") } else { "" };
        let hint = ui.layout_text(hint, &TextStyle::new(13.).wrap(w - 30.));
        let head = if is_enclosed() { hint.size.y + 48. } else { 44. };
        let columns = if w < 560. { 3 } else { 6 };
        let line = TILE + 38.;
        let a = row(ui, head + line * (6 / columns) as f32 + 8.);
        ui.painter().fill(a, 13., Color::white(0.044));
        text(ui, sub(a, 15., 12., w - 30., 22.), tr("App icon"), 15., Weight::Medium, WHITE);
        ui.painter().text(vec2(a.left() + 15., a.top() + 36.), &hint, muted_color());
        let pictures = *self.v.app_icons.get_or_insert_with(|| {
            AppIcon::ALL.map(|(icon, _)| {
                let p = icon.picture(256);
                ui.ctx.add_image(p.width, p.height, p.rgba)
            })
        });
        let cell = ((w - 16.) / columns as f32).min(92.);
        // The first picture stands below the title.
        let left = (19. - (cell - TILE) * 0.5).min(8.);
        for (n, (icon, name)) in AppIcon::ALL.into_iter().enumerate() {
            let (name, on) = (tr(name), self.extra.icon == icon);
            let b = sub(a, left + (n % columns) as f32 * cell, head + (n / columns) as f32 * line, cell, line - 6.);
            let (r, h) = hit_line(ui, ("app-icon", n), b, name);
            if let Some(node) = ui.ctx.access_edit(r.id) {
                node.label = format!("{}: {name}", tr("App icon"));
                node.role = Role::RadioButton;
                node.toggled(on);
            }
            let t = ui.ctx.animate_bool(r.id.with("on"), on, Tuning::SNAP).clamp(0., 1.);
            let down = press(ui, &r);
            let tile = rect(b.center().x - TILE * 0.5, b.top() + 4., TILE, TILE).snap(ui.ctx.pixels_per_point);
            let mut p = ui.painter();
            p.stroke(tile.expand(4.), TILE * 0.3 + 4., 2., accent_color().fade(t.max(h * 0.4)));
            p.image(tile.shrink(down * 2.), 0., pictures[n], Rect::from_min_size(Vec2::ZERO, vec2(1., 1.)), Color::WHITE);
            drop(p);
            center(ui, rect(b.left(), tile.bottom() + 7., cell, 20.), name, 12.5, Weight::Medium, MUTED.lerp(WHITE, t.max(h)));
            if r.clicked() && !on {
                self.extra.icon = icon;
                set(icon);
                self.save()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_icon_has_a_picture_for_every_size() {
        for (icon, name) in AppIcon::ALL {
            assert_eq!(icon.pictures().map(|p| p.0).collect::<Vec<_>>(), [16, 20, 24, 32, 40, 48, 64, 128, 256], "{name}");
            for (wanted, got) in [(16, 16), (18, 20), (36, 40), (64, 64), (300, 256)] {
                let p = icon.picture(wanted);
                assert_eq!((p.width, p.height, p.rgba.len()), (got, got, (got * got * 4) as usize), "{name}");
                assert!(p.rgba[3] < 30 && p.rgba[((got / 2 * got + got / 2) * 4 + 3) as usize] == 255, "{name} has round corners");
            }
        }
    }

    #[test]
    fn an_icon_of_a_later_version_costs_no_settings() {
        let read = |icon: &str| serde_json::from_str::<Extras>(&format!(r#"{{"icon":{icon},"zoom":2}}"#)).map(|e| (e.icon, e.zoom)).ok();
        assert_eq!(read("\"Midnight\""), Some((AppIcon::Midnight, 2)));
        assert_eq!(read("\"Aurora\""), Some((AppIcon::Glass, 2)));
        assert_eq!(serde_json::from_str::<Extras>(r#"{"zoom":2}"#).unwrap().icon, AppIcon::Glass);
    }

    #[cfg(unix)]
    #[test]
    fn the_menu_of_apps_gets_the_icon_and_loses_it_again() {
        let theme = std::env::temp_dir().join(format!("rustify-icons-{}", uuid::Uuid::new_v4()));
        let file = |size: u32| theme.join(format!("{size}x{size}/apps/{APP_ID}.png"));
        assert!(!place(AppIcon::Glass, &theme) && !theme.exists(), "the package has it");
        assert!(place(AppIcon::Dark, &theme) && !place(AppIcon::Dark, &theme));
        assert_eq!(std::fs::read(file(512)).unwrap(), AppIcon::Dark.large());
        assert!(file(16).exists() && !file(20).exists());
        assert!(place(AppIcon::Glass, &theme));
        assert!(!file(48).exists());
        // Setup without a package has put the old one there.
        std::fs::write(file(512), AppIcon::Classic.large()).unwrap();
        assert!(place(AppIcon::Glass, &theme) && !place(AppIcon::Glass, &theme));
        assert_eq!(std::fs::read(file(512)).unwrap(), AppIcon::Glass.large());
        std::fs::write(file(48), "a picture of the listener").unwrap();
        for icon in [AppIcon::Silver, AppIcon::Glass] {
            place(icon, &theme);
            assert_eq!(std::fs::read(file(48)).unwrap(), b"a picture of the listener");
        }
        std::fs::remove_dir_all(theme).unwrap()
    }
}
