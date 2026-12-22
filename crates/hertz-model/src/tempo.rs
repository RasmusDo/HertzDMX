/// The beat of something outside Hertz, such as a DJ player.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutsideBeat {
    pub bpm: f32,
    /// How far into the bar it is now, from 0.0 up to 4.0. Whole numbers are beats.
    pub bar: f64,
}

/// Gives the main tempo a beat to follow. `follow` runs on the frame loop, so it must never block.
pub trait TempoSource: Send {
    /// Called for every frame. `None` lets the tempo go on by itself.
    fn follow(&mut self) -> Option<OutsideBeat>;
}
