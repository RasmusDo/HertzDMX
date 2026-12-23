//! How an effect runs over the lights, and the shapes of the effects themselves.

use crate::rig::{halves, ids, lines, Light};
use hertz_model::{
    Attribute, Blend, Curve, CurvePoint, EffectKind, FixtureId, Line, Path, Random, Shape, Time,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Travel {
    Across,
    Back,
    CenterOut,
    OutsideIn,
}

/// Lights that one effect runs over. All runs of a journey together keep the same distance between
/// neighbours, also when one half has a light more than the other.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub fixtures: Vec<FixtureId>,
    /// Where the first light is, and how many lights the longest run has.
    pub from: usize,
    pub length: usize,
    /// On the far side of the middle, so that a movement there goes the other way.
    pub mirrored: bool,
}

impl Run {
    /// Start and spread in degrees, when `spread` runs over the longest run.
    pub fn phase(&self, spread: f32) -> (f32, f32) {
        let each = spread / self.length as f32;
        (each * self.from as f32, each * self.fixtures.len() as f32)
    }
}

/// Fewer lights than this have no middle worth showing.
pub const HAS_MIDDLE: usize = 4;

pub fn travel(lights: &[&Light], how: Travel) -> Vec<Run> {
    let whole = |mut fixtures: Vec<FixtureId>, back: bool| {
        if back {
            fixtures.reverse();
        }
        vec![Run {
            from: 0,
            length: fixtures.len(),
            fixtures,
            mirrored: false,
        }]
    };
    // Two lights at the sides of a larger stage still mirror each other.
    let how = match how {
        Travel::CenterOut | Travel::OutsideIn if lights.len() < HAS_MIDDLE => Travel::Across,
        other => other,
    };
    let runs = lines(lights).into_iter().flat_map(|line| match how {
        Travel::Across | Travel::Back => whole(ids(&line), how == Travel::Back),
        Travel::CenterOut | Travel::OutsideIn => mirror(&line, how == Travel::OutsideIn),
    });
    runs.collect()
}

/// Both halves of a line, starting together in the middle or at the ends.
pub fn mirror(line: &[&Light], inwards: bool) -> Vec<Run> {
    let halves = halves(line).map(|half| ids(&half));
    let length = halves[0].len();
    let uneven = length - halves[1].len();
    let runs = halves.into_iter().enumerate().map(|(side, mut fixtures)| {
        if inwards {
            fixtures.reverse();
        }
        Run {
            // The light in the middle belongs to the first half, so the other half starts later.
            from: if side == 1 && !inwards { uneven } else { 0 },
            length,
            fixtures,
            mirrored: side == 1,
        }
    });
    runs.filter(|run| !run.fixtures.is_empty()).collect()
}

fn dimmer(points: &[(f32, f32, Line)], duration: Time) -> EffectKind {
    let points = points.iter().map(|&(x, y, line)| CurvePoint { x, y, line });
    EffectKind::Curve {
        curves: vec![Curve {
            attribute: Attribute::Dimmer,
            points: points.collect(),
        }],
        duration,
        looped: true,
        blend: Blend::Replace,
        random: None,
    }
}

/// Swells and fades between `low` and full.
pub fn swell(low: f32, beats: f32) -> EffectKind {
    quiet(low, 1.0, beats)
}

/// The same, but never brighter than `high`.
pub fn quiet(low: f32, high: f32, beats: f32) -> EffectKind {
    let points = [
        (0.0, low, Line::Smooth),
        (0.5, high, Line::Smooth),
        (1.0, low, Line::Linear),
    ];
    dimmer(&points, Time::Beats(beats))
}

/// Hits at full, then falls to `low`.
pub fn hit(low: f32, beats: f32) -> EffectKind {
    fall([1.0, low], beats)
}

pub fn fall([high, low]: [f32; 2], beats: f32) -> EffectKind {
    let fall = Line::Bezier {
        from: [0.2, 0.8],
        to: [0.4, 1.0],
    };
    let points = [(0.0, high, fall), (1.0, low, Line::Linear)];
    dimmer(&points, Time::Beats(beats))
}

/// Hits that die away within `length`, each at a beat of its own and with its own level.
pub fn hits(at: &[(f32, f32)], length: f32, beats: f32) -> EffectKind {
    let fall = Line::Bezier {
        from: [0.2, 0.8],
        to: [0.4, 1.0],
    };
    let mut points = Vec::new();
    if at.first().is_none_or(|(beat, _)| *beat > 0.0) {
        points.push((0.0, 0.0, Line::Hold));
    }
    for (i, (beat, level)) in at.iter().enumerate() {
        let next = at.get(i + 1).map_or(beats, |(next, _)| *next);
        points.push((beat / beats, *level, fall));
        points.push(((beat + length).min(next) / beats, 0.0, Line::Hold));
    }
    // Two points at one place would leave out the hit.
    for i in 1..points.len() {
        if points[i].0 <= points[i - 1].0 {
            points[i - 1].0 = points[i].0 - 0.001;
        }
    }
    dimmer(&points, Time::Beats(beats))
}

/// Flashes on lights that are hard to predict, `lights` at a time.
pub fn random_flash(per_second: f32, lights: u32) -> EffectKind {
    let every = Time::Ms(1000.0 / per_second);
    random(every, Time::Ms(FLASH_MS), lights, Line::Hold)
}

/// Lights come on here and there and die away.
pub fn random_spark(every: f32, length: f32, lights: u32) -> EffectKind {
    random(
        Time::Beats(every),
        Time::Beats(length),
        lights,
        Line::Linear,
    )
}

fn random(every: Time, length: Time, lights: u32, line: Line) -> EffectKind {
    let points = [(0.0, 1.0, line), (1.0, 0.0, Line::Hold)];
    let mut kind = dimmer(&points, length);
    if let EffectKind::Curve { random, .. } = &mut kind {
        *random = Some(Random { every, lights });
    }
    kind
}

/// Comes up from dark, and starts again at the end.
pub fn rise(beats: f32) -> EffectKind {
    let points = [(0.0, 0.0, Line::Smooth), (1.0, 1.0, Line::Linear)];
    dimmer(&points, Time::Beats(beats))
}

/// Short flashes look sharper, but lights get new values only about 40 times a second.
const FLASH_MS: f32 = 60.0;
/// Hardly any music is faster than this.
pub const FASTEST_BPM: f32 = 180.0;

/// Flashes this often in a second at any tempo, because the speed must stay below a limit even when
/// the music gets faster.
pub fn flash(per_second: f32) -> EffectKind {
    let every = 1000.0 / per_second;
    let part = (FLASH_MS / every).min(0.5);
    let points = [(0.0, 1.0, Line::Hold), (part, 0.0, Line::Hold)];
    dimmer(&points, Time::Ms(every))
}

/// Hits on every part of a beat, or as fast as `limit` allows when that could be too fast.
pub fn roll(range: [f32; 2], per_beat: f32, limit: f32) -> EffectKind {
    if per_beat * FASTEST_BPM / 60.0 <= limit {
        fall(range, 1.0 / per_beat)
    } else {
        flash(limit)
    }
}

/// Full for the first `part` of the time, then dark.
pub fn blink(part: f32, beats: f32) -> EffectKind {
    let points = [(0.0, 1.0, Line::Hold), (part, 0.0, Line::Hold)];
    dimmer(&points, Time::Beats(beats))
}

/// Flashes and dies away within the first `part` of the time.
pub fn spark(part: f32, beats: f32) -> EffectKind {
    let points = [(0.0, 1.0, Line::Linear), (part, 0.0, Line::Hold)];
    dimmer(&points, Time::Beats(beats))
}

pub fn colours(colours: &[[f32; 3]], hold: f32, fade: f32) -> EffectKind {
    EffectKind::Colour {
        colours: colours.to_vec(),
        delay: Time::Beats(hold),
        fade: Time::Beats(fade),
        style: Default::default(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    Circle,
    Eight,
    Sides,
    UpDown,
}

impl Motion {
    /// Moves around the position that the light already has.
    pub fn kind(self, size: [f32; 2], beats: f32) -> EffectKind {
        let line = |from, to| Shape::Points {
            points: vec![from, to],
        };
        let shape = match self {
            Self::Circle => Shape::Circle,
            Self::Eight => Shape::Eight,
            Self::Sides => line([-0.5, 0.0], [0.5, 0.0]),
            Self::UpDown => line([0.0, -0.5], [0.0, 0.5]),
        };
        EffectKind::Position {
            path: Path {
                shape,
                size,
                center: [0.5, 0.5],
                rotation: 0.0,
            },
            duration: Time::Beats(beats),
            relative: true,
            fan: false,
        }
    }

    /// The closest thing for a light that only tilts, or only pans.
    pub fn along_one(self, light: &Light, size: [f32; 2]) -> (Self, [f32; 2]) {
        match (self, light.has(Attribute::Pan), light.has(Attribute::Tilt)) {
            // A tilt has half the range of a pan, and more would point into the ceiling.
            (Self::Sides, false, true) => (Self::UpDown, [0.0, size[0] / 2.0]),
            (Self::UpDown, true, false) => (Self::Sides, [size[1], 0.0]),
            _ => (self, size),
        }
    }

    /// Half a round later, these two do the same thing with left and right swapped.
    pub fn mirrors(self) -> bool {
        matches!(self, Self::Eight | Self::Sides)
    }
}
