//! The outline of a sound, for drawing it on the timeline.

use crate::decode::Reader;
use crate::{AudioError, Frame};
use hertz_model::MediaId;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The levels of detail, finest first. Each is a whole fraction of the one before.
pub const PEAKS_PER_SECOND: [u32; 3] = [200, 40, 5];
/// Starts a saved waveform. Change it when the contents change, and old files are made again.
const HEADER: &[u8; 8] = b"hertzwf1";

#[derive(Debug, PartialEq)]
pub struct Waveform {
    pub duration_ms: f64,
    /// For each level of detail, the lowest and highest point of every slice, from -127 to 127.
    levels: Vec<Vec<[i8; 2]>>,
}

impl Waveform {
    /// Reads the whole file. A long mix takes a few seconds.
    pub fn of(path: &Path) -> Result<Self, AudioError> {
        let mut reader = Reader::open(path)?;
        let rate = u64::from(reader.rate());
        let slices = u64::from(PEAKS_PER_SECOND[0]);
        let mut peaks = Vec::new();
        let mut count = 0u64;
        while let Some(frames) = reader.next() {
            let mut frames = frames;
            while !frames.is_empty() {
                let slice = count * slices / rate;
                // The first frame of the next slice.
                let end = ((slice + 1) * rate).div_ceil(slices);
                let (now, later) = frames.split_at(frames.len().min((end - count) as usize));
                let (low, high) = range(now);
                match peaks.get_mut(slice as usize) {
                    None => peaks.push((low, high)),
                    Some(peak) => *peak = (peak.0.min(low), peak.1.max(high)),
                }
                count += now.len() as u64;
                frames = later;
            }
        }
        if count == 0 {
            return Err(AudioError::Empty);
        }
        let byte = |sample: f32| (sample.clamp(-1.0, 1.0) * 127.0).round() as i8;
        let peaks = peaks.iter().map(|&(low, high)| [byte(low), byte(high)]);
        let duration_ms = count as f64 * 1000.0 / rate as f64;
        Ok(Self::new(duration_ms, peaks.collect()))
    }

    fn new(duration_ms: f64, finest: Vec<[i8; 2]>) -> Self {
        let mut levels = vec![finest];
        for pair in PEAKS_PER_SECOND.windows(2) {
            let slices = levels[levels.len() - 1].chunks((pair[0] / pair[1]) as usize);
            let join = |slice: &[[i8; 2]]| {
                let low = slice.iter().map(|peak| peak[0]).min();
                let high = slice.iter().map(|peak| peak[1]).max();
                [low.unwrap_or(0), high.unwrap_or(0)]
            };
            levels.push(slices.map(join).collect());
        }
        Self {
            duration_ms,
            levels,
        }
    }

    /// The lowest and highest point of every slice in turn. Takes one of `PEAKS_PER_SECOND`.
    pub fn peaks(&self, per_second: u32) -> Option<&[[i8; 2]]> {
        let level = PEAKS_PER_SECOND.iter().position(|p| *p == per_second)?;
        Some(&self.levels[level])
    }

    fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut bytes = HEADER.to_vec();
        bytes.extend(self.duration_ms.to_le_bytes());
        bytes.extend(self.levels[0].iter().flatten().map(|peak| *peak as u8));
        // Half a file never gets the real name.
        let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temporary, bytes)?;
        fs::rename(temporary, path)
    }

    fn load(path: &Path) -> Option<Self> {
        let bytes = fs::read(path).ok()?;
        let bytes = bytes.strip_prefix(HEADER)?;
        let (duration_ms, peaks) = bytes.split_first_chunk::<8>()?;
        let peaks = peaks.as_chunks::<2>().0.iter().map(|p| p.map(|b| b as i8));
        Some(Self::new(f64::from_le_bytes(*duration_ms), peaks.collect()))
    }
}

fn range(frames: &[Frame]) -> (f32, f32) {
    let samples = frames.iter().flatten();
    samples.fold((f32::MAX, f32::MIN), |(low, high), sample| {
        (low.min(*sample), high.max(*sample))
    })
}

/// Makes waveforms once and keeps them, in memory and in a folder that may be emptied at any time.
pub struct Waveforms {
    folder: PathBuf,
    known: Mutex<HashMap<MediaId, Arc<Waveform>>>,
}

impl Waveforms {
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            known: Mutex::default(),
        }
    }

    /// `file` holds the sound that `media` stands for.
    pub fn get(&self, media: &MediaId, file: &Path) -> Result<Arc<Waveform>, AudioError> {
        let known = || self.known.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(waveform) = known().get(media) {
            return Ok(waveform.clone());
        }
        let saved = self.folder.join(format!("{media}.waveform"));
        let waveform = match Waveform::load(&saved) {
            Some(waveform) => waveform,
            None => {
                let waveform = Waveform::of(file)?;
                // It can be made again, so a full disk does not matter here.
                let _ = fs::create_dir_all(&self.folder).and_then(|()| waveform.save(&saved));
                waveform
            }
        };
        let waveform = Arc::new(waveform);
        known().insert(media.clone(), waveform.clone());
        Ok(waveform)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::wav;

    /// A quarter of a second of silence, half a second at 0.5 and a quarter at -1.0.
    fn blocks(path: &Path, rate: u32) {
        let level = |i| match i * 4 / rate {
            0 => 0.0,
            1 | 2 => 0.5,
            _ => -1.0,
        };
        wav(path, rate, (0..rate).map(|i| [0.0, level(i)]));
    }

    #[test]
    fn peaks_line_up_with_the_sound() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("blocks");
        for rate in [44_100, 48_000, 11_025] {
            blocks(&path, rate);
            let waveform = Waveform::of(&path).unwrap();
            assert_eq!(waveform.duration_ms, 1000.0);
            let peaks = waveform.peaks(200).unwrap();
            assert_eq!(peaks.len(), 200);
            assert_eq!((peaks[49], peaks[51]), ([0, 0], [0, 64]));
            assert_eq!((peaks[148], peaks[151]), ([0, 64], [-127, 0]));
            assert_eq!(waveform.peaks(40).unwrap().len(), 40);
            let coarse = [[0, 0], [0, 64], [0, 64], [-127, 64], [-127, 0]];
            assert_eq!(waveform.peaks(5).unwrap()[1..], coarse[1..]);
        }
    }

    #[test]
    fn waveforms_are_made_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("blocks");
        blocks(&path, 8000);
        let media = MediaId::new([7; 32]);
        let cache = folder.path().join("cache");
        let first = Waveforms::new(cache.clone()).get(&media, &path).unwrap();
        fs::remove_file(&path).unwrap();
        let again = Waveforms::new(cache.clone()).get(&media, &path).unwrap();
        assert_eq!(first, again);

        // A damaged copy is made again, which needs the sound.
        let saved = fs::read_dir(&cache).unwrap().next().unwrap().unwrap();
        fs::write(saved.path(), "nonsense").unwrap();
        let other = Waveforms::new(cache);
        assert!(other.get(&media, &path).is_err());
        blocks(&path, 8000);
        assert_eq!(other.get(&media, &path).unwrap(), first);
    }
}
