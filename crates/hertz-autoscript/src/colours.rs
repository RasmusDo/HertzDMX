//! Colour schemes, and how each light shows a colour.

use crate::rig::{Colour, Light, Rig};
use hertz_model::{Attribute, FixtureId, Project, Values};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub type Rgb = [f32; 3];

/// Colours that go well together, the main one first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scheme {
    pub name: String,
    pub colours: Vec<Rgb>,
}

const RED: Rgb = [1.0, 0.0, 0.0];
const ORANGE: Rgb = [1.0, 0.3, 0.0];
const AMBER: Rgb = [1.0, 0.55, 0.0];
const GREEN: Rgb = [0.0, 1.0, 0.0];
const LIME: Rgb = [0.6, 1.0, 0.0];
const MINT: Rgb = [0.0, 1.0, 0.5];
const CYAN: Rgb = [0.0, 1.0, 1.0];
const SKY: Rgb = [0.0, 0.5, 1.0];
const BLUE: Rgb = [0.0, 0.0, 1.0];
const VIOLET: Rgb = [0.4, 0.0, 1.0];
const PURPLE: Rgb = [0.7, 0.0, 1.0];
const MAGENTA: Rgb = [1.0, 0.0, 0.8];
const PINK: Rgb = [1.0, 0.0, 0.35];
const WARM: Rgb = [1.0, 0.7, 0.4];
const WHITE: Rgb = [1.0, 1.0, 1.0];

/// Black is not here, because a name for it would never be used.
const NAMES: [(&str, Rgb); 15] = [
    ("Red", RED),
    ("Orange", ORANGE),
    ("Amber", AMBER),
    ("Green", GREEN),
    ("Lime", LIME),
    ("Mint", MINT),
    ("Cyan", CYAN),
    ("Sky blue", SKY),
    ("Blue", BLUE),
    ("Violet", VIOLET),
    ("Purple", PURPLE),
    ("Magenta", MAGENTA),
    ("Pink", PINK),
    ("Warm white", WARM),
    ("White", WHITE),
];

/// Schemes to choose from.
pub fn schemes() -> Vec<Scheme> {
    let schemes: [(&str, &[Rgb]); 16] = [
        ("Ocean", &[BLUE, CYAN, SKY]),
        ("Sunset", &[ORANGE, PINK, PURPLE]),
        ("Neon", &[MAGENTA, CYAN]),
        ("Fire", &[RED, ORANGE, AMBER]),
        ("Aurora", &[MINT, VIOLET, SKY]),
        ("Royal", &[PURPLE, AMBER]),
        ("Ice", &[SKY, WHITE, CYAN]),
        ("Forest", &[GREEN, LIME, MINT]),
        ("Candy", &[PINK, SKY, MAGENTA]),
        ("Miami", &[PINK, CYAN, ORANGE]),
        ("Midnight", &[BLUE, VIOLET]),
        ("Toxic", &[LIME, PURPLE]),
        ("Cherry", &[RED, WHITE]),
        ("Gold", &[AMBER, WARM]),
        ("Lava", &[RED, MAGENTA]),
        ("Police", &[RED, BLUE]),
    ];
    let schemes = schemes.into_iter().map(|(name, colours)| Scheme {
        name: name.into(),
        colours: colours.to_vec(),
    });
    schemes.collect()
}

fn distance(a: Rgb, b: Rgb) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum()
}

/// The strongest part at full, so that dark and bright versions of a colour compare as equal.
fn pure(colour: Rgb) -> Rgb {
    let most = colour.into_iter().fold(0.0, f32::max);
    if most > 0.0 {
        colour.map(|part| part / most)
    } else {
        colour
    }
}

pub fn name(colour: Rgb) -> &'static str {
    let far = |named: &&(&str, Rgb)| distance(named.1, pure(colour));
    let closest = NAMES.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
    closest.map_or("Color", |(name, _)| name)
}

/// A colour on the lights of a show.
pub struct Shown {
    /// For any light, also one that is added later.
    pub values: Values,
    /// For every light that can show the colour, with only what it can do.
    pub lights: BTreeMap<FixtureId, Values>,
}

/// Works out how these lights show a colour, or all lights when `fixtures` is empty.
pub fn lights_in(project: &Project, fixtures: &BTreeSet<FixtureId>, colour: Rgb) -> Shown {
    let rig = Rig::new(project, fixtures);
    let (values, own) = paint(colour, &rig.coloured());
    let all = rig.coloured().into_iter().map(|light| {
        let mut shown = values.clone();
        shown.extend(own.get(&light.id).into_iter().flatten());
        shown.retain(|attribute, _| light.has(*attribute));
        (light.id, shown)
    });
    let lights = all.collect();
    Shown { values, lights }
}

/// The values for a colour, and other ones for the lights that need them.
pub fn paint(colour: Rgb, lights: &[&Light]) -> (Values, BTreeMap<FixtureId, Values>) {
    const PARTS: [(Attribute, Attribute); 3] = [
        (Attribute::Red, Attribute::Cyan),
        (Attribute::Green, Attribute::Magenta),
        (Attribute::Blue, Attribute::Yellow),
    ];
    let known: BTreeSet<Attribute> = lights
        .iter()
        .filter(|light| light.colour == Colour::Mixes)
        .flat_map(|light| light.mode.defaults().into_keys())
        .filter(|a| a.is_colour() || a.is_filter())
        .collect();
    // White, amber and the like are off, so that every light shows the same colour.
    let mut values: Values = known.iter().map(|a| (*a, 0.0)).collect();
    // Red, green and blue also describe the colour when only lights with a wheel show it.
    for ((lamp, filter), part) in PARTS.into_iter().zip(colour) {
        values.insert(lamp, part);
        if known.contains(&filter) {
            values.insert(filter, 1.0 - part);
        }
    }
    let mut own = BTreeMap::new();
    for light in lights {
        let special: Values = match light.colour {
            // The filters would take away what the lamps already leave out.
            Colour::Mixes if light.has(Attribute::Red) && light.has(Attribute::Cyan) => {
                PARTS.iter().map(|(_, filter)| (*filter, 0.0)).collect()
            }
            Colour::Wheel => {
                let slots = light.wheel();
                let far = |slot: &&(f32, Rgb)| distance(pure(slot.1), pure(colour));
                let closest = slots.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
                closest
                    .map(|(value, _)| (Attribute::ColourWheel, *value))
                    .into_iter()
                    .collect()
            }
            _ => continue,
        };
        own.insert(light.id, special);
    }
    (values, own)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scheme_can_be_told_apart() {
        let all = schemes();
        let names: BTreeSet<_> = all.iter().map(|s| &s.name).collect();
        assert_eq!(names.len(), all.len());
        for scheme in &all {
            let used: BTreeSet<_> = scheme.colours.iter().map(|c| name(*c)).collect();
            assert_eq!(used.len(), scheme.colours.len(), "{}", scheme.name);
        }
    }

    #[test]
    fn dark_colours_get_the_name_of_the_bright_one() {
        assert_eq!(name([0.0, 0.0, 0.4]), "Blue");
        assert_eq!(name([0.95, 0.35, 0.02]), "Orange");
        assert_eq!(name([0.0; 3]), name([0.0; 3]));
    }
}
