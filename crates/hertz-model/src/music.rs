use crate::OutsideBeat;
use serde::Serialize;

/// Where in a song the music is, from what it sounds like.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MusicPart {
    /// No music.
    #[default]
    Quiet,
    /// Without the bass, or without a beat.
    Calm,
    Groove,
    /// Still without the bass, but it gets louder and busier.
    Build,
    /// The first bars after the bass has come back.
    Drop,
}

/// What a microphone hears at this moment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Music {
    /// Empty until a steady beat is found.
    #[serde(skip)]
    pub beat: Option<OutsideBeat>,
    pub part: MusicPart,
    /// From 0.0 for a calm part to 1.0 for a loud one with many drums.
    pub energy: f32,
    /// From 0.0 to 1.0, compared with how loud the music was lately.
    pub level: f32,
    pub bass: f32,
    /// Voices and instruments.
    pub mid: f32,
    pub high: f32,
    /// Count up with every hit that is heard.
    pub kicks: u32,
    pub snares: u32,
    pub hats: u32,
    /// Counts up with every song that begins.
    pub songs: u32,
    /// The most flashes in a second that the user allows in a drop. 0 is none.
    pub flashes: f32,
}

/// Listens to the music in the room. `hear` runs on the frame loop, so it must never block.
pub trait Listener: Send {
    /// Called for every frame. `wanted` asks to listen now, also when the user has not turned the
    /// microphone on for the tempo. `None` when nothing is listening.
    fn hear(&mut self, wanted: bool) -> Option<Music>;
}
