//! How an effect travels across the lights: which of them go first, together and last.

use crate::{fixture_of, zone_of, FixtureId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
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
    /// Along the first row from the back, and then along the next one the other way.
    Rows,
    /// Clockwise around the middle, and outwards at the same time.
    Spiral,
}

/// What a light does between its turns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Turns {
    /// The next round follows without a gap.
    #[default]
    Onward,
    /// Every second round runs the other way.
    BackAndForth,
    /// Every round starts anew for all lights, so what has begun stays until the end of the round.
    StartOver,
}

impl Turns {
    fn is_onward(&self) -> bool {
        *self == Self::Onward
    }
}

/// Every light runs the pattern through its own zones, instead of all zones being one large picture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Inside {
    /// Which lights start first when they do not all start together.
    pub order: Direction,
    /// Degrees of one cycle, divided over the lights like `Phase::spread`. 0 keeps them in step.
    pub offset: f32,
    /// Every second light runs the other way.
    pub alternate: bool,
}

impl Default for Inside {
    fn default() -> Self {
        Self {
            order: Direction::Right,
            offset: 0.0,
            alternate: false,
        }
    }
}

/// Turns lights into steps. The same steps drive every kind of effect.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pattern {
    pub direction: Direction,
    /// The second half runs back over the first.
    pub mirror: bool,
    /// How many neighbouring steps become one.
    pub together: u32,
    /// Starts over after this many steps. 0 goes through all lights once.
    pub repeat: u32,
    /// Only for effects with `zones`. Lights without zones are one step each then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside: Option<Inside>,
    #[serde(skip_serializing_if = "Turns::is_onward")]
    pub turns: Turns,
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            direction: Direction::Picked,
            mirror: false,
            together: 1,
            repeat: 0,
            inside: None,
            turns: Turns::Onward,
        }
    }
}

/// The step of each light, counted from 0, and how many there are.
#[derive(Debug, Clone, PartialEq)]
pub struct Steps {
    pub at: Vec<usize>,
    /// The most that any light has, for a pattern inside each light.
    pub total: usize,
    /// How far along the way each one is, from 0.0 to below 1.0. Inside each light, this is the way
    /// through its own zones.
    pub part: Vec<f32>,
    /// The same for the way from light to light. 0.0 without `inside`.
    pub light: Vec<f32>,
    /// The `part` of the last one on the way that each one is on.
    pub last: Vec<f32>,
}

type Placed = (FixtureId, [f32; 2]);

impl Pattern {
    /// The drawing side of this is `steps` in `apps/desktop/src/effects/pattern.ts`. Both are tested
    /// with `tests/patterns.json`. Zones sit closer to each other than lights, by `closeness`.
    pub fn steps(&self, lights: &[Placed], closeness: f32) -> Steps {
        let zoned = || lights.iter().any(|(id, _)| zone_of(*id).is_some());
        if let Some(inside) = self.inside.filter(|_| zoned()) {
            return self.steps_inside(inside, lights, closeness);
        }
        let (at, total) = self.along(lights, closeness);
        Steps {
            part: parts(&at, total),
            light: vec![0.0; at.len()],
            last: vec![last_part(total); at.len()],
            at,
            total,
        }
    }

    fn steps_inside(&self, inside: Inside, units: &[Placed], closeness: f32) -> Steps {
        let mut lights: Vec<(FixtureId, Vec<usize>)> = Vec::new();
        let mut known = BTreeMap::new();
        for (unit, (id, _)) in units.iter().enumerate() {
            let light = fixture_of(*id);
            let index = *known.entry(light).or_insert(lights.len());
            if index == lights.len() {
                lights.push((light, Vec::new()));
            }
            lights[index].1.push(unit);
        }
        let zones = |of_light: &[usize]| of_light.iter().map(|unit| units[*unit]).collect();
        let zones: Vec<Vec<Placed>> = lights.iter().map(|(_, units)| zones(units)).collect();
        let places = lights.iter().zip(&zones);
        let places: Vec<_> = places
            .map(|((light, _), zones)| (*light, middle(zones).map(|at| at as f32)))
            .collect();
        let between = Self {
            direction: inside.order,
            ..Self::default()
        };
        let (turns, count) = between.along(&places, 1.0);
        let late = parts(&turns, count);

        let mut steps = Steps {
            at: vec![0; units.len()],
            total: 1,
            part: vec![0.0; units.len()],
            light: vec![0.0; units.len()],
            last: vec![0.0; units.len()],
        };
        for (index, (_, own)) in lights.iter().enumerate() {
            let (mut at, total) = self.along(&zones[index], closeness);
            if inside.alternate && turns[index] % 2 == 1 {
                at.iter_mut().for_each(|step| *step = total - 1 - *step);
            }
            steps.total = steps.total.max(total);
            for ((unit, step), part) in own.iter().zip(&at).zip(parts(&at, total)) {
                steps.at[*unit] = *step;
                steps.part[*unit] = part;
                steps.light[*unit] = late[index];
                steps.last[*unit] = last_part(total);
            }
        }
        steps
    }

    /// The steps of these lights or zones as one picture.
    fn along(&self, lights: &[Placed], closeness: f32) -> (Vec<usize>, usize) {
        let keys = self.direction.keys(lights, f64::from(closeness));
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
        (at, total)
    }
}

impl Direction {
    fn tolerance(self) -> f64 {
        match self {
            Self::Picked | Self::Random => 0.0,
            Self::Around | Self::Spiral => SAME_ANGLE,
            _ => SAME_STEP,
        }
    }

    /// Where each light is along the way.
    fn keys(self, lights: &[Placed], closeness: f64) -> Vec<f64> {
        let middle = middle(lights);
        let from_middle = |axis: usize| {
            let away = move |(_, place): &Placed| f64::from(place[axis]) - middle[axis];
            lights.iter().map(away).collect::<Vec<_>>()
        };
        let (xs, ys) = (from_middle(0), from_middle(1));
        let rows = match self {
            Self::Rows => in_steps(&ys, SAME_STEP * closeness),
            _ => vec![0; lights.len()],
        };
        // More than the way along one row, so that the next one follows after it.
        let width = xs.iter().fold(0.0_f64, |most, x| most.max(x.abs())) * 2.0 + 1.0;
        let reach = xs.iter().zip(&ys).map(|(x, y)| x.hypot(*y));
        let reach = reach.fold(0.0_f64, f64::max).max(f64::MIN_POSITIVE);
        let keys = lights.iter().enumerate().map(|(i, (id, _))| {
            let (x, y) = (xs[i], ys[i]);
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
                Self::Rows if rows[i] % 2 == 1 => rows[i] as f64 * width - x,
                Self::Rows => rows[i] as f64 * width + x,
                // The middle itself has no angle.
                Self::Spiral if x.hypot(y) < 1e-6 => 0.0,
                Self::Spiral => around(x, y) + x.hypot(y) / reach * TAU,
            }
        });
        keys.collect()
    }
}

/// The middle between the outermost lights.
fn middle(lights: &[Placed]) -> [f64; 2] {
    [0, 1].map(|axis| {
        let along = lights.iter().map(|(_, place)| f64::from(place[axis]));
        let ends = along.fold(None, |ends: Option<(f64, f64)>, at| {
            Some(ends.map_or((at, at), |(low, high)| (low.min(at), high.max(at))))
        });
        ends.map_or(0.0, |(low, high)| (low + high) / 2.0)
    })
}

fn parts(at: &[usize], total: usize) -> Vec<f32> {
    at.iter().map(|step| *step as f32 / total as f32).collect()
}

fn last_part(total: usize) -> f32 {
    (total - 1) as f32 / total as f32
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
            assert_eq!(
                (steps.at, steps.total),
                (case.steps, case.total),
                "{}",
                case.name
            );
        }
    }

    #[test]
    fn lights_with_more_zones_take_as_long_as_others() {
        // A bar of four zones, one of two, and a light without zones.
        let bar = |light, zones: u16, x: f32| {
            (0..zones).map(move |i| (crate::zone_id(light, i + 1), [x + f32::from(i) * 0.2, 0.0]))
        };
        let units: Vec<_> = bar(1, 4, 0.0)
            .chain(bar(2, 2, 2.0))
            .chain([(3, [4.0, 0.0])])
            .collect();
        let pattern = Pattern {
            direction: Direction::Right,
            inside: Some(Inside {
                offset: 180.0,
                ..Inside::default()
            }),
            ..Pattern::default()
        };
        let steps = pattern.steps(&units, 0.2);
        assert_eq!(steps.at, [0, 1, 2, 3, 0, 1, 0]);
        assert_eq!(steps.part, [0.0, 0.25, 0.5, 0.75, 0.0, 0.5, 0.0]);
        let third = 1.0 / 3.0;
        let late = [0.0, 0.0, 0.0, 0.0, third, third, 2.0 * third];
        assert_eq!(steps.light, late);
        assert_eq!(steps.last, [0.75, 0.75, 0.75, 0.75, 0.5, 0.5, 0.0]);

        // Whole lights have nothing inside, so they go one after the other as always.
        let whole = [(1, [0.0, 0.0]), (2, [1.0, 0.0])];
        assert_eq!(pattern.steps(&whole, 1.0).at, [0, 1]);
    }

    #[test]
    fn no_lights_are_no_problem() {
        let directions = [Direction::Picked, Direction::Rows, Direction::Spiral];
        for direction in directions {
            let pattern = Pattern {
                direction,
                mirror: true,
                together: 0,
                repeat: 3,
                inside: Some(Inside::default()),
                turns: Turns::BackAndForth,
            };
            assert_eq!(pattern.steps(&[], 1.0).total, 1);
        }
        assert!(around(-1e-12, -1.0) < 1.0);
    }
}
