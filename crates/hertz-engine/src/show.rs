use hertz_model::{
    Attribute, ControlMap, Fixture, FixtureId, FixtureProfile, Project, Universe, Values,
    MAX_UNIVERSE, UNIVERSE_SIZE,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const HISTORY_LIMIT: usize = 200;
const MAX_BATCH: u16 = 512;
const STAGE_COLUMNS: u32 = 12;

/// Every change to a show, whether it comes from the screen, MIDI or the keyboard.
#[derive(Debug, Clone, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Command {
    Patch {
        profile: FixtureProfile,
        mode: usize,
        name: String,
        count: u16,
        universe: u16,
        /// Uses the first free block when empty.
        address: Option<u16>,
    },
    Unpatch {
        fixtures: BTreeSet<FixtureId>,
    },
    Readdress {
        fixture: FixtureId,
        universe: u16,
        address: u16,
    },
    MoveFixtures {
        fixtures: BTreeSet<FixtureId>,
        dx: f32,
        dy: f32,
    },
    SetValues {
        fixtures: BTreeSet<FixtureId>,
        values: Values,
        /// Changes with the same gesture, such as one fader drag, are undone together.
        gesture: u64,
    },
    ClearProgrammer,
    SetGrandMaster {
        value: f32,
    },
    SetBlackout {
        on: bool,
    },
    /// Shows these fixtures at full white without changing the show.
    SetHighlight {
        fixtures: BTreeSet<FixtureId>,
    },
    /// Replaces every MIDI and keyboard mapping.
    SetControls {
        controls: ControlMap,
    },
    Undo,
    Redo,
}

/// The part of the show that undo restores.
#[derive(Debug, Clone, Default, PartialEq)]
struct State {
    project: Project,
    programmer: BTreeMap<FixtureId, Values>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub project: Project,
    pub programmer: BTreeMap<FixtureId, Values>,
    pub conflicts: BTreeSet<FixtureId>,
    pub grand_master: f32,
    pub blackout: bool,
    pub highlight: BTreeSet<FixtureId>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub unsaved: bool,
}

/// What a fixture looks like right now, for the stage view.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveFixture {
    pub id: FixtureId,
    /// Red, green and blue from 0.0 to 1.0, before intensity.
    pub colour: [f32; 3],
    pub intensity: f32,
    pub pan: Option<f32>,
    pub tilt: Option<f32>,
}

#[derive(Debug, Clone, Default)]
pub struct Rendered {
    pub universes: BTreeMap<u16, Universe>,
    pub fixtures: Vec<LiveFixture>,
}

pub struct Show {
    state: State,
    saved: Project,
    grand_master: f32,
    blackout: bool,
    highlight: BTreeSet<FixtureId>,
    undo: Vec<State>,
    redo: Vec<State>,
    gesture: Option<u64>,
}

impl Default for Show {
    fn default() -> Self {
        Self::new(Project::default())
    }
}

impl Show {
    pub fn new(project: Project) -> Self {
        Self {
            saved: project.clone(),
            state: State {
                project,
                programmer: BTreeMap::new(),
            },
            grand_master: 1.0,
            blackout: false,
            highlight: BTreeSet::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            gesture: None,
        }
    }

    pub fn project(&self) -> &Project {
        &self.state.project
    }

    pub fn mark_saved(&mut self, project: Project) {
        self.saved = project;
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            project: self.state.project.clone(),
            programmer: self.state.programmer.clone(),
            conflicts: self.state.project.conflicts(),
            grand_master: self.grand_master,
            blackout: self.blackout,
            highlight: self.highlight.clone(),
            can_undo: !self.undo.is_empty(),
            can_redo: !self.redo.is_empty(),
            unsaved: self.state.project != self.saved,
        }
    }

    /// Applies a command. A refused command changes nothing.
    pub fn apply(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::SetGrandMaster { value } => self.grand_master = value.clamp(0.0, 1.0),
            Command::SetBlackout { on } => self.blackout = on,
            Command::SetHighlight { fixtures } => self.highlight = fixtures,
            Command::Undo => {
                let previous = self.undo.pop().ok_or("There is nothing to undo.")?;
                self.redo.push(std::mem::replace(&mut self.state, previous));
                self.gesture = None;
            }
            Command::Redo => {
                let next = self.redo.pop().ok_or("There is nothing to redo.")?;
                self.undo.push(std::mem::replace(&mut self.state, next));
                self.gesture = None;
            }
            edit => {
                let gesture = match &edit {
                    Command::SetValues { gesture, .. } => Some(*gesture),
                    _ => None,
                };
                let mut next = self.state.clone();
                next.edit(edit)?;
                if next == self.state {
                    return Ok(());
                }
                let same_gesture = gesture.is_some() && gesture == self.gesture;
                let previous = std::mem::replace(&mut self.state, next);
                if !same_gesture {
                    if self.undo.len() == HISTORY_LIMIT {
                        self.undo.remove(0);
                    }
                    self.undo.push(previous);
                }
                self.redo.clear();
                self.gesture = gesture;
            }
        }
        Ok(())
    }

    /// Builds one frame. Later layers win: defaults, programmer, highlight, then masters.
    pub fn render(&self) -> Rendered {
        let master = if self.blackout {
            0.0
        } else {
            self.grand_master
        };
        let mut rendered = Rendered::default();
        for fixture in &self.state.project.fixtures {
            let Some(mode) = self.state.project.mode_of(fixture) else {
                continue;
            };
            let programmed = self.state.programmer.get(&fixture.id);
            let highlighted = self.highlight.contains(&fixture.id);
            let has_dimmer = mode.has(Attribute::Dimmer);

            let mut values = Values::new();
            for channel in mode.channels.iter().filter(|c| !c.fine) {
                let attribute = channel.attribute;
                let mut value = programmed
                    .and_then(|v| v.get(&attribute))
                    .copied()
                    .unwrap_or(channel.default);
                if highlighted {
                    value = match attribute {
                        Attribute::Dimmer
                        | Attribute::Red
                        | Attribute::Green
                        | Attribute::Blue
                        | Attribute::White => 1.0,
                        Attribute::Amber | Attribute::Uv | Attribute::Strobe => 0.0,
                        Attribute::Pan | Attribute::Tilt => value,
                    };
                }
                values.insert(attribute, value);
            }
            rendered
                .fixtures
                .push(live(fixture.id, &values, has_dimmer, master));

            // A fixture without a dimmer is dimmed through its colours instead.
            for (attribute, value) in &mut values {
                if *attribute == Attribute::Dimmer || (!has_dimmer && attribute.is_colour()) {
                    *value *= master;
                }
            }

            let universe = rendered
                .universes
                .entry(fixture.universe)
                .or_insert([0; UNIVERSE_SIZE as usize]);
            for (offset, channel) in mode.channels.iter().enumerate() {
                let value = values.get(&channel.attribute).copied().unwrap_or(0.0);
                universe[usize::from(fixture.address) - 1 + offset] =
                    to_byte(value, channel.fine, mode.has_fine(channel.attribute));
            }
        }
        rendered
    }
}

fn to_byte(value: f32, fine: bool, sixteen_bit: bool) -> u8 {
    if !sixteen_bit {
        return (value * 255.0).round() as u8;
    }
    let [high, low] = ((value * 65535.0).round() as u16).to_be_bytes();
    if fine {
        low
    } else {
        high
    }
}

fn live(id: FixtureId, values: &Values, has_dimmer: bool, master: f32) -> LiveFixture {
    let get = |a| values.get(&a).copied().unwrap_or(0.0);
    let has_colour = values.keys().any(|a| a.is_colour());
    let colour = if has_colour {
        let (white, amber, uv) = (
            get(Attribute::White),
            get(Attribute::Amber),
            get(Attribute::Uv),
        );
        [
            get(Attribute::Red) + white + amber + uv * 0.4,
            get(Attribute::Green) + white + amber * 0.6,
            get(Attribute::Blue) + white + uv,
        ]
        .map(|c| c.min(1.0))
    } else {
        [1.0; 3]
    };
    let dimmer = if has_dimmer {
        get(Attribute::Dimmer)
    } else {
        1.0
    };
    LiveFixture {
        id,
        colour,
        intensity: dimmer * master,
        pan: values.get(&Attribute::Pan).copied(),
        tilt: values.get(&Attribute::Tilt).copied(),
    }
}

impl State {
    fn edit(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::Patch {
                profile,
                mode,
                name,
                count,
                universe,
                address,
            } => self.patch(profile, mode, name.trim(), count, universe, address)?,
            Command::Unpatch { fixtures } => {
                self.project.fixtures.retain(|f| !fixtures.contains(&f.id));
                self.programmer.retain(|id, _| !fixtures.contains(id));
                let project = &mut self.project;
                let used: BTreeSet<_> = project.fixtures.iter().map(|f| &f.profile_id).collect();
                project.profiles.retain(|p| used.contains(&p.id));
            }
            Command::Readdress {
                fixture,
                universe,
                address,
            } => {
                let fixture = self
                    .project
                    .fixtures
                    .iter_mut()
                    .find(|f| f.id == fixture)
                    .ok_or("That fixture is no longer in the project.")?;
                fixture.universe = universe;
                fixture.address = address;
                self.project.validate().map_err(|e| e.to_string())?;
            }
            Command::MoveFixtures { fixtures, dx, dy } => {
                for f in &mut self.project.fixtures {
                    if fixtures.contains(&f.id) {
                        f.x += dx;
                        f.y += dy;
                    }
                }
            }
            Command::SetValues {
                fixtures, values, ..
            } => {
                for id in fixtures {
                    let Some(mode) = self
                        .project
                        .fixture(id)
                        .and_then(|f| self.project.mode_of(f))
                    else {
                        continue;
                    };
                    for (attribute, value) in &values {
                        if mode.has(*attribute) {
                            self.programmer
                                .entry(id)
                                .or_default()
                                .insert(*attribute, value.clamp(0.0, 1.0));
                        }
                    }
                }
            }
            Command::ClearProgrammer => self.programmer.clear(),
            Command::SetControls { controls } => {
                controls.validate().map_err(|e| e.to_string())?;
                self.project.controls = controls;
            }
            Command::SetGrandMaster { .. }
            | Command::SetBlackout { .. }
            | Command::SetHighlight { .. }
            | Command::Undo
            | Command::Redo => unreachable!("handled in Show::apply"),
        }
        Ok(())
    }

    fn patch(
        &mut self,
        profile: FixtureProfile,
        mode: usize,
        name: &str,
        count: u16,
        universe: u16,
        address: Option<u16>,
    ) -> Result<(), String> {
        if !(1..=MAX_BATCH).contains(&count) {
            return Err(format!("Add between 1 and {MAX_BATCH} fixtures at a time."));
        }
        if !(1..=MAX_UNIVERSE).contains(&universe) {
            return Err(format!("Universe must be between 1 and {MAX_UNIVERSE}."));
        }
        let footprint = profile
            .modes
            .get(mode)
            .ok_or("That fixture mode does not exist.")?
            .footprint();
        let needed = u32::from(footprint) * u32::from(count);
        let too_long =
            || format!("{count} fixtures need {needed} channels, which do not fit there.");
        if needed == 0 || needed > u32::from(UNIVERSE_SIZE) {
            return Err(too_long());
        }
        let start = match address {
            Some(address) => address,
            None => self
                .project
                .next_free_address(universe, needed as u16)
                .ok_or_else(too_long)?,
        };
        if start == 0 || u32::from(start) + needed - 1 > u32::from(UNIVERSE_SIZE) {
            return Err(too_long());
        }

        let name = if name.is_empty() { &profile.name } else { name }.to_owned();
        let first_id = self
            .project
            .fixtures
            .iter()
            .map(|f| f.id)
            .max()
            .unwrap_or(0)
            + 1;
        for i in 0..count {
            let slot = self.project.fixtures.len() as u32;
            self.project.fixtures.push(Fixture {
                id: first_id + u32::from(i),
                name: if count == 1 {
                    name.clone()
                } else {
                    format!("{name} {}", i + 1)
                },
                profile_id: profile.id.clone(),
                mode,
                universe,
                address: start + i * footprint,
                x: (slot % STAGE_COLUMNS) as f32,
                y: (slot / STAGE_COLUMNS) as f32,
            });
        }
        if !self.project.profiles.iter().any(|p| p.id == profile.id) {
            self.project.profiles.push(profile);
        }
        self.project.validate().map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Attribute::*;

    fn patch(show: &mut Show, id: &str, count: u16, address: Option<u16>) -> Result<(), String> {
        let profile = hertz_fixtures::builtin()
            .into_iter()
            .find(|p| p.id == id)
            .unwrap();
        show.apply(Command::Patch {
            profile,
            mode: 0,
            name: "Par".into(),
            count,
            universe: 1,
            address,
        })
    }

    fn set(show: &mut Show, id: FixtureId, values: &[(Attribute, f32)], gesture: u64) {
        show.apply(Command::SetValues {
            fixtures: [id].into(),
            values: values.iter().copied().collect(),
            gesture,
        })
        .unwrap();
    }

    fn channels(show: &Show, range: std::ops::Range<usize>) -> Vec<u8> {
        show.render().universes[&1][range].to_vec()
    }

    #[test]
    fn values_reach_the_patched_channels() {
        let mut show = Show::default();
        patch(&mut show, "generic/rgb", 2, Some(10)).unwrap();
        set(&mut show, 2, &[(Red, 1.0), (Blue, 0.5), (Dimmer, 1.0)], 1);
        assert_eq!(channels(&show, 9..15), [0, 0, 0, 255, 0, 128]);
        assert_eq!(show.project().fixtures[1].name, "Par 2");
    }

    #[test]
    fn free_address_skips_used_channels() {
        let mut show = Show::default();
        patch(&mut show, "generic/rgb", 1, Some(3)).unwrap();
        patch(&mut show, "generic/rgb", 1, None).unwrap();
        assert_eq!(show.project().fixtures[1].address, 6);
        assert!(show.snapshot().conflicts.is_empty());
        patch(&mut show, "generic/rgb", 1, Some(5)).unwrap();
        assert_eq!(show.snapshot().conflicts, [1, 2, 3].into());
    }

    #[test]
    fn refused_commands_change_nothing() {
        let mut show = Show::default();
        assert!(patch(&mut show, "generic/rgb", 1, Some(511)).is_err());
        assert!(patch(&mut show, "generic/rgb", 171, None).is_err());
        assert!(patch(&mut show, "generic/rgb", 1, Some(0)).is_err());
        patch(&mut show, "generic/rgb", 1, Some(510)).unwrap();
        assert!(show
            .apply(Command::Readdress {
                fixture: 1,
                universe: 1,
                address: 511
            })
            .is_err());
        assert_eq!(show.project().fixtures[0].address, 510);
    }

    #[test]
    fn masters_scale_dimmers_or_colours_but_never_position() {
        let mut show = Show::default();
        patch(&mut show, "generic/moving-head-rgbw", 1, Some(1)).unwrap();
        patch(&mut show, "generic/rgb", 1, Some(10)).unwrap();
        set(&mut show, 1, &[(Dimmer, 1.0), (Red, 1.0), (Pan, 0.25)], 1);
        set(&mut show, 2, &[(Red, 1.0)], 2);
        show.apply(Command::SetGrandMaster { value: 0.5 }).unwrap();
        // Pan 0.25 and tilt 0.5 as 16-bit values, then dimmer and colours.
        assert_eq!(
            channels(&show, 0..12),
            [0x40, 0x00, 0x80, 0x00, 128, 255, 255, 255, 0, 128, 0, 0]
        );
        show.apply(Command::SetHighlight {
            fixtures: [2].into(),
        })
        .unwrap();
        show.apply(Command::SetBlackout { on: true }).unwrap();
        assert_eq!(
            channels(&show, 0..12),
            [0x40, 0x00, 0x80, 0x00, 0, 255, 255, 255, 0, 0, 0, 0]
        );
    }

    #[test]
    fn one_fader_drag_is_one_undo_step() {
        let mut show = Show::default();
        patch(&mut show, "generic/dimmer", 1, None).unwrap();
        for value in [0.1, 0.5, 1.0] {
            set(&mut show, 1, &[(Dimmer, value)], 7);
        }
        set(&mut show, 1, &[(Dimmer, 0.2)], 8);
        assert_eq!(channels(&show, 0..1), [51]);
        show.apply(Command::Undo).unwrap();
        assert_eq!(channels(&show, 0..1), [255]);
        show.apply(Command::Undo).unwrap();
        assert_eq!(channels(&show, 0..1), [0]);
        show.apply(Command::Redo).unwrap();
        assert_eq!(channels(&show, 0..1), [255]);
    }

    #[test]
    fn removing_a_fixture_can_be_undone_and_tracks_unsaved_work() {
        let mut show = Show::default();
        patch(&mut show, "generic/rgb", 1, None).unwrap();
        show.mark_saved(show.project().clone());
        assert!(!show.snapshot().unsaved);
        show.apply(Command::Unpatch {
            fixtures: [1].into(),
        })
        .unwrap();
        assert!(show.project().profiles.is_empty() && show.snapshot().unsaved);
        show.apply(Command::Undo).unwrap();
        assert!(!show.snapshot().unsaved);
    }
}
