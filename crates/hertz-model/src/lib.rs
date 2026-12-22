//! Shared types for a Hertz show. This crate knows nothing about files, networks or screens.

mod control;

pub use control::*;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const UNIVERSE_SIZE: u16 = 512;
pub const MAX_UNIVERSE: u16 = 256;
/// Raise this, and add an upgrade step in `hertz-project`, when saved data changes shape.
pub const PROJECT_VERSION: u32 = 1;

pub type FixtureId = u32;
pub type Universe = [u8; UNIVERSE_SIZE as usize];

/// What a channel does. Shows store values by attribute, never by channel number, so a fixture
/// can be moved or swapped without rebuilding the show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Attribute {
    Dimmer,
    Red,
    Green,
    Blue,
    White,
    Amber,
    Uv,
    Pan,
    Tilt,
    Strobe,
}

impl Attribute {
    pub fn is_colour(self) -> bool {
        matches!(
            self,
            Self::Red | Self::Green | Self::Blue | Self::White | Self::Amber | Self::Uv
        )
    }
}

/// Attribute values from 0.0 to 1.0.
pub type Values = BTreeMap<Attribute, f32>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub attribute: Attribute,
    /// True for the second, low byte of a 16-bit attribute.
    #[serde(default)]
    pub fine: bool,
    /// Resting value from 0.0 to 1.0.
    #[serde(default)]
    pub default: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mode {
    pub name: String,
    pub channels: Vec<Channel>,
}

impl Mode {
    pub fn has(&self, attribute: Attribute) -> bool {
        self.channels.iter().any(|c| c.attribute == attribute)
    }

    pub fn has_fine(&self, attribute: Attribute) -> bool {
        self.channels
            .iter()
            .any(|c| c.attribute == attribute && c.fine)
    }

    pub fn footprint(&self) -> u16 {
        self.channels.len() as u16
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FixtureProfile {
    pub id: String,
    pub manufacturer: String,
    pub name: String,
    pub modes: Vec<Mode>,
}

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
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: PROJECT_VERSION,
            profiles: Vec::new(),
            fixtures: Vec::new(),
            controls: ControlMap::default(),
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
    #[error("Two fixtures share the ID {0}.")]
    DuplicateId(FixtureId),
    #[error("The fixture profile \"{0}\" is not valid.")]
    BadProfile(String),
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

    pub fn fixture(&self, id: FixtureId) -> Option<&Fixture> {
        self.fixtures.iter().find(|f| f.id == id)
    }

    /// Checks everything the engine relies on.
    pub fn validate(&self) -> Result<(), ModelError> {
        for profile in &self.profiles {
            let ok = !profile.modes.is_empty()
                && profile.modes.iter().all(|m| {
                    (1..=UNIVERSE_SIZE as usize).contains(&m.channels.len())
                        && m.channels.iter().all(|c| (0.0..=1.0).contains(&c.default))
                });
            if !ok {
                return Err(ModelError::BadProfile(profile.name.clone()));
            }
        }
        let mut ids = BTreeSet::new();
        for fixture in &self.fixtures {
            if !ids.insert(fixture.id) {
                return Err(ModelError::DuplicateId(fixture.id));
            }
            let mode = self
                .mode_of(fixture)
                .ok_or_else(|| ModelError::MissingProfile(fixture.name.clone()))?;
            if !(1..=MAX_UNIVERSE).contains(&fixture.universe) {
                return Err(ModelError::Universe);
            }
            let end = u32::from(fixture.address) + u32::from(mode.footprint()) - 1;
            if fixture.address == 0 || end > u32::from(UNIVERSE_SIZE) {
                return Err(ModelError::Address(fixture.name.clone(), fixture.address));
            }
        }
        self.controls.validate()?;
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

/// Somewhere DMX can be sent. `send` runs on the frame loop, so it must never block.
pub trait DmxOutput: Send {
    fn label(&self) -> String;
    /// The show universe this output carries.
    fn universe(&self) -> u16;
    fn send(&mut self, data: &Universe) -> std::io::Result<()>;
}
