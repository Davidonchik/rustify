//! Chooses an automatic transition by what two songs do where they meet: whole phrases, one bass line
//! and one lead at a time, and no gap between them.

use super::{Beatmatch, FxStyle, LoopStyle, Song, Transition, bar_options, beatmatchable};
use rustify_audio::{Curve, EqBlend, FilterBlend, VolumeBlend};

const PHRASE: usize = 8;
/// What a second of full music that nobody hears costs, next to 1 for a whole phrase.
const LOST: f32 = 0.08;
/// The same for a second that somebody sings in.
const UNSUNG: f32 = 0.12;

/// One bar, with 1 for what is usual where the song is full.
#[derive(Clone, Copy, Debug, Default)]
struct Bar {
    at: u64,
    lows: f32,
    mids: f32,
    level: f32,
    /// How loud its lows, mids and highs are heard, as power. All three make 1 where the song is full.
    power: [f32; 3],
    /// How much of it is sung, if that is known.
    voice: Option<f32>,
}
impl Bar {
    /// How much it draws attention to itself. Without lyrics the mids have to tell.
    fn lead(&self) -> f32 {
        self.voice.map_or(0.6 * self.mids, |v| v + (1. - v) * 0.35 * self.mids)
    }
}

struct Shape<'a> {
    bars: Vec<Bar>,
    /// Where there is sound.
    from: u64,
    until: u64,
    sung: &'a [(u32, u32)],
    /// How hard its beats hit, from 0 for a pad to 1 for a kick drum. The levels cannot tell: they
    /// say how full a bar is for this song, and the fullest of a lullaby is as full as any.
    drive: f32,
}

/// What a song has when that cannot be measured.
const SOME_DRIVE: f32 = 0.6;

/// How much the lows fall between the beats of the fuller bars.
fn drive(song: &Song, bars: &[Bar]) -> Option<f32> {
    let wave = &song.grid?.wave;
    let index = |ms: u64| (ms * wave.len() as u64 / song.duration_ms.max(1)) as usize;
    let length = song.bars_ms(1).max(1);
    // Fewer than three places in a beat do not show what is between two of them.
    if index(length) < 12 {
        return None;
    }
    let mut falls: Vec<f32> = bars.iter().filter(|b| b.level >= 0.7 && b.lows >= 0.5).filter_map(|b| {
        let mut lows: Vec<u8> = wave.get(index(b.at)..index(b.at + length))?.iter().map(|s| s[0]).collect();
        lows.sort();
        let (low, high) = (lows[lows.len() / 5] as f32, lows[lows.len() * 9 / 10] as f32);
        (high >= 20.).then(|| 1. - low / high)
    }).collect();
    if falls.len() < 4 {
        // Nothing with a bass to speak of.
        return Some(0.);
    }
    falls.sort_by(f32::total_cmp);
    // Among 245 real songs the middle one falls by 0.41, one in five by less than 0.28 and one in
    // five by more than 0.68.
    Some(((falls[falls.len() / 2] - 0.12) / 0.5).clamp(0., 1.))
}

/// First and last place with sound. The highs are too faint in quiet parts to tell.
pub(super) fn audible(song: &Song) -> Option<(u64, u64)> {
    let wave = &song.grid?.wave;
    let sounds = |s: &[u8; 3]| s[0].max(s[1]) >= 20;
    let place = |n: usize| n as u64 * song.duration_ms / wave.len() as u64;
    Some((place(wave.iter().position(sounds)?), place(wave.iter().rposition(sounds)? + 1)))
}

fn shape<'a>(song: &Song<'a>) -> Option<Shape<'a>> {
    let (from, until) = audible(song)?;
    let wave = &song.grid?.wave;
    let known = song.grid?.sung.as_deref();
    let sung = known.unwrap_or_default();
    let starts: Vec<u64> = song.beats().iter().filter(|b| b.1).map(|b| b.0 as u64).collect();
    let length = song.bars_ms(1).max(1);
    let index = |ms: u64| (ms * wave.len() as u64 / song.duration_ms.max(1)) as usize;
    let mut bars: Vec<Bar> = starts.iter().enumerate().filter(|(_, at)| **at < song.duration_ms).map(|(i, &at)| {
        let end = starts.get(i + 1).copied().unwrap_or(at + length).min(at + 2 * length);
        let first = index(at).min(wave.len() - 1);
        let part = &wave[first..index(end).clamp(first + 1, wave.len())];
        let mean = |band: usize| part.iter().map(|s| s[band] as f32).sum::<f32>() / part.len() as f32;
        let (lows, mids) = (mean(0), mean(1));
        // Back from what is drawn to what is played. The parts are those that came closest to the
        // loudness of real songs, within a third of a decibel for most.
        let power = [(0, 1. / 0.55, 0.45), (1, 1. / 0.8, 0.3), (2, 1. / 1.8, 0.25)].map(|(band, shown, share): (usize, f32, f32)| {
            share * part.iter().map(|s| (s[band] as f32 / 255.).powf(2. * shown)).sum::<f32>() / part.len() as f32
        });
        Bar { at, power, lows, mids, level: 0.45 * lows + 0.4 * mids + 0.15 * mean(2), voice: known.map(|_| voiced(sung, at, end) / (end - at).max(1) as f32) }
    }).collect();
    if bars.len() < 16 {
        return None;
    }
    let usual = |of: fn(&Bar) -> f32| {
        let mut all: Vec<f32> = bars.iter().map(of).collect();
        all.sort_by(f32::total_cmp);
        all[all.len() * 3 / 4].max(1.)
    };
    let power = bars.iter().map(|b| b.power.iter().sum::<f32>()).collect::<Vec<_>>();
    let full = { let mut all = power; all.sort_by(f32::total_cmp); all[all.len() * 3 / 4].max(1e-6) };
    let (lows, mids, level) = (usual(|b| b.lows), usual(|b| b.mids), usual(|b| b.level));
    for b in &mut bars {
        b.lows = (b.lows / lows).min(1.3);
        b.mids = (b.mids / mids).min(1.3);
        b.level = (b.level / level).min(1.3);
        b.power = b.power.map(|p| p / full);
    }
    let drive = drive(song, &bars).unwrap_or(SOME_DRIVE);
    Some(Shape { bars, from, until, sung, drive })
}

/// How many ms are sung between two places.
fn voiced(sung: &[(u32, u32)], from: u64, until: u64) -> f32 {
    sung.iter().map(|&(a, b)| (b as u64).min(until).saturating_sub((a as u64).max(from))).sum::<u64>() as f32
}

/// Where a key is on the Camelot wheel, and whether it is a minor one.
pub(super) type Place = (i32, bool);
pub(super) fn place(key: &str) -> Option<Place> {
    let n = key.trim_end_matches(['A', 'B']).parse::<i32>().ok().filter(|n| (1..=12).contains(n))?;
    Some((n, key.ends_with('A')))
}

/// How badly two keys go together, from 0 to 1, when the second song plays that many semitones higher.
/// Speed changes the pitch as well, so songs of one key can be out of tune with each other.
pub(super) fn discord(a: Option<Place>, b: Option<Place>, semitones: f32) -> f32 {
    let whole = semitones.round();
    let keys = match (a, b) {
        // A semitone is seven steps on the wheel.
        (Some((a, minor_a)), Some((b, minor_b))) => {
            let steps = (b + 7 * whole as i32 - a).rem_euclid(12);
            match (steps.min(12 - steps), minor_a == minor_b) {
                (0, _) => 0.,
                (1, true) => 0.1,
                (1, false) => 0.35,
                (2, true) => 0.45,
                _ => 1.,
            }
        }
        _ => 0.3,
    };
    (keys + (semitones - whole).abs() * 0.8).min(1.)
}

impl Shape<'_> {
    fn bar(&self, n: usize) -> Bar {
        self.bars.get(n).copied().unwrap_or_default()
    }
    fn level(&self, from: usize, count: usize) -> f32 {
        (from..from + count).map(|n| self.bar(n).level).sum::<f32>() / count.max(1) as f32
    }
    /// How much the music changes with bar `n`.
    fn change(&self, n: usize) -> f32 {
        if n < 2 {
            return 0.;
        }
        let mean = |from: usize, of: fn(&Bar) -> f32| (of(&self.bar(from)) + of(&self.bar(from + 1))) / 2.;
        [|b: &Bar| b.lows, |b: &Bar| b.mids, |b: &Bar| b.level].into_iter().map(|of| (mean(n, of) - mean(n - 2, of)).abs()).sum()
    }
    /// Which bars of `range` begin a phrase, as a remainder of [`PHRASE`]. Parts of a song begin with one.
    /// The second number says how sure that is, up to 1.
    fn phase(&self, range: std::ops::Range<usize>) -> (usize, f32) {
        let mut sums = [0.; PHRASE];
        range.filter(|n| n + 2 <= self.bars.len()).for_each(|n| {
            // Small changes happen everywhere.
            sums[n % PHRASE] += (self.change(n) - 0.25).max(0.)
        });
        let at = (1..PHRASE).fold(0, |best, n| if sums[n] > sums[best] + 0.05 { n } else { best });
        let next = (0..PHRASE).filter(|n| *n != at).map(|n| sums[n]).fold(0., f32::max);
        (at, (0.4 + sums[at] - next).clamp(0.4, 1.))
    }
    /// Whether a line is cut there. Lines begin and end only about when the lyrics say.
    fn sings(&self, at: u64) -> bool {
        self.sung.iter().any(|&(a, b)| a as u64 + 250 < at && at + 250 < b as u64)
    }
    /// What it costs that nobody hears what is between two places.
    fn missed(&self, from: u64, until: u64) -> f32 {
        self.heard(from, until) * LOST + voiced(self.sung, from, until) / 1000. * UNSUNG
    }
    /// Seconds of music between two places, those in quiet parts counting less.
    fn heard(&self, from: u64, until: u64) -> f32 {
        let ends = self.bars.iter().skip(1).map(|b| b.at).chain([self.until]);
        self.bars.iter().zip(ends).map(|(b, end)| {
            end.min(until).saturating_sub(b.at.max(from)) as f32 / 1000. * b.level.min(1.)
        }).sum()
    }
}

/// Where two songs meet: the bars they do it in, and how many of the second go into one of the first.
struct Spot<'a> {
    x: &'a Shape<'a>,
    y: &'a Shape<'a>,
    leave: usize,
    enter: usize,
    count: usize,
    ratio: f32,
}

impl Spot<'_> {
    /// How loud a song is around two of its bars.
    fn around(s: &Shape, from: usize) -> f32 {
        (0..2).flat_map(|n| s.bar(from + n).power).sum::<f32>() / 2.
    }
    fn before(&self) -> f32 {
        Self::around(self.x, self.leave.saturating_sub(2))
    }
    fn after(&self) -> f32 {
        Self::around(self.y, self.enter + (self.count as f32 * self.ratio).round() as usize)
    }
    /// By how many decibels the second song is quieter on its own than the first was.
    fn drop(&self) -> f32 {
        (10. * (self.before().max(1e-4) / self.after().max(1e-4)).log10()).max(0.)
    }
    /// By how many decibels it steps down where the first song stops.
    fn step(&self) -> f32 {
        let last = Self::around(self.x, (self.leave + self.count).saturating_sub(2));
        (10. * (last.max(1e-4) / self.after().max(1e-4)).log10()).max(0.)
    }
    /// By how many decibels it gets quieter in between than it is before and after.
    fn hole(&self, t: &Transition) -> f32 {
        let &Transition { volume, eq, filter, .. } = t;
        let sum = |p: [f32; 3]| p.iter().sum::<f32>();
        let points = self.count * 4;
        // The last bar of a build-up is meant to be empty: that is what the second song drops into.
        let counted = if t.looping == LoopStyle::HalvingEnd { points * 3 / 4 } else { points };
        let heard: Vec<f32> = (0..counted).map(|n| {
            let progress = (n as f32 + 0.5) / points as f32;
            let (mut leaves, enters) = volume.gains(progress, 0.0025);
            if let Some(curve) = &t.volume_out_curve {
                leaves = curve.sample(progress, |_| leaves)
            }
            let mut a = self.x.bar(self.leave + n / 4).power.map(|p| p * leaves * leaves);
            let mut b = self.y.bar(self.enter + (n as f32 / 4. * self.ratio) as usize).power.map(|p| p * enters * enters);
            if let Some(over) = eq.bass(progress) {
                b[0] *= over * over;
                if !matches!(eq, EqBlend::EqSwap | EqBlend::Rise) {
                    a[0] *= (1. - over) * (1. - over)
                }
            }
            for (song, incoming) in [(&mut a, false), (&mut b, true)] {
                if let Some(share) = filter.passes(incoming, progress, [70., 700., 5000.]) {
                    (0..3).for_each(|i| song[i] *= share[i])
                }
            }
            sum(a) + sum(b)
        }).collect();
        let lowest = heard.windows(2).map(|w| (w[0] + w[1]) / 2.).fold(f32::MAX, f32::min);
        (10. * (self.before().min(self.after()).max(1e-4) / lowest.max(1e-6)).log10()).max(0.)
    }
}
/// The first song stays as it is up to the last beats, when the second one gets going.
fn held() -> Curve {
    Curve::from_points(&[(0., 1.), (0.92, 1.), (1., 0.)])
}
/// What such a hole costs. Songs have breaks of a few decibels themselves.
fn sagging(hole: f32) -> f32 {
    (hole - 3.).max(0.) * 0.09 + (hole - 6.).max(0.) * 0.12
}

/// How much of a bar goes without a beat of either song.
fn beatless(a: Bar, b: Bar) -> f32 {
    ((0.6 - a.lows.max(b.lows)) * 4.).clamp(0., 1.)
}
/// What so many seconds without a beat cost. A short breakdown makes the drop, a long one empties the floor.
fn lull(seconds: f32) -> f32 {
    (seconds - 4.).max(0.) * 0.1
}

fn phrased(n: usize, (phase, sure): (usize, f32)) -> f32 {
    sure * match (n + PHRASE - phase) % PHRASE {
        0 => 1.,
        4 => 0.5,
        _ => 0.,
    }
}

/// A way from one song into the other.
#[derive(Clone, Copy)]
struct Way {
    score: f32,
    bars: u8,
    leave: usize,
    enter: usize,
    /// Bars of the second song in one of the first.
    ratio: f32,
}

/// How many transitions back a trick is remembered.
pub const MEMORY: usize = 5;

/// How much less a way is worth after `recent`, the latest first. The same trick again soon is a habit,
/// and so is one simple blend after another. It is never more than what is still a good choice: a way
/// that sounds much better is taken again.
fn worn(t: &Transition, recent: &[Transition]) -> f32 {
    let trick = |t: &Transition| {
        let held = t.volume_out_curve.is_some();
        // Nobody hears that wash as something else.
        let effect = if held && t.effect == FxStyle::ReverbCutEnd { FxStyle::None } else { t.effect };
        (t.volume, t.filter, effect, t.looping, held)
    };
    let plain = |t: &Transition| t.filter == FilterBlend::None && t.effect == FxStyle::None && t.looping == LoopStyle::None && t.volume != VolumeBlend::Cut;
    recent.iter().zip([0.55, 0.3, 0.15, 0.1, 0.08]).map(|(r, cost): (_, f32)| match () {
        _ if trick(r) == trick(t) => cost,
        // Another filter that does the same to the first song sounds much alike, and so do two simple ones.
        _ if plain(r) && plain(t) || r.filter == t.filter && t.filter != FilterBlend::None => cost / 2.,
        _ => 0.,
    }).sum::<f32>().min(0.65)
}

/// `None` when too little is known about the songs. `recent` is how the songs before went over.
pub(super) fn choose(a: &Song, b: &Song, recent: &[Transition]) -> Option<Transition> {
    let (x, y) = (shape(a)?, shape(b)?);
    let phase_a = x.phase(x.bars.len().saturating_sub(48)..x.bars.len());
    let phase_b = y.phase(0..48.min(y.bars.len()));
    // Another speed is another pitch, which is heard going back afterwards. No song slides that far.
    let speed = beatmatchable(a, b).filter(|s| (12. * s.log2()).abs() <= 1.);
    let semitones = speed.map_or(0., |s| 12. * s.log2());
    let discord = discord(place(a.key), place(b.key), semitones);

    // Ways out and in that leave out little, with what they cost. Quiet beginnings and ends may go sooner.
    let ways_in: Vec<(usize, f32)> = y.bars.iter().enumerate()
        .take_while(|(_, bar)| bar.at <= (b.duration_ms * 15 / 100).min(30_000))
        // Not in the silence before it.
        .filter(|(n, _)| y.bars.get(n + 1).is_none_or(|next| next.at > y.from))
        .filter(|(_, bar)| y.heard(y.from, bar.at) <= 12.)
        .map(|(n, bar)| (n, y.missed(y.from, bar.at) + if y.sings(bar.at) { 0.8 } else { 0. })).collect();
    let ways_out = |length: u64| -> Vec<(usize, f32)> {
        let latest = x.until.min(a.duration_ms).saturating_sub(length);
        let earliest = latest.saturating_sub((a.duration_ms / 5).min(45_000));
        x.bars.iter().enumerate().rev()
            .filter(|(_, bar)| (earliest..=latest).contains(&bar.at))
            .filter(|(_, bar)| x.heard(bar.at + length, x.until) <= 16.)
            .map(|(n, bar)| (n, x.missed(bar.at + length, x.until))).collect()
    };

    // Hard changes are for songs that hit hard.
    let drive = x.drive.min(y.drive);
    // Even a soft beat is missed when it stops.
    let beat = (drive / 0.4).min(1.);
    let echoed = recent.first().is_some_and(|t| t.volume == VolumeBlend::EchoOut);
    if speed.is_none() && drive >= 0.35 && !echoed {
        // A song that begins at full strength needs no way in: stop the other on the first beat of a bar
        // and let it echo. Most songs have an intro, which is there to be mixed.
        let two = a.bars_ms(2);
        let out = ways_out(two).into_iter()
            .map(|(n, lost)| {
                let at = x.bar(n).at;
                // It is gone after half a bar, so the rest of those two is missed as well.
                let lost = lost + x.missed(at + two / 4, at + two) + if x.sings(at) { 1.2 } else { 0. };
                (n, phrased(n, phase_a) + x.bar(n).level.min(1.) + x.level(n.saturating_sub(1), 1).min(1.) - lost)
            })
            .fold(None, best);
        let strong = |b: Bar| b.level >= 0.8 && b.lows >= 0.7;
        let into = ways_in.iter().map(|w| w.0).find(|&n| strong(y.bar(n + 1)) && (strong(y.bar(n)) || n == 0 && y.bar(0).level >= 0.5))
            .filter(|&n| y.heard(y.from, y.bar(n).at) < 2.);
        if let (Some((leave, _)), Some(enter)) = (out, into) {
            // The echo is the last of the melody, and rings over the first bars of the other song.
            let over = (two / b.bars_ms(1).max(1)).max(1) as usize;
            let tonal = x.bar(leave).mids * (enter..enter + over).map(|n| y.bar(n).mids).sum::<f32>() / over as f32;
            let rub = 1.3 * discord * tonal;
            if rub <= 0.3 && strong(x.bar(leave)) && x.level(leave.saturating_sub(4), 4) >= 0.8 {
                return Some(Transition {
                    bars: 2,
                    volume: VolumeBlend::EchoOut,
                    eq: EqBlend::None,
                    // Repeats that are neither a blur nor single shots.
                    effect: match b.beat_ms() {
                        ms if ms > 600. => FxStyle::EchoHalfOutEnd,
                        ms if ms > 480. => FxStyle::Echo3QOutEnd,
                        _ => FxStyle::Echo1OutEnd,
                    },
                    beatmatch: Beatmatch::Off,
                    start_ms: [Some(x.bar(leave).at), Some(hit(b, y.bar(enter).at))],
                    ..Default::default()
                });
            }
        }
    }

    let mut options: Vec<u8> = if speed.is_some() { bar_options(a, b).collect() } else { vec![2, 4] };
    // Songs that go together are not rushed. Two bars are over before anybody has noticed.
    if speed.is_some() && discord <= 0.35 && options.contains(&4) && a.bars_ms(2) < 6000 {
        options.retain(|n| *n > 2)
    }
    // What a place is tried with before it is known what will be done there. Without a change of the bass,
    // as that would favor places where the second song gets going right then, and not at the end.
    let plain = if speed.is_some() {
        Transition { volume_out_curve: Some(held()), volume: VolumeBlend::Overlap, eq: EqBlend::None, ..Default::default() }
    } else {
        Transition { volume: VolumeBlend::Smooth, eq: EqBlend::BassCuts, ..Default::default() }
    };
    let ratio = (a.bars_ms(1) as f32 * speed.unwrap_or(1.) / b.bars_ms(1).max(1) as f32).clamp(0.25, 4.);
    // Seconds without a beat right after, and before if it has stopped already when the two meet.
    let around = |leave: usize, enter: usize, end: usize| {
        let run = |bars: &mut dyn Iterator<Item = Bar>| bars.map(|bar| beatless(bar, Bar::default())).take_while(|q| *q > 0.5).sum::<f32>();
        let before = if beatless(x.bar(leave), y.bar(enter)) > 0.5 { run(&mut (0..leave).rev().take(4).map(|n| x.bar(n))) } else { 0. };
        let after = run(&mut (end..y.bars.len()).take(8).map(|n| y.bar(n)));
        (before * a.bars_ms(1) as f32 + after * b.bars_ms(1) as f32) / 1000.
    };
    let mut found: Option<Way> = None;
    for bars in options {
        let count = bars as usize;
        let seconds = a.bars_ms(bars) as f32 / 1000.;
        let there = |k: usize| (k as f32 * ratio) as usize;
        for (leave, lost_a) in ways_out(a.bars_ms(bars)) {
            for &(enter, lost_b) in &ways_in {
                let each = |of: &dyn Fn(Bar, Bar) -> f32| {
                    (0..count).map(|k| of(x.bar(leave + k), y.bar(enter + there(k)))).sum::<f32>() / count as f32
                };
                let half = |k: usize| (k as f32 + 0.5) / count as f32;
                let leads = each(&|a, b| a.lead() * b.lead());
                let voices = each(&|a, b| a.voice.unwrap_or(0.) * b.voice.unwrap_or(0.));
                let tonal = each(&|a, b| a.mids * b.mids);
                let gap = each(&|a, b| (0.6 - a.level.max(b.level)).max(0.));
                // Songs that hit hard do not stop doing so for long, however loud the rest is.
                let lull = beat * lull(each(&beatless) * seconds + around(leave, enter, enter + (count as f32 * ratio).round() as usize));
                // Words that are too quiet to follow: the last of the first song, the first of the second.
                let mumbled = (0..count).map(|k| {
                    let (a, b) = (x.bar(leave + k).voice.unwrap_or(0.), y.bar(enter + there(k)).voice.unwrap_or(0.));
                    a * (2. * half(k) - 1.).max(0.) + b * (1. - 2. * half(k)).max(0.)
                }).sum::<f32>() / count as f32;
                let end = enter + (count as f32 * ratio).round() as usize;
                let rise = (y.level(end, 2) - y.level(end.saturating_sub(2), 2)).max(0.);
                // Long is good as long as nothing gets in the way of the other. How long that lasts is
                // heard in seconds: four bars of a slow song are eight of a fast one.
                let length = match bars {
                    // Beats that do not meet are only heard together for a moment.
                    _ if speed.is_none() => 0.2 * (bars as f32 - 2.) - (seconds - 8.).max(0.) * 0.15 - 0.03 * seconds * each(&|a, b| a.lows * b.lows),
                    2 => -0.3,
                    4 => 0.1,
                    8 => 0.5,
                    _ => 0.6,
                } - (seconds - 24.).max(0.) * 0.03;
                let fight = (0.11 * leads + 0.12 * voices + 0.08 * discord * tonal + 0.06 * mumbled) * seconds;
                let phrases = phrased(leave, phase_a).max(phrased(leave + count, phase_a)) + 0.4 * phrased(enter, phase_b) + 0.6 * phrased(end, phase_b);
                let spot = Spot { x: &x, y: &y, leave, enter, count, ratio };
                let sags = spot.hole(&plain);
                let score = phrases + length + 1.5 * rise - fight - 2. * gap - 3. * lull - sagging(sags) - sagging(spot.drop()) * 0.5 - lost_a - lost_b;
                if found.is_none_or(|f| score > f.score + 1e-4) {
                    found = Some(Way { score, bars, leave, enter, ratio })
                }
            }
        }
    }
    let Way { bars, leave, enter, ratio, .. } = found?;
    let count = bars as usize;
    let end = enter + (count as f32 * ratio).round() as usize;

    let lows: Vec<[f32; 2]> = (0..count).map(|k| [x.bar(leave + k).lows, y.bar(enter + (k as f32 * ratio) as usize).lows]).collect();
    let eq = bass_change(&lows, speed.is_some());
    let there = |k: usize| y.bar(enter + (k as f32 * ratio) as usize);
    let each = |of: &dyn Fn(Bar, Bar) -> f32| (0..count).map(|k| of(x.bar(leave + k), there(k))).sum::<f32>() / count as f32;
    let voice = |b: Bar| b.voice.unwrap_or(0.);
    let half = count / 2;
    let m = Meeting {
        matched: speed.is_some(),
        eq,
        discord,
        seconds: a.bars_ms(bars) as f32 / 1000.,
        leads: each(&|a, b| a.lead() * b.lead()),
        voices: each(&|a, b| voice(a) * voice(b)),
        tonal: each(&|a, b| a.mids * b.mids),
        lows: [each(&|a, _| a.lows), each(&|_, b| b.lows)],
        level: [x.level(leave, count), each(&|_, b| b.level)],
        rise: (y.level(end, 2) - y.level(end.saturating_sub(2), 2)).clamp(0., 0.6),
        fall: (x.bar(leave).level - x.level(leave + half, count - half)).clamp(0., 1.),
        ends_sung: (half..count).map(|k| voice(x.bar(leave + k)) * (1. - voice(there(k)))).sum::<f32>() / (count - half) as f32,
        begins_sung: (0..half).map(|k| voice(there(k)) * (1. - voice(x.bar(leave + k)))).sum::<f32>() / half.max(1) as f32,
        full: (0..half).map(|k| there(k).level).sum::<f32>() / half.max(1) as f32 >= 0.7,
        grows: ((half..count).map(|k| there(k).level).sum::<f32>() / (count - half) as f32 - (0..half).map(|k| there(k).level).sum::<f32>() / half.max(1) as f32) > 0.12,
        holds: ((0..half).map(|k| x.bar(leave + k).lead()).sum::<f32>() / half.max(1) as f32 - (half..count).map(|k| x.bar(leave + k).lead()).sum::<f32>() / (count - half) as f32) > 0.15,
        drive,
        steady: x.drive >= 0.35 && x.bar(leave).lows >= 0.7 && x.bar(leave).lead() < 0.5,
    };
    let mut ways = m.ways();
    let lull = beat * lull(each(&beatless) * m.seconds + around(leave, enter, end));
    // Without lyrics the mids have to tell, and they are only sure where both are full.
    let clash = m.voices.max(1.5 * (m.leads - 0.2)).clamp(0., 1.);
    let spot = Spot { x: &x, y: &y, leave, enter, count, ratio };
    ways.iter_mut().filter(|w| w.0 > f32::MIN).for_each(|(fits, t)| {
        // Thinner and thinner before the second song gets going is what a build-up is.
        let meant = t.looping != LoopStyle::None || t.volume == VolumeBlend::Overlap && matches!(t.filter, FilterBlend::HighPass | FilterBlend::HighPassHalf);
        *fits -= sagging(spot.hole(t)) * if meant && m.rise > 0.3 { 0.4 } else { 1. } + 2.5 * lull;
        // To stop at full level is for a second song that takes over. A quieter one needs the first to go.
        if t.volume_out_curve.is_some() || t.volume == VolumeBlend::Overlap && t.looping == LoopStyle::None {
            *fits -= 0.15 * (spot.step() - 1.).max(0.)
        }
        // Where two voices cannot be kept apart, one of them has to give way: thin, muffled or as a loop.
        let gives_way = t.looping != LoopStyle::None || !matches!(t.filter, FilterBlend::None | FilterBlend::LowPassIn | FilterBlend::HighPassIn);
        *fits += if gives_way { 0.2 } else { -0.25 } * clash;
        // Hats that go on keep the time, a muffled beat is only a weak one.
        if speed.is_some() && matches!(t.filter, FilterBlend::LowPass | FilterBlend::LowPassInLowPass | FilterBlend::HighPassInLowPass) {
            *fits -= 0.25 * beat
        }
    });
    let rub = (1.3 * discord * m.tonal).min(1.);
    // A build-up is worth a place of its own: four bars that get thinner and faster, and end on the bar
    // where the second song gets going.
    if speed.is_some() && drive >= 0.35 && a.bars_ms(4) < 9500 && bar_options(a, b).any(|n| n == 4) {
        let over = (4. * ratio).round() as usize;
        let lost = |list: &[(usize, f32)], n: usize| list.iter().find(|w| w.0 == n).map(|w| w.1);
        let outs = ways_out(a.bars_ms(4));
        let here = lost(&ways_out(a.bars_ms(bars)), leave).unwrap_or(0.) + lost(&ways_in, enter).unwrap_or(0.);
        for &(enter, lost_b) in &ways_in {
            let drop = enter + over;
            let grows = |of: fn(&Bar) -> f32| (of(&y.bar(drop)) + of(&y.bar(drop + 1)) - of(&y.bar(drop - 1)) - of(&y.bar(drop.saturating_sub(2)))) / 2.;
            let kick = grows(|b| b.power.iter().sum()).min(grows(|b| b.lows) * 1.5);
            if over < 2 || kick < 0.35 || y.bar(drop).lows < 0.6 {
                continue;
            }
            for &(leave, lost_a) in &outs {
                // The bar that goes round has its drums. Words in it are chopped up, which is better without.
                let first = x.bar(leave);
                if first.lows < 0.7 || first.level < 0.7 {
                    continue;
                }
                let build = Transition {
                    bars: 4,
                    volume: VolumeBlend::Overlap,
                    eq: EqBlend::BassFadeOut,
                    filter: FilterBlend::HighPass,
                    looping: LoopStyle::HalvingEnd,
                    start_ms: [Some(x.bar(leave).at), Some(y.bar(enter).at)],
                    ..Default::default()
                };
                let hole = Spot { x: &x, y: &y, leave, enter, count: 4, ratio }.hole(&build);
                // More than that is no tension, but a pause.
                if hole > 9. {
                    continue;
                }
                let fits = 0.89 + 0.8 * kick.min(1.) + 0.15 * phrased(leave, phase_a).max(phrased(leave + 4, phase_a))
                    - 0.4 * rub - 0.4 * sagging(hole) - 0.25 * first.voice.unwrap_or(0.) - (lost_a + lost_b - here).clamp(0., 1.);
                ways.push((fits, build))
            }
        }
    }
    ways.iter_mut().for_each(|w| w.0 -= worn(&w.1, recent));
    let (_, way) = ways.into_iter().reduce(|best, way| if way.0 > best.0 + 1e-4 { way } else { best })?;
    let placed = way.start_ms[0].is_some();
    Some(Transition {
        bars: if placed { way.bars } else { bars },
        start_ms: if placed { way.start_ms } else { [Some(x.bar(leave).at), Some(y.bar(enter).at)] },
        beatmatch: if speed.is_some() { Beatmatch::Auto } else { Beatmatch::Off },
        ..way
    })
}

/// How the bass goes over from one song to the other, by how much of it both have in each bar.
fn bass_change(lows: &[[f32; 2]], matched: bool) -> EqBlend {
    let count = lows.len().max(1) as f32;
    let both = lows.iter().map(|[a, b]| a * b).sum::<f32>() / count;
    if both < 0.08 {
        // They never meet, so nothing has to give way.
        return EqBlend::None;
    }
    // It changes over where the least of it is missed, in the middle if that is as good.
    let kept = |at: f32| lows.iter().enumerate().map(|(k, [a, b])| if (k as f32) < at * count { a } else { b }).sum::<f32>() / count;
    let (early, middle, late) = (kept(0.25), kept(0.5) + 0.06, kept(0.75));
    // Two strong ones change at once. A soft one can go slowly without a mess.
    let soft = both < 0.5;
    let half = lows.len() / 2;
    let mean = |part: &[[f32; 2]], song: usize| part.iter().map(|l| l[song]).sum::<f32>() / part.len().max(1) as f32;
    let (first, second) = lows.split_at(half);
    let moves = (mean(first, 0) - mean(second, 0)).max(mean(second, 1) - mean(first, 1)) > 0.15;
    if early > middle && early > late {
        if soft { EqBlend::StartFadeOut } else { EqBlend::BassSwapAtStart }
    } else if soft && moves {
        // One dies away or the other grows, and the change follows that.
        EqBlend::BassFadeOut
    } else if late > middle {
        EqBlend::BassSwapAtEnd
    } else if soft {
        EqBlend::NoBass
    } else if matched {
        EqBlend::BassSwap
    } else {
        EqBlend::BassCuts
    }
}

/// What is heard where two songs meet, from 0 to about 1.
struct Meeting {
    matched: bool,
    /// Where the bass changes over best.
    eq: EqBlend,
    discord: f32,
    seconds: f32,
    /// Two voices or melodies at once.
    leads: f32,
    /// Two voices, for certain.
    voices: f32,
    tonal: f32,
    lows: [f32; 2],
    level: [f32; 2],
    /// How much the second song grows right after.
    rise: f32,
    /// How much the first song dies away meanwhile.
    fall: f32,
    /// Only the first song sings in the second half, or only the second in the first half.
    ends_sung: f32,
    begins_sung: f32,
    /// The second song begins at full strength.
    full: bool,
    /// The second song grows while both are heard.
    grows: bool,
    /// The first song has something to say in the first half, and less after it.
    holds: bool,
    /// How hard the softer of the two hits, see [`Shape::drive`].
    drive: f32,
    /// The first song has a bar here that can go round: drums, and nobody singing.
    steady: bool,
}

impl Meeting {
    /// What a DJ could do here, and how well each of it fits. The first of equals wins.
    fn ways(&self) -> Vec<(f32, Transition)> {
        use {EqBlend as E, FilterBlend as F, FxStyle as X, LoopStyle as L, VolumeBlend as V};
        let way = |fits: f32, volume, eq, filter, effect, looping| (fits, Transition { volume, eq, filter, effect, looping, ..Default::default() });
        let &Self { eq, leads, voices, tonal, rise, fall, ends_sung, begins_sung, .. } = self;
        // Keys only clash where there is something to clash.
        let rub = (1.3 * self.discord * tonal).min(1.);
        // Where nothing hits, a show is out of place.
        let soft = (1. - self.drive / 0.5).max(0.);
        let calm = ((1. - self.lows[0]).max(0.) * (1. - self.lows[1]).max(0.)).max(0.6 * soft);
        let quieter = (self.level[0] - self.level[1]).max(0.);
        let never = f32::MIN;
        // First words have to be understood, so nothing covers them.
        let covered = begins_sung < 0.3;
        // The second song from below, which leaves the front to the words of the first.
        let beneath = if self.full && covered { F::LowPassIn } else { F::None };
        // The second song from above, where there is room next to a full one.
        let above = if self.full && covered && leads > 0.3 { F::HighPassIn } else { F::None };
        // The first one goes under. The second opens up meanwhile, or stays out of its way.
        let sinks = match () {
            _ if !covered => F::LowPass,
            _ if self.grows || rise > 0.15 && !self.full => F::LowPassInLowPass,
            _ if self.full && rub > 0.3 => F::HighPassInLowPass,
            _ => F::LowPass,
        };
        // The first one gets thin, but not before it is done. Where they rub, the second begins below it.
        let thins = match () {
            _ if self.holds => F::HighPassHalf,
            _ if self.full && covered && rub > 0.3 => F::LowPassInHighPass,
            _ => F::HighPass,
        };
        // Both are thin until the second one gets going.
        let builds = if rise > 0.35 && covered { F::HighPassInHighPass } else { F::HighPass };
        let mut ways = vec![
            // The last words stay in front, and end with the song.
            way(0.35 + ends_sung - 0.4 * voices - 0.5 * rub, V::FadeInCutOut, if self.matched { E::BassSwapAtEnd } else { E::BassCuts }, beneath, X::None, L::None),
            // The first words come over what is left of the other.
            way(0.35 + begins_sung - 0.4 * voices - 0.5 * rub, V::CutInFadeOut, E::BassSwapAtStart, F::LowPass, X::None, L::None),
            // No drums on either side: one floats into the other.
            way(0.2 + 0.8 * calm - 0.4 * rub, V::Smooth, eq, F::None, X::ReverbOutCentre, L::None),
            // From full to quiet: the first one goes under.
            way(0.3 + 0.9 * quieter - 0.5 * rise, V::Smooth, eq, sinks, X::None, L::None),
        ];
        if self.matched {
            // The intro of the second one runs along under a first one that does not give way before the drop.
            let (fits, mut hold) = way(if self.full { never } else { 0.55 + 1.3 * rise - 0.5 * rub - 0.4 * leads - 0.3 * voices }, V::Overlap, if eq == E::None { eq } else { E::BassSwapAtEnd }, F::None, X::None, L::None);
            hold.volume_out_curve = Some(held());
            ways.push((fits, hold));
            if rise > 0.25 && !self.full {
                // The first one loses its body, which leaves room for the drop. Or it drowns in a wash that
                // stops with it, which is hardly heard next to drums.
                ways.push((fits + 0.08 - 0.3 * soft, Transition { filter: F::HighPassHalf, ..hold }));
                ways.push((fits - 0.1 - 0.2 * ends_sung, Transition { effect: X::ReverbCutEnd, ..hold }))
            }
            ways.extend([
                // The long blend, both at full level.
                way(1. - 1.5 * rub - 0.8 * leads - 0.4 * voices, V::Overlap, eq, above, X::None, L::None),
                // Too much going on for that, so the bands change over one by one.
                way(0.75 - rub - 0.3 * leads - 0.4 * voices, V::Overlap, E::EqSwap, F::None, X::None, L::None),
                // Thinned out, so that the harmonies do not rub.
                way(0.35 + 0.35 * rub + 0.1 * tonal, V::Smooth, eq, thins, X::None, L::None),
                // One gives way downwards while the other opens up.
                way(if covered { 0.3 + 0.35 * rub + 0.5 * quieter } else { never }, V::Smooth, eq, F::HighPassInLowPass, X::None, L::None),
                // The tension rises until the second one gets going.
                way(0.4 + 1.2 * rise - 0.4 * rub - 0.4 * leads - 0.4 * soft, V::Overlap, eq, builds, X::None, L::None),
                // The same with a bar that goes round, faster and faster.
                way(if self.steady && rise > 0.3 && self.seconds < 9. { 0.75 + 1.2 * rise - 0.4 * rub } else { never }, V::Overlap, eq, F::HighPass, X::None, L::HalvingEnd),
                // In two bars there is only time for a beat of it.
                way(if self.steady && rise > 0.3 && self.seconds < 5. { 0.8 + 1.2 * rise - 0.4 * rub } else { never }, V::Overlap, eq, F::HighPass, X::None, L::OneBeat),
                // Half a bar pushes on, where the second one is there already.
                way(if self.steady && self.full && self.drive >= 0.6 && self.seconds < 9. { 0.75 + 0.5 * fall - 0.2 * rub } else { never }, V::FadeInFastOut, eq, builds, X::None, L::TwoBeat),
                // An end that dies away too soon is held by its last good bar.
                way(if self.steady && fall > 0.25 && self.seconds < 18. { 0.6 + fall - 0.6 * rub } else { never }, V::Smooth, eq, F::None, X::None, L::FourBeat),
            ])
        } else {
            let full = if self.level[0] > 0.6 { 0. } else { -0.4 };
            ways.extend([
                // The second one takes over at once, over what is left of the first without its drums.
                way(0.85 + full - rub - 0.3 * leads - 0.5 * soft, V::CutInFadeOut, E::BassSwapAtStart, if self.holds { F::HighPassHalf } else { F::HighPass }, X::None, L::None),
                // The first one drowns.
                way(0.4 + full + 0.3 * rub + 0.2 * tonal, V::Smooth, eq, sinks, X::ReverbOutEnd, L::None),
                // Noise carries over to where the second one gets going.
                way(0.35 + full + 0.5 * rise - 0.4 * soft, V::FadeInFastOut, eq, F::NoiseOutEnd, X::None, L::None),
                // An end that is one already is left alone.
                way(0.3 + fall.max(1. - self.level[0].min(1.)) * 0.65, V::Smooth, eq, F::None, X::None, L::None),
            ])
        }
        ways
    }
}

/// Where the first beat in the bar at `at` is really heard. Files often begin a moment before it.
fn hit(song: &Song, at: u64) -> u64 {
    let Some(wave) = song.grid.map(|g| &g.wave) else { return at };
    let place = |ms: u64| (ms * wave.len() as u64 / song.duration_ms.max(1)) as usize;
    let bar = &wave[place(at).min(wave.len())..place(at + song.bars_ms(1)).min(wave.len())];
    let loud = |s: &[u8; 3]| s[0].max(s[1]);
    let peak = bar.iter().map(loud).max().unwrap_or(0);
    let first = bar.iter().position(|s| loud(s) as f32 >= peak as f32 * 0.4).unwrap_or(0);
    let after = first as u64 * song.duration_ms / wave.len().max(1) as u64;
    // Less than that is what the beats are off by anyway.
    if after < 60 { at } else { at + after - 10 }
}

fn best(found: Option<(usize, f32)>, next: (usize, f32)) -> Option<(usize, f32)> {
    found.filter(|f| f.1 + 1e-4 >= next.1).or(Some(next))
}

#[cfg(test)]
mod tests {
    use super::super::{Grid, plan};
    use super::*;

    /// A song of parts: how many bars, and how loud its lows and mids are there.
    fn grid(bpm: f32, parts: &[(usize, u8, u8)]) -> (Grid, u64) {
        let bars: Vec<(u8, u8)> = parts.iter().flat_map(|p| std::iter::repeat_n((p.1, p.2), p.0)).collect();
        let bar = 240_000. / bpm;
        let beats = (0..bars.len() * 4).map(|n| ((n as f32 * bar / 4.) as u32, n % 4 == 0)).collect();
        let wave = bars.iter().flat_map(|&(l, m)| (0..20).map(move |n| [if n % 5 < 2 { l } else { l / 2 }, m, m / 2])).collect();
        (Grid { beats, wave, sung: None }, (bars.len() as f32 * bar) as u64)
    }
    fn song<'a>((grid, duration_ms): &'a (Grid, u64), bpm: f32, key: &'a str) -> Song<'a> {
        Song { duration_ms: *duration_ms, bpm, key, grid: Some(grid) }
    }
    fn bar_of(ms: u64, bpm: f32) -> f32 {
        ms as f32 * bpm / 240_000.
    }

    #[test]
    fn drums_at_the_end_go_under_drums_at_the_beginning() {
        let a = grid(124., &[(64, 200, 200), (16, 200, 20)]);
        let b = grid(124., &[(16, 200, 20), (64, 200, 200)]);
        let t = choose(&song(&a, 124., "8A"), &song(&b, 124., "9A"), &[]).unwrap();
        assert_eq!((t.bars, t.volume, t.eq), (16, VolumeBlend::Overlap, EqBlend::BassSwapAtEnd));
        assert_eq!(t.start_ms.map(|ms| bar_of(ms.unwrap(), 124.).round()), [64., 0.]);
    }

    #[test]
    fn the_second_song_gets_going_when_the_first_is_gone() {
        let a = grid(124., &[(80, 200, 200)]);
        let b = grid(124., &[(12, 20, 60), (64, 200, 200)]);
        let (a, b) = (song(&a, 124., "8A"), song(&b, 124., "8A"));
        let ends = |t: &Transition| bar_of(t.start_ms[1].unwrap(), 124.).round() + t.bars as f32;
        let build = choose(&a, &b, &[]).unwrap();
        assert_eq!((ends(&build), build.looping), (12., LoopStyle::HalvingEnd));
        // The next time, the first one just stays until then.
        let t = choose(&a, &b, &[build]).unwrap();
        assert_eq!((ends(&t), t.eq, t.filter, t.volume_out_curve.is_some()), (12., EqBlend::BassSwapAtEnd, FilterBlend::None, true), "{t:?}");
    }

    #[test]
    fn songs_in_other_tempos_meet_on_one_beat() {
        let a = grid(139., &[(8, 60, 60), (72, 200, 200)]);
        let b = grid(115., &[(4, 20, 30), (64, 200, 200)]);
        let (a, b) = (song(&a, 139., "7A"), song(&b, 115., "7A"));
        let t = plan(&a, &b, None).unwrap();
        assert_eq!((t.volume, t.bars, t.speed, t.echo_cut), (VolumeBlend::EchoOut, 0, 1., false));
        assert!(t.echo_ms > 0);
        assert!((bar_of(t.leave_ms, 139.).fract() + 0.01).fract() < 0.02 && bar_of(t.enter_ms, 115.).round() == 4., "{t:?}");
        // Into a quiet song there is no beat to begin on.
        let calm = grid(115., &[(24, 15, 50), (48, 200, 200)]);
        let t = plan(&a, &song(&calm, 115., "7A"), None).unwrap();
        assert_eq!((t.echo_ms, t.filter), (0, FilterBlend::LowPass), "{t:?}");
    }

    #[test]
    fn clashing_keys_are_heard_together_shortly() {
        let a = grid(124., &[(80, 200, 200)]);
        let t = choose(&song(&a, 124., "8A"), &song(&a, 124., "3A"), &[]).unwrap();
        assert_eq!((t.bars <= 4, t.volume, t.filter), (true, VolumeBlend::Smooth, FilterBlend::LowPassInHighPass));
        // Four bars of a slow song would be 15 seconds.
        let slow = grid(66., &[(48, 200, 200)]);
        assert_eq!(choose(&song(&slow, 66., "8A"), &song(&slow, 66., "3A"), &[]).unwrap().bars, 2);
    }

    #[test]
    fn speed_puts_a_song_into_another_key() {
        let discord = |a, b, semitones| super::discord(place(a), place(b), semitones);
        assert_eq!(discord("8A", "8A", 0.), 0.);
        assert!(discord("8A", "8A", 1.) > 0.9, "a semitone higher");
        assert!(discord("8A", "1A", 1.) < 0.01, "and one that this puts right");
        assert!(discord("8A", "8A", 0.4) > 0.3 && discord("8A", "8A", -0.4) > 0.3);
        assert!(discord("12A", "1A", 0.) < 0.2 && discord("", "1A", 0.) < 0.5);
        // Too far to slide there.
        let (a, b) = (grid(120., &[(80, 200, 200)]), grid(113., &[(80, 200, 200)]));
        let t = plan(&song(&a, 120., "8A"), &song(&b, 113., "8A"), None).unwrap();
        assert_eq!((t.bars, t.speed), (0, 1.));
    }

    #[test]
    fn other_tempos_have_more_than_one_way() {
        let a = grid(115., &[(80, 200, 200)]);
        let way = |parts: &[(usize, u8, u8)], key: &'static str| {
            let b = grid(140., parts);
            let t = plan(&song(&a, 115., "12A"), &song(&b, 140., key), None).unwrap();
            assert!(t.length_ms <= 8_500 && t.speed == 1., "{t:?}");
            (t.volume, t.filter, t.reverb_amount > 0.)
        };
        let (cold, intro) = ([(80, 200, 200)], [(8, 120, 160), (72, 200, 200)]);
        assert_eq!(way(&cold, "12A"), (VolumeBlend::EchoOut, FilterBlend::None, false));
        // Its echo would be out of tune with the other song.
        assert_eq!(way(&cold, "4A"), (VolumeBlend::Smooth, FilterBlend::HighPassInLowPass, true));
        assert_eq!(way(&intro, "4A"), (VolumeBlend::Smooth, FilterBlend::HighPassInLowPass, true));
        assert_eq!(way(&intro, "12A"), (VolumeBlend::CutInFadeOut, FilterBlend::HighPass, false));
        // Half a second of nothing before the first beat.
        let mut late = grid(140., &cold);
        late.0.wave[..5].fill([0; 3]);
        let t = choose(&song(&a, 115., "12A"), &song(&late, 140., "12A"), &[]).unwrap();
        assert!((380..440).contains(&t.start_ms[1].unwrap()), "{t:?}");
    }

    #[test]
    fn an_echo_fits_the_song_it_is_heard_over() {
        let (a, b) = (grid(108., &[(80, 200, 200)]), grid(150., &[(1, 200, 90), (80, 200, 200)]));
        let to = |key: &'static str| plan(&song(&a, 108., "6A"), &song(&b, 150., key), None).unwrap();
        // Two steps away: no echo of the melody.
        let t = to("8A");
        assert_eq!((t.volume, t.filter, t.echo_ms, t.reverb_amount > 0.), (VolumeBlend::Smooth, FilterBlend::LowPassInLowPass, 0, true), "{t:?}");
        // In tune, it repeats on the beats of the second song.
        let t = to("6A");
        assert_eq!((t.volume, t.echo_ms), (VolumeBlend::EchoOut, 400));
    }

    #[test]
    fn what_is_heard_decides_what_is_done() {
        let plain = || Meeting {
            matched: true, eq: EqBlend::BassSwap, discord: 0., seconds: 16., leads: 0.2, voices: 0., tonal: 0.3, lows: [1.; 2], level: [1.; 2],
            rise: 0., fall: 0., ends_sung: 0., begins_sung: 0., full: false, grows: false, holds: false, drive: 1., steady: false,
        };
        let of = |m: Meeting| {
            let t = m.ways().into_iter().reduce(|a, b| if b.0 > a.0 + 1e-4 { b } else { a }).unwrap().1;
            (t.volume, t.eq, t.filter, t.effect, t.looping)
        };
        let matched = [
            of(plain()),
            of(Meeting { leads: 1., tonal: 1., ..plain() }),
            of(Meeting { discord: 1., tonal: 1., ..plain() }),
            of(Meeting { rise: 0.5, ..plain() }),
            of(Meeting { rise: 0.5, steady: true, seconds: 8., ..plain() }),
            of(Meeting { rise: 0.5, steady: true, seconds: 4., ..plain() }),
            of(Meeting { leads: 0.5, full: true, steady: true, seconds: 8., ..plain() }),
            of(Meeting { fall: 0.7, steady: true, ..plain() }),
            of(Meeting { ends_sung: 1., leads: 0.4, ..plain() }),
            of(Meeting { begins_sung: 1., leads: 0.4, ..plain() }),
            of(Meeting { lows: [0.1; 2], discord: 0.3, ..plain() }),
        ];
        let free = || Meeting { matched: false, seconds: 6., ..plain() };
        let other = [
            of(free()),
            of(Meeting { discord: 1., tonal: 0.8, ..free() }),
            of(Meeting { rise: 0.6, discord: 0.5, ..free() }),
            of(Meeting { level: [0.2, 0.9], ..free() }),
            of(Meeting { level: [1., 0.2], discord: 0.5, ..free() }),
            of(Meeting { ends_sung: 1., ..free() }),
        ];
        for set in [&matched[..], &other[..]] {
            for (i, a) in set.iter().enumerate() {
                assert!(!set[..i].contains(a), "{i}: {a:?} twice");
            }
        }
    }

    #[test]
    fn soft_songs_get_no_show() {
        let hard = grid(115., &[(80, 200, 200)]);
        let mut soft = grid(115., &[(80, 200, 200)]);
        soft.0.wave.iter_mut().for_each(|w| w[0] = 180);
        let drive = |g: &(Grid, u64)| shape(&song(g, 115., "8A")).unwrap().drive;
        assert!(drive(&hard) > 0.7 && drive(&soft) < 0.1, "{} {}", drive(&hard), drive(&soft));
        let of = |g: &(Grid, u64)| choose(&song(g, 115., "8A"), &Song { bpm: 150., ..song(g, 115., "8A") }, &[]).unwrap();
        assert_eq!(of(&hard).volume, VolumeBlend::EchoOut);
        let t = of(&soft);
        assert_eq!((t.volume, t.looping), (VolumeBlend::Smooth, LoopStyle::None), "{t:?}");
    }

    #[test]
    fn songs_that_go_together_take_their_time() {
        for bpm in [100., 124.] {
            let (mut a, b) = (grid(bpm, &[(80, 200, 200)]), grid(bpm, &[(80, 200, 200)]));
            assert!(choose(&song(&a, bpm, "10A"), &song(&b, bpm, "10B"), &[]).unwrap().bars >= 4);
            // Even when the first one is sung to its end.
            a.0.sung = Some(vec![(0, a.1 as u32)]);
            assert!(choose(&song(&a, bpm, "10A"), &song(&b, bpm, "10B"), &[]).unwrap().bars >= 4);
        }
    }

    #[test]
    fn a_breakdown_may_be_short() {
        let bar = |lows| Bar { lows, ..Default::default() };
        assert_eq!((beatless(bar(0.9), bar(0.)), beatless(bar(0.), bar(0.9)), beatless(bar(0.1), bar(0.2))), (0., 0., 1.));
        // Two bars at 120 beats a minute, and four or eight.
        assert_eq!(lull(4.), 0.);
        assert!(lull(8.) > 0.3 && lull(16.) > 2. * lull(8.));
    }

    #[test]
    fn nothing_is_cut_to() {
        // Not even where the second song drops in, whatever the tempo and what came before.
        let b = grid(100., &[(8, 20, 60), (64, 200, 200)]);
        for (bpm, end) in [(128., 200), (100., 200), (100., 20)] {
            let a = grid(bpm, &[(76, 200, 200), (4, end, 200)]);
            let mut recent = Vec::new();
            for _ in 0..8 {
                let t = choose(&song(&a, bpm, "8A"), &song(&b, 100., "3A"), &recent).unwrap();
                assert_ne!(t.volume, VolumeBlend::Cut, "{t:?}");
                recent.insert(0, t);
                recent.truncate(MEMORY);
            }
        }
    }

    #[test]
    fn a_trick_is_not_repeated() {
        let (a, b) = (grid(115., &[(80, 200, 200)]), grid(140., &[(80, 200, 200)]));
        let (a, b) = (song(&a, 115., "12A"), song(&b, 140., "12A"));
        let first = choose(&a, &b, &[]).unwrap();
        let second = choose(&a, &b, &[first]).unwrap();
        let third = choose(&a, &b, &[second, first]).unwrap();
        let trick = |t: &Transition| (t.volume, t.filter, t.effect, t.looping);
        assert!(trick(&first) != trick(&second) && trick(&second) != trick(&third), "{first:?} {second:?} {third:?}");
        assert_eq!(choose(&a, &b, &[first]), Some(second), "the same every time");
    }

    /// The tempos, keys and levels of a pair that somebody liked just like this.
    #[test]
    fn drums_build_up_to_a_drop() {
        let a = grid(122., &[(3, 120, 60), (37, 200, 170), (3, 130, 110), (4, 30, 30)]);
        let b = grid(116., &[(6, 40, 110), (66, 200, 170)]);
        let t = choose(&song(&a, 122., "1A"), &song(&b, 116., "6B"), &[]).unwrap();
        assert_eq!((t.bars, t.volume, t.filter, t.looping), (4, VolumeBlend::Overlap, FilterBlend::HighPass, LoopStyle::HalvingEnd), "{t:?}");
        assert_eq!(t.eq, EqBlend::BassFadeOut);
        assert_eq!(bar_of(t.start_ms[1].unwrap(), 116.).round(), 2., "it ends where the second one gets going");
        // Wherever the first one sings, unless the quiet end is sung as well: then it is left to finish.
        let mut a = grid(122., &[(3, 120, 60), (37, 200, 170), (3, 130, 110), (4, 30, 30)]);
        let bar = 240_000. / 122.;
        for until in [20., 30., 34., 36., 38., 40., 43.] {
            a.0.sung = Some((0..47).map(|n| n as f32).filter(|n| *n < until).map(|n| ((n * bar) as u32, ((n + 0.9) * bar) as u32)).collect());
            let t = choose(&song(&a, 122., "1A"), &song(&b, 116., "6B"), &[]).unwrap();
            assert_eq!((t.bars, t.looping), (4, LoopStyle::HalvingEnd), "sung to bar {until}: {t:?}");
        }
    }

    #[test]
    fn nothing_covers_the_first_words() {
        let mut m = Meeting {
            matched: false, eq: EqBlend::BassCuts, discord: 1., seconds: 6., leads: 0.6, voices: 0., tonal: 0.8, lows: [1.; 2], level: [1.; 2],
            rise: 0.5, fall: 0., ends_sung: 0.5, begins_sung: 0., full: true, grows: true, holds: false, drive: 1., steady: true,
        };
        let covers = |m: &Meeting| m.ways().iter().any(|w| w.0 > f32::MIN && w.1.filter.cutoff(true, 0.5).is_some());
        assert!(covers(&m));
        m.begins_sung = 0.5;
        assert!(!covers(&m));
        m.matched = true;
        assert!(!covers(&m));
    }

    #[test]
    fn the_bass_changes_over_as_it_is_played() {
        let eq = |a: [f32; 4], b: [f32; 4], matched| bass_change(&[0, 1, 2, 3].map(|k| [a[k], b[k]]), matched);
        let (full, soft) = ([1.; 4], [0.4; 4]);
        for (a, b, matched, wanted) in [
            (full, full, true, EqBlend::BassSwap),
            (full, full, false, EqBlend::BassCuts),
            (full, [0.; 4], true, EqBlend::None),
            ([0.05; 4], full, false, EqBlend::None),
            (soft, soft, true, EqBlend::NoBass),
            (soft, full, true, EqBlend::StartFadeOut),
            ([0.7; 4], full, true, EqBlend::BassSwapAtStart),
            (full, [0.7; 4], true, EqBlend::BassSwapAtEnd),
            ([0.8, 0.6, 0.4, 0.2], [0.4; 4], true, EqBlend::BassFadeOut),
        ] {
            assert_eq!(eq(a, b, matched), wanted, "{a:?} {b:?}");
        }
    }

    /// Songs of every kind in every order: no single way may be the answer to most of them.
    #[test]
    fn different_songs_get_different_ways() {
        let mut seed = 7u32;
        let mut below = |n: u32| { seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (seed >> 12) % n };
        let songs: Vec<_> = (0..45).map(|_| {
            let bpm = 70. + below(90) as f32;
            let full = (150 + below(80) as u8, 130 + below(90) as u8);
            let part = |n: u32| match n { 0 => (15, 90), 1 => (full.0, 30), 2 => (90, 110), 3 => (40, 50), _ => full };
            let mut parts = Vec::new();
            let (first, last) = (part(below(6)), part(below(7)));
            parts.push((4 + 4 * below(3) as usize, first.0, first.1));
            for _ in 0..4 {
                parts.push((16, full.0, full.1));
                let p = part(below(5));
                parts.push((8, p.0, p.1));
            }
            parts.push((4 + 4 * below(3) as usize, last.0, last.1));
            let mut song = grid(bpm, &parts);
            if below(4) > 0 {
                // Lines of two bars with short pauses, from the first full part to near the end.
                let bar = 240_000. / bpm;
                let bars = song.1 as f32 / bar;
                let end = bars - below(14) as f32;
                let mut at = below(12) as f32;
                let mut sung = Vec::new();
                while at < end { sung.push(((at * bar) as u32, ((at + 1.6) * bar) as u32)); at += 2. }
                song.0.sung = Some(sung);
            }
            (song, bpm, format!("{}{}", 1 + below(12), ["A", "B"][below(2) as usize]))
        }).collect();
        let mut eqs = std::collections::HashMap::<String, usize>::new();
        let (mut filters, mut volumes, mut loops) = (eqs.clone(), eqs.clone(), eqs.clone());
        for matched in [true, false] {
            let mut found = std::collections::HashMap::<String, usize>::new();
            for (a, x, i) in &songs {
                for (b, y, j) in &songs {
                    let (a, b) = (song(a, *x, i), song(b, *y, j));
                    if let Some((blend, t)) = super::super::planned(&a, &b, None, &[]) {
                        if (blend.bars > 0) == matched {
                            assert!(blend.length_ms <= 35_000);
                            *eqs.entry(format!("{:?}", t.eq)).or_default() += 1;
                            *volumes.entry(format!("{:?}", t.volume)).or_default() += 1;
                            *loops.entry(format!("{:?}", t.looping)).or_default() += 1;
                            *filters.entry(format!("{:?}", t.filter)).or_default() += 1;
                            *found.entry(format!("{:?} {:?} {:?} {:?} {}", t.volume, t.filter, t.effect, t.looping, t.volume_out_curve.is_some())).or_default() += 1
                        }
                    }
                }
            }
            let all: usize = found.values().sum();
            let mut found: Vec<_> = found.into_iter().collect();
            found.sort_by_key(|f| std::cmp::Reverse(f.1));
            assert!(found.len() >= 6 && found[0].1 * 100 / all < 60, "{found:?}");
        }
        // Played one after the other, with and without a memory.
        let repeats = |memory: bool| {
            let mut recent: Vec<Transition> = Vec::new();
            let mut same = 0;
            for n in 0..600 {
                let ((a, x, i), (b, y, j)) = (&songs[n * 7 % 45], &songs[(n * 7 + 7 + n / 45) % 45]);
                let Some(t) = choose(&song(a, *x, i), &song(b, *y, j), if memory { &recent } else { &[] }) else { continue };
                same += recent.first().is_some_and(|r| (r.volume, r.filter, r.effect, r.looping) == (t.volume, t.filter, t.effect, t.looping)) as usize;
                recent.insert(0, t);
                recent.truncate(MEMORY)
            }
            same
        };
        let (without, with) = (repeats(false), repeats(true));
        println!("repeats of 600: {without} -> {with}");
        assert!(with * 3 < without * 2, "{without} -> {with}");
        println!("{eqs:?}\n{volumes:?}\n{loops:?}");
        assert!(volumes.len() >= 6 && loops.len() >= 2, "{volumes:?} {loops:?}");
        println!("{filters:?}");
        let all: usize = eqs.values().sum();
        assert!(filters.len() >= 9 && filters.iter().all(|(f, n)| f == "None" || n * 100 / all < 45), "{filters:?}");
        assert!(eqs.len() >= 7 && eqs.values().all(|n| n * 100 / all < 45), "{eqs:?}");
    }

    #[test]
    fn two_voices_do_not_meet() {
        let bar = 240_000. / 120.;
        let sing = |song: &mut (Grid, u64), from: f32, until: f32| song.0.sung = Some(vec![((from * bar) as u32, (until * bar) as u32)]);
        let (mut a, mut b) = (grid(120., &[(80, 200, 200)]), grid(120., &[(80, 200, 200)]));
        sing(&mut a, 8., 72.);
        sing(&mut b, 8., 70.);
        let t = choose(&song(&a, 120., "8A"), &song(&b, 120., "8A"), &[]).unwrap();
        let [leave, enter] = t.start_ms.map(|ms| bar_of(ms.unwrap(), 120.).round());
        assert_eq!((t.bars, leave, enter, t.volume), (8, 72., 0., VolumeBlend::Overlap), "after the last line, before the first");
        // Both sing where they meet.
        sing(&mut a, 8., 80.);
        sing(&mut b, 0., 70.);
        let t = choose(&song(&a, 120., "8A"), &song(&b, 120., "8A"), &[]).unwrap();
        assert!(t.bars <= 4 && t.volume == VolumeBlend::Smooth, "{t:?}");
    }

    #[test]
    fn a_line_is_sung_to_its_end() {
        let (mut a, b) = (grid(139., &[(80, 200, 200)]), grid(110., &[(80, 200, 200)]));
        let bar = 240_000. / 139.;
        // The last line goes on two bars into the last phrase.
        a.0.sung = Some(vec![((68. * bar) as u32, (74. * bar) as u32)]);
        let t = choose(&song(&a, 139., "8A"), &song(&b, 110., "8A"), &[]).unwrap();
        assert_eq!(t.volume, VolumeBlend::EchoOut);
        assert!(bar_of(t.start_ms[0].unwrap(), 139.) > 73.9, "{t:?}");
    }

    #[test]
    fn silence_is_left_out_and_music_is_not() {
        let quiet = grid(124., &[(4, 0, 0), (76, 200, 200), (8, 0, 0)]);
        let t = plan(&song(&quiet, 124., "8A"), &song(&quiet, 124., "8A"), None).unwrap();
        let end = bar_of(t.leave_ms + t.length_ms, 124.);
        assert!((71. ..=80.1).contains(&end) && (3.9..9.).contains(&bar_of(t.enter_ms, 124.)), "{t:?}");
    }

    #[test]
    fn every_kind_of_pair_stays_inside_both_songs() {
        for (x, y) in [(60., 180.), (87., 139.), (174., 87.), (87., 174.), (124., 118.), (140., 70.)] {
            for parts in [&[(20, 200, 200)][..], &[(3, 0, 0), (40, 255, 9), (9, 1, 255)], &[(200, 90, 90)], &[(17, 0, 0)]] {
                let (a, b) = (grid(x, parts), grid(y, parts));
                let Some(t) = plan(&song(&a, x, "1A"), &song(&b, y, "2B"), None) else { continue };
                assert!(t.leave_ms + t.length_ms <= a.1 && t.enter_ms + t.length_ms * 9 / 10 <= b.1, "{x} {y} {t:?}");
            }
        }
    }
}
