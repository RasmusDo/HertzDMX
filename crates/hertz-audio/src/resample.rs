//! Changes the sample rate of a sound to that of the sound card.

use crate::decode::Reader;
use crate::Frame;
use std::f64::consts::PI;

/// Waves of the lower of the two rates on each side of a frame that shape it. More keeps the
/// highest tones cleaner.
const REACH: f64 = 32.0;
/// How sharply the filter ends. 9 keeps mistakes about 90 dB below the music.
const KAISER: f64 = 9.0;
/// Where the filter begins to cut, as a part of the highest tone that fits.
const PASS: f64 = 0.94;

/// The two rates always have a whole ratio, such as 147 to 160. Every output frame therefore falls
/// on one of a few places between two input frames, and the weights for each are known up front.
pub struct Resampler {
    /// Output frames in one round of the ratio.
    up: i64,
    /// Input frames in the same time.
    down: i64,
    /// Input frames on each side of an output frame.
    reach: i64,
    /// `2 * reach` weights for each of the `up` places.
    weights: Vec<f32>,
}

impl Resampler {
    pub fn new(from: u32, to: u32) -> Self {
        let shared = gcd(from, to);
        let (up, down) = (i64::from(to / shared), i64::from(from / shared));
        if up == down {
            return Self {
                up,
                down,
                reach: 0,
                weights: Vec::new(),
            };
        }
        // When going down, tones too high for the new rate must go.
        let cut = (up as f64 / down as f64).min(1.0);
        let half = REACH / cut;
        let reach = half.ceil() as i64;
        let mut weights = Vec::with_capacity((up * reach * 2) as usize);
        for place in 0..up {
            let between = place as f64 / up as f64;
            let row: Vec<f64> = (1 - reach..=reach)
                .map(|i| {
                    let x = i as f64 - between;
                    sinc(x * cut * PASS) * window(x / half)
                })
                .collect();
            // A steady level stays exactly the same.
            let sum: f64 = row.iter().sum();
            weights.extend(row.iter().map(|weight| (weight / sum) as f32));
        }
        Self {
            up,
            down,
            reach,
            weights,
        }
    }

    /// Fills `out` with the sound from output frame `at`.
    pub fn read(&self, source: &mut Reader, at: i64, out: &mut [Frame]) {
        if self.reach == 0 {
            out.copy_from_slice(source.read(at, out.len()));
            return;
        }
        let place = |i: i64| {
            let position = (at + i) * self.down;
            (position.div_euclid(self.up), position.rem_euclid(self.up))
        };
        let first = place(0).0 + 1 - self.reach;
        let last = place(out.len() as i64 - 1).0 + self.reach;
        let input = source.read(first, (last - first + 1) as usize);
        let taps = self.reach as usize * 2;
        for (i, frame) in out.iter_mut().enumerate() {
            let (whole, between) = place(i as i64);
            let start = (whole + 1 - self.reach - first) as usize;
            let row = &self.weights[between as usize * taps..][..taps];
            let mut sum = [0.0; 2];
            for (sample, weight) in input[start..][..taps].iter().zip(row) {
                sum[0] += sample[0] * weight;
                sum[1] += sample[1] * weight;
            }
            *frame = sum;
        }
    }
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

fn sinc(x: f64) -> f64 {
    if x == 0.0 {
        1.0
    } else {
        (PI * x).sin() / (PI * x)
    }
}

/// The Kaiser window, which fades the weights out towards -1.0 and 1.0.
fn window(x: f64) -> f64 {
    if x.abs() >= 1.0 {
        return 0.0;
    }
    bessel(KAISER * (1.0 - x * x).sqrt()) / bessel(KAISER)
}

fn bessel(x: f64) -> f64 {
    let (mut sum, mut term, mut k) = (1.0, 1.0, 1.0);
    while term > sum * 1e-12 {
        term *= (x / 2.0 / k) * (x / 2.0 / k);
        sum += term;
        k += 1.0;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{difference, wav};
    use std::f64::consts::TAU;

    fn tone(hz: f64, rate: u32, frames: std::ops::Range<i64>) -> Vec<Frame> {
        let sample = |i: i64| (0.5 * (TAU * hz * i as f64 / f64::from(rate)).sin()) as f32;
        frames.map(|i| [sample(i), -sample(i)]).collect()
    }

    #[test]
    fn tones_keep_their_pitch_place_and_loudness() {
        let folder = tempfile::tempdir().unwrap();
        for (from, to) in [
            (44_100, 48_000),
            (48_000, 44_100),
            (96_000, 48_000),
            (22_050, 48_000),
            (48_000, 48_000),
        ] {
            let path = folder.path().join("tone.wav");
            for hz in [50.0, 1000.0, 9000.0] {
                wav(&path, from, tone(hz, from, 0..i64::from(from)));
                let mut reader = Reader::open(&path).unwrap();
                let resampler = Resampler::new(from, to);
                // In pieces, as the mixer reads them.
                let mut out = vec![[0.0; 2]; 256 * 60];
                for (i, piece) in out.chunks_mut(256).enumerate() {
                    resampler.read(&mut reader, 5000 + i as i64 * 256, piece);
                }
                let wanted = tone(hz, to, 5000..5000 + out.len() as i64);
                let difference = difference(&out, &wanted);
                assert!(difference < -80.0, "{hz} Hz, {from} to {to}: {difference}");
            }
        }
    }

    #[test]
    fn tones_that_do_not_fit_are_removed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tone.wav");
        wav(&path, 96_000, tone(30_000.0, 96_000, 0..96_000));
        let mut out = vec![[0.0; 2]; 10_000];
        let resampler = Resampler::new(96_000, 44_100);
        resampler.read(&mut Reader::open(&path).unwrap(), 5000, &mut out);
        let loudest = out.iter().flatten().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(loudest < 0.0005, "{loudest}");
    }
}
