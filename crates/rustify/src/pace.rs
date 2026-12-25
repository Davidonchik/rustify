//! Finds how often the window is drawn and how fine its glass is, so that motion does not fill up the
//! graphics card or the processor. It gives up what is hardest to see first: frames that only a very
//! fast display shows, then the finest light in the glass.
use rust_glass::FrameInfo;
use std::time::Duration;

/// What motion may take of the graphics card, and of one core of the processor. The card slows itself
/// down when there is less to do, so its share stays high even when it is as good as idle.
const GPU: f32 = 0.5;
const CPU: f32 = 0.35;
/// The card is busy for longer than the passes of a frame take, at least by these milliseconds.
const HANDOVER: f32 = 0.5;
/// Fewer frames per second would be seen, so they are only left out where they come too late anyway.
const LEAST: f32 = 58.;

#[derive(Debug)]
pub struct Pace {
    /// Milliseconds a frame takes, 0 before the first one.
    gpu: f32,
    cpu: f32,
    /// Draws every so many refreshes of the display.
    every: u32,
    /// Simpler glass.
    simple: bool,
    /// Every second one of the frames that are left, for a card that is too slow for all of them.
    half: bool,
    /// Seconds of motion for which less, or more, would have been right.
    over: f32,
    under: f32,
    /// How long `under` has to be before the glass is fine again. Grows when that was wrong.
    patience: f32,
    refresh: f32,
}
impl Default for Pace {
    fn default() -> Self {
        Self { gpu: 0., cpu: 0., every: 1, simple: false, half: false, over: 0., under: 0., patience: 4., refresh: 0. }
    }
}
impl Pace {
    /// Takes the last frame.
    pub fn feed(&mut self, info: &FrameInfo) {
        let (last, refresh) = (info.last, info.refresh_hz);
        // A window that rests costs nothing, however long its next frame takes.
        if last.interval_ms <= 0. || last.interval_ms > 250. || info.gpu.redrawn_px == 0 || refresh <= 0. {
            return;
        }
        if refresh != self.refresh {
            *self = Self { gpu: self.gpu, cpu: self.cpu, refresh, ..Default::default() }
        }
        let dt = last.interval_ms / 1000.;
        let mix = 1. - (-dt / 0.25).exp();
        // One slow frame, as when a page is laid out for the first time, says little.
        let smooth = |old: f32, new: f32| if old == 0. { new } else { old + (new.min(old * 3. + 0.5) - old) * mix };
        self.gpu = smooth(self.gpu, last.gpu_ms.unwrap_or(0.));
        self.cpu = smooth(self.cpu, last.ui_ms + last.encode_ms);

        let most = (refresh / LEAST).floor().max(1.);
        // With `room` below 1 the load has to stay clearly under the limit.
        let wanted = |room: f32| {
            let fps = (GPU * 1000. / (self.gpu + HANDOVER)).min(CPU * 1000. / self.cpu.max(0.01)) * room;
            (refresh / fps).ceil().clamp(1., most) as u32
        };
        let (now, later) = (wanted(1.), wanted(0.75));
        // Milliseconds between two frames when as many are left out as nobody sees.
        let slowest = most * 1000. / refresh;
        let full = |share: f32| self.gpu > slowest * share;
        let less = now > self.every || !self.simple && full(0.55) || self.simple && !self.half && full(0.85);
        let more = later < self.every || self.half && !full(0.5) || self.simple && !self.half && !full(0.25);
        self.over = if less { self.over + dt } else { 0. };
        self.under = if more && !less { self.under + dt } else { 0. };
        if self.over > 0.25 {
            self.over = 0.;
            if now > self.every {
                self.every = now
            } else if !self.simple {
                self.simple = true;
                self.patience = (self.patience * 2.).min(240.)
            } else {
                self.half = true
            }
        } else if self.under > if self.simple { self.patience } else { 2. } {
            self.under = 0.;
            if self.half {
                self.half = false
            } else if self.simple {
                self.simple = false
            } else {
                self.every = later
            }
        }
    }
    /// The least time between two frames.
    pub fn interval(&self) -> Option<Duration> {
        let n = self.every * (1 + self.half as u32);
        // A little less than whole refreshes, or a late timer would miss the one it is meant for.
        (n > 1 && self.refresh > 0.).then(|| Duration::from_secs_f32((n as f32 - 0.3) / self.refresh))
    }
    pub fn simple(&self) -> bool {
        self.simple
    }
    /// For a bug report.
    pub fn summary(&self) -> String {
        let fps = self.refresh / (self.every * (1 + self.half as u32)) as f32;
        format!("up to {fps:.0} fps, {} glass", if self.simple { "simple" } else { "fine" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer that needs `gpu` ms for a frame, or `simple` ms with simpler glass, and `cpu` ms before it.
    fn run(pace: &mut Pace, refresh: f32, (gpu, simple, cpu): (f32, f32, f32), seconds: f32) {
        let mut t = 0.;
        while t < seconds {
            let gpu = if pace.simple() { simple } else { gpu };
            let least = pace.interval().map_or(0., |i| i.as_secs_f32() * 1000.).max(gpu).max(cpu);
            // The display shows a frame at the next refresh.
            let interval = (least * refresh / 1000. - 0.01).ceil().max(1.) * 1000. / refresh;
            let mut info = FrameInfo { refresh_hz: refresh, ..Default::default() };
            info.last.interval_ms = interval;
            info.last.gpu_ms = Some(gpu);
            info.last.ui_ms = cpu;
            info.gpu.redrawn_px = 1;
            pace.feed(&info);
            t += interval / 1000.
        }
    }
    fn fps(pace: &Pace) -> f32 {
        pace.refresh / (pace.every * (1 + pace.half as u32)) as f32
    }

    #[test]
    fn a_fast_computer_draws_every_frame() {
        for refresh in [59.94, 60., 75., 144., 240.] {
            let mut p = Pace::default();
            run(&mut p, refresh, (0.45, 0.4, 1.), 20.);
            assert_eq!((p.interval(), p.simple()), (None, false), "{refresh} Hz");
        }
    }
    #[test]
    fn a_very_fast_display_does_not_fill_up_the_card() {
        let mut p = Pace::default();
        run(&mut p, 540., (0.45, 0.4, 1.1), 10.);
        assert_eq!((fps(&p), p.simple()), (270., false));
        let ms = p.interval().unwrap().as_secs_f32() * 1000.;
        assert!(ms > 1000. / 540. && ms < 2000. / 540., "{ms}: in time for the second refresh");
    }
    #[test]
    fn a_slow_card_gives_up_frames_first_then_light() {
        let mut p = Pace::default();
        run(&mut p, 144., (4., 3., 1.), 10.);
        assert_eq!((fps(&p), p.simple()), (72., false));
        run(&mut p, 144., (11., 8., 1.), 10.);
        assert_eq!((fps(&p), p.simple()), (72., true));
        // No frames are left out below 58 while the card can draw them.
        let mut p = Pace::default();
        run(&mut p, 60., (8., 6., 2.), 10.);
        assert_eq!((fps(&p), p.simple()), (60., false));
        run(&mut p, 60., (25., 20., 2.), 10.);
        assert_eq!((fps(&p), p.simple()), (30., true));
    }
    #[test]
    fn it_comes_back_and_does_not_waver() {
        let mut p = Pace::default();
        run(&mut p, 144., (30., 22., 2.), 10.);
        assert_eq!((fps(&p), p.simple()), (36., true));
        // A game that took the card has ended.
        run(&mut p, 144., (0.5, 0.4, 1.), 60.);
        assert_eq!((p.interval(), p.simple()), (None, false));

        // Right between two steps it picks one of them.
        let mut p = Pace::default();
        run(&mut p, 60., (10., 4., 1.), 5.);
        let mut changes = 0;
        for _ in 0..600 {
            let before = p.simple();
            run(&mut p, 60., (10., 4., 1.), 1.);
            changes += (before != p.simple()) as u32;
        }
        assert!(changes <= 14, "{changes} changes of the glass in ten minutes");
    }
    #[test]
    fn single_slow_frames_and_rest_change_nothing() {
        let mut p = Pace::default();
        for _ in 0..40 {
            run(&mut p, 144., (0.45, 0.4, 1.), 1.);
            run(&mut p, 144., (30., 30., 60.), 0.01);
            let mut rest = FrameInfo { refresh_hz: 144., ..Default::default() };
            rest.last.ui_ms = 300.;
            p.feed(&rest);
            assert_eq!((p.interval(), p.simple()), (None, false));
        }
    }
}
