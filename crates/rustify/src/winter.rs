// SPDX-FileCopyrightText: 2026-2027 Davidonchik
// SPDX-License-Identifier: LicenseRef-Rustify-1.0
// See Schedule A.1 in docs/licensing-v1/LICENSE.md.
//! Snow is decorative. Controls report their final geometry and interactions during layout;
//! the overlay has no hit targets and is painted before menus and modal sheets.
use super::*;
use rust_glass::paint::Painter;
use std::f32::consts::TAU;

#[derive(Default)]
pub struct State {
    prompt: Option<Prompt>,
    next_check: f64,
    opened: f64,
    starred: Option<f64>,
    weather: snow::Weather,
    #[cfg(test)]
    pub calendar: Option<(i32, bool)>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Prompt {
    Snow,
    NewYear(i32),
}

fn due(extra: &Extras, (year, greeting_day): (i32, bool)) -> Option<Prompt> {
    if extra.snow.is_none() {
        Some(Prompt::Snow)
    } else if greeting_day && year > extra.greeted_year {
        Some(Prompt::NewYear(year))
    } else {
        None
    }
}

fn local_date(year: i32, month: i32, day: i32) -> (i32, bool) {
    // Give users installing the first winter update a week to see it.
    let last_day = if year == 2027 { 7 } else { 1 };
    (year, month == 1 && (1..=last_day).contains(&day))
}

#[cfg(windows)]
fn calendar() -> (i32, bool) {
    // SAFETY: GetLocalTime returns a SYSTEMTIME by value, without caller-owned buffers.
    let now = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    local_date(now.wYear.into(), now.wMonth.into(), now.wDay.into())
}

#[cfg(unix)]
fn calendar() -> (i32, bool) {
    let mut local = std::mem::MaybeUninit::uninit();
    // SAFETY: time accepts null. localtime_r initializes our own tm on success.
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        if now == -1 || libc::localtime_r(&now, local.as_mut_ptr()).is_null() {
            return (0, false);
        }
        let day = local.assume_init();
        local_date(day.tm_year + 1900, day.tm_mon + 1, day.tm_mday)
    }
}

impl Desk {
    pub fn winter_prompt(&mut self, ctx: &mut Context) {
        let w = &self.v.winter;
        if w.open()
            || !ctx.input.focused
            || ctx.time < w.next_check
            || ctx.any_active()
            || self.v.editing
            || self.v.recording.is_some()
            || self.v.menu.is_some()
            || self.updater.visible()
            || self.news.as_ref().is_some_and(|n| n.visible())
            || self.dj.open
            || self.editing_mix()
            || self.mixer.confirm.is_some()
            || self.v.artist_modal.is_some()
            || self.v.credits.is_some()
            || self.v.cover_view.is_some()
            || self.v.feed.is_some()
        {
            return;
        }
        #[cfg(test)]
        let Some(today) = w.calendar
        else {
            return;
        };
        #[cfg(not(test))]
        let today = calendar();
        let w = &mut self.v.winter;
        w.next_check = ctx.time + 1.;
        let Some(prompt) = due(&self.extra, today) else {
            return;
        };
        ctx.close_popups();
        ctx.set_focus(None);
        w.prompt = Some(prompt);
        w.opened = ctx.time;
        w.starred = None;
        match prompt {
            Prompt::Snow => self.extra.snow = Some(true),
            Prompt::NewYear(year) => self.extra.greeted_year = year,
        }
        self.save_interface();
    }
}

mod snow;
pub use snow::{button_snow, field, icon_snow, ledge, rail, track, Control};

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

// Stable between frames, including when a panel moves.
fn noise(i: u64) -> f32 {
    let k = (i ^ (i >> 32)).wrapping_mul(0x9e3779b97f4a7c15);
    let z = (k ^ (k >> 29)).wrapping_mul(0xbf58476d1ce4e5b9);
    (z >> 40) as f32 / 16777216.
}

fn dot(p: &mut Painter, at: Vec2, radius: f32, c: Color) {
    p.fill(
        Rect::from_center_size(at, Vec2::splat(2. * radius)),
        Corner::Capsule,
        c,
    );
}

fn direction(angle: f32) -> Vec2 {
    vec2(angle.cos(), angle.sin())
}

fn crystal(p: &mut Painter, at: Vec2, r: f32, angle: f32, c: Color) {
    let w = (r * 0.078).max(0.85);
    for i in 0..6 {
        let a = angle + i as f32 * TAU / 6.;
        let axis = direction(a) * r;
        p.line(at, at + axis, w, c);
        if r > 6. {
            for sign in [-1., 1.] {
                let v = at + axis * 0.52;
                p.line(v, v + direction(a + sign * 0.89) * (r * 0.34), w, c);
            }
        }
        if r > 16. {
            p.line(
                at + axis * 0.32,
                at + direction(a + TAU / 6.) * (r * 0.32),
                w * 0.68,
                c,
            );
            dot(p, at + axis, w * 0.75, c);
        }
    }
}

impl State {
    pub fn open(&self) -> bool {
        self.prompt.is_some()
    }
    pub fn start(&mut self, ctx: &mut Context, enabled: Option<bool>) {
        self.weather.start(ctx, enabled == Some(true));
    }
    pub fn shake(&mut self, control: Control) {
        self.weather.shake(control);
    }
    pub fn paint(&mut self, ctx: &mut Context, enabled: Option<bool>) {
        self.weather.paint(ctx, enabled == Some(true));
    }

    #[cfg(all(test, feature = "lab"))]
    pub fn shedding(&self) -> bool {
        self.weather.shedding()
    }
}

impl Desk {
    pub fn winter_dialog(&mut self, ctx: &mut Context) {
        let w = &mut self.v.winter;
        let Some(prompt) = w.prompt else { return };
        let still = ctx.theme.reduce_motion;
        let elapsed = (ctx.time - w.opened) as f32;
        let fade = if still { 1. } else { smooth(elapsed / 0.32) };
        if fade < 1. {
            ctx.request_repaint();
        }
        let screen = ctx.screen;
        let layer = ctx.layer(Id::new("winter-veil"), Order::Modal);
        ctx.interact(Id::new("winter-block"), screen, screen, layer, Sense::Click);
        let negative = ctx.negative();
        let light = negative || text_color().luma() < 0.48;
        let size = match prompt {
            Prompt::Snow => vec2(372., 166.),
            Prompt::NewYear(_) => vec2(480., 420.),
        };
        let area = Rect::from_center_size(screen.center(), size);
        let mut done = ctx.input.take_key(Key::Escape);
        let mut changed = false;
        if !still && ctx.quality != Quality::Low && fade > 0.01 {
            ctx.painter(layer, screen).blur(screen, 0., 8. * fade);
        }
        ctx.set_negative(false);
        ctx.painter(layer, screen)
            .fill(screen, 0., Color::black(0.42 * fade));
        ctx.set_negative(negative);
        ctx.clear_focus_list();
        let scale = 0.95 + 0.05 * fade;
        let panel = area.scale_from_center(scale, scale);
        let corner = if css::spotify() {
            spotify::corner()
        } else {
            self.look.radius
        };
        Panel::new("winter-card", panel)
            .order(Order::Popup)
            .padding(0.)
            .corner(corner)
            .presence(fade)
            .show(ctx, |ui| {
                let a = ui.available();
                w.weather.front = Some(ui.layer);
                ledge(ui, a, corner);
                let ink = text_color();
                match prompt {
                    Prompt::Snow => {
                        let on = self.extra.snow.unwrap_or(true);
                        let row = sub(a, 24., 26., a.width() - 48., 52.);
                        let toggle = ui.in_rect("winter-setting", row, |ui| {
                            library::setting_row(ui, tr("Snow"), 52.)
                        });
                        if library::toggle_in(ui, toggle, tr("Snow"), on) {
                            self.extra.snow = Some(!on);
                            changed = true;
                            ui.ctx.request_repaint();
                        }
                    }
                    Prompt::NewYear(year) => {
                        let title = sub(a, 22., 44., a.width() - 44., 40.);
                        mark_heading(ui, title, tr("Happy New Year!"));
                        center_snug(
                            ui,
                            sub(a, 24., 20., a.width() - 48., 22.),
                            &year.to_string(),
                            15.,
                            Weight::Bold,
                            ink.fade(0.72),
                        );
                        center_snug(ui, title, tr("Happy New Year!"), 30., Weight::Bold, ink);
                        center_snug(
                            ui,
                            sub(a, 25., 86., a.width() - 50., 25.),
                            tr("Enjoying Rustify?"),
                            16.,
                            Weight::Medium,
                            ink.fade(0.78),
                        );
                        w.invite(ui, a, ink, light);
                    }
                }
                let b = sub(a, 24., a.height() - 70., a.width() - 48., 46.);
                done |= button(
                    ui,
                    "winter-done",
                    b,
                    tr("Done"),
                    None,
                    16.,
                    Tone::Main,
                    true,
                );
            });
        ctx.set_negative(negative);
        if done {
            w.prompt = None;
            w.next_check = 0.;
            ctx.set_focus(None);
            ctx.request_repaint();
        }
        if changed {
            self.save_interface();
        }
    }
}

impl State {
    fn invite(&mut self, ui: &mut Ui, a: Rect, ink: Color, light: bool) {
        let still = ui.ctx.theme.reduce_motion;
        let mid = a.center() - vec2(0., 11.);
        let mut hover = 0.;
        let label = tr("Star Rustify on GitHub");
        if self.starred.is_none() {
            let target = Rect::from_center_size(mid + vec2(0., 29.), vec2(304., 192.));
            let (r, h) = hit(ui, "winter-star", target, label);
            hover = h;
            if r.clicked() {
                self.starred = Some(ui.ctx.time);
            }
        }
        let t = self.starred.map_or(0., |start| {
            if still {
                3.
            } else {
                (ui.ctx.time - start) as f32
            }
        });
        if self.starred.is_some() && t < 2.6 {
            ui.ctx.request_repaint();
        }
        let gild = smooth(t / 0.37);
        let rise = smooth((t - 0.30) / 1.13);
        let shift = smooth((t - 1.55) / 0.84);
        let spin = TAU * smooth((t - 0.29) / 1.32);
        let base = mid + vec2(-134. * shift, 86.);
        let tip = base - vec2(0., 147. * rise);
        // The growing tip must actually reach the star before lifting it.
        let lift = ((rise - 0.48) / 0.52).clamp(0., 1.);
        let star = mid + vec2(-134. * shift, -61. * lift);
        let negative = ui.ctx.set_negative(false);
        let gold = Color::hex(0xffc239);
        let mut p = ui.painter();
        let size = 76. + 8. * hover + 14. * (gild * std::f32::consts::PI).sin() - 38. * rise;
        let glow = Rect::from_center_size(star, Vec2::splat(size * 0.82));
        p.shadow(glow, 46., 28., gold.fade(0.14 + 0.22 * gild + 0.13 * hover));
        for n in 1..=23 {
            let ray = direction(noise(n * 7) * TAU);
            let xy = mid
                + vec2(
                    ray.x * (90. + 95. * noise(n)),
                    ray.y * (52. + 29. * noise(n)),
                );
            let c = (if light { Color::BLACK } else { ink })
                .fade((0.15 + 0.34 * noise(n * 49)) * (1. - shift));
            if n % 4 == 0 {
                crystal(&mut p, xy, 4., n as f32, c);
            } else {
                dot(&mut p, xy, 1.6, c);
            }
        }
        if rise > 0. {
            tree(&mut p, tip, rise, spin, light);
        }
        if gild < 1. {
            p.icon(
                star,
                size,
                Icon::StarOutline,
                (if light { Color::BLACK } else { ink })
                    .lerp(gold, hover)
                    .fade(1. - gild),
            );
        }
        if gild > 0. {
            golden_star(&mut p, star, size * 0.415, spin, gild);
        }
        ui.ctx.set_negative(negative);
        if rise < 1. {
            center_snug(
                ui,
                sub(a, 22., 279., a.width() - 44., 32.),
                label,
                16.,
                Weight::Semibold,
                ink.fade(1. - rise),
            );
        }
        if shift > 0. {
            let b = sub(a, 192. + 28. * (1. - shift), 159., 253., 102.);
            let opacity = ui.opacity;
            ui.opacity *= shift;
            let command = tr("Open GitHub and click Star");
            let (r, h) = hit(
                ui,
                "winter-repo",
                rect(b.left(), b.top(), b.width(), 165.),
                command,
            );
            guide(ui, b, ink, h);
            center_snug(
                ui,
                sub(b, -6., 113., b.width() + 12., 40.),
                command,
                14.,
                Weight::Semibold,
                ink,
            );
            ui.opacity = opacity;
            if r.clicked() {
                ui.ctx.host_commands.push(HostCommand::OpenUrl(
                    "https://github.com/Davidonchik/rustify".into(),
                ));
            }
        }
    }
}

// Project the lit branches of each tier back to front. The ornaments travel around
// the trunk with their branches. The star turns through the same azimuth.
fn tree(p: &mut Painter, tip: Vec2, k: f32, angle: f32, light: bool) {
    let at = |x, y| tip + vec2(x, y) * k;
    let foot = Rect::from_center_size(at(0., 147.), vec2(126., 9.) * k);
    p.shadow(foot, 8., 7., Color::black(0.26));
    p.fill(foot, Corner::Capsule, Color::hex(0xbde2f6).fade(0.7));
    p.line(at(0., 119.), at(0., 143.), 14. * k, Color::hex(0x965837));
    for (layer, (start, width, height)) in [
        (65., 65., 61.),
        (39., 54., 59.),
        (17., 42., 53.),
        (4., 29., 39.),
    ]
    .into_iter()
    .enumerate()
    {
        let mut ring: [_; 32] = std::array::from_fn(|i| {
            let (x, z) = (angle + i as f32 * TAU / 32. + layer as f32 * 0.57).sin_cos();
            (x, z, i as u64)
        });
        ring.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (x, z, i) in ring {
            let depth = (1. + z) * 0.5;
            let length = width * (0.88 + 0.12 * noise(i + 31));
            let y = start + height + 8. * z - 4. * noise(i + 5);
            let end = at(x * length, y);
            let c = Color::hex(0x054237).lerp(
                Color::hex(0x24c688),
                (0.55 * depth + 0.23 * noise(i) - x * 0.18).clamp(0., 1.),
            );
            let knee = at(x * length * 0.58, y - height * 0.24);
            p.line(at(x * 4., start + 4.), knee, k * 12., c);
            p.line(knee, end, k * 9., c);
            p.line(
                end,
                end + vec2(x * 3., -1.) * k,
                k * 4.,
                Color::hex(0xcbf2fa),
            );
            if i % 4 == layer as u64 && z > 0. {
                let bulb = end - vec2(0., 6.) * k;
                let lit = if i % 3 == 0 {
                    Color::hex(0xff6261)
                } else {
                    Color::hex(0xffce46)
                };
                dot(p, bulb, 6. * k, lit.fade(if light { 0.26 } else { 0.38 }));
                dot(p, bulb, 3.5 * k, lit);
                dot(p, bulb - vec2(1., 1.) * k, k, Color::WHITE);
            }
        }
    }
}

fn golden_star(p: &mut Painter, center: Vec2, r: f32, spin: f32, opacity: f32) {
    let squash = spin.cos().abs().max(0.09);
    let point = |i: usize| {
        let v = direction((i as f32 / 10. - 0.25) * TAU);
        vec2(v.x * squash, v.y) * if i % 2 == 0 { r } else { r * 0.49 }
    };
    for edge in 0..10 {
        let a = point(edge);
        let b = point(edge + 1);
        let shade = Color::hex(0xf99510).lerp(
            Color::hex(0xffef86),
            (0.5 - (a.y + b.y) * 0.32 / r + 0.18 * (spin + edge as f32 * 2.).cos()).clamp(0., 1.),
        );
        for i in 0..=17 {
            let v = a + (b - a) * (i as f32 / 17.);
            p.line(center, center + v, 2., shade.fade(opacity));
        }
        p.line(
            center + a,
            center + b,
            1.4,
            Color::hex(0xffe682).fade(opacity),
        );
    }
}

fn guide(ui: &mut Ui, a: Rect, ink: Color, hover: f32) {
    let gold = accent_color();
    let mut p = ui.painter();
    p.fill(
        a,
        14.,
        css::active()
            .surface_bg
            .unwrap_or_else(|| ink.fade(0.065))
            .lerp(ink, 0.04 * hover),
    );
    p.stroke(a, 14., 1., ink.fade(0.19));
    for i in 0..3 {
        dot(
            &mut p,
            a.min + vec2(15. + i as f32 * 10., 14.),
            2.5,
            ink.fade(0.42),
        );
    }
    p.line(
        a.min + vec2(0., 27.),
        a.min + vec2(a.width(), 27.),
        1.,
        ink.fade(0.13),
    );
    let b = sub(a, 153., 45., 82., 36.);
    p.fill(b, 7., gold.fade(0.15));
    p.stroke(b, 7., 1.5, gold);
    p.icon(b.min + vec2(19., 18.), 19., Icon::StarOutline, ink);
    let cursor = b.min + vec2(65., 29.);
    for (w, c) in [(5., Color::BLACK), (2.5, Color::WHITE)] {
        for v in [vec2(12., 16.), vec2(3., 11.), vec2(10., 5.)] {
            p.line(cursor, cursor + v, w, c);
        }
    }
    text(
        ui,
        sub(a, 16., 39., 130., 19.),
        "Davidonchik /",
        13.,
        Weight::Medium,
        ink.fade(0.72),
    );
    text(
        ui,
        sub(a, 16., 57., 130., 28.),
        "rustify",
        19.,
        Weight::Bold,
        ink,
    );
    text(
        ui,
        sub(b, 34., 0., 46., 36.),
        "Star",
        14.,
        Weight::Semibold,
        ink,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_year_uses_local_dates_and_only_one_greeting() {
        let mut extra = Extras::default();
        assert_eq!(due(&extra, local_date(2027, 1, 7)), Some(Prompt::Snow));
        extra.snow = Some(false);
        for (year, last_day) in [(2026, 1), (2027, 7), (2028, 1)] {
            assert_eq!(due(&extra, local_date(year - 1, 12, 31)), None);
            for day in 1..=last_day {
                assert_eq!(due(&extra, local_date(year, 1, day)), Some(Prompt::NewYear(year)));
            }
            assert_eq!(due(&extra, local_date(year, 1, last_day + 1)), None);
            assert_eq!(due(&extra, local_date(year, 2, 1)), None);
            extra.greeted_year = year;
            for day in 1..=last_day {
                assert_eq!(due(&extra, local_date(year, 1, day)), None);
            }
        }
    }

    #[test]
    fn old_settings_and_annual_reminder() {
        let mut extra: Extras = serde_json::from_str("{}").unwrap();
        assert_eq!(due(&extra, (2027, true)), Some(Prompt::Snow));
        extra.snow = Some(false);
        assert_eq!(due(&extra, (2026, false)), None);
        assert_eq!(due(&extra, (2027, true)), Some(Prompt::NewYear(2027)));
        extra.greeted_year = 2027;
        let saved: Extras = serde_json::from_slice(&serde_json::to_vec(&extra).unwrap()).unwrap();
        assert_eq!(saved.snow, Some(false));
        assert_eq!(due(&saved, (2027, true)), None);
        assert_eq!(due(&saved, (2026, true)), None);
        assert_eq!(due(&saved, (2028, false)), None);
        assert_eq!(due(&saved, (2028, true)), Some(Prompt::NewYear(2028)));
        assert_eq!(due(&saved, local_date(2027, 1, 7)), None);
        assert!(calendar().0 > 0);
    }

    #[test]
    fn snow_fades_and_stops() {
        let mut w = State::default();
        let mut ctx = Context::new();
        let mut frame = |w: &mut State, enabled, reduce, i| {
            ctx.begin_frame(vec2(800., 600.), 1., i as f64 * 0.05, &[]);
            ctx.input.focused = true;
            ctx.theme.reduce_motion = reduce;
            w.start(&mut ctx, Some(enabled));
            w.paint(&mut ctx, Some(enabled));
            ctx.end_frame();
            ctx.repaint_deadline()
        };
        for i in 0..10 {
            frame(&mut w, true, false, i);
        }
        assert!(w.weather.level > 0. && w.weather.level < 1.);
        let level = w.weather.level;
        frame(&mut w, false, false, 10);
        assert!(w.weather.level > 0. && w.weather.level < level);
        for i in 11..24 {
            frame(&mut w, false, false, i);
        }
        assert_eq!(w.weather.level, 0.);
        assert!(frame(&mut w, false, false, 24).is_none());
        assert!(frame(&mut w, true, true, 25).is_none());
        assert_eq!(w.weather.level, 1.);
        assert!(frame(&mut w, false, true, 26).is_none());
        assert_eq!(w.weather.level, 0.);
    }
}
