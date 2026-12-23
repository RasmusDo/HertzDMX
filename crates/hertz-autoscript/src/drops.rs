//! Looks for the moments around a drop. They run through several steps, and every kind of light gets
//! a part that suits it: strobes flash, blinders hit and die away, moving heads jump to a new place
//! and washes keep the colour.
//!
//! A strobe with a white part and colours flashes only with the white part, and its colours go along
//! with the washes.
//!
//! While some lights flash at the limit, no others pulse. Together they would flash faster than it.

use crate::colours::Rgb;
use crate::random::Random;
use crate::rig::{alternate, ids, turn_on, units, Kind, Light};
use crate::script::{Maker, Positions};
use crate::toolkit::{can_can, fly_out, two_step};
use crate::travel::{fall, flash, hit, rise, roll, travel, Motion, Travel, HAS_MIDDLE};
use hertz_model::{
    Attribute, EffectKind, FixtureId, Look, PresetId, PresetUse, StepTiming, Time, Wait,
};
use std::collections::BTreeSet;

/// All of these looks are this long, so that they fit into the phrases of the music.
pub const BARS: usize = 4;

/// What the looks of one colour scheme share.
pub struct Bank<'b, 'a> {
    pub maker: &'b Maker<'a>,
    /// The lights for each colour, and the presets of the colours.
    pub split: Vec<Vec<FixtureId>>,
    pub colours: &'b [PresetId],
    pub scheme: &'b [Rgb],
    /// Empty when no light can change its colour.
    pub white: Option<PresetId>,
    pub positions: Option<&'b Positions>,
}

type Lights<'b, 'a> = Vec<&'b Light<'a>>;
type Aim = fn(&Positions) -> PresetId;
type Shots = Vec<(StepTiming, Look)>;

const FORWARD: Aim = |p| p.forward;
const FAN: Aim = |p| p.fan;
const CROSS: Aim = |p| p.cross;
const UP: Aim = |p| p.up;

fn shot(beats: f32, look: Look) -> (StepTiming, Look) {
    let timing = StepTiming {
        name: String::new(),
        fade: Time::Beats(0.0),
        wait: Wait::Beats(beats),
    };
    (timing, look)
}

impl<'b, 'a> Bank<'b, 'a> {
    pub fn shots(&self, name: &str, random: &mut Random) -> Option<Shots> {
        match name {
            "build" => Some(self.build()),
            "climb" => self.climb(random),
            "drop" => Some(self.drop(random)),
            "slam" => self.slam(random),
            "halftime" => Some(self.halftime(random)),
            "two-step" => self.two_step(random),
            "roller" => self.roller(random),
            "fly out" => self.fly_out(),
            "can-can" => self.can_can(),
            _ => self.strobe_chase(random),
        }
    }

    // Which lights do what.

    fn every(&self) -> Lights<'b, 'a> {
        self.maker.rig.lights.iter().collect()
    }

    /// Real strobes, or else the lights that come closest to them.
    fn flashing(&self) -> Lights<'b, 'a> {
        let kinds = [Kind::Strobe, Kind::Wash, Kind::Mover, Kind::Blinder];
        let mut lights = kinds.map(|kind| self.maker.rig.kind(kind)).into_iter();
        lights.find(|lights| !lights.is_empty()).unwrap_or_default()
    }

    /// The lights that carry the colour and the beat.
    fn main(&self) -> Lights<'b, 'a> {
        let rig = self.maker.rig;
        let main = rig.only(|l| {
            let colours = !l.zones.is_empty() && !l.white_zones.is_empty();
            matches!(l.kind, Kind::Wash | Kind::Mover) || colours
        });
        if main.is_empty() {
            self.every()
        } else {
            main
        }
    }

    // Parts of a look.

    /// Every light in its colour and dark, so that nothing from before is left. Another `turn` moves
    /// the colours on to the next lights.
    fn dark(&self, turn: usize, aim: Aim) -> Look {
        let mut look = Look::default();
        for light in &self.maker.rig.lights {
            turn_on(&mut look, light);
        }
        light_up(&mut look, &self.every(), 0.0);
        for (i, lights) in self.split.iter().enumerate() {
            if !lights.is_empty() {
                look.presets.push(PresetUse {
                    preset: self.colours[(i + turn) % self.colours.len()],
                    fixtures: lights.iter().copied().collect(),
                });
            }
        }
        let movers = self.maker.rig.movers();
        if let (Some(positions), false) = (self.positions, movers.is_empty()) {
            look.presets.push(PresetUse {
                preset: aim(positions),
                fixtures: ids(&movers).into_iter().collect(),
            });
        }
        look
    }

    fn whiten(&self, look: &mut Look, lights: &[&Light]) {
        let coloured = lights.iter().filter(|l| l.has_colour()).copied();
        let coloured: Vec<&Light> = coloured.collect();
        let mut fixtures: BTreeSet<_> = ids(&coloured).into_iter().collect();
        // Zones that got a colour of their own before have to lose it too.
        fixtures.extend(units(&coloured, false).into_iter().flatten());
        if let (Some(preset), false) = (self.white, fixtures.is_empty()) {
            look.presets.push(PresetUse { preset, fixtures });
        }
    }

    fn all(&self, look: &mut Look, lights: &[&Light], kind: EffectKind) {
        if !lights.is_empty() {
            look.add_effect(self.maker.effect(ids(lights), 0.0, 0.0, kind));
        }
    }

    /// White flashes out of steady colour, with one slow hit of the blinders.
    fn burst(&self, turn: usize, aim: Aim, beats: f32) -> (StepTiming, Look) {
        let mut look = self.dark(turn, aim);
        light_up(&mut look, &self.main(), 1.0);
        let flashing = self.flashing();
        self.all(&mut look, &self.blinders(), hit(0.0, beats));
        let (white, rest) = white_zones(&flashing);
        self.whiten(&mut look, &rest);
        for id in &white {
            look.values
                .entry(*id)
                .or_default()
                .insert(Attribute::Dimmer, 0.0);
        }
        turn_white(&mut look, &flashing);
        let flashing = [ids(&rest), white].concat();
        let kind = flash(self.maker.strobe_limit);
        look.add_effect(self.maker.effect(flashing, 0.0, 0.0, kind));
        shot(beats, look)
    }

    /// Blinders, unless they have to flash because there is nothing else.
    fn blinders(&self) -> Lights<'b, 'a> {
        let flashing = ids(&self.flashing());
        let mut blinders = self.maker.rig.kind(Kind::Blinder);
        blinders.retain(|l| !flashing.contains(&l.parts[0]));
        blinders
    }

    /// Colour on every beat, all together or in turns.
    fn beats(&self, turn: usize, aim: Aim, beats: f32, together: bool) -> (StepTiming, Look) {
        let mut look = self.dark(turn, aim);
        let main = self.main();
        if together || self.maker.places(&main, false) < 2 {
            self.all(&mut look, &main, hit(0.05, 1.0));
        } else {
            let halves = self.maker.halves(&main, false).into_iter();
            for (half, start) in halves.zip([0.0, 180.0]) {
                let effect = self.maker.effect(half, start, 0.0, hit(0.0, 2.0));
                look.add_effect(effect);
            }
        }
        self.move_heads(&mut look, Motion::UpDown, [0.0, 40.0], 4.0);
        shot(beats, look)
    }

    fn move_heads(&self, look: &mut Look, motion: Motion, degrees: [f32; 2], beats: f32) {
        let movers = self.maker.rig.movers();
        self.maker.movement(look, &movers, motion, degrees, beats);
    }

    /// The last bar before the drop: everything flashes in white while the blinders come up. Then it
    /// is dark for a beat, and the moving heads already turn to where the drop begins.
    fn lead_in(&self) -> [(StepTiming, Look); 2] {
        const ROLL: f32 = 3.0;
        let mut look = self.dark(0, UP);
        let blinders = self.blinders();
        let every = self.every();
        let blinding = ids(&blinders);
        let mut others = every.clone();
        others.retain(|l| !blinding.contains(&l.parts[0]));
        self.whiten(&mut look, &every);
        turn_white(&mut look, &every);
        self.all(&mut look, &blinders, rise(ROLL));
        self.all(&mut look, &others, flash(self.maker.strobe_limit));
        [shot(ROLL, look), shot(1.0, self.dark(0, UP))]
    }

    // Whole looks.

    /// Pulses that come faster and get brighter.
    fn build(&self) -> Shots {
        let main = self.main();
        let limit = self.maker.strobe_limit;
        let steps = [
            (0.5, 0.35, FORWARD, 8.0),
            (1.0, 0.55, FAN, 4.0),
            (2.0, 0.8, CROSS, 2.0),
        ];
        let mut shots = Vec::new();
        for (turn, (per_beat, level, aim, moves)) in steps.into_iter().enumerate() {
            let mut look = self.dark(turn, aim);
            self.all(&mut look, &main, roll([level, 0.0], per_beat, limit));
            self.move_heads(&mut look, Motion::Circle, [30.0, 20.0], moves);
            shots.push(shot(4.0, look));
        }
        shots.extend(self.lead_in());
        shots
    }

    /// More and more lights come on, until the whole stage is lit.
    fn climb(&self, random: &mut Random) -> Option<Shots> {
        const STEPS: usize = 3;
        /// How bright the lights stay that came on before.
        const REST: f32 = 0.6;
        let main = self.main();
        if self.maker.places(&main, false) < HAS_MIDDLE {
            return None;
        }
        let how = random.pick(&[Travel::CenterOut, Travel::OutsideIn, Travel::Across]);
        let along = self.maker.along(&main, how);
        let mut shots = Vec::new();
        for (step, moves) in [8.0, 4.0, 2.0].into_iter().enumerate() {
            let mut look = self.dark(step, [FORWARD, FAN, CROSS][step]);
            let on = |step: usize, length: usize| (length * step).div_ceil(STEPS);
            let mut new = Vec::new();
            for (id, place, length) in &along {
                let lit = *place < on(step + 1, *length);
                let level = if lit { REST } else { 0.0 };
                let values = look.values.entry(*id).or_default();
                values.insert(Attribute::Dimmer, level);
                if lit && *place >= on(step, *length) {
                    new.push(*id);
                }
            }
            // The new ones hit on every beat, so that the eye follows them.
            if !new.is_empty() {
                let kind = fall([1.0, REST], 1.0);
                look.add_effect(self.maker.effect(new, 0.0, 0.0, kind));
            }
            self.move_heads(&mut look, Motion::Circle, [40.0, 25.0], moves);
            shots.push(shot(4.0, look));
        }
        shots.extend(self.lead_in());
        Some(shots)
    }

    /// Bursts of the strobes between beats of colour.
    fn drop(&self, random: &mut Random) -> Shots {
        let [first, second] = if random.flip() {
            [FAN, CROSS]
        } else {
            [CROSS, FAN]
        };
        let together = random.flip();
        vec![
            self.burst(0, UP, 2.0),
            self.beats(0, first, 6.0, together),
            self.burst(1, FORWARD, 2.0),
            self.beats(1, second, 4.0, !together),
            self.burst(2, UP, 2.0),
        ]
    }

    /// One heavy hit every second beat. The moving heads jump to a new place each time and the other
    /// lights take turns.
    fn slam(&self, random: &mut Random) -> Option<Shots> {
        const HITS: usize = 8;
        let main = self.main();
        if self.maker.places(&main, false) < 2 {
            return None;
        }
        let mut places = [FAN, CROSS, UP, FORWARD];
        random.shuffle(&mut places);
        let still: Vec<&Light> = main.iter().filter(|l| l.reach.is_none()).copied().collect();
        let movers = self.maker.rig.movers();
        // Whole lights take turns when there are enough of them, because a hit should be heavy.
        let halves = if still.len() > 1 {
            alternate(&still).map(|half| ids(&half))
        } else {
            self.maker.halves(&still, false)
        };
        let in_turns = halves.iter().all(|half| !half.is_empty());
        let in_turns = in_turns && (!movers.is_empty() || still.len() == 1);
        let shots = (0..HITS).map(|i| {
            if i % 4 == 3 {
                return self.burst(i, places[i % places.len()], 2.0);
            }
            let mut look = self.dark(i, places[i % places.len()]);
            light_up(&mut look, &still, 0.15);
            if in_turns {
                let half = halves[i % 2].clone();
                look.add_effect(self.maker.effect(half, 0.0, 0.0, hit(0.15, 2.0)));
            } else {
                self.all(&mut look, &still, hit(0.15, 2.0));
            }
            self.all(&mut look, &movers, hit(0.1, 2.0));
            if i % 4 == 0 {
                self.all(&mut look, &self.blinders(), hit(0.0, 2.0));
            }
            shot(2.0, look)
        });
        Some(shots.collect())
    }

    // Drum and bass. The kick is on 1, the snare on 2 and 4, or only on 3 at half the speed.

    fn places(random: &mut Random) -> [Aim; 4] {
        let mut places = [FAN, CROSS, UP, FORWARD];
        random.shuffle(&mut places);
        places
    }

    /// The strobes hit once on every snare, and the rest of the time they are dark.
    fn snares(&self, look: &mut Look) {
        let rig = self.maker.rig;
        let strobes = rig.kind(Kind::Strobe);
        if strobes.is_empty() {
            return;
        }
        let (white, rest) = white_zones(&strobes);
        self.whiten(look, &rest);
        turn_white(look, &strobes);
        for id in &white {
            let values = look.values.entry(*id).or_default();
            values.insert(Attribute::Dimmer, 0.0);
        }
        let [_, snare] = two_step(1.0);
        let lights = [ids(&rest), white].concat();
        look.add_effect(self.maker.effect(lights, 0.0, 0.0, snare));
    }

    /// Heavy and slow: a hit of colour on 1 and a burst of strobes on 3, in every bar.
    fn halftime(&self, random: &mut Random) -> Shots {
        let places = Self::places(random);
        let main = self.main();
        let mut shots = Vec::new();
        for bar in 0..BARS {
            let mut look = self.dark(bar, places[bar]);
            self.all(&mut look, &main, fall([1.0, 0.25], 2.0));
            self.move_heads(&mut look, Motion::Circle, [30.0, 20.0], 16.0);
            shots.push(shot(2.0, look));
            // The last one leads on to what comes next.
            let burst = if bar + 1 == BARS { 2.0 } else { 1.0 };
            shots.push(self.burst(bar, places[bar], burst));
            if burst < 2.0 {
                let mut rest = self.dark(bar, places[(bar + 1) % BARS]);
                light_up(&mut rest, &main, 0.15);
                shots.push(shot(1.0, rest));
            }
        }
        shots
    }

    /// Half of the lights kick and the other half answers with the snare. The moving heads snap to a
    /// new place in every bar.
    fn two_step(&self, random: &mut Random) -> Option<Shots> {
        let main = self.main();
        if self.maker.places(&main, false) < 2 {
            return None;
        }
        let halves = self.maker.halves(&main, false);
        let places = Self::places(random);
        let shots = places.into_iter().enumerate().map(|(bar, aim)| {
            let mut look = self.dark(bar, aim);
            for (half, kind) in halves.iter().zip(two_step(1.0)) {
                look.add_effect(self.maker.effect(half.clone(), 0.0, 0.0, kind));
            }
            self.snares(&mut look);
            shot(4.0, look)
        });
        Some(shots.collect())
    }

    /// Light rolls over the stage as fast as the drums, and the strobes keep hitting the snare.
    fn roller(&self, random: &mut Random) -> Option<Shots> {
        let main = self.main();
        if self.maker.places(&main, false) < 3 {
            return None;
        }
        let mut ways = [
            Travel::Across,
            Travel::CenterOut,
            Travel::Back,
            Travel::OutsideIn,
        ];
        random.shuffle(&mut ways);
        let places = [FAN, CROSS, FORWARD, CROSS];
        let shots = ways.into_iter().zip(places).enumerate();
        let shots = shots.map(|(bar, (how, aim))| {
            let mut look = self.dark(bar, aim);
            self.maker.chase(&mut look, &main, false, how, 1.0);
            self.snares(&mut look);
            self.move_heads(&mut look, Motion::Eight, [70.0, 35.0], 4.0);
            shot(4.0, look)
        });
        Some(shots.collect())
    }

    // Looks around the moving heads. The other lights hold back.

    fn around_heads(&self, aim: Aim, level: f32) -> Option<(Look, Lights<'b, 'a>)> {
        let movers = self.maker.rig.movers();
        if movers.is_empty() {
            return None;
        }
        let mut look = self.dark(0, aim);
        light_up(&mut look, &self.main(), level);
        light_up(&mut look, &movers, 1.0);
        Some((look, movers))
    }

    /// The beams rise over the audience and fade, again and again.
    fn fly_out(&self) -> Option<Shots> {
        let (mut fan, movers) = self.around_heads(FAN, 0.25)?;
        let (mut cross, _) = self.around_heads(CROSS, 0.25)?;
        for look in [&mut fan, &mut cross] {
            fly_out(self.maker, look, &movers, 2.0, true);
        }
        Some(vec![shot(8.0, fan), shot(8.0, cross)])
    }

    /// Every other head kicks up while its neighbours are down.
    fn can_can(&self) -> Option<Shots> {
        let (mut look, movers) = self.around_heads(FORWARD, 0.0)?;
        if movers.len() < 2 {
            return None;
        }
        can_can(self.maker, &mut look, &movers, 2.0);
        let mut others = self.main();
        others.retain(|l| l.reach.is_none());
        self.all(&mut look, &others, hit(0.1, 1.0));
        self.snares(&mut look);
        Some(vec![shot(16.0, look)])
    }

    /// White flashes run over the lights while the others hold the colour.
    fn strobe_chase(&self, random: &mut Random) -> Option<Shots> {
        let flashing = self.flashing();
        let zones = units(&flashing, false).unwrap_or_default();
        // A few lights with many parts have more places for a flash to go.
        let plain = flashing.iter().all(|l| l.white_zones.is_empty());
        let through = flashing.len() < 3 || (plain && !zones.is_empty());
        if through && zones.len() < 3 {
            return None;
        }
        let ways = [
            Travel::Across,
            Travel::Back,
            Travel::CenterOut,
            Travel::OutsideIn,
        ];
        let shots = [(6.0, FAN), (2.0, UP), (6.0, CROSS), (2.0, UP)];
        let shots = shots.into_iter().enumerate().map(|(i, (beats, aim))| {
            if i % 2 == 1 {
                return self.burst(i, aim, beats);
            }
            let mut look = self.dark(i, aim);
            light_up(&mut look, &self.main(), 0.4);
            let how = random.pick(&ways);
            if through {
                self.whiten(&mut look, &flashing);
                self.maker.chase_zones(&mut look, &zones, how, 2.0);
            } else {
                self.whiten(&mut look, &white_zones(&flashing).1);
                turn_white(&mut look, &flashing);
                let colours = flashing.iter().filter(|l| !l.white_zones.is_empty());
                let colours: Vec<_> = colours.flat_map(|l| l.zones.clone()).collect();
                self.maker
                    .colour_zones(&mut look, &colours, how, self.scheme);
                for run in travel(&flashing, how) {
                    // The colours of a light with white parts stay on.
                    let whites = |id: &FixtureId| {
                        let light = flashing.iter().find(|l| l.parts.contains(id));
                        let whites = light.map_or(&[][..], |l| &l.white_zones);
                        whites.iter().map(|(zone, _)| *zone).collect::<Vec<_>>()
                    };
                    let most = run.fixtures.iter().map(|id| whites(id).len()).max();
                    // One run for each white part, so that all parts of a light flash together.
                    for part in 0..most.unwrap_or(0).max(1) {
                        let mut run = run.clone();
                        for id in &mut run.fixtures {
                            let whites = whites(id);
                            *id = whites.get(part).or(whites.last()).copied().unwrap_or(*id);
                        }
                        self.maker.chase_run(&mut look, run, 2.0);
                    }
                }
            }
            self.move_heads(&mut look, Motion::Eight, [50.0, 30.0], 4.0);
            shot(beats, look)
        });
        Some(shots.collect())
    }
}

pub fn light_up(look: &mut Look, lights: &[&Light], level: f32) {
    for light in lights {
        for part in &light.parts {
            let values = look.values.entry(*part).or_default();
            values.insert(Attribute::Dimmer, level);
        }
    }
}

/// The white parts of these lights, and the lights that have none.
fn white_zones<'l, 'a>(lights: &[&'l Light<'a>]) -> (Vec<FixtureId>, Lights<'l, 'a>) {
    let zones = lights.iter().flat_map(|l| &l.white_zones);
    let rest = lights.iter().filter(|l| l.white_zones.is_empty());
    (zones.map(|(id, _)| *id).collect(), rest.copied().collect())
}

/// A colour for the whole light turns its white parts off.
pub fn turn_white(look: &mut Look, lights: &[&Light]) {
    for (id, white) in lights.iter().flat_map(|l| &l.white_zones) {
        look.values.entry(*id).or_default().extend(white);
    }
}
