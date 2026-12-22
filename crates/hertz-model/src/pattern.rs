//! How an effect travels across the lights: which of them go first, together and last.

use crate::FixtureId;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// Lights this close to each other on the way take the same step. Neighbours on the stage are 1.0
/// apart.
const SAME_STEP: f64 = 0.35;
/// The same for `Around`, in radians.
const SAME_ANGLE: f64 = 0.09;

/// The way over the stage as it is seen from above, with the front at the bottom.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Direction {
    /// In the order of the lights in the effect.
    #[default]
    Picked,
    /// All at once.
    Together,
    Right,
    Left,
    Front,
    Back,
    /// From the middle outwards.
    Out,
    In,
    Diagonal,
    /// Clockwise around the middle.
    Around,
    /// Mixed, but in the same order every round.
    Random,
}

/// Turns lights into steps. The same steps drive every kind of effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pattern {
    pub direction: Direction,
    /// The second half runs back over the first.
    pub mirror: bool,
    /// How many neighbouring steps become one.
    pub together: u32,
    /// Starts over after this many steps. 0 goes through all lights once.
    pub repeat: u32,
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            direction: Direction::Picked,
            mirror: false,
            together: 1,
            repeat: 0,
        }
    }
}

/// The step of each light, counted from 0, and how many there are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Steps {
    pub at: Vec<usize>,
    pub total: usize,
}

impl Pattern {
    /// The drawing side of this is `steps` in `apps/desktop/src/effects/pattern.ts`. Both are tested
    /// with `tests/patterns.json`. Zones sit closer to each other than lights, by `closeness`.
    pub fn steps(&self, lights: &[(FixtureId, [f32; 2])], closeness: f32) -> Steps {
        let keys = self.direction.keys(lights);
        let tolerance = self.direction.tolerance() * f64::from(closeness);
        let mut at = in_steps(&keys, tolerance);
        let mut total = at.iter().max().map_or(1, |last| last + 1);
        if self.mirror {
            at.iter_mut()
                .for_each(|step| *step = (*step).min(total - 1 - *step));
            total = total.div_ceil(2);
        }
        let together = self.together.max(1) as usize;
        at.iter_mut().for_each(|step| *step /= together);
        total = total.div_ceil(together);
        let repeat = self.repeat as usize;
        if repeat > 0 && repeat < total {
            at.iter_mut().for_each(|step| *step %= repeat);
            total = repeat;
        }
        Steps { at, total }
    }
}

impl Direction {
    fn tolerance(self) -> f64 {
        match self {
            Self::Picked | Self::Random => 0.0,
            Self::Around => SAME_ANGLE,
            _ => SAME_STEP,
        }
    }

    /// Where each light is along the way.
    fn keys(self, lights: &[(FixtureId, [f32; 2])]) -> Vec<f64> {
        let middle = [0, 1].map(|axis| {
            let along = lights.iter().map(|(_, place)| f64::from(place[axis]));
            let ends = along.fold(None, |ends: Option<(f64, f64)>, at| {
                Some(ends.map_or((at, at), |(low, high)| (low.min(at), high.max(at))))
            });
            ends.map_or(0.0, |(low, high)| (low + high) / 2.0)
        });
        let keys = lights.iter().enumerate().map(|(i, (id, [x, y]))| {
            let (x, y) = (f64::from(*x) - middle[0], f64::from(*y) - middle[1]);
            match self {
                Self::Picked => i as f64,
                Self::Together => 0.0,
                Self::Right => x,
                Self::Left => -x,
                Self::Front => y,
                Self::Back => -y,
                Self::Out => x.hypot(y),
                Self::In => -x.hypot(y),
                Self::Diagonal => x + y,
                Self::Around => around(x, y),
                Self::Random => f64::from(mixed(*id)),
            }
        });
        keys.collect()
    }
}

/// The angle clockwise from the top, from 0 to a whole turn.
fn around(x: f64, y: f64) -> f64 {
    let angle = (x.atan2(-y) + TAU) % TAU;
    // Rounding must not put a light at the top last.
    if angle > TAU - SAME_ANGLE / 2.0 {
        0.0
    } else {
        angle
    }
}

/// Numbers lights that are at about the same place alike, from the lowest key to the highest.
fn in_steps(keys: &[f64], tolerance: f64) -> Vec<usize> {
    let mut order: Vec<_> = (0..keys.len()).collect();
    order.sort_by(|a, b| keys[*a].total_cmp(&keys[*b]));
    let mut at = vec![0; keys.len()];
    let mut step = 0;
    let mut first = order.first().map_or(0.0, |light| keys[*light]);
    for light in order {
        if keys[light] - first > tolerance {
            step += 1;
            first = keys[light];
        }
        at[light] = step;
    }
    at
}

/// A number that looks random, and is the same in JavaScript. This is the end of MurmurHash3.
fn mixed(id: FixtureId) -> u32 {
    let mut mixed = id.wrapping_mul(0x9e37_79b1);
    mixed = (mixed ^ (mixed >> 16)).wrapping_mul(0x85eb_ca6b);
    mixed = (mixed ^ (mixed >> 13)).wrapping_mul(0xc2b2_ae35);
    mixed ^ (mixed >> 16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Case {
        name: String,
        pattern: Pattern,
        /// Other lights than the usual ones.
        lights: Option<Vec<(FixtureId, [f32; 2])>>,
        #[serde(default = "apart")]
        closeness: f32,
        steps: Vec<usize>,
        total: usize,
    }

    fn apart() -> f32 {
        1.0
    }

    #[derive(Deserialize)]
    struct Cases {
        lights: Vec<(FixtureId, [f32; 2])>,
        cases: Vec<Case>,
    }

    #[test]
    fn lights_take_their_steps_by_where_they_are() {
        let cases: Cases = serde_json::from_str(include_str!("../tests/patterns.json")).unwrap();
        for case in cases.cases {
            let steps = case
                .pattern
                .steps(&case.lights.unwrap_or(cases.lights.clone()), case.closeness);
            let expected = Steps {
                at: case.steps,
                total: case.total,
            };
            assert_eq!(steps, expected, "{}", case.name);
        }
    }

    #[test]
    fn no_lights_are_no_problem() {
        let directions = [Direction::Picked, Direction::Out, Direction::Around];
        for direction in directions {
            let pattern = Pattern {
                direction,
                mirror: true,
                together: 0,
                repeat: 3,
            };
            assert_eq!(pattern.steps(&[], 1.0).total, 1);
        }
        assert!(around(-1e-12, -1.0) < 1.0);
    }
}
