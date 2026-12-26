//! Plays the sound of timelines, draws waveforms, measures loudness and finds the tempo. Also listens
//! to the music in the room through a microphone.
//!
//! Three threads take part. The mixer thread reads files and works ahead a little. The thread of
//! the sound card takes what is ready and never waits. The engine asks what can be heard at this
//! moment, and never waits either.

mod decode;
mod ear;
mod loudness;
mod microphone;
mod mixer;
mod player;
mod resample;
mod speaker;
mod tempo;
#[cfg(test)]
mod testing;
mod waveform;

pub use loudness::{Loudness, Power};
pub use microphone::{Hearing, Microphone, MicrophoneDevice, MicrophoneSettings, MicrophoneStatus};
pub use player::{Sound, SoundDevice, SoundPlayer, SoundSettings, SoundStatus};
pub use tempo::Beat;
pub use waveform::{Waveform, Waveforms, PEAKS_PER_SECOND};

use std::path::PathBuf;
use std::sync::Arc;

/// Left and right.
type Frame = [f32; 2];

/// Finds the file of a sound on this computer, or `None` when it is missing.
pub type FindMedia = Arc<dyn Fn(&hertz_model::MediaId) -> Option<PathBuf> + Send + Sync>;

#[derive(Debug, thiserror::Error)]
pub enum AudioError {
    #[error("The sound file could not be read: {0}")]
    Io(#[from] std::io::Error),
    #[error("Hertz cannot play this sound file. MP3, WAV, FLAC, AIFF, M4A and OGG files work.")]
    Format,
    #[error("This file has no sound in it.")]
    Empty,
}
