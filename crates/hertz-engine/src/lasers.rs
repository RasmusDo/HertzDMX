//! Turns a laser off before Hertz stops talking to it. Many devices keep the last values they got,
//! so a laser that is left alone could stay on.

use hertz_model::{Project, Universe, UNIVERSE_SIZE};
use std::collections::BTreeMap;

/// How many frames carry the off values, because the network can lose some of them.
pub const GOODBYE: u8 = 5;

pub type Universes = BTreeMap<u16, Universe>;

/// Where a laser is, and what turns it off.
#[derive(Debug, Clone, PartialEq)]
pub struct LaserSlots {
    pub universe: u16,
    /// The first slot, counted from 0.
    pub start: usize,
    pub off: Vec<u8>,
}

impl LaserSlots {
    fn is_at(&self, other: &Self) -> bool {
        (self.universe, self.start, self.off.len())
            == (other.universe, other.start, other.off.len())
    }

    fn write(&self, universes: &mut Universes, may_write: impl Fn(u16, usize) -> bool) {
        let slots = universes
            .entry(self.universe)
            .or_insert([0; UNIVERSE_SIZE as usize]);
        for (slot, byte) in (self.start..).zip(&self.off) {
            if may_write(self.universe, slot) {
                slots[slot] = *byte;
            }
        }
    }
}

/// The same universes with every laser turned off.
pub fn cut(universes: &Universes, lasers: &[LaserSlots]) -> Universes {
    let mut universes = universes.clone();
    for laser in lasers {
        laser.write(&mut universes, |_, _| true);
    }
    universes
}

/// Remembers the addresses that lasers have left. The real laser may still listen there.
#[derive(Default)]
pub struct Left {
    known: Vec<LaserSlots>,
    /// With the number of frames in which they win over a light that is there now.
    left: Vec<(LaserSlots, u8)>,
}

impl Left {
    /// Adds the off values of lasers that were removed, moved or replaced. They stay for as long
    /// as nothing else uses the addresses, because 0 is not off on every laser.
    pub fn follow(&mut self, universes: &mut Universes, lasers: &[LaserSlots], project: &Project) {
        let gone = self
            .known
            .iter()
            .filter(|old| !lasers.iter().any(|new| new.is_at(old)));
        for old in gone {
            self.left.retain(|(left, _)| !left.is_at(old));
            self.left.push((old.clone(), GOODBYE));
        }
        self.left
            .retain(|(old, _)| !lasers.iter().any(|new| new.is_at(old)));
        self.known = lasers.to_vec();
        if self.left.is_empty() {
            return;
        }

        #[derive(Clone, Copy, PartialEq)]
        enum Owner {
            Light,
            Laser,
        }
        let mut owners: BTreeMap<(u16, usize), Owner> = BTreeMap::new();
        for fixture in &project.fixtures {
            let length = project.mode_of(fixture).map_or(0, |m| m.channels.len());
            let start = usize::from(fixture.address) - 1;
            for slot in start..start + length {
                let owner = owners
                    .entry((fixture.universe, slot))
                    .or_insert(Owner::Light);
                if fixture.limits.is_some() {
                    *owner = Owner::Laser;
                }
            }
        }
        for (old, frames) in &mut self.left {
            old.write(universes, |universe, slot| {
                match owners.get(&(universe, slot)) {
                    None => true,
                    Some(Owner::Light) => *frames > 0,
                    Some(Owner::Laser) => false,
                }
            });
            *frames = frames.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Show;
    use serde_json::json;

    fn send(show: &mut Show, command: serde_json::Value) {
        show.apply(serde_json::from_value(command).unwrap())
            .unwrap();
    }

    fn patch(show: &mut Show, id: &str, address: u16) {
        let library = hertz_fixtures::Library::open("no such folder");
        send(
            show,
            json!({
                "type": "patch", "profile": library.get(id).unwrap(), "mode": 0, "name": "",
                "count": 1, "universe": 1, "address": address,
            }),
        );
    }

    /// A frame as the engine sends it.
    fn frame(show: &Show, left: &mut Left) -> Universe {
        let mut rendered = show.render();
        left.follow(&mut rendered.universes, &rendered.lasers, show.project());
        rendered.universes.get(&1).copied().unwrap_or([0; 512])
    }

    /// A laser that is on at 0 and off from 200, so that empty channels would turn it on.
    fn backwards() -> (Show, Left) {
        let mut show = Show::default();
        let mut project = Project::default();
        let mut laser = hertz_fixtures::builtin().remove(0);
        laser.categories = vec!["Laser".into()];
        laser.modes[0].channels[0] = hertz_model::Channel {
            ranges: vec![hertz_model::Range {
                from: 200,
                to: 255,
                label: "Laser off".into(),
                ..Default::default()
            }],
            ..hertz_model::Channel::new(hertz_model::Attribute::Control)
        };
        project.profiles.push(laser.clone());
        send(
            &mut show,
            json!({
                "type": "patch", "profile": laser, "mode": 0, "name": "", "count": 1,
                "universe": 1, "address": 10,
            }),
        );
        send(&mut show, json!({ "type": "setLasers", "on": true }));
        let mut left = Left::default();
        assert_eq!(frame(&show, &mut left)[9], 0);
        (show, left)
    }

    #[test]
    fn a_removed_or_replaced_laser_stays_off_where_it_was() {
        let changes: [fn(&mut Show); 3] = [
            |show| send(show, json!({ "type": "unpatch", "fixtures": [1] })),
            |show| *show = Show::default(),
            |show| {
                let to = json!({ "type": "readdress", "fixture": 1, "universe": 1, "address": 30 });
                send(show, to);
            },
        ];
        for change in changes {
            let (mut show, mut left) = backwards();
            change(&mut show);
            assert!(!show.snapshot().lasers);
            for _ in 0..100 {
                assert_eq!(frame(&show, &mut left)[9], 200);
            }
        }
    }

    #[test]
    fn a_new_light_gets_the_addresses_after_a_few_frames() {
        let (mut show, mut left) = backwards();
        send(&mut show, json!({ "type": "unpatch", "fixtures": [1] }));
        patch(&mut show, "generic/dimmer", 10);
        for _ in 0..GOODBYE {
            assert_eq!(frame(&show, &mut left)[9], 200);
        }
        assert_eq!(frame(&show, &mut left)[9], 0);
    }

    #[test]
    fn a_laser_that_is_there_now_is_never_written_over() {
        let (mut show, mut left) = backwards();
        send(&mut show, json!({ "type": "unpatch", "fixtures": [1] }));
        patch(&mut show, "shehds/3w-rgb-laser", 10);
        assert_eq!(frame(&show, &mut left)[9], 0);
    }

    #[test]
    fn undo_and_a_new_mode_cut_the_lasers() {
        let mut show = Show::default();
        patch(&mut show, "shehds/3w-rgb-laser", 1);
        let on = |show: &mut Show| send(show, json!({ "type": "setLasers", "on": true }));
        on(&mut show);
        send(
            &mut show,
            json!({ "type": "setMode", "fixtures": [1], "mode": 1 }),
        );
        assert!(!show.snapshot().lasers);
        on(&mut show);
        send(&mut show, json!({ "type": "undo" }));
        assert!(!show.snapshot().lasers);
        on(&mut show);
        send(
            &mut show,
            json!({ "type": "rename", "fixtures": [1], "name": "Beam" }),
        );
        assert!(show.snapshot().lasers);
    }
}
