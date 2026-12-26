//! Sounds for the tests.

use crate::Frame;
use std::f64::consts::TAU;
use std::fs;
use std::path::{Path, PathBuf};

/// The sound in `tests/data`: 2.5 seconds of a tone that rises from 200 to 2000 Hz, with the right
/// side half as loud as the left. The files were made from it with ffmpeg.
pub fn sweep(frame: i64) -> Frame {
    if !(0..110_250).contains(&frame) {
        return [0.0; 2];
    }
    let t = frame as f64 / 44_100.0;
    let left = 0.5 * (TAU * (200.0 * t + 360.0 * t * t)).sin();
    [left as f32, left as f32 / 2.0]
}

pub fn data(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    folder.join(name)
}

/// Writes a WAV file with 32-bit floats.
pub fn wav(path: &Path, rate: u32, frames: impl IntoIterator<Item = Frame>) {
    let data: Vec<u8> = frames
        .into_iter()
        .flatten()
        .flat_map(f32::to_le_bytes)
        .collect();
    let size = data.len() as u32;
    let mut file = b"RIFF".to_vec();
    file.extend((36 + size).to_le_bytes());
    file.extend(b"WAVEfmt ");
    file.extend(16u32.to_le_bytes());
    file.extend([3, 0, 2, 0]);
    file.extend(rate.to_le_bytes());
    file.extend((rate * 8).to_le_bytes());
    file.extend([8, 0, 32, 0]);
    file.extend(b"data");
    file.extend(size.to_le_bytes());
    file.extend(data);
    fs::write(path, file).unwrap();
}

/// How far two sounds are apart, compared with the loudness of the second, in decibels.
pub fn difference(a: &[Frame], b: &[Frame]) -> f32 {
    assert_eq!(a.len(), b.len());
    let power = |frames: &mut dyn Iterator<Item = f32>| frames.map(|s| s * s).sum::<f32>();
    let pairs = a.iter().flatten().zip(b.iter().flatten());
    let error = power(&mut pairs.map(|(a, b)| a - b));
    10.0 * (error / power(&mut b.iter().flatten().copied())).log10()
}

/// Noise that is the same every time.
pub fn noise(i: u32) -> f64 {
    let mixed = i.wrapping_mul(2_654_435_761);
    let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(2_246_822_519);
    f64::from(mixed ^ (mixed >> 13)) / f64::from(u32::MAX) * 2.0 - 1.0
}

/// What one instrument does: its hits within a bar in quarters of a beat, and the parts of
/// eight bars in which it plays.
pub struct Drum(
    pub &'static [u32],
    pub &'static [u32],
    pub fn(f64, u32) -> f64,
);

pub fn kick(t: f64, _: u32) -> f64 {
    (TAU * 55.0 * t).sin() * (-t * 18.0).exp()
}
pub fn snare(t: f64, i: u32) -> f64 {
    noise(i) * (-t * 25.0).exp() * 0.5
}
pub fn hat(t: f64, i: u32) -> f64 {
    (noise(i) - noise(i.wrapping_sub(1))) * (-t * 60.0).exp() * 0.2
}
pub fn bass(t: f64, _: u32) -> f64 {
    (TAU * 80.0 * t).sin() * (-t * 6.0).exp() * 0.4
}

pub const HOUSE: &[Drum] = &[
    Drum(&[0, 4, 8, 12], &[0, 1, 3], kick),
    Drum(&[4, 12], &[1, 3], snare),
    Drum(&[2, 6, 10, 14], &[1, 2, 3], hat),
    Drum(&[2, 3, 6, 7, 10, 11, 14, 15], &[2, 3], bass),
];
/// The kick is not on every beat.
pub const BREAKS: &[Drum] = &[
    Drum(&[0, 10], &[0, 1, 3], kick),
    Drum(&[4, 12], &[0, 1, 3], snare),
    Drum(&[0, 2, 4, 6, 8, 10, 12, 14], &[1, 2, 3], hat),
    Drum(&[0, 6, 8], &[1, 3], bass),
];
