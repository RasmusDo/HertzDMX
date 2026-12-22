//! Reads sound files.

use crate::{AudioError, Frame};
use std::fs::File;
use std::path::Path;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{TimeBase, Timestamp};

/// Frames decoded before the wanted one after a jump. A block of an MP3 can depend on many blocks
/// before it.
const RUN_UP: i64 = 12_000;
/// Reading on is faster than jumping when the distance is shorter than this.
const NEAR: i64 = 48_000;

/// A sound file that can be read from any position.
pub struct Reader {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    rate: u32,
    time_base: TimeBase,
    /// The timestamp of the first frame.
    start: i64,
    /// Decoded frames, starting with frame number `buffer_start` of the file.
    buffer: Vec<Frame>,
    buffer_start: i64,
    samples: Vec<f32>,
    ended: bool,
}

impl Reader {
    pub fn open(path: &Path) -> Result<Self, AudioError> {
        let source = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
        let format = symphonia::default::get_probe()
            .probe(
                &Hint::new(),
                source,
                FormatOptions::default(),
                MetadataOptions::default(),
            )
            .map_err(|_| AudioError::Format)?;
        let track = format
            .default_track(TrackType::Audio)
            .ok_or(AudioError::Empty)?;
        let codec = track.codec_params.as_ref().and_then(|c| c.audio());
        let codec = codec.ok_or(AudioError::Format)?;
        let rate = codec.sample_rate.filter(|rate| *rate > 0);
        let rate = rate.ok_or(AudioError::Format)?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(codec, &AudioDecoderOptions::default())
            .map_err(|_| AudioError::Format)?;
        let time_base = track.time_base.or_else(|| TimeBase::try_from_recip(rate));
        Ok(Self {
            track: track.id,
            // Frames before zero are padding that the decoder removes.
            start: track.start_ts.get().max(0),
            time_base: time_base.ok_or(AudioError::Format)?,
            format,
            decoder,
            rate,
            buffer: Vec::new(),
            buffer_start: 0,
            samples: Vec::new(),
            ended: false,
        })
    }

    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Frames `from` to `from + count` of the file, with silence before its start and after its
    /// end. Reading forwards in small pieces is fast.
    pub fn read(&mut self, from: i64, count: usize) -> &[Frame] {
        let to = from + count as i64;
        let first = from.max(0);
        let next = self.buffer_start + self.buffer.len() as i64;
        if first < self.buffer_start || first > next + NEAR {
            self.jump(first);
        } else {
            self.forget_before(first);
        }
        while !self.ended && self.buffer_start + (self.buffer.len() as i64) < to {
            self.decode();
            self.forget_before(first);
        }
        if from < self.buffer_start {
            let missing = (self.buffer_start - from) as usize;
            self.buffer
                .splice(0..0, std::iter::repeat_n([0.0; 2], missing));
            self.buffer_start = from;
        }
        let skip = (from - self.buffer_start) as usize;
        if self.buffer.len() < skip + count {
            self.buffer.resize(skip + count, [0.0; 2]);
        }
        &self.buffer[skip..skip + count]
    }

    /// The next piece of the file, or `None` at its end.
    pub fn next(&mut self) -> Option<&[Frame]> {
        self.buffer_start += self.buffer.len() as i64;
        self.buffer.clear();
        while self.buffer.is_empty() {
            if self.ended {
                return None;
            }
            self.decode();
        }
        Some(&self.buffer)
    }

    fn forget_before(&mut self, frame: i64) {
        let old = (frame - self.buffer_start).clamp(0, self.buffer.len() as i64);
        self.buffer.drain(..old as usize);
        self.buffer_start += old;
    }

    fn jump(&mut self, frame: i64) {
        self.buffer.clear();
        self.buffer_start = frame;
        let target = (frame - RUN_UP).max(0);
        let ticks = target as i128 * i128::from(self.time_base.denom.get())
            / (i128::from(self.time_base.numer.get()) * i128::from(self.rate));
        let to = SeekTo::Timestamp {
            ts: Timestamp::new(self.start + ticks as i64),
            track_id: self.track,
        };
        // Behind the end of the file, or a file that is damaged there. Both are silent.
        self.ended = self.format.seek(SeekMode::Accurate, to).is_err();
        self.decoder.reset();
    }

    /// Adds the next packet to the buffer.
    fn decode(&mut self) {
        let Ok(Some(packet)) = self.format.next_packet() else {
            self.ended = true;
            return;
        };
        if packet.track_id != self.track {
            return;
        }
        let trimmed = i64::try_from(packet.trim_start.get()).unwrap_or(0);
        let ticks = packet.pts.get() + trimmed - self.start;
        let decoded = match self.decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // One broken packet does not end the song.
            Err(Error::DecodeError(_) | Error::IoError(_)) => return,
            Err(_) => {
                self.ended = true;
                return;
            }
        };
        let channels = decoded.spec().channels().count();
        if channels == 0 || decoded.frames() == 0 {
            return;
        }
        self.samples.resize(decoded.samples_interleaved(), 0.0);
        decoded.copy_to_slice_interleaved(&mut self.samples);
        let frames = self.samples.chunks_exact(channels);
        // The first two channels are left and right in every common layout.
        let frames = frames.map(|frame| [frame[0], frame[1 % channels]].map(sound));

        let numer = i128::from(self.time_base.numer.get()) * i128::from(self.rate);
        let at = i128::from(ticks) * numer / i128::from(self.time_base.denom.get());
        let next = self.buffer_start + self.buffer.len() as i64;
        let skip = if self.buffer.is_empty() || (at as i64 - next).abs() > 1 {
            next - at as i64
        } else {
            0
        };
        if skip < 0 {
            // A broken packet left a hole.
            let hole = usize::try_from(-skip).unwrap_or(0).min(NEAR as usize);
            self.buffer.resize(self.buffer.len() + hole, [0.0; 2]);
        }
        self.buffer.extend(frames.skip(skip.max(0) as usize));
    }
}

/// Some files hold values that are not numbers, which would silence everything after them.
fn sound(sample: f32) -> f32 {
    if sample.is_finite() {
        sample
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{data, difference, sweep, wav};

    fn wanted(from: i64, count: i64) -> Vec<Frame> {
        (from..from + count).map(sweep).collect()
    }

    #[test]
    fn every_format_starts_at_the_right_frame() {
        // Compressed files differ a little from the original, but one frame out of place would
        // differ far more.
        for (name, late, most) in [
            ("sweep.flac", 0, -80.0),
            ("sweep.mp3", 0, -25.0),
            // The decoder leaves the short silence in that AAC encoders put first. The waveform
            // has it too, so what is heard and what is drawn still match.
            ("sweep.m4a", 1024, -25.0),
            ("sweep.ogg", 0, -25.0),
        ] {
            let mut reader = Reader::open(&data(name)).unwrap();
            assert_eq!(reader.rate(), 44_100, "{name}");
            let difference = difference(reader.read(4410 + late, 88_200), &wanted(4410, 88_200));
            assert!(difference < most, "{name} is {difference} dB off");
        }
    }

    #[test]
    fn jumping_gives_the_same_sound_as_reading_on() {
        for name in ["sweep.flac", "sweep.mp3", "sweep.m4a", "sweep.ogg"] {
            let whole = Reader::open(&data(name)).unwrap().read(0, 110_250).to_vec();
            let mut reader = Reader::open(&data(name)).unwrap();
            for from in [90_000, 3, 60_000, 60_500, 70_123, 20_000, 109_000, 0, 1500] {
                let at = from as usize;
                let part = reader.read(from, 1000).iter().flatten();
                let pairs = part.zip(whole[at..at + 1000].iter().flatten());
                let furthest = pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                assert!(furthest < 0.003, "{name} from {from}: {furthest}");
            }
        }
    }

    #[test]
    fn there_is_silence_around_the_sound() {
        let mut reader = Reader::open(&data("sweep.flac")).unwrap();
        assert!(difference(reader.read(-500, 1000), &wanted(-500, 1000)) < -80.0);
        assert_eq!(reader.read(109_750, 1000)[600..], [[0.0; 2]; 400]);
        assert_eq!(reader.read(110_750, 1000), [[0.0; 2]; 1000]);
        assert_eq!(reader.read(9_000_000, 10), [[0.0; 2]; 10]);
        assert!(difference(reader.read(50_000, 100), &wanted(50_000, 100)) < -80.0);
    }

    #[test]
    fn broken_files_are_refused_and_broken_samples_are_silent() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("broken");
        std::fs::write(&path, "not a sound").unwrap();
        assert!(matches!(Reader::open(&path), Err(AudioError::Format)));
        assert!(matches!(
            Reader::open(&folder.path().join("missing")),
            Err(AudioError::Io(_))
        ));
        wav(&path, 8000, [[0.5, f32::NAN], [f32::INFINITY, 0.25]]);
        let mut reader = Reader::open(&path).unwrap();
        assert_eq!(reader.read(0, 2), [[0.5, 0.0], [0.0, 0.25]]);
    }
}
