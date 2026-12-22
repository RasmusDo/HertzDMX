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
