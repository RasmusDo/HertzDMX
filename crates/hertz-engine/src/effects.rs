//! Works out what an effect does to a fixture at one moment.

use crate::clock::{Clocks, Origin};
use crate::layers::Layer;
use hertz_model::{
    Attribute, Blend, Cast, CurvePoint, Effect, EffectId, EffectKind, MasterId, Path, Project,
    Random, Shape, Steps, Time, MAIN_MASTER,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::sync::Arc;

/// The masters of the scene an effect plays in.
#[derive(Debug, Clone, Copy, Default)]
pub struct Masters {
    pub beat: Option<MasterId>,
    pub speed: Option<MasterId>,
}

impl Masters {
    /// The beat and speed master of an effect. Its own come first, then the scene's, then the main ones.
    fn of(self, effect: &Effect) -> (MasterId, MasterId) {
        let beat = effect.beat_master.or(self.beat).unwrap_or(MAIN_MASTER);
        let speed = effect.speed_master.or(self.speed).unwrap_or(MAIN_MASTER);
        (beat, speed)
    }
}

/// Which lights and zones each effect moves, and in which order. That only changes with the project,
/// and working it out for every frame would take most of the time in a show with many zones.
#[derive(Debug, Default)]
pub struct Casts(RefCell<BTreeMap<EffectId, Vec<Planned>>>);

type Planned = (Effect, Arc<(Cast, Steps)>);

impl Casts {
    /// Has to be called for every change of the project.
    pub fn forget(&mut self) {
        self.0.get_mut().clear();
    }

    pub fn of(&self, effect: &Effect, project: &Project) -> Arc<(Cast, Steps)> {
        let mut casts = self.0.borrow_mut();
        // Effects of different scenes can have the same number.
        let known = casts.entry(effect.id).or_default();
        if let Some((_, cast)) = known.iter().find(|(e, _)| e == effect) {
            return cast.clone();
        }
        let cast = project.cast(effect);
        let steps = effect.pattern.steps(&cast.units, cast.closeness);
        let new = Arc::new((cast, steps));
        known.push((effect.clone(), new.clone()));
        new
    }
}

/// The show as it is now, with what is known about it. It goes along through every layer.
#[derive(Debug, Clone, Copy)]
pub struct Known<'a> {
    pub project: &'a Project,
    pub casts: &'a Casts,
}

/// How many lights and zones an effect moves.
pub fn cast_size(effect: &Effect, project: &Project) -> usize {
    project.cast(effect).members.len()
}

/// How often the first fixture has gone round since the effect started, before `phase.start`.
/// For random curves, how often lights were picked.
pub fn cycles(effect: &Effect, clocks: &Clocks, origin: &Origin, masters: Masters) -> f64 {
    let (beat, speed) = masters.of(effect);
    let (parts, colours) = match &effect.kind {
        EffectKind::Colour {
            colours,
            delay,
            fade,
        } => ([*delay, *fade], colours.len().max(1) as f64),
        EffectKind::Curve {
            random: Some(random),
            ..
        } => ([random.every, Time::Ms(0.0)], 1.0),
        EffectKind::Curve { duration, .. } | EffectKind::Position { duration, .. } => {
            ([*duration, Time::Ms(0.0)], 1.0)
        }
    };
    let (mut beats, mut ms) = (0.0, 0.0);
    for part in parts {
        match part {
            Time::Beats(length) => beats += f64::from(length.max(0.0)),
            Time::Ms(length) => ms += f64::from(length.max(0.0)),
        }
    }
    let follows_beat = parts.iter().any(|part| matches!(part, Time::Beats(_)));
    let steps = if beats + ms == 0.0 {
        0.0
    } else if follows_beat {
        origin.steps(clocks, beat, beats, ms)
    } else {
        origin.ms(clocks, speed) / ms
    };
    steps / colours
}

/// The part of a step that holds its colour.
fn hold(delay: Time, fade: Time, clocks: &Clocks, beat: MasterId) -> f32 {
    // Milliseconds become beats when only one of the two follows the beat.
    let (hold, change) = match (delay, fade) {
        (Time::Ms(hold), Time::Ms(change)) => (hold.max(0.0), change.max(0.0)),
        (hold, change) => (beats(hold, clocks, beat), beats(change, clocks, beat)),
    };
    hold / (hold + change)
}

fn beats(time: Time, clocks: &Clocks, beat: MasterId) -> f32 {
    match time {
        Time::Ms(ms) => ms.max(0.0) * clocks.beats_per_ms(beat) as f32,
        Time::Beats(beats) => beats.max(0.0),
    }
}

/// Looking further back than this for pulses that still run would take too long. Only pulses that
/// last hundreds of times longer than the time between them are cut short by it.
const MOST_PICKS: usize = 512;

/// The pulses of a random curve that run on each unit of the cast, as places along the curve below 1.0 with
/// the newest first. Empty for any other effect.
fn pulses(
    effect: &Effect,
    Cast { units, .. }: &Cast,
    clocks: &Clocks,
    origin: &Origin,
    masters: Masters,
) -> Vec<Vec<f32>> {
    let EffectKind::Curve {
        duration,
        random: Some(Random { every, lights }),
        ..
    } = &effect.kind
    else {
        return Vec::new();
    };
    let mut pulses = vec![Vec::new(); units.len()];
    let (interval, length) = match (*every, *duration) {
        (Time::Ms(every), Time::Ms(length)) => (every, length),
        (every, length) => {
            let beat = masters.of(effect).0;
            (beats(every, clocks, beat), beats(length, clocks, beat))
        }
    };
    if units.is_empty() || interval <= 0.0 || length <= 0.0 {
        return pulses;
    }
    // Two effects on different lights must not pick in the same order.
    let ids = units.iter().map(|(id, _)| u64::from(*id));
    let seed = ids.fold(u64::from(effect.id), |seed, id| scramble(seed ^ id));
    let deck = Deck::new(seed, units.len(), *lights as usize);
    let now = cycles(effect, clocks, origin, masters);
    // Just before the beat that the effect starts on, nothing is picked yet.
    let newest = now.floor() as i64;
    let mut round = None;
    for pick in (0..=newest).rev().take(MOST_PICKS) {
        let place = ((now - pick as f64) * f64::from(interval / length)) as f32;
        if place >= 1.0 {
            break;
        }
        let (number, at) = (pick as u64 / deck.picks, pick as u64 % deck.picks);
        let (_, order) = match round.take() {
            Some((known, order)) if known == number => round.insert((number, order)),
            _ => round.insert((number, deck.order(number))),
        };
        let first = at as usize * deck.together;
        for light in &order[first..first + deck.together] {
            pulses[*light].push(place);
        }
    }
    pulses
}

/// How far each unit of the cast of a random curve is along it, in its newest pulse. 1.0 waits for
/// its turn. Empty for any other effect.
pub fn places(
    effect: &Effect,
    cast: &Cast,
    clocks: &Clocks,
    origin: &Origin,
    masters: Masters,
) -> Vec<f32> {
    let pulses = pulses(effect, cast, clocks, origin, masters);
    let newest = pulses.iter().map(|of_light| of_light.first());
    newest.map(|place| place.copied().unwrap_or(1.0)).collect()
}

/// The height of a light with several pulses at once. A light that waits is at the end of the
/// curve. The pulse that goes furthest above that counts, and the one furthest below, so that an
/// old pulse does not end with a jump when the light is picked again.
fn overlap(points: &[CurvePoint], pulses: &[f32]) -> f32 {
    let rest = sample(points, 1.0);
    let away = pulses.iter().map(|place| sample(points, *place) - rest);
    let (up, down) = away.fold((0.0_f32, 0.0_f32), |(up, down), away| {
        (up.max(away), down.min(away))
    });
    rest + up + down
}

/// Shuffles the lights like cards, so that every light gets its turn before one comes back. The
/// order depends on nothing but the numbers here, so a jump in a timeline finds the same lights.
struct Deck {
    seed: u64,
    lights: usize,
    together: usize,
    /// How often a shuffled deck can be picked from.
    picks: u64,
}

impl Deck {
    fn new(seed: u64, lights: usize, together: usize) -> Self {
        let together = together.clamp(1, lights);
        Self {
            seed,
            lights,
            together,
            picks: (lights / together) as u64,
        }
    }

    fn shuffled(&self, round: u64) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.lights).collect();
        order.sort_by_cached_key(|light| {
            scramble(scramble(self.seed ^ scramble(round)) ^ *light as u64)
        });
        order
    }

    /// The same, but the first lights are other ones than the last of the round before, as long as
    /// there are enough. Those last ones stay in place, or the next round would not know them.
    fn order(&self, round: u64) -> Vec<usize> {
        let mut order = self.shuffled(round);
        let last = (self.picks as usize - 1) * self.together..self.picks as usize * self.together;
        if round == 0 || self.picks == 1 {
            return order;
        }
        let before = self.shuffled(round - 1);
        let recent = &before[last.clone()];
        for first in 0..self.together {
            if !recent.contains(&order[first]) {
                continue;
            }
            let other = (self.together..self.lights)
                .find(|at| !last.contains(at) && !recent.contains(&order[*at]));
            if let Some(other) = other {
                order.swap(first, other);
            }
        }
        order
    }
}

/// Turns a number into one that looks random. This is SplitMix64.
fn scramble(number: u64) -> u64 {
    let mut mixed = number.wrapping_add(0x9e37_79b9_7f4a_7c15);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}

pub fn apply(
    effect: &Effect,
    layer: &mut Layer,
    (cast, steps): &(Cast, Steps),
    clocks: &Clocks,
    origin: &Origin,
    masters: Masters,
) {
    let cycles = cycles(effect, clocks, origin, masters);
    let behind = |unit: usize| {
        let offset = effect.pattern.inside.map_or(0.0, |inside| inside.offset);
        let degrees = effect.phase.start + effect.phase.spread * steps.part[unit];
        f64::from((degrees + offset * steps.light[unit]) / 360.0)
    };

    match &effect.kind {
        EffectKind::Colour {
            colours,
            delay,
            fade,
        } => {
            if colours.is_empty() {
                return;
            }
            let colours = layer.in_palette(colours);
            let hold = hold(*delay, *fade, clocks, masters.of(effect).0);
            for (id, unit) in &cast.members {
                let at = wrap(cycles - behind(*unit)) * colours.len() as f32;
                let index = (at as usize).min(colours.len() - 1);
                let within = at - index as f32;
                let mix = if within > hold {
                    (within - hold) / (1.0 - hold)
                } else {
                    0.0
                };
                let next = colours[(index + 1) % colours.len()];
                layer.set_colour(
                    *id,
                    std::array::from_fn(|c| lerp(colours[index][c], next[c], mix)),
                );
            }
        }
        EffectKind::Curve {
            curves,
            looped,
            blend,
            random,
            ..
        } => {
            let pulses = pulses(effect, cast, clocks, origin, masters);
            for (id, unit) in &cast.members {
                let x = if *looped {
                    wrap(cycles - behind(*unit))
                } else {
                    (cycles - behind(*unit)).clamp(0.0, 1.0) as f32
                };
                for curve in curves {
                    let value = match random {
                        Some(_) => overlap(&curve.points, &pulses[*unit]),
                        None => sample(&curve.points, x),
                    };
                    for part in layer.parts(*id) {
                        let Some(below) = layer.get(part, curve.attribute) else {
                            continue;
                        };
                        let value = match blend {
                            Blend::Replace => value,
                            Blend::Highest => value.max(below),
                            Blend::Relative => below + value - 0.5,
                        };
                        layer.set_part(part, curve.attribute, value);
                    }
                }
            }
        }
        EffectKind::Position { path, relative, .. } => {
            for (id, unit) in &cast.members {
                let offset = position(path, wrap(cycles - behind(*unit)));
                for (axis, attribute) in [Attribute::Pan, Attribute::Tilt].into_iter().enumerate() {
                    for part in layer.parts(*id) {
                        let Some(below) = layer.get(part, attribute) else {
                            continue;
                        };
                        let center = if *relative { below } else { path.center[axis] };
                        layer.set_part(part, attribute, center + offset[axis]);
                    }
                }
            }
        }
    }
}

fn wrap(cycles: f64) -> f32 {
    let x = cycles.rem_euclid(1.0) as f32;
    // Rounding to f32 can reach 1.0, which is the start of the next cycle.
    if x < 1.0 {
        x
    } else {
        0.0
    }
}

pub fn lerp(from: f32, to: f32, mix: f32) -> f32 {
    if mix >= 1.0 {
        return to;
    }
    from + (to - from) * mix
}

pub fn sample(points: &[CurvePoint], x: f32) -> f32 {
    let next = points.iter().position(|p| p.x > x).unwrap_or(points.len());
    let Some(from) = next.checked_sub(1).map(|i| points[i]) else {
        return points.first().map_or(0.0, |p| p.y);
    };
    let Some(to) = points.get(next) else {
        return from.y;
    };
    let t = (x - from.x) / (to.x - from.x);
    lerp(from.y, to.y, from.line.mix(t))
}

/// Offset from the center of the path at `x`, which runs from 0.0 to 1.0.
fn position(path: &Path, x: f32) -> [f32; 2] {
    const SQUARE: [[f32; 2]; 4] = [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
    let [x, y] = match &path.shape {
        Shape::Circle => [(x * TAU).cos() / 2.0, (x * TAU).sin() / 2.0],
        Shape::Eight => [(x * TAU).sin() / 2.0, (x * 2.0 * TAU).sin() / 2.0],
        Shape::Square => corner(&SQUARE, x),
        Shape::Points { points } => corner(points, x),
    };
    let (x, y) = (x * path.size[0], y * path.size[1]);
    let (sin, cos) = path.rotation.to_radians().sin_cos();
    [x * cos - y * sin, x * sin + y * cos]
}

fn corner(points: &[[f32; 2]], x: f32) -> [f32; 2] {
    if points.is_empty() {
        return [0.0; 2];
    }
    let at = x * points.len() as f32;
    let index = (at as usize).min(points.len() - 1);
    let next = points[(index + 1) % points.len()];
    std::array::from_fn(|axis| lerp(points[index][axis], next[axis], at - index as f32))
}
