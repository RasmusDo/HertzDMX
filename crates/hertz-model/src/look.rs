//! Groups, presets, scenes and masters.

use crate::{fixture_of, is_among, zone_of, Attribute, Effect, FixtureId, Project, Values};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type GroupId = u32;
pub type PresetId = u32;
pub type SceneId = u32;
pub type StepId = u32;
pub type MasterId = u32;

/// The beat and speed masters that always exist. Saved masters count from 1.
pub const MAIN_MASTER: MasterId = 0;

/// A length of time, fixed or following a beat master.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "unit", content = "value", rename_all = "camelCase")]
pub enum Time {
    Ms(f32),
    Beats(f32),
}

impl Default for Time {
    fn default() -> Self {
        Self::Ms(0.0)
    }
}

/// How long a step holds once it has faded in.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "unit", content = "value", rename_all = "camelCase")]
pub enum Wait {
    Ms(f32),
    Beats(f32),
    /// Holds until someone presses Next.
    User,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// 0 asks the engine for a new number.
    #[serde(default)]
    pub id: GroupId,
    pub name: String,
    /// In the order the fixtures were picked.
    pub fixtures: Vec<FixtureId>,
    #[serde(default)]
    pub folder: String,
}

/// What the programmer, a scene step or a look preset holds. Presets apply first, then values,
/// then effects.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    #[serde(with = "by_fixture")]
    pub values: BTreeMap<FixtureId, Values>,
    /// Later presets win.
    pub presets: Vec<PresetUse>,
    pub effects: Vec<Effect>,
}

/// A link to a preset. Editing the preset changes every look that uses it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetUse {
    pub preset: PresetId,
    /// Unused by look presets, which carry their own fixtures.
    pub fixtures: BTreeSet<FixtureId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    /// 0 asks the engine for a new number.
    #[serde(default)]
    pub id: PresetId,
    pub name: String,
    /// Where the preset sits in the preset grid.
    #[serde(default)]
    pub page: u32,
    #[serde(default)]
    pub slot: u32,
    /// Replaces the project's preset fade.
    #[serde(default)]
    pub fade: Option<Time>,
    pub kind: PresetKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum PresetKind {
    /// Picks fixtures. The interface owns the selection, so the engine only stores this.
    Selection {
        fixtures: Vec<FixtureId>,
        #[serde(default)]
        groups: Vec<GroupId>,
    },
    /// A colour, a position or any other values.
    Values {
        /// For every fixture without a value of its own.
        values: Values,
        #[serde(default, with = "by_fixture")]
        own: BTreeMap<FixtureId, Values>,
    },
    /// A whole look with its fixtures and effects. It never links to another look preset.
    Look { look: Look },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub id: SceneId,
    #[serde(flatten)]
    pub settings: SceneSettings,
    pub steps: Vec<Step>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneSettings {
    pub name: String,
    /// Without a loop the last step stays on until the scene is stopped.
    #[serde(rename = "loop")]
    pub looped: bool,
    /// How long the scene takes to disappear when stopped.
    pub fade_out: Time,
    #[serde(default)]
    pub beat_master: Option<MasterId>,
    #[serde(default)]
    pub speed_master: Option<MasterId>,
    /// Starts effects again on every step instead of running them through the whole scene.
    #[serde(default)]
    pub restart_effects: bool,
    #[serde(default)]
    pub folder: String,
    /// The colours that the palette of the show replaces, the main one first: red, green and blue
    /// from 0.0 to 1.0. `None` finds them in the scene, all but white. Without any, the scene always
    /// keeps its own colours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colours: Option<Vec<[f32; 3]>>,
}

impl SceneSettings {
    pub fn new(name: String) -> Self {
        Self {
            name,
            looped: true,
            fade_out: Time::Ms(500.0),
            beat_master: None,
            speed_master: None,
            restart_effects: false,
            folder: String::new(),
            colours: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// Unique within the scene.
    pub id: StepId,
    #[serde(flatten)]
    pub timing: StepTiming,
    pub look: Look,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepTiming {
    #[serde(default)]
    pub name: String,
    /// How long the step takes to blend in.
    pub fade: Time,
    pub wait: Wait,
}

impl Default for StepTiming {
    fn default() -> Self {
        Self {
            name: String::new(),
            fade: Time::Ms(500.0),
            wait: Wait::Ms(1000.0),
        }
    }
}

/// Levels, speeds and tempos are set live, so only the masters themselves are saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Master {
    /// 0 asks the engine for a new number.
    #[serde(default)]
    pub id: MasterId,
    pub name: String,
    pub kind: MasterKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum MasterKind {
    /// Scales the intensity of these fixtures.
    Group {
        #[serde(default)]
        fixtures: Vec<FixtureId>,
        #[serde(default)]
        groups: Vec<GroupId>,
    },
    /// Scales effects that are timed in milliseconds.
    Speed,
    /// Sets the tempo for everything timed in beats.
    Beat,
}

impl Preset {
    /// The value this preset gives one light or zone, for each attribute it sets. A zone has what its
    /// light has, unless the preset has something else for it.
    pub fn values_for(&self, fixture: FixtureId) -> Values {
        let PresetKind::Values { values, own } = &self.kind else {
            return Values::new();
        };
        let mut result = values.clone();
        for id in [fixture_of(fixture), fixture] {
            result.extend(own.get(&id).into_iter().flatten());
        }
        result
    }

    /// Everything this preset sets when it is used on a light or zone, in the order to apply it.
    pub fn values_on(&self, id: FixtureId) -> Vec<(FixtureId, Values)> {
        let mut result = vec![(id, self.values_for(id))];
        if let (PresetKind::Values { own, .. }, None) = (&self.kind, zone_of(id)) {
            let zones = own
                .iter()
                .filter(|(zone, _)| fixture_of(**zone) == id && **zone != id);
            result.extend(zones.map(|(zone, values)| (*zone, values.clone())));
        }
        result
    }
}

impl Look {
    pub fn is_empty(&self) -> bool {
        self.values.is_empty() && self.presets.is_empty() && self.effects.is_empty()
    }

    /// Adds values. For a whole light they replace those of its zones.
    pub fn put(&mut self, id: FixtureId, values: Values) {
        if values.is_empty() {
            return;
        }
        if zone_of(id).is_none() {
            self.values.retain(|other, old| {
                if *other != id && fixture_of(*other) == id {
                    old.retain(|attribute, _| !values.contains_key(attribute));
                }
                !old.is_empty()
            });
        }
        self.values.entry(id).or_default().extend(values);
    }

    /// Gives `effect` a free number in this look and adds it.
    pub fn add_effect(&mut self, mut effect: Effect) {
        effect.id = next_id(self.effects.iter().map(|e| e.id));
        self.effects.push(effect);
    }

    /// Without a light, its zones are gone too.
    pub fn forget_fixtures(&mut self, gone: &BTreeSet<FixtureId>) {
        self.values.retain(|id, _| !is_among(*id, gone));
        for used in &mut self.presets {
            used.fixtures.retain(|id| !is_among(*id, gone));
        }
        for effect in &mut self.effects {
            effect.fixtures.retain(|id| !is_among(*id, gone));
        }
    }
}

pub fn next_id(used: impl Iterator<Item = u32>) -> u32 {
    used.max().unwrap_or(0) + 1
}

impl Project {
    pub fn group(&self, id: GroupId) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn preset(&self, id: PresetId) -> Option<&Preset> {
        self.presets.iter().find(|p| p.id == id).map(|p| &**p)
    }

    pub fn scene(&self, id: SceneId) -> Option<&Scene> {
        self.scenes.iter().find(|s| s.id == id).map(|s| &**s)
    }

    pub fn master(&self, id: MasterId) -> Option<&Master> {
        self.masters.iter().find(|m| m.id == id)
    }

    /// A look preset inside another could end up containing itself, so that is never allowed.
    pub fn has_nested_look(&self, preset: &Preset) -> bool {
        let PresetKind::Look { look } = &preset.kind else {
            return false;
        };
        look.presets.iter().any(|used| {
            used.preset == preset.id
                || matches!(
                    self.preset(used.preset).map(|p| &p.kind),
                    Some(PresetKind::Look { .. })
                )
        })
    }

    /// Picked fixtures followed by the members of `groups`, each fixture once.
    pub fn members(&self, fixtures: &[FixtureId], groups: &[GroupId]) -> Vec<FixtureId> {
        let grouped = groups.iter().filter_map(|id| self.group(*id));
        let mut seen = BTreeSet::new();
        fixtures
            .iter()
            .chain(grouped.flat_map(|g| &g.fixtures))
            .copied()
            .filter(|id| seen.insert(*id))
            .collect()
    }

    /// The attributes a preset sets when used on `fixtures`.
    pub fn coverage(&self, used: &PresetUse) -> BTreeMap<FixtureId, BTreeSet<Attribute>> {
        let mut result: BTreeMap<FixtureId, BTreeSet<Attribute>> = BTreeMap::new();
        let Some(preset) = self.preset(used.preset) else {
            return result;
        };
        match &preset.kind {
            PresetKind::Selection { .. } => {}
            PresetKind::Values { .. } => {
                for id in &used.fixtures {
                    for (id, values) in preset.values_on(*id) {
                        result.entry(id).or_default().extend(values.into_keys());
                    }
                }
            }
            PresetKind::Look { look } => {
                for inner in &look.presets {
                    for (id, attributes) in self.coverage(inner) {
                        result.entry(id).or_default().extend(attributes);
                    }
                }
                for (id, values) in &look.values {
                    result.entry(*id).or_default().extend(values.keys());
                }
            }
        }
        result
    }
}

/// JSON object keys are text, and serde does not turn them back into numbers inside a tagged
/// enum. Reading them as text first works everywhere.
mod by_fixture {
    use crate::{FixtureId, Values};
    use serde::{de::Error, Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S: Serializer>(
        map: &BTreeMap<FixtureId, Values>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        map.serialize(serializer)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<BTreeMap<FixtureId, Values>, D::Error> {
        BTreeMap::<String, Values>::deserialize(deserializer)?
            .into_iter()
            .map(|(id, values)| Ok((id.parse().map_err(D::Error::custom)?, values)))
            .collect()
    }
}
