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

/// Frames decoded before the wanted one after a jump. Compressed formats build each block on the
/// one before it.
const RUN_UP: i64 = 4096;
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
