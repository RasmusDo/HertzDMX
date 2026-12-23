//! What an agent may not do, however it asks. Lasers stay where the user patched them, and nothing
//! flashes faster than the user allows.

use crate::items::{check_colour, check_time, members};
use hertz_autoscript::FASTEST_BPM;
use hertz_model::{
    Attribute, Effect, EffectKind, FixtureId, Look, PresetKind, Project, Scene, Time, Values, Wait,
};
use std::collections::{BTreeMap, BTreeSet};

/// A change this small in a curve is not a flash.
const FLASH: f32 = 0.1;

pub fn check_effect(project: &Project, effect: &Effect) -> Result<(), String> {
    if members(project, &effect.fixtures, &effect.groups)?.is_empty() {
        return Err("it needs fixtures or groups.".into());
    }
    let unit = |value: f32| (0.0..=1.0).contains(&value);
    let lasts = |time: Time| {
        check_time(time)?;
        match time {
            Time::Ms(0.0) | Time::Beats(0.0) => Err("its duration cannot be zero.".to_owned()),
            _ => Ok(()),
        }
    };
    match &effect.kind {
        EffectKind::Colour {
            colours,
            delay,
            fade,
        } => {
            if colours.is_empty() {
                return Err("it needs colours.".into());
            }
            colours.iter().try_for_each(check_colour)?;
            check_time(*delay)?;
            check_time(*fade)?;
            if seconds(*delay) + seconds(*fade) <= 0.0 {
                return Err("`delay` and `fade` cannot both be zero.".into());
            }
        }
        EffectKind::Curve {
            curves,
            duration,
            random,
            ..
        } => {
            lasts(*duration)?;
            if let Some(random) = random {
                lasts(random.every)?;
            }
            for curve in curves {
                let points = &curve.points;
                if points.is_empty() || !points.iter().all(|p| unit(p.x) && unit(p.y)) {
                    return Err("curves need points with x and y from 0.0 to 1.0.".into());
                }
                if !points.windows(2).all(|pair| pair[0].x <= pair[1].x) {
                    return Err("the points of a curve go in the order of x.".into());
                }
            }
            if curves.is_empty() {
                return Err("it needs curves.".into());
            }
        }
        EffectKind::Position { path, duration, .. } => {
            lasts(*duration)?;
            if !path.size.iter().chain(&path.center).all(|v| unit(*v)) {
                return Err("the size and center of a path go from 0.0 to 1.0.".into());
            }
        }
    }
    let phase = [effect.phase.start, effect.phase.spread];
    if phase.iter().all(|degrees| degrees.is_finite()) {
        Ok(())
    } else {
        Err("its phase is not a number.".into())
    }
}

/// How long this takes when the music is as fast as Autoscript expects.
fn seconds(time: Time) -> f32 {
    match time {
        Time::Ms(ms) => ms / 1000.0,
        Time::Beats(beats) => beats * 60.0 / FASTEST_BPM,
    }
}

fn gives_light(attribute: Attribute) -> bool {
    use Attribute::*;
    attribute.is_colour()
        || attribute.is_filter()
        || matches!(
            attribute,
            Dimmer | Shutter | Iris | ColourWheel | ColourWheel2 | ColourPreset
        )
}

/// How often a curve goes up in one round.
fn rises(points: &[f32], looped: bool) -> usize {
    let mut count = 0;
    let (mut low, mut rising) = (points[0], false);
    let mut high = points[0];
    let round = if looped { 2 } else { 1 };
    for (i, point) in points.iter().cycle().take(points.len() * round).enumerate() {
        if rising {
            high = high.max(*point);
            if *point < high - FLASH {
                (rising, low) = (false, *point);
            }
        } else if *point > low + FLASH {
            (rising, high) = (true, *point);
            // The first round only finds out where the curve starts.
            count += usize::from(!looped || i >= points.len());
        } else {
            low = low.min(*point);
        }
    }
    count
}

/// Flashes per second on one light.
fn flashes(kind: &EffectKind) -> f32 {
    match kind {
        EffectKind::Position { .. } => 0.0,
        // There and back again is one flash.
        EffectKind::Colour {
            colours,
            delay,
            fade,
        } if colours.len() > 1 => 0.5 / (seconds(*delay) + seconds(*fade)),
        EffectKind::Colour { .. } => 0.0,
        EffectKind::Curve {
            curves,
            duration,
            looped,
            random,
            ..
        } => {
            let lit = curves.iter().filter(|c| gives_light(c.attribute));
            let rises = lit.map(|curve| {
                let points: Vec<_> = curve.points.iter().map(|p| p.y).collect();
                rises(&points, *looped || random.is_some())
            });
            let rises = rises.max().unwrap_or(0) as f32;
            let one = rises / seconds(*duration);
            // Then the stage flashes whenever other lights are picked.
            random.map_or(one, |random| one.max(rises / seconds(random.every)))
        }
    }
}

/// The strobe limit, and what the show had before. Agents may keep what is there already, also when
/// it is faster.
pub struct Limit<'a> {
    pub per_second: f32,
    pub before: Vec<&'a Look>,
}

impl Limit<'_> {
    fn too_fast(&self, what: &str) -> String {
        let limit = self.per_second;
        format!("{what} The user allows agents {limit} flashes per second, also at {FASTEST_BPM} BPM. Make it slower.")
    }

    pub fn look(&self, project: &Project, look: &Look) -> Result<(), String> {
        for (id, values) in &look.values {
            let old = self.before.iter().filter_map(|old| old.values.get(id));
            check_channels(values, &old.collect::<Vec<_>>())?;
        }
        let mut together: BTreeMap<FixtureId, f32> = BTreeMap::new();
        for effect in &look.effects {
            let mut old = self.before.iter().flat_map(|look| &look.effects);
            if old.any(|old| old.kind == effect.kind) {
                continue;
            }
            if let EffectKind::Curve { curves, .. } = &effect.kind {
                if curves.iter().any(|c| c.attribute == Attribute::Strobe) {
                    return Err(OWN_STROBE.into());
                }
            }
            let rate = flashes(&effect.kind);
            if rate > self.per_second * 1.001 {
                return Err(
                    self.too_fast(&format!("An effect flashes {rate:.1} times per second."))
                );
            }
            // Curves on the same light can flash in turns.
            if matches!(effect.kind, EffectKind::Curve { .. }) {
                for id in project.members(&effect.fixtures, &effect.groups) {
                    let all = together.entry(id).or_default();
                    *all += rate;
                    if *all > self.per_second * 1.001 {
                        let what = "The effects on one light flash too fast together.";
                        return Err(self.too_fast(what));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn scene(
        &self,
        project: &Project,
        scene: &Scene,
        old: Option<&Scene>,
    ) -> Result<(), String> {
        for step in &scene.steps {
            self.look(project, &step.look)?;
        }
        if scene.steps.len() < 2 && !scene.settings.restart_effects {
            return Ok(());
        }
        let old: Vec<_> = old.iter().flat_map(|old| &old.steps).collect();
        for step in &scene.steps {
            let timing = &step.timing;
            let wait = match timing.wait {
                Wait::Ms(ms) => seconds(Time::Ms(ms)),
                Wait::Beats(beats) => seconds(Time::Beats(beats)),
                Wait::User => continue,
            };
            let same = |old: &&hertz_model::Step| {
                old.timing.fade == timing.fade && old.timing.wait == timing.wait
            };
            let too_fast = (seconds(timing.fade) + wait) * 2.0 * self.per_second < 0.999;
            if too_fast && !old.iter().any(same) {
                return Err(self.too_fast("The steps follow each other too fast."));
            }
        }
        Ok(())
    }

    pub fn preset(
        &self,
        project: &Project,
        kind: &PresetKind,
        old: Option<&PresetKind>,
    ) -> Result<(), String> {
        match kind {
            PresetKind::Look { look } => self.look(project, look),
            PresetKind::Values { .. } if old == Some(kind) => Ok(()),
            PresetKind::Values { values, own } => own
                .values()
                .chain([values])
                .try_for_each(|v| check_channels(v, &[])),
            PresetKind::Selection { .. } => Ok(()),
        }
    }

    /// Scenes that start at these times in seconds, each with its length.
    pub fn clips(&self, mut clips: Vec<(f64, f64)>) -> Result<(), String> {
        let shortest = 0.999 / f64::from(self.per_second);
        clips.sort_by(|a, b| a.0.total_cmp(&b.0));
        let close = |pair: &[(f64, f64)]| {
            let apart = pair[1].0 - pair[0].0;
            apart > 0.001 && apart < shortest
        };
        if clips.iter().any(|clip| clip.1 < shortest) || clips.windows(2).any(close) {
            return Err(self.too_fast("The clips follow each other too fast."));
        }
        Ok(())
    }
}

const OWN_STROBE: &str = "Nobody knows how fast the strobe of a light itself is, so agents leave \"strobe\" at 0. Use a curve on \"dimmer\" instead.";

fn check_channels(values: &Values, before: &[&Values]) -> Result<(), String> {
    let new = |attribute| {
        let value = values.get(&attribute)?;
        let kept = before.iter().any(|old| old.get(&attribute) == Some(value));
        (!kept).then_some(*value)
    };
    if new(Attribute::Strobe).is_some_and(|value| value > 0.0) {
        return Err(OWN_STROBE.into());
    }
    if new(Attribute::Control).is_some() {
        let why = "\"control\" can reset a light or turn its lamp off, so agents leave it alone.";
        return Err(why.into());
    }
    Ok(())
}

/// Compares the whole patch, so that no tool can get around it.
pub fn check_patch(before: &Project, after: &Project) -> Result<(), String> {
    for old in before.fixtures.iter().filter(|f| f.limits.is_some()) {
        let same = after.fixture(old.id).is_some_and(|new| {
            let place = (new.universe, new.address, new.mode, &new.profile_id);
            let was = (old.universe, old.address, old.mode, &old.profile_id);
            place == was && new.limits == old.limits && new.orientation == old.orientation
        });
        if !same {
            let name = &old.name;
            return Err(format!(
                "\"{name}\" is a laser. Only the user can remove it or change its address."
            ));
        }
    }
    // Another light on the channels of a laser would get around its limits.
    let new: BTreeSet<_> = after
        .conflicts()
        .difference(&before.conflicts())
        .copied()
        .collect();
    if new.is_empty() {
        return Ok(());
    }
    let names = after.fixtures.iter().filter(|f| new.contains(&f.id));
    let names: Vec<_> = names.map(|f| format!("\"{}\"", f.name)).collect();
    Err(format!(
        "These lights would share channels: {}. Choose other addresses, or leave the address out.",
        names.join(", ")
    ))
}
