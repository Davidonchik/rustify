//! Finds how often the window is drawn and how fine its glass is, so that motion does not fill up the
//! graphics card or the processor. It gives up what is hardest to see first: frames that only a very
//! fast display shows, then the finest light in the glass, and frames that are seen last of all.
use rust_glass::FrameInfo;
use std::time::Duration;

/// What motion may take of the graphics card, and of one core of the processor. The card slows itself
/// down when there is less to do, so its share stays high even when it is as good as idle.
const GPU: f32 = 0.5;
const CPU: f32 = 0.35;
/// The same before frames are left out that are seen.
const GPU_SEEN: f32 = 0.75;
const CPU_SEEN: f32 = 0.6;
/// More frames per second than this are hard to tell from fewer.
const SEEN: f32 = 110.;
/// The card is busy for longer than the passes of a frame take, at least by these milliseconds.
const HANDOVER: f32 = 0.5;
/// Fewer frames per second would be seen, so they are only left out where they come too late anyway.
const LEAST: f32 = 58.;
/// The share of frames that has to come too late for that.
const LATE: f32 = 0.2;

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
    /// How many of the last frames came later than they were meant to, from 0 to 1.
    late: f32,
    refresh: f32,
    /// Milliseconds between two frames that the listener chose, 0 for none.
    limit: f32,
    /// Time of the last frame that was taken.
    fed: f64,
}
impl Default for Pace {
    fn default() -> Self {
        Self { gpu: 0., cpu: 0., every: 1, simple: false, half: false, over: 0., under: 0., patience: 4., late: 0., refresh: 0., limit: 0., fed: -1. }
    }
}
impl Pace {
    /// Takes the last frame. `limit` is the least time between two frames that the listener chose.
    pub fn feed(&mut self, info: &FrameInfo, limit: Option<Duration>, time: f64) {
        // A page that is laid out twice is still one frame.
        if std::mem::replace(&mut self.fed, time) == time {
            return;
        }
        let (last, refresh, limit) = (info.last, info.refresh_hz, limit.map_or(0., |l| l.as_secs_f32() * 1000.));
        if (refresh, limit) != (self.refresh, self.limit) {
            *self = Self { gpu: self.gpu, cpu: self.cpu, refresh, limit, fed: time, ..Default::default() }
        }
        // A window that rests costs nothing, however long its next frame takes.
        if last.interval_ms <= 0. || last.interval_ms > 250. || info.gpu.redrawn_px == 0 || refresh <= 0. {
            return;
        }
        let dt = last.interval_ms / 1000.;
        let mix = 1. - (-dt / 0.25).exp();
        // One slow frame, as when a page is laid out for the first time, says little.
        let smooth = |old: f32, new: f32| if old == 0. { new } else { old + (new.min(old * 3. + 0.5) - old) * mix };
        let (step, cpu) = (1000. / refresh, last.ui_ms + last.encode_ms);
        // A limit ends somewhere between two refreshes, and the next one shows the frame.
        let due = (self.every as f32 * step).max(if limit > 0. { limit + step } else { 0. });
        let late = last.interval_ms > due + 0.5 * step;
        self.late += (f32::from(u8::from(late)) - self.late) * mix;
        // Not every card tells how long it takes. Then only frames that come too late do, when nothing
        // else explains them.
        let known = last.gpu_ms.is_some();
        self.gpu = smooth(self.gpu, last.gpu_ms.unwrap_or(if late && cpu < last.interval_ms * 0.5 { last.interval_ms } else { 0.01 }));
        self.cpu = smooth(self.cpu, cpu);

        let most = (refresh / LEAST).floor().max(1.);
        let unseen = (refresh / SEEN).floor().max(1.);
        // With `room` below 1 the load has to stay clearly under the limit.
        let wanted = |room: f32| {
            let every = |gpu: f32, cpu: f32| {
                let fps = (gpu * 1000. / (self.gpu + HANDOVER)).min(cpu * 1000. / self.cpu.max(0.01)) * room;
                (refresh / fps).ceil()
            };
            every(GPU, CPU).min(unseen).max(every(GPU_SEEN, CPU_SEEN)).clamp(1., most) as u32
        };
        // Simpler glass may spare the frames that are seen.
        let tight = |room: f32| known && most > unseen && self.gpu + HANDOVER > GPU * room * (unseen * step).max(limit);
        let (now, later) = (wanted(1.), wanted(0.75));
        // Milliseconds between two frames when as many are left out as nobody sees.
        let slowest = (most * step).max(limit);
        let full = |share: f32| self.gpu > slowest * share;
        let less = now > self.every || !self.simple && (full(0.55) || self.every >= unseen as u32 && tight(1.)) || self.simple && !self.half && full(0.85) && self.late > LATE;
        let light = self.simple && !self.half && !full(0.25) && !tight(0.75);
        let more = later < self.every || self.half && !full(0.8) || light;
        self.over = if less { self.over + dt } else { 0. };
        self.under = if more && !less { self.under + dt } else { 0. };
        if self.over > 0.25 {
            self.over = 0.;
            let frames = now > self.every && (self.simple || now <= unseen as u32 || !tight(1.));
            if frames {
                self.every = now
            } else if !self.simple {
                self.simple = true
            } else {
                self.half = true
            }
            if !frames || !known {
                self.patience = (self.patience * 2.).min(240.)
            }
        } else if self.under > if self.half || self.simple && later >= self.every || !known { self.patience } else { 2. } {
            self.under = 0.;
            if self.half {
                self.half = false
            } else if later < self.every {
                self.every = later
            } else {
                self.simple = false
            }
        }
    }
    /// The least time between two frames.
    pub fn interval(&self) -> Option<Duration> {
        // A little less than whole refreshes, or a late timer would miss the one it is meant for.
        ((self.every > 1 || self.half) && self.refresh > 0.).then(|| Duration::from_secs_f32(self.gap() - 0.3 / self.refresh))
    }
    /// The least time to the next frame while something small moves on and on, as the light in the lyrics.
    /// It leaves out what only a very fast display shows. A fixed time would not go into the refreshes of
    /// most displays, and some frames would be seen for longer than others.
    pub fn calm(&self) -> Duration {
        if self.refresh <= 0. {
            return Duration::from_millis(8);
        }
        let every = (self.refresh / SEEN).floor();
        if every > 1. { Duration::from_secs_f32((every - 0.3) / self.refresh) } else { Duration::ZERO }
    }
    /// Seconds from one frame to the next.
    fn gap(&self) -> f32 {
        let gap = self.every as f32 / self.refresh;
        if self.half { 2. * gap.max(self.limit / 1000.) } else { gap }
    }
    pub fn simple(&self) -> bool {
        self.simple
    }
    /// For a bug report.
    pub fn summary(&self) -> String {
        let fps = if self.refresh > 0. { format!("up to {:.0} fps", 1. / self.gap().max(self.limit / 1000.)) } else { "refresh rate unknown".into() };
        format!("{fps}, {} glass", if self.simple { "simple" } else { "fine" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A computer that needs `gpu` ms for a frame, or `simple` ms with simpler glass, and `cpu` ms before it.
    fn run(pace: &mut Pace, refresh: f32, cost: (f32, f32, f32), seconds: f32) {
        run_with(pace, refresh, cost, seconds, true, None)
    }
    /// `known`: the card tells how long it takes. `limit` in frames per second.
    fn run_with(pace: &mut Pace, refresh: f32, (gpu, simple, cpu): (f32, f32, f32), seconds: f32, known: bool, limit: Option<f32>) {
        let limit = limit.map(|fps| Duration::from_secs_f32(1. / fps));
        let mut t = 0.;
        while t < seconds {
            let gpu = if pace.simple() { simple } else { gpu };
            let least = pace.interval().max(limit).map_or(0., |i| i.as_secs_f32() * 1000.).max(gpu).max(cpu);
            // The display shows a frame at the next refresh.
            let interval = (least * refresh / 1000. - 0.01).ceil().max(1.) * 1000. / refresh;
            let mut info = FrameInfo { refresh_hz: refresh, ..Default::default() };
            info.last.interval_ms = interval;
            info.last.gpu_ms = known.then_some(gpu);
            info.last.ui_ms = cpu;
            info.gpu.redrawn_px = 1;
            pace.feed(&info, limit, pace.fed + 1.);
            t += interval / 1000.
        }
    }
    fn fps(pace: &Pace) -> f32 {
        (10. / pace.gap()).round() / 10.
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
    fn a_slow_card_gives_up_what_is_seen_last() {
        // Frames that nobody misses, then light, then frames that are seen.
        let mut p = Pace::default();
        run(&mut p, 240., (3., 2.5, 1.), 10.);
        assert_eq!((fps(&p), p.simple()), (120., false));
        run(&mut p, 240., (4., 3., 1.), 10.);
        assert_eq!((fps(&p), p.simple()), (120., true));
        run(&mut p, 240., (11., 9., 1.), 10.);
        assert_eq!((fps(&p), p.simple()), (60., true));
        for refresh in [120., 144.] {
            let mut p = Pace::default();
            run(&mut p, refresh, (4., 3., 2.), 10.);
            assert_eq!((fps(&p), p.simple()), (refresh, true), "a laptop with {refresh} Hz");
            run(&mut p, refresh, (11., 9., 2.), 10.);
            assert_eq!((fps(&p), p.simple()), (refresh / 2., true));
            // It is not the glass when the processor is slow.
            let mut p = Pace::default();
            run(&mut p, refresh, (1., 0.8, 3.5), 10.);
            assert_eq!((fps(&p), p.simple()), (refresh, false));
            run(&mut p, refresh, (1., 0.8, 7.), 10.);
            assert_eq!((fps(&p), p.simple()), (refresh / 2., false));
            // Everything comes back.
            run(&mut p, refresh, (1., 0.8, 1.), 10.);
            assert_eq!((p.interval(), p.simple()), (None, false));
        }
        // No frames are left out below 58 while the card can draw them.
        let mut p = Pace::default();
        run(&mut p, 60., (8., 6., 2.), 10.);
        assert_eq!((fps(&p), p.simple()), (60., false));
        run(&mut p, 60., (25., 20., 2.), 10.);
        assert_eq!((fps(&p), p.simple()), (30., true));
    }
    #[test]
    fn frames_in_time_are_not_left_out() {
        // Most of the time is used up, and still not one frame came too late.
        let mut p = Pace::default();
        run(&mut p, 60., (14.4, 14.4, 0.6), 60.);
        assert_eq!((fps(&p), p.simple()), (60., true));
        // The time there is depends on the frames that the listener wants.
        for (limit, simple) in [(None, true), (Some(60.), false), (Some(30.), false)] {
            let mut p = Pace::default();
            run_with(&mut p, 90., (6.5, 5., 0.5), 20., true, limit);
            assert_eq!((fps(&p), p.simple()), (90., simple), "{limit:?}");
        }
        let mut p = Pace::default();
        run_with(&mut p, 144., (30., 25., 1.), 20., true, Some(30.));
        assert!(p.simple() && !p.half, "30 are all there should be");
        assert_eq!(p.summary(), "up to 30 fps, simple glass");
    }
    #[test]
    fn a_card_that_tells_nothing_is_judged_by_its_frames() {
        for (refresh, cost, least) in [(60., (24., 24., 1.), (30., true)), (60., (24., 12., 1.), (60., true)), (144., (8., 8., 1.), (72., false))] {
            let mut p = Pace::default();
            run_with(&mut p, refresh, cost, 6., false, None);
            assert_eq!((fps(&p), p.simple()), least, "{refresh} Hz, {cost:?}");
            // From time to time it looks whether more would do, and less and less often.
            let (mut changes, mut good) = (0, 0);
            for _ in 0..600 {
                let before = p.simple();
                run_with(&mut p, refresh, cost, 1., false, None);
                changes += (before != p.simple()) as u32;
                good += ((fps(&p), p.simple()) == least) as u32
            }
            assert!(changes <= 14 && good > 560, "{refresh} Hz, {cost:?}: {changes} changes, {good} seconds");
        }
        let mut p = Pace::default();
        run_with(&mut p, 144., (3., 3., 1.), 20., false, None);
        assert_eq!((p.interval(), p.simple()), (None, false));
        // Drawn by the processor, as in a virtual machine: it is not the glass that takes the time.
        let mut p = Pace::default();
        run_with(&mut p, 144., (0., 0., 11.), 20., false, None);
        assert_eq!((fps(&p), p.simple()), (72., false));
    }
    #[test]
    fn a_frame_counts_once_and_a_display_for_itself() {
        let mut p = Pace::default();
        run(&mut p, 60., (12., 12., 1.), 0.05);
        let mut info = FrameInfo { refresh_hz: 60., ..Default::default() };
        (info.last.interval_ms, info.last.gpu_ms, info.gpu.redrawn_px) = (140., Some(12.), 1);
        let time = p.fed + 1.;
        (0..4).for_each(|_| p.feed(&info, None, time));
        assert!(!p.simple(), "laid out four times");

        run(&mut p, 144., (30., 22., 2.), 10.);
        assert!(p.interval().is_some() && p.simple());
        p.feed(&FrameInfo::default(), None, p.fed + 1.);
        assert_eq!((p.interval(), p.simple()), (None, false), "nothing is known about this display");
        assert_eq!(p.summary(), "refresh rate unknown, fine glass");
    }
    #[test]
    fn light_in_the_lyrics_keeps_step_with_the_display() {
        let refreshes = |hz: f32| Pace { refresh: hz, ..Default::default() }.calm().as_secs_f32() * hz;
        for hz in [59.94, 60., 75., 100., 120., 144., 165.] {
            assert_eq!(refreshes(hz), 0., "{hz} Hz shows all of them")
        }
        for (hz, every) in [(240., 2.), (360., 3.), (540., 4.)] {
            let gap = refreshes(hz);
            assert!(gap < every && gap > every - 0.5, "{gap} refreshes at {hz} Hz")
        }
        assert_eq!(Pace::default().calm(), Duration::from_millis(8), "nothing is known about this display");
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
            p.feed(&rest, None, p.fed + 1.);
            assert_eq!((p.interval(), p.simple()), (None, false));
        }
    }
}
