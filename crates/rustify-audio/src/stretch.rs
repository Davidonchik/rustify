//! Faster or slower speech at its own pitch, by overlapping similar pieces of it (WSOLA).

/// How far apart the pieces are, and as long they fade into each other.
const HOP_SECS: f64 = 0.016;
/// How far a piece may move for a better fit. More than half a period of the lowest voice.
const REACH_SECS: f64 = 0.009;
/// Frames skipped while looking roughly for the best fit.
const STRIDE: usize = 4;

/// Takes audio at the speed of the decoder and gives it back at `speed`.
pub(crate) struct Stretch {
    channels: usize,
    speed: f64,
    hop: usize,
    reach: usize,
    /// Interleaved, and the same as one channel for the comparison. Both begin at frame `base`.
    input: Vec<f32>,
    mono: Vec<f32>,
    base: usize,
    /// Pieces made so far.
    made: usize,
    /// Where the audio goes on that the last piece ended with.
    tail: usize,
}

impl Stretch {
    pub(crate) fn new(rate: u32, channels: usize, speed: f64) -> Self {
        let frames = |secs: f64| ((rate as f64 * secs) as usize).max(STRIDE);
        Self {
            channels,
            speed,
            hop: frames(HOP_SECS),
            reach: frames(REACH_SECS),
            input: Vec::new(),
            mono: Vec::new(),
            base: 0,
            made: 0,
            tail: 0,
        }
    }

    pub(crate) fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        self.input.extend_from_slice(samples);
        self.mono.extend(samples.chunks_exact(self.channels).map(|f| f.iter().sum::<f32>()));
        while self.needed() <= self.base + self.mono.len() {
            self.piece(out)
        }
    }

    /// Gives back what is left at the end of the audio.
    pub(crate) fn finish(mut self, out: &mut Vec<f32>) {
        let total = self.base + self.mono.len();
        let left = ((total as f64 / self.speed) as usize).saturating_sub(self.made * self.hop);
        let goal = out.len() + left * self.channels;
        while out.len() < goal {
            let silence = (self.needed() - self.base).saturating_sub(self.mono.len());
            self.input.resize(self.input.len() + silence * self.channels, 0.);
            self.mono.resize(self.mono.len() + silence, 0.);
            self.piece(out)
        }
        out.truncate(goal)
    }

    /// Where the next piece would be without a search.
    fn target(&self) -> usize {
        ((self.made * self.hop) as f64 * self.speed) as usize
    }

    /// The frame up to which the next piece may read.
    fn needed(&self) -> usize {
        self.tail.max(self.target() + self.reach) + self.hop
    }

    fn piece(&mut self, out: &mut Vec<f32>) {
        let at = if self.made == 0 { 0 } else { self.best() };
        let (from, to) = ((self.tail - self.base) * self.channels, (at - self.base) * self.channels);
        for i in 0..self.hop {
            let gain = 0.5 - 0.5 * (std::f32::consts::PI * (i as f32 + 0.5) / self.hop as f32).cos();
            for c in 0..self.channels {
                let i = i * self.channels + c;
                out.push(self.input[from + i] * (1. - gain) + self.input[to + i] * gain)
            }
        }
        self.tail = at + self.hop;
        self.made += 1;
        let done = self.tail.min(self.target().saturating_sub(self.reach)).saturating_sub(self.base).min(self.mono.len());
        // Moving the rest for every piece would cost more than it saves.
        if done > self.hop * 8 {
            self.input.drain(..done * self.channels);
            self.mono.drain(..done);
            self.base += done
        }
    }

    /// The place around the target that sounds most like what would come next.
    fn best(&self) -> usize {
        let target = self.target();
        let (first, last) = (target.saturating_sub(self.reach).max(self.base), target + self.reach);
        let wanted = &self.mono[self.tail - self.base..][..self.hop];
        let fit = |at: usize, stride: usize| {
            let piece = &self.mono[at - self.base..][..self.hop];
            let (mut same, mut power) = (0f32, 1e-9f32);
            for (a, b) in wanted.iter().step_by(stride).zip(piece.iter().step_by(stride)) {
                same += a * b;
                power += b * b;
            }
            same / power.sqrt()
        };
        let search = |places: &mut dyn Iterator<Item = usize>, stride: usize, start: usize| {
            let mut best = (start, fit(start, stride));
            for at in places {
                let fit = fit(at, stride);
                if fit > best.1 {
                    best = (at, fit)
                }
            }
            best.0
        };
        let rough = search(&mut (first..=last).step_by(STRIDE), STRIDE, target);
        search(&mut (rough.saturating_sub(STRIDE - 1).max(first)..=(rough + STRIDE - 1).min(last)), 1, rough)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 44_100;

    fn stretched(input: &[f32], channels: usize, speed: f64) -> Vec<f32> {
        let mut stretch = Stretch::new(RATE, channels, speed);
        let mut out = Vec::new();
        for packet in input.chunks(1152 * channels) {
            stretch.push(packet, &mut out)
        }
        stretch.finish(&mut out);
        out
    }

    #[test]
    fn the_length_changes_and_the_pitch_does_not() {
        let tone = |n: usize| (n as f32 * 220. * std::f32::consts::TAU / RATE as f32).sin() * 0.5;
        let input: Vec<f32> = (0..RATE as usize * 3).map(tone).collect();
        for speed in [0.5, 0.8, 1.25, 1.5, 2., 3.] {
            let out = stretched(&input, 1, speed);
            let secs = out.len() as f64 / RATE as f64;
            assert!((secs - 3. / speed).abs() < HOP_SECS, "{secs} s at {speed}");
            // Without the silence that fills up the last piece.
            let heard = &out[..out.len() - RATE as usize / 20];
            let waves = heard.windows(2).filter(|w| w[0] < 0. && w[1] >= 0.).count() as f64;
            let pitch = waves / (heard.len() as f64 / RATE as f64);
            assert!((pitch - 220.).abs() < 220. * 0.02, "{pitch} Hz at {speed}");
            let jump = heard.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0., f32::max);
            assert!(jump < 0.025, "a jump of {jump} at {speed}, and the tone itself has steps of 0.016");
            let peak = heard[RATE as usize / 10..].chunks(441).map(|c| c.iter().fold(0f32, |a, b| a.max(b.abs()))).fold(1., f32::min);
            assert!(peak > 0.45, "it fades to {peak} at {speed}");
        }
    }

    #[test]
    fn the_sound_stays_where_the_position_says() {
        // A click every half a second.
        let gap = RATE as usize / 2;
        let input: Vec<f32> = (0..gap * 8).flat_map(|n| [if n % gap == gap / 2 { 1. } else { 0. }; 2]).collect();
        for speed in [0.75, 1.5, 2.5] {
            let out = stretched(&input, 2, speed);
            assert!(out.chunks_exact(2).all(|f| f[0] == f[1]), "both sides alike");
            for n in out.chunks_exact(2).enumerate().filter(|(_, f)| f[0] > 0.5).map(|(n, _)| n) {
                let from = n as f64 * speed;
                let nearest = ((from - gap as f64 / 2.) / gap as f64).round() * gap as f64 + gap as f64 / 2.;
                let off = (from - nearest).abs() / RATE as f64;
                assert!(off < 0.03 * speed.max(1.), "{off} s off at {speed}");
            }
        }
    }

    #[test]
    fn very_short_audio_is_no_problem() {
        for frames in [0, 1, 100, 3000] {
            assert_eq!(stretched(&vec![0.25; frames], 1, 2.).len(), frames / 2);
        }
    }
}
