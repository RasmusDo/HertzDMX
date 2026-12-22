//! Looks for the moments around a drop. They run through several steps, and every kind of light gets
//! a part that suits it: strobes flash, blinders hit and die away, moving heads jump to a new place
//! and washes keep the colour.
//!
//! While some lights flash at the limit, no others pulse. Together they would flash faster than it.

use crate::random::Random;
use crate::rig::{alternate, full, ids, Kind, Light};
use crate::script::{Maker, Positions};
use crate::travel::{fall, flash, hit, rise, roll, travel, Motion, Travel, HAS_MIDDLE};
use hertz_model::{Attribute, EffectKind, Look, PresetId, PresetUse, StepTiming, Time, Wait};
use std::collections::BTreeSet;

/// All of these looks are this long, so that they fit into the phrases of the music.
pub const BARS: usize = 4;

/// What the looks of one colour scheme share.
pub struct Bank<'b, 'a> {
    pub maker: &'b Maker<'a>,
    /// The lights for each colour, and the presets of the colours.
    pub split: Vec<Vec<&'b Light<'a>>>,
    pub colours: &'b [PresetId],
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
        let main = rig.only(|l| matches!(l.kind, Kind::Wash | Kind::Mover));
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
            look.values.insert(light.id, full(light));
        }
        light_up(&mut look, &self.every(), 0.0);
        for (i, lights) in self.split.iter().enumerate() {
            if !lights.is_empty() {
                look.presets.push(PresetUse {
                    preset: self.colours[(i + turn) % self.colours.len()],
                    fixtures: ids(lights).into_iter().collect(),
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
        let coloured = lights.iter().filter(|l| l.has_colour());
        let fixtures: BTreeSet<_> = coloured.map(|l| l.id).collect();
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
        self.whiten(&mut look, &flashing);
        self.all(&mut look, &flashing, flash(self.maker.strobe_limit));
        shot(beats, look)
    }

    /// Blinders, unless they have to flash because there is nothing else.
    fn blinders(&self) -> Lights<'b, 'a> {
        let flashing = ids(&self.flashing());
        let mut blinders = self.maker.rig.kind(Kind::Blinder);
        blinders.retain(|l| !flashing.contains(&l.id));
        blinders
    }

    /// Colour on every beat, all together or in turns.
    fn beats(&self, turn: usize, aim: Aim, beats: f32, together: bool) -> (StepTiming, Look) {
        let mut look = self.dark(turn, aim);
        let main = self.main();
        if together || main.len() < 2 {
            self.all(&mut look, &main, hit(0.05, 1.0));
        } else {
            for (half, start) in alternate(&main).iter().zip([0.0, 180.0]) {
                let effect = self.maker.effect(ids(half), start, 0.0, hit(0.0, 2.0));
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
        others.retain(|l| !blinding.contains(&l.id));
        self.whiten(&mut look, &every);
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
        if main.len() < HAS_MIDDLE {
            return None;
        }
        let how = random.pick(&[Travel::CenterOut, Travel::OutsideIn, Travel::Across]);
        let runs = travel(&main, how);
        let mut shots = Vec::new();
        for (step, moves) in [8.0, 4.0, 2.0].into_iter().enumerate() {
            let mut look = self.dark(step, [FORWARD, FAN, CROSS][step]);
            let on = |step: usize, length: usize| (length * step).div_ceil(STEPS);
            for run in &runs {
                let place = |i: usize| i + run.from;
                for (i, id) in run.fixtures.iter().enumerate() {
                    let lit = place(i) < on(step + 1, run.length);
                    let level = if lit { REST } else { 0.0 };
                    let values = look.values.entry(*id).or_default();
                    values.insert(Attribute::Dimmer, level);
                }
                // The new ones hit on every beat, so that the eye follows them.
                let new = on(step, run.length)..on(step + 1, run.length);
                let fixtures = run.fixtures.iter().enumerate();
                let new = fixtures.filter(|(i, _)| new.contains(&place(*i)));
                let new: Vec<_> = new.map(|(_, id)| *id).collect();
                if !new.is_empty() {
                    let kind = fall([1.0, REST], 1.0);
                    look.add_effect(self.maker.effect(new, 0.0, 0.0, kind));
                }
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
        if main.len() < 2 {
            return None;
        }
        let mut places = [FAN, CROSS, UP, FORWARD];
        random.shuffle(&mut places);
        let still: Vec<&Light> = main.iter().filter(|l| l.reach.is_none()).copied().collect();
        let movers = self.maker.rig.movers();
        let halves = alternate(&still);
        let shots = (0..HITS).map(|i| {
            if i % 4 == 3 {
                return self.burst(i, places[i % places.len()], 2.0);
            }
            let mut look = self.dark(i, places[i % places.len()]);
            light_up(&mut look, &still, 0.15);
            if movers.is_empty() || still.len() < 2 {
                self.all(&mut look, &still, hit(0.15, 2.0));
            } else {
                self.all(&mut look, &halves[i % 2], hit(0.15, 2.0));
            }
            self.all(&mut look, &movers, hit(0.1, 2.0));
            if i % 4 == 0 {
                self.all(&mut look, &self.blinders(), hit(0.0, 2.0));
            }
            shot(2.0, look)
        });
        Some(shots.collect())
    }

    /// White flashes run over the lights while the others hold the colour.
    fn strobe_chase(&self, random: &mut Random) -> Option<Shots> {
        let flashing = self.flashing();
        if flashing.len() < 3 {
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
            self.whiten(&mut look, &flashing);
            self.maker
                .chase(&mut look, &flashing, random.pick(&ways), 2.0);
            self.move_heads(&mut look, Motion::Eight, [50.0, 30.0], 4.0);
            shot(beats, look)
        });
        Some(shots.collect())
    }
}

pub fn light_up(look: &mut Look, lights: &[&Light], level: f32) {
    for light in lights {
        let values = look.values.entry(light.id).or_default();
        values.insert(Attribute::Dimmer, level);
    }
}
