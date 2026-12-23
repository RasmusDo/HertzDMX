//! Looks for lasers, in a folder of their own. No other look touches a laser, and nothing here lets
//! one give light: the user turns lasers on, and the engine holds every value inside the limits.
//!
//! Only lasers that say how they are turned off and which channel holds their patterns get looks.
//! Built-in programs are never used, because they ignore the size and the area. Nothing flashes
//! faster than once in a few beats.

use crate::colours::Rgb;
use crate::random::Random;
use crate::travel::{colours as colour_effect, Motion};
use hertz_model::{
    Attribute, Channel, Effect, EffectKind, FixtureId, LaserLimits, Line, Look, Mode, Path, Phase,
    Project, Range, SizeDirection, StepTiming, Time, Values, Wait,
};
use std::collections::BTreeSet;

type Shots = Vec<(StepTiming, Look)>;

const PATTERNS: usize = 4;
/// How much of its area and of its largest size a laser uses.
const ROOM: f32 = 0.8;

struct Laser {
    id: FixtureId,
    limits: LaserLimits,
    /// On, in the middle of its area, with the first pattern and nothing that turns.
    values: Values,
    /// The channel that turns it on, with its place for off.
    off: (Attribute, f32),
    pattern: Attribute,
    patterns: Vec<f32>,
    turning: Option<(Attribute, f32)>,
    /// Goes through several colours by itself, for lasers that cannot be told which.
    colourful: Option<(Attribute, f32)>,
    mixes: bool,
    moves: bool,
    zooms: bool,
}

fn middle(range: &Range) -> f32 {
    (f32::from(range.from) + f32::from(range.to)) / 2.0 / 255.0
}

fn named(range: &Range, words: &[&str]) -> bool {
    let label = range.label.to_lowercase();
    words.iter().any(|word| label.contains(word))
}

fn is_off(range: &Range) -> bool {
    named(range, &["laser off", "beam off", "light off", "blackout"])
}

/// The value for a pattern of this size, from 0.0 to 1.0. Nothing when nobody knows which end of
/// the channel is the large one.
fn sized(limits: &LaserLimits, size: f32) -> Option<f32> {
    match limits.size_direction {
        SizeDirection::Unknown => None,
        SizeDirection::HigherIsLarger => Some(size),
        SizeDirection::HigherIsSmaller => Some(1.0 - size),
    }
}

/// Where the channel shows the colour that comes closest, from the names in the manual.
fn colour_place(channel: &Channel, colour: Rgb) -> Option<f32> {
    const COLOURS: [(&str, Rgb); 10] = [
        ("red", [1.0, 0.0, 0.0]),
        ("orange", [1.0, 0.5, 0.0]),
        ("yellow", [1.0, 1.0, 0.0]),
        ("green", [0.0, 1.0, 0.0]),
        ("cyan", [0.0, 1.0, 1.0]),
        ("blue", [0.0, 0.0, 1.0]),
        ("purple", [0.5, 0.0, 1.0]),
        ("magenta", [1.0, 0.0, 1.0]),
        ("pink", [1.0, 0.0, 0.5]),
        ("white", [1.0, 1.0, 1.0]),
    ];
    let far = |other: Rgb| -> f32 { (0..3).map(|i| (other[i] - colour[i]).powi(2)).sum() };
    let places = channel.ranges.iter().filter(|r| !r.moves);
    let places = places.filter_map(|range| {
        let label = range.label.to_lowercase();
        let (_, shown) = COLOURS.iter().find(|(name, _)| *name == label)?;
        Some((far(*shown), middle(range)))
    });
    let closest = places.min_by(|a, b| a.0.total_cmp(&b.0));
    closest.map(|(_, place)| place)
}

impl Laser {
    fn new(id: FixtureId, mode: &Mode, limits: LaserLimits, colour: Option<Rgb>) -> Option<Self> {
        // Devices with zones are lasers and other lights in one, and nobody knows which is which.
        if mode.zone_count() > 0 {
            return None;
        }
        let channels = || mode.channels.iter().filter(|c| c.fine == 0);
        let labelled = |word: &str| {
            let word = word.to_owned();
            channels().filter(move |c| c.label.to_lowercase().starts_with(&word))
        };
        let mut values = mode.defaults();

        let switch = channels().find_map(|channel| {
            let off = channel.ranges.iter().find(|r| is_off(r))?;
            let on = channel.ranges.iter().find(|range| {
                let label = range.label.to_lowercase();
                let manual = label == "on" || label == "static pattern" || label.contains("dmx");
                manual && !range.moves && !is_off(range)
            })?;
            Some((channel.attribute, middle(off), middle(on)))
        });
        if mode.has(Attribute::Dimmer) {
            values.insert(Attribute::Dimmer, 1.0);
        }
        let off = match switch {
            Some((attribute, off, on)) => {
                values.insert(attribute, on);
                (attribute, off)
            }
            None if mode.has(Attribute::Dimmer) => (Attribute::Dimmer, 0.0),
            None => return None,
        };

        let pattern = labelled("pattern").find(|c| {
            let label = c.label.to_lowercase();
            !label.contains("group") && !label.contains("buildup")
        })?;
        // One dot holds all of the light in one place, and some symbols have no place on a stage.
        const NOT: [&str; 7] = [
            "no function",
            "dot",
            "point",
            "swastika",
            "off",
            "closed",
            "random",
        ];
        let mut patterns: Vec<f32> = pattern
            .ranges
            .iter()
            .filter(|r| !r.moves && !r.label.is_empty() && !named(r, &NOT))
            .map(middle)
            .collect();
        if patterns.is_empty() {
            return None;
        }
        // From all over the list, because patterns next to each other look alike.
        let count = patterns.len().min(PATTERNS);
        patterns = (0..count)
            .map(|i| patterns[i * patterns.len() / count])
            .collect();
        values.insert(pattern.attribute, patterns[0]);

        let turning = labelled("rotation").find_map(|channel| {
            let range = channel.ranges.iter().find(|r| {
                !r.moves && named(r, &["turning", "cw"]) && !named(r, &["bidirectional"])
            })?;
            let (from, to) = (f32::from(range.from), f32::from(range.to));
            let slow_last = range.label.to_lowercase().contains("to slow");
            let part = if slow_last { 0.8 } else { 0.2 };
            Some((channel.attribute, (from + (to - from) * part) / 255.0))
        });

        let mixes = mode.has(Attribute::Red);
        let mut colourful = None;
        let own = channels().find(|c| c.label.to_lowercase().starts_with("color"));
        if mixes {
            for (attribute, part) in [Attribute::Red, Attribute::Green, Attribute::Blue]
                .into_iter()
                .zip(colour.unwrap_or([1.0; 3]))
            {
                values.insert(attribute, part);
            }
        } else if let Some(channel) = own {
            if let Some(place) = colour.and_then(|colour| colour_place(channel, colour)) {
                values.insert(channel.attribute, place);
            }
            let mut many = channel.ranges.iter().filter(|r| !r.moves);
            colourful = many
                .find(|r| named(r, &["rainbow", "multi-color", "multiple color"]))
                .map(|range| (channel.attribute, middle(range)));
        }

        let area = |[low, high]: [f32; 2]| (low + high) / 2.0;
        let moves = mode.has(Attribute::Pan) || mode.has(Attribute::Tilt);
        for (attribute, area) in [
            (Attribute::Pan, area(limits.pan)),
            (Attribute::Tilt, area(limits.tilt)),
        ] {
            if mode.has(attribute) {
                values.insert(attribute, area);
            }
        }
        let size = sized(&limits, limits.size * ROOM);
        if let Some(size) = size.filter(|_| mode.has(Attribute::Zoom)) {
            values.insert(Attribute::Zoom, size);
        }
        Some(Self {
            id,
            limits,
            values,
            off,
            pattern: pattern.attribute,
            patterns,
            turning,
            colourful,
            mixes,
            moves,
            zooms: size.is_some() && mode.has(Attribute::Zoom),
        })
    }

    fn effect(&self, start: f32, kind: EffectKind) -> Effect {
        Effect {
            id: 0,
            fixtures: vec![self.id],
            groups: Vec::new(),
            zones: false,
            phase: Phase { start, spread: 0.0 },
            pattern: Default::default(),
            beat_master: None,
            speed_master: None,
            kind,
            during: None,
            muted: false,
        }
    }

    /// Around the middle of its own area, and never up to the edge.
    fn movement(&self, motion: Motion, beats: f32) -> EffectKind {
        let width = |[low, high]: [f32; 2]| (high - low) * ROOM;
        let size = [width(self.limits.pan), width(self.limits.tilt)];
        let mut kind = motion.kind(size, beats);
        if let EffectKind::Position { relative, path, .. } = &mut kind {
            *relative = false;
            let middle = |[low, high]: [f32; 2]| (low + high) / 2.0;
            *path = Path {
                center: [middle(self.limits.pan), middle(self.limits.tilt)],
                ..path.clone()
            };
        }
        kind
    }
}

pub struct Lasers {
    lasers: Vec<Laser>,
    colours: Vec<Rgb>,
}

impl Lasers {
    /// The lasers among these lights that looks can be made for, or among all lights.
    pub fn new(project: &Project, picked: &BTreeSet<FixtureId>, colours: &[Rgb]) -> Self {
        let mut fixtures: Vec<_> = project.fixtures.iter().collect();
        fixtures.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.id.cmp(&b.id)));
        let lasers = fixtures.into_iter().filter_map(|fixture| {
            let wanted = picked.is_empty() || picked.contains(&fixture.id);
            let limits = fixture.limits.filter(|_| wanted)?;
            let mode = project.mode_of(fixture)?;
            Laser::new(fixture.id, mode, limits, colours.first().copied())
        });
        Self {
            lasers: lasers.collect(),
            colours: colours.to_vec(),
        }
    }

    pub fn ids(&self) -> BTreeSet<FixtureId> {
        self.lasers.iter().map(|laser| laser.id).collect()
    }

    /// Every look sets the same things, so that the next one replaces the one before.
    pub fn looks(&self, seed: u32) -> Vec<(&'static str, Shots)> {
        let mut made = Vec::new();
        if self.lasers.is_empty() {
            return made;
        }
        let still = |pattern: usize| {
            let mut look = Look::default();
            for laser in &self.lasers {
                let mut values = laser.values.clone();
                let place = laser.patterns[pattern % laser.patterns.len()];
                values.insert(laser.pattern, place);
                look.values.insert(laser.id, values);
            }
            look
        };
        let shot = |beats: f32, look: Look| {
            let timing = StepTiming {
                name: String::new(),
                fade: Time::Beats(0.0),
                wait: Wait::Beats(beats),
            };
            (timing, look)
        };
        let steady = |look: Look| vec![shot(8.0, look)];
        // Changes only the lasers that can do it. Nothing when none can.
        let change = |pattern: usize, how: &dyn Fn(usize, &Laser, &mut Look) -> bool| {
            let mut look = still(pattern);
            let mut changed = false;
            for (number, laser) in self.lasers.iter().enumerate() {
                changed |= how(number, laser, &mut look);
            }
            changed.then_some(look)
        };
        let set = |look: &mut Look, laser: &Laser, place: Option<(Attribute, f32)>| {
            let values = look.values.entry(laser.id).or_default();
            values.extend(place);
            place.is_some()
        };
        let mut order: Vec<usize> = (0..PATTERNS).collect();
        Random::new(seed, "lasers").shuffle(&mut order);

        made.push(("Laser pattern", steady(still(order[0]))));
        for (name, motion, beats) in [
            ("Laser sway", Motion::Eight, 16.0),
            ("Laser circle", Motion::Circle, 8.0),
        ] {
            let look = change(order[1], &|number, laser, look| {
                if laser.moves {
                    // Neighbours are on opposite sides.
                    let start = 180.0 * (number % 2) as f32;
                    look.add_effect(laser.effect(start, laser.movement(motion, beats)));
                }
                laser.moves
            });
            made.extend(look.map(|look| (name, steady(look))));
        }
        let turn = change(order[2], &|_, laser, look| set(look, laser, laser.turning));
        made.extend(turn.map(|look| ("Laser turn", steady(look))));
        let breathe = change(order[2], &|_, laser, look| {
            let size = |part: f32| sized(&laser.limits, laser.limits.size * part);
            let ends = size(0.4).zip(size(ROOM)).filter(|_| laser.zooms);
            if let Some((small, large)) = ends {
                let points = [
                    (0.0, small, Line::Smooth),
                    (0.5, large, Line::Smooth),
                    (1.0, small, Line::Linear),
                ];
                let kind = crate::toolkit::curve(
                    Attribute::Zoom,
                    &points,
                    8.0,
                    hertz_model::Blend::Replace,
                );
                look.add_effect(laser.effect(0.0, kind));
            }
            ends.is_some()
        });
        made.extend(breathe.map(|look| ("Laser breathe", steady(look))));
        let colourful = change(order[3], &|_, laser, look| {
            if laser.mixes && self.colours.len() > 1 {
                look.add_effect(laser.effect(0.0, colour_effect(&self.colours, 2.0, 2.0)));
                return true;
            }
            set(look, laser, laser.colourful)
        });
        made.extend(colourful.map(|look| ("Laser colors", steady(look))));
        if self.lasers.iter().any(|laser| laser.patterns.len() > 1) {
            let shots = order.iter().map(|pattern| shot(8.0, still(*pattern)));
            made.push(("Laser pattern change", shots.collect()));
        }
        let mut dark = still(order[0]);
        for laser in &self.lasers {
            set(&mut dark, laser, Some(laser.off));
        }
        let bursts = vec![shot(4.0, still(order[0])), shot(4.0, dark)];
        made.push(("Laser on and off", bursts));
        made
    }
}
