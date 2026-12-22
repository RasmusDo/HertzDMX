//! Finds zones that a fixture file does not describe, from the names of its channels. Files often
//! only say "Red 1" and "Red 2" or "Beam dimmer" and "Aura dimmer".
//!
//! A wrong guess is worse than none, because the parts of a light would no longer do the same. So
//! names with a word that is not known here, such as "Red Effect Color 2", never make a zone.

use crate::{Attribute, Channel, FixtureProfile, Mode, OtherId, Pixel, Project};
use std::collections::{BTreeMap, BTreeSet};

/// Words for what a channel does.
const FUNCTIONS: &[&str] = &[
    "red",
    "green",
    "blue",
    "white",
    "amber",
    "uv",
    "lime",
    "cyan",
    "magenta",
    "yellow",
    "indigo",
    "violet",
    "orange",
    "mint",
    "warm",
    "cold",
    "cool",
    "ww",
    "cw",
    "r",
    "g",
    "b",
    "w",
    "a",
    "color",
    "dimmer",
    "intensity",
    "brightness",
    "level",
    "strobe",
    "shutter",
    "rate",
    "speed",
    "duration",
    "temperature",
    "cct",
    "cto",
    "ctc",
    "hue",
    "saturation",
    "pan",
    "tilt",
    "zoom",
    "wheel",
];

/// Words for a part of a light that say nothing without a number.
const PARTS: &[&str] = &[
    "zone", "segment", "section", "pixel", "cell", "head", "led", "leds", "lamp", "bar", "panel",
    "eye", "spot", "tube", "ring", "blinder", "part", "unit", "block",
];

/// Names of places that belong together, in the order they are drawn in.
const PLACES: &[(&[&str], Line)] = &[
    (&["left", "middle", "right"], Line::Across),
    (&["top", "middle", "bottom"], Line::Down),
    (&["upper", "middle", "lower"], Line::Down),
    (&["front", "middle", "back"], Line::Down),
    (&["front", "middle", "rear"], Line::Down),
    (&["inner", "middle", "outer"], Line::Across),
    (&["beam", "aura"], Line::Across),
    (&["beam", "plate"], Line::Down),
    (&["beam", "smd"], Line::Across),
    (&["beam", "halo"], Line::Across),
];

#[derive(Clone, Copy, PartialEq)]
enum Line {
    Across,
    Down,
}

/// Which part of the light the name of a channel means, and what is left of the name.
#[derive(Debug, Default, PartialEq)]
struct Name {
    place: Option<String>,
    number: Option<u32>,
    function: String,
    /// Every word is known, so the name cannot mean something else.
    clear: bool,
}

impl Name {
    fn of(channel: &Channel) -> Self {
        let text = if channel.label.is_empty() {
            let mut name = String::new();
            for letter in format!("{:?}", channel.attribute).chars() {
                if letter.is_uppercase() {
                    name.push(' ');
                }
                name.push(letter);
            }
            name
        } else {
            channel.label.clone()
        };
        Self::read(&text)
    }

    fn read(text: &str) -> Self {
        let mut name = Self {
            clear: true,
            ..Self::default()
        };
        let mut before = String::new();
        for word in words(text) {
            if let Ok(number) = word.parse() {
                // "Color 2" is a second colour for an effect, not a second lamp.
                name.clear &= name.number.is_none() && before != "color";
                name.number = Some(number);
            } else if PLACES.iter().any(|(places, _)| places.contains(&&*word)) {
                name.clear &= name.place.is_none();
                name.place = Some(word.clone());
            } else if !PARTS.contains(&&*word) {
                name.clear &= FUNCTIONS.contains(&&*word);
                name.function += &word;
                name.function.push(' ');
            }
            before = word;
        }
        name
    }

    fn part(&self) -> Option<Part> {
        let part = (self.place.clone(), self.number);
        (part != (None, None)).then_some(part)
    }
}

type Part = (Option<String>, Option<u32>);

/// Lower case words, with numbers as words of their own.
fn words(text: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut kind = None;
    for letter in text.chars() {
        let next = letter.is_alphanumeric().then(|| letter.is_ascii_digit());
        if next.is_some() {
            if next != kind {
                words.push(String::new());
            }
            let word = words.last_mut().expect("a word was just started");
            word.extend(letter.to_lowercase());
        }
        kind = next;
    }
    for word in &mut words {
        let usual = match word.as_str() {
            "colour" => "color",
            "center" | "centre" | "mid" => "middle",
            "inside" => "inner",
            "outside" => "outer",
            _ => continue,
        };
        *word = usual.into();
    }
    words
}

/// Zones in order, with the channels that belong to each.
struct Found {
    zones: Vec<(String, Vec<usize>)>,
    line: Line,
}

impl Project {
    /// Gives lights zones when they were added before Hertz could find them.
    pub fn find_zones(&mut self) {
        self.profiles
            .iter_mut()
            .for_each(FixtureProfile::find_zones);
    }
}

impl FixtureProfile {
    /// Finds the zones of modes that have none. Leaves out what the user adjusted by hand, and
    /// lasers, because nothing may get around their limits.
    pub fn find_zones(&mut self) {
        if self.is_laser() || self.id.starts_with("custom/") {
            return;
        }
        self.modes.iter_mut().for_each(Mode::find_zones);
    }
}

impl Mode {
    /// Finds zones by the names of the channels, if the mode has none.
    pub fn find_zones(&mut self) {
        if self.zone_count() > 0 || self.channels.iter().any(|c| c.pixel.is_some()) {
            return;
        }
        let names: Vec<Name> = self.channels.iter().map(Name::of).collect();
        let Some(found) = self.numbered(&names).or_else(|| self.placed(&names)) else {
            return;
        };
        self.pixels = found
            .zones
            .iter()
            .enumerate()
            .map(|(at, (label, _))| Pixel {
                label: label.clone(),
                x: if found.line == Line::Across {
                    at as f32
                } else {
                    0.0
                },
                y: if found.line == Line::Down {
                    at as f32
                } else {
                    0.0
                },
                ..Pixel::default()
            })
            .collect();
        let coarse = self.coarse_channels();
        for (zone, (_, channels)) in (0u16..).zip(&found.zones) {
            for (slot, owner) in coarse.iter().enumerate() {
                if owner.is_some_and(|owner| channels.contains(&owner)) {
                    self.channels[slot].set_pixel(Some(zone));
                }
            }
        }
        self.share_functions(&names, &found);
        self.set_safe_defaults();
    }

    /// The channel that each slot is a part of: itself, or the one it is a fine byte of.
    fn coarse_channels(&self) -> Vec<Option<usize>> {
        let same = |a: &Channel, b: &Channel| a.attribute == b.attribute && a.fine == b.fine;
        let mains = |channel: &Channel| -> Vec<usize> {
            let main = Channel {
                fine: 0,
                ..Channel::new(channel.attribute)
            };
            let all = self.channels.iter().enumerate();
            all.filter(|(_, c)| same(c, &main))
                .map(|(i, _)| i)
                .collect()
        };
        let slots = self.channels.iter().enumerate();
        slots
            .map(|(slot, channel)| {
                if channel.fine == 0 {
                    return Some(slot);
                }
                let mains = mains(channel);
                let before = &self.channels[..slot];
                let nth = before.iter().filter(|c| same(c, channel)).count();
                let count = self.channels.iter().filter(|c| same(c, channel)).count();
                if count == mains.len() {
                    mains.get(nth).copied()
                } else {
                    mains.into_iter().rfind(|main| *main < slot)
                }
            })
            .collect()
    }

    /// Channels of each part that a name can mean, and the light that part gives. Names that are
    /// not clear only matter when they would hide what a light does.
    fn parts(&self, names: &[Name]) -> BTreeMap<Part, (Vec<usize>, BTreeSet<Attribute>)> {
        let mut parts: BTreeMap<Part, (Vec<usize>, BTreeSet<Attribute>)> = BTreeMap::new();
        let channels = self.channels.iter().zip(names).enumerate();
        for (slot, (channel, name)) in channels.filter(|(_, (c, n))| c.fine == 0 && n.clear) {
            if let Some(part) = name.part() {
                let (slots, light) = parts.entry(part).or_default();
                slots.push(slot);
                light.extend(Some(channel.attribute).filter(gives_light));
            }
        }
        parts.retain(|_, (_, light)| !light.is_empty());
        parts
    }

    /// "Red 1" and "Red 2", or "Left 1" and "Right 1". Every part has to give the same light.
    fn numbered(&self, names: &[Name]) -> Option<Found> {
        let mut parts = self.parts(names);
        parts.retain(|(_, number), _| number.is_some());
        let first = (None, Some(1));
        if !parts.contains_key(&first) && parts.contains_key(&(None, Some(2))) {
            // The first one has no number when a light has "Dimmer" and "Dimmer 2".
            let (second, light) = &parts[&(None, Some(2))];
            let light = light.clone();
            let same = second.iter().map(|slot| names[*slot].function.as_str());
            let same: Vec<_> = same
                .filter_map(|function| {
                    let mut plain = names.iter().enumerate().filter(|(slot, name)| {
                        let main = self.channels[*slot].fine == 0;
                        main && name.clear && name.part().is_none() && name.function == function
                    });
                    let (slot, _) = plain.next()?;
                    plain.next().is_none().then_some(slot)
                })
                .collect();
            let given = same.iter().map(|slot| self.channels[*slot].attribute);
            if given.filter(gives_light).collect::<BTreeSet<_>>() == light {
                parts.insert(first, (same, light));
            }
        }
        let places: BTreeSet<_> = parts.keys().map(|(place, _)| place.clone()).collect();
        for place in &places {
            let numbers = parts.keys().filter(|(p, _)| p == place);
            if !numbers.zip(1..).all(|((_, number), n)| *number == Some(n)) {
                return None;
            }
        }
        let light = parts.values().next()?.1.clone();
        if parts.len() < 2 || parts.values().any(|(_, other)| *other != light) {
            return None;
        }
        let slots = parts.values().flat_map(|(slots, _)| slots);
        if !self.explains(&light, &slots.copied().collect()) {
            return None;
        }
        // In the order of the channels, which is the order of the lamps in nearly every light.
        let mut parts: Vec<_> = parts.into_iter().collect();
        parts.sort_by_key(|(_, (slots, _))| slots.iter().min().copied());
        let zones = parts.into_iter().map(|((place, number), (slots, _))| {
            let number = number.unwrap_or_default();
            let label = match place {
                Some(place) => format!("{} {number}", capital(&place)),
                None => number.to_string(),
            };
            (label, slots)
        });
        Some(Found {
            zones: zones.collect(),
            line: Line::Across,
        })
    }

    /// "Red Left" and "Red Right", or a beam with something around it.
    fn placed(&self, names: &[Name]) -> Option<Found> {
        let mut parts = self.parts(names);
        parts.retain(|(place, number), _| place.is_some() && number.is_none());
        let named = |place: &str| (Some(place.to_owned()), None);
        let around = ["aura", "plate", "smd", "halo"].map(named);
        if parts.len() == 1 && around.iter().any(|part| parts.contains_key(part)) {
            // "Red" and "SMD Red": the lamps without a name are the beam.
            let channels = self.channels.iter().zip(names).enumerate();
            let plain = channels.filter(|(_, (channel, name))| {
                channel.fine == 0
                    && name.clear
                    && name.part().is_none()
                    && channel.attribute.is_colour()
            });
            let plain: Vec<_> = plain.map(|(slot, _)| slot).collect();
            let light: BTreeSet<_> = plain.iter().map(|s| self.channels[*s].attribute).collect();
            if light.len() >= 3 {
                parts.insert(named("beam"), (plain, light));
            }
        }
        if parts.len() < 2 {
            return None;
        }
        let known = |places: &[&str]| {
            let mut all = parts.keys().filter_map(|(place, _)| place.as_deref());
            all.all(|place| places.contains(&place))
        };
        let (places, line) = PLACES.iter().find(|(places, _)| known(places))?;
        let slots: BTreeSet<_> = parts
            .values()
            .flat_map(|(slots, _)| slots)
            .copied()
            .collect();
        if !parts
            .values()
            .all(|(_, light)| self.explains(light, &slots))
        {
            return None;
        }
        let zones = places.iter().filter_map(|place| {
            let (slots, _) = parts.remove(&named(place))?;
            Some((capital(place), slots))
        });
        Some(Found {
            zones: zones.collect(),
            line: *line,
        })
    }

    /// False when a part would only be a piece of a lamp, such as one of two green channels next to
    /// red and blue that are in no part.
    fn explains(&self, light: &BTreeSet<Attribute>, slots: &BTreeSet<usize>) -> bool {
        let other_colours = self.channels.iter().enumerate().any(|(slot, channel)| {
            channel.fine == 0 && channel.attribute.is_colour() && !slots.contains(&slot)
        });
        !other_colours || light.iter().filter(|a| a.is_colour()).count() >= 3
    }

    /// Lets "Index 1" and "Index 2" be one function on two zones. An import gives the second one of
    /// most functions a number of its own.
    fn share_functions(&mut self, names: &[Name], found: &Found) {
        let mut known: BTreeMap<&str, Attribute> = BTreeMap::new();
        let is_other = |a: &Attribute| matches!(a, Attribute::Other(OtherId(_)));
        for slot in found.zones.iter().flat_map(|(_, slots)| slots) {
            let attribute = self.channels[*slot].attribute;
            let first = known.entry(&names[*slot].function).or_insert(attribute);
            if is_other(first) && !is_other(&attribute) {
                *first = attribute;
            }
        }
        for (_, slots) in &found.zones {
            for slot in slots {
                let function = names[*slot].function.as_str();
                let alone = slots.iter().filter(|s| names[**s].function == function);
                let old = self.channels[*slot].attribute;
                let new = known[function];
                if !is_other(&old) || old == new || alone.count() > 1 {
                    continue;
                }
                for channel in &mut self.channels {
                    channel.replace(old, new);
                }
            }
        }
    }
}

impl Channel {
    fn set_pixel(&mut self, pixel: Option<u16>) {
        self.pixel = pixel;
        for alternative in &mut self.alternatives {
            alternative.channel.pixel = pixel;
        }
    }

    fn replace(&mut self, old: Attribute, new: Attribute) {
        if self.attribute == old {
            self.attribute = new;
        }
        let levels = self.ranges.iter_mut().filter_map(|r| r.level.as_mut());
        levels
            .filter(|level| level.attribute == old)
            .for_each(|level| level.attribute = new);
    }
}

fn gives_light(attribute: &Attribute) -> bool {
    attribute.is_colour() || attribute.is_filter() || *attribute == Attribute::Dimmer
}

fn capital(word: &str) -> String {
    if word == "smd" {
        return "SMD".into();
    }
    let mut letters = word.chars();
    let first = letters.next().map(|l| l.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Attribute::*;

    /// Channels by name. A name that ends with "'" is a fine byte.
    fn mode(channels: &[(Attribute, &str)]) -> Mode {
        let channels = channels.iter().map(|(attribute, label)| Channel {
            fine: u8::from(*label == "'"),
            label: label.trim_end_matches('\'').into(),
            ..Channel::new(*attribute)
        });
        let mut mode = Mode {
            name: String::new(),
            channels: channels.collect(),
            pixels: Vec::new(),
        };
        mode.find_zones();
        mode
    }

    fn labels(mode: &Mode) -> Vec<&str> {
        mode.pixels.iter().map(|p| p.label.as_str()).collect()
    }

    fn pixels(mode: &Mode) -> Vec<Option<u16>> {
        mode.channels.iter().map(|c| c.pixel).collect()
    }

    const NOT_ONE: OtherId = OtherId(4);

    #[test]
    fn numbers_make_zones() {
        let light = mode(&[
            (Dimmer, ""),
            (Red, "Red 1"),
            (Green, "Green 1"),
            (Red, "Segment 2 Red"),
            (Green, "Green (LED2)"),
            (Effect, "Program 1"),
        ]);
        assert_eq!(labels(&light), ["1", "2"]);
        let (first, second) = (Some(0), Some(1));
        assert_eq!(
            pixels(&light),
            [None, first, first, second, second, None],
            "the master dimmer and the programs stay with the whole light"
        );
        assert_eq!((light.pixels[1].x, light.pixels[1].y), (1.0, 0.0));
        // Colours wait at full behind a dimmer that is closed.
        assert_eq!(light.channels[0].default, 0.0);
        assert_eq!(light.channels[1].default, 1.0);
    }

    #[test]
    fn fine_bytes_go_with_their_channel() {
        let first = [(Dimmer, "Dimmer 1"), (Dimmer, "'")];
        let second = [(Dimmer, "Dimmer 2"), (Dimmer, "'")];
        let side_by_side = mode(&[first, second].concat());
        assert_eq!(pixels(&side_by_side), [Some(0), Some(0), Some(1), Some(1)]);
        let apart = mode(&[first[0], second[0], first[1], second[1]]);
        assert_eq!(pixels(&apart), [Some(0), Some(1), Some(0), Some(1)]);
    }

    #[test]
    fn the_first_of_several_parts_can_have_no_number() {
        let light = mode(&[
            (Dimmer, ""),
            (ColourTemperature, ""),
            (Dimmer, "Dimmer 2"),
            (Other(NOT_ONE), "Color Temperature 2"),
        ]);
        assert_eq!(pixels(&light), [Some(0), Some(0), Some(1), Some(1)]);
        // The import could not know that this is the same function on another part.
        assert_eq!(light.channels[3].attribute, ColourTemperature);
    }

    #[test]
    fn places_make_zones() {
        let aura = mode(&[
            (Dimmer, "Beam dimmer"),
            (Red, "Beam red"),
            (Dimmer, "Aura dimmer"),
            (Red, "Aura red"),
        ]);
        assert_eq!(labels(&aura), ["Beam", "Aura"]);
        let sides = mode(&[(Red, "Red Right"), (Red, "Red Left")]);
        assert_eq!(labels(&sides), ["Left", "Right"]);
        assert_eq!(pixels(&sides), [Some(1), Some(0)]);
        let rows = mode(&[(White, "Top White"), (White, "Bottom White")]);
        assert_eq!((rows.pixels[1].x, rows.pixels[1].y), (0.0, 1.0));
        let around = mode(&[
            (Red, ""),
            (Green, ""),
            (Blue, ""),
            (Red, "SMD Red"),
            (Green, "SMD Green"),
            (Blue, "SMD Blue"),
        ]);
        assert_eq!(labels(&around), ["Beam", "SMD"]);
    }

    #[test]
    fn what_could_mean_something_else_stays_whole() {
        let lights: &[&[(Attribute, &str)]] = &[
            // Colours that built-in effects run through.
            &[(Red, "Red Effect Color 1"), (Red, "Red Effect Color 2")],
            &[(Red, "Color 1 Red"), (Red, "Color 2 Red")],
            &[(Red, ""), (Red, "Red 2nd")],
            &[(Red, "Red"), (Red, "Red Background")],
            // Two kinds of green LEDs in one lamp.
            &[
                (Red, ""),
                (Blue, ""),
                (Green, "Green (Inner LEDs)"),
                (Green, "Green (Outer LEDs)"),
            ],
            // Not the same light in every part.
            &[(Red, "Red 1"), (Green, "Green 2")],
            // A number is missing.
            &[(Red, "Red 1"), (Red, "Red 3")],
            // Two parts that move, but one lamp.
            &[(Tilt, "Tilt 1"), (Tilt, "Tilt 2"), (Dimmer, "")],
            &[(Red, ""), (Green, ""), (Blue, ""), (Dimmer, "")],
        ];
        for light in lights {
            assert_eq!(labels(&mode(light)), [""; 0], "{light:?}");
        }
    }

    #[test]
    fn known_zones_lasers_and_adjusted_lights_stay_as_they_are() {
        let plain = |id: &str, category: &str| {
            let channels = ["Red 1", "Red 2"].map(|label| Channel {
                label: label.into(),
                ..Channel::new(Red)
            });
            let mut profile = FixtureProfile {
                id: id.into(),
                manufacturer: String::new(),
                name: String::new(),
                aliases: Vec::new(),
                categories: vec![category.into()],
                modes: vec![Mode {
                    name: String::new(),
                    channels: channels.into(),
                    pixels: Vec::new(),
                }],
                source: None,
            };
            profile.find_zones();
            profile.modes.remove(0)
        };
        assert_eq!(plain("ofl/a/b", "Strobe").zone_count(), 2);
        assert_eq!(plain("ofl/a/b", "Laser").zone_count(), 0);
        assert_eq!(plain("custom/a-b", "Strobe").zone_count(), 0);

        let mut light = mode(&[(Red, "Red 1"), (Red, "Red 2")]);
        light.pixels[0].x = 5.0;
        let before = light.clone();
        light.find_zones();
        assert_eq!(light, before);
    }
}
