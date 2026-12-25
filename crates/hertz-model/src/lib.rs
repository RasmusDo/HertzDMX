//! Shared types for a Hertz show. This crate knows nothing about files, networks or screens.

mod control;
mod effect;
mod find_tubes;
mod find_zones;
mod laser;
mod look;
mod media;
mod music;
mod output;
mod pattern;
mod profile;
mod shared;
mod tempo;
mod timeline;
mod touch;
mod zone;

pub use control::*;
pub use effect::*;
pub use laser::*;
pub use look::*;
pub use media::*;
pub use music::*;
pub use output::*;
pub use pattern::*;
pub use profile::*;

use serde::{Deserialize, Serialize};
pub use shared::Shared;
use std::collections::{BTreeMap, BTreeSet};
pub use tempo::*;
pub use timeline::*;
pub use touch::*;
pub use zone::*;

pub const UNIVERSE_SIZE: u16 = 512;
pub const MAX_UNIVERSE: u16 = 256;
/// Raise this in every build that saves something new, even when old projects still open. An older
/// Hertz would otherwise open the project, drop what it does not know and lose it on the next save.
/// Each new version needs an upgrade step in `hertz-project`.
pub const PROJECT_VERSION: u32 = 12;

/// The smallest and largest that a light can be drawn, so that it can always be seen and clicked.
pub const STAGE_SIZES: std::ops::RangeInclusive<f32> = 0.5..=4.0;

pub type FixtureId = u32;
pub type Universe = [u8; UNIVERSE_SIZE as usize];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fixture {
    pub id: FixtureId,
    pub name: String,
    pub profile_id: String,
    pub mode: usize,
    /// 1 to 256.
    pub universe: u16,
    /// 1 to 512.
    pub address: u16,
    /// Position on the 2D stage view, in grid units.
    pub x: f32,
    pub y: f32,
    /// How large it is drawn on the stage view, where 1.0 is normal. Its place stays the same.
    #[serde(default = "normal_size")]
    pub size: f32,
    #[serde(default)]
    pub orientation: Orientation,
    /// Where it is listed. Empty is the top of the list.
    #[serde(default)]
    pub folder: String,
    /// Makes this fixture a laser. The engine adds them to every light that its profile calls one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<LaserLimits>,
}

fn normal_size() -> f32 {
    1.0
}

/// How a moving light hangs. Everything else in Hertz works as if it stood upright.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Orientation {
    pub invert_pan: bool,
    pub invert_tilt: bool,
    /// Pan does what tilt normally does, before either is inverted.
    pub swap: bool,
}

impl Orientation {
    pub fn apply(self, values: &mut Values) {
        let pairs = [
            (Attribute::Pan, Attribute::Tilt),
            (Attribute::Pan2, Attribute::Tilt2),
        ];
        for (across, up) in pairs {
            let (pan, tilt) = (values.get(&across), values.get(&up));
            let (pan, tilt) = if self.swap { (tilt, pan) } else { (pan, tilt) };
            let turn = |value: Option<&f32>, inverted: bool| {
                value.map(|value| if inverted { 1.0 - value } else { *value })
            };
            let new = [
                (across, turn(pan, self.invert_pan)),
                (up, turn(tilt, self.invert_tilt)),
            ];
            for (attribute, value) in new {
                if let Some(value) = value {
                    values.insert(attribute, value);
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub version: u32,
    /// Copies of every profile in use, so the file opens on any computer.
    pub profiles: Vec<FixtureProfile>,
    pub fixtures: Vec<Fixture>,
    #[serde(default)]
    pub controls: ControlMap,
    #[serde(default)]
    pub groups: Vec<Group>,
    #[serde(default)]
    pub presets: Vec<Shared<Preset>>,
    #[serde(default)]
    pub scenes: Vec<Shared<Scene>>,
    #[serde(default)]
    pub masters: Vec<Master>,
    #[serde(default)]
    pub timelines: Vec<Shared<Timeline>>,
    /// How long presets take to appear when used live.
    #[serde(default)]
    pub preset_fade: Time,
    #[serde(default)]
    pub palettes: Vec<Palette>,
    #[serde(default)]
    pub touch_pages: Vec<TouchPage>,
    /// Every audio file the show uses. Saving packs them into the project file.
    #[serde(default)]
    pub media: Vec<MediaFile>,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: PROJECT_VERSION,
            profiles: Vec::new(),
            fixtures: Vec::new(),
            controls: ControlMap::default(),
            groups: Vec::new(),
            presets: Vec::new(),
            scenes: Vec::new(),
            masters: Vec::new(),
            timelines: Vec::new(),
            preset_fade: Time::default(),
            palettes: Vec::new(),
            touch_pages: Vec::new(),
            media: Vec::new(),
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ModelError {
    #[error("Fixture \"{0}\" uses a profile or mode that is not in the project.")]
    MissingProfile(String),
    #[error("Universe must be between 1 and {MAX_UNIVERSE}.")]
    Universe,
    #[error("\"{0}\" does not fit in its universe at address {1}.")]
    Address(String, u16),
    #[error("The project has too many fixtures.")]
    TooMany,
    #[error("Two fixtures share the ID {0}.")]
    DuplicateId(FixtureId),
    #[error("Two {0} share a number, or one has none.")]
    BadId(&'static str),
    #[error("The preset \"{0}\" contains another look preset.")]
    NestedPreset(String),
    #[error("The fixture profile \"{0}\" is not valid.")]
    BadProfile(String),
    #[error("The limits of the laser \"{0}\" are not valid.")]
    BadLimits(String),
    #[error("The timeline \"{0}\" is not valid.")]
    BadTimeline(String),
    #[error("The touch page \"{0}\" is not valid.")]
    BadTouchPage(String),
    #[error("The audio file \"{0}\" is in the project twice.")]
    DuplicateMedia(String),
    #[error(transparent)]
    Control(#[from] ControlError),
}

impl Project {
    pub fn mode_of(&self, fixture: &Fixture) -> Option<&Mode> {
        self.profiles
            .iter()
            .find(|p| p.id == fixture.profile_id)?
            .modes
            .get(fixture.mode)
    }

    /// Gives every laser limits, for shows from before Hertz had them.
    pub fn limit_lasers(&mut self) {
        let profiles = self.profiles.iter().filter(|p| p.is_laser());
        let lasers: BTreeSet<&str> = profiles.map(|p| p.id.as_str()).collect();
        for fixture in &mut self.fixtures {
            if lasers.contains(fixture.profile_id.as_str()) {
                fixture.limits.get_or_insert_default();
            }
        }
    }

    pub fn fixture(&self, id: FixtureId) -> Option<&Fixture> {
        self.fixtures.iter().find(|f| f.id == id)
    }

    /// Checks everything the engine relies on.
    pub fn validate(&self) -> Result<(), ModelError> {
        for profile in &self.profiles {
            if !profile.is_valid() {
                return Err(ModelError::BadProfile(profile.name.clone()));
            }
        }
        let mut ids = BTreeSet::new();
        for fixture in &self.fixtures {
            if fixture.id > MAX_FIXTURE_ID {
                return Err(ModelError::TooMany);
            }
            if !ids.insert(fixture.id) {
                return Err(ModelError::DuplicateId(fixture.id));
            }
            let mode = self
                .mode_of(fixture)
                .ok_or_else(|| ModelError::MissingProfile(fixture.name.clone()))?;
            if fixture.limits.is_some_and(|limits| !limits.is_valid()) {
                return Err(ModelError::BadLimits(fixture.name.clone()));
            }
            if !(1..=MAX_UNIVERSE).contains(&fixture.universe) {
                return Err(ModelError::Universe);
            }
            let end = u32::from(fixture.address) + u32::from(mode.footprint()) - 1;
            if fixture.address == 0 || end > u32::from(UNIVERSE_SIZE) {
                return Err(ModelError::Address(fixture.name.clone(), fixture.address));
            }
        }
        self.controls.validate()?;
        unique("groups", self.groups.iter().map(|g| g.id))?;
        unique("presets", self.presets.iter().map(|p| p.id))?;
        unique("scenes", self.scenes.iter().map(|s| s.id))?;
        unique("masters", self.masters.iter().map(|m| m.id))?;
        unique("palettes", self.palettes.iter().map(|p| p.id))?;
        unique("touch pages", self.touch_pages.iter().map(|p| p.id))?;
        for page in &self.touch_pages {
            if !page.is_valid() {
                return Err(ModelError::BadTouchPage(page.name.clone()));
            }
        }
        for scene in &self.scenes {
            unique("steps", scene.steps.iter().map(|s| s.id))?;
        }
        unique("timelines", self.timelines.iter().map(|t| t.id))?;
        for timeline in &self.timelines {
            if !timeline.is_valid() {
                return Err(ModelError::BadTimeline(timeline.settings.name.clone()));
            }
        }
        let mut media = BTreeSet::new();
        for file in &self.media {
            if !media.insert(&file.id) {
                return Err(ModelError::DuplicateMedia(file.name.clone()));
            }
        }
        for preset in &self.presets {
            if self.has_nested_look(preset) {
                return Err(ModelError::NestedPreset(preset.name.clone()));
            }
        }
        Ok(())
    }

    /// Fixtures that share at least one channel with another fixture.
    pub fn conflicts(&self) -> BTreeSet<FixtureId> {
        let mut owners: BTreeMap<(u16, u16), FixtureId> = BTreeMap::new();
        let mut result = BTreeSet::new();
        for fixture in &self.fixtures {
            let Some(mode) = self.mode_of(fixture) else {
                continue;
            };
            for channel in fixture.address..fixture.address + mode.footprint() {
                if let Some(other) = owners.insert((fixture.universe, channel), fixture.id) {
                    result.extend([other, fixture.id]);
                }
            }
        }
        result
    }

    /// First address in `universe` with `length` free channels in a row.
    pub fn next_free_address(&self, universe: u16, length: u16) -> Option<u16> {
        let mut used = [false; UNIVERSE_SIZE as usize];
        for fixture in self.fixtures.iter().filter(|f| f.universe == universe) {
            let start = usize::from(fixture.address) - 1;
            let footprint = self.mode_of(fixture).map_or(0, |m| m.channels.len());
            used[start..start + footprint].fill(true);
        }
        used.windows(usize::from(length))
            .position(|w| w.iter().all(|taken| !taken))
            .map(|i| i as u16 + 1)
    }
}

fn unique(what: &'static str, ids: impl Iterator<Item = u32>) -> Result<(), ModelError> {
    let mut seen = BTreeSet::from([0]);
    for id in ids {
        if !seen.insert(id) {
            return Err(ModelError::BadId(what));
        }
    }
    Ok(())
}
