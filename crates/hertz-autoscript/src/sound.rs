//! Which lights can react to the music in the room, and what they can do.

use crate::colours::schemes;
use crate::rig::{full, Colour, Kind, Light, Rig};
use hertz_engine::{Role, SoundLight, SoundRig};
use hertz_model::Project;
use std::collections::BTreeSet;

/// Degrees from straight up towards the front of the stage, as in the position "Forward".
const LEAN: f32 = 35.0;
/// How far the first and the last moving light point outwards, in degrees.
const FAN: f32 = 25.0;
/// How far moving lights go to each side, and up and down.
const SWING: [f32; 2] = [40.0, 20.0];

/// Everything that gives light but lasers, which need someone who decides where they point.
pub fn sound_rig(project: &Project) -> SoundRig {
    let rig = Rig::new(project, &BTreeSet::new());
    SoundRig {
        lights: rig.lights.iter().map(sound_light).collect(),
        schemes: schemes().into_iter().map(|s| s.colours).collect(),
    }
}

fn sound_light(light: &Light) -> SoundLight {
    let role = match light.kind {
        Kind::Strobe => Role::Strobe,
        Kind::Blinder => Role::Blinder,
        Kind::Blacklight => Role::Blacklight,
        Kind::Mover => Role::Mover,
        Kind::Wash => Role::Wash,
    };
    let wheel = (light.colour == Colour::Wheel).then(|| (light.wheel_channel(), light.wheel()));
    let several = light.zones.len() > 1;
    SoundLight {
        id: light.id,
        role,
        on: full(light),
        across: light.across,
        zones: if several { light.zones.clone() } else { vec![] },
        whites: light.white_zones.clone(),
        aim: light
            .turn([light.across * FAN, LEAN])
            .map(|part| part + 0.5),
        swing: light.turn(SWING.map(|degrees| degrees * light.head.size())),
        wheel,
    }
}
