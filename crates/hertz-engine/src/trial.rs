//! Shows on the real light what a changed fixture profile would do, before it is saved.

use crate::layers::Source;
use crate::show::Rendered;
use hertz_model::{Attribute, FixtureId, Mode, Project, Values, UNIVERSE_SIZE};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Trial {
    pub fixture: FixtureId,
    /// Used for this light instead of its own mode.
    pub mode: Mode,
    /// Lights up this zone, counted from 1, and keeps the rest dark. 0 is the whole light. Without
    /// it, the light is ready to try single channels: dimmers and shutters are open, colours are off.
    pub zone: Option<u16>,
    /// Bytes for single channels, by their place in the mode.
    #[serde(default)]
    pub levels: Vec<(u16, u8)>,
}

impl Trial {
    /// Nothing may get around the limits of a laser, so it cannot be tried.
    pub fn check(&self, project: &Project) -> Result<(), String> {
        let fixture = project
            .fixture(self.fixture)
            .ok_or("That light is no longer in the project.")?;
        let profile = project.profiles.iter().find(|p| p.id == fixture.profile_id);
        if fixture.limits.is_some() || profile.is_none_or(|p| p.is_laser()) {
            return Err("Channels of a laser cannot be tried by themselves.".into());
        }
        let known = project.mode_of(fixture);
        let fits = known.is_some_and(|mode| mode.footprint() == self.mode.footprint());
        if fits && self.mode.is_valid() {
            Ok(())
        } else {
            Err("Those channels do not fit this light.".into())
        }
    }

    /// Replaces what the show says for this light. Masters and blackout still count.
    pub fn render(
        &self,
        project: &Project,
        masters: &BTreeMap<FixtureId, f32>,
        rendered: &mut Rendered,
    ) {
        // The light can have changed since the trial started.
        let Some(fixture) = project.fixture(self.fixture) else {
            return;
        };
        if self.check(project).is_err() {
            return;
        }
        let master = masters.get(&self.fixture).copied().unwrap_or(1.0);
        let mut bytes = self.bytes(master);
        if master > 0.0 {
            for (slot, level) in &self.levels {
                if let Some(byte) = bytes.get_mut(usize::from(*slot)) {
                    *byte = *level;
                }
            }
        }
        let start = usize::from(fixture.address) - 1;
        let slots = start..start + bytes.len();
        let empty = || [0; UNIVERSE_SIZE as usize];
        let universe = rendered.universes.entry(fixture.universe);
        universe.or_insert_with(empty)[slots.clone()].copy_from_slice(&bytes);
        let sources = rendered.sources.entry(fixture.universe);
        sources.or_insert_with(empty)[slots].fill(Source::Held as u8);
    }

    fn bytes(&self, master: f32) -> Vec<u8> {
        let mut parts = self.mode.resting_parts();
        let (light, zones) = (&mut parts.rest, &mut parts.zones);
        self.mode.highlight_in(None, light);
        for (values, zone) in zones.iter_mut().zip(1..) {
            self.mode.highlight_in(Some(zone), values);
            if self.zone.is_some_and(|wanted| wanted > 0 && wanted != zone) {
                without(values, |a| a == Attribute::Dimmer);
            }
        }
        if self.zone.is_some_and(|zone| zone > 0) && !zones.is_empty() {
            without(light, |a| a == Attribute::Dimmer);
        }
        if self.zone.is_none() {
            let all = zones.iter_mut().chain([&mut *light]);
            all.for_each(|values| without(values, Attribute::is_colour));
        }
        if zones.is_empty() {
            let mut light = parts.rest;
            if !self.mode.has(Attribute::Dimmer) {
                light.remove(&Attribute::Dimmer);
            }
            self.mode.apply_master(&mut light, master);
            return self.mode.encode(&light);
        }
        let masters = vec![1.0; zones.len()];
        self.mode.settle(light, zones, master, &masters);
        self.mode.encode_zones(light, zones)
    }
}

fn without(values: &mut Values, off: impl Fn(Attribute) -> bool) {
    let values = values.iter_mut().filter(|(attribute, _)| off(**attribute));
    values.for_each(|(_, value)| *value = 0.0);
}
