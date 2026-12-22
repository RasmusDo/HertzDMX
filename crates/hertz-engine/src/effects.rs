//! Works out what an effect does to a fixture at one moment.

use crate::clock::{Clocks, Origin};
use crate::layers::Layer;
use hertz_model::{
    Attribute, Blend, CurvePoint, Effect, EffectKind, Line, MasterId, Path, Project, Shape, Time,
    MAIN_MASTER,
};
use std::f32::consts::TAU;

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

/// How often the first fixture has gone round since the effect started, before `phase.start`.
pub fn cycles(effect: &Effect, clocks: &Clocks, origin: &Origin, masters: Masters) -> f64 {
    let (beat, speed) = masters.of(effect);
    let (length, colours) = match &effect.kind {
        EffectKind::Colour {
            colours,
            delay,
            fade,
        } => (
            colour_step(*delay, *fade, clocks, beat).1,
            colours.len().max(1) as f64,
        ),
        EffectKind::Curve { duration, .. } | EffectKind::Position { duration, .. } => {
            (*duration, 1.0)
        }
    };
    let steps = match length {
        Time::Ms(ms) if ms > 0.0 => origin.ms(clocks, speed) / f64::from(ms),
        Time::Beats(beats) if beats > 0.0 => origin.beats(clocks, beat) / f64::from(beats),
        _ => 0.0,
    };
    steps / colours
}

/// The part of a step that holds its colour, and the length of the whole step.
fn colour_step(delay: Time, fade: Time, clocks: &Clocks, beat: MasterId) -> (f32, Time) {
    // Milliseconds become beats when only one of the two follows the beat.
    match (delay, fade) {
        (Time::Ms(hold), Time::Ms(change)) => {
            let (hold, change) = (hold.max(0.0), change.max(0.0));
            (hold / (hold + change), Time::Ms(hold + change))
        }
        (hold, change) => {
            let beats = |time| match time {
                Time::Ms(ms) => ms.max(0.0) * clocks.beats_per_ms(beat) as f32,
                Time::Beats(beats) => beats.max(0.0),
            };
            let (hold, change) = (beats(hold), beats(change));
            (hold / (hold + change), Time::Beats(hold + change))
        }
    }
}

pub fn apply(
    effect: &Effect,
    layer: &mut Layer,
    project: &Project,
    clocks: &Clocks,
    origin: &Origin,
    masters: Masters,
) {
    let fixtures = project.members(&effect.fixtures, &effect.groups);
    let cycles = cycles(effect, clocks, origin, masters);
    let count = fixtures.len() as f32;
    let behind =
        |i: usize| f64::from((effect.phase.start + effect.phase.spread * i as f32 / count) / 360.0);

    match &effect.kind {
        EffectKind::Colour {
            colours,
            delay,
            fade,
        } => {
            if colours.is_empty() {
                return;
            }
            let (hold, _) = colour_step(*delay, *fade, clocks, masters.of(effect).0);
            for (i, id) in fixtures.iter().enumerate() {
                let at = wrap(cycles - behind(i)) * colours.len() as f32;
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
            ..
        } => {
            for (i, id) in fixtures.iter().enumerate() {
                let x = if *looped {
                    wrap(cycles - behind(i))
                } else {
                    (cycles - behind(i)).clamp(0.0, 1.0) as f32
                };
                for curve in curves {
                    let Some(below) = layer.get(*id, curve.attribute) else {
                        continue;
                    };
                    let value = sample(&curve.points, x);
                    let value = match blend {
                        Blend::Replace => value,
                        Blend::Highest => value.max(below),
                        Blend::Relative => below + value - 0.5,
                    };
                    layer.set(*id, curve.attribute, value);
                }
            }
        }
        EffectKind::Position { path, relative, .. } => {
            for (i, id) in fixtures.iter().enumerate() {
                let offset = position(path, wrap(cycles - behind(i)));
                for (axis, attribute) in [Attribute::Pan, Attribute::Tilt].into_iter().enumerate() {
                    let Some(below) = layer.get(*id, attribute) else {
                        continue;
                    };
                    let center = if *relative { below } else { path.center[axis] };
                    layer.set(*id, attribute, center + offset[axis]);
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
    let mix = match from.line {
        Line::Linear => t,
        Line::Smooth => t * t * (3.0 - 2.0 * t),
        Line::Hold => 0.0,
        Line::Bezier { from, to } => bezier(from, to, t),
    };
    lerp(from.y, to.y, mix)
}

/// CSS `cubic-bezier`: finds the point on the curve at time `x` and returns its height.
fn bezier(a: [f32; 2], b: [f32; 2], x: f32) -> f32 {
    let axis = |a: f32, b: f32, t: f32| {
        let u = 1.0 - t;
        3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
    };
    // Time only moves forward when the control points stay within the segment.
    let (ax, bx) = (a[0].clamp(0.0, 1.0), b[0].clamp(0.0, 1.0));
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..20 {
        let middle = (low + high) / 2.0;
        if axis(ax, bx, middle) < x {
            low = middle;
        } else {
            high = middle;
        }
    }
    axis(a[1], b[1], (low + high) / 2.0)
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
