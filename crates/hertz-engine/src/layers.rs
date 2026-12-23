//! Stacks looks on top of each other. A layer only holds what it changes, so everything else
//! shows the layers below.

use crate::clock::{Clocks, Origin};
use crate::effects::{self, lerp, Known, Masters};
use crate::recolour::{closest_slot, colour_of, shows_colour, Swaps};
use hertz_model::{
    fixture_of, is_rest, rest_id, zone_id, zone_of, Attribute, EffectId, FixtureId, Look, PresetId,
    PresetKind, PresetUse, Project, Values,
};
use std::collections::BTreeMap;

/// Values for each fixture and each of its zones. A complete frame has every attribute they can show.
/// With zones, the number of the light itself only has what belongs to no zone.
pub type Frame = BTreeMap<FixtureId, Values>;

/// Red, green and blue from 0.0 to 1.0.
pub type Rgb = [f32; 3];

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
    /// What the palette does to the colours of the part of the look that is set now.
    swaps: Option<&'a Swaps>,
    /// Fixed values as the look has them, before the palette.
    given: Frame,
}

impl<'a> Layer<'a> {
    pub fn new(below: &'a Frame) -> Self {
        Self {
            below,
            set: Frame::new(),
            swaps: None,
            given: Frame::new(),
        }
    }

    /// The parts of a light or zone in the frame, which are more than one for a light with zones.
    pub fn parts(&self, id: FixtureId) -> impl Iterator<Item = FixtureId> + 'a {
        let below = self.below;
        let own = if is_rest(id) { fixture_of(id) } else { id };
        let zones = (1..).map(move |zone| zone_id(id, zone));
        let zones = zones.take_while(move |zone| zone_of(id).is_none() && below.contains_key(zone));
        std::iter::once(own).chain(zones)
    }

    /// The value of one part. `None` when it is not patched or cannot show this attribute.
    pub fn get(&self, part: FixtureId, attribute: Attribute) -> Option<f32> {
        let below = *self.below.get(&part)?.get(&attribute)?;
        let set = self.set.get(&part).and_then(|v| v.get(&attribute));
        Some(set.copied().unwrap_or(below))
    }

    pub fn set_part(&mut self, part: FixtureId, attribute: Attribute, value: f32) {
        let known = self.below.get(&part);
        if known.is_some_and(|v| v.contains_key(&attribute)) {
            let values = self.set.entry(part).or_default();
            values.insert(attribute, value.clamp(0.0, 1.0));
        }
    }

    /// Sets a light with all its zones, or one zone.
    pub fn set(&mut self, id: FixtureId, attribute: Attribute, value: f32) {
        for part in self.parts(id) {
            self.set_part(part, attribute, value);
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
    /// colours stay as they are. A part that only has white, in a light that mixes, gives the white
    /// part of the colour. Below a `strength` of 1.0, some of the colour before remains.
    pub fn set_colour(&mut self, id: FixtureId, [red, green, blue]: Rgb, strength: f32) {
        let below = self.below;
        for part in self.parts(id) {
            let Some(known) = below.get(&part) else {
                continue;
            };
            let adds = adds(known);
            let only_white = !mixes(known);
            if only_white {
                let mut others = self
                    .parts(fixture_of(id))
                    .filter_map(|part| below.get(&part));
                if !others.any(mixes) {
                    continue;
                }
            }
            for attribute in known.keys().copied() {
                let value = match attribute {
                    a if only_white && a.is_white() => red.min(green).min(blue),
                    Attribute::Red => red,
                    Attribute::Green => green,
                    Attribute::Blue => blue,
                    Attribute::Cyan if !adds => 1.0 - red,
                    Attribute::Magenta if !adds => 1.0 - green,
                    Attribute::Yellow if !adds => 1.0 - blue,
                    a if a.is_colour() || a.is_filter() => 0.0,
                    _ => continue,
                };
                let before = self.get(part, attribute).unwrap_or(value);
                self.set_part(part, attribute, lerp(before, value, strength));
            }
        }
    }

    /// The colours of an effect, with the palette that is on.
    pub fn in_palette(&self, colours: &[Rgb]) -> Vec<Rgb> {
        let swap = |colour: &Rgb| self.swaps.and_then(|swaps| swaps.swap(*colour));
        colours.iter().map(|c| swap(c).unwrap_or(*c)).collect()
    }

    /// Sets fixed values of the look, in the colours of the palette that is on.
    fn set_fixed(&mut self, id: FixtureId, values: &Values, project: &Project) {
        self.set_all(id, values);
        let Some(swaps) = self.swaps.filter(|swaps| !swaps.pairs().is_empty()) else {
            return;
        };
        // Otherwise a dimmer value would bring back a colour that an effect has changed.
        if !values.keys().any(|a| shows_colour(*a)) {
            return;
        }
        let light = project.light_of(id);
        let Some(mode) = light.and_then(|light| project.mode_of(light)) else {
            return;
        };
        for part in self.parts(id) {
            let Some(known) = self.below.get(&part) else {
                continue;
            };
            let given = self.given.entry(part).or_default();
            let able = values.iter().filter(|(a, _)| known.contains_key(a));
            given.extend(able.map(|(a, value)| (*a, *value)));
            let colour = colour_of(mode, zone_of(part), given);
            let Some(colour) = colour.and_then(|colour| swaps.swap(colour)) else {
                continue;
            };
            let wheels = [Attribute::ColourWheel, Attribute::ColourWheel2];
            let wheels = wheels.map(|wheel| Some(wheel).filter(|w| given.contains_key(w)));
            let mut wanted = colour;
            if mixes(known) {
                // In a light with zones, its own number would be all of them.
                let zoned = self.parts(part).nth(1).is_some();
                self.set_colour(if zoned { rest_id(part) } else { part }, colour, 1.0);
                wanted = [1.0; 3];
            }
            for wheel in wheels.into_iter().flatten() {
                if let Some(slot) = closest_slot(mode, wheel, wanted) {
                    self.set_part(part, wheel, slot);
                }
                // The other wheel must not filter that colour again.
                wanted = [1.0; 3];
            }
        }
    }

    /// Sets what a preset with values has for these lights and zones.
    fn set_preset(&mut self, used: &PresetUse, project: &Project) {
        if let Some(preset) = project.preset(used.preset) {
            for id in &used.fixtures {
                for (id, values) in preset.values_on(*id) {
                    self.set_fixed(id, &values, project);
                }
            }
        }
    }
}

fn adds(known: &Values) -> bool {
    known.contains_key(&Attribute::Red)
}

fn mixes(known: &Values) -> bool {
    adds(known) || known.contains_key(&Attribute::Cyan)
}

/// Which effect an origin belongs to. Effects of the look itself have no preset.
pub type EffectKey = (Option<PresetId>, EffectId);

/// What `look` changes when it plays on top of `below`. `swaps` tells what the palette does to the
/// colours of a preset in it, or of the look itself without one.
pub fn render_look<'o, 's>(
    look: &Look,
    below: &'s Frame,
    Known { project, casts }: Known,
    clocks: &Clocks,
    masters: Masters,
    origin: impl Fn(EffectKey) -> &'o Origin,
    swaps: impl Fn(Option<PresetId>) -> Option<&'s Swaps>,
) -> Frame {
    let mut layer = Layer::new(below);
    for used in &look.presets {
        layer.swaps = swaps(Some(used.preset));
        let Some(preset) = project.preset(used.preset) else {
            continue;
        };
        match &preset.kind {
            PresetKind::Selection { .. } => {}
            PresetKind::Values { .. } => layer.set_preset(used, project),
            PresetKind::Look { look } => {
                set_fixed(look, &mut layer, project);
                for effect in &look.effects {
                    let origin = origin((Some(preset.id), effect.id));
                    let cast = casts.of(effect, project);
                    effects::apply(effect, &mut layer, &cast, clocks, origin, masters);
                }
            }
        }
    }
    layer.swaps = swaps(None);
    for (id, values) in &look.values {
        layer.set_fixed(*id, values, project);
    }
    for effect in &look.effects {
        let origin = origin((None, effect.id));
        let cast = casts.of(effect, project);
        effects::apply(effect, &mut layer, &cast, clocks, origin, masters);
    }
    layer.set
}

/// The presets and values of a look preset. It cannot hold another look preset.
fn set_fixed(look: &Look, layer: &mut Layer, project: &Project) {
    for used in &look.presets {
        layer.set_preset(used, project);
    }
    for (id, values) in &look.values {
        layer.set_fixed(*id, values, project);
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
