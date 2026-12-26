//! Links from controls, such as a MIDI fader or a key, to actions. They are part of the show.

use crate::{Attribute, FixtureId, GroupId, MasterId, PaletteId, PresetId, SceneId, TimelineId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub type LayerId = u32;
pub type MappingId = u32;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ControlMap {
    pub layers: Vec<Layer>,
    pub mappings: Vec<Mapping>,
}

/// A set of mappings that can be switched on and off, so the same buttons can do different jobs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Layer {
    pub id: LayerId,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mapping {
    pub id: MappingId,
    /// Empty for a mapping that works all the time. While a layer is on, its mapping replaces
    /// the one without a layer on the same control.
    #[serde(default)]
    pub layer: Option<LayerId>,
    pub control: Control,
    pub action: Action,
    #[serde(default)]
    pub button: ButtonMode,
    /// Level at the bottom of a fader, or with a button off. Above `high`, it reverses the control.
    #[serde(default)]
    pub low: f32,
    /// Level at the top of a fader, or with a button on.
    #[serde(default = "one")]
    pub high: f32,
    /// A fader does nothing until it reaches the current level, so the light never jumps.
    #[serde(default = "yes")]
    pub pickup: bool,
    /// Shows the state on the controller, with a light or a motor fader.
    #[serde(default)]
    pub feedback: Option<Feedback>,
}

fn one() -> f32 {
    1.0
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Control {
    /// A place on the keyboard, named as in the browser's `KeyboardEvent.code`, such as "KeyQ".
    /// It stays the same key on every keyboard language.
    Key { code: String },
    Midi {
        /// The controller's name where it was learned. Each computer matches it to a port.
        device: String,
        address: MidiAddress,
        kind: ControlKind,
    },
}

/// Channels are 1 to 16. Notes and controllers are 0 to 127.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MidiAddress {
    Note {
        channel: u8,
        note: u8,
    },
    Cc {
        channel: u8,
        controller: u8,
    },
    /// A fine fader that sends `controller` and then `controller` + 32.
    Cc14 {
        channel: u8,
        controller: u8,
    },
    PitchBend {
        channel: u8,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ControlKind {
    Button,
    Fader,
    /// An endless knob, which sends steps instead of a position.
    Encoder {
        steps: EncoderSteps,
    },
}

/// How an endless knob writes one step up and one step down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EncoderSteps {
    /// 1 and 127.
    TwosComplement,
    /// 65 and 63.
    Offset,
    /// 1 and 65.
    SignBit,
}

/// What a button does to something that can be on or off, or at a level.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ButtonMode {
    #[default]
    Toggle,
    /// On while the button is down. A level then returns to what it was.
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Feedback {
    /// Sent to a button that is off. On many controllers this number is a color.
    #[serde(default)]
    pub off: u8,
    #[serde(default = "full")]
    pub on: u8,
    /// Blinks while on.
    #[serde(default)]
    pub blink: bool,
}

fn full() -> u8 {
    127
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Action {
    Blackout,
    GrandMaster,
    ClearProgrammer,
    Undo,
    Redo,
    /// Keeps the programmer out of the output.
    Blind,
    /// One attribute of some lights.
    Level {
        #[serde(default)]
        fixtures: Vec<FixtureId>,
        #[serde(default)]
        groups: Vec<GroupId>,
        attribute: Attribute,
    },
    /// Puts a preset in the programmer, or takes it out.
    Preset {
        preset: PresetId,
        /// Look presets carry their own fixtures and ignore these.
        #[serde(default)]
        fixtures: Vec<FixtureId>,
        #[serde(default)]
        groups: Vec<GroupId>,
    },
    /// Starts and stops a scene.
    Scene {
        scene: SceneId,
    },
    NextStep {
        scene: SceneId,
    },
    PauseScene {
        scene: SceneId,
    },
    /// How strongly a running scene shows.
    SceneLevel {
        scene: SceneId,
    },
    StopAll,
    /// Starts and stops a timeline.
    Timeline {
        timeline: TimelineId,
    },
    /// Pauses whichever timeline is playing, and carries on.
    PauseTimeline,
    /// Lets the lights react to the music that the microphone hears.
    Visuals,
    GroupMaster {
        master: MasterId,
    },
    /// Master 0 is the main speed. A fader in the middle is normal speed, and 10 times at the top.
    Speed {
        #[serde(default)]
        master: MasterId,
    },
    /// Master 0 is the main tempo, here and below. A light on this control blinks on the beat.
    TapTempo {
        #[serde(default)]
        master: MasterId,
    },
    /// Makes this moment a beat.
    SyncBeat {
        #[serde(default)]
        master: MasterId,
    },
    DoubleTempo {
        #[serde(default)]
        master: MasterId,
    },
    HalfTempo {
        #[serde(default)]
        master: MasterId,
    },
    /// Shows the scenes in the colours of a palette, and in their own ones when it is switched off.
    /// Palette 0 is their own colours.
    Palette {
        palette: PaletteId,
    },
    Layer {
        layer: LayerId,
    },
}

/// What kind of control suits an action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionShape {
    /// Happens once.
    Trigger,
    /// Is on or off.
    Switch,
    /// Has a level from 0.0 to 1.0.
    Level,
}

impl Action {
    fn lights(&mut self) -> Option<(&mut Vec<FixtureId>, &mut Vec<GroupId>)> {
        match self {
            Self::Level {
                fixtures, groups, ..
            }
            | Self::Preset {
                fixtures, groups, ..
            } => Some((fixtures, groups)),
            _ => None,
        }
    }

    pub(crate) fn has_lights(&self) -> bool {
        match self {
            Self::Level {
                fixtures, groups, ..
            }
            | Self::Preset {
                fixtures, groups, ..
            } => !fixtures.is_empty() || !groups.is_empty(),
            _ => false,
        }
    }

    pub(crate) fn forget_fixtures(&mut self, gone: &BTreeSet<FixtureId>) {
        if let Some((fixtures, _)) = self.lights() {
            fixtures.retain(|id| !crate::is_among(*id, gone));
        }
    }

    /// Keeps the fixtures the group had.
    pub(crate) fn forget_group(&mut self, group: GroupId, members: &[FixtureId]) {
        let Some((fixtures, groups)) = self.lights() else {
            return;
        };
        if groups.contains(&group) {
            groups.retain(|id| *id != group);
            fixtures.extend(members);
            let mut seen = BTreeSet::new();
            fixtures.retain(|id| seen.insert(*id));
        }
    }

    pub(crate) fn uses_preset(&self, id: PresetId) -> bool {
        matches!(self, Self::Preset { preset, .. } if *preset == id)
    }

    pub(crate) fn uses_scene(&self, id: SceneId) -> bool {
        match self {
            Self::Scene { scene }
            | Self::NextStep { scene }
            | Self::PauseScene { scene }
            | Self::SceneLevel { scene } => *scene == id,
            _ => false,
        }
    }

    pub(crate) fn uses_timeline(&self, id: TimelineId) -> bool {
        matches!(self, Self::Timeline { timeline } if *timeline == id)
    }

    pub(crate) fn uses_palette(&self, id: PaletteId) -> bool {
        matches!(self, Self::Palette { palette } if *palette == id)
    }

    pub(crate) fn uses_master(&self, id: MasterId) -> bool {
        match self {
            Self::GroupMaster { master }
            | Self::Speed { master }
            | Self::TapTempo { master }
            | Self::SyncBeat { master }
            | Self::DoubleTempo { master }
            | Self::HalfTempo { master } => *master == id,
            _ => false,
        }
    }

    pub fn shape(&self) -> ActionShape {
        match self {
            Self::ClearProgrammer
            | Self::Undo
            | Self::Redo
            | Self::NextStep { .. }
            | Self::StopAll
            | Self::TapTempo { .. }
            | Self::SyncBeat { .. }
            | Self::DoubleTempo { .. }
            | Self::HalfTempo { .. } => ActionShape::Trigger,
            Self::Blackout
            | Self::Blind
            | Self::Preset { .. }
            | Self::Scene { .. }
            | Self::PauseScene { .. }
            | Self::Timeline { .. }
            | Self::PauseTimeline
            | Self::Visuals
            | Self::Palette { .. }
            | Self::Layer { .. } => ActionShape::Switch,
            Self::GrandMaster
            | Self::Level { .. }
            | Self::SceneLevel { .. }
            | Self::GroupMaster { .. }
            | Self::Speed { .. } => ActionShape::Level,
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ControlError {
    #[error("Two control mappings share the ID {0}.")]
    DuplicateMapping(MappingId),
    #[error("Two mapping layers share the ID {0}.")]
    DuplicateLayer(LayerId),
    #[error("A control mapping uses a layer that is not in the project.")]
    MissingLayer,
    #[error("A control mapping has a MIDI number or level that is out of range.")]
    OutOfRange,
}

// Numbers can be used again, so a mapping must never keep one that was deleted.
impl ControlMap {
    pub fn forget_fixtures(&mut self, gone: &BTreeSet<FixtureId>) {
        for mapping in &mut self.mappings {
            mapping.action.forget_fixtures(gone);
        }
    }

    /// Mappings keep the fixtures the group had.
    pub fn forget_group(&mut self, group: GroupId, members: &[FixtureId]) {
        for mapping in &mut self.mappings {
            mapping.action.forget_group(group, members);
        }
    }

    pub fn forget_preset(&mut self, gone: PresetId) {
        self.mappings.retain(|m| !m.action.uses_preset(gone));
    }

    pub fn forget_scene(&mut self, gone: SceneId) {
        self.mappings.retain(|m| !m.action.uses_scene(gone));
    }

    pub fn forget_timeline(&mut self, gone: TimelineId) {
        self.mappings.retain(|m| !m.action.uses_timeline(gone));
    }

    pub fn forget_palette(&mut self, gone: PaletteId) {
        self.mappings.retain(|m| !m.action.uses_palette(gone));
    }

    pub fn forget_master(&mut self, gone: MasterId) {
        self.mappings.retain(|m| !m.action.uses_master(gone));
    }

    pub fn validate(&self) -> Result<(), ControlError> {
        let mut layers = BTreeSet::new();
        for layer in &self.layers {
            if !layers.insert(layer.id) {
                return Err(ControlError::DuplicateLayer(layer.id));
            }
        }
        let mut ids = BTreeSet::new();
        for mapping in &self.mappings {
            if !ids.insert(mapping.id) {
                return Err(ControlError::DuplicateMapping(mapping.id));
            }
            let target = match mapping.action {
                Action::Layer { layer } => Some(layer),
                _ => None,
            };
            if [mapping.layer, target]
                .into_iter()
                .flatten()
                .any(|id| !layers.contains(&id))
            {
                return Err(ControlError::MissingLayer);
            }
            if !mapping.in_range() {
                return Err(ControlError::OutOfRange);
            }
        }
        Ok(())
    }
}

impl Mapping {
    fn in_range(&self) -> bool {
        let address = match &self.control {
            Control::Key { .. } => true,
            Control::Midi { address, .. } => address.in_range(),
        };
        address
            && [self.low, self.high]
                .iter()
                .all(|level| (0.0..=1.0).contains(level))
            && self.feedback.is_none_or(|f| f.off < 128 && f.on < 128)
    }
}

impl MidiAddress {
    fn in_range(self) -> bool {
        let (channel, number, limit) = match self {
            Self::Note { channel, note } => (channel, note, 128),
            Self::Cc {
                channel,
                controller,
            } => (channel, controller, 128),
            Self::Cc14 {
                channel,
                controller,
            } => (channel, controller, 32),
            Self::PitchBend { channel } => (channel, 0, 128),
        };
        (1..=16).contains(&channel) && number < limit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Project;

    fn project(controls: &str) -> Project {
        let json = format!(r#"{{"version":1,"profiles":[],"fixtures":[]{controls}}}"#);
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn projects_from_before_mappings_still_open() {
        let project = project("");
        assert_eq!(project.controls, ControlMap::default());
        assert_eq!(project.validate(), Ok(()));
    }

    #[test]
    fn a_short_mapping_gets_safe_defaults() {
        let project = project(
            r#","controls":{"mappings":[{"id":1,
                "control":{"type":"midi","device":"Pad","address":{"type":"pitchBend","channel":1},
                    "kind":{"type":"fader"}},
                "action":{"type":"grandMaster"},"feedback":{}}]}"#,
        );
        assert_eq!(project.validate(), Ok(()));
        let mapping = &project.controls.mappings[0];
        assert!(mapping.pickup && mapping.button == ButtonMode::Toggle);
        assert_eq!((mapping.low, mapping.high), (0.0, 1.0));
        assert_eq!(mapping.feedback.map(|f| (f.off, f.on)), Some((0, 127)));
        let json = serde_json::to_string(&project).unwrap();
        assert_eq!(serde_json::from_str::<Project>(&json).unwrap(), project);
    }

    #[test]
    fn broken_mappings_are_refused() {
        let mapping = |id, action| Mapping {
            id,
            layer: None,
            control: Control::Key {
                code: "KeyB".into(),
            },
            action,
            button: ButtonMode::Toggle,
            low: 0.0,
            high: 1.0,
            pickup: true,
            feedback: None,
        };
        let check = |mappings| {
            let map = ControlMap {
                layers: Vec::new(),
                mappings,
            };
            map.validate()
        };
        let good = mapping(1, Action::Blackout);
        assert_eq!(
            check(vec![good.clone(), good.clone()]),
            Err(ControlError::DuplicateMapping(1))
        );
        assert_eq!(
            check(vec![mapping(1, Action::Layer { layer: 4 })]),
            Err(ControlError::MissingLayer)
        );
        let mut loud = good.clone();
        loud.high = f32::NAN;
        assert_eq!(check(vec![loud]), Err(ControlError::OutOfRange));
        let mut channel = good;
        channel.control = Control::Midi {
            device: "Pad".into(),
            address: MidiAddress::PitchBend { channel: 0 },
            kind: ControlKind::Fader,
        };
        assert_eq!(check(vec![channel]), Err(ControlError::OutOfRange));
    }
}
