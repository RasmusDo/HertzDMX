use crate::midi::{self, Message, MAX_FINE};
use hertz_engine::{Command, LiveBeat, LiveScene, LiveTimeline, Phase, Snapshot};
use hertz_model::{
    fixture_of, Action, ActionShape, ButtonMode, Control, ControlKind, Feedback, FixtureId,
    GroupId, LayerId, Mapping, MappingId, MasterId, MidiAddress, PresetKind, SceneId, MAIN_MASTER,
};
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How close a fader must be to the current level to take over.
const PICKUP: f32 = 2.0 / 127.0;
/// Movements closer together than this are one undo step.
const GESTURE_GAP: Duration = Duration::from_millis(500);
/// One step of an endless knob. 128 steps cover the whole range.
const STEP: f32 = 1.0 / 128.0;
/// A motor fader is left alone for this long after the user moved it.
const HANDS_OFF: Duration = Duration::from_millis(300);
const BLINK: Duration = Duration::from_millis(400);
/// Keeps gestures and keys apart from those of the interface, which count up from the current time.
const FIRST_NUMBER: u64 = 1 << 63;

/// The show as the engine last reported it.
pub struct Stage {
    pub show: Arc<Snapshot>,
    pub live: Live,
}

/// What changes without a new snapshot.
#[derive(Default)]
pub struct Live {
    pub scenes: Vec<LiveScene>,
    pub timelines: Vec<LiveTimeline>,
    pub beats: Vec<LiveBeat>,
}

impl Stage {
    fn scene(&self, id: SceneId) -> Option<&LiveScene> {
        self.live.scenes.iter().find(|s| s.scene == id)
    }

    /// The timeline that plays or is paused. Others may still be fading out.
    fn timeline(&self) -> Option<&LiveTimeline> {
        self.live.timelines.iter().find(|t| !t.fading_out)
    }

    fn members(&self, fixtures: &[FixtureId], groups: &[GroupId]) -> BTreeSet<FixtureId> {
        let members = self.show.project.members(fixtures, groups);
        members.into_iter().collect()
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Input<'a> {
    Key { code: &'a str, pressed: bool },
    Midi { device: &'a str, message: Message },
}

enum Signal {
    Press(bool),
    Position(f32),
    Steps(i32),
}

/// A place on a controller, whatever it is mapped to.
type Place = (String, MidiAddress);

/// What a control on a controller shows now, from 0 to `MAX_FINE`.
#[derive(Clone, Copy, PartialEq)]
struct Shown {
    value: u16,
    /// Lights go out when their mapping goes. A fader stays where it is.
    is_light: bool,
}

struct Held {
    mapping: Mapping,
    /// The level to return to when a held button is released.
    restore: Option<f32>,
    /// The engine's key for values that are held on top of the show.
    values: Option<u64>,
}

/// Level changes that follow each other closely.
struct Gesture {
    id: u64,
    last: Instant,
    /// Newer than the snapshot, which can lag behind a fast movement.
    levels: Vec<(Action, f32)>,
}

/// Turns input into commands. It has no clock, threads or devices of its own.
pub struct Mapper {
    /// The layer switched on last comes last and wins.
    layers: Vec<LayerId>,
    held: Vec<Held>,
    positions: HashMap<Place, f32>,
    /// The level each fader set last, while it is in step with the show.
    in_step: HashMap<MappingId, f32>,
    /// First halves of fine values, waiting for the second.
    high_bytes: HashMap<Place, u8>,
    gesture: Option<Gesture>,
    next_number: u64,
    shown: HashMap<Place, Shown>,
    moved: HashMap<Place, Instant>,
    started: Instant,
}

impl Mapper {
    pub fn new(now: Instant) -> Self {
        Self {
            layers: Vec::new(),
            held: Vec::new(),
            positions: HashMap::new(),
            in_step: HashMap::new(),
            high_bytes: HashMap::new(),
            gesture: None,
            next_number: FIRST_NUMBER,
            shown: HashMap::new(),
            moved: HashMap::new(),
            started: now,
        }
    }

    pub fn layers(&self) -> &[LayerId] {
        &self.layers
    }

    pub fn set_layer(&mut self, layer: LayerId, on: bool) {
        self.layers.retain(|id| *id != layer);
        if on {
            self.layers.push(layer);
        }
    }

    /// Forgets layers that are no longer in the show.
    pub fn show_changed(&mut self, show: &Snapshot) {
        let known = &show.project.controls.layers;
        self.layers.retain(|id| known.iter().any(|l| l.id == *id));
    }

    pub fn handle(&mut self, input: Input, now: Instant, stage: &Stage) -> Vec<Command> {
        let high_byte = self.remember_high_byte(input);
        let mut signals = Vec::new();
        for mapping in &stage.show.project.controls.mappings {
            if let Some(signal) = signal(&mapping.control, input, high_byte) {
                signals.push((mapping, signal));
            }
        }

        let mut commands = Vec::new();
        // A release belongs to whatever the press started, even if the mappings changed since.
        if is_release(input) || matches!(input, Input::Midi { .. }) {
            let touched = |control: &Control| is_button_signal(control, input, high_byte);
            commands.extend(self.release_where(touched, now, stage));
        } else if self
            .held
            .iter()
            .any(|h| is_button_signal(&h.mapping.control, input, high_byte))
        {
            // The system repeats a key that is held down.
            return commands;
        }

        let top = signals
            .iter()
            .filter_map(|(mapping, _)| self.rank(mapping))
            .max();
        signals.retain(|(mapping, _)| top.is_some() && self.rank(mapping) == top);
        for (mapping, signal) in &signals {
            match *signal {
                Signal::Press(true) => commands.extend(self.press(mapping, now, stage)),
                Signal::Press(false) => {}
                Signal::Position(position) => {
                    commands.extend(self.slide(mapping, position, now, stage));
                }
                Signal::Steps(steps) => commands.extend(self.turn(mapping, steps, now, stage)),
            }
        }
        for (mapping, signal) in signals {
            let Some(place) = place(&mapping.control) else {
                continue;
            };
            match signal {
                // The controller may have changed its own light, so it is sent again.
                Signal::Press(_) => {
                    self.shown.remove(&place);
                }
                Signal::Position(position) => {
                    let shown = Shown {
                        value: fine(position),
                        is_light: false,
                    };
                    self.shown.insert(place.clone(), shown);
                    self.moved.insert(place.clone(), now);
                    self.positions.insert(place, position);
                }
                Signal::Steps(_) => {}
            }
        }
        commands
    }

    /// Lets go of every held key. Needed when the window loses the keyboard while a key is down.
    pub fn release_keys(&mut self, now: Instant, stage: &Stage) -> Vec<Command> {
        self.release_where(|control| matches!(control, Control::Key { .. }), now, stage)
    }

    /// Lets go of everything held on a controller and forgets what it showed.
    pub fn release_device(&mut self, name: &str, now: Instant, stage: &Stage) -> Vec<Command> {
        self.forget_shown(name);
        self.positions.retain(|(device, _), _| device != name);
        self.release_where(
            |control| matches!(control, Control::Midi { device, .. } if device == name),
            now,
            stage,
        )
    }

    /// Sends everything to this controller again at the next `feedback`.
    pub fn forget_shown(&mut self, name: &str) {
        self.shown.retain(|(device, _), _| device != name);
    }

    /// Messages that bring the lights and motor faders of all controllers up to date.
    pub fn feedback(&mut self, now: Instant, stage: &Stage) -> Vec<(String, [u8; 3])> {
        let mut wanted: HashMap<Place, (u32, Shown)> = HashMap::new();
        for mapping in &stage.show.project.controls.mappings {
            let (Some(rank), Some(feedback), Some(place)) = (
                self.rank(mapping),
                mapping.feedback,
                place(&mapping.control),
            ) else {
                continue;
            };
            if wanted.get(&place).is_some_and(|(other, _)| *other >= rank) {
                continue;
            }
            let shown = Shown {
                value: self.shown_value(mapping, feedback, now, stage),
                is_light: !is_fader(&mapping.control),
            };
            wanted.insert(place, (rank, shown));
        }

        let mut messages = Vec::new();
        let mut send = |place: &Place, value| {
            let bytes = midi::show(place.1, value);
            messages.extend(bytes.into_iter().map(|b| (place.0.clone(), b)));
        };
        self.shown.retain(|place, shown| {
            let keep = wanted.contains_key(place) || !shown.is_light;
            if !keep && shown.value != 0 {
                send(place, 0);
            }
            keep
        });
        for (place, (_, shown)) in wanted {
            let hands_on = self
                .moved
                .get(&place)
                .is_some_and(|at| now.duration_since(*at) < HANDS_OFF);
            if hands_on || self.shown.get(&place) == Some(&shown) {
                continue;
            }
            send(&place, shown.value);
            self.shown.insert(place, shown);
        }
        messages
    }

    /// Higher wins. Empty when the mapping's layer is off.
    fn rank(&self, mapping: &Mapping) -> Option<u32> {
        match mapping.layer {
            None => Some(0),
            Some(layer) => {
                let index = self.layers.iter().position(|id| *id == layer)?;
                Some(index as u32 + 1)
            }
        }
    }

    /// Stores the first half of a fine value. Returns the stored half when `input` is the second.
    fn remember_high_byte(&mut self, input: Input) -> Option<u8> {
        let Input::Midi {
            device,
            message:
                Message::Cc {
                    channel,
                    controller,
                    value,
                },
        } = input
        else {
            return None;
        };
        let place = |controller| {
            let address = MidiAddress::Cc14 {
                channel,
                controller,
            };
            (device.to_owned(), address)
        };
        match controller {
            0..=31 => {
                self.high_bytes.insert(place(controller), value);
                None
            }
            32..=63 => self.high_bytes.get(&place(controller - 32)).copied(),
            _ => None,
        }
    }

    fn press(&mut self, mapping: &Mapping, now: Instant, stage: &Stage) -> Option<Command> {
        let action = &mapping.action;
        let hold = mapping.button == ButtonMode::Hold;
        let current = self.current(action, now, stage);
        let mut restore = None;
        let mut values = None;
        let command = match (action.shape(), current) {
            (ActionShape::Trigger, _) => self.fire(action),
            _ if hold && master_of(action).is_some() => hold_master(action, Some(mapping.high)),
            (_, None) => None,
            (ActionShape::Level, Some(_)) if hold && matches!(action, Action::Level { .. }) => {
                self.next_number += 1;
                values = Some(self.next_number);
                hold_values(action, self.next_number, mapping.high, stage)
            }
            (ActionShape::Switch, Some(level)) => {
                let mut command = self.set(action, f32::from(hold || level < 0.5), now, stage);
                if let Some(Command::Go { on_top, .. }) = &mut command {
                    // What was running comes back when the button is let go.
                    *on_top = hold;
                }
                command
            }
            (ActionShape::Level, Some(level)) if hold => {
                // With two buttons on the same level, the second one must not remember what the
                // first one made.
                let first = self.held.iter().find(|h| is_hold(&h.mapping, action));
                restore = Some(first.and_then(|h| h.restore).unwrap_or(level));
                self.set(action, mapping.high, now, stage)
            }
            (ActionShape::Level, Some(level)) => {
                let is_on = (level - mapping.high).abs() < PICKUP;
                self.set(
                    action,
                    if is_on { mapping.low } else { mapping.high },
                    now,
                    stage,
                )
            }
        };
        self.held.push(Held {
            mapping: mapping.clone(),
            restore,
            values,
        });
        command
    }

    fn release_where(
        &mut self,
        matches: impl Fn(&Control) -> bool,
        now: Instant,
        stage: &Stage,
    ) -> Vec<Command> {
        let mut commands = Vec::new();
        while let Some(index) = self.held.iter().position(|h| matches(&h.mapping.control)) {
            let Held {
                mapping,
                restore,
                values,
            } = self.held.remove(index);
            if let Some(place) = place(&mapping.control) {
                self.shown.remove(&place);
            }
            if let Some(key) = values {
                commands.push(Command::ReleaseValues { key });
                continue;
            }
            let action = &mapping.action;
            let still_held = self.held.iter().any(|h| is_hold(&h.mapping, action));
            if !is_hold(&mapping, action) || still_held {
                continue;
            }
            if master_of(action).is_some() {
                commands.extend(hold_master(action, None));
                continue;
            }
            let level = match action.shape() {
                ActionShape::Trigger => None,
                ActionShape::Switch => Some(0.0),
                ActionShape::Level => restore,
            };
            commands.extend(level.and_then(|level| self.set(action, level, now, stage)));
        }
        commands
    }

    fn slide(
        &mut self,
        mapping: &Mapping,
        position: f32,
        now: Instant,
        stage: &Stage,
    ) -> Option<Command> {
        let action = &mapping.action;
        let previous = self.positions.get(&place(&mapping.control)?).copied();
        if action.shape() != ActionShape::Level {
            // A fader acts like a button when it passes the middle.
            let was_on = previous? >= 0.5;
            let is_on = position >= 0.5;
            if was_on == is_on {
                return None;
            }
            return match action.shape() {
                ActionShape::Trigger if is_on => self.fire(action),
                ActionShape::Trigger => None,
                _ => self.set(action, f32::from(is_on), now, stage),
            };
        }
        let current = self.current(action, now, stage)?;
        let level = |position: f32| mapping.low + position * (mapping.high - mapping.low);
        let next = level(position);
        let takes_over = !mapping.pickup
            || (next - current).abs() <= PICKUP
            || self
                .in_step
                .get(&mapping.id)
                .is_some_and(|last| (last - current).abs() <= PICKUP)
            || previous.is_some_and(|p| (level(p) - current) * (next - current) <= 0.0);
        if !takes_over {
            self.in_step.remove(&mapping.id);
            return None;
        }
        self.in_step.insert(mapping.id, next);
        self.set(action, next, now, stage)
    }

    fn turn(
        &mut self,
        mapping: &Mapping,
        steps: i32,
        now: Instant,
        stage: &Stage,
    ) -> Option<Command> {
        if mapping.action.shape() != ActionShape::Level {
            return None;
        }
        let (low, high) = (mapping.low, mapping.high);
        let next = self.current(&mapping.action, now, stage)? + steps as f32 * STEP * (high - low);
        self.set(
            &mapping.action,
            next.clamp(low.min(high), low.max(high)),
            now,
            stage,
        )
    }

    /// The level of an action, or 1.0 and 0.0 for on and off. Empty when it has nothing to act on.
    fn current(&self, action: &Action, now: Instant, stage: &Stage) -> Option<f32> {
        let recent = self
            .gesture
            .iter()
            .filter(|g| now.duration_since(g.last) < GESTURE_GAP)
            .flat_map(|g| &g.levels)
            .find(|(a, _)| a == action);
        if let Some((_, level)) = recent {
            return Some(*level);
        }
        let show = &stage.show;
        let switch = |on: bool| Some(f32::from(on));
        match action {
            Action::Blackout => switch(show.blackout),
            Action::Blind => switch(show.blind),
            Action::Visuals => switch(show.visuals),
            Action::Palette { palette } => switch(show.palette.unwrap_or(0) == *palette),
            Action::Layer { layer } => switch(self.layers.contains(layer)),
            Action::Preset {
                preset,
                fixtures,
                groups,
            } => {
                let is_look = matches!(show.project.preset(*preset)?.kind, PresetKind::Look { .. });
                let members = stage.members(fixtures, groups);
                let mut used = show.programmer_presets.iter();
                switch(
                    used.any(|u| {
                        u.preset == *preset && (is_look || members.is_subset(&u.fixtures))
                    }),
                )
            }
            Action::Scene { scene } => {
                show.project.scene(*scene)?;
                let live = stage.scene(*scene);
                switch(live.is_some_and(|s| s.phase != Phase::FadeOut))
            }
            Action::PauseScene { scene } => switch(stage.scene(*scene)?.paused),
            Action::SceneLevel { scene } => Some(stage.scene(*scene)?.level),
            Action::Timeline { timeline } => {
                show.project.timeline(*timeline)?;
                switch(stage.timeline().is_some_and(|t| t.timeline == *timeline))
            }
            Action::PauseTimeline => switch(stage.timeline()?.paused),
            Action::GrandMaster => Some(show.grand_master),
            Action::GroupMaster { master } => show.group_masters.get(master).copied(),
            Action::Speed { master } => show.speeds.get(master).map(|s| speed_position(*s)),
            // Fixtures can differ. The first one stands for all of them.
            Action::Level {
                fixtures,
                groups,
                attribute,
            } => stage.members(fixtures, groups).iter().find_map(|id| {
                let resting = *show.project.resting(*id)?.get(attribute)?;
                // A zone follows its light until it has a value of its own.
                let own = [*id, fixture_of(*id)].into_iter();
                let mut own = own.filter_map(|id| show.programmer.get(&id));
                let programmed = own.find_map(|values| values.get(attribute));
                Some(programmed.copied().unwrap_or(resting))
            }),
            Action::ClearProgrammer
            | Action::Undo
            | Action::Redo
            | Action::NextStep { .. }
            | Action::StopAll
            | Action::TapTempo { .. }
            | Action::SyncBeat { .. }
            | Action::DoubleTempo { .. }
            | Action::HalfTempo { .. } => None,
        }
    }

    fn fire(&mut self, action: &Action) -> Option<Command> {
        // Levels may be different afterwards, so they are read again.
        self.gesture = None;
        Some(match *action {
            Action::ClearProgrammer => Command::ClearProgrammer,
            Action::Undo => Command::Undo,
            Action::Redo => Command::Redo,
            Action::NextStep { scene } => Command::Next { scene },
            Action::StopAll => Command::StopAll,
            Action::TapTempo { master } => Command::TapTempo {
                master,
                sync: false,
            },
            Action::SyncBeat { master } => Command::SyncBeat { master },
            Action::DoubleTempo { master } => Command::ScaleTempo {
                master,
                factor: 2.0,
            },
            Action::HalfTempo { master } => Command::ScaleTempo {
                master,
                factor: 0.5,
            },
            _ => return None,
        })
    }

    fn set(&mut self, action: &Action, level: f32, now: Instant, stage: &Stage) -> Option<Command> {
        let on = level >= 0.5;
        if action.shape() == ActionShape::Level {
            self.remember(action, level, now);
        }
        Some(match action {
            Action::Blackout => Command::SetBlackout { on },
            Action::Blind => Command::SetBlind { on },
            Action::Visuals => Command::SetVisuals { on },
            // Letting go of a button must not switch off a palette that came after it.
            Action::Palette { palette } if !on && stage.show.palette.unwrap_or(0) != *palette => {
                return None
            }
            Action::Palette { palette } => Command::UsePalette {
                palette: on.then_some(*palette).filter(|id| *id != 0),
            },
            Action::Layer { layer } => {
                self.set_layer(*layer, on);
                return None;
            }
            Action::Preset {
                preset,
                fixtures,
                groups,
            } if on => Command::UsePreset {
                preset: *preset,
                fixtures: stage.members(fixtures, groups),
            },
            Action::Preset { preset, .. } => Command::ReleasePreset { preset: *preset },
            Action::Scene { scene } if on => Command::Go {
                scene: *scene,
                step: None,
                on_top: false,
            },
            Action::Scene { scene } => Command::Stop { scene: *scene },
            Action::PauseScene { scene } if on => Command::Pause { scene: *scene },
            // Carries on where it was paused.
            Action::PauseScene { scene } => Command::Go {
                scene: *scene,
                step: None,
                on_top: false,
            },
            Action::SceneLevel { scene } => Command::SetSceneLevel {
                scene: *scene,
                value: level,
            },
            Action::Timeline { timeline } if on => Command::PlayTimeline {
                timeline: *timeline,
                from_ms: None,
            },
            Action::Timeline { timeline } => {
                // Another timeline may have taken over while the button was held.
                stage.timeline().filter(|t| t.timeline == *timeline)?;
                Command::StopTimeline
            }
            Action::PauseTimeline if on => Command::PauseTimeline,
            Action::PauseTimeline => Command::PlayTimeline {
                timeline: stage.timeline()?.timeline,
                from_ms: None,
            },
            Action::GrandMaster => Command::SetGrandMaster { value: level },
            Action::GroupMaster { master } => Command::SetGroupMaster {
                master: *master,
                value: level,
            },
            Action::Speed { master } => Command::SetSpeed {
                master: *master,
                value: speed_at(level),
            },
            Action::Level {
                fixtures,
                groups,
                attribute,
            } => Command::SetValues {
                fixtures: stage.members(fixtures, groups),
                values: [(*attribute, level)].into(),
                gesture: self.gesture.as_ref()?.id,
            },
            _ => return None,
        })
    }

    /// Adds a level change to the running gesture. Faders moved together share one, so that undo
    /// restores them together.
    fn remember(&mut self, action: &Action, level: f32, now: Instant) {
        let running = self
            .gesture
            .take()
            .filter(|g| now.duration_since(g.last) < GESTURE_GAP);
        let mut gesture = running.unwrap_or_else(|| {
            self.next_number += 1;
            Gesture {
                id: self.next_number,
                last: now,
                levels: Vec::new(),
            }
        });
        gesture.last = now;
        gesture.levels.retain(|(a, _)| a != action);
        gesture.levels.push((action.clone(), level));
        self.gesture = Some(gesture);
    }

    fn shown_value(
        &self,
        mapping: &Mapping,
        feedback: Feedback,
        now: Instant,
        stage: &Stage,
    ) -> u16 {
        let level = self.current(&mapping.action, now, stage);
        let range = mapping.high - mapping.low;
        if !matches!(
            mapping.control,
            Control::Midi {
                kind: ControlKind::Button,
                ..
            }
        ) {
            let position = match mapping.action.shape() {
                ActionShape::Level if range != 0.0 => {
                    level.map_or(0.0, |l| (l - mapping.low) / range)
                }
                _ => level.unwrap_or(0.0),
            };
            return fine(position.clamp(0.0, 1.0));
        }
        let is_pressed = || self.held.iter().any(|h| h.mapping.id == mapping.id);
        let is_on = match mapping.action.shape() {
            ActionShape::Trigger if matches!(mapping.action, Action::TapTempo { .. }) => {
                on_the_beat(&mapping.action, stage)
            }
            ActionShape::Trigger => is_pressed(),
            ActionShape::Switch => level.is_some_and(|l| l >= 0.5),
            ActionShape::Level if mapping.button == ButtonMode::Hold => is_pressed(),
            ActionShape::Level => level.is_some_and(|l| (l - mapping.high).abs() < PICKUP),
        };
        let blinked_off = feedback.blink
            && (now.duration_since(self.started).as_millis() / BLINK.as_millis()) % 2 == 1;
        let value = if is_on && !blinked_off {
            feedback.on
        } else {
            feedback.off
        };
        u16::from(value) << 7
    }
}

/// Grand and group masters can be held at a level without losing the level they have.
fn master_of(action: &Action) -> Option<MasterId> {
    match action {
        Action::GrandMaster => Some(MAIN_MASTER),
        Action::GroupMaster { master } => Some(*master),
        _ => None,
    }
}

fn hold_master(action: &Action, value: Option<f32>) -> Option<Command> {
    let master = master_of(action)?;
    Some(Command::HoldMaster { master, value })
}

fn hold_values(action: &Action, key: u64, level: f32, stage: &Stage) -> Option<Command> {
    let Action::Level {
        fixtures,
        groups,
        attribute,
    } = action
    else {
        return None;
    };
    Some(Command::HoldValues {
        key,
        fixtures: stage.members(fixtures, groups),
        values: [(*attribute, level)].into(),
    })
}

/// The first quarter of each beat.
fn on_the_beat(action: &Action, stage: &Stage) -> bool {
    let Action::TapTempo { master } = action else {
        return false;
    };
    let beat = stage.live.beats.iter().find(|b| b.master == *master);
    beat.is_some_and(|b| b.beat.rem_euclid(1.0) < 0.25)
}

/// Speeds go from 0 to 10 times. The lower half of a fader covers 0 to 1, where the eye sees
/// small differences.
fn speed_at(position: f32) -> f32 {
    if position <= 0.5 {
        position * 2.0
    } else {
        1.0 + (position - 0.5) * 18.0
    }
}

fn speed_position(speed: f32) -> f32 {
    if speed <= 1.0 {
        speed / 2.0
    } else {
        0.5 + (speed - 1.0) / 18.0
    }
}

fn fine(level: f32) -> u16 {
    (level * f32::from(MAX_FINE)).round() as u16
}

fn place(control: &Control) -> Option<Place> {
    match control {
        Control::Key { .. } => None,
        Control::Midi {
            device, address, ..
        } => Some((device.clone(), *address)),
    }
}

fn is_fader(control: &Control) -> bool {
    matches!(
        control,
        Control::Midi {
            kind: ControlKind::Fader,
            ..
        }
    )
}

fn is_hold(mapping: &Mapping, action: &Action) -> bool {
    mapping.button == ButtonMode::Hold && mapping.action == *action
}

fn is_release(input: Input) -> bool {
    matches!(input, Input::Key { pressed: false, .. })
}

/// True when the input comes from this control and says that a button went down or up.
fn is_button_signal(control: &Control, input: Input, high_byte: Option<u8>) -> bool {
    matches!(signal(control, input, high_byte), Some(Signal::Press(_)))
}

fn signal(control: &Control, input: Input, high_byte: Option<u8>) -> Option<Signal> {
    let (address, kind, message) = match (control, input) {
        (Control::Key { code }, Input::Key { code: key, pressed }) => {
            return (code == key).then_some(Signal::Press(pressed));
        }
        (
            Control::Midi {
                device,
                address,
                kind,
            },
            Input::Midi {
                device: from,
                message,
            },
        ) if device == from => (*address, *kind, message),
        _ => return None,
    };
    let (value, limit) = match (address, message) {
        (
            MidiAddress::Note { channel, note },
            Message::Note {
                channel: c,
                note: n,
                velocity,
            },
        ) if channel == c && note == n => {
            // Pads are pressed at any velocity.
            if kind == ControlKind::Button {
                return Some(Signal::Press(velocity > 0));
            }
            (u16::from(velocity), 127)
        }
        (
            MidiAddress::Cc {
                channel,
                controller,
            },
            Message::Cc {
                channel: c,
                controller: n,
                value,
            },
        ) if channel == c && controller == n => {
            if let ControlKind::Encoder { steps } = kind {
                return Some(Signal::Steps(midi::steps(value, steps)));
            }
            (u16::from(value), 127)
        }
        (
            MidiAddress::Cc14 {
                channel,
                controller,
            },
            Message::Cc {
                channel: c,
                controller: n,
                value,
            },
        ) if channel == c && controller + 32 == n => (midi::join(high_byte?, value), MAX_FINE),
        (MidiAddress::PitchBend { channel }, Message::PitchBend { channel: c, value })
            if channel == c =>
        {
            (value, MAX_FINE)
        }
        _ => return None,
    };
    let position = f32::from(value) / f32::from(limit);
    match kind {
        ControlKind::Button => Some(Signal::Press(position >= 0.5)),
        ControlKind::Fader => Some(Signal::Position(position)),
        ControlKind::Encoder { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hertz_engine::Show;
    use hertz_model::{
        Attribute, Automation, Clip, ClipContent, ControlMap, EncoderSteps, Layer, Palette,
    };

    /// A mapper and a real show, joined the way the control thread joins them.
    struct Desk {
        mapper: Mapper,
        show: Show,
        now: Instant,
    }

    impl Desk {
        fn new(mappings: Vec<Mapping>) -> Self {
            let mut library = hertz_fixtures::builtin().into_iter();
            let profile = library.find(|p| p.id == "generic/dimmer").unwrap();
            let mut show = Show::default();
            show.apply(Command::Patch {
                profile: Box::new(profile),
                mode: 0,
                name: String::new(),
                count: 2,
                place: hertz_engine::Place {
                    universe: 1,
                    address: Some(1),
                    gap: 0,
                    overflow: false,
                },
            })
            .unwrap();
            let layers = [1, 2].map(|id| Layer {
                id,
                name: format!("Layer {id}"),
            });
            show.apply(Command::SetControls {
                controls: ControlMap {
                    layers: layers.into(),
                    mappings,
                },
            })
            .unwrap();
            let now = Instant::now();
            Self {
                mapper: Mapper::new(now),
                show,
                now,
            }
        }

        fn wait(&mut self, millis: u64) {
            self.now += Duration::from_millis(millis);
        }

        fn run(&mut self, commands: Vec<Command>) {
            for command in commands {
                self.show.apply(command).unwrap();
            }
        }

        fn stage(&self) -> Stage {
            let rendered = self.show.render();
            Stage {
                show: Arc::new(self.show.snapshot()),
                live: Live {
                    scenes: rendered.scenes,
                    timelines: rendered.timelines,
                    beats: rendered.beats,
                },
            }
        }

        fn input(&mut self, input: Input) {
            let commands = self.mapper.handle(input, self.now, &self.stage());
            self.run(commands);
        }

        fn midi(&mut self, bytes: [u8; 3]) {
            let message = Message::parse(&bytes).unwrap();
            self.input(Input::Midi {
                device: "Pad",
                message,
            });
        }

        fn key(&mut self, code: &str, pressed: bool) {
            self.input(Input::Key { code, pressed });
        }

        fn feedback(&mut self) -> Vec<[u8; 3]> {
            let mut messages: Vec<_> = self
                .mapper
                .feedback(self.now, &self.stage())
                .into_iter()
                .map(|(_, bytes)| bytes)
                .collect();
            messages.sort();
            messages
        }

        fn blackout(&self) -> bool {
            self.show.snapshot().blackout
        }

        fn master(&self) -> f32 {
            self.show.snapshot().grand_master
        }

        fn dmx(&self) -> u8 {
            self.show.render().universes[&1][0]
        }
    }

    fn mapping(id: MappingId, control: Control, action: Action) -> Mapping {
        Mapping {
            id,
            layer: None,
            control,
            action,
            button: ButtonMode::Toggle,
            low: 0.0,
            high: 1.0,
            pickup: true,
            feedback: None,
        }
    }

    fn key(code: &str) -> Control {
        Control::Key { code: code.into() }
    }

    fn cc(controller: u8, kind: ControlKind) -> Control {
        Control::Midi {
            device: "Pad".into(),
            address: MidiAddress::Cc {
                channel: 1,
                controller,
            },
            kind,
        }
    }

    fn pad(note: u8) -> Control {
        Control::Midi {
            device: "Pad".into(),
            address: MidiAddress::Note { channel: 1, note },
            kind: ControlKind::Button,
        }
    }

    fn dimmer() -> Action {
        Action::Level {
            fixtures: vec![1, 2],
            groups: Vec::new(),
            attribute: Attribute::Dimmer,
        }
    }

    #[test]
    fn a_toggle_key_ignores_the_repeats_of_a_held_key() {
        let mut desk = Desk::new(vec![mapping(1, key("KeyB"), Action::Blackout)]);
        for _ in 0..4 {
            desk.key("KeyB", true);
        }
        assert!(desk.blackout());
        desk.key("KeyB", false);
        assert!(desk.blackout());
        desk.key("KeyB", true);
        assert!(!desk.blackout());
        desk.key("KeyX", true);
        assert!(!desk.blackout());
    }

    #[test]
    fn a_held_button_lets_go_even_when_its_mapping_is_gone() {
        let mut hold = mapping(1, pad(5), Action::Blackout);
        hold.button = ButtonMode::Hold;
        let mut desk = Desk::new(vec![hold]);
        desk.midi([0x90, 5, 100]);
        assert!(desk.blackout());
        desk.show
            .apply(Command::SetControls {
                controls: ControlMap::default(),
            })
            .unwrap();
        desk.midi([0x80, 5, 0]);
        assert!(!desk.blackout());
    }

    #[test]
    fn unplugging_or_leaving_the_window_releases_held_buttons() {
        let hold = |id, control| Mapping {
            button: ButtonMode::Hold,
            ..mapping(id, control, Action::Blackout)
        };
        let mut desk = Desk::new(vec![hold(1, pad(5)), hold(2, key("KeyB"))]);
        desk.midi([0x90, 5, 100]);
        desk.key("KeyB", true);
        let commands = desk.mapper.release_device("Pad", desk.now, &desk.stage());
        desk.run(commands);
        // The key still holds it.
        assert!(desk.blackout());
        let commands = desk.mapper.release_keys(desk.now, &desk.stage());
        desk.run(commands);
        assert!(!desk.blackout());
    }

    #[test]
    fn overlapping_flash_buttons_return_to_the_first_level() {
        let flash = |id, note| Mapping {
            button: ButtonMode::Hold,
            ..mapping(id, pad(note), dimmer())
        };
        let mut desk = Desk::new(vec![flash(1, 1), flash(2, 2)]);
        desk.show
            .apply(Command::SetValues {
                fixtures: [1, 2].into(),
                values: [(Attribute::Dimmer, 0.2)].into(),
                gesture: 1,
            })
            .unwrap();
        desk.midi([0x90, 1, 127]);
        desk.midi([0x90, 2, 127]);
        assert_eq!(desk.dmx(), 255);
        desk.midi([0x90, 1, 0]);
        assert_eq!(desk.dmx(), 255);
        desk.midi([0x90, 2, 0]);
        assert_eq!(desk.dmx(), 51);
        // A flash is not a change to the show, so undo takes back the level before it.
        desk.show.apply(Command::Undo).unwrap();
        assert_eq!(desk.dmx(), 0);
    }

    #[test]
    fn a_fader_waits_until_it_reaches_the_current_level() {
        let mut desk = Desk::new(vec![mapping(
            1,
            cc(7, ControlKind::Fader),
            Action::GrandMaster,
        )]);
        for value in [10, 60, 120] {
            desk.midi([0xB0, 7, value]);
            assert_eq!(desk.master(), 1.0);
        }
        desk.midi([0xB0, 7, 127]);
        desk.midi([0xB0, 7, 64]);
        assert_eq!(desk.master(), 64.0 / 127.0);

        // Someone changes the level on the screen, so the fader has to pick it up again.
        desk.wait(1000);
        desk.show
            .apply(Command::SetGrandMaster { value: 0.2 })
            .unwrap();
        desk.midi([0xB0, 7, 60]);
        assert_eq!(desk.master(), 0.2);
        // It passes the level between two messages.
        desk.midi([0xB0, 7, 10]);
        assert_eq!(desk.master(), 10.0 / 127.0);
    }

    #[test]
    fn a_fader_can_jump_and_can_be_reversed_or_limited() {
        let mut limited = mapping(1, cc(7, ControlKind::Fader), Action::GrandMaster);
        (limited.pickup, limited.low, limited.high) = (false, 0.8, 0.3);
        let mut desk = Desk::new(vec![limited]);
        desk.midi([0xB0, 7, 0]);
        assert_eq!(desk.master(), 0.8);
        desk.midi([0xB0, 7, 127]);
        assert!((desk.master() - 0.3).abs() < 1e-6);
    }

    #[test]
    fn a_fine_fader_uses_both_halves() {
        let control = Control::Midi {
            device: "Pad".into(),
            address: MidiAddress::Cc14 {
                channel: 1,
                controller: 7,
            },
            kind: ControlKind::Fader,
        };
        let mut fine = mapping(1, control, Action::GrandMaster);
        fine.pickup = false;
        let mut desk = Desk::new(vec![fine]);
        desk.midi([0xB0, 39, 1]);
        desk.midi([0xB0, 7, 64]);
        assert_eq!(desk.master(), 1.0);
        desk.midi([0xB0, 39, 1]);
        assert_eq!(desk.master(), 8193.0 / 16383.0);
    }

    #[test]
    fn faders_moved_together_are_one_undo_step() {
        let level = |id, controller, fixture| Mapping {
            pickup: false,
            ..mapping(
                id,
                cc(controller, ControlKind::Fader),
                Action::Level {
                    fixtures: vec![fixture],
                    groups: Vec::new(),
                    attribute: Attribute::Dimmer,
                },
            )
        };
        let undo = mapping(3, key("KeyU"), Action::Undo);
        let mut desk = Desk::new(vec![level(1, 1, 1), level(2, 2, 2), undo]);
        for value in [40, 80, 127] {
            desk.midi([0xB0, 1, value]);
            desk.midi([0xB0, 2, value]);
            desk.wait(100);
        }
        desk.wait(1000);
        desk.midi([0xB0, 1, 0]);
        assert_eq!(desk.dmx(), 0);
        desk.key("KeyU", true);
        assert_eq!(desk.dmx(), 255);
        desk.key("KeyU", false);
        desk.key("KeyU", true);
        assert_eq!(desk.show.render().universes[&1][..2], [0, 0]);
    }

    #[test]
    fn an_endless_knob_adds_to_the_level_and_stops_at_the_ends() {
        let steps = EncoderSteps::TwosComplement;
        let mut desk = Desk::new(vec![mapping(
            1,
            cc(20, ControlKind::Encoder { steps }),
            dimmer(),
        )]);
        for _ in 0..64 {
            desk.midi([0xB0, 20, 1]);
        }
        assert_eq!(desk.dmx(), 128);
        desk.midi([0xB0, 20, 96]);
        assert_eq!(desk.dmx(), 64);
        for _ in 0..4 {
            desk.midi([0xB0, 20, 65]);
        }
        assert_eq!(desk.dmx(), 0);
    }

    #[test]
    fn a_layer_replaces_the_buttons_it_uses_and_leaves_the_rest() {
        let layer = |id, control| mapping(id, control, Action::Layer { layer: 1 });
        let mut in_layer = mapping(2, pad(5), dimmer());
        in_layer.layer = Some(1);
        let mut desk = Desk::new(vec![
            mapping(1, pad(5), Action::Blackout),
            in_layer,
            layer(3, pad(9)),
            mapping(4, key("KeyB"), Action::Blackout),
        ]);
        desk.midi([0x90, 9, 127]);
        assert_eq!(desk.mapper.layers(), [1]);
        desk.midi([0x90, 5, 127]);
        assert!(!desk.blackout());
        assert_eq!(desk.dmx(), 255);
        desk.key("KeyB", true);
        assert!(desk.blackout());

        desk.midi([0x90, 9, 0]);
        desk.midi([0x90, 9, 127]);
        assert!(desk.mapper.layers().is_empty());
        desk.midi([0x90, 5, 0]);
        desk.midi([0x90, 5, 127]);
        assert!(!desk.blackout());
    }

    #[test]
    fn a_fader_on_a_switch_acts_only_when_it_passes_the_middle() {
        let mut desk = Desk::new(vec![mapping(
            1,
            cc(7, ControlKind::Fader),
            Action::Blackout,
        )]);
        desk.show.apply(Command::SetBlackout { on: true }).unwrap();
        // A first touch must not bring the lights back.
        desk.midi([0xB0, 7, 5]);
        assert!(desk.blackout());
        desk.midi([0xB0, 7, 90]);
        desk.midi([0xB0, 7, 20]);
        assert!(!desk.blackout());
    }

    #[test]
    fn lights_follow_the_show_and_go_out_with_their_mapping() {
        let mut lit = mapping(1, pad(5), Action::Blackout);
        lit.feedback = Some(Feedback {
            off: 1,
            on: 60,
            blink: true,
        });
        let mut desk = Desk::new(vec![lit]);
        assert_eq!(desk.feedback(), [[0x90, 5, 1]]);
        assert!(desk.feedback().is_empty());
        desk.show.apply(Command::SetBlackout { on: true }).unwrap();
        assert_eq!(desk.feedback(), [[0x90, 5, 60]]);
        desk.wait(400);
        assert_eq!(desk.feedback(), [[0x90, 5, 1]]);
        desk.show
            .apply(Command::SetControls {
                controls: ControlMap::default(),
            })
            .unwrap();
        assert_eq!(desk.feedback(), [[0x90, 5, 0]]);
        assert!(desk.feedback().is_empty());
    }

    #[test]
    fn a_motor_fader_follows_the_show_but_never_fights_the_hand() {
        let mut motor = mapping(1, cc(7, ControlKind::Fader), Action::GrandMaster);
        motor.feedback = Some(Feedback {
            off: 0,
            on: 127,
            blink: false,
        });
        let mut desk = Desk::new(vec![motor]);
        assert_eq!(desk.feedback(), [[0xB0, 7, 127]]);
        // Too far away to pick the level up.
        desk.midi([0xB0, 7, 30]);
        assert!(desk.feedback().is_empty());
        desk.wait(400);
        assert_eq!(desk.feedback(), [[0xB0, 7, 127]]);
        // What the user sets does not have to be sent back.
        desk.midi([0xB0, 7, 126]);
        desk.midi([0xB0, 7, 100]);
        desk.wait(400);
        assert!(desk.feedback().is_empty());
        assert_eq!(desk.master(), 100.0 / 127.0);
    }

    #[test]
    fn a_control_without_fixtures_does_nothing() {
        let mut desk = Desk::new(vec![mapping(1, pad(5), dimmer())]);
        desk.show
            .apply(Command::Unpatch {
                fixtures: [1, 2].into(),
            })
            .unwrap();
        desk.midi([0x90, 5, 127]);
        assert!(desk.show.snapshot().programmer.is_empty());
    }

    impl Desk {
        fn apply(&mut self, command: Command) {
            self.show.apply(command).unwrap();
        }

        /// Adds a scene, numbered 1, with both lights at full. Leaves the programmer empty.
        fn add_scene(&mut self) {
            self.apply(Command::SetValues {
                fixtures: [1, 2].into(),
                values: [(Attribute::Dimmer, 1.0)].into(),
                gesture: 1,
            });
            self.apply(Command::CreateScene {
                name: "Full".into(),
                folder: String::new(),
                attributes: BTreeSet::new(),
                start: false,
            });
            self.apply(Command::ClearProgrammer);
        }

        /// Adds timelines 1 and 2, each with a long clip.
        fn add_timelines(&mut self) {
            self.add_scene();
            for timeline in [1, 2] {
                self.apply(Command::CreateTimeline {
                    name: format!("Timeline {timeline}"),
                });
                let clip = Clip {
                    id: 0,
                    lane: 1,
                    start_ms: 0.0,
                    length_ms: 60_000.0,
                    offset_ms: 0.0,
                    content: ClipContent::Scene {
                        scene: 1,
                        timing: Vec::new(),
                        opacity: Automation::default(),
                        speed: Automation::default(),
                    },
                };
                self.apply(Command::SaveClips {
                    timeline,
                    clips: vec![clip],
                    media: Vec::new(),
                    gesture: None,
                });
            }
        }
    }

    #[test]
    fn a_scene_button_starts_and_stops_and_its_light_follows() {
        let mut button = mapping(1, pad(5), Action::Scene { scene: 1 });
        button.feedback = Some(Feedback {
            off: 0,
            on: 9,
            blink: false,
        });
        let level = mapping(
            2,
            cc(7, ControlKind::Fader),
            Action::SceneLevel { scene: 1 },
        );
        let mut desk = Desk::new(vec![button, level]);
        desk.add_scene();
        assert_eq!(desk.feedback(), [[0x90, 5, 0]]);
        // The level of a scene that is not running does nothing.
        desk.midi([0xB0, 7, 0]);

        desk.midi([0x90, 5, 127]);
        assert_eq!(desk.stage().live.scenes.len(), 1);
        assert_eq!(desk.feedback(), [[0x90, 5, 9]]);
        desk.midi([0xB0, 7, 127]);
        desk.midi([0xB0, 7, 0]);
        assert_eq!(desk.stage().live.scenes[0].level, 0.0);

        desk.midi([0x90, 5, 0]);
        desk.midi([0x90, 5, 127]);
        // Still fading out, but the next press has to start it again.
        assert_eq!(desk.feedback(), [[0x90, 5, 0]]);
        desk.midi([0x90, 5, 0]);
        desk.midi([0x90, 5, 127]);
        assert_eq!(desk.feedback(), [[0x90, 5, 9]]);
    }

    #[test]
    fn timeline_buttons_start_stop_and_pause_and_their_lights_follow() {
        let light = |mut mapping: Mapping| {
            mapping.feedback = Some(Feedback {
                off: 0,
                on: 9,
                blink: false,
            });
            mapping
        };
        let mut desk = Desk::new(vec![
            light(mapping(1, pad(5), Action::Timeline { timeline: 1 })),
            light(mapping(2, pad(6), Action::PauseTimeline)),
        ]);
        let mut held = mapping(3, key("KeyA"), Action::Timeline { timeline: 1 });
        held.button = ButtonMode::Hold;
        desk.add_timelines();
        // Nothing plays, so there is nothing to pause.
        desk.midi([0x90, 6, 127]);
        assert!(desk.stage().live.timelines.is_empty());

        desk.midi([0x90, 5, 127]);
        assert!(!desk.stage().timeline().unwrap().paused);
        assert!(desk.feedback().contains(&[0x90, 5, 9]));
        desk.midi([0x90, 6, 0]);
        desk.midi([0x90, 6, 127]);
        assert!(desk.stage().timeline().unwrap().paused);
        assert!(desk.feedback().contains(&[0x90, 6, 9]));
        desk.midi([0x90, 6, 0]);
        desk.midi([0x90, 6, 127]);
        assert!(!desk.stage().timeline().unwrap().paused);

        desk.midi([0x90, 5, 0]);
        desk.midi([0x90, 5, 127]);
        assert!(desk.stage().timeline().is_none());
        assert!(desk.feedback().contains(&[0x90, 5, 0]));

        // Letting go of a held key leaves a timeline alone that took over in the meantime.
        let mut desk = Desk::new(vec![held]);
        desk.add_timelines();
        desk.key("KeyA", true);
        desk.apply(Command::PlayTimeline {
            timeline: 2,
            from_ms: None,
        });
        desk.key("KeyA", false);
        assert_eq!(desk.stage().timeline().unwrap().timeline, 2);

        desk.apply(Command::DeleteTimeline { timeline: 1 });
        assert!(desk.show.project().controls.mappings.is_empty());
    }

    #[test]
    fn palette_buttons_switch_between_palettes_and_their_lights_follow() {
        let button = |id, note| {
            let mut button = mapping(id, pad(note), Action::Palette { palette: id });
            button.feedback = Some(Feedback {
                off: 0,
                on: 9,
                blink: false,
            });
            button
        };
        // It has no feedback, to keep the lights below easy to read.
        let own = mapping(3, pad(7), Action::Palette { palette: 0 });
        let mut desk = Desk::new(Vec::new());
        for name in ["Blue", "Red"] {
            let palette = Palette {
                id: 0,
                name: name.into(),
                colours: vec![[1.0, 0.0, 0.0]],
            };
            desk.apply(Command::SavePalette {
                palette,
                gesture: None,
            });
        }
        desk.apply(Command::SetControls {
            controls: ControlMap {
                layers: Vec::new(),
                mappings: vec![button(1, 5), button(2, 6), own],
            },
        });
        let press = |desk: &mut Desk, note| {
            desk.midi([0x90, note, 127]);
            desk.midi([0x90, note, 0]);
            desk.show.snapshot().palette
        };
        desk.feedback();
        assert_eq!(press(&mut desk, 5), Some(1));
        assert_eq!(desk.feedback(), [[0x90, 5, 9]]);
        assert_eq!(press(&mut desk, 6), Some(2));
        assert_eq!(desk.feedback(), [[0x90, 5, 0], [0x90, 6, 9]]);
        // The same button again brings the own colours of the scenes back.
        assert_eq!(press(&mut desk, 6), None);
        assert_eq!(press(&mut desk, 5), Some(1));
        for _ in 0..2 {
            assert_eq!(press(&mut desk, 7), None);
        }
        desk.apply(Command::DeletePalette { palette: 2 });
        assert_eq!(desk.show.project().controls.mappings.len(), 2);
    }

    #[test]
    fn deleting_a_target_removes_its_mapping_and_undo_brings_it_back() {
        let mut desk = Desk::new(Vec::new());
        desk.add_scene();
        let mappings = vec![
            mapping(1, key("KeyA"), Action::Scene { scene: 1 }),
            mapping(2, key("KeyB"), dimmer()),
        ];
        desk.apply(Command::SetControls {
            controls: ControlMap {
                layers: Vec::new(),
                mappings: mappings.clone(),
            },
        });
        desk.apply(Command::DeleteScene { scene: 1 });
        desk.apply(Command::Unpatch {
            fixtures: [1].into(),
        });
        let left = &desk.show.project().controls.mappings;
        assert_eq!(left.len(), 1);
        assert!(matches!(&left[0].action, Action::Level { fixtures, .. } if *fixtures == [2]));
        desk.apply(Command::Undo);
        desk.apply(Command::Undo);
        assert_eq!(desk.show.project().controls.mappings, mappings);
    }

    #[test]
    fn a_mapping_follows_its_group_and_keeps_the_lights_when_the_group_goes() {
        let action = Action::Level {
            fixtures: Vec::new(),
            groups: vec![1],
            attribute: Attribute::Dimmer,
        };
        let mut desk = Desk::new(vec![mapping(1, pad(5), action)]);
        desk.apply(Command::SaveGroup {
            group: hertz_model::Group {
                id: 0,
                name: "Front".into(),
                fixtures: vec![2],
                folder: String::new(),
            },
        });
        desk.midi([0x90, 5, 127]);
        assert_eq!(desk.show.render().universes[&1][..2], [0, 255]);
        desk.midi([0x90, 5, 0]);
        desk.apply(Command::DeleteGroup { group: 1 });
        desk.wait(1000);
        desk.midi([0x90, 5, 127]);
        assert_eq!(desk.show.render().universes[&1][..2], [0, 0]);
    }

    #[test]
    fn a_held_master_returns_to_a_level_that_changed_meanwhile() {
        let mut dip = mapping(1, pad(5), Action::GrandMaster);
        (dip.button, dip.high) = (ButtonMode::Hold, 0.0);
        let mut desk = Desk::new(vec![dip]);
        desk.midi([0x90, 5, 127]);
        assert_eq!(desk.show.snapshot().held_masters[&0], 0.0);
        desk.apply(Command::SetGrandMaster { value: 0.6 });
        desk.midi([0x90, 5, 0]);
        assert!(desk.show.snapshot().held_masters.is_empty());
        assert_eq!(desk.master(), 0.6);
    }

    #[test]
    fn a_preset_button_puts_the_preset_in_the_programmer_and_takes_it_out() {
        let action = Action::Preset {
            preset: 1,
            fixtures: vec![1],
            groups: Vec::new(),
        };
        let mut desk = Desk::new(vec![mapping(1, pad(5), action)]);
        desk.apply(Command::SavePreset {
            preset: hertz_model::Preset {
                id: 0,
                name: "Full".into(),
                page: 0,
                slot: 0,
                fade: None,
                kind: PresetKind::Values {
                    values: [(Attribute::Dimmer, 1.0)].into(),
                    own: [].into(),
                },
            },
            gesture: None,
        });
        desk.midi([0x90, 5, 127]);
        assert_eq!(desk.show.render().universes[&1][..2], [255, 0]);
        desk.midi([0x90, 5, 0]);
        desk.midi([0x90, 5, 127]);
        assert_eq!(desk.dmx(), 0);
    }

    #[test]
    fn a_speed_fader_has_normal_speed_in_the_middle() {
        for (position, speed) in [(0.0, 0.0), (0.25, 0.5), (0.5, 1.0), (1.0, 10.0)] {
            assert_eq!(speed_at(position), speed);
            assert_eq!(speed_position(speed), position);
        }
        let mut fader = mapping(1, cc(7, ControlKind::Fader), Action::Speed { master: 0 });
        fader.pickup = false;
        let mut desk = Desk::new(vec![fader]);
        desk.midi([0xB0, 7, 127]);
        assert_eq!(desk.show.snapshot().speeds[&0], 10.0);
    }

    #[test]
    fn the_tap_button_blinks_on_the_beat() {
        let mut tap = mapping(1, pad(5), Action::TapTempo { master: 0 });
        tap.feedback = Some(Feedback {
            off: 0,
            on: 127,
            blink: false,
        });
        let mut desk = Desk::new(vec![tap]);
        // Taps every 400 ms are 150 BPM.
        for tap in 0..4 {
            desk.show.advance(Duration::from_millis(tap * 400));
            desk.midi([0x90, 5, 127]);
            desk.midi([0x90, 5, 0]);
        }
        assert_eq!(desk.stage().live.beats[0].bpm.round(), 150.0);
        let mut changes = 0;
        for step in 0..80 {
            desk.show.advance(Duration::from_millis(1200 + step * 25));
            changes += desk.feedback().len();
        }
        // Five beats in two seconds, each with the light going on and off.
        assert!((9..=11).contains(&changes), "{changes} changes");
    }
}
