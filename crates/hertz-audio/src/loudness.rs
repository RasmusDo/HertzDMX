//! How loud a sound is along its length, for finding the quiet and the loud parts of a song.

use crate::decode::Reader;
use crate::AudioError;
use std::f64::consts::{FRAC_1_SQRT_2, TAU};
use std::path::Path;

const SLICES_PER_SECOND: u64 = 50;
/// Kick drums and bass lines are below this.
const BASS_HZ: f64 = 150.0;

/// The power of everything and of the bass alone. Full scale is 1.0.
pub type Power = [f32; 2];

#[derive(Debug, PartialEq)]
pub struct Loudness {
    slices: Vec<Power>,
}

impl Loudness {
    /// Reads the whole file. A long mix takes a few seconds.
    pub fn of(path: &Path) -> Result<Self, AudioError> {
        let mut reader = Reader::open(path)?;
        let rate = u64::from(reader.rate());
        let mut bass = LowPass::new(BASS_HZ, rate as f64);
        let mut slices: Vec<Power> = Vec::new();
        let (mut count, mut in_slice, mut sums) = (0u64, 0u32, [0.0f64; 2]);
        let mut finish = |sums: &mut [f64; 2], frames: &mut u32| {
            let frames = f64::from(std::mem::take(frames));
            slices.push(std::mem::take(sums).map(|sum| (sum / frames) as f32));
        };
        while let Some(frames) = reader.next() {
            for [left, right] in frames {
                let sample = f64::from(left + right) / 2.0;
                let power = (f64::from(*left).powi(2) + f64::from(*right).powi(2)) / 2.0;
                sums[0] += power;
                sums[1] += bass.next(sample).powi(2);
                in_slice += 1;
                count += 1;
                if count * SLICES_PER_SECOND / rate != (count - 1) * SLICES_PER_SECOND / rate {
                    finish(&mut sums, &mut in_slice);
                }
            }
        }
        if in_slice > 0 {
            finish(&mut sums, &mut in_slice);
        }
        if count == 0 {
            return Err(AudioError::Empty);
        }
        Ok(Self { slices })
    }

    /// The average between two times. It is silent before the start and after the end.
    pub fn between(&self, from_ms: f64, to_ms: f64) -> Power {
        let slice = |ms: f64| (ms * SLICES_PER_SECOND as f64 / 1000.0).round().max(0.0) as usize;
        let (from, to) = (slice(from_ms), slice(to_ms));
        let count = to.saturating_sub(from);
        let inside = || self.slices.iter().skip(from).take(count);
        [0, 1].map(|i| {
            let sum: f64 = inside().map(|power| f64::from(power[i])).sum();
            (sum / count.max(1) as f64) as f32
        })
    }
}

/// A Butterworth filter of the second order.
pub(crate) struct LowPass {
    /// For the sample and the two before it, then for the two results before.
    factors: [f64; 5],
    past: [f64; 4],
}

impl LowPass {
    pub fn new(hz: f64, rate: f64) -> Self {
        let (sin, cos) = (TAU * hz / rate).sin_cos();
        let alpha = sin * FRAC_1_SQRT_2;
        let whole = 1.0 + alpha;
        let side = (1.0 - cos) / 2.0 / whole;
        Self {
            factors: [
                side,
                side * 2.0,
                side,
                2.0 * cos / whole,
                (alpha - 1.0) / whole,
            ],
            past: [0.0; 4],
        }
    }

    pub fn next(&mut self, sample: f64) -> f64 {
        let [x1, x2, y1, y2] = self.past;
        let terms = [sample, x1, x2, y1, y2];
        let result = terms.iter().zip(self.factors).map(|(t, f)| t * f).sum();
        self.past = [sample, x1, result, y1];
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wav;

    #[test]
    fn bass_is_told_from_the_rest() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("tones");
        for rate in [44_100, 48_000, 11_025] {
            // A second of a low tone, one of a high tone and half a second of silence.
            let tone = |i: u32| {
                let hz = [50.0, 2000.0, 0.0][(i / rate) as usize];
                (f64::from(i) / f64::from(rate) * hz * TAU).sin() as f32 * 0.5
            };
            wav(&path, rate, (0..rate * 5 / 2).map(|i| [tone(i); 2]));
            let loudness = Loudness::of(&path).unwrap();
            let near = |power: Power, [all, bass]: Power| {
                assert!((power[0] - all).abs() < 0.003, "{power:?} at {rate}");
                assert!((power[1] - bass).abs() < 0.003, "{power:?} at {rate}");
            };
            near(loudness.between(100.0, 900.0), [0.125, 0.125]);
            near(loudness.between(1100.0, 1900.0), [0.125, 0.0]);
            near(loudness.between(2100.0, 2500.0), [0.0, 0.0]);
            // Half of this is before the start or after the end.
            near(loudness.between(-500.0, 500.0), [0.125, 0.125]);
            near(loudness.between(1500.0, 2500.0), [0.0625, 0.0]);
            near(loudness.between(9000.0, 9900.0), [0.0, 0.0]);
        }
    }
}
