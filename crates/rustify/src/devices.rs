//! The devices in the column on the right: those of Spotify Connect, the switch that links Rustify
//! to them, and what this computer plays the sound on.
use super::*;
use connect::{DeviceKind, DeviceView};
use device_names::Aside;
use rust_glass::geometry::smoothstep;

/// Height of the device that plays, of the others, and of the switch below them.
const ACTIVE: f32 = 82.;
const LINE: f32 = 60.;
const SWITCH: f32 = 78.;
/// How round their glass is, and the mark of a line inside of it.
const ROUND: f32 = 22.;
const INSIDE: f32 = 17.;
/// Where the words begin.
const WORDS: f32 = 66.;

pub fn icon_of(kind: DeviceKind) -> Icon {
    use DeviceKind as K;
    match kind {
        K::Computer | K::Chromebook | K::Observer => Icon::Desktop,
        K::Phone | K::Tablet | K::Smartwatch => Icon::Smartphone,
        K::Tv | K::CastVideo | K::CastAudio | K::Stb => Icon::Cast,
        K::Speaker | K::Avr | K::AudioDongle | K::HomeThing => Icon::Speaker,
        K::GameConsole => Icon::Gamepad,
        K::Automobile | K::CarThing => Icon::Car,
        _ => Icon::Devices,
    }
}
/// Whether the music can go to `dev`.
pub fn ready(snap: &connect::ConnectState, dev: &DeviceView) -> bool {
    snap.connected && dev.can_play && !dev.is_offline && dev.can_transfer
}
/// The same for one that was clicked, and says why not.
pub fn can_go(ui: &mut Ui, snap: &connect::ConnectState, dev: &DeviceView) -> bool {
    if !snap.connected {
        ui.ctx.toast(Some(Icon::Warning), tr("Spotify Connect is offline."))
    } else if !ready(snap, dev) {
        ui.ctx.toast(Some(Icon::Info), tr("This device can't receive playback."))
    } else if snap.cluster.as_ref().is_none_or(|c| c.active_device_id.is_empty()) {
        ui.ctx.toast(Some(Icon::Info), tr("There is no active playback to transfer."))
    } else {
        return true;
    }
    false
}
/// The round sign in front of a device. `on` fills it with the accent color.
fn badge(ui: &mut Ui, mid: Vec2, size: f32, i: Icon, c: Color, on: f32) {
    let mut p = ui.painter();
    p.fill(Rect::from_center_size(mid, Vec2::splat(size)), Corner::Capsule, Color::white(0.10).lerp(accent_color(), on));
    p.icon(mid, size * 0.55, i, c.lerp(ink_color(), on))
}
/// Room for `n` lines on one piece of glass, with their words `x` from its edge. The version of Spotify has them on the bare panel.
fn lines(ui: &mut Ui, key: &str, n: usize, h: f32, x: f32) -> Rect {
    let g = row(ui, n as f32 * h);
    if !css::spotify() {
        card(ui, key, g, ROUND, 0.);
        for i in 1..n {
            let y = g.top() + i as f32 * h;
            ui.painter().line(vec2(g.left() + x, y), vec2(g.right() - 16., y), 1., Color::white(0.07))
        }
    }
    g
}
/// The light behind a line under the pointer, and the color of one that is `on`.
fn mark(ui: &mut Ui, b: Rect, hover: f32, down: f32, on: f32) {
    ui.painter().fill(b.shrink(5. + down * 2.), INSIDE, Color::white(0.08 * hover).lerp(accent_color().fade(0.19), on))
}

impl Desk {
    /// Links Rustify to the other devices of the account, or lets it play on its own while they
    /// play something else.
    pub fn sync_devices(&mut self, on: bool) {
        self.extra.no_connect = !on;
        self.v.connect_pending = None;
        self.v.remote_ab.clear();
        self.connect.enable(on);
        self.save()
    }
    pub fn devices(&mut self, ui: &mut Ui) {
        if self.remote_target().is_none()
            && !self.audio.audio_loading
            && (self.audio.playing || self.audio.paused)
            && self.audio.sample_rate > 0
            && self.audio.output_sample_rate > 0
        {
            let heading = row(ui, 28.);
            text(ui, heading, tr("Audio signal path"), 15., Weight::Semibold, WHITE);
            para(ui, &self.audio.format_label);
            let rate = self.audio.output_sample_rate;
            para(ui, &format!("{} · {:.1} kHz · {}", tr("Audio output"), rate as f64 / 1000., self.audio.audio_backend));
            if self.extra.eq_enabled {
                let eq = self.extra.eq_config();
                let preamp = self.player.equalizer().preamp_db();
                para(ui, &format!("{} · {preamp:+.1} dB", tr("Equalizer")));
                if eq.effect != rustify_player::EqEffect::None {
                    para(ui, &format!("{} · {:.0}%", tr(eq.effect.label()), eq.effect_amount * 100.));
                }
            }
            if self.audio.playing {
                let (peaks, gain) = self.player.equalizer().output_levels();
                let db = |linear: f32| 20. * linear.max(0.0001).log10();
                para(ui, &format!("L {:.1} dBFS   ·   R {:.1} dBFS", db(peaks[0]), db(peaks[1])));
                para(ui, &format!("{} · {:.1} dB", tr("Limiter reduction"), -db(gain)));
                ui.ctx.request_repaint_after(std::time::Duration::from_millis(65));
            }
        }
        if css::apple() {
            return self.outputs_apple(ui);
        }
        let a = row(ui, ACTIVE);
        card(ui, "this-computer", a, ROUND, 0.);
        badge(ui, vec2(a.left() + 38., a.center().y), 46., Icon::Desktop, WHITE, 1.);
        text_snug(ui, sub(a, 76., 0., a.width() - 128., ACTIVE), tr("This computer"), 16.5, Weight::Bold, WHITE);
        if icon(ui, "refresh-outputs", sub(a, a.width() - 50., 22., 38., 38.), Icon::Refresh, tr("Refresh outputs"), false) {
            self.v.outputs = None;
            self.jobs.outputs()
        }
        let Some(devices) = &self.v.outputs else {
            spinner(ui, ui.available().center(), 1.);
            return;
        };
        if self.extra.output.as_ref().is_some_and(|id| !devices.iter().any(|(d, _)| d == id)) {
            para(ui, tr("Output unavailable. Choose a connected device."))
        }
        let mut change = None;
        ScrollArea::new().id("outputs").fade(6., 20.).show(ui, |ui| {
            let g = lines(ui, "outputs", devices.len() + 1, 54., 18.);
            let all = std::iter::once((None, tr("System default"))).chain(devices.iter().map(|(d, name)| (Some(d), name.as_str())));
            for (n, (id, name)) in all.enumerate() {
                let b = sub(g, 0., n as f32 * 54., g.width(), 54.);
                let on = self.extra.output.as_ref() == id;
                let (r, h) = hit(ui, id, b, name);
                let down = press(ui, &r);
                mark(ui, b, h, down, on as u8 as f32);
                text(ui, sub(b, 18., 0., b.width() - 60., 54.), name, 14., Weight::Semibold, if on { accent_color() } else { WHITE });
                if on {
                    ui.painter().icon(vec2(b.right() - 26., b.center().y), 20., Icon::Check, accent_color())
                }
                if r.hovered {
                    tooltip(ui.ctx, r.id, b, name)
                }
                if r.clicked() && !on {
                    change = Some(id.cloned());
                }
            }
        });
        if let Some(output) = change {
            self.pick_output(output)
        }
    }
    pub fn pick_output(&mut self, output: Option<String>) {
        self.extra.switch_eq_output(output);
        self.v.eq = Default::default();
        self.player.equalizer().configure(self.extra.eq_config());
        self.player.send(PlayerCommand::SetOutput(self.extra.output.clone()));
        self.save()
    }
    pub fn connect_pane(&mut self, ui: &mut Ui) {
        self.renaming_began(ui.ctx);
        let (on, snap) = (!self.extra.no_connect, self.v.connect.clone());
        let t = ui.ctx.animate_bool(ui.make_id("synced"), on, Tuning::new(0.42, 1.)).clamp(0., 1.);
        // One goes before the other comes.
        let (synced, alone) = (smoothstep(0.5, 1., t), smoothstep(0.5, 1., 1. - t));
        let mut a = ui.available();
        a.min.y = row(ui, 0.).top();
        // The panel of the Spotify version ends without a margin.
        let end = if css::spotify() { 12. } else { 0. };
        let switch = sub(a, 0., a.height() - SWITCH - end, a.width(), SWITCH);
        let help = sub(switch, 0., -40., a.width(), 32.);
        let list = Rect { max: vec2(a.right(), help.top() - 6.), ..a };
        let cluster = snap.cluster.as_ref().filter(|_| on);
        let me = || DeviceView {
            id: snap.local_id.clone(),
            name: connect::device_name().into(),
            kind: DeviceKind::Computer,
            is_self: true,
            can_play: true,
            ..Default::default()
        };
        let active = cluster.and_then(|c| c.active().or_else(|| c.device(&snap.local_id))).cloned().unwrap_or_else(me);
        // Those that were here fade out after the link to them is gone.
        if let Some(c) = cluster {
            self.v.connect_others = c.devices.iter().filter(|d| d.id != active.id).cloned().collect()
        }
        let there = ui.ctx.animate_bool(ui.make_id("others"), cluster.is_some(), Tuning::new(0.36, 1.)).clamp(0., 1.);
        if there <= 0.001 {
            self.v.connect_others.clear()
        }
        let opacity = ui.opacity;
        let mut target = None;
        ui.in_rect("connect-body", list, |ui| {
            ScrollArea::new().id("connect-scroll").height(list.height()).fade(6., 18.).show(ui, |ui| {
                ui.spacing = if css::apple() { 8. } else { 10. };
                let top = css::apple().then(|| row(ui, apple_devices::DEVICE));
                if top.is_none() {
                    self.active_device(ui, &active)
                }
                if synced > 0. {
                    ui.opacity = opacity * synced;
                    self.connect_status(ui, &snap);
                    ui.opacity = opacity * synced.min(there);
                    target = match top {
                        Some(top) => self.others_apple(ui, &snap, &active, top),
                        None => self.other_devices(ui, &snap),
                    }
                } else {
                    ui.opacity = opacity * alone;
                    ui.space(6.);
                    let l = ui.layout_text(tr("Rustify plays on its own"), &TextStyle::new(15.5).weight(Weight::Semibold).wrap(ui.available_width()));
                    let b = row(ui, l.size.y + 3.);
                    ui.painter().text(b.min, &l, text_color());
                    para(ui, tr("Other devices and the Spotify app can play something else at the same time. Turn the sync on to see them here and control them."));
                }
                ui.opacity = opacity;
                if let Some(top) = top {
                    self.active_apple(ui, top, &active)
                }
            });
        });
        if synced > 0. {
            ui.opacity = opacity * synced;
            self.connect_help(ui, help);
            ui.opacity = opacity
        }
        self.sync_switch(ui, switch, t);
        if let (Some(to), Some(c)) = (target, cluster) {
            let paused = if c.active_device_id == snap.local_id {
                self.local.paused || !self.local.is_playing()
            } else {
                !c.player.is_active_playing()
            };
            self.connect_transfer(ui.ctx, &c.active_device_id, &to, paused)
        }
    }
    /// What the music plays on. Another device takes its place with the words of the old one going up.
    fn active_device(&mut self, ui: &mut Ui, dev: &DeviceView) {
        if self.v.connect_active.as_ref().is_none_or(|d| d.id != dev.id) {
            self.v.connect_prev_active = self.v.connect_active.take();
            if self.v.connect_prev_active.is_some() {
                self.v.connect_switch_at = ui.ctx.time
            }
        }
        self.v.connect_active = Some(dev.clone());
        let t = stage::phase(ui.ctx.time, self.v.connect_switch_at, 0.36);
        if t < 1. {
            ui.ctx.request_repaint()
        } else {
            self.v.connect_prev_active = None
        }
        let a = row(ui, ACTIVE);
        card(ui, "active-device", a, ROUND, 1.);
        if let Some(old) = &self.v.connect_prev_active {
            self.active_words(ui, a, old, 1. - t, -4. * t)
        }
        let aside = self.renaming(ui, a, dev, 44.);
        aside.draw(ui, a, |ui, a| self.active_words(ui, a, dev, t, (1. - t) * 6.));
        if !dev.is_self {
            self.rename_device(ui, a, dev, 44., aside)
        }
        if self.audio.now_playing.is_some() && aside.shown > 0.001 {
            let opacity = ui.opacity;
            ui.opacity *= aside.shown;
            bars(ui, vec2(a.right() - 27., a.center().y), 17., self.audio.is_playing());
            ui.opacity = opacity
        }
    }
    fn active_words(&self, ui: &mut Ui, a: Rect, dev: &DeviceView, shown: f32, dy: f32) {
        if shown <= 0.002 {
            return;
        }
        let opacity = ui.opacity;
        ui.opacity *= shown;
        let a = a.translate(vec2(0., dy));
        badge(ui, vec2(a.left() + 38., a.center().y), 46., icon_of(dev.kind), WHITE, 1.);
        // The bars need their room, and the pencil too.
        let w = (a.width() - 76. - if dev.is_self { 48. } else { 82. }).max(60.);
        text(ui, sub(a, 76., 18., w, 24.), self.extra.device_name(dev), 16.5, Weight::Bold, if css::spotify() { accent_color() } else { text_color() });
        text(ui, sub(a, 76., 42., w, 20.), &dev.subtitle(), 13., Weight::Medium, accent_color().lerp(muted_color(), 0.3));
        ui.opacity = opacity
    }
    /// What Connect is doing until the devices are there.
    fn connect_status(&mut self, ui: &mut Ui, snap: &connect::ConnectState) {
        let busy = ui.ctx.animate_bool(ui.make_id("connecting"), !snap.connected && !self.extra.no_connect, Tuning::new(0.36, 1.)).clamp(0., 1.);
        if busy <= 0.001 {
            return;
        }
        let opacity = ui.opacity;
        ui.opacity *= busy;
        let a = row(ui, 42. * busy);
        let a = sub(a, 0., 0., a.width(), 42.);
        let waits = matches!(snap.status.as_str(), "" | "Off" | "Connecting…" | "Refreshing session");
        if waits {
            spinner(ui, vec2(a.left() + 35., a.center().y), 0.7);
            text(ui, sub(a, WORDS, 0., a.width() - WORDS, 42.), tr("Connecting…"), 13., Weight::Medium, muted_color())
        } else {
            // What went wrong may take two lines.
            let l = ui.layout_text(tr(&snap.status), &TextStyle::new(13.).weight(Weight::Medium).wrap(a.width() - 56.));
            ui.painter().text(vec2(a.left() + 4., a.center().y - l.size.y * 0.5), &l, muted_color());
            if icon(ui, "connect-retry", sub(a, a.width() - 44., 2., 38., 38.), Icon::Refresh, tr("Try again"), false) {
                self.connect.refresh()
            }
        }
        ui.opacity = opacity
    }
    /// The devices that do not play. Returns the one that was chosen to.
    fn other_devices(&mut self, ui: &mut Ui, snap: &connect::ConnectState) -> Option<String> {
        let others = self.v.connect_others.clone();
        if others.is_empty() {
            return None;
        }
        let a = row(ui, 26.);
        text(ui, sub(a, 4., 4., a.width() - 8., 22.), tr("Other devices"), 13., Weight::Semibold, muted_color());
        let g = lines(ui, "other-devices", others.len(), LINE, WORDS);
        let mut target = None;
        for (n, dev) in others.iter().enumerate() {
            let b = sub(g, 0., n as f32 * LINE, g.width(), LINE);
            let pending = self.v.connect_pending.as_ref().is_some_and(|(id, _)| *id == dev.id);
            let ready = ready(snap, dev);
            let id = ui.make_id(("connect-row", &dev.id));
            let sel = ui.ctx.animate_bool(id.with("sel"), pending, Tuning::new(0.34, 0.88)).clamp(0., 1.);
            let name = self.extra.device_name(dev).to_owned();
            let (r, h) = hit(ui, ("connect-device", &dev.id), b, &name);
            let down = press(ui, &r);
            // The arrow has the end of the line.
            let end = 42.;
            let aside = self.renaming(ui, b, dev, end);
            let h = if ready { h } else { h * 0.35 };
            mark(ui, b, h, down, sel);
            aside.draw(ui, b, |ui, b| {
                let c = if dev.is_offline { faint_color() } else { muted_color().lerp(text_color(), h) };
                badge(ui, vec2(b.left() + 35., b.center().y), 38., icon_of(dev.kind), c, sel);
                let w = b.width() - WORDS - end - if dev.is_self { 0. } else { 36. };
                let c = if dev.is_offline { muted_color() } else { text_color() };
                text(ui, sub(b, WORDS, 9., w, 22.), &name, 15., Weight::Semibold, c.lerp(accent_color(), sel));
                text(ui, sub(b, WORDS, 31., w, 19.), &dev.subtitle(), 12.5, Weight::Regular, muted_color().lerp(accent_color(), sel * 0.75));
            });
            if !dev.is_self {
                self.rename_device(ui, b, dev, end, aside)
            }
            self.line_end(ui, b, sel, if ready { h } else { 0. }, aside);
            if r.clicked() && !pending && aside.t < 0.01 && can_go(ui, snap, dev) {
                target = Some(dev.id.clone())
            }
        }
        target
    }
    /// The right end of a line: an arrow, or that the device is about to play.
    fn line_end(&self, ui: &mut Ui, b: Rect, wait: f32, hover: f32, aside: Aside) {
        if wait > 0.01 {
            spinner(ui, vec2(b.right() - 28., b.center().y), 0.9 * wait)
        }
        let opacity = ui.opacity;
        ui.opacity *= (1. - wait) * aside.shown;
        if hover > 0.05 {
            ui.painter().icon(vec2(b.right() - 26., b.center().y), 16., Icon::ChevronRight, muted_color().lerp(text_color(), hover).fade(hover))
        }
        ui.opacity = opacity
    }
    fn connect_help(&mut self, ui: &mut Ui, a: Rect) {
        let label = tr("Don't see your device?");
        let (r, h) = hit(ui, "connect-help", a, label);
        let c = muted_color().lerp(text_color(), h);
        text(ui, sub(a, 4., 0., a.width() - 34., a.height()), label, 13., Weight::Medium, c);
        ui.painter().icon(vec2(a.right() - 13., a.center().y), 16., Icon::Link, c);
        if r.clicked() {
            ui.ctx.host_commands.push(HostCommand::OpenUrl("https://support.spotify.com/us/article/spotify-connect/".into()))
        }
    }
    /// The switch stays in its place, whatever is above it. `t` is how far it is on.
    fn sync_switch(&mut self, ui: &mut Ui, a: Rect, t: f32) {
        if css::apple() {
            apple_devices::plate(ui, a, 0.)
        } else {
            card(ui, "sync", a, ROUND, 0.)
        }
        let (label, w) = (tr("Sync with Connect"), a.width() - 36.);
        let whole = ui.ctx.measure(label, 15. * 0.84, Weight::Semibold).x <= w - 56.;
        if whole {
            text_snug(ui, sub(a, 18., 13., w - 56., 32.), label, 15., Weight::Semibold, text_color())
        } else {
            let l = clamp(ui, label, 12.5, Weight::Semibold, w - 56., 2);
            ui.painter().text(vec2(a.left() + 18., (a.top() + 29. - l.size.y * 0.5).round()), &l, text_color())
        }
        let opacity = ui.opacity;
        for (detail, k) in [(tr("One player on all devices"), 2. * t - 1.), (tr("Every device plays its own music"), 1. - 2. * t)] {
            if k > 0.001 {
                ui.opacity = opacity * k;
                text_snug(ui, sub(a, 18., 46., w, 19.), detail, 12.5, Weight::Regular, muted_color())
            }
        }
        ui.opacity = opacity;
        let mut on = !self.extra.no_connect;
        let (size, y) = if css::spotify() && !css::see_through() { (36., 16.5) } else { (52., 15.5) };
        let r = ui.in_rect("sync-switch", sub(a, a.width() - 16. - size, y, size, 32.), |ui| ui.add(Toggle::new(&mut on).scale(0.86).tint(accent_color())));
        ui.ctx.access_label(r.id, label);
        if r.changed() {
            self.sync_devices(on)
        }
    }
}
