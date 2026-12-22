//! Hands finished sound to the sound card, and tells the engine what can be heard.

use crate::Frame;
use cpal::{FromSample, SizedSample};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const CHUNK_FRAMES: usize = 256;
/// Sound mixed ahead. Changes to a running clip are heard after this time, and a busy computer has
/// this long before the sound breaks up.
const AHEAD_MS: usize = 300;
/// A cut in the sound fades over about this many frames instead of clicking.
const SOFT_FRAMES: f32 = 150.0;

/// No session, so silence.
pub const SILENCE: u64 = 0;

/// A short piece of finished sound.
pub struct Chunk {
    /// Which start of playback it belongs to.
    pub session: u64,
    /// Where on the timeline it starts.
    pub at_ms: f64,
    pub frames: [Frame; CHUNK_FRAMES],
    pub len: usize,
}

/// Which place on the timeline is heard at which moment.
#[derive(Debug, Clone, Copy)]
pub struct Anchor {
    pub session: u64,
    pub heard_at: Instant,
    /// Empty when nothing was ready in time.
    pub at_ms: Option<f64>,
}

#[derive(Default)]
pub struct Shared {
    /// The session that should be heard now.
    pub session: AtomicU64,
    /// The last session that has no sound card to play on.
    pub failed: AtomicU64,
    /// An `f32` as bits.
    volume: AtomicU32,
    /// An `f32` as bits.
    light_delay: AtomicU32,
    pub anchor: Mutex<Option<Anchor>>,
}

impl Shared {
    pub fn set_light_delay(&self, ms: f32) {
        self.light_delay.store(ms.to_bits(), Ordering::Relaxed);
    }

    pub fn light_delay(&self) -> f32 {
        f32::from_bits(self.light_delay.load(Ordering::Relaxed))
    }

    pub fn set_volume(&self, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        self.volume.store(volume.to_bits(), Ordering::Relaxed);
    }
}

/// The side that runs on the sound card's own thread. It never waits, reads files or uses memory
/// that is not ready.
pub struct Speaker {
    chunks: Consumer<Chunk>,
    shared: Arc<Shared>,
    rate: u32,
    session: u64,
    chunk: Option<(Chunk, usize)>,
    /// Whether the last frame came from a chunk.
    sounding: bool,
    last: Frame,
    /// What is left of a sound that was cut off, fading away.
    tail: Frame,
    volume: f32,
    /// Rises from 0.0 to 1.0 when a session starts.
    rise: f32,
}

impl Speaker {
    pub fn new(shared: Arc<Shared>, rate: u32) -> (Producer<Chunk>, Self) {
        let ahead = rate as usize * AHEAD_MS / 1000 / CHUNK_FRAMES + 2;
        let (sender, chunks) = RingBuffer::new(ahead);
        let speaker = Self {
            chunks,
            volume: f32::from_bits(shared.volume.load(Ordering::Relaxed)),
            shared,
            rate,
            session: SILENCE,
            chunk: None,
            sounding: false,
            last: [0.0; 2],
            tail: [0.0; 2],
            rise: 0.0,
        };
        (sender, speaker)
    }

    /// Fills one buffer of the sound card. Its first frame is heard at `heard_at`.
    pub fn fill<T: SizedSample + FromSample<f32>>(
        &mut self,
        buffer: &mut [T],
        channels: usize,
        heard_at: Instant,
    ) {
        let wanted = self.shared.session.load(Ordering::Acquire);
        if wanted != self.session {
            self.session = wanted;
            self.chunk = None;
            self.cut();
        }
        let volume = f32::from_bits(self.shared.volume.load(Ordering::Relaxed));
        let mut anchor = None;
        for (i, frame) in buffer.chunks_mut(channels.max(1)).enumerate() {
            let next = self.next();
            if let (Some((at_ms, _)), None) = (next, anchor) {
                let wait = Duration::from_secs_f64(i as f64 / f64::from(self.rate));
                anchor = Some((heard_at + wait, at_ms));
            }
            self.volume += (volume - self.volume) / SOFT_FRAMES;
            let mut out = [0.0; 2];
            if let Some((_, sound)) = next {
                self.sounding = true;
                self.rise = (self.rise + 1.0 / SOFT_FRAMES).min(1.0);
                out = sound.map(|sample| sample * self.rise * self.volume);
            } else if self.sounding {
                self.cut();
            }
            for (out, tail) in out.iter_mut().zip(&mut self.tail) {
                *tail *= 1.0 - 4.0 / SOFT_FRAMES;
                if tail.abs() < 1e-5 {
                    *tail = 0.0;
                }
                *out += *tail;
            }
            self.last = out;
            let out = out.map(|sample| sample.clamp(-1.0, 1.0));
            match frame {
                [mono] => *mono = T::from_sample((out[0] + out[1]) / 2.0),
                [left, right, others @ ..] => {
                    *left = T::from_sample(out[0]);
                    *right = T::from_sample(out[1]);
                    others.fill(T::from_sample(0.0));
                }
                [] => {}
            }
        }
        if self.session != SILENCE {
            // The engine holds this for a moment only. Missing one update does not matter.
            if let Ok(mut latest) = self.shared.anchor.try_lock() {
                *latest = Some(Anchor {
                    session: self.session,
                    heard_at: anchor.map_or(heard_at, |(heard_at, _)| heard_at),
                    at_ms: anchor.map(|(_, at_ms)| at_ms),
                });
            }
        }
    }

    /// Lets the current sound fade away quickly, and the next one rise.
    fn cut(&mut self) {
        self.tail = self.last;
        self.rise = 0.0;
        self.sounding = false;
    }

    /// The next frame and its place on the timeline, if it is ready.
    fn next(&mut self) -> Option<(f64, Frame)> {
        loop {
            if let Some((chunk, used)) = &mut self.chunk {
                if *used < chunk.len {
                    let at_ms = chunk.at_ms + *used as f64 * 1000.0 / f64::from(self.rate);
                    let frame = chunk.frames[*used];
                    *used += 1;
                    return Some((at_ms, frame));
                }
                self.chunk = None;
            }
            let chunk = self.chunks.pop().ok()?;
            if chunk.session == self.session {
                self.chunk = Some((chunk, 0));
            }
        }
    }
}
