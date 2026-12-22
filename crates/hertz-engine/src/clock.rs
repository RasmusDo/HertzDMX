//! Tempo and speed. Both are running positions, so a new tempo or speed never makes a running
//! effect jump.

use hertz_model::{MasterId, MasterKind, Project, Time, MAIN_MASTER};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

const BPM: std::ops::RangeInclusive<f32> = 1.0..=360.0;
const START_BPM: f32 = 120.0;
const MAX_SPEED: f32 = 10.0;
/// Taps older than this no longer count.
const TAP_WINDOW: Duration = Duration::from_secs(3);

#[derive(Debug, Clone)]
struct Beat {
    bpm: f32,
    /// Beats since the master was created.
    position: f64,
    taps: VecDeque<Duration>,
}

impl Default for Beat {
    fn default() -> Self {
        Self {
            bpm: START_BPM,
            position: 0.0,
            taps: VecDeque::new(),
        }
    }
}

#[derive(Debug, Clone)]
struct Speed {
    value: f32,
    /// Milliseconds of effect time since the master was created.
    position: f64,
}

impl Default for Speed {
    fn default() -> Self {
        Self {
            value: 1.0,
            position: 0.0,
        }
    }
}

/// Tempo of one beat master, for the interface and for controllers that blink on the beat.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveBeat {
    pub master: MasterId,
    pub bpm: f32,
    /// Counts up. The fraction is how far into the beat it is.
    pub beat: f64,
}

#[derive(Debug)]
pub struct Clocks {
    /// Empty until the first frame.
    now: Option<Duration>,
    beats: BTreeMap<MasterId, Beat>,
    speeds: BTreeMap<MasterId, Speed>,
}

impl Default for Clocks {
    fn default() -> Self {
        Self {
            now: None,
            beats: BTreeMap::from([(MAIN_MASTER, Beat::default())]),
            speeds: BTreeMap::from([(MAIN_MASTER, Speed::default())]),
        }
    }
}

impl Clocks {
    /// A clock on its own that has run for `ms`. Every master follows it.
    pub fn at(ms: f64, bpm: f32) -> Self {
        let beat = Beat {
            bpm,
            position: ms * f64::from(bpm) / 60_000.0,
            taps: VecDeque::new(),
        };
        let speed = Speed {
            value: 1.0,
            position: ms,
        };
        Self {
            now: None,
            beats: BTreeMap::from([(MAIN_MASTER, beat)]),
            speeds: BTreeMap::from([(MAIN_MASTER, speed)]),
        }
    }

    /// Moves to `now` and returns the milliseconds that passed.
    pub fn advance(&mut self, now: Duration) -> f64 {
        let before = self.now.unwrap_or(now);
        let passed = now.saturating_sub(before).as_secs_f64() * 1000.0;
        self.now = Some(now.max(before));
        for beat in self.beats.values_mut() {
            beat.position += passed * f64::from(beat.bpm) / 60_000.0;
        }
        for speed in self.speeds.values_mut() {
            speed.position += passed * f64::from(speed.value);
        }
        passed
    }

    /// Follows the masters saved in the project.
    pub fn sync_masters(&mut self, project: &Project) {
        let exists = |id: MasterId, kind: &MasterKind| {
            id == MAIN_MASTER || project.master(id).is_some_and(|m| m.kind == *kind)
        };
        self.beats.retain(|id, _| exists(*id, &MasterKind::Beat));
        self.speeds.retain(|id, _| exists(*id, &MasterKind::Speed));
        for master in &project.masters {
            match master.kind {
                MasterKind::Beat => {
                    self.beats.entry(master.id).or_default();
                }
                MasterKind::Speed => {
                    self.speeds.entry(master.id).or_default();
                }
                MasterKind::Group { .. } => {}
            }
        }
    }

    fn beat(&self, id: MasterId) -> &Beat {
        // A deleted master falls back to the main one, which always exists.
        self.beats.get(&id).unwrap_or(&self.beats[&MAIN_MASTER])
    }

    pub fn beat_position(&self, id: MasterId) -> f64 {
        self.beat(id).position
    }

    pub fn beats_per_ms(&self, id: MasterId) -> f64 {
        f64::from(self.beat(id).bpm) / 60_000.0
    }

    pub fn speed_position(&self, id: MasterId) -> f64 {
        let main = &self.speeds[&MAIN_MASTER];
        self.speeds.get(&id).unwrap_or(main).position
    }

    fn speed_value(&self, id: MasterId) -> f64 {
        let main = &self.speeds[&MAIN_MASTER];
        f64::from(self.speeds.get(&id).unwrap_or(main).value)
    }

    fn beat_mut(&mut self, id: MasterId) -> Result<&mut Beat, String> {
        self.beats
            .get_mut(&id)
            .ok_or_else(|| "That beat master is no longer in the project.".into())
    }

    pub fn set_bpm(&mut self, id: MasterId, bpm: f32) -> Result<(), String> {
        if !bpm.is_finite() {
            return Err("The tempo must be a number.".into());
        }
        self.beat_mut(id)?.bpm = bpm.clamp(*BPM.start(), *BPM.end());
        Ok(())
    }

    pub fn scale_bpm(&mut self, id: MasterId, factor: f32) -> Result<(), String> {
        let bpm = self.beat_mut(id)?.bpm;
        self.set_bpm(id, bpm * factor)
    }

    /// Sets the tempo to the average of the recent taps. The first tap only starts the count.
    pub fn tap(&mut self, id: MasterId) -> Result<(), String> {
        let now = self.now.unwrap_or_default();
        let beat = self.beat_mut(id)?;
        beat.taps.retain(|tap| now - *tap <= TAP_WINDOW);
        beat.taps.push_back(now);
        let gaps = beat.taps.len() - 1;
        let length = (now - beat.taps[0]).as_secs_f32();
        if gaps == 0 || length == 0.0 {
            return Ok(());
        }
        self.set_bpm(id, 60.0 * gaps as f32 / length)
    }

    /// Makes this moment a beat. Returns how far the position moved, at most half a beat.
    pub fn sync_beat(&mut self, id: MasterId) -> Result<f64, String> {
        let beat = self.beat_mut(id)?;
        let moved = beat.position.round() - beat.position;
        beat.position += moved;
        Ok(moved)
    }

    pub fn set_speed(&mut self, id: MasterId, value: f32) -> Result<(), String> {
        let speed = self
            .speeds
            .get_mut(&id)
            .ok_or("That speed master is no longer in the project.")?;
        speed.value = value.clamp(0.0, MAX_SPEED);
        Ok(())
    }

    pub fn live(&self) -> Vec<LiveBeat> {
        let beats = self.beats.iter();
        beats
            .map(|(id, beat)| LiveBeat {
                master: *id,
                bpm: beat.bpm,
                beat: beat.position,
            })
            .collect()
    }

    pub fn speeds(&self) -> BTreeMap<MasterId, f32> {
        self.speeds.iter().map(|(id, s)| (*id, s.value)).collect()
    }

    pub fn start(&self) -> Origin {
        Origin {
            beats: self
                .beats
                .iter()
                // Effects line up with the beat even when started slightly off it.
                .map(|(id, b)| (*id, b.position.round()))
                .collect(),
            speeds: self.speeds.iter().map(|(i, s)| (*i, s.position)).collect(),
        }
    }

    /// A start in the past, for a step that began between two frames.
    pub fn start_before(&self, passed: &Passed, master: MasterId) -> Origin {
        let mut origin = self.start();
        for (id, position) in &mut origin.speeds {
            *position -= passed.ms * self.speed_value(*id);
        }
        let exact = self.beat_position(master) - passed.beats;
        origin.beats.insert(master, exact);
        origin
    }
}

/// Where every clock stood when something started. Clocks created later started at zero.
#[derive(Debug, Clone, Default)]
pub struct Origin {
    beats: BTreeMap<MasterId, f64>,
    speeds: BTreeMap<MasterId, f64>,
}

impl Origin {
    pub fn beats(&self, clocks: &Clocks, id: MasterId) -> f64 {
        clocks.beat_position(id) - self.beats.get(&id).copied().unwrap_or(0.0)
    }

    pub fn ms(&self, clocks: &Clocks, id: MasterId) -> f64 {
        clocks.speed_position(id) - self.speeds.get(&id).copied().unwrap_or(0.0)
    }
}

/// Time spent in a fade or a wait, counted both ways so that either can end it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Passed {
    pub ms: f64,
    pub beats: f64,
}

impl Passed {
    pub fn add(&mut self, ms: f64, beats_per_ms: f64) {
        self.ms += ms;
        self.beats += ms * beats_per_ms;
    }

    /// Progress from 0.0 to 1.0.
    pub fn of(&self, length: Time) -> f32 {
        let (passed, length) = match length {
            Time::Ms(length) => (self.ms, f64::from(length)),
            Time::Beats(length) => (self.beats, f64::from(length)),
        };
        if length > 0.0 && passed < length {
            (passed / length).max(0.0) as f32
        } else {
            1.0
        }
    }

    /// What is left over once `length` is done, or `None` while it is still running.
    pub fn after(&self, length: Time, beats_per_ms: f64) -> Option<Self> {
        match length {
            // Nothing passed, so a beat that is slightly off stays known.
            Time::Ms(length) | Time::Beats(length) if length <= 0.0 => Some(*self),
            Time::Ms(length) => {
                let ms = self.ms - f64::from(length);
                (ms >= 0.0).then_some(Self {
                    ms,
                    beats: ms * beats_per_ms,
                })
            }
            Time::Beats(length) => {
                let beats = self.beats - f64::from(length);
                (beats >= 0.0).then_some(Self {
                    ms: beats / beats_per_ms,
                    beats,
                })
            }
        }
    }
}
