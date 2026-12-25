//! The player over the whole screen: cover or queue above, the controls on glass below.

use rust_glass::context::Order;
use rust_glass::prelude::*;
use rust_glass::widgets::scroll::{scroll_to, set_scroll_offset};

use super::nothing;
use crate::Rustify;
use crate::kit::*;
use crate::state::Repeat;

/// Height of the glass card with the title, seek bar and transport.
const CONTROLS: f32 = 222.0;

/// Where the parts of the player go.
struct Places {
    header: Rect,
    /// The square of the cover.
    cover: Rect,
    /// The list that takes its place.
    queue: Rect,
    controls: Rect,
    queue_button: Rect,
}

impl Places {
    /// Upright: header, cover, controls and the queue button, from top to bottom of `a`.
    fn stacked(a: Rect) -> Self {
        let header = sub(a, 12.0, 6.0, a.width() - 24.0, TOUCH);
        let queue_button = Rect::from_center_size(
            vec2(a.center().x, a.max.y - 8.0 - TOUCH * 0.5),
            vec2(132.0, TOUCH),
        );
        let controls = rect(
            a.min.x + 12.0,
            queue_button.min.y - 12.0 - CONTROLS,
            a.width() - 24.0,
            CONTROLS,
        );
        let queue = Rect {
            min: vec2(a.min.x, header.max.y + 14.0),
            max: vec2(a.max.x, controls.min.y - 14.0),
        };
        let z = (queue.width() - 48.0).min(queue.height()).max(0.0).round();
        let cover = Rect::from_center_size(queue.center(), Vec2::splat(z));
        Self {
            header,
            cover,
            queue,
            controls,
            queue_button,
        }
    }

    /// On its side: the cover at the left, everything else in a column at the right. The queue
    /// button joins the header, as there is no height for a line of its own.
    fn beside(a: Rect) -> Self {
        let z = (a.height() - 24.0).min(a.width() * 0.45).round();
        let cover = rect(a.min.x + 16.0, (a.center().y - z * 0.5).round(), z, z);
        let queue = Rect {
            min: vec2(a.min.x, a.min.y + 8.0),
            max: vec2(cover.max.x + 4.0, a.max.y),
        };
        let column = Rect {
            min: vec2(cover.max.x + 20.0, a.min.y + 6.0),
            max: vec2(a.max.x - 12.0, a.max.y - 8.0),
        };
        let queue_button = rect(column.max.x - 132.0, column.min.y, 132.0, TOUCH);
        let header = sub(column, 0.0, 0.0, column.width() - 140.0, TOUCH);
        let free = column.height() - TOUCH - CONTROLS;
        let controls = sub(
            column,
            0.0,
            TOUCH + (free * 0.5).max(4.0).round(),
            column.width(),
            CONTROLS,
        );
        Self {
            header,
            cover,
            queue,
            controls,
            queue_button,
        }
    }
}

impl Rustify {
    /// `slide` goes from 0, below the screen, to 1, in place.
    pub(super) fn player_screen(&mut self, ctx: &mut Context, slide: f32) {
        let Some(t) = self.playback.current() else {
            self.nav.player = false;
            return;
        };
        let album = self.art.of(t);
        let screen = ctx.screen;
        let full = screen.translate(vec2(0.0, (screen.height() * (1.0 - slide)).round()));
        let id = Id::new("player");
        let layer = ctx.layer(id, Order::Modal);
        // Nothing below may be touched through the player.
        ctx.interact(
            id.with("block"),
            full,
            Rect::EVERYTHING,
            layer,
            Sense::Hover,
        );
        let mut ui = Ui::new(ctx, layer, id, full);
        let ui = &mut ui;
        ui.spacing = 0.0;
        ui.painter()
            .fill(full.expand2(vec2(2.0, 0.0)), 0.0, Color::hex(0x100e1c));
        self.art.paint_wall(&mut ui.painter(), full, album, 1.0);

        let a = Rect {
            min: full.min + vec2(self.insets.left, self.insets.top),
            max: full.max - vec2(self.insets.right, self.insets.bottom),
        };
        let places = if self.wide {
            Places::beside(a)
        } else {
            Places::stacked(a)
        };
        self.player_header(ui, places.header);
        if self.nav.queue {
            self.queue(ui, places.queue);
        } else if self.nav.lyrics {
            let track = &self.playback.library.tracks[t];
            if let Some(uri) = &track.uri {
                if uri.starts_with("spotify:track:") {
                    let uri = uri.clone();
                    self.load_lyrics_for(&uri);
                }
            }
            self.lyrics_panel(ui, places.queue);
        } else {
            let rest = ui
                .ctx
                .animate_bool(id.with("rest"), !self.playback.playing, Tuning::SMOOTH);
            let art = places.cover.shrink(10.0 * rest);
            ui.painter().shadow(art, 22.0, 34.0, Color::black(0.5));
            self.art.paint(ui, art, album, 22.0);
        }
        self.controls(ui, places.controls, t);
        self.player_bottom_buttons(ui, places.queue_button);
    }

    fn player_header(&mut self, ui: &mut Ui, a: Rect) {
        let close = sub(a, 0.0, 0.0, TOUCH, TOUCH);
        let material = ui.ctx.theme.regular;
        ui.glass(
            ui.make_id("close glass"),
            close,
            Corner::Capsule,
            material,
            false,
        );
        if icon_button(
            ui,
            "close",
            close,
            Icon::ChevronDown,
            24.0,
            WHITE,
            "Close player",
        ) {
            self.nav.player = false;
            self.nav.queue = false;
            ui.ctx.request_relayout();
        }
        let middle = sub(a, 56.0, 0.0, a.width() - 112.0, a.height());
        centered(
            ui,
            sub(middle, 0.0, 3.0, middle.width(), 16.0),
            "PLAYING FROM",
            11.0,
            Weight::Semibold,
            MUTED,
        );
        centered(
            ui,
            sub(middle, 0.0, 21.0, middle.width(), 20.0),
            self.playback.library.name(self.playback.context),
            14.5,
            Weight::Semibold,
            WHITE,
        );
    }

    fn controls(&mut self, ui: &mut Ui, card: Rect, t: usize) {
        let library = self.playback.library.clone();
        let track = &library.tracks[t];
        let material = ui.ctx.theme.thick;
        ui.glass(ui.make_id("controls glass"), card, 30.0, material, false);
        let a = card.shrink2(vec2(18.0, 0.0));
        let w = a.width();

        text(
            ui,
            sub(a, 0.0, 16.0, w - 52.0, 29.0),
            &track.title,
            22.0,
            Weight::Bold,
            WHITE,
        );
        text(
            ui,
            sub(a, 0.0, 47.0, w - 52.0, 21.0),
            &track.artist,
            15.0,
            Weight::Regular,
            MUTED,
        );
        let liked = self.playback.is_liked(t);
        let (color, label) = if liked {
            (PINK, "Unlike")
        } else {
            (MUTED, "Like")
        };
        let heart_area = sub(a, w - 35.0, 20.0, TOUCH, TOUCH);
        let beat = ui.ctx.animate_bool(
            Id::new("player-heart-beat"),
            liked,
            Tuning::new(0.4, 0.55),
        );
        let heart_scale = 27.0 * (1.0 + 0.25 * (beat - if liked { 1.0 } else { 0.0 }).abs());
        if icon_button(
            ui,
            "like",
            heart_area,
            Icon::Heart,
            heart_scale,
            color,
            label,
        ) {
            self.playback.toggle_like(t);
            self.sync_like(t, ui.ctx.time);
            ui.ctx.request_relayout();
        }

        self.seek_bar(ui, sub(a, 0.0, 72.0, w, TOUCH));
        let shown = self
            .seek
            .map_or(self.playback.position, |f| f * self.playback.duration());
        text(
            ui,
            sub(a, 0.0, 111.0, 60.0, 18.0),
            &clock(shown),
            12.0,
            Weight::Medium,
            MUTED,
        );
        let left = format!("-{}", clock(self.playback.duration() - shown.floor()));
        let width = ui.ctx.measure(&left, 12.0, Weight::Medium).x;
        text(
            ui,
            sub(a, w - width - 0.5, 111.0, width + 1.0, 18.0),
            &left,
            12.0,
            Weight::Medium,
            MUTED,
        );

        let y = card.min.y + 172.0;
        let at = |x: f32, z: f32| Rect::from_center_size(vec2(a.min.x + x, y), Vec2::splat(z));
        let near = (w * 0.23).max(68.0);
        let mut acted = true;
        if mode_button(
            ui,
            "shuffle",
            at(13.0, TOUCH),
            Icon::Shuffle,
            self.playback.shuffle,
            "Shuffle",
        ) {
            let on = !self.playback.shuffle;
            self.playback.set_shuffle(on);
        } else if icon_button(
            ui,
            "previous",
            at(w * 0.5 - near, 52.0),
            Icon::Backward,
            30.0,
            WHITE,
            "Previous",
        ) {
            self.playback.previous();
        } else if play_button(ui, "play", at(w * 0.5, 72.0), self.playback.playing) {
            self.playback.toggle();
        } else if icon_button(
            ui,
            "next",
            at(w * 0.5 + near, 52.0),
            Icon::Forward,
            30.0,
            WHITE,
            "Next",
        ) {
            self.playback.next();
        } else {
            let (icon, label) = match self.playback.repeat {
                Repeat::Off => (Icon::Repeat, "Repeat is off"),
                Repeat::All => (Icon::Repeat, "Repeating all"),
                Repeat::One => (Icon::RepeatOne, "Repeating this song"),
            };
            acted = mode_button(
                ui,
                "repeat",
                at(w - 13.0, TOUCH),
                icon,
                self.playback.repeat != Repeat::Off,
                label,
            );
            if acted {
                self.playback.cycle_repeat();
            }
        }
        if acted {
            ui.ctx.request_relayout();
        }
    }

    /// A thin line with a target as tall as a finger. The song moves when the finger lifts.
    fn seek_bar(&mut self, ui: &mut Ui, a: Rect) {
        let id = ui.make_id("seek");
        let r = ui.interact(id, a, Sense::Drag);
        if let Some(n) = ui.access(id, rust_glass::accessibility::Role::Slider, a) {
            n.label("Position in the song");
        }
        if (r.held || r.released)
            && let Some(p) = r.pointer
        {
            self.seek = Some(((p.x - a.min.x) / a.width()).clamp(0.0, 1.0));
        }
        if r.released
            && let Some(f) = self.seek.take()
        {
            self.playback.seek(f);
            ui.ctx.request_relayout();
        }
        if !r.held {
            self.seek = None;
        }
        let done = self
            .seek
            .unwrap_or(self.playback.position / self.playback.duration().max(1.0));
        let grown = ui.ctx.animate_bool(id.with("held"), r.held, Tuning::PRESS);
        let h = 5.0 + 3.0 * grown;
        let line = rect(a.min.x, a.center().y - h * 0.5, a.width(), h);
        let knob = vec2(a.min.x + a.width() * done, a.center().y);
        let mut p = ui.painter();
        p.fill(line, Corner::Capsule, Color::white(0.2));
        p.fill(
            sub(line, 0.0, 0.0, line.width() * done, h),
            Corner::Capsule,
            WHITE,
        );
        p.fill(
            Rect::from_center_size(knob, Vec2::splat(13.0 + 7.0 * grown)),
            Corner::Capsule,
            WHITE,
        );
    }

    fn player_bottom_buttons(&mut self, ui: &mut Ui, a: Rect) {
        let half = (a.width() - 8.0) * 0.5;
        let left = rect(a.min.x, a.min.y, half, a.height());
        let right = rect(a.min.x + half + 8.0, a.min.y, half, a.height());

        // Lyrics button
        {
            let open = self.nav.lyrics;
            let (tapped, down) = tap(ui, "lyrics-btn", left, "Lyrics");
            let b = left.shrink(2.0 * down);
            let material = ui.ctx.theme.regular;
            ui.glass(ui.make_id("lyrics glass"), b, Corner::Capsule, material, false);
            if open {
                ui.painter().fill(b, Corner::Capsule, WHITE);
            }
            let color = if open { INK } else { WHITE };
            ui.painter().icon(vec2(b.min.x + 28.0, b.center().y), 19.0, Icon::Lyrics, color);
            text(ui, sub(b, 46.0, 0.0, b.width() - 50.0, b.height()), "Lyrics", 14.0, Weight::Semibold, color);
            if tapped {
                self.nav.lyrics = !open;
                if self.nav.lyrics { self.nav.queue = false; }
                ui.ctx.request_relayout();
            }
        }

        // Queue button
        {
            let open = self.nav.queue;
            let (tapped, down) = tap(ui, "queue", right, "Queue");
            let b = right.shrink(2.0 * down);
            let material = ui.ctx.theme.regular;
            ui.glass(ui.make_id("queue glass"), b, Corner::Capsule, material, false);
            if open {
                ui.painter().fill(b, Corner::Capsule, WHITE);
            }
            let color = if open { INK } else { WHITE };
            ui.painter().icon(vec2(b.min.x + 28.0, b.center().y), 19.0, Icon::Queue, color);
            text(ui, sub(b, 46.0, 0.0, b.width() - 50.0, b.height()), "Queue", 14.0, Weight::Semibold, color);
            if tapped {
                self.nav.queue = !open;
                if self.nav.queue { self.nav.lyrics = false; }
                ui.ctx.request_relayout();
            }
        }
    }

    /// What comes after the current song.
    fn queue(&mut self, ui: &mut Ui, a: Rect) {
        let head = sub(a, PAD, 0.0, a.width() - 2.0 * PAD, 30.0);
        text(ui, head, "Up next", 21.0, Weight::Bold, WHITE);
        let list = Rect {
            min: vec2(a.min.x, head.max.y + 6.0),
            max: a.max,
        };
        let next: Vec<(usize, usize)> = self
            .playback
            .queue
            .iter()
            .copied()
            .enumerate()
            .skip(self.playback.index + 1)
            .collect();
        let library = self.playback.library.clone();
        ui.in_rect("queue", list, |ui| {
            ScrollArea::new()
                .height(list.height())
                .fade(20.0, 30.0)
                .show(ui, |ui| {
                    ui.spacing = 0.0;
                    if next.is_empty() {
                        nothing(
                            ui,
                            Icon::Queue,
                            "End of the queue",
                            "Repeat all starts it over.",
                        );
                    }
                    for (at, t) in next {
                        let track = &library.tracks[t];
                        let a = row(ui, 58.0);
                        let (tapped, down) = tap(ui, ("queued", t), a, &track.title);
                        if down > 0.01 {
                            ui.painter().fill(
                                a.shrink2(vec2(8.0, 2.0)),
                                14.0,
                                Color::white(0.1 * down),
                            );
                        }
                        self.art
                            .paint(ui, sub(a, PAD, 7.0, 44.0, 44.0), self.art.of(t), 8.0);
                        let w = a.width() - PAD * 2.0 - 108.0;
                        text(
                            ui,
                            sub(a, PAD + 56.0, 9.0, w, 21.0),
                            &track.title,
                            15.5,
                            Weight::Semibold,
                            WHITE,
                        );
                        text(
                            ui,
                            sub(a, PAD + 56.0, 31.0, w, 18.0),
                            &track.artist,
                            13.0,
                            Weight::Regular,
                            MUTED,
                        );
                        let time = clock(track.seconds);
                        text(
                            ui,
                            sub(a, a.width() - PAD - 36.0, 0.0, 36.0, a.height()),
                            &time,
                            12.5,
                            Weight::Regular,
                            MUTED,
                        );
                        if tapped {
                            self.playback.play_queued(at);
                            ui.ctx.request_relayout();
                        }
                    }
                });
        });
    }

    fn lyrics_panel(&mut self, ui: &mut Ui, a: Rect) {
        use std::rc::Rc;
        let Some(l) = &self.lyrics else {
            if self.lyrics_loading {
                centered(ui, a, "Loading lyrics\u{2026}", 16.0, Weight::Semibold, MUTED);
            } else {
                centered(ui, a, "Lyrics unavailable", 18.0, Weight::Bold, MUTED);
            }
            return;
        };
        if l.lines.is_empty() {
            centered(ui, a, "Instrumental", 20.0, Weight::Bold, MUTED);
            return;
        }
        let synced = l.sync_type != "UNSYNCED";
        let pos_ms = (self.playback.position * 1000.0) as u64;
        let active = if synced {
            l.lines
                .partition_point(|x| x.start_ms <= pos_ms)
                .checked_sub(1)
        } else {
            None
        };
        let b = sub(a, PAD, 0.0, a.width() - 2.0 * PAD, a.height());
        let style = TextStyle::new(22.0).weight(Weight::Bold).wrap(b.width() - 12.0);
        let id = ui.make_id("lyrics-panel");
        let heights: Rc<Vec<f32>> = ui.ctx.try_get(id.with("h")).unwrap_or_else(|| {
            let v = Rc::new(
                l.lines
                    .iter()
                    .map(|line| ui.layout_text(&line.words, &style).size.y.max(22.0) + 14.0)
                    .collect::<Vec<_>>(),
            );
            ui.ctx.set(id.with("h"), v.clone());
            v
        });
        let lead = if synced { (b.height() - heights[0]).max(0.0) * 0.5 } else { 0.0 };
        let tail = if synced {
            (b.height() - heights.last().copied().unwrap_or(0.0)).max(0.0) * 0.5
        } else {
            0.0
        };
        let n = active.unwrap_or(0);
        let manual = id.with("manual");
        if ui.ctx.input.scroll.y != 0.0 && ui.ctx.input.pointer.is_some_and(|p| b.contains(p)) {
            ui.ctx.set(manual, ui.ctx.time + 3.0);
        }
        let resume = ui.ctx.try_get::<f64>(manual).unwrap_or(0.0);
        let last = ui.ctx.try_get::<usize>(id.with("last"));
        let follow =
            synced && ui.ctx.time >= resume && (last != Some(n) || resume > 0.0);
        ScrollArea::new()
            .id("lyrics-lines")
            .height(b.height())
            .fade(20.0, 20.0)
            .show(ui, |ui| {
                ui.spacing = 0.0;
                ui.space(lead);
                for (i, line) in l.lines.iter().enumerate() {
                    let r = row(ui, heights[i]);
                    if !ui.clip.intersects(&r) {
                        continue;
                    }
                    let on = synced && active == Some(i);
                    let words = if line.words.trim().is_empty() {
                        "\u{2022}  \u{2022}  \u{2022}"
                    } else {
                        &line.words
                    };
                    let distance = ((r.center().y - b.center().y) / b.height()).abs();
                    let color = if !synced || on {
                        WHITE
                    } else {
                        let dim = (0.43 - distance * 0.78).clamp(0.16, 0.43);
                        Color::white(dim)
                    };
                    let layout = ui.layout_text(words, &style);
                    let x = r.left() + 4.0;
                    ui.painter()
                        .text(vec2(x, r.center().y - layout.size.y * 0.5), &layout, color);
                }
                ui.space(tail);
            });
        if follow {
            let y =
                (lead + heights[..n].iter().sum::<f32>() + (heights[n] - b.height()) * 0.5)
                    .max(0.0);
            if last.is_none() {
                set_scroll_offset(ui, "lyrics-lines", vec2(0.0, y));
                ui.ctx.request_repaint();
            } else {
                scroll_to(ui, "lyrics-lines", vec2(0.0, y));
            }
            ui.ctx.set(id.with("last"), n);
            ui.ctx.set(manual, 0.0f64);
        }
        if synced && self.playback.playing {
            ui.ctx
                .request_repaint_after(std::time::Duration::from_millis(200));
        }
        if let Some(provider) = l
            .provider_display_name
            .as_deref()
            .or(l.provider.as_deref())
        {
            let pa = rect(b.left(), a.max.y - 20.0, b.width(), 18.0);
            centered(ui, pa, provider, 11.0, Weight::Medium, MUTED);
        }
    }
}
