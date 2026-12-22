//! Stacks looks on top of each other. A layer only holds what it changes, so everything else
//! shows the layers below.

use crate::clock::{Clocks, Origin};
use crate::effects::{self, lerp, Masters};
use hertz_model::{Attribute, EffectId, FixtureId, Look, PresetId, PresetKind, Project, Values};
use std::collections::BTreeMap;

/// Values for each fixture. A complete frame has every attribute the fixture can show.
pub type Frame = BTreeMap<FixtureId, Values>;

/// What decides a DMX value. Later ones win.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    Scene = 1,
    Programmer,
    /// Highlight, or a button held on a controller.
    Held,
}

/// Where values come from. Anything not in here is at its default.
pub type Sources = BTreeMap<FixtureId, BTreeMap<Attribute, Source>>;

pub fn mark(sources: &mut Sources, layer: &Frame, source: Source) {
    for (id, values) in layer {
        let marks = sources.entry(*id).or_default();
        marks.extend(values.keys().map(|attribute| (*attribute, source)));
    }
}

pub struct Layer<'a> {
    below: &'a Frame,
    set: Frame,
}

impl<'a> Layer<'a> {
    pub fn new(below: &'a Frame) -> Self {
        Self {
            below,
            set: Frame::new(),
        }
    }

    /// `None` when the fixture is not patched or cannot show this attribute.
    pub fn get(&self, fixture: FixtureId, attribute: Attribute) -> Option<f32> {
        let below = *self.below.get(&fixture)?.get(&attribute)?;
        let set = self.set.get(&fixture).and_then(|v| v.get(&attribute));
        Some(set.copied().unwrap_or(below))
    }

    pub fn set(&mut self, fixture: FixtureId, attribute: Attribute, value: f32) {
        let known = self.below.get(&fixture);
        if known.is_some_and(|v| v.contains_key(&attribute)) {
            let values = self.set.entry(fixture).or_default();
            values.insert(attribute, value.clamp(0.0, 1.0));
        }
    }

    pub fn set_all(&mut self, fixture: FixtureId, values: &Values) {
        for (attribute, value) in values {
            self.set(fixture, *attribute, *value);
        }
    }

    pub fn finish(self) -> Frame {
        self.set
    }

    /// Turns the other colours off, so the light shows this colour alone. Lights that cannot mix
    /// colours stay as they are.
    pub fn set_colour(&mut self, fixture: FixtureId, [red, green, blue]: [f32; 3]) {
        let Some(known) = self.below.get(&fixture) else {
            return;
        };
        let adds = known.contains_key(&Attribute::Red);
        if !adds && !known.contains_key(&Attribute::Cyan) {
            return;
        }
        for attribute in known.keys().copied() {
            let value = match attribute {
                Attribute::Red => red,
                Attribute::Green => green,
                Attribute::Blue => blue,
                Attribute::Cyan if !adds => 1.0 - red,
                Attribute::Magenta if !adds => 1.0 - green,
                Attribute::Yellow if !adds => 1.0 - blue,
                a if a.is_colour() || a.is_filter() => 0.0,
                _ => continue,
            };
            self.set(fixture, attribute, value);
        }
    }
}

/// Which effect an origin belongs to. Effects of the look itself have no preset.
pub type EffectKey = (Option<PresetId>, EffectId);

/// What `look` changes when it plays on top of `below`.
pub fn render_look<'o>(
    look: &Look,
    below: &Frame,
    project: &Project,
    clocks: &Clocks,
    masters: Masters,
    origin: impl Fn(EffectKey) -> &'o Origin,
) -> Frame {
    let mut layer = Layer::new(below);
    for used in &look.presets {
        let Some(preset) = project.preset(used.preset) else {
            continue;
        };
        match &preset.kind {
            PresetKind::Selection { .. } => {}
            PresetKind::Values { .. } => {
                for id in &used.fixtures {
                    layer.set_all(*id, &preset.values_for(*id));
                }
            }
            PresetKind::Look { look } => {
                set_fixed(look, &mut layer, project);
                for effect in &look.effects {
                    let origin = origin((Some(preset.id), effect.id));
                    effects::apply(effect, &mut layer, project, clocks, origin, masters);
                }
            }
        }
    }
    for (id, values) in &look.values {
        layer.set_all(*id, values);
    }
    for effect in &look.effects {
        let origin = origin((None, effect.id));
        effects::apply(effect, &mut layer, project, clocks, origin, masters);
    }
    layer.set
}

/// The presets and values of a look preset. It cannot hold another look preset.
fn set_fixed(look: &Look, layer: &mut Layer, project: &Project) {
    for used in &look.presets {
        if let Some(preset) = project.preset(used.preset) {
            for id in &used.fixtures {
                layer.set_all(*id, &preset.values_for(*id));
            }
        }
    }
    for (id, values) in &look.values {
        layer.set_all(*id, values);
    }
}

/// Blends from one layer to the next. Where only one of them has a value, the other side is
/// whatever lies below.
pub fn crossfade(from: Frame, mut to: Frame, mix: f32, below: &Frame) -> Frame {
    if mix >= 1.0 {
        return to;
    }
    let base = |id: FixtureId, a: Attribute| below.get(&id)?.get(&a).copied();
    for (id, values) in &mut to {
        let old = from.get(id);
        for (attribute, value) in values {
            let start = old.and_then(|v| v.get(attribute)).copied();
            if let Some(start) = start.or_else(|| base(*id, *attribute)) {
                *value = blend(*attribute, start, *value, mix);
            }
        }
    }
    for (id, values) in from {
        let new = to.entry(id).or_default();
        for (attribute, start) in values {
            if let Some(end) = base(id, attribute) {
                new.entry(attribute)
                    .or_insert_with(|| blend(attribute, start, end, mix));
            }
        }
    }
    to
}

/// Puts a layer on top of a frame. At level 0.0 it leaves no trace.
pub fn cover(frame: &mut Frame, layer: Frame, level: f32) {
    if level <= 0.0 {
        return;
    }
    for (id, values) in layer {
        let Some(below) = frame.get_mut(&id) else {
            continue;
        };
        for (attribute, value) in values {
            if let Some(below) = below.get_mut(&attribute) {
                *below = blend(attribute, *below, value, level);
            }
        }
    }
}

/// Attributes that cannot fade jump to the new value as soon as the fade starts.
pub fn blend(attribute: Attribute, from: f32, to: f32, mix: f32) -> f32 {
    if attribute.fades() {
        lerp(from, to, mix)
    } else {
        to
    }
}
