//! Changes how many samples a second a sound has, for as long as it goes on.

/// How many samples on either side of a moment have a say in what is heard there.
const REACH: usize = 16;
/// Between two samples there are this many places for which the weights are known.
const PLACES: usize = 256;
/// Of what the slower side can hold. The rest is where the filter fades out.
const KEPT: f64 = 0.92;

pub(crate) struct Resampler {
    /// How far one sample of the result is from the next, in samples of what comes in.
    step: f64,
    /// Where the next one is, counted from the first of `kept`.
    at: f64,
    /// What came in and is still needed.
    kept: Vec<f32>,
    /// For every place `2 * reach` weights.
    weights: Vec<f32>,
    reach: usize,
}

impl Resampler {
    pub(crate) fn new(from: u32, to: u32) -> Self {
        let (from, to) = (f64::from(from.max(1)), f64::from(to.max(1)));
        // What does not fit into the slower one would come back as another tone.
        let share = (to / from).min(1.0) * KEPT;
        let reach = (REACH as f64 / share).ceil() as usize;
        let mut weights = Vec::with_capacity((PLACES + 1) * 2 * reach);
        for place in 0..=PLACES {
            let place = place as f64 / PLACES as f64;
            let all = (0..2 * reach).map(|n| {
                let away = n as f64 - (reach as f64 - 1.0) - place;
                let turn = std::f64::consts::PI * away;
                let wave = if away.abs() < 1e-9 {
                    share
                } else {
                    (turn * share).sin() / turn
                };
                let edge = (turn / reach as f64).cos();
                wave * (0.42 + 0.5 * edge + 0.08 * (2.0 * edge * edge - 1.0))
            });
            let all: Vec<f64> = all.collect();
            let sum: f64 = all.iter().sum();
            weights.extend(all.iter().map(|weight| (weight / sum) as f32));
        }
        Self {
            step: from / to,
            at: reach as f64,
            kept: vec![0.0; reach],
            weights,
            reach,
        }
    }

    pub(crate) fn push(&mut self, samples: &[f32], mut out: impl FnMut(f32)) {
        self.kept.extend_from_slice(samples);
        while self.at as usize + self.reach < self.kept.len() {
            let first = self.at as usize + 1 - self.reach;
            let place = (self.at.fract() * PLACES as f64).round() as usize;
            let weights = &self.weights[place * 2 * self.reach..][..2 * self.reach];
            let around = &self.kept[first..first + 2 * self.reach];
            out(around.iter().zip(weights).map(|(a, b)| a * b).sum());
            self.at += self.step;
        }
        let over = (self.at as usize + 1)
            .saturating_sub(self.reach)
            .min(self.kept.len());
        self.kept.drain(..over);
        self.at -= over as f64;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hertz: f32, ms: usize) -> Vec<f32> {
        let turn = std::f32::consts::TAU * hertz / rate as f32;
        (0..rate as usize * ms / 1000)
            .map(|n| (n as f32 * turn).sin() * 0.5)
            .collect()
    }

    /// In pieces of uneven size, as devices bring them.
    fn change(from: u32, to: u32, sound: &[f32]) -> Vec<f32> {
        let mut resampler = Resampler::new(from, to);
        let (mut out, mut rest, mut size) = (vec![], sound, 1);
        while !rest.is_empty() {
            size = size * 7 % 611 + 1;
            let (piece, after) = rest.split_at(size.min(rest.len()));
            resampler.push(piece, |sample| out.push(sample));
            rest = after;
        }
        out
    }

    fn loudness(sound: &[f32]) -> f32 {
        let middle = &sound[sound.len() / 4..sound.len() * 3 / 4];
        (middle.iter().map(|s| s * s).sum::<f32>() / middle.len() as f32).sqrt()
    }

    #[test]
    fn a_voice_passes_at_every_usual_rate() {
        for (from, to) in [
            (48_000, 16_000),
            (44_100, 16_000),
            (16_000, 48_000),
            (16_000, 44_100),
            (16_000, 16_000),
            (8_000, 16_000),
        ] {
            for hertz in [100.0, 1000.0, 3000.0] {
                let out = change(from, to, &tone(from, hertz, 500));
                let expected = to as usize / 2;
                assert!(
                    out.len().abs_diff(expected) < expected / 50,
                    "{from} to {to}: {}",
                    out.len()
                );
                let kept = loudness(&out) / (0.5 * std::f32::consts::FRAC_1_SQRT_2);
                assert!(
                    (0.97..1.03).contains(&kept),
                    "{hertz} Hz from {from} to {to}: {kept}"
                );
            }
        }
    }

    #[test]
    fn what_does_not_fit_is_left_out_instead_of_becoming_another_tone() {
        for from in [48_000, 44_100] {
            let out = change(from, 16_000, &tone(from, 11_000.0, 500));
            assert!(loudness(&out) < 0.002, "{}", loudness(&out));
        }
    }
}
