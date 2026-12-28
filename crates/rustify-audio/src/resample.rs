//! Band-limited interpolation for fixed-rate conversion on the decoder worker.

pub(crate) const RADIUS: usize = 80;
const TAPS: usize = RADIUS * 2;
const PHASES: usize = 256;

pub(crate) struct Sinc {
    coefficients: Vec<[f32; TAPS]>,
}

impl Sinc {
    pub(crate) fn new(source: u64, output: u64) -> Self {
        let cutoff = 0.94 * (output as f64 / source as f64).min(1.);
        let mut coefficients = Vec::with_capacity(PHASES + 1);
        for phase in 0..=PHASES {
            let fraction = phase as f64 / PHASES as f64;
            let mut row = std::array::from_fn(|tap| {
                let x = tap as f64 - (RADIUS - 1) as f64 - fraction;
                let angle = std::f64::consts::PI * x / RADIUS as f64;
                let window = 0.42 + 0.5 * angle.cos() + 0.08 * (2. * angle).cos();
                let t = std::f64::consts::PI * cutoff * x;
                (cutoff * window * if t.abs() < 1e-12 { 1. } else { t.sin() / t }) as f32
            });
            let sum: f32 = row.iter().sum();
            row.iter_mut().for_each(|value| *value /= sum);
            coefficients.push(row);
        }
        Self { coefficients }
    }

    pub(crate) fn sample(&self, frame: usize, fraction: f32, read: impl Fn(usize) -> f32) -> f32 {
        let phase = (fraction * PHASES as f32).round() as usize;
        self.coefficients[phase]
            .iter()
            .enumerate()
            .map(|(tap, weight)| {
                let index = (frame + tap).saturating_sub(RADIUS - 1);
                read(index) * weight
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain(source: u64, output: u64, hz: f64) -> f64 {
        let sinc = Sinc::new(source, output);
        let mut power = 0.;
        for n in 256..4096 {
            let position = n * source;
            let frame = (position / output) as usize;
            let frac = (position % output) as f32 / output as f32;
            let y = sinc.sample(frame, frac, |i| {
                (std::f64::consts::TAU * hz * i as f64 / source as f64).sin() as f32
            });
            power += f64::from(y).powi(2);
        }
        10. * (power * 2. / (4096. - 256.)).log10()
    }

    #[test]
    fn preserves_high_frequencies_and_rejects_foldback() {
        assert!(gain(44_100, 48_000, 15_000.).abs() < 0.2);
        assert!(gain(96_000, 48_000, 30_000.) < -75.);
    }
}
