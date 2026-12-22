//! Timelines: scenes and sound placed along a line of time.

use crate::{Line, MediaId, Project, SceneId, Shared, StepId, Time, Wait};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub type TimelineId = u32;
pub type LaneId = u32;
pub type ClipId = u32;

/// Clips closer than this touch each other. Dragging in the interface can leave tiny rounding gaps.
const TOUCHING_MS: f64 = 0.5;
pub const MAX_CLIP_SPEED: f32 = 10.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Timeline {
    pub id: TimelineId,
    #[serde(flatten)]
    pub settings: TimelineSettings,
    /// The first lane is on top.
    pub lanes: Vec<Lane>,
    pub clips: Vec<Clip>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelineSettings {
    pub name: String,
    /// Everything timed in beats follows this tempo instead of a beat master, so the lights stay
    /// with the sound.
    pub bpm: f32,
    /// Where the interface starts its beat grid.
    #[serde(default)]
    pub first_beat_ms: f64,
    #[serde(rename = "loop", default)]
    pub looped: bool,
    /// How long the lights take to disappear when the timeline is stopped.
    #[serde(default)]
    pub fade_out: Time,
}

impl TimelineSettings {
    pub fn new(name: String) -> Self {
        Self {
            name,
            bpm: 120.0,
            first_beat_ms: 0.0,
            looped: false,
            fade_out: Time::Ms(500.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lane {
    /// Unique within the timeline. 0 asks the engine for a new number.
    #[serde(default)]
    pub id: LaneId,
    pub name: String,
    #[serde(default)]
    pub muted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    /// Unique within the timeline. 0 asks the engine for a new number.
    #[serde(default)]
    pub id: ClipId,
    pub lane: LaneId,
    pub start_ms: f64,
    pub length_ms: f64,
    /// How far into the scene or sound the clip begins.
    #[serde(default)]
    pub offset_ms: f64,
    pub content: ClipContent,
}

/// Curves count from the start of the scene or sound, not from the start of the clip. Trimming
/// or splitting a clip therefore leaves them alone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum ClipContent {
    Scene {
        scene: SceneId,
        /// Changes the timing of single steps for this clip only.
        #[serde(default)]
        timing: Vec<StepOverride>,
        /// From 0.0 to 1.0.
        #[serde(default)]
        opacity: Automation,
        /// How fast effects run, from 0.0 to 10.0 times. Steps keep their own timing.
        #[serde(default)]
        speed: Automation,
    },
    Audio {
        media: MediaId,
        /// From 0.0 to 1.0.
        #[serde(default)]
        volume: Automation,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepOverride {
    pub step: StepId,
    /// Keeps the timing of the scene when empty.
    #[serde(default)]
    pub fade: Option<Time>,
    #[serde(default)]
    pub wait: Option<Wait>,
}

/// A value that changes over time. Without points it stays at 1.0, and with one point it stays at
/// the value of that point.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Automation {
    /// Sorted by time.
    pub points: Vec<AutomationPoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationPoint {
    pub at_ms: f64,
    pub value: f32,
    /// The line from this point to the next.
    #[serde(default)]
    pub line: Line,
}

impl Automation {
    pub fn at(&self, ms: f64) -> f32 {
        let next = self.points.partition_point(|p| p.at_ms <= ms);
        let Some(from) = next.checked_sub(1).map(|i| self.points[i]) else {
            return self.points.first().map_or(1.0, |p| p.value);
        };
        let Some(to) = self.points.get(next) else {
            return from.value;
        };
        let t = (ms - from.at_ms) / (to.at_ms - from.at_ms);
        from.value + (to.value - from.value) * from.line.mix(t as f32)
    }

    /// The area below the curve from the start to `ms`. For a speed, that is the time an effect
    /// has run.
    pub fn sum(&self, ms: f64) -> f64 {
        let Some(first) = self.points.first() else {
            return ms;
        };
        let mut sum = f64::from(first.value) * ms.min(first.at_ms);
        for (i, from) in self.points.iter().enumerate() {
            if ms <= from.at_ms {
                break;
            }
            let start = f64::from(from.value);
            match self.points.get(i + 1) {
                Some(to) if to.at_ms > from.at_ms => {
                    let length = to.at_ms - from.at_ms;
                    let t = ((ms - from.at_ms) / length).min(1.0);
                    let change = f64::from(to.value) - start;
                    sum += length * (start * t + change * from.line.sum(t));
                }
                Some(_) => {}
                None => sum += start * (ms - from.at_ms),
            }
        }
        sum
    }

    fn is_valid(&self, most: f32) -> bool {
        let points = &self.points;
        points.windows(2).all(|pair| pair[0].at_ms <= pair[1].at_ms)
            && points
                .iter()
                .all(|p| p.at_ms >= 0.0 && p.at_ms.is_finite() && (0.0..=most).contains(&p.value))
    }
}

impl Line {
    /// Height from 0.0 to 1.0 at `t`, which also runs from 0.0 to 1.0.
    pub fn mix(&self, t: f32) -> f32 {
        match *self {
            Self::Linear => t,
            Self::Smooth => t * t * (3.0 - 2.0 * t),
            Self::Hold => 0.0,
            Self::Bezier { from, to } => bezier(from, to, t),
        }
    }

    /// The area below the line from 0.0 to `t`.
    fn sum(&self, t: f64) -> f64 {
        match self {
            Self::Linear => t * t / 2.0,
            Self::Smooth => t * t * t * (1.0 - t / 2.0),
            Self::Hold => 0.0,
            Self::Bezier { .. } => {
                // Slices of a fixed size, so the sum grows evenly from frame to frame.
                const SLICE: f64 = 1.0 / 128.0;
                let area = |from: f64, to: f64| {
                    (to - from) * f64::from(self.mix(((from + to) / 2.0) as f32))
                };
                let whole = (t / SLICE) as u32;
                let slices = (0..whole).map(|i| f64::from(i) * SLICE);
                let rest = f64::from(whole) * SLICE;
                slices.map(|from| area(from, from + SLICE)).sum::<f64>() + area(rest, t)
            }
        }
    }
}

/// CSS `cubic-bezier`: finds the point on the curve at time `x` and returns its height.
fn bezier(a: [f32; 2], b: [f32; 2], x: f32) -> f32 {
    let axis = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    // Time only moves forward when the control points stay within the segment.
    let (ax, bx) = (a[0].clamp(0.0, 1.0), b[0].clamp(0.0, 1.0));
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if axis(ax, bx, middle) < x {
            low = middle;
        } else {
            high = middle;
        }
    }
    axis(a[1], b[1], (low + high) / 2.0)
}

impl Clip {
    pub fn end_ms(&self) -> f64 {
        self.start_ms + self.length_ms
    }

    pub fn contains(&self, ms: f64) -> bool {
        (self.start_ms..self.end_ms()).contains(&ms)
    }

    /// Where the scene or sound is when the timeline is at `ms`.
    pub fn content_ms(&self, ms: f64) -> f64 {
        ms - self.start_ms + self.offset_ms
    }

    pub fn touches(&self, before: &Clip) -> bool {
        self.lane == before.lane && (self.start_ms - before.end_ms()).abs() <= TOUCHING_MS
    }

    /// Whether this clip carries on exactly where `before` ends, as the halves of a split clip do.
    pub fn continues(&self, before: &Clip) -> bool {
        let jump = self.offset_ms - before.content_ms(self.start_ms);
        self.touches(before) && jump.abs() <= TOUCHING_MS && self.content == before.content
    }

    pub fn media(&self) -> Option<&MediaId> {
        match &self.content {
            ClipContent::Audio { media, .. } => Some(media),
            ClipContent::Scene { .. } => None,
        }
    }

    fn is_valid(&self) -> bool {
        let times = [self.start_ms, self.length_ms, self.offset_ms];
        times.iter().all(|ms| *ms >= 0.0 && ms.is_finite())
            && self.length_ms > 0.0
            && match &self.content {
                ClipContent::Scene { opacity, speed, .. } => {
                    opacity.is_valid(1.0) && speed.is_valid(MAX_CLIP_SPEED)
                }
                ClipContent::Audio { volume, .. } => volume.is_valid(1.0),
            }
    }
}

impl Timeline {
    /// Where the last clip ends.
    pub fn length_ms(&self) -> f64 {
        self.clips.iter().map(Clip::end_ms).fold(0.0, f64::max)
    }

    pub fn is_muted(&self, lane: LaneId) -> bool {
        self.lanes.iter().any(|l| l.id == lane && l.muted)
    }

    /// Checks everything playback relies on.
    pub fn is_valid(&self) -> bool {
        let mut lanes = BTreeSet::from([0]);
        let mut clips = BTreeSet::from([0]);
        self.lanes.iter().all(|lane| lanes.insert(lane.id))
            && self.clips.iter().all(|clip| {
                clip.is_valid()
                    && clips.insert(clip.id)
                    && clip.lane != 0
                    && lanes.contains(&clip.lane)
            })
            && (1.0..=360.0).contains(&self.settings.bpm)
            && self.settings.first_beat_ms.is_finite()
    }
}

impl Project {
    pub fn timeline(&self, id: TimelineId) -> Option<&Shared<Timeline>> {
        self.timelines.iter().find(|t| t.id == id)
    }
}

/// What the engine asks a sound player to play right now.
pub struct Playing<'a> {
    pub timeline: &'a Shared<Timeline>,
    /// Changes whenever playback starts or jumps, so the player knows to start again from
    /// `position_ms`.
    pub start: u64,
    pub position_ms: f64,
}

/// What can be heard from the timeline at this moment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Heard {
    /// No sound is coming, so the timeline keeps its own time.
    Nothing,
    /// The sound starts in a moment, and the lights should wait for it.
    Soon,
    /// The sound has reached this many milliseconds.
    At(f64),
}

/// Plays the sound of a timeline. `follow` runs on the frame loop, so it must never block.
pub trait SoundOutput: Send {
    /// Called for every frame, with `None` while nothing plays.
    fn follow(&mut self, playing: Option<Playing>) -> Heard;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(points: &[(f64, f32, Line)]) -> Automation {
        let points =
            points
                .iter()
                .map(|&(at_ms, value, line)| AutomationPoint { at_ms, value, line });
        Automation {
            points: points.collect(),
        }
    }

    #[test]
    fn curves_hold_their_ends_and_follow_their_lines() {
        assert_eq!(Automation::default().at(500.0), 1.0);
        assert_eq!(curve(&[(100.0, 0.3, Line::Linear)]).at(0.0), 0.3);
        let ramp = curve(&[(100.0, 0.0, Line::Linear), (200.0, 1.0, Line::Linear)]);
        assert_eq!(ramp.at(0.0), 0.0);
        assert_eq!(ramp.at(150.0), 0.5);
        assert_eq!(ramp.at(900.0), 1.0);
        // Two points at the same time make a jump.
        let jump = curve(&[(100.0, 0.0, Line::Linear), (100.0, 1.0, Line::Linear)]);
        assert_eq!((jump.at(99.9), jump.at(100.0)), (0.0, 1.0));
    }

    #[test]
    fn the_sum_of_a_curve_matches_adding_it_up_slowly() {
        let bezier = Line::Bezier {
            from: [0.2, 0.8],
            to: [0.4, 1.0],
        };
        let all = curve(&[
            (50.0, 2.0, Line::Linear),
            (150.0, 0.5, Line::Smooth),
            (300.0, 3.0, Line::Hold),
            (400.0, 1.0, Line::Linear),
            (400.0, 0.0, bezier),
            (600.0, 4.0, Line::Linear),
        ]);
        let mut slow = 0.0;
        for i in 0..80_000 {
            let ms = f64::from(i) / 100.0;
            if i % 500 == 0 {
                assert!((all.sum(ms) - slow).abs() < 0.1, "at {ms}");
            }
            slow += f64::from(all.at(ms + 0.005)) / 100.0;
        }
        assert_eq!(Automation::default().sum(123.0), 123.0);
    }
}
