//! Tempo and speed. Both are running positions, so a new tempo or speed never makes a running
//! effect jump.

use hertz_model::{MasterId, MasterKind, OutsideBeat, Project, Time, MAIN_MASTER};
use serde::Serialize;
use std::collections::{BTreeMap, VecDeque};
use std::time::Duration;

const BPM: std::ops::RangeInclusive<f32> = 1.0..=360.0;
const START_BPM: f32 = 120.0;
const MAX_SPEED: f32 = 10.0;
/// Taps older than this no longer count.
const TAP_WINDOW: Duration = Duration::from_secs(3);
/// How much faster or slower the main tempo runs for each beat it is away from the outside beat.
const STEERING: f64 = 2.0;
/// The most it runs faster or slower. Below 1, so that the beat never goes backwards.
const MAX_STEERING: f64 = 0.5;
/// A quarter of the outside tempo is one beat per bar. Slower than that, it would be unclear in
/// which bar the beat falls.
const SCALE: std::ops::RangeInclusive<f32> = 0.25..=4.0;
const FOLLOWING: &str =
    "The tempo follows the music. Turn off DJ sync or the microphone to set it yourself.";

#[derive(Debug, Clone)]
struct Beat {
    bpm: f32,
    /// Beats since the master was created.
    position: f64,
    /// Every earlier tempo and the position where it ended, oldest first.
    past: Vec<(f64, f32)>,
    taps: VecDeque<Duration>,
    /// Goes faster or slower than `bpm` for a moment, to catch up with an outside beat.
    steer: f64,
    /// 2 for double the outside tempo, 0.5 for half.
    scale: f32,
    /// An outside beat decides the tempo at the moment.
    following: bool,
}

impl Default for Beat {
    fn default() -> Self {
        Self {
            bpm: START_BPM,
            position: 0.0,
            past: Vec::new(),
            taps: VecDeque::new(),
            steer: 1.0,
            scale: 1.0,
            following: false,
        }
    }
}

impl Beat {
    /// Beats per millisecond, with the steering.
    fn pace(&self) -> f64 {
        beats_per_ms(self.bpm) * self.steer
    }

    fn set_bpm(&mut self, bpm: f32) {
        let lasted = |(end, _): &(f64, f32)| *end < self.position;
        // A tempo that nothing ran on, such as while dragging a slider, leaves no trace.
        if bpm != self.bpm && self.past.last().map_or(self.position > 0.0, lasted) {
            self.past.push((self.position, self.bpm));
        }
        self.bpm = bpm;
    }

    /// How many steps of `beats` plus `ms` fit between `from` and now. Each beat counts at the
    /// tempo it had, so a new tempo changes the steps to come and not the ones before.
    fn steps(&self, from: f64, beats: f64, ms: f64) -> f64 {
        if ms == 0.0 {
            return (self.position - from) / beats;
        }
        let count = |length: f64, bpm: f32| length / (beats + ms * beats_per_ms(bpm));
        let (mut to, mut bpm, mut steps) = (self.position, self.bpm, 0.0);
        for (end, earlier) in self.past.iter().rev() {
            if *end <= from {
                break;
            }
            steps += count(to - end, bpm);
            (to, bpm) = (*end, *earlier);
        }
        steps + count(to - from, bpm)
    }
}

fn beats_per_ms(bpm: f32) -> f64 {
    f64::from(bpm) / 60_000.0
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
            position: ms * beats_per_ms(bpm),
            ..Beat::default()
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
            beat.position += passed * beat.pace();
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
        beats_per_ms(self.beat(id).bpm)
    }

    /// How fast the position really moves, which differs while the tempo catches up with a DJ.
    /// Everything that counts beats needs this one to stay in step with the position.
    pub fn pace(&self, id: MasterId) -> f64 {
        self.beat(id).pace()
    }

    /// Lets the main tempo follow a DJ or a microphone. Instead of jumping, the beat runs a little faster or
    /// slower until it matches, which takes about two beats at most. Without an outside beat, the
    /// last tempo goes on.
    pub fn follow(&mut self, outside: Option<OutsideBeat>) {
        let Some(beat) = self.beats.get_mut(&MAIN_MASTER) else {
            return;
        };
        let outside = outside.filter(|o| o.bpm.is_finite() && o.bpm > 0.0 && o.bar.is_finite());
        beat.following = outside.is_some();
        beat.steer = 1.0;
        let Some(outside) = outside else { return };
        let mut scale = beat.scale;
        while outside.bpm * scale > *BPM.end() && scale > *SCALE.start() {
            scale /= 2.0;
        }
        beat.set_bpm((outside.bpm * scale).clamp(*BPM.start(), *BPM.end()));
        let behind = outside.bar * f64::from(scale) - beat.position;
        let behind = behind - behind.round();
        beat.steer += (behind * STEERING).clamp(-MAX_STEERING, MAX_STEERING);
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

    /// The same, but refused while the tempo follows a DJ.
    fn free_beat_mut(&mut self, id: MasterId) -> Result<&mut Beat, String> {
        let beat = self.beat_mut(id)?;
        if beat.following {
            return Err(FOLLOWING.into());
        }
        Ok(beat)
    }

    pub fn set_bpm(&mut self, id: MasterId, bpm: f32) -> Result<(), String> {
        if !bpm.is_finite() {
            return Err("The tempo must be a number.".into());
        }
        let bpm = bpm.clamp(*BPM.start(), *BPM.end());
        self.free_beat_mut(id)?.set_bpm(bpm);
        Ok(())
    }

    pub fn scale_bpm(&mut self, id: MasterId, factor: f32) -> Result<(), String> {
        let beat = self.beat_mut(id)?;
        if !beat.following {
            let bpm = beat.bpm * factor;
            return self.set_bpm(id, bpm);
        }
        let scale = beat.scale * factor;
        if !SCALE.contains(&scale) || scale.log2().fract() != 0.0 {
            return Err("A tempo that follows the music goes from a quarter to four times.".into());
        }
        beat.scale = scale;
        Ok(())
    }

    /// Sets the tempo to the average of the recent taps. The first tap only starts the count.
    pub fn tap(&mut self, id: MasterId) -> Result<(), String> {
        let now = self.now.unwrap_or_default();
        let beat = self.free_beat_mut(id)?;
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
        let beat = self.free_beat_mut(id)?;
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

    /// The start of something that is `beats` beats into its way on the beat that is closest now.
    pub fn start_from(&self, beats: f64) -> Origin {
        let mut origin = self.start();
        origin.beats.values_mut().for_each(|beat| *beat -= beats);
        let ms = beats / self.beats_per_ms(MAIN_MASTER);
        for (id, position) in &mut origin.speeds {
            *position -= ms * self.speed_value(*id);
        }
        origin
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
    /// Steps of `beats` plus `ms` since the start. A new tempo never makes this jump.
    pub fn steps(&self, clocks: &Clocks, id: MasterId, beats: f64, ms: f64) -> f64 {
        let from = self.beats.get(&id).copied().unwrap_or(0.0);
        clocks.beat(id).steps(from, beats, ms)
    }

    pub fn ms(&self, clocks: &Clocks, id: MasterId) -> f64 {
        clocks.speed_position(id) - self.speeds.get(&id).copied().unwrap_or(0.0)
    }
}

impl Clocks {
    /// The start of something that has run for `beats` until now.
    pub fn start_ago(&self, beat: MasterId, speed: MasterId, beats: f64) -> Origin {
        let from = self.beat_position(beat) - beats;
        let ms = self.beat(beat).steps(from, 0.0, 1.0);
        let effect_time = ms * self.speed_value(speed);
        Origin {
            beats: BTreeMap::from([(beat, from)]),
            speeds: BTreeMap::from([(speed, self.speed_position(speed) - effect_time)]),
        }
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
