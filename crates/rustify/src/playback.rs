use super::*;
use menus::Menu;
use rust_glass::widgets::popup::{popup_cover, popup_progress, PopupFrom};
use rustify_player::{UpcomingItem, UpcomingSource};
use std::hash::{Hash, Hasher};
/// Where the cover is in a line of the queue.
pub fn queue_cover(b: Rect) -> Rect {
    sub(b, 4., 5., 38., 38.)
}
struct QueueEntry {
    snapshot: usize,
    key: String,
    item: UpcomingItem,
}
impl Hash for QueueEntry {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}
use worker::{FPS, VH, VW};
const CANVAS_RETRY_DELAYS: [f64; 3] = [1.5, 4., 10.];
pub fn localized_format(label: &str) -> String {
    let (base, rate) = match label.split_once(" · ") {
        Some((base, rate)) => (base, Some(rate)),
        None => (label, None),
    };
    let base = tr(base);
    match rate {
        Some(rate) => format!("{base} · {rate}"),
        None => base.to_owned(),
    }
}
pub fn stream_badge(format_label: &str) -> Option<&'static str> {
    if format_label.starts_with("FLAC ") {
        Some(tr("Lossless"))
    } else if format_label.starts_with("Ogg Vorbis 320") {
        Some(tr("320 kbps"))
    } else if format_label.starts_with("Ogg Vorbis 160") {
        Some(tr("160 kbps"))
    } else if format_label.starts_with("Ogg Vorbis 96") {
        Some(tr("96 kbps"))
    } else {
        None
    }
}
/// Short quality line for the player bar. The boolean marks lossless playback,
/// which Spotify shows in green instead of naming the codec. Lossy streams
/// carry no line, as in Spotify.
pub fn quality_line(format_label: &str) -> Option<(String, bool)> {
    if format_label.starts_with("FLAC ") {
        Some((tr("Lossless").to_string(), true))
    } else if format_label.starts_with("Local file") {
        Some((tr("Local file").to_string(), false))
    } else {
        None
    }
}
/// What is playing, named under the streaming quality setting.
pub fn stream_name(format_label: &str) -> Option<&'static str> {
    if format_label.starts_with("FLAC 24-bit") {
        Some(tr("FLAC 24-bit"))
    } else if format_label.starts_with("FLAC 16-bit") {
        Some(tr("FLAC 16-bit"))
    } else if format_label.starts_with("FLAC ") {
        Some(tr("Lossless"))
    } else if format_label.starts_with("Ogg Vorbis") {
        Some("Ogg Vorbis")
    } else if format_label.starts_with("Local file") {
        Some(tr("Local file"))
    } else {
        None
    }
}
fn canvas_retry_delay(failures: u32) -> f64 {
    CANVAS_RETRY_DELAYS[(failures.saturating_sub(1) as usize).min(CANVAS_RETRY_DELAYS.len() - 1)]
}
#[derive(Default)]
pub struct Movie {
    pub uri: String,
    pub available: Option<bool>,
    pub info: Option<canvas::CanvasInfo>,
    pub meta_task: Option<tokio::task::JoinHandle<()>>,
    pub task: Option<tokio::task::JoinHandle<()>>,
    pub frames: Vec<Arc<Vec<u8>>>,
    pub start: f64,
    pub last_visible: f64,
    pub token: u64,
    pub meta_retry_at: f64,
    pub meta_failures: u32,
    pub video_retry_at: f64,
    pub video_failures: u32,
    tex: Option<ImageId>,
    last: usize,
}
impl Movie {
    pub fn busy(&self) -> bool {
        self.meta_task.is_some() || self.task.is_some()
    }
    pub fn clear(&mut self, ctx: &mut Context) {
        if let Some(t) = self.meta_task.take() {
            t.abort()
        }
        self.release_video(ctx);
        let token = self.token;
        *self = Self::default();
        self.token = token;
    }
    pub fn release_video(&mut self, ctx: &mut Context) {
        if let Some(t) = self.task.take() {
            t.abort()
        }
        if let Some(id) = self.tex.take() {
            ctx.remove_image(id)
        }
        self.frames.clear();
        self.last = 0;
        self.video_retry_at = 0.;
        self.video_failures = 0;
    }
    pub fn next_token(&mut self) -> u64 {
        self.token = self.token.wrapping_add(1).max(1);
        self.token
    }
    pub fn meta_due(&self, now: f64) -> bool {
        now >= self.meta_retry_at
    }
    pub fn video_due(&self, now: f64) -> bool {
        now >= self.video_retry_at
    }
    pub fn meta_loaded(&mut self, info: canvas::CanvasInfo) {
        self.info = Some(info);
        self.available = Some(true);
        self.meta_failures = 0;
        self.meta_retry_at = 0.;
    }
    pub fn meta_missing(&mut self) {
        self.info = None;
        self.available = Some(false);
        self.meta_failures = 0;
        self.meta_retry_at = 0.;
    }
    pub fn meta_failed(&mut self, now: f64) {
        self.info = None;
        self.available = None;
        self.meta_failures = self.meta_failures.saturating_add(1);
        self.meta_retry_at = now + canvas_retry_delay(self.meta_failures);
    }
    pub fn video_loaded(&mut self, now: f64, frames: Vec<Arc<Vec<u8>>>) {
        self.frames = frames;
        self.available = Some(true);
        self.video_failures = 0;
        self.video_retry_at = 0.;
        self.start = now;
        self.last = 0;
    }
    pub fn video_failed(&mut self, now: f64) {
        self.frames.clear();
        self.last = 0;
        self.video_failures = self.video_failures.saturating_add(1);
        if self.video_failures >= 3 {
            self.available = Some(false);
            self.video_retry_at = f64::INFINITY;
        } else {
            self.video_retry_at = now + canvas_retry_delay(self.video_failures);
        }
    }
    pub fn draw(&mut self, ui: &mut Ui, a: Rect, corner: f32, playing: bool) {
        self.draw_with(ui, a, corner, playing, 0.5, rust_glass::paint::Feather::default())
    }
    /// Vertical alignment of the portrait crop: 0 keeps the top, 0.5 centers the frame.
    pub fn draw_with(&mut self, ui: &mut Ui, a: Rect, corner: f32, playing: bool, align_y: f32, feather: rust_glass::paint::Feather) {
        if self.frames.is_empty() {
            return;
        }
        if playing {
            let dt = (ui.ctx.time - self.start) * FPS;
            ui.ctx.request_repaint_after(Duration::from_secs_f64(
                ((1. - dt.fract()) / FPS).max(0.005),
            ))
        } else {
            self.start = ui.ctx.time - self.last as f64 / FPS
        }
        let idx = if playing {
            ((ui.ctx.time - self.start) * FPS) as usize % self.frames.len()
        } else {
            self.last
        };
        if idx != self.last || self.tex.is_none() {
            self.tex = ui
                .ctx
                .upload_nv12(self.tex, VW, VH, self.frames[idx].clone());
            self.last = idx
        }
        if let Some(id) = self.tex {
            let uv = canvas_uv(a, align_y);
            let mut p = ui.painter();
            let mask = p.add_mask(a, corner, false, feather);
            p.with_mask(mask, |p| p.video_nv12_uv(a, id, uv, VW, VH))
        }
    }
}
fn canvas_uv(a: Rect, align_y: f32) -> Rect {
    let (want, have) = (a.width() / a.height().max(1.), VW as f32 / VH as f32);
    if want > have {
        let h = have / want;
        rect(0., (1. - h) * align_y, 1., h)
    } else {
        let w = want / have;
        rect((1. - w) * 0.5, 0., w, 1.)
    }
}
fn displayed_progress(position_ms: u64, duration_ms: u64, seek: Option<f32>) -> f32 {
    if let Some(seek) = seek {
        return seek.clamp(0., 1.);
    }
    // Match the normal 8 Hz playback tick so a 60 fps lyric sweep does not
    // redraw the distant progress bar and its glass every frame.
    let ms = position_ms / 125 * 125;
    (ms as f32 / duration_ms.max(1) as f32).clamp(0., 1.)
}
pub fn active_line(l: &lyrics::Lyrics, ms: u64) -> Option<usize> {
    if l.sync_type == "UNSYNCED" {
        return None;
    }
    l.lines.partition_point(|x| x.start_ms <= ms).checked_sub(1)
}
/// Small tempo and key beside the current track, as on Spotify's player bar.
const BPM_SIZE: f32 = 11.;
const TEMPO_GAP: f32 = 16.;
const CHIP_HEIGHT: f32 = 17.;
/// Between the tempo and the key under it.
const CHIP_GAP: f32 = 3.;
const MIN_TRACK_TEXT: f32 = 44.;
fn bpm_text(bpm: f32) -> Option<String> {
    (bpm.is_finite() && bpm > 0.).then(|| format!("{:.0} BPM", bpm))
}
fn tempo_fits(width: f32, tempo_w: f32) -> bool {
    width >= MIN_TRACK_TEXT + TEMPO_GAP + tempo_w
}
#[derive(Default)]
struct TempoBlock {
    bpm: Option<String>,
    bpm_w: f32,
    key: Option<rustify_core::mix::Tempo>,
    chip_w: f32,
    /// Whether the song is played at another tempo.
    paced: bool,
    /// How far the song is moved from its own key, left of the key.
    shift: Option<String>,
    shift_w: f32,
    /// The same at every tempo and in every key, or all that follows would move with each step.
    width: f32,
}
/// What of it was pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum TempoPart {
    Bpm,
    Key,
}
impl TempoBlock {
    /// `t` with the key it is moved to, but its own tempo.
    fn new(ui: &mut Ui, t: &rustify_core::mix::Tempo, shift: i8, pace: f32) -> Option<Self> {
        let bpm = bpm_text(t.bpm * pace);
        let bpm_w = bpm.as_ref().map_or(0., |s| ui.ctx.measure(s, BPM_SIZE, Weight::Regular).x);
        let chip_w = (!t.key.is_empty()).then(|| mixer::key_chip_width(ui, &t.key));
        let shift = (shift != 0).then(|| transpose::signed(shift));
        let shift_w = shift.as_ref().map_or(0., |s| ui.ctx.measure(s, BPM_SIZE, Weight::Semibold).x + 5.);
        let width = if bpm.is_some() {
            // The longest shift goes a little into the gap before it.
            let widest = format!("000 {}", tr("BPM"));
            ui.ctx.measure(&widest, BPM_SIZE, Weight::Regular).x.max(bpm_w).max(chip_w.unwrap_or(0.))
        } else {
            chip_w.unwrap_or(0.) + shift_w
        };
        (width > 0.).then(|| Self {
            bpm,
            bpm_w,
            key: chip_w.map(|_| t.clone()),
            chip_w: chip_w.unwrap_or(0.),
            paced: pace != 1.,
            shift,
            shift_w,
            width,
        })
    }
    /// BPM above the key chip. Both end at `right`.
    fn rects(&self, outer: Rect, right: f32) -> (Option<Rect>, Option<Rect>) {
        let mid = outer.center().y;
        let place = |w: f32, y: f32, h: f32| rect(right - w, y, w, h);
        match (self.bpm.is_some(), self.key.is_some()) {
            (true, true) => {
                let top = mid - (14. + CHIP_GAP + CHIP_HEIGHT) * 0.5;
                (Some(place(self.bpm_w, top, 14.)), Some(place(self.chip_w, top + 14. + CHIP_GAP, CHIP_HEIGHT)))
            }
            (true, false) => (Some(place(self.bpm_w, mid - 10., 20.)), None),
            (false, true) => (None, Some(place(self.chip_w, mid - CHIP_HEIGHT * 0.5, CHIP_HEIGHT))),
            (false, false) => (None, None),
        }
    }
    /// With `live` the tempo and the key can be pressed. Returns which one was.
    fn draw(&self, ui: &mut Ui, key: impl Hash, right: f32, outer: Rect, live: bool, remote: bool) -> Option<TempoPart> {
        let (bpm_a, key_a) = self.rects(outer, right);
        let first = bpm_a.or(key_a)?;
        let block = bpm_a.zip(key_a).map_or(first, |(a, b)| Rect {
            min: vec2(a.left().min(b.left()), a.top().min(b.top())),
            max: vec2(a.right().max(b.right()), a.bottom().max(b.bottom())),
        });
        let mut parts = Vec::with_capacity(2);
        if let Some(bpm) = &self.bpm {
            parts.push(bpm.clone());
        }
        if let Some(t) = &self.key {
            parts.push(format!("{} {}", tr("Key"), t.key));
        }
        let mut pressed = None;
        // How far the pointer is over each, and how much of it its menu took along.
        let mut looks = [(0., 0.); 2];
        let base = ui.make_id(key);
        if live {
            // Half of the gap belongs to each of them.
            let grown = |a: Rect, up: f32, down: f32| Rect { min: a.min - vec2(4., up), max: a.max + vec2(4., down) };
            let gap = CHIP_GAP * 0.5;
            for (n, (part, a, menu, hint)) in [
                (TempoPart::Bpm, bpm_a.map(|a| grown(a, 5., gap)), Desk::tempo_menu_id(), if remote { tr("Not available while connected to this device") } else { tr("Change the tempo") }),
                (TempoPart::Key, key_a.map(|a| grown(sub(a, -self.shift_w, 0., a.width() + self.shift_w, a.height()), gap, 5.)), Desk::key_menu_id(), if remote { tr("Not available while connected to this device") } else { tr("Change the key") }),
            ]
            .into_iter()
            .enumerate()
            {
                let Some(a) = a else { continue };
                let (r, h) = hit(ui, base.with(n), a, &parts[n.min(parts.len() - 1)]);
                if r.hovered && !Desk::song_menu_open(ui.ctx) {
                    tooltip(ui.ctx, r.id, block, hint)
                }
                looks[n] = (h, popup_cover(ui.ctx, menu) * (1. - popup_progress(ui.ctx, menu)));
                if r.clicked() {
                    pressed = Some(part)
                }
            }
        } else if let Some(n) = ui.access(base, rust_glass::accessibility::Role::Label, block) {
            n.label(parts.join(", "));
        }
        if let (Some(a), Some(bpm)) = (bpm_a, &self.bpm) {
            let ((hover, lifted), opacity) = (looks[0], ui.opacity);
            ui.opacity *= 1. - lifted;
            let color = if self.paced { accent_color() } else { MUTED };
            text(ui, a, bpm, BPM_SIZE, Weight::Regular, color.lerp(WHITE, hover));
            ui.opacity = opacity
        }
        if let (Some(a), Some(t)) = (key_a, &self.key) {
            if let Some(shift) = &self.shift {
                text(ui, sub(a, -self.shift_w, 0., self.shift_w, a.height()), shift, BPM_SIZE, Weight::Semibold, accent_color())
            }
            let ((hover, lifted), opacity) = (looks[1], ui.opacity);
            ui.opacity *= 1. - lifted;
            mixer::key_chip(ui, a.translate(vec2(0., -hover)), t);
            ui.opacity = opacity
        }
        pressed
    }
}
/// The pill of the Mix button next to repeat in the transport, `k` times its usual size. Only its
/// sign is left without the name.
fn transport_mix_size(ui: &mut Ui, k: f32, named: bool) -> Vec2 {
    let width = if named { ui.ctx.measure(tr("Mix"), 14. * k, Weight::Semibold).x + 40. * k } else { 34. * k };
    vec2(width, 34. * k)
}
/// A narrower player puts the seek line on a row of its own.
pub const SMALL_BAR: f32 = 640.;
/// The buttons at the right end of the player.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tool {
    More,
    Volume,
    Details,
    Devices,
    Queue,
    Lyrics,
    Dj,
}
impl Tool {
    const FROM_THE_RIGHT: [Self; 7] = [Self::More, Self::Volume, Self::Details, Self::Devices, Self::Queue, Self::Lyrics, Self::Dj];
    fn width(self) -> f32 {
        match self {
            Self::Volume => 104.,
            Self::Dj => 42.,
            _ => 36.,
        }
    }
    /// The slider gets shorter before it goes.
    fn least(self) -> f32 {
        if self == Self::Volume { 90. } else { self.width() }
    }
    /// What fits into `room`, and how wide the volume is then. The rest is in the menu behind More.
    fn fitting(room: f32, dj: bool) -> (Vec<Self>, f32) {
        let (mut left, mut volume) = (room, 0.);
        let mut out = Vec::new();
        for tool in [Self::More, Self::Queue, Self::Lyrics, Self::Dj, Self::Volume, Self::Devices, Self::Details] {
            if tool.least() <= left && (dj || tool != Self::Dj) {
                let width = tool.width().min(left);
                left -= width;
                if tool == Self::Volume {
                    volume = width
                }
                out.push(tool)
            }
        }
        (out, volume + left.min(50.))
    }
}
impl Desk {
    pub fn progress(&mut self, ui: &mut Ui, a: Rect) {
        let duration = self.audio.duration_ms.max(1);
        let mut pos = displayed_progress(self.audio.position_ms, duration, self.v.seek);
        let pad = if duration >= 3600000 { 62. } else { 46. };
        let b = sub(a, pad, 0., a.width() - 2. * pad, 32.);
        let r = ui.in_rect("seek", b, |ui| {
            ui.add(
                Slider::new(&mut pos, 0.0..=1.0)
                    .tracking()
                    .scale(0.52)
                    .width(b.width())
                    .tint(WHITE)
                    .track_color(Color::white(0.18)),
            )
        });
        ui.ctx.access_label(r.id, tr("Seek"));
        winter::rail(ui, &r, pos, false, 0.52);
        if r.held {
            self.v.seek = Some(pos)
        }
        if r.released || r.changed && !r.held {
            self.v.seek = None;
            if duration > 0 {
                self.seek_active((duration as f32 * pos) as u64)
            }
        }
        center(
            ui,
            sub(a, 0., 0., pad, 32.),
            &format_ms((duration as f32 * pos) as u64),
            12.,
            Weight::Medium,
            MUTED,
        );
        center(
            ui,
            sub(a, a.width() - pad, 0., pad, 32.),
            &format_ms(duration),
            12.,
            Weight::Medium,
            MUTED,
        )
    }
    fn remote_volume_locked(&self) -> bool {
        self.remote_target().is_some_and(|id| {
            self.v
                .connect
                .cluster
                .as_ref()
                .and_then(|c| c.active())
                .is_some_and(|d| d.id == id && d.disable_volume)
        })
    }
    pub fn mute(&mut self) {
        if self.remote_volume_locked() {
            return;
        }
        let volume = self.extra.toggle_mute(self.audio.volume);
        self.set_volume_active(volume);
    }
    pub fn ab_available(&self) -> bool {
        self.audio.ab_repeat_available && !self.audio.audio_loading
            && (self.audio.playing || self.audio.paused)
            && (self.remote_target().is_none() || self.v.connect_pending.is_none())
    }

    pub fn ab_action(&mut self, action: rustify_player::AbRepeatAction) {
        if let Some(id) = self.remote_target().map(str::to_owned) {
            if self.v.connect_pending.is_some() {
                self.v.remote_ab.clear();
                return;
            }
            if let Some(cluster) = self.v.connect.cluster.as_ref() {
                let key = connect::AbKey::current(&self.v.connect, &id);
                if let Some((key, ms)) = self.v.remote_ab.action(key, action, &cluster.player, connect::ab_clock_ms()) {
                    let receipt = self.connect.seek_ab(key, ms);
                    self.v.remote_ab.requested(receipt, Instant::now(), ms);
                }
            } else {
                self.v.remote_ab.clear();
            }
        } else if self.ab_available() {
            self.player.send(PlayerCommand::SetAbRepeat {
                generation: self.audio.playback_generation,
                action,
            });
        }
    }

    pub(crate) fn change_volume(&mut self, remote: Option<String>, v: f32, now: f64) {
        if self.remote_volume_locked() {
            return;
        }
        if let Some(target) = remote {
            if let Some(rv) = self.v.connect_volume.as_mut().filter(|rv| rv.target == target) {
                rv.value = v;
                rv.changed_at = now;
            } else {
                self.v.connect_volume = Some(RemoteVolume {
                    target, value: v, changed_at: now, sent: None,
                });
            }
        } else {
            self.player.set_volume(v)
        }
    }
    pub fn volume(&mut self, ui: &mut Ui, a: Rect) {
        let remote = self.remote_target().map(str::to_owned);
        let locked = self.remote_volume_locked();
        let mut v = remote
            .as_deref()
            .and_then(|id| {
                self.v
                    .connect_volume
                    .as_ref()
                    .filter(|rv| rv.target == id)
                    .map(|rv| rv.value)
            })
            .unwrap_or(self.audio.volume);
        let (speaker, label) = if v == 0.0 {
            (Icon::VolumeX, tr("Unmute  ·  M"))
        } else if v < 0.5 {
            (Icon::VolumeLow, tr("Mute  ·  M"))
        } else {
            (Icon::Volume, tr("Mute  ·  M"))
        };
        let mute = ui.add_enabled(!locked, |ui| {
            icon(ui, "mute", sub(a, 0., 0., 34., 34.), speaker, label, false)
        });
        if mute {
            self.mute()
        }
        if a.width() <= 60. {
            return;
        }
        let b = sub(a, 36., 1., a.width() - 36., 32.);
        let changed = ui
            .in_rect("volume", b, |ui| {
                let r = ui.add_enabled(!locked, |ui| {
                    ui.add(
                        Slider::new(&mut v, 0.0..=1.0)
                            .scale(0.59)
                            .width(b.width())
                            .tint(WHITE)
                            .track_color(Color::white(0.18)),
                    )
                });
                ui.ctx.access_label(r.id, tr("Volume"));
                let mut changed = r.changed();
                if !locked {
                    let wheel = ui.scroll_wheel(ui.make_id("volume-wheel"), b, false, true);
                    if wheel.y != 0.0 {
                        let next = (v + wheel.y / 56.0 * 0.05).clamp(0.0, 1.0);
                        if next != v {
                            v = next;
                            changed = true;
                        }
                    }
                }
                winter::rail(ui, &r, v, true, 0.59);
                changed
            });
        if changed {
            self.change_volume(remote, v, ui.ctx.time);
        }
    }
    /// Opens the big player, or closes it.
    pub fn expand_player(&mut self) {
        self.v.expanded ^= true;
        if !self.v.expanded {
            self.v.fullscreen = false
        } else if self.v.pane == Pane::Lyrics {
            // The lyrics that were open in the inspector move into the big player.
            self.show_mode(1)
        }
    }
    /// How far the change to the current track has come, from 0 to 1.
    fn track_change(&self, ui: &mut Ui) -> f32 {
        if self.extra.reduce || self.v.bar_old.is_none() {
            return 1.;
        }
        let x = stage::phase(ui.ctx.time, self.v.bar_since, 0.34);
        if x < 1. {
            ui.ctx.request_repaint()
        }
        x
    }
    /// Cover of the current track. The next one turns up from behind the old one.
    pub fn now_cover(&mut self, ui: &mut Ui, a: Rect) {
        let Some(t) = self.audio.now_playing.clone() else {
            return self.cover(ui, a, &ImageSet::default(), false, Icon::Heart);
        };
        let x = self.track_change(ui);
        let old = self.v.bar_old.clone().filter(|_| x < 0.5);
        if x >= 1. {
            if t.narration.is_some() { dj::artwork(ui, a, &self.audio) } else { self.cover(ui, a, &t.art, false, Icon::Music) }
            if self.audio.is_suggested(&t.uri) {
                suggested_badge(ui, a)
            }
            return;
        }
        let angle = std::f32::consts::PI * if old.is_some() { x } else { 1. - x };
        let side = if old.is_some() { -self.v.bar_sign } else { self.v.bar_sign };
        let mid = a.center() + vec2(side * a.width() * 0.10 * angle.sin(), 0.);
        let b = Rect::from_center_size(mid, vec2(a.width() * angle.cos().max(0.03), a.height() * (1. - 0.05 * angle.sin())));
        self.cover_squashed(ui, b, &old.unwrap_or(t).art, false, Icon::Music, 1., angle.sin() * 0.4)
    }
    /// Title over artists for the current track. Without one it offers Liked Songs.
    pub fn track_line(&mut self, ui: &mut Ui, a: Rect, size: f32) {
        self.track_line_with(ui, a, size, None, false)
    }
    /// [`Self::track_line`] with Spotify's tempo and key beside the title.
    pub fn track_line_tempo(&mut self, ui: &mut Ui, a: Rect, size: f32, tempo: Option<&rustify_core::mix::Tempo>) {
        self.track_line_with(ui, a, size, tempo, true)
    }
    fn track_line_with(&mut self, ui: &mut Ui, mut a: Rect, size: f32, tempo: Option<&rustify_core::mix::Tempo>, with_tempo: bool) {
        if a.width() < 24. {
            return;
        }
        let rows = |a: Rect, three: bool| {
            let (top, low) = if three {
                (size * 1.28, size * 0.87 * 1.18)
            } else {
                (size * 1.5, size * 1.35)
            };
            let fmt = three.then(|| sub(a, 0., top + low, a.width(), (a.height() - top - low).max(0.)));
            (sub(a, 0., 0., a.width(), top), sub(a, 0., top, a.width(), low), fmt)
        };
        let Some(t) = self.audio.now_playing.clone() else {
            let (top, low, _) = rows(a, false);
            text(ui, top, tr("Nothing playing"), size, Weight::Semibold, WHITE);
            text(ui, low, tr("Press play for Liked Songs"), size * 0.87, Weight::Regular, MUTED);
            return;
        };
        let x = self.track_change(ui);
        let old_format = (x < 1.).then(|| quality_line(&self.v.bar_old_format)).flatten();
        let format_line = (self.audio.stream_format.is_some()
            && t.narration.is_none()
            && self.audio.now_playing.as_ref().is_some_and(|n| n.uri == t.uri))
        .then(|| quality_line(&self.audio.format_label))
        .flatten();
        let three = (format_line.is_some() || old_format.is_some()) && a.height() >= size * 3.05;
        let format_width = if three {
            [format_line.as_ref(), old_format.as_ref()]
                .into_iter()
                .flatten()
                .map(|(line, _)| ui.ctx.measure(line, size * 0.74, Weight::Regular).x)
                .fold(0., f32::max)
        } else {
            0.
        };
        fn name(t: &Track) -> &str {
            if t.title.is_empty() {
                tr("Untitled")
            } else {
                item_title(&t.uri, &t.title)
            }
        }
        let by_size = size * 0.87;
        const GAP: f32 = 8.;
        const HEART: f32 = 34.;
        let outer = a;
        let (shift, pace) = (self.transposed(&t.uri), self.paced(&t.uri));
        let block = if with_tempo { tempo.and_then(|t| TempoBlock::new(ui, &self.key_color(transpose::moved(t, shift)), shift, pace)) } else { None };
        let show_tempo = block.as_ref().filter(|b| tempo_fits(a.width(), b.width));
        let natural = |ui: &mut Ui, t: &Track| {
            let title = ui.ctx.measure(name(t), size, Weight::Semibold).x;
            let artists = if t.artists.is_empty() {
                ui.ctx.measure(i18n::label(&t.artist_names), by_size, Weight::Regular).x
            } else {
                let sep = ui.ctx.measure(", ", by_size, Weight::Regular).x;
                t.artists.iter().map(|ar| ui.ctx.measure(&ar.name, by_size, Weight::Regular).x).sum::<f32>()
                    + sep * (t.artists.len() - 1) as f32
            };
            title.max(artists + if t.explicit { 24. } else { 0. }).max(format_width).ceil()
        };
        let can_like = !local_files::is_local_uri(&t.uri) && t.narration.is_none();
        let show_heart;
        if let Some(b) = show_tempo {
            // Tempo sits right after the text, with the heart after it as on Spotify's bar.
            let reserve = TEMPO_GAP + b.width;
            show_heart = can_like && a.width() >= 72. + GAP + reserve + GAP + HEART;
            let room = (a.width() - reserve - if show_heart { GAP + HEART } else { 0. }).max(0.);
            a.max.x = a.left() + natural(ui, &t).min(room);
        } else {
            show_heart = a.width() >= 72. + GAP + HEART && can_like;
            if show_heart {
                // artist_links lays out each name and separator independently.
                let column = natural(ui, &t);
                a.max.x = (a.left() + column).min(a.right() - GAP - HEART);
            }
        }
        let tempo_at = show_tempo.map(|b| (b, a.right() + TEMPO_GAP + b.width));
        let heart = tempo_at.map_or_else(
            || rect(a.right() + GAP, a.center().y - HEART * 0.5, HEART, HEART),
            |(_, right)| rect(right + GAP, a.center().y - HEART * 0.5, HEART, HEART),
        );
        let (top, low, format_rect) = rows(a, three);
        if x < 1. {
            let (clip, base, old) = (ui.clip, ui.opacity, self.v.bar_old.clone());
            ui.clip = clip.intersect(a);
            for (song, dx, alpha) in [(old.as_ref(), -26. * x, 1. - x), (Some(&t), 26. * (1. - x), x)] {
                let Some(s) = song else { continue };
                let by = vec2(dx * self.v.bar_sign, 0.);
                ui.opacity = base * alpha;
                text(ui, top.translate(by), name(s), size, Weight::Semibold, WHITE);
                let low = if s.explicit {
                    explicit_badge(ui, sub(low.translate(by), 0., 0., 17., low.height()));
                    sub(low, 24., 0., (low.width() - 24.).max(0.), low.height())
                } else {
                    low
                };
                text(ui, low.translate(by), i18n::label(&s.artist_names), size * 0.87, Weight::Regular, MUTED);
            }
            if let Some(fr) = format_rect {
                let format_color = |lossless: bool| if lossless { crate::ui_kit::SPOTIFY_GREEN } else { MUTED };
                if let Some((line, lossless)) = old_format.as_ref() {
                    ui.opacity = base * (1. - x);
                    text(ui, fr.translate(vec2(-26. * x * self.v.bar_sign, 0.)), line, size * 0.74, Weight::Regular, format_color(*lossless));
                }
                if let Some((line, lossless)) = format_line.as_ref() {
                    ui.opacity = base * x;
                    text(ui, fr.translate(vec2(26. * (1. - x) * self.v.bar_sign, 0.)), line, size * 0.74, Weight::Regular, format_color(*lossless));
                }
            }
            if with_tempo {
                // The tempo follows its song across while the next one comes in.
                ui.clip = clip.intersect(outer);
                if let Some((b, at)) = tempo_at {
                    ui.opacity = base * x;
                    b.draw(ui, "tempo", at + 26. * (1. - x) * self.v.bar_sign, outer, false, false);
                }
                let old_tempo = old.as_ref().and_then(|s| self.tempo(&s.uri).cloned());
                let old_at = old.as_ref().zip(old_tempo).and_then(|(s, t)| {
                    let b = TempoBlock::new(ui, &t, 0, 1.)?;
                    let room = (outer.width() - TEMPO_GAP - b.width).max(0.);
                    let at = outer.left() + natural(ui, s).min(room) + TEMPO_GAP + b.width - 26. * x * self.v.bar_sign;
                    Some((b, at))
                });
                if let Some((b, at)) = old_at {
                    ui.opacity = base * (1. - x);
                    b.draw(ui, ("tempo", "old"), at, outer, false, false);
                }
            }
            (ui.clip, ui.opacity) = (clip, base);
            if show_heart {
                self.heart(ui, "like", heart, &t, 1.);
            }
            return;
        }
        self.v.right_targets.push((a, Menu::track(t.clone(), None)));
        let (r, h) = hit(ui, "title", top, name(&t));
        text(ui, top, name(&t), size, Weight::Semibold, WHITE.lerp(accent_color(), h));
        if r.clicked() {
            self.expand_player()
        }
        let low = if t.explicit {
            explicit_badge(ui, sub(low, 0., 0., 17., low.height()));
            sub(low, 24., 0., (low.width() - 24.).max(0.), low.height())
        } else {
            low
        };
        let clip = ui.clip;
        ui.clip = clip.intersect(a);
        let menu = self.artist_line(ui, ui.make_id("by"), low, &t, by_size);
        if let (Some((line, lossless)), Some(fr)) = (format_line.as_ref(), format_rect) {
            text(
                ui,
                fr,
                line,
                size * 0.74,
                Weight::Regular,
                if *lossless { crate::ui_kit::SPOTIFY_GREEN } else { MUTED },
            );
        }
        ui.clip = clip.intersect(outer);
        if let Some((b, at)) = tempo_at {
            let live = self.adjustable().is_some();
            let remote = self.remote_target().is_some();
            let pressed = b.draw(ui, "tempo", at, outer, live, remote);
            let (bpm, chip) = b.rects(outer, at);
            for (part, rect, id, menu) in [(TempoPart::Bpm, bpm, Self::tempo_menu_id(), &mut self.v.tempo_menu), (TempoPart::Key, chip, Self::key_menu_id(), &mut self.v.key_menu)] {
                let Some(rect) = rect.filter(|_| live) else { continue };
                if pressed == Some(part) {
                    if remote {
                        ui.ctx.toast(Some(Icon::Info), tr("Not available while connected to this device"));
                    } else {
                        menu.on_bar();
                        ui.ctx.toggle_popup(id)
                    }
                }
                menu.follow(rect, Corner::Radius(4.))
            }
        }
        ui.clip = clip;
        if show_heart {
            self.heart(ui, "like", heart, &t, 1.);
        }
        if r.secondary_clicked && !menu {
            self.popup(ui.ctx, Menu::track(t, None))
        }
    }
    /// Shuffle, previous, play, next, repeat around `mid`, and Mix, with its name if `named`. `k`
    /// scales the buttons.
    pub fn transport(&mut self, ui: &mut Ui, mid: Vec2, k: f32, named: bool) {
        let a = self.audio.clone();
        if play_in(ui, "play", Rect::from_center_size(mid, Vec2::splat(44. * k)), a.is_playing(), a.audio_loading || self.v.pending_play.is_some(), true) {
            self.toggle()
        }
        // The DJ decides the order of its set, and its speech can be skipped.
        let dj = a.context_uri == rustify_core::dj::URI;
        let speaks = a.now_playing.as_ref().is_some_and(|t| t.narration.is_some());
        let (repeat, repeats) = match a.repeat {
            _ if dj => (Icon::Music, tr("Skip speech")),
            RepeatMode::Off => (Icon::Repeat, tr("Repeat is off")),
            RepeatMode::Context => (Icon::Repeat, tr("Repeating all")),
            RepeatMode::Track => (Icon::RepeatOne, tr("Repeating this song")),
        };
        let flat = css::spotify();
        let (shuffle, shuffles) = self.shuffle_look(true);
        for (dx, i, label, on, shown) in [
            (-104f32, shuffle, shuffles, a.shuffle, !dj),
            (-54., Icon::Backward, tr("Previous"), false, true),
            (54., Icon::Forward, tr("Next"), false, true),
            (104., repeat, repeats, !dj && a.repeat != RepeatMode::Off, !dj || speaks),
        ] {
            let drawn = match i {
                Icon::Backward if flat && !css::see_through() => Icon::SkipBack,
                Icon::Forward if flat && !css::see_through() => Icon::SkipForward,
                i => i,
            };
            if shown && icon(ui, dx as i32, Rect::from_center_size(mid + vec2(dx * k, 0.), Vec2::splat(38. * k)), drawn, label, on) {
                match i {
                    Icon::Shuffle | Icon::SmartShuffle => self.toggle_shuffle_active(),
                    Icon::Backward => self.skip(-1),
                    Icon::Forward => self.skip(1),
                    Icon::Music => self.dj_skip_speech(ui.ctx),
                    _ => self.cycle_repeat_active(),
                }
            }
        }
        if !dj && !self.extra.hide_mix {
            let size = transport_mix_size(ui, k, named);
            let b = rect(mid.x + (123. + 4.) * k, mid.y - size.y * 0.5, size.x, size.y);
            self.v.mix_button = b;
            if mixer::mix_pill(ui, "mix-all", b, tr("Mix all songs"), if named { tr("Mix") } else { "" }, k, self.extra.global_mix.on) {
                ui.ctx.toggle_popup(Self::mix_menu_id())
            }
        }
    }
    /// The player under the page. `small` puts the seek line on a row of its own.
    pub fn player_bar(&mut self, ui: &mut Ui, a: Rect, small: bool) {
        let w = a.width();
        let speaking = self.audio.now_playing.as_ref().is_some_and(|t| t.narration.is_some());
        if speaking {
            self.v.seek = None;
        }
        let song = self.audio.now_playing.clone();
        let tempo = song.as_ref().filter(|t| t.narration.is_none() && t.uri.starts_with("spotify:track:")).and_then(|t| {
            if let Some(tempo) = self.tempo(&t.uri).cloned() {
                return Some(tempo);
            }
            let audio = self.audio.clone();
            let ahead = audio.upcoming.iter().map(|i| i.track.uri.as_str());
            self.want_tempos(&t.uri, audio.upcoming.len(), ahead.chain([t.uri.as_str()]));
            None
        });
        let art = if small { sub(a, 14., 10., 48., 48.) } else { sub(a, 14., 14., 56., 56.) };
        self.now_cover(ui, art);
        let (r, h) = hit(ui, "expand", art, tr("Expand player"));
        ui.painter().fill(art, cover_radius(art.width()), Color::black(0.5 * h));
        ui.painter().icon(art.center(), 20., Icon::ArrowsOut, WHITE.fade(h));
        if r.clicked() {
            self.expand_player()
        } else if r.secondary_clicked {
            self.song_menu(ui.ctx)
        }
        let dj = self.dj_in_player();
        if small {
            let right = w - 44.;
            let mut mid = right - 62.;
            if dj && w >= 420. {
                self.dj_button(ui, sub(a, right - 38., 17., 34., 34.));
                mid -= 40.
            }
            let room = mid - 57. - 8. - 74.;
            self.track_line_tempo(ui, sub(a, 74., 14., room, 48.), 14.5, tempo.as_ref());
            self.steps(ui, vec2(a.left() + mid, a.top() + 34.));
            self.more_button(ui, sub(a, right, 17., 34., 34.), false);
            if !speaking {
                self.progress(ui, sub(a, 10., 64., w - 20., 32.));
            }
            return;
        }
        let mid_w = (w * 0.28).clamp(220., 560.);
        // The transport is in the middle, unless that leaves no room for a short track line.
        let track = 84.;
        let mid = (w * 0.5).max(track + 150. + 12. + mid_w * 0.5);
        let k = 0.86;
        self.track_line_tempo(ui, sub(a, track, 20., mid - mid_w * 0.5 - 12. - track, 48.), 14.5, tempo.as_ref());
        // DJ plays a set without the Mix button. Having access to it is not enough for that.
        let mixes = self.audio.context_uri != rustify_core::dj::URI && !self.extra.hide_mix;
        let room = |ui: &mut Ui, named: bool| {
            let mix = if mixes { (123. + 4.) * k + transport_mix_size(ui, k, named).x } else { 0. };
            w - 10. - mid - mix.max(mid_w * 0.5) - 12.
        };
        let [long, short] = [true, false].map(|named| room(ui, named));
        // The name of the Mix button goes first where one of the others would have to.
        let kept = |room: f32| Tool::fitting(room, dj).0.into_iter().filter(|t| !matches!(t, Tool::Devices | Tool::Details)).count();
        let named = kept(long) == kept(short);
        self.transport(ui, vec2(a.left() + mid, a.top() + 30.), k, named);
        if !speaking {
            self.progress(ui, sub(a, mid - mid_w * 0.5, 47., mid_w, 32.));
        }
        let (tools, volume) = Tool::fitting(if named { long } else { short }, dj);
        let loud = tools.contains(&Tool::Volume);
        let mut x = w - 10.;
        for tool in Tool::FROM_THE_RIGHT.into_iter().filter(|t| tools.contains(t)) {
            let size = if tool == Tool::Volume { volume } else { tool.width() };
            x -= size;
            let b = sub(a, x, 24., 36., 36.);
            let pane = |ui: &mut Ui, desk: &mut Self, i: Icon, label: &'static str, pane: Pane| {
                if icon(ui, label, b, i, tr(label), desk.v.pane == pane) {
                    desk.flip(pane)
                }
            };
            match tool {
                Tool::More => self.more_button(ui, b, loud),
                Tool::Volume => self.volume(ui, sub(a, x, 25., size - 10., 34.)),
                Tool::Details => pane(ui, self, Icon::TrackDetails, "Song details", Pane::Details),
                Tool::Devices => pane(ui, self, Icon::Connect, "Devices", Pane::Connect),
                Tool::Queue => pane(ui, self, Icon::MusicQueue, "Queue", Pane::Queue),
                Tool::Lyrics => pane(ui, self, Icon::Lyrics, "Lyrics", Pane::Lyrics),
                Tool::Dj => self.dj_button(ui, sub(a, x, 24., 36., 36.)),
            }
        }
    }
    fn steps(&mut self, ui: &mut Ui, mid: Vec2) {
        let busy = self.audio.audio_loading || self.v.pending_play.is_some();
        if icon(ui, "prev", Rect::from_center_size(mid - vec2(40., 0.), vec2(34., 34.)), Icon::Backward, tr("Previous"), false) {
            self.skip(-1)
        }
        if play(ui, "play", Rect::from_center_size(mid, vec2(38., 38.)), self.audio.is_playing(), busy) {
            self.toggle()
        }
        if icon(ui, "next", Rect::from_center_size(mid + vec2(40., 0.), vec2(34., 34.)), Icon::Forward, tr("Next"), false) {
            self.skip(1)
        }
    }
    /// Opens `pane` in the inspector, or closes it when it is open already.
    pub fn flip(&mut self, pane: Pane) {
        if pane == Pane::Lyrics && self.song_first() && !self.v.expanded {
            // The sheet has some of the lyrics already, so here they get the whole window.
            if let Some(t) = &self.audio.now_playing {
                self.errors.remove(&Route::Lyrics(t.uri.clone()));
            }
            self.v.pane = Pane::None;
            self.show_mode(1);
            self.v.expanded = true;
            return;
        }
        // No room for a sheet over Settings or Themes in Music. Open it on the main page instead.
        if css::apple() && self.route.is_local() && !self.v.expanded && matches!(pane, Pane::Lyrics | Pane::Queue) {
            self.go(Route::home());
            self.v.pane = Pane::None
        }
        self.v.pane = if self.v.pane == pane { Pane::None } else { pane };
        match self.v.pane {
            Pane::Connect => self.connect.refresh(),
            // The Apple Music version has no button to look for new ones, and does so each time.
            Pane::AudioOutput if css::apple() || self.v.outputs.is_none() => self.jobs.outputs(),
            // This version has no button to ask for lyrics once more, so opening them does.
            Pane::Lyrics if css::apple() => {
                if let Some(t) = &self.audio.now_playing {
                    self.errors.remove(&Route::Lyrics(t.uri.clone()));
                }
            }
            Pane::Friends => self.retry_friends(),
            _ => (),
        }
    }
    /// The menu of what is playing.
    pub fn song_menu(&mut self, ctx: &mut Context) {
        if let Some(t) = self.audio.now_playing.clone() {
            self.popup(ctx, Menu::track(t, None))
        }
    }
    /// Where the music comes from, as a line of its own.
    pub fn source_line(&self) -> String {
        let label = &self.audio.context_label;
        if self.context_is_device() {
            label.clone()
        } else {
            tf("From {label}", &[("label", label)])
        }
    }
    /// Another device may not tell what it plays from. The label is then a phrase already.
    fn context_is_device(&self) -> bool {
        let label = &self.audio.context_label;
        let on_device = tf("Playing on {device}", &[("device", "")]);
        label.starts_with(&on_device) || *label == tr("This computer") || *label == tr("Connect")
    }
    pub fn more_id() -> Id {
        Id::new("player-menu")
    }
    pub fn more_button(&mut self, ui: &mut Ui, a: Rect, volume: bool) {
        self.v.more = a;
        self.v.more_has_volume = volume;
        if css::apple() {
            let at = a.center();
            if apple::glyph(ui, "more", at, a.height() * 0.72, Icon::Ellipsis, tr("More controls"), 0.8, false).clicked() {
                self.popup(ui.ctx, Menu::Controls)
            }
            return;
        }
        let on = ui.ctx.popup_open(Self::more_id());
        if icon(ui, "more", a, Icon::Ellipsis, tr("More controls"), on) {
            ui.ctx.toggle_popup(Self::more_id())
        }
    }
    /// The rare controls, and in a player of this `width` also what its bar has no room for.
    pub fn more_menu(&mut self, ctx: &mut Context, width: f32) {
        let id = Self::more_id();
        let (mut close, mut song, mut key, mut tempo, mut mix, mut dj) = (false, false, false, false, false, false);
        let volume = self.v.more_has_volume;
        let [mini, full] = [shortcuts::Action::MiniPlayer, shortcuts::Action::FullScreen].map(|a| self.extra.shortcuts.label(a));
        rust_glass::widgets::popup::popup(ctx, id, self.v.more, 232., |ui| {
            if !volume {
                let a = row(ui, 40.);
                self.volume(ui, sub(a, 6., 3., a.width() - 16., 34.))
            }
            let audio = self.audio.clone();
            if width < SMALL_BAR && audio.context_uri != rustify_core::dj::URI {
                let (i, label) = self.shuffle_look(true);
                if ui.add(MenuItem::new(label).icon(i).checked(audio.shuffle)).clicked() {
                    self.toggle_shuffle_active()
                }
                let (i, label) = if audio.repeat == RepeatMode::Track { (Icon::RepeatOne, tr("Repeat this song")) } else { (Icon::Repeat, tr("Repeat")) };
                if ui.add(MenuItem::new(label).icon(i).checked(audio.repeat != RepeatMode::Off)).clicked() {
                    self.cycle_repeat_active()
                }
            }
            if (width < SMALL_BAR || self.extra.hide_mix)
                && audio.context_uri != rustify_core::dj::URI
                && ui.add(MenuItem::new(tr("Mix all songs")).icon(Icon::Crossfade).checked(self.extra.global_mix.on)).clicked()
            {
                (close, mix) = (true, true)
            }
            if self.dj_access == Some(true) && self.extra.hide_dj && ui.add(MenuItem::new(tr("Spotify DJ")).icon(Icon::Disc).checked(self.dj.open)).clicked() {
                (close, dj) = (true, true)
            }
            if let Some(t) = audio.now_playing.as_ref().filter(|t| width < SMALL_BAR && t.narration.is_none() && !local_files::is_local_uri(&t.uri)) {
                if ui.add(MenuItem::new(tr("Liked")).icon(Icon::Heart).checked(self.saved(&t.uri))).clicked() {
                    self.like(ui.ctx, t)
                }
            }
            if audio.now_playing.as_ref().is_some_and(|t| t.narration.is_none()) && ui.add(MenuItem::new(tr("Song options")).icon(Icon::Music)).clicked() {
                (close, song) = (true, true)
            }
            if let Some(t) = self.adjustable() {
                let uri = t.uri.clone();
                let remote = self.remote_target().is_some();
                let shift = self.extra.transpose.of(&uri);
                let shown = if shift == 0 { String::new() } else { transpose::signed(shift) };
                if ui.add(MenuItem::new(tr("Key")).icon(Icon::Piano).shortcut(&shown)).clicked() {
                    if remote {
                        ui.ctx.toast(Some(Icon::Info), tr("Not available while connected to this device"));
                        close = true;
                    } else {
                        (close, key) = (true, true)
                    }
                }
                let pace = self.extra.paces.of(&uri);
                let shown = if pace == 1. { String::new() } else { song_tempo::percent(pace) };
                if ui.add(MenuItem::new(tr("Tempo")).icon(Icon::Metronome).shortcut(&shown)).clicked() {
                    if remote {
                        ui.ctx.toast(Some(Icon::Info), tr("Not available while connected to this device"));
                        close = true;
                    } else {
                        (close, tempo) = (true, true)
                    }
                }
            }
            if width < SMALL_BAR {
                for (i, label, pane) in [(Icon::Lyrics, "Lyrics", Pane::Lyrics), (Icon::MusicQueue, "Queue", Pane::Queue)] {
                    if ui.add(MenuItem::new(tr(label)).icon(i).checked(self.v.pane == pane)).clicked() {
                        self.flip(pane);
                        close = true
                    }
                }
            }
            for (i, label, pane) in [(Icon::TrackDetails, "Song details", Pane::Details), (Icon::Connect, "Devices", Pane::Connect), (Icon::Speaker, "Audio output", Pane::AudioOutput)] {
                // In the Spotify version the edge of the window opens the song.
                if pane == Pane::Details && css::spotify() {
                    continue;
                }
                if ui.add(MenuItem::new(tr(label)).icon(i).checked(self.v.pane == pane)).clicked() {
                    self.flip(pane);
                    close = true
                }
            }
            if self.movie.available == Some(true) && ui.add(MenuItem::new(tr("Canvas video")).icon(Icon::Video).checked(self.extra.canvas)).clicked() {
                self.extra.canvas ^= true;
                self.save()
            }
            if self.can_mini_player()
                && ui.add(MenuItem::new(tr("Mini player")).icon(Icon::MiniPlayer).shortcut(&mini)).clicked()
            {
                self.v.mini_requested = true;
                close = true
            }
            let label = if self.v.fullscreen { tr("Leave full screen") } else { tr("Full screen") };
            if ui.add(MenuItem::new(label).icon(Icon::ArrowsOut).shortcut(&full)).clicked() {
                self.full_screen();
                close = true
            }
        });
        if close {
            ctx.set_popup(id, false)
        }
        if song {
            self.song_menu(ctx);
            self.v.menu_anchor = Some(self.v.more)
        }
        if key {
            self.v.key_menu = transpose::SongMenu::from_more(self.v.more);
            ctx.set_popup(Self::key_menu_id(), true)
        }
        if tempo {
            self.v.tempo_menu = transpose::SongMenu::from_more(self.v.more);
            ctx.set_popup(Self::tempo_menu_id(), true)
        }
        if mix {
            self.v.mix_button = self.v.more;
            ctx.set_popup(Self::mix_menu_id(), true)
        }
        if dj {
            self.toggle_dj(ctx)
        }
    }
    pub fn full_screen(&mut self) {
        self.v.fullscreen ^= true;
        self.v.fullscreen_once = false;
        if self.v.fullscreen {
            self.v.searching = false;
            self.v.search_history_open = false;
            self.dj.open = false;
            self.dj.editing = false;
            if self.v.pane == Pane::Lyrics {
                self.show_mode(1)
            }
            self.v.pane = Pane::None;
            self.v.expanded = true;
            // The window grows already, which is one motion. Two of them looked torn in halves.
            (self.v.player_at_once, self.v.player_rests) = (true, 0)
        }
    }
    /// The column on the right: queue, lyrics, song details, devices, audio output.
    pub fn inspector(&mut self, ui: &mut Ui, panel: Rect) {
        ui.spacing = 12.;
        let pane = self.v.last_pane;
        let a = row(ui, 36.);
        // Paint the Canvas under the glass tabs, keeping them available while scrolling.
        if pane == Pane::Details {
            self.now_panel(ui, panel, a.bottom() + ui.spacing - panel.top());
        }
        let tabs = [Pane::Queue, Pane::Lyrics, Pane::Details];
        let w = a.width() - 44.;
        if let Some(at) = tabs.iter().position(|p| *p == pane) {
            let mut n = at;
            let tab_labels = [tr("Queue|tab"), tr("Lyrics|tab"), tr("Details|tab")];
            let natural: f32 = tab_labels.iter().map(|l| ui.ctx.measure(l, 12.8, Weight::Semibold).x + 36.).sum();
            let scale = (w / natural.max(1.)).min(1.);
            ui.in_rect("tabs", sub(a, 0., 1., w, 34.), |ui| {
                ui.add(Segmented::new(&mut n, &tab_labels).width(w).scale(scale))
            });
            if n != at && self.v.pane != Pane::None {
                self.v.pane = tabs[n]
            }
        } else if pane != Pane::Friends {
            text(ui, sub(a, 4., 0., w, 36.), if pane == Pane::Connect { tr("Devices") } else { tr("Audio output") }, 17., Weight::Bold, WHITE)
        }
        if pane != Pane::Friends && icon(ui, "close", sub(a, a.width() - 34., 1., 34., 34.), Icon::Close, tr("Close panel"), false) {
            self.v.pane = Pane::None
        }
        if pane == Pane::Friends {
            let body = ui.available();
            return self.friends_panel(ui, a, body);
        }
        match pane {
            Pane::Queue => self.queue(ui),
            Pane::Details => (),
            Pane::Connect => self.connect_pane(ui),
            Pane::AudioOutput => self.devices(ui),
            _ => match self.audio.now_playing.clone() {
                Some(t) => self.verse(ui, ui.available(), &t, self.audio.position_ms, false),
                None => {
                    state(ui, Icon::Lyrics, tr("No lyrics yet"), tr("They appear when a song plays"), None);
                }
            },
        }
    }
    /// A song in the queue or the history: cover, title, artists and what is written at the end. `h` is how
    /// much of the pointer is on it, and then come whether it is picked and whether it plays.
    #[allow(clippy::too_many_arguments)]
    pub fn queue_row(&mut self, ui: &mut Ui, id: Id, b: Rect, i: &RecentItem, explicit: bool, end: &str, h: f32, (picked, on): (bool, bool)) {
        let negative = if picked { ui.ctx.set_negative(false) } else { ui.ctx.negative() };
        let muted = if picked { Color::white(0.8) } else { MUTED };
        ui.painter().fill(b, if css::apple() { 8. } else { 12. }, if picked { apple::picked_color(self.v.apple.bright) } else { Color::white(0.085 * h) });
        self.cover(ui, queue_cover(b), &i.art, false, Icon::Music);
        if css::apple() {
            self.cover_play(ui, queue_cover(b), h, on)
        }
        if self.audio.is_suggested(&i.uri) {
            suggested_badge(ui, queue_cover(b))
        }
        let room = if end.is_empty() { 8. } else { 54. };
        let title = if i.title.is_empty() { tr("Untitled") } else { item_title(&i.uri, &i.title) };
        text(ui, sub(b, 54., 4., b.width() - 54. - room, 22.), title, 14.5, Weight::Semibold, WHITE);
        let x = if explicit { 54. + explicit_badge(ui, sub(b, 54., 25., 17., 18.)) } else { 54. };
        let by = sub(b, x, 25., (b.width() - x - room + 2.).max(10.), 18.);
        if i.artists.is_empty() || !css::apple() {
            text(ui, by, i18n::label(&strip_html(&i.subtitle)), 13.5, Weight::Regular, muted)
        } else {
            let t = Track { artists: i.artists.clone(), artist_names: i.subtitle.clone(), ..Default::default() };
            self.artist_line_in(ui, id, by, &t, 13.5, Weight::Regular, muted);
        }
        right(ui, sub(b, b.width() - 52., 0., 46., 48.), end, 13.5, Weight::Regular, muted);
        ui.ctx.set_negative(negative);
    }
    fn queue_group(
        &mut self,
        ui: &mut Ui,
        id: &'static str,
        label: &str,
        entries: &mut Vec<QueueEntry>,
        clear: bool,
    ) {
        let flat = css::spotify();
        let user_queue = id == "queue-user";
        if flat {
            let b = sidebar::side_title(ui, label, 52.);
            let more = tr("Clear");
            let w = ui.ctx.measure(more, 12.6, Weight::Bold).x + 1.;
            if clear
                && self.remote_target().is_none()
                && link_text_ex(ui, "clear", sub(b, b.width() - w, 0., w, b.height()), more, 12.6, Weight::Bold, MUTED).0
            {
                self.player.send(PlayerCommand::ClearQueue)
            }
        }
        let b = if flat { Rect::default() } else { row(ui, 32.) };
        // Music has none next to what comes.
        let clear = clear && !css::apple();
        if !flat && b.intersects(&ui.clip) {
            text(
                ui,
                sub(b, 4., 2., b.width() - 82., 26.),
                label,
                13.,
                Weight::Semibold,
                MUTED,
            );
            if clear
                && self.remote_target().is_none()
                && pill(
                    ui,
                    "clear",
                    sub(b, b.width() - 64., 0., 64., 28.),
                    tr("Clear"),
                    None,
                    false,
                )
            {
                self.player.send(PlayerCommand::ClearQueue)
            }
        }
        if entries.is_empty() {
            return;
        }
        // As in the lists of that version: the cover plays, and a click elsewhere only picks the line.
        let picks = css::apple();
        let before: Vec<usize> = entries.iter().map(|e| e.snapshot).collect();
        let old_keys: Vec<String> = entries.iter().map(|e| e.key.clone()).collect();
        // The names of artists in the lines, which lie below what drags a line.
        let mut names: Vec<(String, Rect, ArtistRef)> = Vec::new();
        let (changed, responses) = ui.reorder_with_responses(id, entries, |ui, entry| {
            let b = row(ui, if flat { sidebar::ROW_HEIGHT } else { 48. });
            if !b.intersects(&ui.clip) {
                return;
            }
            let t = &entry.item.track;
            let hovered = ui.pointer_in(b);
            let h = ui
                .ctx
                .animate_bool(ui.make_id((id, &entry.key, "hover")), hovered, Tuning::SNAP);
            if flat {
                return self.side_row(ui, b, &recent_item_from_track(t), t.explicit, h, false);
            }
            let picked = picks && self.v.apple.line.as_ref().is_some_and(|l| l.0 == id && l.1 == entry.key);
            let by = ui.make_id((id, &entry.key, "by"));
            let from = self.v.right_targets.len();
            self.queue_row(ui, by, b, &recent_item_from_track(t), t.explicit, &format_ms(t.duration_ms), h, (picked, false));
            names.extend(self.v.right_targets[from..].iter().filter_map(|(a, menu)| match menu {
                Menu::Artist { uri, name } => Some((entry.key.clone(), *a, ArtistRef { uri: uri.clone(), name: name.clone() })),
                _ => None,
            }));
        });
        if !changed && ui.ctx.dragged_id().is_none() {
            for (n, (line, a, artist)) in names.into_iter().enumerate() {
                // The name is there already. This adds what it looks like under the pointer.
                let (open, menu) = link_text_ex(ui, (id, "artist", line, n), a, &artist.name, 13.5, Weight::Regular, Color::white(0.));
                if open {
                    self.v.expanded = false;
                    return self.open(ui.ctx, &artist.uri);
                } else if menu {
                    return self.popup(ui.ctx, Menu::artist(artist));
                }
            }
        }
        if changed {
            let mut from_local = 0usize;
            let mut to_local = 0usize;
            let mut best = 0usize;
            for (old_i, key) in old_keys.iter().enumerate() {
                if let Some(new_i) = entries.iter().position(|e| &e.key == key) {
                    let d = new_i.abs_diff(old_i);
                    if d > best {
                        best = d;
                        from_local = old_i;
                        to_local = new_i;
                    }
                }
            }
            if best > 0 {
                if self.remote_target().is_some() {
                    ui.ctx.toast(
                        Some(Icon::Info),
                        tr("Queue is controlled on the active device."),
                    );
                } else if let (Some(from), Some(to)) = (
                    before.get(from_local).copied(),
                    before.get(to_local).copied(),
                ) {
                    if from != to {
                        self.player.move_upcoming(from, to);
                        // Shown at once, as the player takes a few frames.
                        let mut items = (*self.queue_shown(ui.ctx)).clone();
                        if from.max(to) < items.len() {
                            let item = items.remove(from);
                            items.insert(to, item);
                            self.v.queue_moved = Some((Arc::new(items), ui.ctx.time + 0.6))
                        }
                    }
                }
            }
            return;
        }
        // One that was dragged and put back is not clicked.
        let still = ui.ctx.input.pointer.is_none_or(|p| (p - ui.ctx.input.press_origin).length() <= 6.);
        for (entry, r) in entries.iter().zip(responses.iter()) {
            let t = &entry.item.track;
            let clicked = r.clicked() && (still || !r.released);
            let menu = if user_queue { Menu::queued(t.clone(), entry.snapshot) } else { Menu::track(t.clone(), None) };
            if r.rect.intersects(&ui.clip) {
                self.v.right_targets.push((r.rect, menu.clone()));
            }
            let more = flat && clicked && sidebar::pressed_menu(ui, r.rect);
            // The keyboard and screen readers play at once.
            let on_cover = !r.released || ui.ctx.input.pointer.is_some_and(|p| queue_cover(r.rect).contains(p));
            if picks && clicked && !r.double_clicked && !on_cover {
                self.v.apple.line = Some((id.into(), entry.key.clone(), entry.snapshot))
            } else if (clicked || picks && r.double_clicked) && !more {
                if self.remote_target().is_some() {
                    ui.ctx.toast(
                        Some(Icon::Info),
                        tr("Queue is controlled on the active device."),
                    );
                } else {
                    self.player.play_upcoming(entry.snapshot)
                }
            }
            if r.secondary_clicked || more {
                self.popup(ui.ctx, menu)
            }
        }
    }
    /// What comes next. The current track stays out, the player already shows it.
    pub fn queue(&mut self, ui: &mut Ui) {
        if self.audio.upcoming.is_empty() {
            state(ui, Icon::Queue, tr("Nothing up next"), tr("Right-click a song to queue it"), None);
            return;
        }
        panel_scroll(ui).id("next").fade(6., 28.).show(ui, |ui| {
            ui.spacing = 2.;
            self.queue_groups(ui)
        })
    }
    /// What comes next, with songs already where they were just dragged to.
    fn queue_shown(&mut self, ctx: &mut Context) -> Arc<Vec<UpcomingItem>> {
        let real = self.audio.upcoming.clone();
        if let Some((moved, until)) = &self.v.queue_moved {
            let order = |list: &[UpcomingItem]| list.iter().map(|i| i.track.uri.clone()).collect::<Vec<_>>();
            if ctx.time < *until && moved.len() == real.len() && order(moved) != order(&real) {
                ctx.request_repaint();
                return moved.clone();
            }
            self.v.queue_moved = None
        }
        real
    }
    /// The coming songs by where they come from.
    pub fn queue_groups(&mut self, ui: &mut Ui) {
        let audio = self.audio.clone();
        let mut counts: HashMap<String, usize> = HashMap::new();
        let upcoming = self.queue_shown(ui.ctx);
        let mut entries = Vec::with_capacity(upcoming.len());
        for (n, item) in upcoming.iter().enumerate() {
            let count = counts.entry(item.track.uri.clone()).or_default();
            let key = format!("{}#{}", item.track.uri, *count);
            *count += 1;
            entries.push(QueueEntry {
                snapshot: n,
                key,
                item: item.clone(),
            });
        }
        let mut user = Vec::new();
        let mut context = Vec::new();
        let mut autoplay = Vec::new();
        for entry in entries {
            match entry.item.source {
                UpcomingSource::UserQueue(_) => user.push(entry),
                UpcomingSource::Context(_) => context.push(entry),
                UpcomingSource::Autoplay(_) => autoplay.push(entry),
            }
        }
        let flat = css::spotify();
        if !user.is_empty() {
            let label = if flat { tr("Next in queue") } else { tr("Added by you") };
            self.queue_group(ui, "queue-user", label, &mut user, true);
        }
        if !context.is_empty() {
            let label = if !flat {
                self.source_line()
            } else if audio.context_label.is_empty() || self.context_is_device() {
                tr("Next up").into()
            } else {
                tf("Next from: {label}", &[("label", &audio.context_label)])
            };
            self.queue_group(ui, "queue-context", &label, &mut context, false);
        }
        if !autoplay.is_empty() {
            let label = if flat { tr("Next up") } else { tr("Similar songs") };
            self.queue_group(ui, "queue-autoplay", label, &mut autoplay, false);
        }
    }
    pub fn play_next_up(&mut self, ctx: &mut Context, n: usize) {
        if self.remote_target().is_none() {
            self.player.play_upcoming(n)
        } else if n == 0 {
            self.skip(1)
        } else {
            ctx.toast(Some(Icon::Info), tr("The active device controls the queue."))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canvas_fills_the_panel_from_the_top_without_stretching() {
        let panel = rect(0., 0., 420., 547.);
        let uv = canvas_uv(panel, 0.);
        assert_eq!((uv.left(), uv.right(), uv.top()), (0., 1., 0.));
        assert!((uv.height() * VH as f32 * panel.width() / VW as f32 - panel.height()).abs() < 0.01);
        assert_eq!(canvas_uv(panel, 0.5).center(), vec2(0.5, 0.5));
    }
    #[test]
    fn lyric_boundaries() {
        let mut l = lyrics::Lyrics::default();
        l.lines = vec![
            lyrics::LyricLine {
                start_ms: 600,
                ..Default::default()
            },
            lyrics::LyricLine {
                start_ms: 1400,
                ..Default::default()
            },
        ];
        assert_eq!(active_line(&l, 501), None);
        assert_eq!(active_line(&l, 600), Some(0));
        assert_eq!(active_line(&l, 1400), Some(1));
        l.sync_type = "UNSYNCED".into();
        assert_eq!(active_line(&l, 1400), None)
    }
    #[test]
    fn progress_updates_once_per_playback_tick() {
        assert_eq!(displayed_progress(124, 1000, None), 0.);
        assert_eq!(displayed_progress(125, 1000, None), 0.125);
        assert_eq!(displayed_progress(999, 1000, None), 0.875);
        assert_eq!(displayed_progress(999, 1000, Some(0.42)), 0.42);
    }
    #[test]
    fn canvas_metadata_errors_are_retried_not_cached_missing() {
        let mut m = Movie::default();
        m.meta_failed(10.);
        assert_eq!(m.available, None);
        assert!(!m.meta_due(11.4));
        assert!(m.meta_due(12.));
        m.meta_failed(12.);
        assert!(!m.meta_due(15.9));
        assert!(m.meta_due(16.));
        m.meta_loaded(canvas::CanvasInfo::default());
        assert_eq!(m.available, Some(true));
        assert!(m.info.is_some());
        assert!(m.meta_due(0.));
        m.meta_missing();
        assert_eq!(m.available, Some(false));
        assert!(m.info.is_none());
    }
    #[test]
    fn canvas_tokens_and_video_failures_keep_canvas_known() {
        let mut m = Movie::default();
        let first = m.next_token();
        let second = m.next_token();
        assert!(second > first);
        m.meta_loaded(canvas::CanvasInfo::default());
        m.video_failed(5.);
        assert_eq!(m.available, Some(true));
        assert!(!m.video_due(6.4));
        assert!(m.video_due(6.5));
        m.video_failed(7.);
        assert_eq!(m.available, Some(true));
        m.video_failed(12.);
        assert_eq!(m.available, Some(false));
        assert!(!m.video_due(100.));
        m.video_loaded(20., vec![Arc::new(vec![0; 16])]);
        assert_eq!(m.available, Some(true));
        assert_eq!(m.frames.len(), 1);
        assert!(m.video_due(20.));
    }
    #[test]
    fn tempo_label_is_rounded_bpm() {
        assert_eq!(bpm_text(150.).as_deref(), Some("150 BPM"));
        assert_eq!(bpm_text(149.6).as_deref(), Some("150 BPM"));
        assert_eq!(bpm_text(108.2).as_deref(), Some("108 BPM"));
        assert_eq!(bpm_text(0.), None);
        assert_eq!(bpm_text(f32::NAN), None);
        assert_eq!(bpm_text(f32::INFINITY), None);
    }
    #[test]
    fn tempo_fits_only_with_room_for_text() {
        assert!(tempo_fits(140., 46.), "a 760px window keeps room for the song");
        assert!(!tempo_fits(92., 46.), "a 600px window is too narrow");
        assert!(!tempo_fits(105.9, 46.));
        assert!(tempo_fits(106., 46.));
    }
    #[test]
    fn tempo_block_sits_right_of_text_between_the_two_lines() {
        let outer = rect(80., 20., 296., 42.);
        let block = TempoBlock {
            bpm: Some("150 BPM".into()),
            bpm_w: 46.,
            key: Some(Default::default()),
            chip_w: 24.,
            width: 46.,
            ..Default::default()
        };
        let right = 80. + 120. + TEMPO_GAP + block.width;
        let (bpm, key) = block.rects(outer, right);
        let (bpm, key) = (bpm.unwrap(), key.unwrap());
        assert_eq!((bpm.right(), key.right()), (right, right), "BPM and key end together");
        assert!(bpm.left() >= outer.left() && key.left() >= outer.left());
        assert!((bpm.top() + key.bottom() - 2. * outer.center().y).abs() < 0.01, "the pair is centred on the bar");
        assert_eq!(key.top() - bpm.bottom(), CHIP_GAP);
        assert!(key.top() >= outer.top() && bpm.top() >= outer.top());
        assert!(key.bottom() <= outer.bottom() && bpm.bottom() <= outer.bottom());

        let bpm_only = TempoBlock { bpm: Some("150 BPM".into()), bpm_w: 46., width: 46., ..Default::default() };
        let (bpm, key) = bpm_only.rects(outer, right);
        assert!(key.is_none());
        let bpm = bpm.unwrap();
        assert_eq!(bpm.right(), right);
        assert!((bpm.center().y - outer.center().y).abs() < 0.01);

        let key_only = TempoBlock { key: Some(Default::default()), chip_w: 22., width: 22., ..Default::default() };
        let (bpm, key) = key_only.rects(outer, right);
        assert!(bpm.is_none());
        let key = key.unwrap();
        assert_eq!(key.right(), right);
        assert!((key.center().y - outer.center().y).abs() < 0.01);

        let empty = TempoBlock::default();
        assert_eq!(empty.rects(outer, right), (None, None));
    }
    #[test]
    fn the_bar_names_only_lossless_or_local_streams() {
        assert_eq!(quality_line("FLAC 16-bit · 44.1 kHz"), Some((tr("Lossless").to_string(), true)));
        assert_eq!(quality_line("Ogg Vorbis 320 kbps · 44.1 kHz"), None);
        assert_eq!(quality_line("Local file · 48.0 kHz"), Some((tr("Local file").to_string(), false)));
        assert_eq!(stream_name("FLAC 16-bit · 44.1 kHz"), Some(tr("FLAC 16-bit")));
        assert_eq!(stream_name("FLAC 24-bit · 96.0 kHz"), Some(tr("FLAC 24-bit")));
        assert_eq!(stream_name("Ogg Vorbis 96 kbps · 44.1 kHz"), Some("Ogg Vorbis"));
        assert_eq!(stream_name("Local file · 48.0 kHz"), Some(tr("Local file")));
    }
}
