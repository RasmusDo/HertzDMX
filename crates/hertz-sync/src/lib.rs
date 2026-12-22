//! Lets the main tempo follow DJ players and all-in-one units over PRO DJ LINK. Hertz only
//! listens, says that it is there and asks about the loaded tracks. It never sends play, sync or master commands.

mod database;
mod decks;
mod library;
mod packet;
mod service;
mod track;

use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use service::{Sync, SyncClock};
pub use track::{Phrase, Slice, Track, DETAIL_PER_SECOND};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SyncSettings {
    /// While this is off, Hertz stays invisible to the players.
    pub on: bool,
    /// Always follow this deck. Empty follows the master deck.
    pub deck: Option<u8>,
    /// Makes the lights later. Below zero makes them earlier.
    pub light_delay_ms: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SyncState {
    #[default]
    Off,
    /// No players yet.
    Searching,
    /// There are players, but none of them plays something to follow.
    Waiting,
    Following,
    Error,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    pub state: SyncState,
    /// One or two sentences for the user.
    pub message: String,
    /// What the user can do to get more out of it.
    pub advice: Option<String>,
    /// The deck the tempo follows now.
    pub following: Option<u8>,
    pub decks: Vec<DeckStatus>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckStatus {
    pub number: u8,
    pub name: String,
    pub playing: bool,
    /// The deck that sets the tempo of the mix.
    pub master: bool,
    /// Whether the audience hears it. Empty when the player does not say.
    pub on_air: Option<bool>,
    /// With the tempo slider.
    pub bpm: Option<f32>,
    /// 1 to 4, only while it plays.
    pub beat: Option<u8>,
    /// How fast the track plays. 1 without any change by the tempo slider, 0 while it stands still.
    pub speed: f32,
    pub track: Option<DeckTrack>,
    pub position_ms: Option<u32>,
    pub length_ms: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeckTrack {
    /// Its number in the rekordbox library.
    pub id: u32,
    /// Empty until the player has sent them, like the artist.
    pub title: String,
    pub artist: String,
    /// The part of the track that plays now, such as "Chorus".
    pub phrase: Option<&'static str>,
    /// Another number for every new `data`. Empty until there is some.
    pub version: Option<u32>,
    /// Why there is no title.
    pub problem: Option<String>,
    /// The waveform, beats and phrases. Too much to send with every status.
    #[serde(skip)]
    pub data: Option<Arc<Track>>,
}
