//! Scenes that do one thing for some lights: move them, dim them, let them flash or colour them.
//! They are made to be combined, so all scenes of one function set the same attributes. The next one
//! then replaces the one before, and the other functions go on.

use crate::colours::Rgb;
use crate::drops::turn_white;
use crate::random::Random;
use crate::rig::{alternate, ids, units, Colour, Head, Kind, Light};
use crate::script::{
    by_model, Function, Maker, Parts, Positions, ANYWHERE, AROUND, DOWN, OUT, RIGHT, THEATER,
};
use crate::travel::{
    blink, colours as colour_effect, flash, hit, hits, random_flash, random_spark, rise, swell,
    travel, Motion, Travel,
};
use hertz_model::{
    Attribute, Blend, Curve, CurvePoint, EffectKind, FixtureId, Line, Look, PresetId, PresetUse,
    StepTiming, Time, Values, Wait,
};
use std::collections::BTreeSet;

pub struct Part {
    pub function: Function,
    pub name: String,
    pub shots: Shots,
}

type Shots = Vec<(StepTiming, Look)>;

/// More steps than this for one movement would be hard to edit.
const MOST_TURNS: usize = 4;

/// Hardly any music has more beats in a second than this.
const FASTEST_BEAT: f32 = 3.0;

fn shot(fade: f32, wait: f32, look: Look) -> (StepTiming, Look) {
    let timing = StepTiming {
        name: String::new(),
        fade: Time::Beats(fade),
        wait: Wait::Beats(wait),
    };
    (timing, look)
}

/// The only step stays on, and its effects run through it.
fn steady(look: Look) -> Shots {
    vec![shot(0.0, 8.0, look)]
}

/// Which lights go first, from the middle to the sides.
fn turns(movers: &[&Light], most: usize) -> Vec<Vec<FixtureId>> {
    let runs = travel(movers, Travel::CenterOut);
    let longest = runs.iter().map(|run| run.length).max().unwrap_or(1);
    let count = longest.min(most);
    let mut turns = vec![Vec::new(); count];
    for run in runs {
        for (i, id) in run.fixtures.iter().enumerate() {
            turns[(i + run.from) * count / run.length.max(1)].push(*id);
        }
    }
    turns.retain(|turn| !turn.is_empty());
    turns
}

struct Toolkit<'t, 'a> {
    maker: &'t mut Maker<'a>,
    /// Beats are divided by it.
    speed: f32,
    seed: u32,
    parts: Vec<Part>,
}

pub fn make(maker: &mut Maker, parts: &Parts, scheme: &[Rgb], seed: u32) -> Vec<Part> {
    let speed = parts.speed.clamp(0.25, 4.0);
    // The same picture, only faster or slower.
    maker.trail /= speed;
    let mut toolkit = Toolkit {
        maker,
        speed,
        seed,
        parts: Vec::new(),
    };
    for function in &parts.functions {
        match function {
            Function::Movement => toolkit.movement(),
            Function::Beam => toolkit.beam(),
            Function::Dimmer => toolkit.dimmer(),
            Function::Strobe => toolkit.strobe(),
            Function::Colour => toolkit.colour(scheme),
        }
    }
    toolkit.parts
}

impl<'a> Toolkit<'_, 'a> {
    fn add(&mut self, function: Function, name: impl Into<String>, mut shots: Shots) {
        let name = name.into();
        // Lamps without a colour to choose have no scene that turns them on otherwise.
        if matches!(function, Function::Dimmer | Function::Strobe) {
            for light in &self.maker.rig.lights {
                let lamps = light.lamps();
                for part in light.parts.iter().filter(|_| !lamps.is_empty()) {
                    for (_, look) in &mut shots {
                        look.values.entry(*part).or_default().extend(&lamps);
                    }
                }
            }
        }
        self.parts.push(Part {
            function,
            name,
            shots,
        });
    }

    fn random(&self, topic: &str) -> Random {
        Random::new(self.seed, topic)
    }

    // Movement.

    fn movement(&mut self) {
        let Some(positions) = self.maker.positions() else {
            return;
        };
        let movers = self.maker.rig.movers();
        let every: BTreeSet<FixtureId> = ids(&movers).into_iter().collect();
        let has = |head| movers.iter().any(|l| l.head == head);
        let aim = |preset| Look {
            presets: vec![PresetUse {
                preset,
                fixtures: every.clone(),
            }],
            ..Look::default()
        };
        let beats = |beats: f32| beats / self.speed;
        let mut made: Vec<(&str, Shots)> = Vec::new();
        let Positions {
            forward,
            fan,
            cross,
            up,
            crowd,
        } = positions;

        let trail = self.maker.trail;
        // From one position to the next. They link to the presets, so they fit any stage.
        let tour = |places: &[PresetId], fade: f32, wait: f32| -> Shots {
            let turns = turns(&movers, if trail > 0.0 { MOST_TURNS } else { 1 });
            let count = turns.len() as f32;
            let whole = beats(fade + wait);
            // Lights that jump leave as much time between them as the trail says, and the others
            // share the time of the fade.
            let (fade, each) = if fade > 0.0 {
                (beats(fade) / count, 0.0)
            } else {
                (0.0, trail.min(whole / count))
            };
            let mut shots = Shots::new();
            for (number, place) in places.iter().enumerate() {
                let before = places[(number + places.len() - 1) % places.len()];
                for turn in 0..turns.len() {
                    let mut look = Look::default();
                    let there = turns[..=turn].concat().into_iter().collect();
                    look.presets.push(PresetUse {
                        preset: *place,
                        fixtures: there,
                    });
                    let waiting: BTreeSet<_> = turns[turn + 1..].concat().into_iter().collect();
                    let last = waiting.is_empty();
                    if !last {
                        look.presets.push(PresetUse {
                            preset: before,
                            fixtures: waiting,
                        });
                    }
                    let rest = whole - (count - 1.0) * (fade + each) - fade;
                    shots.push(shot(fade, if last { rest } else { each }, look));
                }
            }
            shots
        };
        made.push(("Fan open and close", tour(&[fan, forward], 3.0, 1.0)));
        made.push(("Scissors", tour(&[fan, cross], 2.0, 0.0)));
        made.push(("Snap", {
            let mut places = [fan, up, cross, crowd, forward];
            self.random("snap").shuffle(&mut places);
            tour(&places, 0.0, 2.0)
        }));
        made.push(("Snap fan and cross", tour(&[fan, cross], 0.0, 1.0)));

        // Around one position.
        let maker = &*self.maker;
        let sway = |place, motion, degrees, length: f32| {
            let mut look = aim(place);
            maker.movement(&mut look, &movers, motion, degrees, beats(length));
            steady(look)
        };
        made.push(("Circles", sway(forward, Motion::Circle, [60.0, 40.0], 8.0)));
        made.push(("Eights", sway(forward, Motion::Eight, [80.0, 35.0], 8.0)));
        made.push(("Tilt wave", sway(forward, Motion::UpDown, [0.0, 60.0], 4.0)));
        made.push(("Slow drift", {
            sway(fan, Motion::Circle, [40.0, 25.0], 32.0)
        }));

        // All together, or every light for itself.
        let sweep = |trails: bool| {
            let mut look = aim(forward);
            for (size, lights) in by_model(&movers, [110.0, 0.0]) {
                let kind = Motion::Sides.kind(size, beats(8.0));
                if trails {
                    let runs = travel(&lights, Travel::Across);
                    maker.trail(&mut look, runs, &kind, beats(8.0));
                } else {
                    look.add_effect(maker.effect(ids(&lights), 0.0, 0.0, kind));
                }
            }
            steady(look)
        };
        if trail > 0.0 && movers.len() > 1 {
            made.push(("Sweep", sweep(true)));
        }
        made.push(("Sweep together", sweep(false)));
        if movers.len() > 2 {
            made.push(("Ballyhoo", {
                let mut look = aim(forward);
                let mut order = movers.clone();
                self.random("ballyhoo").shuffle(&mut order);
                for (size, lights) in by_model(&order, [140.0, 60.0]) {
                    let kind = Motion::Eight.kind(size, beats(6.0));
                    look.add_effect(maker.effect(ids(&lights), 0.0, 360.0, kind));
                }
                steady(look)
            }));
        }
        if movers.len() > 1 {
            made.push(("Can-can", {
                let mut look = aim(forward);
                can_can(maker, &mut look, &movers, beats(2.0));
                steady(look)
            }));
        }
        if has(Head::Beam) || has(Head::Spot) {
            made.push(("Fly out", {
                let mut look = aim(forward);
                fly_out(maker, &mut look, &movers, beats(4.0), false);
                steady(look)
            }));
        }
        let rolling: Vec<&Light> = {
            let all = self.maker.rig.lights.iter().filter(|l| !l.is_partial());
            all.filter(|l| !l.roll(true).is_empty()).collect()
        };
        if !rolling.is_empty() {
            for (name, fast) in [("Roll", false), ("Roll fast", true)] {
                let mut look = aim(forward);
                for light in &rolling {
                    look.values.insert(light.id, light.roll(fast));
                }
                made.push((name, steady(look)));
            }
        }
        for (name, mut shots) in made {
            // The next movement ends a roll.
            for (_, look) in &mut shots {
                for light in &rolling {
                    let rest = light.mode.defaults();
                    let values = look.values.entry(light.id).or_default();
                    for attribute in light.roll(true).into_keys() {
                        values.entry(attribute).or_insert(rest[&attribute]);
                    }
                }
            }
            self.add(Function::Movement, name, shots);
        }
    }

    // Zoom, gobos and prisms.

    fn beam(&mut self) {
        const USED: [Attribute; 5] = [
            Attribute::Zoom,
            Attribute::Gobo,
            Attribute::GoboRotation,
            Attribute::Prism,
            Attribute::PrismRotation,
        ];
        // The zones of a light share all of this, so it is not for some of them alone.
        let lights = self.maker.rig.only(|l| !l.is_partial());
        let mut open = Look::default();
        for light in &lights {
            let mut values = light.mode.defaults();
            values.retain(|attribute, _| USED.contains(attribute));
            if !values.is_empty() {
                open.values.insert(light.id, values);
            }
        }
        let beats = |beats: f32| beats / self.speed;
        let mut made: Vec<(&str, Shots)> = Vec::new();
        let zooming: Vec<&Light> = {
            let zooming = lights.iter().filter(|l| l.zoom().is_some());
            zooming.copied().collect()
        };
        let maker = &*self.maker;
        if !zooming.is_empty() {
            let zoom = |points: &[(f32, f32, Line)], length: f32, spread: f32| {
                let mut look = open.clone();
                zoom_curve(
                    maker,
                    &mut look,
                    zooming.clone(),
                    points,
                    spread,
                    beats(length),
                );
                steady(look)
            };
            let swell = [
                (0.0, 0.0, Line::Smooth),
                (0.5, 1.0, Line::Smooth),
                (1.0, 0.0, Line::Linear),
            ];
            let punch = [(0.0, 1.0, Line::Hold), (0.5, 0.0, Line::Hold)];
            made.push(("Zoom in and out", zoom(&swell, 8.0, 0.0)));
            if zooming.len() > 2 {
                made.push(("Zoom wave", zoom(&swell, 4.0, 270.0)));
            }
            // Slower than the other hits, because the lenses have to travel.
            made.push(("Zoom punch", zoom(&punch, 4.0, 0.0)));
        }
        let with_gobos: Vec<_> = lights
            .iter()
            .map(|l| (*l, l.gobos()))
            .filter(|(_, gobos)| !gobos.is_empty())
            .collect();
        let gobo = |number: usize, fast: bool| {
            let mut look = open.clone();
            for (light, gobos) in &with_gobos {
                let values = look.values.entry(light.id).or_default();
                values.insert(Attribute::Gobo, gobos[number % gobos.len()]);
                if let Some(spin) = light.spin(Attribute::GoboRotation, fast) {
                    values.insert(Attribute::GoboRotation, spin);
                }
            }
            look
        };
        if !with_gobos.is_empty() {
            let mut order = [0, 1, 2, 3];
            self.random("gobo").shuffle(&mut order);
            made.push(("Gobo", steady(gobo(order[0], false))));
            let turns = order.map(|number| shot(0.0, beats(4.0), gobo(number, true)));
            made.push(("Gobo change", turns.into()));
        }
        let mut prism = open.clone();
        let mut found = false;
        for light in &lights {
            found |= add_prism(prism.values.entry(light.id).or_default(), light);
        }
        if found {
            made.push(("Prism", steady(prism.clone())));
            made.push((
                "Prism on and off",
                [prism, open.clone()]
                    .map(|look| shot(0.0, beats(4.0), look))
                    .into(),
            ));
        }
        if !made.is_empty() {
            made.insert(0, ("Open beam", steady(open)));
        }
        for (name, shots) in made {
            self.add(Function::Beam, name, shots);
        }
    }

    // Dimmers.

    /// Slows down by half as often as needed, so that this many hits a beat stay below the limit.
    fn hits_at(&self, per_beat: f32) -> f32 {
        let mut speed = self.speed;
        while per_beat * speed * FASTEST_BEAT > self.maker.strobe_limit && speed > 0.25 {
            speed /= 2.0;
        }
        speed
    }

    fn dimmer(&mut self) {
        let lights: Vec<&Light> = self.maker.rig.lights.iter().collect();
        let maker = &*self.maker;
        let places = maker.places(&lights, true);
        // Whole lights take turns when there are enough of them.
        let [first, second] = if lights.len() > 1 {
            alternate(&lights).map(|half| ids(&half))
        } else {
            maker.halves(&lights, true)
        };
        let all = |kind: EffectKind| {
            let mut look = Look::default();
            look.add_effect(maker.effect(ids(&lights), 0.0, 0.0, kind));
            steady(look)
        };
        let run = |how, spread: f32, kind: EffectKind| {
            let mut look = Look::default();
            maker.over(&mut look, &lights, true, how, spread, &kind);
            steady(look)
        };
        let still = |level: f32| {
            let mut look = Look::default();
            crate::drops::light_up(&mut look, &lights, level);
            steady(look)
        };
        let speed = self.speed;
        let pulse = 1.0 / self.hits_at(1.0);
        // Two hits half a beat apart are as fast as two in every beat.
        let step = 1.0 / self.hits_at(2.0);
        let mut made: Vec<(&str, Shots)> = vec![
            ("Full", still(1.0)),
            ("Pulse", all(hit(0.0, pulse))),
            ("Breathe", all(swell(0.1, 8.0 / speed))),
            (
                "Snare",
                all(hits(
                    &[(pulse, 1.0), (3.0 * pulse, 1.0)],
                    pulse,
                    4.0 * pulse,
                )),
            ),
            (
                "Half-time",
                all(hits(
                    &[(0.0, 0.5), (2.0 * pulse, 1.0)],
                    1.5 * pulse,
                    4.0 * pulse,
                )),
            ),
            ("Rise", all(rise(16.0 / speed))),
        ];
        if !second.is_empty() {
            made.push(("Kick and snare", {
                let mut look = Look::default();
                let [kick, snare] = two_step(step);
                look.add_effect(maker.effect(first.clone(), 0.0, 0.0, kick));
                look.add_effect(maker.effect(second.clone(), 0.0, 0.0, snare));
                steady(look)
            }));
            made.push(("Left and right", {
                let mut look = Look::default();
                for (half, start) in [&first, &second].into_iter().zip([0.0, 180.0]) {
                    look.add_effect(maker.effect(
                        half.clone(),
                        start,
                        0.0,
                        blink(0.5, 2.0 * pulse),
                    ));
                }
                steady(look)
            }));
        }
        if places > 2 {
            made.push(("Wave", {
                run(Travel::Across, 360.0, swell(0.0, 4.0 / speed))
            }));
            made.push(("Center out", {
                run(Travel::CenterOut, 270.0, hit(0.0, 2.0 / speed))
            }));
            made.push(("Chase", {
                let mut look = Look::default();
                maker.chase(&mut look, &lights, true, Travel::Across, 2.0 / speed);
                steady(look)
            }));
            let units = units(&lights, true).unwrap_or_else(|| ids(&lights));
            let few = (units.len() as u32).div_ceil(4);
            made.push(("Random", {
                let mut look = Look::default();
                let kind = random_spark(pulse / 2.0, pulse, few);
                look.add_effect(maker.effect(units, 0.0, 0.0, kind));
                steady(look)
            }));
        }
        if let Some(units) = units(&lights, true).filter(|_| places > 2) {
            made.push(("Zone chase from the center", {
                let mut look = Look::default();
                maker.chase_zones(&mut look, &units, Travel::CenterOut, 2.0 / speed);
                steady(look)
            }));
            made.extend(self.zone_dimmers(pulse, step));
            // One light alone does this in "Left and right".
            if lights.len() > 1 {
                made.push(("Every other zone", {
                    let mut look = Look::default();
                    let halves = maker.halves(&lights, true).into_iter();
                    for (half, start) in halves.zip([0.0, 180.0]) {
                        let kind = blink(0.5, 2.0 * pulse);
                        look.add_effect(maker.effect(half, start, 0.0, kind));
                    }
                    steady(look)
                }));
            }
        }
        for (name, shots) in made {
            self.add(Function::Dimmer, name, shots);
        }
    }

    /// Patterns that every light with zones runs by itself.
    fn zone_dimmers(&self, pulse: f32, step: f32) -> Vec<(&'static str, Shots)> {
        let maker = &*self.maker;
        let lights = maker.rig.patterned();
        if lights.is_empty() {
            return Vec::new();
        }
        let speed = self.speed;
        let inside = |pattern, kind: EffectKind, offset, alternate| {
            let mut look = Look::default();
            maker.inside(&mut look, &lights, pattern, &kind, offset, alternate);
            steady(look)
        };
        let grids = lights.iter().all(|l| l.grid);
        let falls = lights.iter().all(|l| l.grid || l.upright);
        let round = if grids {
            AROUND
        } else if falls {
            DOWN
        } else {
            RIGHT
        };
        let rain = if falls { DOWN } else { ANYWHERE };
        let mut made = vec![
            (
                "Zone ripple",
                inside(OUT, hit(0.0, 2.0 / speed), 0.0, false),
            ),
            ("Zone spin", inside(round, hit(0.0, 2.0 / speed), 0.0, true)),
            (
                "Zone rain",
                inside(rain, hit(0.0, 2.0 / speed), 0.382, false),
            ),
            ("Zone drums", {
                let mut look = Look::default();
                for (zones, kind) in maker.rings(&lights).into_iter().zip(two_step(step)) {
                    look.add_effect(maker.effect(zones, 0.0, 0.0, kind));
                }
                steady(look)
            }),
        ];
        if maker.places(&lights, false) >= 2 * THEATER as usize {
            made.push(("Zone theater", {
                let mut look = Look::default();
                look.add_effect(maker.theater(&lights, Travel::Across, 2.0 * pulse));
                steady(look)
            }));
        }
        made
    }

    // Strobes. They are timed with the dimmers, because every model has other speeds on its strobe
    // channel. The speed of the beats makes no difference to how fast they flash.

    fn strobe(&mut self) {
        /// Lamps need a moment to go dark.
        const LAMPS: f32 = 4.0;
        let rig = self.maker.rig;
        let quick = rig.only(|l| l.kind != Kind::Blinder);
        let (lights, limit) = if quick.is_empty() {
            let limit = self.maker.strobe_limit.min(LAMPS);
            (rig.lights.iter().collect(), limit)
        } else {
            (quick, self.maker.strobe_limit)
        };
        let maker = &*self.maker;
        let dark = {
            let mut look = Look::default();
            crate::drops::light_up(&mut look, &lights, 0.0);
            turn_white(&mut look, &lights);
            look
        };
        let with = |kind: EffectKind, fixtures: Vec<FixtureId>, start: f32, spread: f32| {
            let mut look = dark.clone();
            look.add_effect(maker.effect(fixtures, start, spread, kind));
            look
        };
        let all = |per_second: f32| with(flash(per_second), ids(&lights), 0.0, 0.0);
        let beats = |beats: f32| beats / self.speed;
        let mut made: Vec<(&str, Shots)> = vec![
            ("Strobe", steady(all(limit))),
            (
                "Strobe bursts",
                vec![
                    shot(0.0, beats(2.0), all(limit)),
                    shot(0.0, beats(2.0), dark.clone()),
                ],
            ),
            (
                "Strobe on the snare",
                vec![
                    shot(0.0, beats(1.0), dark.clone()),
                    shot(0.0, beats(0.5), all(limit)),
                    shot(0.0, beats(1.5), dark.clone()),
                    shot(0.0, beats(0.5), all(limit)),
                    shot(0.0, beats(0.5), dark.clone()),
                ],
            ),
            (
                "Strobe speeding up",
                [0.3, 0.5, 0.75, 1.0]
                    .map(|part| shot(0.0, beats(4.0), all((limit * part).max(1.0))))
                    .into(),
            ),
        ];
        let places = maker.places(&lights, true);
        if places > 1 {
            made.push(("Strobe in turns", {
                let mut look = dark.clone();
                let halves = maker.halves(&lights, true).into_iter();
                for (half, start) in halves.zip([0.0, 180.0]) {
                    look.add_effect(maker.effect(half, start, 0.0, flash(limit / 2.0)));
                }
                steady(look)
            }));
        }
        if places > 2 {
            let units = units(&lights, true).unwrap_or_else(|| ids(&lights));
            let few = (units.len() as u32).div_ceil(4);
            made.push(("Strobe at random", {
                steady(with(random_flash(limit, few), units, 0.0, 0.0))
            }));
            made.push(("Strobe chase", {
                let mut look = dark.clone();
                look.add_effect(maker.flash_along(&lights, Travel::Across, limit));
                steady(look)
            }));
        }
        for (name, shots) in made {
            self.add(Function::Strobe, name, shots);
        }
    }

    // Colours.

    fn colour(&mut self, scheme: &[Rgb]) {
        let coloured = self.maker.rig.coloured();
        if coloured.is_empty() || scheme.is_empty() {
            return;
        }
        let presets: Vec<PresetId> = scheme.iter().map(|c| self.maker.colour(*c)).collect();
        let paint = |look: &mut Look, preset: PresetId, lights: &[FixtureId]| {
            if !lights.is_empty() {
                let fixtures = lights.iter().copied().collect();
                look.presets.push(PresetUse { preset, fixtures });
            }
        };
        let solid = |number: usize| {
            let mut look = Look::default();
            paint(&mut look, presets[number % presets.len()], &ids(&coloured));
            look
        };
        let mut made: Vec<(String, Shots)> = Vec::new();
        for (number, colour) in scheme.iter().enumerate() {
            let name = crate::colours::name(*colour);
            let count = made.iter().filter(|(n, _)| n.starts_with(name)).count();
            let name = match count {
                0 => name.to_owned(),
                _ => format!("{name} {}", count + 1),
            };
            made.push((name, steady(solid(number))));
        }
        if scheme.len() > 1 {
            let beats = |beats: f32| beats / self.speed;
            // A few colours make the others wait less.
            let turns = |length: f32| -> Shots {
                let turns = 0..scheme.len();
                turns.map(|n| shot(0.0, beats(length), solid(n))).collect()
            };
            made.push(("Color change".into(), turns(4.0)));
            if units(&coloured, false).is_some() && self.maker.places(&coloured, false) > 1 {
                let split = self.maker.zone_colours(&coloured, scheme.len());
                let shots = (0..scheme.len()).map(|turn| {
                    let mut look = Look::default();
                    for (i, zones) in split.iter().enumerate() {
                        paint(&mut look, presets[(turn + i) % presets.len()], zones);
                    }
                    shot(0.0, beats(2.0), look)
                });
                let shots: Shots = shots.collect();
                made.push(("Zone colors".into(), steady(shots[0].1.clone())));
                made.push(("Zone color swap".into(), shots));
            }
            if coloured.len() > 1 {
                let halves = alternate(&coloured).map(|half| ids(&half));
                let swap = (0..scheme.len()).map(|turn| {
                    let mut look = Look::default();
                    for (side, half) in halves.iter().enumerate() {
                        paint(&mut look, presets[(turn + side) % presets.len()], half);
                    }
                    shot(0.0, beats(2.0), look)
                });
                made.push(("Color swap".into(), swap.collect()));
            }
            let mixing = coloured.iter().filter(|l| l.colour == Colour::Mixes);
            let mixing: Vec<&Light> = mixing.copied().collect();
            let maker = &*self.maker;
            let flow = |how, spread: f32, hold: f32, fade: f32| {
                let mut look = solid(0);
                let kind = colour_effect(scheme, beats(hold), beats(fade));
                maker.over(&mut look, &mixing, false, how, spread, &kind);
                steady(look)
            };
            if !mixing.is_empty() {
                let fade = flow(Travel::Across, 0.0, 0.0, 8.0);
                made.push(("Color fade".into(), fade));
            }
            let patterned = mixing.iter().filter(|l| l.zones.len() > 2);
            let patterned: Vec<&Light> = patterned.copied().collect();
            if !patterned.is_empty() {
                let mut look = solid(0);
                let kind = colour_effect(scheme, 0.0, beats(4.0 / scheme.len() as f32));
                maker.inside(&mut look, &patterned, OUT, &kind, 0.0, false);
                made.push(("Zone color ripple".into(), steady(look)));
            }
            if maker.places(&mixing, false) > 2 {
                let wave = flow(Travel::Across, 360.0, 0.0, 2.0);
                made.push(("Color wave".into(), wave));
                let chase = flow(Travel::CenterOut, 360.0, 1.0, 0.0);
                made.push(("Color chase".into(), chase));
            }
        }
        for (name, shots) in made {
            self.add(Function::Colour, name, shots);
        }
    }
}

// Shared with whole looks.

/// The pattern under most drum and bass: kicks on 1 and between 3 and 4, snares on 2 and 4.
pub fn two_step(beat: f32) -> [EffectKind; 2] {
    let bar = 4.0 * beat;
    [
        hits(&[(0.0, 0.8), (2.5 * beat, 0.8)], 0.5 * beat, bar),
        hits(&[(beat, 1.0), (3.0 * beat, 1.0)], beat, bar),
    ]
}

/// Neighbours kick up in turns.
pub fn can_can(maker: &Maker, look: &mut Look, movers: &[&Light], beats: f32) {
    let points = [
        (0.0, 0.0, Line::Smooth),
        (0.3, 1.0, Line::Hold),
        (0.5, 1.0, Line::Smooth),
        (0.8, 0.0, Line::Hold),
    ];
    for (half, start) in alternate(movers).iter().zip([0.0, 180.0]) {
        tilt(
            maker,
            look,
            half,
            Some(start),
            [30.0, -40.0],
            &points,
            beats,
        );
    }
}

/// From the audience up over it, and back at once. With `dark` the way back cannot be seen.
pub fn fly_out(maker: &Maker, look: &mut Look, movers: &[&Light], beats: f32, dark: bool) {
    let points = [
        (0.0, 0.0, Line::Smooth),
        (0.7, 1.0, Line::Smooth),
        (0.95, 0.0, Line::Hold),
    ];
    tilt(maker, look, movers, None, [35.0, -50.0], &points, beats);
    if dark {
        let points = [
            (0.0, 1.0, Line::Smooth),
            (0.65, 0.0, Line::Hold),
            (1.0, 0.0, Line::Hold),
        ];
        let kind = curve(Attribute::Dimmer, &points, beats, Blend::Replace);
        // Model by model like the movement, so that every light fades while it moves.
        for (_, lights) in by_model(movers, [0.0, 1.0]) {
            maker.trail(look, travel(&lights, Travel::CenterOut), &kind, beats);
        }
    }
}

/// Tilts between two angles away from where the lights are. Unlike a path, it can jump. The lights
/// trail each other when no start is given.
fn tilt(
    maker: &Maker,
    look: &mut Look,
    movers: &[&Light],
    start: Option<f32>,
    [low, high]: [f32; 2],
    points: &[(f32, f32, Line)],
    beats: f32,
) {
    for (size, lights) in by_model(movers, [0.0, 1.0]) {
        // 0.5 is where the light already points.
        let place = |y: f32| (0.5 + (low + (high - low) * y) * size[1]).clamp(0.0, 1.0);
        let points: Vec<_> = points.iter().map(|&(x, y, l)| (x, place(y), l)).collect();
        let kind = curve(Attribute::Tilt, &points, beats, Blend::Relative);
        if let Some(start) = start {
            look.add_effect(maker.effect(ids(&lights), start, 0.0, kind));
        } else {
            maker.trail(look, travel(&lights, Travel::CenterOut), &kind, beats);
        }
    }
}

/// Opens and closes the beams, from 0.0 for narrow to 1.0 for wide. Models that count the other way
/// around get a curve of their own.
pub fn zoom_curve(
    maker: &Maker,
    look: &mut Look,
    lights: Vec<&Light>,
    points: &[(f32, f32, Line)],
    spread: f32,
    beats: f32,
) {
    let mut models: Vec<([f32; 2], Vec<&Light>)> = Vec::new();
    for light in lights {
        let Some(ends) = light.zoom() else {
            continue;
        };
        match models.iter_mut().find(|(other, _)| *other == ends) {
            Some((_, same)) => same.push(light),
            None => models.push((ends, vec![light])),
        }
    }
    for ([narrow, wide], lights) in models {
        let place = |y: f32| narrow + (wide - narrow) * y;
        let points: Vec<_> = points.iter().map(|&(x, y, l)| (x, place(y), l)).collect();
        let kind = curve(Attribute::Zoom, &points, beats, Blend::Replace);
        maker.run(look, travel(&lights, Travel::CenterOut), spread, &kind);
    }
}

pub fn curve(
    attribute: Attribute,
    points: &[(f32, f32, Line)],
    beats: f32,
    blend: Blend,
) -> EffectKind {
    let points = points.iter().map(|&(x, y, line)| CurvePoint { x, y, line });
    EffectKind::Curve {
        curves: vec![Curve {
            attribute,
            points: points.collect(),
        }],
        duration: Time::Beats(beats),
        looped: true,
        blend,
        random: None,
    }
}

/// Puts the prism in and turns it. False when the light has none.
pub fn add_prism(values: &mut Values, light: &Light) -> bool {
    let Some(prism) = light.prism() else {
        return false;
    };
    values.insert(Attribute::Prism, prism);
    if let Some(spin) = light.spin(Attribute::PrismRotation, true) {
        values.insert(Attribute::PrismRotation, spin);
    }
    true
}
