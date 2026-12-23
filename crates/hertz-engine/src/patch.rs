//! Adding lights and changing how they are patched.

use crate::show::{Command, State};
use hertz_model::{
    Fixture, FixtureId, FixtureProfile, LaserLimits, Look, Mode, Orientation, Project,
    MAX_UNIVERSE, STAGE_SIZES, UNIVERSE_SIZE,
};
use serde::{Deserialize, Serialize};

const MAX_BATCH: usize = 512;
const STAGE_COLUMNS: u32 = 12;
const GONE: &str = "That fixture is no longer in the project.";

/// Where a row of lights goes.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub universe: u16,
    /// Uses the first free addresses when empty.
    pub address: Option<u16>,
    /// Unused channels between two lights.
    #[serde(default)]
    pub gap: u16,
    /// Goes on in the next universe when this one is full, instead of refusing.
    #[serde(default)]
    pub overflow: bool,
}

/// Where a light would end up.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Planned {
    pub id: FixtureId,
    pub name: String,
    pub universe: u16,
    pub address: u16,
    pub channels: u16,
    /// Shares channels with another light.
    pub clash: bool,
}

/// What adding or readdressing lights would do, without doing it.
pub fn plan(project: Project, command: Command) -> Result<Vec<Planned>, String> {
    if !matches!(
        command,
        Command::Patch { .. } | Command::ReaddressAll { .. }
    ) {
        return Err("Only new lights and new addresses can be shown in advance.".into());
    }
    let before = project.fixtures.clone();
    let mut state = State {
        project,
        programmer: Look::default(),
    };
    state.edit(command)?;
    let clashes = state.project.conflicts();
    let changed = state
        .project
        .fixtures
        .iter()
        .filter(|f| !before.contains(f));
    Ok(changed
        .map(|f| Planned {
            id: f.id,
            name: f.name.clone(),
            universe: f.universe,
            address: f.address,
            channels: state.project.mode_of(f).map_or(1, |m| m.footprint()),
            clash: clashes.contains(&f.id),
        })
        .collect())
}

/// The project as these edits would leave it, without doing them. Live control does not belong here.
pub fn edited(project: &Project, edits: Vec<Command>) -> Result<Project, String> {
    let mut state = State {
        project: project.clone(),
        programmer: Look::default(),
    };
    edits.into_iter().try_for_each(|edit| state.edit(edit))?;
    Ok(state.project)
}

impl State {
    pub fn patch(
        &mut self,
        mut profile: FixtureProfile,
        mode: usize,
        name: &str,
        count: u16,
        place: Place,
    ) -> Result<(), String> {
        let count = usize::from(count);
        if !(1..=MAX_BATCH).contains(&count) {
            return Err(format!("Add between 1 and {MAX_BATCH} fixtures at a time."));
        }
        let footprint = profile
            .modes
            .get(mode)
            .ok_or("That fixture mode does not exist.")?
            .footprint();
        let mut place = self.start(place, &vec![footprint; count])?;
        let fixtures = &self.project.fixtures;
        let first_id = fixtures.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let id = profile.id.clone();
        if profile.is_laser() {
            profile.start_dark();
        }
        let name = if name.is_empty() { &profile.name } else { name }.to_owned();
        if !self.project.profiles.iter().any(|p| p.id == id) {
            self.project.profiles.push(profile);
        }
        for i in 0..count {
            let (universe, address) = self.next(&mut place, footprint, i == 0)?;
            let slot = self.project.fixtures.len() as u32;
            self.project.fixtures.push(Fixture {
                id: first_id + i as u32,
                name: numbered(&name, i, count),
                profile_id: id.clone(),
                mode,
                universe,
                address,
                x: (slot % STAGE_COLUMNS) as f32,
                y: (slot / STAGE_COLUMNS) as f32,
                size: 1.0,
                orientation: Orientation::default(),
                folder: String::new(),
                limits: None,
            });
        }
        self.project.limit_lasers();
        self.check()
    }

    /// Gives lights new addresses, in the order given.
    pub fn readdress(&mut self, ids: &[FixtureId], place: Place) -> Result<(), String> {
        let mut footprints = Vec::with_capacity(ids.len());
        let mut moving = Vec::with_capacity(ids.len());
        for id in ids {
            let fixtures = &mut self.project.fixtures;
            let index = fixtures.iter().position(|f| f.id == *id).ok_or(GONE)?;
            let mode = self.project.mode_of(&self.project.fixtures[index]);
            footprints.push(mode.map_or(1, |m| m.footprint()));
            // Taken out, so that a light can move into channels that the others leave.
            moving.push((index, self.project.fixtures.remove(index)));
        }
        let mut place = self.start(place, &footprints)?;
        let mut moved = Vec::with_capacity(moving.len());
        for (i, (_, fixture)) in moving.iter_mut().enumerate() {
            (fixture.universe, fixture.address) = self.next(&mut place, footprints[i], i == 0)?;
            self.project.fixtures.push(fixture.clone());
            moved.push(fixture.clone());
        }
        // Back to where they were in the list.
        let left = self.project.fixtures.len() - moved.len();
        self.project.fixtures.truncate(left);
        for ((index, _), fixture) in moving.into_iter().zip(moved).rev() {
            self.project.fixtures.insert(index, fixture);
        }
        self.check()
    }

    pub fn move_addresses(&mut self, ids: &[FixtureId], by: i32) -> Result<(), String> {
        for id in ids {
            let fixture = self.fixture_mut(*id)?;
            let address = i32::from(fixture.address).saturating_add(by);
            // 0 is no address, so the check below refuses it.
            fixture.address = u16::try_from(address).unwrap_or(0);
        }
        self.check()
    }

    pub fn rename(&mut self, ids: &[FixtureId], name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Give the lights a name.".into());
        }
        for (i, id) in ids.iter().enumerate() {
            self.fixture_mut(*id)?.name = numbered(name, i, ids.len());
        }
        Ok(())
    }

    pub fn set_mode(&mut self, ids: &[FixtureId], mode: usize) -> Result<(), String> {
        for id in ids {
            self.fixture_mut(*id)?.mode = mode;
        }
        self.check()
    }

    /// Gives every light with the profile `from` a changed version of it.
    pub fn adjust(&mut self, from: &str, profile: FixtureProfile) -> Result<(), String> {
        let Project {
            profiles, fixtures, ..
        } = &mut self.project;
        let place = profiles.iter().position(|p| p.id == from).ok_or(GONE)?;
        // The new version can already be here, on other lights.
        let new = profile.id.clone();
        let changes = |id: &str| id == from || id == new;
        let is_limited = |f: &Fixture| f.limits.is_some() && changes(&f.profile_id);
        if fixtures.iter().any(is_limited) || profiles[place].is_laser() || profile.is_laser() {
            return Err(
                "Lasers cannot be adjusted, because their limits need the channels as they are."
                    .into(),
            );
        }
        let footprints =
            |p: &FixtureProfile| -> Vec<_> { p.modes.iter().map(Mode::footprint).collect() };
        let wanted = footprints(&profile);
        let mut old = profiles.iter().filter(|p| changes(&p.id));
        if !profile.is_valid() || old.any(|p| footprints(p) != wanted) {
            return Err("An adjusted light has to keep its modes and channels.".into());
        }
        for fixture in fixtures.iter_mut().filter(|f| changes(&f.profile_id)) {
            fixture.profile_id.clone_from(&new);
        }
        profiles[place] = profile;
        let mut slot = 0..;
        profiles.retain(|p| slot.next() == Some(place) || p.id != new);
        self.check()
    }

    pub fn set_orientation(
        &mut self,
        ids: &[FixtureId],
        orientation: Orientation,
    ) -> Result<(), String> {
        for id in ids {
            self.fixture_mut(*id)?.orientation = orientation;
        }
        Ok(())
    }

    pub fn set_folder(&mut self, ids: &[FixtureId], folder: &str) -> Result<(), String> {
        for id in ids {
            self.fixture_mut(*id)?.folder = folder.trim().into();
        }
        Ok(())
    }

    /// Changes the limits of lasers. Without limits, a light is no longer treated as a laser, which
    /// only works for lights that the library does not call one.
    pub fn set_limits(
        &mut self,
        ids: &[FixtureId],
        limits: Option<LaserLimits>,
    ) -> Result<(), String> {
        if limits.is_some_and(|limits| !limits.is_valid()) {
            return Err("Those laser limits are not valid.".into());
        }
        for id in ids {
            self.fixture_mut(*id)?.limits = limits;
        }
        self.project.limit_lasers();
        Ok(())
    }

    pub fn place_on_stage(&mut self, positions: &[(FixtureId, f32, f32)]) -> Result<(), String> {
        for (id, x, y) in positions {
            let fixture = self.fixture_mut(*id)?;
            (fixture.x, fixture.y) = (*x, *y);
        }
        Ok(())
    }

    pub fn set_size(&mut self, ids: &[FixtureId], size: f32) -> Result<(), String> {
        if !STAGE_SIZES.contains(&size) {
            return Err("A light can be drawn from half to four times its normal size.".into());
        }
        for id in ids {
            self.fixture_mut(*id)?.size = size;
        }
        Ok(())
    }

    fn fixture_mut(&mut self, id: FixtureId) -> Result<&mut Fixture, String> {
        let mut fixtures = self.project.fixtures.iter_mut();
        fixtures.find(|f| f.id == id).ok_or_else(|| GONE.into())
    }

    fn check(&self) -> Result<(), String> {
        self.project.validate().map_err(|e| e.to_string())
    }

    /// Chooses the first address for lights that have to stay together in one universe.
    fn start(&self, mut place: Place, footprints: &[u16]) -> Result<Place, String> {
        if !(1..=MAX_UNIVERSE).contains(&place.universe) {
            return Err(format!("Universe must be between 1 and {MAX_UNIVERSE}."));
        }
        if place.overflow {
            return Ok(place);
        }
        let lights: u32 = footprints.iter().map(|f| u32::from(*f)).sum();
        let gaps = u32::from(place.gap) * footprints.len().saturating_sub(1) as u32;
        let needed = lights + gaps;
        let count = footprints.len();
        let full = || format!("{count} fixtures need {needed} channels, which do not fit there.");
        if needed == 0 || needed > u32::from(UNIVERSE_SIZE) {
            return Err(full());
        }
        if place.address.is_none() {
            let free = self
                .project
                .next_free_address(place.universe, needed as u16);
            place.address = Some(free.ok_or_else(full)?);
        }
        let start = place.address.unwrap_or(0);
        if start == 0 || u32::from(start) + needed - 1 > u32::from(UNIVERSE_SIZE) {
            return Err(full());
        }
        Ok(place)
    }

    /// The universe and address for the next light. Moves `place` on to the one after it.
    fn next(&self, place: &mut Place, footprint: u16, first: bool) -> Result<(u16, u16), String> {
        let gap = if first { 0 } else { place.gap };
        while place.universe <= MAX_UNIVERSE && (1..=UNIVERSE_SIZE).contains(&footprint) {
            let address = match place.address {
                Some(address) => Some(address)
                    .filter(|start| (1..=UNIVERSE_SIZE + 1 - footprint).contains(start)),
                None => {
                    let length = footprint.saturating_add(gap).min(UNIVERSE_SIZE);
                    let free = self.project.next_free_address(place.universe, length);
                    free.map(|start| start + length - footprint)
                }
            };
            if let Some(address) = address {
                if place.address.is_some() {
                    place.address =
                        Some(address.saturating_add(footprint).saturating_add(place.gap));
                }
                return Ok((place.universe, address));
            }
            if !place.overflow || place.address == Some(0) {
                break;
            }
            place.universe += 1;
            place.address = place.address.map(|_| 1);
        }
        Err("The fixtures do not fit there.".into())
    }
}

fn numbered(name: &str, index: usize, count: usize) -> String {
    if count == 1 {
        name.into()
    } else {
        format!("{name} {}", index + 1)
    }
}
