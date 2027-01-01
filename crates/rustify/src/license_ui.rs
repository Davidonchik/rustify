//! Optional offline viewer. It opens without starting the player or an account session.
use super::*;
use rustify_core::licensing as terms;

pub fn show() -> Result<(), String> {
    let extra = load_appearance().unwrap_or_default();
    run(
        Options {
            title: terms::TITLE.into(),
            app_id: APP_ID.into(),
            icon: Some(icons::chosen().picture(64)),
            size: (800., 630.),
            min_size: (620., 430.),
            ..Default::default()
        },
        Viewer::new(extra),
    )
}

struct Viewer {
    paragraphs: Vec<(String, bool)>,
    extra: Extras,
    css: css::CssWatcher,
    window: Option<Arc<Window>>,
    glow: Option<ImageId>,
    error: String,
}

impl Viewer {
    fn new(extra: Extras) -> Self {
        let mut css = css::CssWatcher::new(css::default_css_path());
        css.set_enabled(extra.custom_css);
        let mut paragraphs = Vec::new();
        for name in ["LICENSE", "LICENSE.md"] {
            let body = terms::DOCUMENTS.iter().find(|doc| doc.0 == name).unwrap().1;
            for part in body.replace("\r\n", "\n").split("\n\n") {
                let text = part.trim();
                if text.is_empty() {
                    continue;
                }
                let clean = |s: &str| s.replace("**", "").replace('`', "");
                if text.starts_with('|') {
                    for row in text.lines().filter(|row| !row.starts_with("| ---")) {
                        let cells = row.trim_matches('|').trim().replace(" | ", "   ·   ");
                        paragraphs.push((clean(&cells), false));
                    }
                } else {
                    let heading = text.starts_with('#')
                        || matches!(text, "MIT License" | "Rustify licensing by component");
                    let lines = text
                        .trim_start_matches('#')
                        .lines()
                        .map(|line| line.trim_start_matches("> ").trim())
                        .collect::<Vec<_>>();
                    let separator = if text.contains("\n  crates/") || text.starts_with("- ") {
                        "\n"
                    } else {
                        " "
                    };
                    paragraphs.push((clean(&lines.join(separator)), heading));
                }
            }
        }
        Self {
            paragraphs,
            extra,
            css,
            window: None,
            glow: None,
            error: String::new(),
        }
    }

    fn skin(&self) -> Skin {
        self.extra
            .skin
            .or(user_data::OWN_NAME.map(|_| Skin::Apple))
            .unwrap_or_default()
    }

    fn document(&mut self, ui: &mut Ui) {
        let a = ui.available();
        let (w, h) = (a.width(), a.height());
        text_snug(
            ui,
            sub(a, 0., 0., w, 34.),
            terms::TITLE,
            23.,
            Weight::Bold,
            text_color(),
        );
        let detail = if self.error.is_empty() {
            concat!("Rustify ", env!("CARGO_PKG_VERSION"))
        } else {
            &self.error
        };
        text_snug(
            ui,
            sub(a, 0., 36., w, 22.),
            detail,
            13.,
            Weight::Medium,
            muted_color(),
        );
        let height = (h - 126.).max(80.);
        ui.in_rect("terms", sub(a, 0., 62., w, height), |ui| {
            ScrollArea::new()
                .id("license-scroll")
                .height(height)
                .fade(6., 12.)
                .show(ui, |ui| {
                    let width = (ui.available_width() - 18.).max(80.);
                    for (paragraph, heading) in &self.paragraphs {
                        let style = if *heading {
                            TextStyle::new(17.).weight(Weight::Bold)
                        } else {
                            TextStyle::new(14.)
                        };
                        ui.styled_text(paragraph, style.wrap(width).leading(1.16), text_color());
                        ui.space(12.);
                    }
                });
        });
        let close = tr("Close");
        let save = tr("Save documents");
        let mut width =
            |s: &str| (ui.ctx.measure(s, 14., Weight::Bold).x + 48.).clamp(120., (w - 12.) * 0.5);
        let right = width(close);
        let left = width(save);
        if pill(
            ui,
            "save",
            sub(a, w - right - left - 12., h - 44., left, 44.),
            save,
            None,
            false,
        ) {
            let path = terms::directory();
            match terms::export(&path) {
                Ok(()) => {
                    self.error.clear();
                    css::show_folder(&path);
                }
                Err(e) => self.error = e.to_string(),
            }
        }
        if pill(
            ui,
            "close",
            sub(a, w - right, h - 44., right, 44.),
            close,
            None,
            true,
        ) {
            ui.ctx.host_commands.push(HostCommand::Close);
        }
    }
}

impl App for Viewer {
    fn decorations(&self) -> bool {
        !chrome::OWN_FRAME
    }

    fn corner_radius(&self) -> f32 {
        if cfg!(any(windows, target_os = "macos")) {
            0.
        } else {
            14.
        }
    }

    fn host_window(&mut self, w: Arc<Window>) {
        chrome::native_frame(&w, true);
        chrome::follow_screen(&w);
        chrome::window_menu();
        self.css.set_window(w.clone());
        self.window = Some(w);
    }

    fn setup(&mut self, ctx: &mut Context) {
        ctx.theme.dark = true;
        ctx.theme.body_size = 15.;
        ctx.theme.scroll_bars = true;
        ctx.theme.reduce_motion = self.extra.reduce;
        ctx.quality = Quality::Reduced;
        load_fonts(ctx);
        css::set_skin(self.skin());
        fonts(ctx, self.skin());
        self.glow = Some(glow(ctx));
    }

    fn update(&mut self, ctx: &mut Context, _: &FrameInfo) {
        if ctx.input.take_key(Key::Escape) {
            ctx.host_commands.push(HostCommand::Close);
            return;
        }
        ctx.text.set_locale(i18n::current().glyphs());
        self.css.poll();
        let skin = self.skin();
        let light = skin == Skin::Apple
            && !css::theme_has_bg()
            && match self.extra.appearance {
                Appearance::Light => true,
                Appearance::Dark => false,
                Appearance::System => native::light_system(),
            };
        ctx.set_negative(light);
        css::set_light(light);
        let look = Look::of(skin);
        look.apply(ctx);
        css::apply_to_context(ctx, ACCENT);
        self.extra.glass().apply(ctx);
        let screen = ctx.screen;
        let top = chrome::top_inset(match skin {
            Skin::Spotify => {
                chrome::set_line(spotify::TOP);
                ctx.background()
                    .fill(screen, 0., css::active().bg_top.unwrap_or(Color::BLACK));
                spotify::TOP
            }
            Skin::Apple => {
                ctx.background().fill(
                    screen,
                    0.,
                    css::active().bg_top.unwrap_or(Color::gray(0.13)),
                );
                apple::TOP
            }
            Skin::Glass => {
                background_bleed(ctx, self.glow.unwrap(), accent_color(), 0.);
                40.
            }
        });
        if skin != Skin::Glass && chrome::own_frame() {
            region(ctx, "license-title", rect(24., 0., 160., top), |ui| {
                text(
                    ui,
                    ui.available(),
                    "Rustify",
                    14.,
                    Weight::Bold,
                    text_color(),
                );
            });
        }
        let mut page = screen.expand(-look.gap);
        page.min.y = top;
        if skin == Skin::Spotify && !css::see_through() {
            ctx.background()
                .fill(page, look.radius, spotify::panel_color());
            region(ctx, "license", page.expand(-24.), |ui| self.document(ui));
        } else {
            Panel::new("license", page)
                .corner(look.radius)
                .padding(24.)
                .show(ctx, |ui| self.document(ui));
        }
        if let Some(window) = self.window.as_deref() {
            chrome::match_skin(window);
            chrome::controls(ctx, window);
        }
        #[cfg(test)]
        if self.window.is_none() && chrome::own_frame() {
            if skin == Skin::Glass {
                let _ = chrome::strip(ctx, false, false);
            } else {
                let _ = chrome::strip_in_line(ctx, false, false, true);
            }
        }
        ctx.set_negative(false);
    }
}

#[test]
#[ignore = "renders the license viewer on a GPU"]
fn license_viewer_skins() {
    use rust_glass::{headless::Headless, input::Event as E};
    for (name, skin, appearance) in [
        ("glass", Skin::Glass, Appearance::Dark),
        ("spotify", Skin::Spotify, Appearance::Dark),
        ("apple", Skin::Apple, Appearance::Dark),
        ("light", Skin::Apple, Appearance::Light),
    ] {
        let mut host = Headless::new(800, 630, 1.).unwrap();
        let mut app = Viewer::new(Extras::default());
        app.extra.skin = Some(skin);
        app.extra.appearance = appearance;
        assert_eq!(app.decorations(), !chrome::OWN_FRAME);
        app.setup(&mut host.ctx);
        host.step(&mut app, 0.02, &[E::Focus(true)]);
        host.settle(&mut app, 0.4);
        if let Some(dir) = std::env::var_os("RUSTIFY_LICENSE_SCREEN") {
            let file = std::path::PathBuf::from(dir).join(format!("{name}.png"));
            image::RgbaImage::from_raw(800, 630, host.pixels())
                .unwrap()
                .save(file)
                .unwrap();
        }
    }
}
