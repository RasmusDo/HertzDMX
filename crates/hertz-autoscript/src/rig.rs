//! What the lights can do and where they stand.

use hertz_model::{
    fixture_of, rest_id, zone_id, Attribute, Fixture, FixtureId, FixtureProfile, Look, Mode,
    Project, Values, Zone,
};
use serde::Serialize;
use std::collections::BTreeSet;

/// Lights this close together, in grid units, count as one row.
const ROW_GAP: f32 = 0.5;
/// With more rows than this, one long line across the stage looks better and is easier to edit.
const MOST_LINES: usize = 4;
/// Pan and tilt range in degrees of most moving heads, for profiles that do not say it.
const USUAL_REACH: [f32; 2] = [540.0, 270.0];
/// The names of these lights list their channels, such as "Dimmer + RGBW + Strobe".
const GENERIC: &str = "Generic";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Colour {
    /// Red, green and blue lamps, or cyan, magenta and yellow filters.
    Mixes,
    /// Only the colours on a wheel.
    Wheel,
    None,
}

/// What a light does best when the music drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Made to flash.
    Strobe,
    /// Warm white light towards the audience, or a lamp on a dimmer. They take a moment to go dark,
    /// so they hit slowly instead of flashing.
    Blinder,
    /// Only ultraviolet, which makes white clothes glow and hardly lights anything else.
    Blacklight,
    Mover,
    /// Lights a part of the stage in a colour.
    Wash,
}

/// What a moving light is made for, from what it is called and what it can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Head {
    /// A narrow beam that is seen in the air. It looks best with fast and large movements.
    Beam,
    /// Sharp pictures. Slower movements leave time to see them.
    Spot,
    /// Soft colour over a part of the stage.
    Wash,
}

fn head(profile: Option<&FixtureProfile>, mode: &Mode) -> Head {
    let name = profile.map_or(String::new(), |p| p.name.to_lowercase());
    let is = |words: &[&str]| words.iter().any(|word| name.contains(word));
    // A "BeamWash" is mostly soft light.
    if is(&["wash"]) {
        Head::Wash
    } else if is(&["beam", "sharpy", "pointe"]) {
        Head::Beam
    } else if is(&["spot", "profile"]) {
        Head::Spot
    } else if !mode.has(Attribute::Gobo) {
        Head::Wash
    } else if mode.has(Attribute::Prism) && !mode.has(Attribute::Iris) {
        Head::Beam
    } else {
        Head::Spot
    }
}

#[derive(Debug, Clone)]
pub struct Light<'a> {
    pub id: FixtureId,
    pub mode: &'a Mode,
    pub kind: Kind,
    /// Only means something for lights that move.
    pub head: Head,
    pub colour: Colour,
    /// Pan and tilt range in degrees, for lights that move. Some only do one of the two.
    pub reach: Option<[f32; 2]>,
    /// From -1.0 at one end of the stage to 1.0 at the other.
    pub across: f32,
    /// Grid units, from the back of the stage to the front.
    depth: f32,
    /// The light itself, or only the zones of it that the user picked.
    pub parts: Vec<FixtureId>,
    /// The parts that can take turns within the light, such as the segments of a bar.
    pub zones: Vec<FixtureId>,
    /// Parts for white light alone in a light that also has colours, with what makes them white.
    pub white_zones: Vec<(FixtureId, Values)>,
    /// The zones do not stand in one line, like in a panel or a ring.
    pub grid: bool,
    /// The zones stand from the back to the front and not from side to side.
    pub upright: bool,
    /// Several of its parts tilt or pan by themselves, like the heads of a spider light.
    pub jointed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    /// Neither a dimmer nor colours that can be turned down.
    CannotDim,
    /// A laser needs someone who decides where it points.
    Laser,
    /// Smoke and haze.
    Fog,
    /// A fan or a stand with a motor.
    NotALight,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftOut {
    pub fixture: FixtureId,
    pub reason: Reason,
}

/// The usable lights, from one end of the stage to the other.
#[derive(Debug, Clone, Default)]
pub struct Rig<'a> {
    pub lights: Vec<Light<'a>>,
    pub left_out: Vec<LeftOut>,
}

/// The speed in a text that ends with one, such as "Rotation -43rpm", in any direction.
fn rounds(label: &str) -> Option<f32> {
    let speed: f32 = label
        .split(' ')
        .next_back()?
        .strip_suffix("rpm")?
        .parse()
        .ok()?;
    Some(speed.abs())
}

impl Head {
    /// How far it moves compared to other moving lights.
    pub fn size(self) -> f32 {
        match self {
            Self::Beam => 1.3,
            Self::Spot => 0.8,
            Self::Wash => 1.0,
        }
    }
}

impl Light<'_> {
    pub fn is_partial(&self) -> bool {
        self.parts != [self.id]
    }

    pub fn has_colour(&self) -> bool {
        self.colour != Colour::None
    }

    pub fn has(&self, attribute: Attribute) -> bool {
        self.mode.has(attribute)
    }

    /// The part of the pan and tilt range that these angles take up.
    pub fn turn(&self, degrees: [f32; 2]) -> [f32; 2] {
        let reach = self.reach.unwrap_or(USUAL_REACH);
        [degrees[0] / reach[0], degrees[1] / reach[1]]
    }

    /// What gives light in a lamp that cannot mix colours. Nothing for one that is only dimmed.
    pub fn lamps(&self) -> Values {
        if self.colour == Colour::Mixes {
            return Values::new();
        }
        let lamps = self.mode.defaults().into_keys().filter(|a| a.is_colour());
        let (dark, lit): (Vec<_>, Vec<_>) = lamps.partition(|a| *a == Attribute::Uv);
        let lamps = if lit.is_empty() { dark } else { lit };
        lamps.into_iter().map(|lamp| (lamp, 1.0)).collect()
    }

    /// The values for a narrow beam and for a wide one.
    pub fn zoom(&self) -> Option<[f32; 2]> {
        const PROGRAMS: [&str; 7] = [
            "auto", "function", "slow", "fast", "grow", "shrink", "opposite",
        ];
        let mut channels = self.mode.channels.iter();
        let channel = channels.find(|c| c.attribute == Attribute::Zoom && c.fine == 0)?;
        let plain = channel.ranges.iter().find(|range| {
            let label = range.label.to_lowercase();
            !PROGRAMS.iter().any(|word| label.contains(word))
        });
        let (from, to, label) = match plain {
            Some(range) => (range.from, range.to, range.label.to_lowercase()),
            None if channel.ranges.is_empty() => (0, 255, String::new()),
            None => return None,
        };
        let ends = [from, to].map(|value| f32::from(value) / 255.0);
        let narrows = channel.degrees.is_some_and(|[from, to]| from > to);
        if narrows || label.contains("wide to narrow") {
            return Some([ends[1], ends[0]]);
        }
        Some(ends)
    }

    /// Everything that shapes the beam or turns the head without an end, at rest and with the beam
    /// half open. Every look sets all of it, so that nothing of the look before goes on.
    pub fn shape(&self) -> Values {
        const SHAPES: [Attribute; 7] = [
            Attribute::Gobo,
            Attribute::GoboRotation,
            Attribute::Prism,
            Attribute::PrismRotation,
            Attribute::PanRotation,
            Attribute::TiltRotation,
            Attribute::Zoom,
        ];
        let mut values = self.mode.defaults();
        values.retain(|attribute, _| SHAPES.contains(attribute));
        match self.zoom() {
            Some([narrow, wide]) => {
                values.insert(Attribute::Zoom, (narrow + wide) / 2.0);
            }
            None => {
                values.remove(&Attribute::Zoom);
            }
        }
        values
    }

    /// Turns the head or the bar around and around, for lights that can.
    pub fn roll(&self, fast: bool) -> Values {
        let turns = [Attribute::PanRotation, Attribute::TiltRotation].into_iter();
        turns
            .filter_map(|attribute| Some((attribute, self.spin(attribute, fast)?)))
            .collect()
    }

    /// The value in the middle of every range of this channel that fits.
    fn places(&self, attribute: Attribute, fits: impl Fn(&str) -> bool) -> Vec<f32> {
        let mut channels = self.mode.channels.iter();
        let channel = channels.find(|c| c.attribute == attribute && c.fine == 0);
        let ranges = channel.map_or(&[][..], |c| &c.ranges);
        ranges
            .iter()
            .filter(|r| fits(&r.label.to_lowercase()))
            .map(|r| (f32::from(r.from) + f32::from(r.to)) / 2.0 / 255.0)
            .collect()
    }

    /// Places on the gobo wheel with a picture that stands still.
    pub fn gobos(&self) -> Vec<f32> {
        const NOT: [&str; 10] = [
            "open", "shake", "rotat", "stop", "function", "random", "slow", "fast", "macro",
            "scroll",
        ];
        let mut gobos = self.places(Attribute::Gobo, |label| {
            !label.is_empty() && !NOT.iter().any(|word| label.contains(word))
        });
        // The same picture can be there twice.
        gobos.truncate(8);
        gobos
    }

    /// Where the prism is in the light and does nothing else.
    pub fn prism(&self) -> Option<f32> {
        const OUT: [&str; 4] = ["function", "shake", "stop", "open"];
        const MOVING: [&str; 4] = ["rotat", "slow", "macro", "deg"];
        let find = |not: &[&str]| {
            let places = self.places(Attribute::Prism, |label| {
                label.contains("prism") && !not.iter().any(|word| label.contains(word))
            });
            places.first().copied()
        };
        // Some lights only have prisms that turn.
        find(&[OUT, MOVING].concat()).or_else(|| find(&OUT))
    }

    /// Turns a gobo or prism all the time.
    pub fn spin(&self, attribute: Attribute, fast: bool) -> Option<f32> {
        let mut channels = self.mode.channels.iter();
        let channel = channels.find(|c| c.attribute == attribute && c.fine == 0)?;
        channel.ranges.iter().find_map(|range| {
            let label = range.label.to_lowercase();
            if !label.contains("rotat") && !label.contains("continuous") {
                return None;
            }
            let (from, to) = label.split_once(" to ")?;
            let slow_first = if let (Some(from), Some(to)) = (rounds(from), rounds(to)) {
                from < to
            } else {
                let slow = |text: &str| text.contains("slow");
                if !label.contains("fast") || slow(from) == slow(to) {
                    return None;
                }
                slow(from)
            };
            let (slow, quick) = if slow_first {
                (range.from, range.to)
            } else {
                (range.to, range.from)
            };
            let part = if fast { 0.7 } else { 0.2 };
            let value = f32::from(slow) + (f32::from(quick) - f32::from(slow)) * part;
            Some(value / 255.0)
        })
    }

    /// Where a light keeps its ready-made colours.
    pub fn wheel_channel(&self) -> Attribute {
        if self.has(Attribute::ColourWheel) {
            Attribute::ColourWheel
        } else {
            Attribute::ColourPreset
        }
    }

    /// Places on the colour wheel, or among the ready-made colours, with the colour they show.
    pub fn wheel(&self) -> Vec<(f32, [f32; 3])> {
        let attribute = self.wheel_channel();
        let wheel = self.mode.channels.iter();
        let mut wheel = wheel.filter(|c| c.attribute == attribute && c.fine == 0);
        let ranges = wheel.next().map_or(&[][..], |c| &c.ranges);
        let single = ranges.iter().filter(|r| r.colours.len() == 1);
        single
            .map(|range| {
                let value = (f32::from(range.from) + f32::from(range.to)) / 2.0 / 255.0;
                let mut values = self.mode.defaults();
                values.extend(self.lamps());
                values.insert(attribute, value);
                (value, self.mode.colour(&values))
            })
            // Some lists begin with a place that is dark.
            .filter(|(_, colour)| colour.iter().any(|part| *part > 0.0))
            .collect()
    }
}

/// Imported files often have no categories, so the name has to do.
fn kind(profile: Option<&FixtureProfile>, light: &Light) -> Kind {
    let is = |category: &str, word: &str| {
        profile.is_some_and(|p| {
            let named = p.manufacturer != GENERIC && p.name.to_lowercase().contains(word);
            named || p.categories.iter().any(|c| c == category)
        })
    };
    let lamps = light.lamps();
    let turns = light.has(Attribute::Pan) && light.has(Attribute::Tilt);
    let blinder = is("Blinder", "blinder");
    let strobe = is("Strobe", "strobe");
    // Many are listed as both, with what they are made for first.
    let strobe_first = profile.is_some_and(|p| {
        let mut listed = p
            .categories
            .iter()
            .filter(|c| *c == "Strobe" || *c == "Blinder");
        listed.next().is_some_and(|c| c == "Strobe") && !p.name.to_lowercase().contains("blinder")
    });
    // A strobe on a motor that only tilts is still a strobe.
    let flashes = blinder || strobe;
    if light.reach.is_some() && (turns || !flashes) {
        Kind::Mover
    } else if !light.has_colour() && lamps.contains_key(&Attribute::Uv) {
        Kind::Blacklight
    } else if blinder && !strobe_first {
        Kind::Blinder
    } else if flashes {
        Kind::Strobe
    } else if !light.has_colour() {
        Kind::Blinder
    } else {
        Kind::Wash
    }
}

/// The parts that take turns, those for white light, and whether the first ones form a grid or an
/// upright line.
type Zones = (Vec<FixtureId>, Vec<(FixtureId, Values)>, [bool; 2]);

fn zones(project: &Project, fixture: &Fixture, mode: &Mode) -> Zones {
    if project.zone_count(fixture) == 0 {
        return Zones::default();
    }
    let zones = mode.zones();
    let mixes = zones.iter().any(|zone| zone.mixes);
    let (main, others): (Vec<Zone>, Vec<Zone>) = zones
        .into_iter()
        .filter(|zone| zone.resting.contains_key(&Attribute::Dimmer))
        .partition(|zone| zone.mixes || !mixes);
    let id = |zone: &Zone| zone_id(fixture.id, zone.number);
    let white = others.iter().filter(|zone| zone.only_white).map(|zone| {
        let lamps = zone.resting.keys().filter(|a| a.is_white());
        (id(zone), lamps.map(|a| (*a, 1.0)).collect())
    });
    let several = |axis: usize| {
        let places = main
            .iter()
            .map(|zone| (zone.place[axis] * 50.0).round() as i32);
        places.collect::<BTreeSet<_>>().len() > 1
    };
    let shape = [several(0) && several(1), !several(0) && several(1)];
    (main.iter().map(id).collect(), white.collect(), shape)
}

/// True if at least two parts of a light move by themselves.
fn jointed(mode: &Mode) -> bool {
    let moving = mode
        .channels
        .iter()
        .filter(|c| matches!(c.attribute, Attribute::Pan | Attribute::Tilt));
    moving
        .filter_map(|c| c.pixel)
        .collect::<BTreeSet<_>>()
        .len()
        > 1
}

fn reach(mode: &Mode) -> Option<[f32; 2]> {
    if !mode.has(Attribute::Pan) && !mode.has(Attribute::Tilt) {
        return None;
    }
    let range = |attribute, usual| {
        let degrees = mode
            .channels
            .iter()
            .filter(|c| c.attribute == attribute)
            .find_map(|c| c.degrees);
        let range = degrees.map_or(usual, |[from, to]: [f32; 2]| (to - from).abs());
        if range >= 1.0 {
            range
        } else {
            usual
        }
    };
    Some([
        range(Attribute::Pan, USUAL_REACH[0]),
        range(Attribute::Tilt, USUAL_REACH[1]),
    ])
}

impl<'a> Rig<'a> {
    /// Reads these fixtures, or all of them when none are given.
    pub fn new(project: &'a Project, picked: &BTreeSet<FixtureId>) -> Self {
        let mut rig = Self::default();
        let mut placed: Vec<(&Fixture, Light)> = Vec::new();
        for fixture in &project.fixtures {
            let whole = picked.is_empty() || picked.contains(&fixture.id);
            let mut parts = vec![fixture.id];
            if !whole {
                parts = picked.iter().copied().collect();
                parts.retain(|id| fixture_of(*id) == fixture.id);
                if parts.is_empty() {
                    continue;
                }
            }
            let Some(mode) = project.mode_of(fixture) else {
                continue;
            };
            let profile = project.profiles.iter().find(|p| p.id == fixture.profile_id);
            let categories = profile.map_or(&[][..], |p| &p.categories);
            let is = |names: &[&str]| categories.iter().any(|c| names.contains(&c.as_str()));
            let (mut zones, mut white_zones, [grid, upright]) = zones(project, fixture, mode);
            let mut mixes = mode.has(Attribute::Red) || mode.has(Attribute::Cyan);
            let resting = project.resting(fixture.id).unwrap_or_default();
            if !whole {
                zones.retain(|id| parts.contains(id));
                white_zones.retain(|(id, _)| parts.contains(id));
                mixes = zones.iter().any(|id| {
                    let zone = project.resting(*id).unwrap_or_default();
                    zone.contains_key(&Attribute::Red) || zone.contains_key(&Attribute::Cyan)
                });
                // What cannot be dimmed is of no use, such as a part that only turns.
                let lit = |id: &FixtureId| {
                    zones.contains(id) || white_zones.iter().any(|(white, _)| white == id)
                };
                parts.retain(lit);
            }
            let reason = if is(&["Laser"]) || fixture.limits.is_some() {
                Some(Reason::Laser)
            } else if is(&["Smoke", "Hazer"]) || mode.has(Attribute::Fog) {
                Some(Reason::Fog)
            } else if is(&["Fan", "Stand"]) && !mixes {
                Some(Reason::NotALight)
            } else if parts.is_empty() || (!mixes && !resting.contains_key(&Attribute::Dimmer)) {
                Some(Reason::CannotDim)
            } else {
                None
            };
            if let Some(reason) = reason {
                rig.left_out.push(LeftOut {
                    fixture: fixture.id,
                    reason,
                });
                continue;
            }
            let mut light = Light {
                id: fixture.id,
                mode,
                kind: Kind::Wash,
                head: head(profile, mode),
                colour: Colour::None,
                // Zones cannot move by themselves.
                reach: reach(mode).filter(|_| whole),
                across: 0.0,
                depth: fixture.y,
                parts,
                zones,
                white_zones,
                grid,
                upright,
                jointed: project.zone_count(fixture) > 0 && jointed(mode),
            };
            if mixes {
                light.colour = Colour::Mixes;
            } else if whole && !light.wheel().is_empty() {
                light.colour = Colour::Wheel;
            }
            light.kind = kind(profile, &light);
            placed.push((fixture, light));
        }

        let ends = |at: fn(&Fixture) -> f32| {
            let all = placed.iter().map(|(f, _)| at(f));
            all.fold((f32::MAX, f32::MIN), |(low, high), v| {
                (low.min(v), high.max(v))
            })
        };
        let (wide, deep) = (ends(|f| f.x), ends(|f| f.y));
        // Lights in one column run from the back to the front instead.
        let column = wide.1 - wide.0 < ROW_GAP && deep.1 - deep.0 >= ROW_GAP;
        let (low, high) = if column { deep } else { wide };
        for (fixture, light) in &mut placed {
            let at = if column { fixture.y } else { fixture.x };
            if high > low {
                light.across = (at - low) / (high - low) * 2.0 - 1.0;
            }
            if column {
                light.depth = 0.0;
            }
        }
        rig.lights = placed.into_iter().map(|(_, light)| light).collect();
        rig.lights.sort_by(|a, b| {
            let depth = a.depth.total_cmp(&b.depth);
            a.across
                .total_cmp(&b.across)
                .then(depth)
                .then(a.id.cmp(&b.id))
        });
        rig
    }

    pub fn only(&self, keep: impl Fn(&Light) -> bool) -> Vec<&Light<'a>> {
        self.lights.iter().filter(|light| keep(light)).collect()
    }

    pub fn kind(&self, kind: Kind) -> Vec<&Light<'a>> {
        self.only(|light| light.kind == kind)
    }

    pub fn movers(&self) -> Vec<&Light<'a>> {
        self.only(|light| light.reach.is_some())
    }

    /// Lights with enough parts for something to run through them.
    pub fn zoned(&self) -> Vec<&Light<'a>> {
        let zoned = self.only(|light| light.zones.len() > 1);
        let count: usize = zoned.iter().map(|light| light.zones.len()).sum();
        if count > 2 {
            zoned
        } else {
            Vec::new()
        }
    }

    /// Lights with enough zones for a pattern inside each of them.
    pub fn patterned(&self) -> Vec<&Light<'a>> {
        self.only(|light| light.zones.len() > 2)
    }

    pub fn coloured(&self) -> Vec<&Light<'a>> {
        self.only(|light| light.has_colour())
    }
}

pub fn ids(lights: &[&Light]) -> Vec<FixtureId> {
    lights
        .iter()
        .flat_map(|light| light.parts.clone())
        .collect()
}

/// Every zone of these lights, and lights without zones as they are. Nothing when no light has several
/// zones, because the lights then do the same as before. `white` adds the parts for white light.
pub fn units(lights: &[&Light], white: bool) -> Option<Vec<FixtureId>> {
    let whites = |light: &Light| if white { light.white_zones.len() } else { 0 };
    let several = |light: &&Light| light.is_partial() || light.zones.len() + whites(light) > 1;
    if !lights.iter().any(several) {
        return None;
    }
    let units = lights.iter().flat_map(|light| {
        let whites = light.white_zones.iter().map(|(id, _)| *id);
        if light.zones.is_empty() && light.white_zones.is_empty() {
            light.parts.clone()
        } else if light.zones.is_empty() {
            whites.collect()
        } else {
            let whites = whites.filter(|_| white);
            light.zones.iter().copied().chain(whites).collect()
        }
    });
    Some(units.collect())
}

/// The rows from the back of the stage to the front, each from one end to the other.
pub fn rows<'l, 'a>(lights: &[&'l Light<'a>]) -> Vec<Vec<&'l Light<'a>>> {
    let mut by_depth = lights.to_vec();
    by_depth.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    let mut rows: Vec<Vec<&Light>> = Vec::new();
    for light in by_depth {
        match rows.last_mut() {
            Some(row) if light.depth - row[0].depth <= ROW_GAP => row.push(light),
            _ => rows.push(vec![light]),
        }
    }
    for row in &mut rows {
        row.sort_by(|a, b| a.across.total_cmp(&b.across).then(a.id.cmp(&b.id)));
    }
    rows
}

/// Lines for an effect to travel along: the rows, or one line when the lights stand in no clear rows.
/// A light that stands alone joins the row closest to it.
pub fn lines<'l, 'a>(lights: &[&'l Light<'a>]) -> Vec<Vec<&'l Light<'a>>> {
    let (mut long, alone): (Vec<_>, Vec<_>) = rows(lights).into_iter().partition(|r| r.len() > 1);
    if long.is_empty() || long.len() > MOST_LINES || alone.len() > long.len() {
        return if lights.is_empty() {
            Vec::new()
        } else {
            vec![lights.to_vec()]
        };
    }
    let depths: Vec<f32> = long.iter().map(|row| row[0].depth).collect();
    for light in alone.into_iter().flatten() {
        let far = |row: &usize| (depths[*row] - light.depth).abs();
        let closest = (0..long.len()).min_by(|a, b| far(a).total_cmp(&far(b)));
        long[closest.unwrap_or(0)].push(light);
    }
    for row in &mut long {
        row.sort_by(|a, b| a.across.total_cmp(&b.across).then(a.id.cmp(&b.id)));
    }
    long
}

/// Both halves of a line, each from the middle to its end. A light in the middle is in the first.
pub fn halves<'l, 'a>(line: &[&'l Light<'a>]) -> [Vec<&'l Light<'a>>; 2] {
    let (left, right) = line.split_at(line.len().div_ceil(2));
    [left.iter().rev().copied().collect(), right.to_vec()]
}

/// Every other light of each line, starting with the first and with the second.
pub fn alternate<'l, 'a>(lights: &[&'l Light<'a>]) -> [Vec<&'l Light<'a>>; 2] {
    let lines = lines(lights);
    [0, 1].map(|side| {
        let each = lines
            .iter()
            .flat_map(|line| line.iter().skip(side).step_by(2));
        each.copied().collect()
    })
}

/// Turns a light on in a look, or the picked zones of it.
pub fn turn_on(look: &mut Look, light: &Light) {
    let mut values = full(light);
    if light.is_partial() {
        // The zones share the shutter, and each has a dimmer of its own.
        values.remove(&Attribute::Dimmer);
        for part in &light.parts {
            let mut own = light.lamps();
            values.retain(|attribute, _| !own.contains_key(attribute));
            own.insert(Attribute::Dimmer, 1.0);
            look.values.insert(*part, own);
        }
        if !values.is_empty() {
            look.values.insert(rest_id(light.id), values);
        }
    } else {
        look.values.insert(light.id, values);
    }
}

/// Lights at full, with nothing left of a strobe below.
pub fn full(light: &Light) -> Values {
    let mut values = Values::from([(Attribute::Dimmer, 1.0)]);
    if light.has(Attribute::Shutter) {
        values.insert(Attribute::Shutter, 1.0);
    }
    if light.has(Attribute::Strobe) {
        values.insert(Attribute::Strobe, 0.0);
    }
    values.extend(light.lamps());
    if !light.is_partial() {
        values.extend(light.shape());
    }
    values
}
