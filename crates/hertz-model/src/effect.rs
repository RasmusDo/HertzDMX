//! Effects: animations that run on top of fixed values.

use crate::{Attribute, FixtureId, GroupId, MasterId, Pattern, Time, Values};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub type EffectId = u32;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Effect {
    /// Unique within one look. 0 asks the engine for a new number.
    #[serde(default)]
    pub id: EffectId,
    /// In the order the effect travels.
    #[serde(default)]
    pub fixtures: Vec<FixtureId>,
    /// Fixtures added to these groups later join the effect.
    #[serde(default)]
    pub groups: Vec<GroupId>,
    /// Every zone takes a step of its own, like a light. Without this, the zones of a light do the
    /// same, also when only some of them are in the effect.
    #[serde(default)]
    pub zones: bool,
    #[serde(default)]
    pub phase: Phase,
    #[serde(default)]
    pub pattern: Pattern,
    /// Falls back to the scene's master, then to the main one.
    #[serde(default)]
    pub beat_master: Option<MasterId>,
    #[serde(default)]
    pub speed_master: Option<MasterId>,
    /// Without this, the effect plays all the time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub during: Option<During>,
    /// Stays in the look without doing anything.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub muted: bool,
    pub kind: EffectKind,
}

/// The part of a loop in which an effect plays, in beats of its beat master. It starts from its
/// beginning every time, and leaves the lights to everything below for the rest of the loop.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct During {
    pub start: f32,
    pub length: f32,
    /// How long the whole loop is.
    pub every: f32,
    #[serde(default)]
    pub fade_in: f32,
    #[serde(default)]
    pub fade_out: f32,
    /// How strong it is at the start and at the end, from 0.0 to 1.0.
    #[serde(default = "full")]
    pub from: f32,
    #[serde(default = "full")]
    pub to: f32,
}

fn full() -> f32 {
    1.0
}

impl During {
    /// How strong the effect is `beats` after the start of the loop. `None` when it does not play.
    pub fn strength(&self, beats: f64) -> Option<f32> {
        let at = (beats - f64::from(self.start)) as f32;
        if !(0.0..self.length).contains(&at) {
            return None;
        }
        let part = |passed: f32, fade: f32| if fade > 0.0 { passed / fade } else { 1.0 };
        let fades = part(at, self.fade_in).min(part(self.length - at, self.fade_out));
        let level = self.from + (self.to - self.from) * at / self.length;
        Some((fades.min(1.0) * level).clamp(0.0, 1.0))
    }
}

pub type PaletteId = u32;

/// Colours to use in effects, or for the whole show while the palette is on. An effect copies them, so
/// changing a palette leaves it as it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    /// 0 asks the engine for a new number.
    #[serde(default)]
    pub id: PaletteId,
    pub name: String,
    /// Red, green and blue from 0.0 to 1.0.
    pub colours: Vec<[f32; 3]>,
}

/// How far each step of the pattern runs behind the first, in degrees of one cycle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Phase {
    pub start: f32,
    /// Divided over the steps of the pattern. 360 spreads one whole cycle, a negative value runs backwards.
    pub spread: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EffectKind {
    /// Holds each colour for `delay`, then takes `fade` to reach the next.
    Colour {
        /// Red, green and blue from 0.0 to 1.0.
        colours: Vec<[f32; 3]>,
        delay: Time,
        fade: Time,
        #[serde(default, skip_serializing_if = "Style::is_round")]
        style: Style,
    },
    Curve {
        curves: Vec<Curve>,
        duration: Time,
        #[serde(rename = "loop")]
        looped: bool,
        #[serde(default)]
        blend: Blend,
        /// Replaces the phase and `loop`. Each light then plays the curve once when it is picked.
        #[serde(default)]
        random: Option<Random>,
    },
    Position {
        path: Path,
        duration: Time,
        /// Moves around the position below instead of `path.center`.
        #[serde(default)]
        relative: bool,
        /// The first and the last light move the furthest, away from each other.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        fan: bool,
    },
}

/// How colours spread over the lights.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    /// One after the other, in the order of the pattern.
    #[default]
    Round,
    /// Flow into each other over the stage, without any order.
    Liquid,
    /// Every light or zone flickers between them by itself.
    Flames,
}

impl Style {
    fn is_round(&self) -> bool {
        *self == Self::Round
    }
}

impl EffectKind {
    /// What it moves on a light or zone with these values.
    pub fn moves(&self, values: &Values) -> BTreeSet<Attribute> {
        let known = |a: &Attribute| values.contains_key(a);
        match self {
            Self::Colour { .. } => {
                let all = values.keys().filter(|a| a.is_colour() || a.is_filter());
                all.copied().collect()
            }
            Self::Curve { curves, .. } => {
                curves.iter().map(|c| c.attribute).filter(known).collect()
            }
            Self::Position { .. } => {
                let axes = [Attribute::Pan, Attribute::Tilt].into_iter();
                axes.filter(known).collect()
            }
        }
    }
}

/// Picks other lights again and again, in an order that is hard to predict.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Random {
    pub every: Time,
    /// How many are picked together.
    pub lights: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Curve {
    pub attribute: Attribute,
    /// Sorted by `x`.
    pub points: Vec<CurvePoint>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CurvePoint {
    /// Time within the cycle, from 0.0 to 1.0.
    pub x: f32,
    /// Value from 0.0 to 1.0.
    pub y: f32,
    /// The line from this point to the next.
    #[serde(default)]
    pub line: Line,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Line {
    #[default]
    Linear,
    Smooth,
    Hold,
    /// Control points as in CSS `cubic-bezier`, relative to the two curve points.
    Bezier {
        from: [f32; 2],
        to: [f32; 2],
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Blend {
    #[default]
    Replace,
    /// The highest of the curve and the value below wins.
    Highest,
    /// Swings around the value below. 0.5 on the curve leaves it unchanged.
    Relative,
}

/// A closed path. Pan is horizontal and tilt is vertical, both from 0.0 to 1.0 of their range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Path {
    pub shape: Shape,
    /// Width and height.
    pub size: [f32; 2],
    pub center: [f32; 2],
    /// Degrees.
    #[serde(default)]
    pub rotation: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Shape {
    Circle,
    Eight,
    Square,
    /// Corners from -0.5 to 0.5, scaled by `size`.
    Points {
        points: Vec<[f32; 2]>,
    },
}

/// A ready-made effect to start from.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectTemplate {
    pub name: &'static str,
    pub kind: EffectKind,
}

pub fn effect_templates() -> Vec<EffectTemplate> {
    const RGB: &[[f32; 3]] = &[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    const RAINBOW: &[[f32; 3]] = &[
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 1.0, 1.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
    ];
    // Uneven steps, so that the repeat is hard to see.
    const FIRE: &[[f32; 3]] = &[
        [1.0, 0.25, 0.0],
        [1.0, 0.05, 0.0],
        [1.0, 0.45, 0.05],
        [0.8, 0.1, 0.0],
        [1.0, 0.3, 0.0],
        [0.6, 0.03, 0.0],
        [1.0, 0.55, 0.1],
    ];
    const FLICKER: &[(f32, f32)] = &[
        (0.0, 0.8),
        (0.09, 0.45),
        (0.15, 0.95),
        (0.3, 0.6),
        (0.36, 1.0),
        (0.52, 0.35),
        (0.6, 0.9),
        (0.77, 0.55),
        (0.85, 1.0),
        (1.0, 0.8),
    ];
    let line = |from, to| Shape::Points {
        points: vec![from, to],
    };
    // One round of all colours takes whole beats, like the other effects.
    let colour = |name, colours: &[[f32; 3]], round: f32, fades| {
        let each = Time::Beats(round / colours.len() as f32);
        let none = Time::Beats(0.0);
        let (delay, fade) = if fades { (none, each) } else { (each, none) };
        EffectTemplate {
            name,
            kind: EffectKind::Colour {
                colours: colours.to_vec(),
                delay,
                fade,
                style: Style::Round,
            },
        }
    };
    let dimmer = |name, points: &[(f32, f32)], line, beats, random| EffectTemplate {
        name,
        kind: EffectKind::Curve {
            curves: vec![Curve {
                attribute: Attribute::Dimmer,
                points: points
                    .iter()
                    .map(|&(x, y)| CurvePoint { x, y, line })
                    .collect(),
            }],
            duration: Time::Beats(beats),
            looped: true,
            blend: Blend::Replace,
            random,
        },
    };
    let curve = |name, points, line| dimmer(name, points, line, 2.0, None);
    const PULSE: &[(f32, f32)] = &[(0.0, 1.0), (1.0, 0.0)];
    let dying = Line::Bezier {
        from: [0.2, 0.8],
        to: [0.4, 1.0],
    };
    let often = Random {
        every: Time::Beats(0.5),
        lights: 1,
    };
    let position = |name, shape| EffectTemplate {
        name,
        kind: EffectKind::Position {
            path: Path {
                shape,
                size: [0.25, 0.25],
                center: [0.5, 0.5],
                rotation: 0.0,
            },
            duration: Time::Beats(8.0),
            relative: true,
            fan: false,
        },
    };
    vec![
        colour("Colour fade", RGB, 4.0, true),
        colour("Colour steps", RGB, 4.0, false),
        colour("Rainbow fade", RAINBOW, 8.0, true),
        colour("Rainbow steps", RAINBOW, 8.0, false),
        colour("Fire", FIRE, 2.0, true),
        colour(
            "Red and blue",
            &[[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            1.0,
            false,
        ),
        curve("Ramp", &[(0.0, 0.0), (1.0, 1.0)], Line::Linear),
        curve("Sine", &[(0.0, 0.0), (0.5, 1.0), (1.0, 0.0)], Line::Smooth),
        curve("Pulse", PULSE, dying),
        dimmer("Random pulse", PULSE, dying, 1.0, Some(often)),
        curve("On and off", &[(0.0, 1.0), (0.5, 0.0)], Line::Hold),
        curve("Chase", &[(0.0, 1.0), (0.25, 0.0)], Line::Hold),
        curve("Flicker", FLICKER, Line::Linear),
        position("Circle", Shape::Circle),
        position("Eight", Shape::Eight),
        position("Square", Shape::Square),
        position("Side to side", line([-0.5, 0.0], [0.5, 0.0])),
        position("Up and down", line([0.0, -0.5], [0.0, 0.5])),
    ]
}
