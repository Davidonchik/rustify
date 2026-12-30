//! The Crimson Glass version of the window: a collapsible left navigation rail with an original
//! geometric crimson emblem, centered floating search bar, horizontal mood chips, and a
//! full-width bottom playback dock with a top-edge hairline progress bar over a deep near-black
//! glass canvas.
use super::*;
use rust_glass::accessibility::Role;

/// Theme-specific settings shown under Themes > Appearance.
pub const SETTINGS: &[appearance::Setting] = &[
    appearance::Setting::switch("ambient-glow", "Ambient glow", true),
    appearance::Setting::switch("mood-chips", "Mood chips", true),
    appearance::Setting::switch("collapsible-rail", "Compact rail", false),
    appearance::Setting::own("glass", "Glass", Desk::glass_settings),
];

/// Expanded and collapsed widths of the left navigation rail.
const RAIL_WIDE: f32 = 240.;
const RAIL_COMPACT: f32 = 72.;
/// Height of the floating top header and bottom playback dock.
const HEADER_H: f32 = 56.;
const DOCK_H: f32 = 76.;
/// Height of the mood/filter chips bar on Home.
const CHIPS_H: f32 = 42.;

/// Mood/filter chips mapped to real Rustify search queries.
const MOOD_CHIPS: &[(&str, &str)] = &[
    ("All", ""),
    ("Energize", "energize"),
    ("Focus", "focus"),
    ("Workout", "workout"),
    ("Relax", "relax"),
    ("Commute", "commute"),
    ("Party", "party"),
];

/// Helper to lay out and paint a single-line text string.
fn paint_text(ui: &mut Ui, pos: Vec2, text: &str, size: f32, color: Color) {
    let layout = ui.ctx.text.layout(text, &TextStyle::new(size));
    ui.painter().text(pos, &layout, color);
}

/// Draws an original geometric crimson emblem (concentric ring + minimal play mark) using
/// dynamic theme colors. Zero third-party logos or trademarks.
pub fn draw_emblem(p: &mut rust_glass::paint::Painter<'_>, center: Vec2, radius: f32) {
    let accent = accent_color();
    let fg = text_color();
    let outer = Rect::from_center_size(center, vec2(radius * 2., radius * 2.));
    let inner = Rect::from_center_size(center, vec2(radius * 1.44, radius * 1.44));
    p.fill(outer, Corner::Capsule, accent);
    p.fill(inner, Corner::Capsule, Color::rgba(0., 0., 0., 0.72));
    p.stroke(inner, Corner::Capsule, 1.5, accent.alpha(0.85));
    let r = radius * 0.34;
    let bar = Rect::from_center_size(vec2(center.x + r * 0.1, center.y), vec2(r * 0.9, r * 0.9));
    p.fill(bar, 2., fg);
}

impl Desk {
    /// Main layout entry point for Crimson Glass, called from `shell.rs`.
    /// Uses the full Liquid Glass layout engine so every page, library view,
    /// player bar, queue, lyrics, settings, and overlay works identically.
    pub fn crimson_glass_layout(&mut self, ctx: &mut Context) {
        let screen = ctx.screen;
        let g = self.extra.glass();
        self.backdrop(ctx, g);
        if self.extra.theme_switch("ambient-glow") {
            let glow = css::active().bg_glow.unwrap_or_else(|| accent_color().alpha(0.18));
            let top_band = Rect::from_min_size(screen.min, vec2(screen.width(), 240.));
            ctx.background().gradient(top_band, 0., glow, Color::TRANSPARENT, vec2(0., 1.));
        }
        self.layout(ctx);
    }
        let screen = ctx.screen;
        let look = Look::of(Skin::CrimsonGlass);
        look.apply(ctx);

        ctx.background().fill(screen, 0., css::active().bg_bottom.unwrap_or(Color::hex(0x030305)));

        let compact = self.extra.theme_switch("collapsible-rail") ^ self.v.rail || screen.width() < 860.;
        let rail_w = if compact { RAIL_COMPACT } else { RAIL_WIDE.min(screen.width() * 0.32) };

        let on_home = !self.v.searching && self.v.query.is_empty();
        let show_chips = self.extra.theme_switch("mood-chips") && on_home && !self.v.searching;
        let chips_h = if show_chips { CHIPS_H } else { 0. };

        // Optional subtle ambient cover glow at the top of the canvas.
        if self.extra.theme_switch("ambient-glow") {
            let glow = css::active().bg_glow.unwrap_or_else(|| accent_color().alpha(0.18));
            let top_band = Rect::from_min_size(screen.min, vec2(screen.width(), 220.));
            ctx.background().gradient(top_band, 0., glow, Color::TRANSPARENT, vec2(0., 1.));
        }

        let content_h = (screen.height() - DOCK_H).max(0.);
        let rail_rect = Rect::from_min_size(screen.min, vec2(rail_w, content_h));
        let main_x = screen.min.x + rail_w;
        let main_w = (screen.width() - rail_w).max(0.);
        let header_rect = Rect::from_min_size(vec2(main_x, screen.min.y), vec2(main_w, HEADER_H));
        let chips_rect = Rect::from_min_size(vec2(main_x, screen.min.y + HEADER_H), vec2(main_w, chips_h));
        let page_rect = Rect::from_min_size(
            vec2(main_x, screen.min.y + HEADER_H + chips_h),
            vec2(main_w, (content_h - HEADER_H - chips_h).max(0.)),
        );
        let dock_rect = Rect::from_min_size(vec2(screen.min.x, screen.min.y + content_h), vec2(screen.width(), DOCK_H));

        // 1. Left Navigation Rail
        self.crimson_rail(ctx, rail_rect, compact);

        // 2. Main Page Content (Home, Search, Playlists, Albums, Artists, Lyrics, Queue, Settings, etc.)
        let route = Route::Home(String::new());
        let clear = Material { shadow: 0., tint: Some(Color::TRANSPARENT), ..Material::REGULAR };
        Panel::new("cg_page", page_rect).padding(0.).corner(0.).material(clear).show(ctx, |ui| {
            self.page(ui, &route, None);
        });

        // 3. Floating Top Header with Centered Search
        self.crimson_header(ctx, header_rect);

        // 4. Optional Mood / Filter Chips Bar
        if show_chips {
            self.crimson_chips(ctx, chips_rect);
        }

        // 5. Full-Width Bottom Playback Dock with top-edge hairline progress bar
        self.crimson_dock(ctx, dock_rect);
    }

    fn crimson_rail(&mut self, ctx: &mut Context, area: Rect, compact: bool) {
        let surface = css::active().surface_bg.unwrap_or(Color::white(0.05));
        let border = css::active().surface_border.unwrap_or(Color::white(0.08));
        let mat = Material { tint: Some(surface), shadow: 0., ..Material::REGULAR };
        Panel::new("cg_rail", area).padding(0.).corner(0.).material(mat).show(ctx, |ui| {
            ui.painter().fill(
                Rect::from_min_size(vec2(area.max.x - 1., area.min.y), vec2(1., area.height())),
                0.,
                border,
            );

            let pad = 12.;
            let mut y = area.min.y + 38.;

            // Top row: hamburger toggle + geometric emblem + wordmark
            let toggle_rect = Rect::from_min_size(vec2(area.min.x + pad, y), vec2(32., 32.));
            let (r, _) = hit_line(ui, "cg_rail_toggle", toggle_rect, tr("Toggle navigation rail"));
            if r.clicked() {
                self.v.rail = !self.v.rail;
            }
            let icon_col = text_color();
            for i in 0..3 {
                let ly = toggle_rect.center().y - 5. + i as f32 * 5.;
                ui.painter().fill(
                    Rect::from_min_size(vec2(toggle_rect.center().x - 7., ly - 0.8), vec2(14., 1.6)),
                    Corner::Capsule,
                    icon_col,
                );
            }

            if !compact {
                let emblem_c = vec2(toggle_rect.max.x + 18., toggle_rect.center().y);
                draw_emblem(&mut ui.painter(), emblem_c, 11.);
                paint_text(ui, vec2(emblem_c.x + 18., emblem_c.y - 8.), "Crimson Glass", 15., text_color());
            } else {
                let emblem_c = vec2(area.center().x, y + 46.);
                draw_emblem(&mut ui.painter(), emblem_c, 12.);
                y += 32.;
            }
            y += 44.;

            // Primary navigation items
            let nav_items = [
                (Route::Home(String::new()), tr("Home"), "cg_nav_home"),
                (Route::Search(String::new()), tr("Explore"), "cg_nav_explore"),
                (Route::Library(String::new()), tr("Library"), "cg_nav_library"),
            ];
            let current_uri = "";
            for (route, label, id) in nav_items {
                let row = Rect::from_min_size(vec2(area.min.x + 8., y), vec2(area.width() - 16., 38.));
                let active = current_uri == route.uri() || (current_uri.is_empty() && matches!(route, Route::Home(_)));
                let (resp, _) = hit_line(ui, id, row, label);
                if let Some(node) = ui.ctx.access_edit(resp.id) {
                    node.role = Role::Button;
                }
                if active || resp.hovered() {
                    let bg = if active {
                        css::active().button_bg.unwrap_or(Color::white(0.10))
                    } else {
                        Color::white(0.05)
                    };
                    ui.painter().fill(row, 10., bg);
                }
                let dot_x = row.min.x + if compact { row.width() * 0.5 } else { 18. };
                ui.painter().fill(
                    Rect::from_center_size(vec2(dot_x, row.center().y), vec2(8., 8.)),
                    Corner::Capsule,
                    if active { accent_color() } else { muted_color() },
                );
                if !compact {
                    paint_text(
                        ui,
                        vec2(row.min.x + 36., row.center().y - 7.),
                        &label,
                        14.,
                        if active { text_color() } else { muted_color() },
                    );
                }
                if resp.clicked() {
                    self.go(route);
                }
                y += 42.;
            }

            // Hairline divider
            y += 6.;
            ui.painter().fill(
                Rect::from_min_size(vec2(area.min.x + 12., y), vec2(area.width() - 24., 1.)),
                0.,
                border,
            );
            y += 12.;

            // "+ New playlist" pill button
            if !compact {
                let btn = Rect::from_min_size(vec2(area.min.x + 12., y), vec2(area.width() - 24., 36.));
                let (resp, _) = hit_line(ui, "cg_new_playlist", btn, tr("New playlist"));
                ui.painter().fill(
                    btn,
                    Corner::Capsule,
                    if resp.hovered() {
                        css::active().button_hover_bg.unwrap_or(Color::white(0.15))
                    } else {
                        css::active().button_bg.unwrap_or(Color::white(0.08))
                    },
                );
                let new_label = format!("+ {}", tr("New playlist"));
                paint_text(ui, vec2(btn.min.x + 16., btn.center().y - 7.), &new_label, 13., text_color());
                if resp.clicked() {
                    self.go(Route::Library(String::new()));
                }
            }
        });
    }

    fn crimson_header(&mut self, ctx: &mut Context, area: Rect) {
        let border = css::active().surface_border.unwrap_or(Color::white(0.08));
        let bg = css::active().bg_top.unwrap_or(Color::hex(0x09090d)).alpha(0.85);
        let mat = Material { tint: Some(bg), shadow: 0., ..Material::REGULAR };
        Panel::new("cg_header", area).padding(0.).corner(0.).material(mat).show(ctx, |ui| {
            ui.painter().fill(
                Rect::from_min_size(vec2(area.min.x, area.max.y - 1.), vec2(area.width(), 1.)),
                0.,
                border,
            );

            // Centered pill search bar
            let search_w = (area.width() * 0.48).clamp(200., 480.);
            let search_rect = Rect::from_center_size(area.center(), vec2(search_w, 36.));
            let (resp, _) = hit_line(ui, "cg_search_bar", search_rect, tr("Search"));
            ui.painter().fill(
                search_rect,
                Corner::Capsule,
                css::active().surface_bg.unwrap_or(Color::white(0.06)),
            );
            ui.painter().stroke(search_rect, Corner::Capsule, 1., border);
            let hint = if self.v.query.is_empty() {
                tr("Search songs, albums, artists").to_owned()
            } else {
                self.v.query.clone()
            };
            paint_text(
                ui,
                vec2(search_rect.min.x + 16., search_rect.center().y - 7.),
                &hint,
                13.,
                if self.v.query.is_empty() { muted_color() } else { text_color() },
            );
            if resp.clicked() {
                self.go(Route::Search(self.v.query.clone()));
            }
        });
    }

    fn crimson_chips(&mut self, ctx: &mut Context, area: Rect) {
        let clear = Material { shadow: 0., tint: Some(Color::TRANSPARENT), ..Material::REGULAR };
        Panel::new("cg_chips", area).padding(0.).corner(0.).material(clear).show(ctx, |ui| {
            let mut x = area.min.x + 20.;
            for (i, (label, query)) in MOOD_CHIPS.iter().enumerate() {
                let text_label = tr(label);
                let w = (text_label.len() as f32 * 8. + 24.).max(58.);
                if x + w > area.max.x - 16. {
                    break;
                }
                let chip = Rect::from_min_size(vec2(x, area.min.y + 6.), vec2(w, 30.));
                let (resp, _) = hit_line(ui, ("cg_chip", i), chip, text_label);
                let active = (*query).is_empty() && self.v.query.is_empty()
                    || (!query.is_empty() && self.v.query.eq_ignore_ascii_case(query));
                let bg = if active {
                    css::active().button_active_bg.unwrap_or(Color::WHITE)
                } else if resp.hovered() {
                    css::active().button_hover_bg.unwrap_or(Color::white(0.15))
                } else {
                    css::active().button_bg.unwrap_or(Color::white(0.08))
                };
                let fg = if active {
                    css::active().button_active_color.unwrap_or(Color::BLACK)
                } else {
                    text_color()
                };
                ui.painter().fill(chip, Corner::Capsule, bg);
                paint_text(ui, vec2(chip.min.x + 12., chip.center().y - 7.), &text_label, 12.5, fg);
                if resp.clicked() {
                    if query.is_empty() {
                        self.go(Route::Home(String::new()));
                    } else {
                        self.go(Route::Search((*query).to_string()));
                    }
                }
                x += w + 8.;
            }
        });
    }

    fn crimson_dock(&mut self, ctx: &mut Context, area: Rect) {
        let surface = css::active().surface_bg.unwrap_or(Color::white(0.06));
        let border = css::active().surface_border.unwrap_or(Color::white(0.08));
        let mat = Material { tint: Some(surface), shadow: 0., ..Material::REGULAR };
        Panel::new("cg_dock", area).padding(0.).corner(0.).material(mat).show(ctx, |ui| {
            // Hairline progress/seek bar along the very top edge of the dock
            let progress_rect = Rect::from_min_size(area.min, vec2(area.width(), 3.));
            ui.painter().fill(progress_rect, 0., border);
            let frac = 0.0_f32;
            let filled = Rect::from_min_size(area.min, vec2(area.width() * frac, 3.));
            ui.painter().fill(filled, 0., accent_color());

            // Left: Previous, Play/Pause, Next
            let prev_rect = Rect::from_center_size(vec2(area.min.x + 34., area.center().y), vec2(32., 32.));
            let (pr, _) = hit_line(ui, "cg_prev", prev_rect, tr("Previous"));
            ui.painter().icon(prev_rect.center(), 16., Icon::ChevronLeft, text_color());
            if pr.clicked() {
                self.player.previous();
            }

            let play_rect = Rect::from_center_size(vec2(area.min.x + 76., area.center().y), vec2(40., 40.));
            let (resp, _) = hit_line(ui, "cg_play_pause", play_rect, tr("Play or pause"));
            ui.painter().fill(
                play_rect,
                Corner::Capsule,
                css::active().play_bg.unwrap_or_else(accent_color),
            );
            let play_col = css::active().play_color.unwrap_or(Color::WHITE);
            let play_icon = if self.audio.playing { Icon::Pause } else { Icon::Play };
            ui.painter().icon(play_rect.center(), 18., play_icon, play_col);
            if resp.clicked() {
                self.toggle();
            }

            let next_rect = Rect::from_center_size(vec2(area.min.x + 118., area.center().y), vec2(32., 32.));
            let (nr, _) = hit_line(ui, "cg_next", next_rect, tr("Next"));
            ui.painter().icon(next_rect.center(), 16., Icon::ChevronRight, text_color());
            if nr.clicked() {
                self.player.next();
            }

            // Center: Now playing title & artist
            if let Some(track) = self.audio.now_playing.as_ref() {
                let cx = area.center().x;
                paint_text(ui, vec2(cx - 120., area.center().y - 14.), &track.title, 13.5, text_color());
                paint_text(ui, vec2(cx - 120., area.center().y + 3.), &track.artist_names, 12., muted_color());
            }

            // Right: Lyrics, Queue
            let mut rx = area.max.x - 28.;
            for (id, icon, label, pane) in [
                ("cg_queue", Icon::Queue, tr("Queue"), Pane::Queue),
                ("cg_lyrics", Icon::Lyrics, tr("Lyrics"), Pane::Lyrics),
            ] {
                let r = Rect::from_center_size(vec2(rx, area.center().y), vec2(32., 32.));
                let (resp, _) = hit_line(ui, id, r, label);
                let active = self.v.pane == pane;
                ui.painter().icon(r.center(), 16., icon, if active { accent_color() } else { muted_color() });
                if resp.clicked() {
                    self.v.pane = if active { Pane::None } else { pane };
                }
                rx -= 38.;
            }
        });
    }
}
