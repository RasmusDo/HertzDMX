//! Zones: parts of one light that work like small lights of their own, such as the segments of a
//! bar.
//!
//! A zone has a `FixtureId` like a light, with the number of the light in the low 16 bits and the
//! number of the zone, from 1, in the high 16 bits. Looks, groups and effects can hold both kinds.
//! A value for a whole light goes to all of its zones, and a value for a zone in the same look wins.
//! What belongs to no zone, such as a shared strobe channel, is the rest of the light. `rest_id` is
//! for a look that keeps its value there while other looks have the zones.
//!
//! The drawing side of this is `apps/desktop/src/zones.ts` and `effects/cast.ts`. Both are tested
//! with `tests/zones.json`.

use crate::{Attribute, Channel, Effect, Fixture, FixtureId, Mode, Project, Values};
use std::collections::{BTreeMap, BTreeSet};

/// Higher numbers belong to zones.
pub const MAX_FIXTURE_ID: FixtureId = 0xffff;
const REST: u16 = u16::MAX;

pub fn zone_id(fixture: FixtureId, zone: u16) -> FixtureId {
    fixture_of(fixture) | u32::from(zone) << 16
}

/// Everything of a light that is in none of its zones.
pub fn rest_id(fixture: FixtureId) -> FixtureId {
    zone_id(fixture, REST)
}

pub fn is_rest(id: FixtureId) -> bool {
    zone_of(id) == Some(REST)
}

/// The light that a zone is part of. A light stays itself.
pub fn fixture_of(id: FixtureId) -> FixtureId {
    id & MAX_FIXTURE_ID
}

/// The number of a zone, from 1. Nothing for a whole light.
pub fn zone_of(id: FixtureId) -> Option<u16> {
    Some((id >> 16) as u16).filter(|zone| *zone > 0)
}

/// True if these lights and zones have this one, or the whole light that it is part of.
pub fn is_among(id: FixtureId, all: &BTreeSet<FixtureId>) -> bool {
    all.contains(&id) || all.contains(&fixture_of(id))
}

/// Where a zone is and what it can do.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    /// From 1. `zone_id` turns it into an ID.
    pub number: u16,
    pub label: String,
    /// Its middle, from the middle of the light, for a light that is drawn at its normal size.
    pub place: [f32; 2],
    /// Half its width and height.
    pub half: [f32; 2],
    /// Everything that can be set on it, at its resting value.
    pub resting: Values,
    /// Has a dimmer channel. A zone without one can be dimmed too, through its colours.
    pub dimmer: bool,
    /// Mixes red, green and blue, or filters them.
    pub mixes: bool,
    /// Only gives white light, like the tube of a strobe.
    pub only_white: bool,
    /// Has a strobe channel that the other zones do not follow.
    pub strobe: bool,
}

/// Everything that can be set on a light at its resting value: first what is in no zone, then each
/// zone in the order of the pixels. A light without zones only has the first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parts {
    pub rest: Values,
    pub zones: Vec<Values>,
}

impl Mode {
    /// One part alone is the light itself.
    pub fn zone_count(&self) -> u16 {
        if self.pixels.len() < 2 {
            0
        } else {
            self.pixels.len() as u16
        }
    }

    pub fn zones(&self) -> Vec<Zone> {
        let resting = self.resting_parts().zones;
        let own = |zone: usize, attribute| {
            let mut channels = self
                .channels
                .iter()
                .filter(|c| c.pixel == Some(zone as u16));
            channels.any(|c| c.attributes().any(|a| a == attribute))
        };
        let places = self.zone_places().into_iter();
        let zones = resting.into_iter().zip(places).zip(&self.pixels);
        zones
            .enumerate()
            .map(|(i, ((resting, (place, half)), pixel))| {
                let mixes = mixes(&resting);
                let mut colours = resting.keys().filter(|a| a.is_colour()).peekable();
                Zone {
                    number: i as u16 + 1,
                    label: pixel.label.clone(),
                    place,
                    half,
                    dimmer: own(i, Attribute::Dimmer),
                    mixes,
                    only_white: !mixes && colours.peek().is_some() && colours.all(|a| a.is_white()),
                    strobe: own(i, Attribute::Strobe),
                    resting,
                }
            })
            .collect()
    }

    /// The middle of each zone, from the middle of the light, and half its size.
    fn zone_places(&self) -> Vec<([f32; 2], [f32; 2])> {
        let [across, down] = [
            self.reach(|p| (p.x, p.width)),
            self.reach(|p| (p.y, p.height)),
        ];
        let half = self.body();
        let along = |at: f32, size: f32, (low, high): (f32, f32), half: f32| {
            let step = half * 2.0 / (high - low);
            ((at - (low + high) / 2.0) * step, size * step / 2.0)
        };
        let zones = self.pixels.iter().take(usize::from(self.zone_count()));
        zones
            .map(|pixel| {
                let (x, width) = along(pixel.x, pixel.width, across, half[0]);
                let (y, height) = along(pixel.y, pixel.height, down, half[1]);
                ([x, y], [width, height])
            })
            .collect()
    }

    /// Half the width and height of the body around the zones, where 1.0 is the distance between two
    /// lights side by side. A bar is wide, and a square is no larger than a round light.
    pub fn body(&self) -> [f32; 2] {
        let reaches = [
            self.reach(|p| (p.x, p.width)),
            self.reach(|p| (p.y, p.height)),
        ];
        let [width, height] = reaches.map(|(low, high)| high - low);
        let ratio = width.min(height) / width.max(height);
        let long = 0.45 - 0.13 * ratio;
        let short = (long * ratio).max(0.13);
        if width >= height {
            [long, short]
        } else {
            [short, long]
        }
    }

    /// Where the pixels start and end.
    fn reach(&self, side: fn(&crate::Pixel) -> (f32, f32)) -> (f32, f32) {
        let ends = self.pixels.iter().map(side);
        ends.map(|(middle, size)| (middle - size / 2.0, middle + size / 2.0))
            .reduce(|(low, high), (from, to)| (low.min(from), high.max(to)))
            .unwrap_or((-0.5, 0.5))
    }

    /// A dimmer that is not always on its slot does not count.
    fn shares_a_dimmer(&self) -> bool {
        self.channels
            .iter()
            .any(|c| c.pixel.is_none() && is_dimmer(c))
    }

    /// A light that has no dimmer for its colours gets one here. `settle` dims the colours instead,
    /// so that dimmer effects work on every light and every zone.
    pub fn resting_parts(&self) -> Parts {
        let count = usize::from(self.zone_count());
        let mut parts = Parts {
            rest: Values::new(),
            zones: vec![Values::new(); count],
        };
        for channel in self.all_channels().filter(|c| c.fine == 0) {
            let zone = channel
                .pixel
                .and_then(|pixel| parts.zones.get_mut(usize::from(pixel)));
            channel.add_defaults(zone.unwrap_or(&mut parts.rest));
        }
        let shared = parts.rest.get(&Attribute::Dimmer).copied();
        let shared = shared.filter(|_| self.shares_a_dimmer());
        let mut behind = false;
        for (values, pixel) in parts.zones.iter_mut().zip(&self.pixels) {
            // Must not light up before anyone asks for it.
            let ready = values
                .iter()
                .any(|(a, value)| a.is_colour() && *value > 0.0);
            let has_light = has_colour(values) || values.contains_key(&Attribute::Dimmer);
            match shared.filter(|_| !pixel.apart && has_light) {
                Some(shared) => {
                    behind = true;
                    let own = values.entry(Attribute::Dimmer).or_insert(1.0);
                    *own = own.min(shared);
                }
                None if has_light => {
                    let level = if ready { 0.0 } else { 1.0 };
                    values.entry(Attribute::Dimmer).or_insert(level);
                }
                None => {}
            }
        }
        if has_colour(&parts.rest) {
            parts.rest.entry(Attribute::Dimmer).or_insert(1.0);
        } else if behind {
            // The zones decide about the dimmer that they share.
            parts.rest.remove(&Attribute::Dimmer);
        }
        parts
    }

    /// Turns what the light and every zone should show into what their channels need. The light can
    /// have one dimmer in front of all zones, which then gives as much light as the brightest zone
    /// needs. `master` and `masters` scale the whole light and each zone.
    pub fn settle(&self, light: &mut Values, zones: &mut [Values], master: f32, masters: &[f32]) {
        let shared = self.shares_a_dimmer();
        let mut own_dimmer = vec![false; zones.len()];
        for channel in self.channels.iter().filter(|c| is_dimmer(c)) {
            let zone = channel
                .pixel
                .and_then(|pixel| own_dimmer.get_mut(usize::from(pixel)));
            if let Some(own) = zone {
                *own = true;
            }
        }
        let level = |values: &Values, master: f32| {
            let dimmer = values.get(&Attribute::Dimmer);
            dimmer.map_or(0.0, |dimmer| dimmer * master)
        };
        let behind = |zone: usize| shared && !self.pixels[zone].apart;

        let own = level(light, master);
        let wanted = zones.iter().zip(masters);
        let wanted: Vec<_> = wanted
            .map(|(values, own)| level(values, master * own))
            .collect();
        let covered = wanted.iter().enumerate().filter(|(zone, _)| behind(*zone));
        let most = covered.map(|(_, level)| *level).fold(own, f32::max);
        let part = |level: f32| if most > 0.0 { level / most } else { 0.0 };

        if shared || light.contains_key(&Attribute::Dimmer) {
            light.insert(Attribute::Dimmer, most);
        }
        dim_colours(light, if shared { part(own) } else { own });
        for (zone, values) in zones.iter_mut().enumerate() {
            let level = if behind(zone) {
                part(wanted[zone])
            } else {
                wanted[zone]
            };
            values.insert(Attribute::Dimmer, level);
            if !own_dimmer[zone] {
                dim_colours(values, level);
            }
            if master * masters[zone] <= 0.0 {
                self.go_dark(values);
            }
        }
        // Without any dimmer, a built-in program has to stop with the colours.
        let no_dimmer = !shared && own_dimmer.iter().all(|own| !own);
        let is_dark = own <= 0.0 && wanted.iter().all(|level| *level <= 0.0);
        if master <= 0.0 || (no_dimmer && is_dark) {
            self.go_dark(light);
        }
    }
}

fn is_dimmer(channel: &Channel) -> bool {
    channel.attributes().any(|a| a == Attribute::Dimmer)
}

fn has_colour(values: &Values) -> bool {
    values.keys().any(|a| a.is_colour() || a.is_filter())
}

pub(crate) fn mixes(values: &Values) -> bool {
    values.contains_key(&Attribute::Red) || values.contains_key(&Attribute::Cyan)
}

fn dim_colours(values: &mut Values, level: f32) {
    for (attribute, value) in values {
        if attribute.is_colour() {
            *value *= level;
        } else if attribute.is_filter() {
            *value = 1.0 - (1.0 - *value) * level;
        }
    }
}

/// The lights and zones that an effect moves.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Cast {
    /// Each with its place in `units`.
    pub members: Vec<(FixtureId, usize)>,
    /// What takes a step of its own, with its place on the stage. This is a whole light, or every
    /// zone in an effect with `zones`.
    pub units: Vec<(FixtureId, [f32; 2])>,
    /// How far apart the units are, for `Pattern::steps`. Lights side by side are 1.0 apart.
    pub closeness: f32,
}

impl Project {
    /// The light with this ID, or the light that this zone is part of.
    pub fn light_of(&self, id: FixtureId) -> Option<&Fixture> {
        let fixture = self.fixture(fixture_of(id))?;
        match zone_of(id) {
            Some(zone) if zone != REST && zone > self.zone_count(fixture) => None,
            _ => Some(fixture),
        }
    }

    /// How many zones a light has. A laser is always one light, because its limits are for all of it.
    pub fn zone_count(&self, fixture: &Fixture) -> u16 {
        if fixture.limits.is_some() {
            return 0;
        }
        self.mode_of(fixture).map_or(0, Mode::zone_count)
    }

    /// Everything that can be set on each part of a light. A laser has no zones here either.
    pub fn parts_of(&self, fixture: &Fixture) -> Option<Parts> {
        let mode = self.mode_of(fixture)?;
        if fixture.limits.is_none() {
            return Some(mode.resting_parts());
        }
        let mut rest = mode.defaults();
        if has_colour(&rest) {
            rest.entry(Attribute::Dimmer).or_insert(1.0);
        }
        Some(Parts {
            rest,
            zones: Vec::new(),
        })
    }

    /// Everything that can be set on a light or a zone, at its resting value. A whole light has what
    /// any of its parts has.
    pub fn resting(&self, id: FixtureId) -> Option<Values> {
        let mut parts = self.parts_of(self.light_of(id)?)?;
        match zone_of(id) {
            None => {
                let mut all = parts.rest;
                for (attribute, value) in parts.zones.into_iter().flatten() {
                    let known = all.entry(attribute).or_insert(value);
                    *known = known.max(value);
                }
                Some(all)
            }
            Some(REST) => Some(parts.rest),
            Some(zone) => Some(parts.zones.swap_remove(usize::from(zone) - 1)),
        }
    }

    /// The parts that a light or zone stands for, with everything that can be set on each. What is in
    /// no zone comes under the number of the light. A light without zones is one part.
    pub fn parts_at(&self, id: FixtureId) -> BTreeMap<FixtureId, Values> {
        let light = fixture_of(id);
        let parts = self.light_of(id).and_then(|fixture| self.parts_of(fixture));
        let Some(Parts { rest, zones }) = parts else {
            return BTreeMap::new();
        };
        let zones = zones.into_iter().zip(1..);
        let zones = zones.map(|(values, zone)| (zone_id(light, zone), values));
        let mut all: BTreeMap<_, _> = zones.chain([(light, rest)]).collect();
        match zone_of(id) {
            None => {}
            Some(REST) => all.retain(|part, _| *part == light),
            Some(_) => all.retain(|part, _| *part == id),
        }
        all
    }

    /// Splits values up over those parts, each with only what it can do. Values for a light without
    /// zones, or for one that is not there, stay together.
    pub fn spread(&self, id: FixtureId, values: &Values) -> BTreeMap<FixtureId, Values> {
        let zoned = self.light_of(id).is_some_and(|f| self.zone_count(f) > 0);
        if !zoned {
            return [(id, values.clone())].into();
        }
        let mut parts = self.parts_at(id);
        parts.retain(|_, part| {
            part.retain(|attribute, _| values.contains_key(attribute));
            for (attribute, value) in part.iter_mut() {
                *value = values[attribute];
            }
            !part.is_empty()
        });
        parts
    }

    /// Everything that an effect moves, in its order.
    pub fn cast(&self, effect: &Effect) -> Cast {
        let mut cast = Cast {
            closeness: 1.0,
            ..Cast::default()
        };
        let mut known: BTreeMap<FixtureId, usize> = BTreeMap::new();
        let mut join = |cast: &mut Cast, id, unit: FixtureId, place: [f32; 2]| {
            let index = *known.entry(unit).or_insert(cast.units.len());
            if index == cast.units.len() {
                cast.units.push((unit, place));
            }
            cast.members.push((id, index));
        };
        for id in self.members(&effect.fixtures, &effect.groups) {
            let fixture = self.light_of(id);
            let place = fixture.map_or([0.0; 2], |f| [f.x, f.y]);
            let light = fixture_of(id);
            let zoned = fixture.filter(|f| effect.zones && self.zone_count(f) > 0);
            let Some((fixture, mode)) = zoned.and_then(|f| Some((f, self.mode_of(f)?))) else {
                join(&mut cast, id, light, place);
                continue;
            };
            let places = mode.zone_places();
            let sides = places.iter().flat_map(|(_, half)| half);
            let least = sides.fold(f32::MAX, |least, half| least.min(*half));
            cast.closeness = cast.closeness.min(least * 2.0 * fixture.size);
            let mut add = |cast: &mut Cast, zone: u16| {
                let [x, y] = places[usize::from(zone) - 1].0;
                let place = [place[0] + x * fixture.size, place[1] + y * fixture.size];
                join(cast, zone_id(light, zone), zone_id(light, zone), place);
            };
            match zone_of(id) {
                Some(zone) if zone != REST => add(&mut cast, zone),
                _ => {
                    let first = cast
                        .units
                        .iter()
                        .find(|(unit, _)| fixture_of(*unit) == light);
                    let mut first = first.map(|(unit, _)| *unit);
                    if zone_of(id).is_none() {
                        let zones = mode.resting_parts().zones;
                        for (values, zone) in zones.iter().zip(1..) {
                            if !effect.kind.moves(values).is_empty() {
                                add(&mut cast, zone);
                                first.get_or_insert(zone_id(light, zone));
                            }
                        }
                    }
                    // What the zones share goes along with the first one. Without any zone that the
                    // effect can move, the light takes one step as a whole.
                    let own = if first.is_some() { rest_id(light) } else { id };
                    join(&mut cast, own, first.unwrap_or(light), place);
                }
            }
        }
        cast
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Attribute::*, Channel, Pixel};
    use serde::Deserialize;
    use serde_json::json;

    fn channel(attribute: Attribute, pixel: Option<u16>, default: f32) -> Channel {
        Channel {
            pixel,
            default,
            ..Channel::new(attribute)
        }
    }

    fn pixel(x: f32, y: f32) -> Pixel {
        Pixel {
            label: format!("{x} {y}"),
            x,
            y,
            ..Pixel::default()
        }
    }

    /// A white tube by itself above two colour zones that share a dimmer.
    fn strobe() -> Mode {
        let mut channels = vec![channel(White, Some(0), 1.0), channel(Dimmer, None, 0.0)];
        for zone in [1, 2] {
            channels.extend([Red, Green, Blue].map(|a| channel(a, Some(zone), 1.0)));
        }
        let tube = Pixel {
            width: 2.0,
            apart: true,
            ..pixel(0.5, 0.0)
        };
        Mode {
            name: "Test".into(),
            channels,
            pixels: vec![tube, pixel(0.0, 1.0), pixel(1.0, 1.0)],
        }
    }

    fn sent(mode: &Mode, levels: [f32; 3], master: f32) -> Vec<u8> {
        let Parts {
            rest: mut light,
            mut zones,
        } = mode.resting_parts();
        for (zone, level) in zones.iter_mut().zip(levels) {
            zone.insert(Dimmer, level);
        }
        mode.settle(&mut light, &mut zones, master, &[1.0; 3]);
        mode.encode_zones(&light, &zones)
    }

    #[test]
    fn numbers_come_apart_again() {
        let id = zone_id(7, 40_000);
        assert_eq!((fixture_of(id), zone_of(id)), (7, Some(40_000)));
        assert_eq!((fixture_of(7), zone_of(7)), (7, None));
    }

    #[test]
    fn each_zone_has_a_level_of_its_own() {
        let mode = strobe();
        assert_eq!(sent(&mode, [0.0; 3], 1.0), [0; 8]);
        // Only the tube, without the dimmer of the others.
        assert_eq!(sent(&mode, [1.0, 0.0, 0.0], 1.0)[..2], [255, 0]);
        // The shared dimmer follows the brightest zone, and the colours do the rest.
        let half = sent(&mode, [0.0, 0.6, 0.3], 1.0);
        assert_eq!(half, [0, 153, 255, 255, 255, 128, 128, 128]);
        assert_eq!(sent(&mode, [1.0; 3], 0.0)[..2], [0, 0]);
        assert_eq!(
            sent(&mode, [1.0; 3], 0.6),
            [153, 153, 255, 255, 255, 255, 255, 255]
        );
    }

    #[test]
    fn zones_say_where_they_are_and_what_they_can_do() {
        let mode = strobe();
        let zones = mode.zones();
        let [tube, left, right] = &zones[..] else {
            panic!("three zones");
        };
        assert!(tube.only_white && !tube.mixes && !tube.dimmer);
        assert!(left.mixes && !left.only_white);
        assert_eq!(tube.place[0], 0.0);
        assert_eq!(left.place[0], -right.place[0]);
        assert!(tube.place[1] < left.place[1] && left.place[1] == right.place[1]);
        let body = mode.body();
        assert_eq!(tube.half[0], body[0]);
        assert!((left.half[0] - body[0] / 2.0).abs() < 1e-6);
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Shared {
        mode: Mode,
        body: [f32; 2],
        zones: Vec<SharedZone>,
        lights: Vec<(FixtureId, [f32; 2], f32)>,
        casts: Vec<SharedCast>,
    }

    #[derive(Deserialize)]
    struct SharedZone {
        place: [f32; 2],
        half: [f32; 2],
        resting: Values,
    }

    #[derive(Deserialize)]
    struct SharedCast {
        name: String,
        fixtures: Vec<FixtureId>,
        zones: bool,
        moves: Attribute,
        closeness: f32,
        units: Vec<(FixtureId, [f32; 2])>,
    }

    fn near(a: impl IntoIterator<Item = f32>, b: impl IntoIterator<Item = f32>) -> bool {
        a.into_iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5)
    }

    #[test]
    fn zones_are_where_the_screen_draws_them() {
        let shared: Shared = serde_json::from_str(include_str!("../tests/zones.json")).unwrap();
        assert!(near(shared.mode.body(), shared.body));
        let zones = shared.mode.zones();
        assert_eq!(zones.len(), shared.zones.len());
        for (zone, expected) in zones.iter().zip(&shared.zones) {
            assert!(near(zone.place, expected.place) && near(zone.half, expected.half));
            assert_eq!(zone.resting, expected.resting);
        }

        let mut project = Project::default();
        let lights = shared.lights.iter().map(|(id, [x, y], size)| {
            let light = json!({
                "id": id, "name": "", "profileId": "a/b", "mode": 0, "universe": 1, "address": 1,
                "x": x, "y": y, "size": size,
            });
            serde_json::from_value(light).unwrap()
        });
        project.fixtures = lights.collect();
        let profile =
            json!({"id": "a/b", "manufacturer": "A", "name": "B", "modes": [shared.mode]});
        project.profiles = vec![serde_json::from_value(profile).unwrap()];
        for case in shared.casts {
            let effect = json!({
                "fixtures": case.fixtures, "zones": case.zones,
                "kind": {"type": "curve", "curves": [{"attribute": case.moves, "points": []}],
                    "duration": {"unit": "beats", "value": 1.0}, "loop": true, "blend": "replace"},
            });
            let cast = project.cast(&serde_json::from_value(effect).unwrap());
            let ids = |units: &[(FixtureId, [f32; 2])]| -> Vec<_> {
                units.iter().map(|(id, _)| *id).collect()
            };
            let places = |units: &[(FixtureId, [f32; 2])]| -> Vec<_> {
                units.iter().flat_map(|(_, place)| *place).collect()
            };
            assert_eq!(ids(&cast.units), ids(&case.units), "{}", case.name);
            assert!(
                near(places(&cast.units), places(&case.units)),
                "{}",
                case.name
            );
            assert!(near([cast.closeness], [case.closeness]), "{}", case.name);
        }
    }
}
