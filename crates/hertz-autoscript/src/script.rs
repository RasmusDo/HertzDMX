//! Puts groups, presets, palettes and scenes together.

use crate::colours::{self, Rgb, Scheme};
use crate::drops::{light_up, turn_white, Bank};
use crate::lasers::Lasers;
use crate::random::Random;
use crate::rig::{
    alternate, ids, lines, rows, turn_on, units, Colour, Head, Kind, LeftOut, Light, Rig,
};
use crate::toolkit::{add_prism, two_step, zoom_curve, Part};
use crate::travel::{
    blink, colours as colour_effect, flash, hit, mirror, quiet, spark, swell, travel, Motion, Run,
    Travel, HAS_MIDDLE,
};
use hertz_engine::NewLooks;
use hertz_model::{
    fixture_of, next_id, zone_of, Attribute, Direction, Effect, EffectKind, FixtureId, Group,
    GroupId, Line, Look, Palette, PaletteId, Pattern, Phase, Preset, PresetId, PresetKind,
    PresetUse, Project, Scene, SceneId, SceneSettings, Shared, Step, StepTiming, Time, Values,
    Wait,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

/// The folder of the groups, and the one for loops that go on top of any look.
pub const GROUPS: &str = "Auto groups";
pub const LOOPS: &str = "Loops";
/// The folder of the looks for lasers, which no other look touches.
pub const LASERS: &str = "Lasers";
const ALL: &str = "All lights";
/// The folder of looks that are not tied to one colour scheme.
const ONE_SET: &str = "Auto";
const SLOTS_PER_PAGE: u32 = 48;
const MOST_COLOURS: usize = 12;
/// How long a look with one step stays on before the next step, once the user adds one.
const STAY: f32 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Energy {
    Calm,
    Groove,
    /// Leads into the loudest part.
    Build,
    /// The first bars of the loudest part.
    Drop,
    Peak,
    Strobe,
}

/// What the user chose. The same choices for the same show always give the same looks.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    /// Another number gives other variations.
    pub seed: u32,
    /// All lights when empty.
    pub fixtures: BTreeSet<FixtureId>,
    pub schemes: Vec<Scheme>,
    pub energies: BTreeSet<Energy>,
    /// Also makes movements and dimmer effects to play on top of any look.
    pub loops: bool,
    /// Also makes looks for lasers, in a folder of their own.
    #[serde(default)]
    pub lasers: bool,
    /// Flashes per second. Every strobe is this fast, and nothing flashes faster at any tempo.
    pub strobe_limit: f32,
    /// How many beats a moving light is behind the one next to it, so that the beams trail each other.
    pub trail: f32,
    /// One set of looks for all schemes, which palettes then recolour.
    #[serde(default)]
    pub one_set: bool,
    /// Makes single functions for these lights instead of whole looks.
    #[serde(default)]
    pub parts: Option<Parts>,
}

/// One thing that a scene does, so that several can play at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Function {
    Movement,
    /// Zoom and gobos.
    Beam,
    Dimmer,
    Strobe,
    Colour,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parts {
    pub functions: BTreeSet<Function>,
    /// 1.0 follows the beat, 0.5 is half as fast.
    pub speed: f32,
}

/// The lowest one still allows a pulse on every beat.
pub const STROBE_LIMITS: RangeInclusive<f32> = 3.0..=15.0;

const LONGEST_TRAIL: f32 = 4.0;

/// How many zones share one lit one in a theater chase.
pub(crate) const THEATER: u32 = 4;

/// The ways through the zones of one light.
const fn way(direction: Direction) -> Pattern {
    Pattern {
        direction,
        mirror: false,
        together: 1,
        repeat: 0,
        inside: None,
        turns: hertz_model::Turns::Onward,
    }
}
pub(crate) const OUT: Pattern = way(Direction::Out);
pub(crate) const AROUND: Pattern = way(Direction::Around);
pub(crate) const RIGHT: Pattern = way(Direction::Right);
pub(crate) const DOWN: Pattern = way(Direction::Front);
pub(crate) const ANYWHERE: Pattern = way(Direction::Random);

/// One new scene, for the list in the interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    pub scene: SceneId,
    pub name: String,
    pub folder: String,
    /// Empty for the loops, which only change part of a look.
    pub energy: Option<Energy>,
    /// Empty for whole looks.
    pub function: Option<Function>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Script {
    pub looks: NewLooks,
    pub made: Vec<Made>,
    /// The palettes for the colour schemes, new or already in the show.
    pub palettes: Vec<PaletteId>,
    pub left_out: Vec<LeftOut>,
}

/// Makes looks without changing the show. Everything has numbers that are free in `project`.
pub fn script(project: &Project, choices: &Choices) -> Result<Script, String> {
    let rig = Rig::new(project, &choices.fixtures);
    let scheme = longest(&choices.schemes).map_or(&[][..], |s| &s.colours);
    let picked = &choices.fixtures;
    let wanted = choices.lasers && choices.parts.is_none();
    let lasers = wanted.then(|| Lasers::new(project, picked, scheme));
    let lasers = lasers.filter(|lasers| !lasers.ids().is_empty());
    if rig.lights.is_empty() && lasers.is_none() {
        return Err("Add lights that can be dimmed or mix colors first.".into());
    }
    for Scheme { colours, .. } in &choices.schemes {
        let mut parts = colours.iter().flatten();
        if !(1..=MOST_COLOURS).contains(&colours.len()) || !parts.all(|p| (0.0..=1.0).contains(p)) {
            return Err(format!("Give each scheme 1 to {MOST_COLOURS} colors."));
        }
    }
    let limit = choices.strobe_limit;
    let mut maker = Maker::new(project, &rig);
    maker.strobe_limit = limit.clamp(*STROBE_LIMITS.start(), *STROBE_LIMITS.end());
    maker.trail = choices.trail.clamp(0.0, LONGEST_TRAIL);
    if let Some(parts) = &choices.parts {
        let scheme = longest(&choices.schemes);
        if parts.functions.contains(&Function::Colour) {
            for scheme in &choices.schemes {
                maker.palette(scheme);
                maker.zone_preset(scheme);
            }
        }
        let scheme = scheme.map_or(&[][..], |scheme| &scheme.colours);
        let made = crate::toolkit::make(&mut maker, parts, scheme, choices.seed);
        maker.colours = (!scheme.is_empty()).then(|| scheme.to_vec());
        maker.parts(made);
        let mut script = maker.out;
        if script.made.is_empty() {
            script.looks = NewLooks::default();
        }
        script.left_out.clone_from(&rig.left_out);
        return Ok(script);
    }
    if !rig.lights.is_empty() {
        maker.looks(choices);
    }
    if let Some(lasers) = &lasers {
        maker.lasers(lasers, choices.seed);
    }
    let mut script = maker.out;
    if script.made.is_empty() {
        script.looks = NewLooks::default();
    }
    script.left_out.clone_from(&rig.left_out);
    let used = lasers.map(|lasers| lasers.ids()).unwrap_or_default();
    script
        .left_out
        .retain(|light| !used.contains(&light.fixture));
    Ok(script)
}

/// Palettes with fewer colours start over, so this one leaves room for all there is.
fn longest(schemes: &[Scheme]) -> Option<&Scheme> {
    schemes.iter().rev().max_by_key(|s| s.colours.len())
}

pub(crate) struct Maker<'a> {
    project: &'a Project,
    pub rig: &'a Rig<'a>,
    pub strobe_limit: f32,
    /// In beats, between two moving lights that stand next to each other.
    pub trail: f32,
    /// The lights and their order are the same as the last time, so earlier results still fit.
    same_rig: bool,
    /// Every group that effects can follow, by its lights.
    by_lights: BTreeMap<Vec<FixtureId>, GroupId>,
    first_page: u32,
    /// The colours that a palette replaces in the scenes that come next.
    colours: Option<Vec<Rgb>>,
    out: Script,
}

#[derive(Clone, Copy)]
pub(crate) struct Positions {
    pub forward: PresetId,
    pub fan: PresetId,
    pub cross: PresetId,
    pub up: PresetId,
    pub crowd: PresetId,
}

/// The same angle is another part of the range on another model.
pub(crate) fn by_model<'l, 'a>(
    movers: &[&'l Light<'a>],
    degrees: [f32; 2],
) -> Vec<([f32; 2], Vec<&'l Light<'a>>)> {
    let mut models: Vec<([f32; 2], Vec<&Light>)> = Vec::new();
    for light in movers {
        let size = light.turn(degrees);
        match models.iter_mut().find(|(other, _)| *other == size) {
            Some((_, lights)) => lights.push(light),
            None => models.push((size, vec![light])),
        }
    }
    models
}

/// A name that is not taken yet, with a number behind it when needed.
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(name) {
        return name.into();
    }
    let numbered = (2..).map(|n| format!("{name} {n}"));
    let mut free = numbered.skip_while(|name| taken(name));
    free.next().unwrap_or_default()
}

impl<'a> Maker<'a> {
    fn new(project: &'a Project, rig: &'a Rig<'a>) -> Self {
        let by_lights = project.groups.iter().rev();
        Self {
            project,
            rig,
            strobe_limit: *STROBE_LIMITS.start(),
            trail: 0.0,
            same_rig: false,
            by_lights: by_lights.map(|g| (g.fixtures.clone(), g.id)).collect(),
            first_page: project
                .presets
                .iter()
                .map(|p| p.page + 1)
                .max()
                .unwrap_or(0),
            colours: None,
            out: Script::default(),
        }
    }

    /// Whole looks for every kind of light but lasers.
    fn looks(&mut self, choices: &Choices) {
        self.groups();
        let positions = self.positions();
        if self.rig.coloured().is_empty() {
            // Colours make no difference to these lights.
            let white = Scheme {
                name: "White light".into(),
                colours: vec![[1.0; 3]],
            };
            if !choices.schemes.is_empty() {
                self.bank(&white, &positions, choices);
            }
        } else {
            for scheme in &choices.schemes {
                self.palette(scheme);
                self.zone_preset(scheme);
            }
            if choices.one_set {
                if let Some(scheme) = longest(&choices.schemes) {
                    let scheme = Scheme {
                        name: ONE_SET.into(),
                        colours: scheme.colours.clone(),
                    };
                    self.bank(&scheme, &positions, choices);
                }
            } else {
                for scheme in &choices.schemes {
                    self.bank(scheme, &positions, choices);
                }
            }
        }
        if choices.loops {
            self.loops(choices.energies.contains(&Energy::Strobe));
        }
    }

    // Groups, presets and palettes.

    fn groups(&mut self) {
        let all: Vec<&Light> = self.rig.lights.iter().collect();
        let known = |g: &Group| g.folder == GROUPS && g.name == ALL && g.fixtures == ids(&all);
        self.same_rig = self.project.groups.iter().any(known);

        self.group(ALL, &all);
        self.group("Moving heads", &self.rig.movers());
        let washes = self.rig.only(|l| l.has_colour() && l.reach.is_none());
        self.group("Color lights", &washes);
        let whites = self
            .rig
            .only(|l| !l.has_colour() && l.reach.is_none() && l.kind != Kind::Blacklight);
        self.group("White lights", &whites);
        self.group("UV lights", &self.rig.kind(Kind::Blacklight));
        let rows = rows(&all);
        let count = rows.len();
        // Lights that stand all over the place have as many rows as lights.
        if count * 2 <= all.len() {
            for (i, row) in rows.iter().enumerate() {
                let name = match i {
                    0 => "Back row".to_owned(),
                    _ if i + 1 == count => "Front row".to_owned(),
                    _ if count == 3 => "Middle row".to_owned(),
                    _ => format!("Row {}", i + 1),
                };
                self.group(&name, row);
            }
        }
        if all.len() >= HAS_MIDDLE {
            self.group("Left side", &self.rig.only(|l| l.across < -0.01));
            self.group("Right side", &self.rig.only(|l| l.across > 0.01));
            let [first, second] = alternate(&all);
            self.group("Every other 1", &first);
            self.group("Every other 2", &second);
        }
    }

    /// Adds a group, unless there is one with the same lights.
    fn group(&mut self, name: &str, lights: &[&Light]) {
        let fixtures = ids(lights);
        // Groups are for whole lights.
        if fixtures.len() < 2
            || lights.iter().any(|l| l.is_partial())
            || self.by_lights.contains_key(&fixtures)
        {
            return;
        }
        let groups = &mut self.out.looks.groups;
        let id = next_id(
            self.project
                .groups
                .iter()
                .chain(groups.iter())
                .map(|g| g.id),
        );
        let old = &self.project.groups;
        let taken = |name: &str| old.iter().any(|g| g.folder == GROUPS && g.name == name);
        groups.push(Group {
            id,
            name: free_name(name, taken),
            fixtures: fixtures.clone(),
            folder: GROUPS.into(),
        });
        self.by_lights.insert(fixtures, id);
    }

    fn preset(&mut self, name: &str, kind: PresetKind) -> PresetId {
        let old = self.project.presets.iter().map(|p| &**p);
        let presets = &mut self.out.looks.presets;
        let taken = |name: &str| {
            let mut all = old.clone().chain(presets.iter());
            all.any(|p| p.name == name)
        };
        let name = free_name(name, taken);
        let id = next_id(old.chain(presets.iter()).map(|p| p.id));
        let place = presets.len() as u32;
        presets.push(Preset {
            id,
            name,
            page: self.first_page + place / SLOTS_PER_PAGE,
            slot: place % SLOTS_PER_PAGE,
            fade: None,
            kind,
        });
        id
    }

    /// Where moving lights point. Every look links to these, so aiming a preset at the real stage
    /// corrects all looks at once.
    pub fn positions(&mut self) -> Option<Positions> {
        /// Degrees away from straight up, towards the front of the stage.
        const LEAN: f32 = 40.0;
        const FAN: f32 = 45.0;
        let movers = self.rig.movers();
        if movers.is_empty() {
            return None;
        }
        let ends = movers.iter().map(|l| l.across);
        let low = ends.clone().fold(f32::MAX, f32::min);
        let high = ends.fold(f32::MIN, f32::max);
        // From -1.0 to 1.0 over the moving lights alone.
        let side = |light: &Light| {
            if high > low {
                (light.across - low) / (high - low) * 2.0 - 1.0
            } else {
                0.0
            }
        };
        let mut make = |name: &str, aim: &dyn Fn(&Light) -> [f32; 2]| {
            // Keeps what the user changed about the position.
            let mut old = self.project.presets.iter();
            let fits = |preset: &Preset| match &preset.kind {
                // One without values for single lights is meant for all of them.
                PresetKind::Values { own, .. } => {
                    self.same_rig
                        || own.is_empty()
                        || movers.iter().all(|l| own.contains_key(&l.id))
                }
                _ => false,
            };
            if let Some(preset) = old.find(|p| p.name == name && fits(p)) {
                return preset.id;
            }
            let values = |light: &Light| {
                let [pan, tilt] = light.turn(aim(light));
                Values::from([
                    (Attribute::Pan, (0.5 + pan).clamp(0.0, 1.0)),
                    (Attribute::Tilt, (0.5 + tilt).clamp(0.0, 1.0)),
                ])
            };
            let own = movers.iter().map(|light| {
                let mut values = values(light);
                values.retain(|attribute, _| light.has(*attribute));
                (light.id, values)
            });
            let own: BTreeMap<_, _> = own.collect();
            // For moving lights added later.
            let values = values(movers[movers.len() / 2]);
            self.preset(name, PresetKind::Values { values, own })
        };
        Some(Positions {
            forward: make("Forward", &|_| [0.0, LEAN]),
            fan: make("Fan out", &|light| [side(light) * FAN, LEAN]),
            cross: make("Cross", &|light| [-side(light) * FAN, LEAN]),
            up: make("Straight up", &|_| [0.0, 0.0]),
            crowd: make("Crowd", &|_| [0.0, 70.0]),
        })
    }

    pub fn colour(&mut self, colour: Rgb) -> PresetId {
        let (values, own) = colours::paint(colour, &self.rig.coloured());
        let kind = PresetKind::Values { values, own };
        let old = self.project.presets.iter().map(|p| &**p);
        let mut all = old.chain(&self.out.looks.presets);
        if let Some(preset) = all.find(|p| p.kind == kind) {
            return preset.id;
        }
        self.preset(colours::name(colour), kind)
    }

    fn palette(&mut self, scheme: &Scheme) {
        let palettes = &mut self.out.looks.palettes;
        let old = &self.project.palettes;
        let mut all = old.iter().chain(palettes.iter());
        if let Some(palette) = all.find(|p| p.colours == scheme.colours) {
            self.out.palettes.push(palette.id);
            return;
        }
        let id = next_id(old.iter().chain(palettes.iter()).map(|p| p.id));
        let name = free_name(&scheme.name, |name| {
            old.iter().chain(palettes.iter()).any(|p| p.name == name)
        });
        palettes.push(Palette {
            id,
            name,
            colours: scheme.colours.clone(),
        });
        self.out.palettes.push(id);
    }

    // Parts of a look.

    pub fn effect(
        &self,
        fixtures: Vec<FixtureId>,
        start: f32,
        spread: f32,
        kind: EffectKind,
    ) -> Effect {
        // An effect that follows a group also reaches lights that join the group later.
        let group = self.by_lights.get(&fixtures);
        let zoned = fixtures.iter().any(|id| zone_of(*id).is_some());
        Effect {
            id: 0,
            groups: group.into_iter().copied().collect(),
            fixtures: if group.is_some() { vec![] } else { fixtures },
            // Zones in a list of their own count one by one.
            zones: zoned,
            pattern: Default::default(),
            phase: Phase {
                start: start.rem_euclid(360.0),
                spread,
            },
            beat_master: None,
            speed_master: None,
            during: None,
            muted: false,
            kind,
        }
    }

    pub fn run(&self, look: &mut Look, runs: Vec<Run>, spread: f32, kind: &EffectKind) {
        for run in runs {
            let (start, spread) = run.phase(spread);
            // One light has nobody to be behind, and all lights together need no spread.
            let spread = if run.fixtures.len() > 1 { spread } else { 0.0 };
            look.add_effect(self.effect(run.fixtures, start, spread, kind.clone()));
        }
    }

    /// Chases light up one or two lights at a time on every line, whatever its length.
    pub fn chase(&self, look: &mut Look, lights: &[&Light], white: bool, how: Travel, beats: f32) {
        if let Some(units) = units(lights, white) {
            return self.chase_zones(look, &units, how, beats);
        }
        for run in travel(lights, how) {
            self.chase_run(look, run, beats);
        }
    }

    pub fn chase_run(&self, look: &mut Look, run: Run, beats: f32) {
        let part = (if run.length > 6 { 2.0 } else { 1.0 }) / run.length.max(2) as f32;
        self.run(look, vec![run], 360.0, &blink(part, beats));
    }

    /// An effect that runs through the zones of these lights, or through these zones alone.
    pub fn through_zones(&self, fixtures: Vec<FixtureId>, how: Travel, kind: EffectKind) -> Effect {
        let direction = match how {
            Travel::Across => Direction::Right,
            Travel::Back => Direction::Left,
            Travel::CenterOut => Direction::Out,
            Travel::OutsideIn => Direction::In,
        };
        Effect {
            zones: true,
            pattern: Pattern {
                direction,
                ..Pattern::default()
            },
            ..self.effect(fixtures, 0.0, 360.0, kind)
        }
    }

    /// The same pattern in every one of these lights by itself, through its own zones. Every next
    /// light starts `offset` of a round later, and with `alternate` every other one runs the other
    /// way.
    pub fn inside(
        &self,
        look: &mut Look,
        lights: &[&Light],
        pattern: Pattern,
        kind: &EffectKind,
        offset: f32,
        alternate: bool,
    ) {
        for (number, light) in lights.iter().enumerate() {
            let back = alternate && number % 2 == 1;
            let spread = if back { -360.0 } else { 360.0 };
            let start = 360.0 * offset * number as f32;
            let effect = self.effect(light.zones.clone(), start, spread, kind.clone());
            look.add_effect(Effect {
                zones: true,
                pattern,
                ..effect
            });
        }
    }

    /// The zones around the middle of every light, and those further out.
    pub fn rings(&self, lights: &[&Light]) -> [Vec<FixtureId>; 2] {
        let mut rings = [Vec::new(), Vec::new()];
        for light in lights {
            let (steps, total) = self.steps(light.zones.clone(), Travel::CenterOut);
            for (id, step) in steps {
                rings[usize::from(step > 0 && 2 * step + 1 >= total)].push(id);
            }
        }
        rings
    }

    /// The step that every unit takes on its way over the stage, and how many there are.
    fn steps(&self, units: Vec<FixtureId>, how: Travel) -> (Vec<(FixtureId, usize)>, usize) {
        let mut effect = self.through_zones(units.clone(), how, hit(0.0, 1.0));
        // The project does not have the new groups yet.
        effect.groups.clear();
        effect.fixtures = units;
        let cast = self.project.cast(&effect);
        let steps = effect.pattern.steps(&cast.units, cast.closeness);
        let ids = cast.units.iter().map(|(id, _)| *id);
        (ids.zip(steps.at).collect(), steps.total)
    }

    /// How many lights or zones there are from one end to the other.
    pub fn places(&self, lights: &[&Light], white: bool) -> usize {
        units(lights, white).map_or(lights.len(), |units| self.steps(units, Travel::Across).1)
    }

    /// An effect that runs over the lights, and through the zones of those that have some.
    pub fn over(
        &self,
        look: &mut Look,
        lights: &[&Light],
        white: bool,
        how: Travel,
        spread: f32,
        kind: &EffectKind,
    ) {
        match units(lights, white) {
            Some(units) => {
                let mut effect = self.through_zones(units, how, kind.clone());
                effect.phase.spread = spread;
                look.add_effect(effect);
            }
            None => self.run(look, travel(lights, how), spread, kind),
        }
    }

    /// The step of every light or zone in its own row, so that neighbours always differ.
    fn neighbours(&self, lights: &[&Light], white: bool) -> Vec<(FixtureId, usize)> {
        let rows = rows(lights).into_iter();
        let (mut rows, alone): (Vec<_>, Vec<_>) = rows.partition(|row| self.places(row, white) > 1);
        // Lights that stand alone are neighbours of each other.
        rows.push(alone.concat());
        let steps = rows.into_iter().flat_map(|line| {
            let units = units(&line, white).unwrap_or_else(|| ids(&line));
            self.steps(units, Travel::Across).0
        });
        steps.collect()
    }

    /// Every other light, or every other zone.
    pub fn halves(&self, lights: &[&Light], white: bool) -> [Vec<FixtureId>; 2] {
        match units(lights, white) {
            Some(_) => {
                let steps = self.neighbours(lights, white);
                [0, 1].map(|side| {
                    let half = steps.iter().filter(|(_, step)| step % 2 == side);
                    half.map(|(id, _)| *id).collect()
                })
            }
            None => alternate(lights).map(|half| ids(&half)),
        }
    }

    /// Flashes that go from one place to the next, so that the stage flashes as often as the limit.
    pub fn flash_along(&self, lights: &[&Light], how: Travel, limit: f32) -> Effect {
        /// With more places, each of them would be dark for too long.
        const MOST_PLACES: usize = 8;
        let Some(units) = units(lights, true) else {
            let each = limit / lights.len() as f32;
            return self.effect(ids(lights), 0.0, 360.0, flash(each));
        };
        let total = self.steps(units.clone(), how).1;
        let together = total.div_ceil(MOST_PLACES);
        let each = limit / total.div_ceil(together) as f32;
        let mut effect = self.through_zones(units, how, flash(each));
        effect.pattern.together = together as u32;
        effect
    }

    /// Where every light or zone is along the way, and how long the way is.
    pub fn along(&self, lights: &[&Light], how: Travel) -> Vec<(FixtureId, usize, usize)> {
        if let Some(units) = units(lights, false) {
            let (steps, total) = self.steps(units, how);
            return steps.into_iter().map(|(id, at)| (id, at, total)).collect();
        }
        let runs = travel(lights, how).into_iter();
        runs.flat_map(|run| {
            let places = run.fixtures.into_iter().enumerate();
            places.map(move |(i, id)| (id, i + run.from, run.length))
        })
        .collect()
    }

    /// Colours that flow through these zones in one bar. One colour alone, or one zone, stands still.
    pub fn colour_zones(&self, look: &mut Look, zones: &[FixtureId], how: Travel, colours: &[Rgb]) {
        if colours.len() > 1 && zones.len() > 1 {
            let kind = colour_effect(colours, 0.0, 4.0 / colours.len() as f32);
            look.add_effect(self.through_zones(zones.to_vec(), how, kind));
        }
    }

    /// One of every few zones is lit, and all of them move on together, like the lamps around the
    /// sign of a theater.
    pub fn theater(&self, lights: &[&Light], how: Travel, beats: f32) -> Effect {
        let zones = lights.iter().flat_map(|l| l.zones.clone()).collect();
        let kind = blink(1.0 / THEATER as f32, beats);
        let mut effect = self.through_zones(zones, how, kind);
        effect.pattern.repeat = THEATER;
        effect
    }

    pub fn chase_zones(&self, look: &mut Look, zones: &[FixtureId], how: Travel, beats: f32) {
        let mut effect = self.through_zones(zones.to_vec(), how, blink(0.5, beats));
        let cast = self.project.cast(&effect);
        let total = effect.pattern.steps(&cast.units, cast.closeness).total;
        // Enough of a long line is lit to see it from far away.
        let part = total.div_ceil(6) as f32 / total.max(2) as f32;
        effect.kind = blink(part, beats);
        look.add_effect(effect);
    }

    pub fn sparkle(&self, look: &mut Look, lights: &[&Light], random: &mut Random, beats: f32) {
        let mut mixed = units(lights, false).unwrap_or_else(|| ids(lights));
        random.shuffle(&mut mixed);
        look.add_effect(self.effect(mixed, 0.0, 360.0, spark(0.25, beats)));
    }

    /// Beams move the most, spots the least, and washes only take their time next to other heads.
    pub fn movement(
        &self,
        look: &mut Look,
        movers: &[&Light],
        motion: Motion,
        degrees: [f32; 2],
        beats: f32,
    ) {
        for head in [Head::Beam, Head::Spot, Head::Wash] {
            let same = movers.iter().filter(|l| l.head == head);
            let same: Vec<&Light> = same.copied().collect();
            let slow = head == Head::Wash && same.len() < movers.len();
            let beats = if slow { 2.0 * beats } else { beats };
            let degrees = degrees.map(|angle| angle * head.size());
            self.motion(look, &same, motion, degrees, beats);
        }
    }

    fn motion(
        &self,
        look: &mut Look,
        movers: &[&Light],
        motion: Motion,
        degrees: [f32; 2],
        beats: f32,
    ) {
        // A light with several heads moves them one after another.
        let (jointed, movers): (Vec<&Light>, Vec<_>) = movers.iter().partition(|l| l.jointed);
        for (number, light) in jointed.into_iter().enumerate() {
            let (motion, degrees) = motion.along_one(light, degrees);
            let kind = motion.kind(light.turn(degrees), beats);
            let start = 360.0 * self.trail / beats * number as f32;
            let spread = if self.trail > 0.0 { 360.0 } else { 0.0 };
            look.add_effect(Effect {
                zones: true,
                ..self.effect(vec![light.id], start, spread, kind)
            });
        }
        for axes in [[true, true], [false, true], [true, false]] {
            let same = |l: &&Light| [Attribute::Pan, Attribute::Tilt].map(|a| l.has(a)) == axes;
            let same: Vec<&Light> = movers.iter().copied().filter(same).collect();
            if let Some(first) = same.first() {
                let (motion, degrees) = motion.along_one(first, degrees);
                self.heads(look, &same, motion, degrees, beats);
            }
        }
    }

    /// Moves lights that all have the same motors.
    fn heads(
        &self,
        look: &mut Look,
        movers: &[&Light],
        motion: Motion,
        degrees: [f32; 2],
        beats: f32,
    ) {
        for (size, lights) in by_model(movers, degrees) {
            let kind = motion.kind(size, beats);
            if motion.mirrors() {
                for line in lines(&lights) {
                    for run in mirror(&line, false) {
                        let (start, spread) = run.phase(self.trailing(&run, beats));
                        let turn = if run.mirrored { 180.0 } else { 0.0 };
                        look.add_effect(self.effect(
                            run.fixtures,
                            start + turn,
                            spread,
                            kind.clone(),
                        ));
                    }
                }
            } else {
                let how = match motion {
                    Motion::UpDown => Travel::CenterOut,
                    _ => Travel::Across,
                };
                self.trail(look, travel(&lights, how), &kind, beats);
            }
        }
    }

    /// The spread over a run that keeps every light behind the one before it, when one round takes
    /// this many beats.
    fn trailing(&self, run: &Run, beats: f32) -> f32 {
        360.0 * self.trail / beats * run.length as f32
    }

    /// Every light does the same a little later than the one before it.
    pub fn trail(&self, look: &mut Look, runs: Vec<Run>, kind: &EffectKind, beats: f32) {
        for run in runs {
            let spread = self.trailing(&run, beats);
            self.run(look, vec![run], spread, kind);
        }
    }

    /// Gives every light one of `count` colours, in a pattern that follows the stage.
    fn split(
        &self,
        lights: &[&'a Light<'a>],
        count: usize,
        random: &mut Random,
    ) -> Vec<Vec<FixtureId>> {
        #[derive(Clone, Copy)]
        enum Pattern {
            Same,
            Kinds,
            EveryOther,
            Middle,
            Rows,
            Zones,
        }
        let mut patterns = Vec::new();
        if count > 1 {
            let moving = lights.iter().filter(|l| l.reach.is_some()).count();
            if moving > 0 && moving < lights.len() {
                patterns.push(Pattern::Kinds);
            }
            if (2..=4).contains(&rows(lights).len()) {
                patterns.push(Pattern::Rows);
            }
            if lights.len() >= HAS_MIDDLE {
                patterns.push(Pattern::Middle);
            }
            if lights.len() > 1 {
                patterns.push(Pattern::EveryOther);
            }
            if units(lights, false).is_some() && self.places(lights, false) > 1 {
                // A few lights show more this way than any other.
                if lights.len() < 3 {
                    patterns.clear();
                }
                patterns.extend([Pattern::Zones; 6]);
            }
        }
        if patterns.is_empty() {
            patterns.push(Pattern::Same);
        }
        let mut result = vec![Vec::new(); count];
        match random.pick(&patterns) {
            Pattern::Zones => return self.zone_colours(lights, count),
            Pattern::Same => result[0] = lights.to_vec(),
            Pattern::Kinds => {
                for light in lights {
                    result[usize::from(light.reach.is_some())].push(*light);
                }
            }
            Pattern::Middle => {
                for light in lights {
                    result[usize::from(light.across.abs() < 0.5)].push(*light);
                }
            }
            Pattern::Rows => {
                for (i, row) in rows(lights).into_iter().enumerate() {
                    result[i % count].extend(row);
                }
            }
            Pattern::EveryOther => {
                for line in lines(lights) {
                    for (i, light) in line.into_iter().enumerate() {
                        result[i % count].push(light);
                    }
                }
            }
        }
        result.iter().map(|lights| ids(lights)).collect()
    }

    /// Every light has one colour and its neighbours have others, which keeps a pattern inside of the
    /// lights easy to see.
    fn light_colours(&self, lights: &[&Light], count: usize) -> Vec<Vec<FixtureId>> {
        let mut result = vec![Vec::new(); count];
        for line in lines(lights) {
            for (i, light) in line.into_iter().enumerate() {
                result[i % count].extend(&light.parts);
            }
        }
        result
    }

    /// Zones side by side get different colours. Every light is in the first list too, so that nothing
    /// of it keeps an old colour, and the zones in the other lists then change theirs.
    pub fn zone_colours(&self, lights: &[&Light], count: usize) -> Vec<Vec<FixtureId>> {
        let mut result = vec![Vec::new(); count];
        result[0] = ids(lights);
        for (id, step) in self.neighbours(lights, false) {
            if step % count > 0 {
                result[step % count].push(id);
            }
        }
        // A light without zones is in one list only.
        let others: BTreeSet<_> = result[1..].iter().flatten().copied().collect();
        result[0].retain(|id| !others.contains(id));
        result
    }

    /// A preset with all colours of a scheme next to each other, for lights with zones.
    fn zone_preset(&mut self, scheme: &Scheme) {
        let lights = self.rig.coloured();
        if scheme.colours.len() < 2 || units(&lights, false).is_none() {
            return;
        }
        let split = self.zone_colours(&lights, scheme.colours.len());
        let paint = |colour: &Rgb| colours::paint(*colour, &lights);
        let mut own = BTreeMap::new();
        for (colour, ids) in scheme.colours.iter().zip(split) {
            let (values, special) = paint(colour);
            for id in ids {
                // A zone needs what is special about its light too.
                let mut values = values.clone();
                values.extend(special.get(&fixture_of(id)).into_iter().flatten());
                own.insert(id, values);
            }
        }
        let (values, _) = paint(&scheme.colours[0]);
        let kind = PresetKind::Values { values, own };
        let old = self.project.presets.iter().map(|p| &**p);
        if !old.chain(&self.out.looks.presets).any(|p| p.kind == kind) {
            self.preset(&format!("{} on zones", scheme.name), kind);
        }
    }

    // Scenes.

    fn scene(
        &mut self,
        name: String,
        folder: &str,
        energy: Option<Energy>,
        function: Option<Function>,
        steps: Vec<(StepTiming, Look)>,
    ) {
        let old = self.project.scenes.iter().map(|s| s.id);
        let scenes = &mut self.out.looks.scenes;
        let id = next_id(old.chain(scenes.iter().map(|s| s.id)));
        let calm = energy == Some(Energy::Calm);
        let settings = SceneSettings {
            fade_out: if calm {
                Time::Beats(2.0)
            } else {
                Time::Ms(300.0)
            },
            // Every step of these begins with a hit.
            restart_effects: matches!(energy, Some(Energy::Build | Energy::Drop))
                || (function.is_some() && steps.len() > 1),
            folder: folder.into(),
            colours: self.colours.clone(),
            ..SceneSettings::new(name.clone())
        };
        let steps = steps
            .into_iter()
            .enumerate()
            .map(|(i, (timing, look))| Step {
                id: i as u32 + 1,
                timing,
                look,
            });
        scenes.push(Scene {
            id,
            settings,
            steps: steps.collect(),
        });
        self.out.made.push(Made {
            scene: id,
            name,
            folder: folder.into(),
            energy,
            function,
        });
    }

    /// Scenes for one function each, in a folder with the name of the lights.
    fn parts(&mut self, parts: Vec<Part>) {
        let lights: Vec<&Light> = self.rig.lights.iter().collect();
        let group = self.by_lights.get(&ids(&lights));
        let group = group.and_then(|id| self.project.group(*id));
        let every = |keep: fn(&Light) -> bool| lights.iter().all(|l| keep(l));
        let heads = |head| {
            lights
                .iter()
                .all(|l| l.kind == Kind::Mover && l.head == head)
        };
        let whole = Rig::new(self.project, &BTreeSet::new());
        let lights = match group {
            Some(group) => group.name.as_str(),
            None if ids(&lights) == ids(&whole.lights.iter().collect::<Vec<_>>()) => ALL,
            None if every(|l| l.is_partial()) => "Zones",
            None if heads(Head::Beam) => "Beams",
            None if heads(Head::Spot) => "Spots",
            None if heads(Head::Wash) => "Moving washes",
            None if every(|l| l.kind == Kind::Mover) => "Moving heads",
            None if every(|l| l.kind == Kind::Strobe) => "Strobes",
            None if every(|l| l.kind == Kind::Blinder) => "Blinders",
            None if every(|l| l.kind == Kind::Blacklight) => "UV lights",
            None if every(|l| l.kind == Kind::Wash) => "Color lights",
            None => "My lights",
        };
        let scenes = &self.project.scenes;
        let folder = free_name(lights, |name| {
            scenes.iter().any(|s| s.settings.folder == name)
        });
        for Part {
            function,
            name,
            shots,
        } in parts
        {
            self.scene(name, &folder, None, Some(function), shots);
        }
    }

    /// How wide the beams are: soft light for calm looks and narrow beams for hard ones. In a
    /// build-up they close bar by bar, and in a drop they open and close again with every bar.
    fn open_beams(&self, energy: Energy, steps: &mut [(StepTiming, Look)]) {
        let mut beats = 0.0;
        for (timing, look) in steps {
            let bar = (beats / 4.0) as usize;
            for light in &self.rig.lights {
                let Some([narrow, wide]) = light.zoom() else {
                    continue;
                };
                let beam = light.reach.is_some() && light.head != Head::Wash;
                let open = match energy {
                    Energy::Calm => 0.9,
                    Energy::Groove => 0.5,
                    Energy::Build => [0.9, 0.6, 0.3, 0.0][bar.min(3)],
                    Energy::Drop => [0.0, 0.7][bar % 2],
                    Energy::Peak if beam => 0.1,
                    Energy::Peak => 0.6,
                    Energy::Strobe => 1.0,
                };
                // Lights that are not in the look stay as they are.
                if let Some(values) = look.values.get_mut(&light.id) {
                    let zoom = narrow + (wide - narrow) * open;
                    values.insert(Attribute::Zoom, zoom);
                }
            }
            if let Wait::Beats(length) = timing.wait {
                beats += length;
            }
        }
    }

    /// Beams that open and close around the middle of the stage.
    fn zoom_along(&self, look: &mut Look, points: &[(f32, f32, Line)], spread: f32, beats: f32) {
        let zooming = self.rig.lights.iter();
        let zooming = zooming
            .filter(|l| look.values.contains_key(&l.id))
            .collect();
        zoom_curve(self, look, zooming, points, spread, beats);
    }

    /// Pictures for spots, prisms that turn one beam into many, and heads that turn without an end.
    /// Slow looks stay clean.
    fn dress(&self, energy: Energy, steps: &mut [(StepTiming, Look)], random: &mut Random) {
        self.open_beams(energy, steps);
        if energy == Energy::Drop {
            for (_, look) in &mut *steps {
                for light in &self.rig.lights {
                    if let Some(values) = look.values.get_mut(&light.id) {
                        values.extend(light.roll(true));
                    }
                }
            }
        }
        let fast = match energy {
            Energy::Groove => false,
            Energy::Drop | Energy::Peak => true,
            Energy::Calm | Energy::Build | Energy::Strobe => return,
        };
        let number = random.pick(&[0, 1, 2, 3, 4, 5]);
        for (_, look) in steps {
            for light in self.rig.movers() {
                // Lights that are not in the look stay as they are.
                let Some(values) = look.values.get_mut(&light.id) else {
                    continue;
                };
                let gobos = light.gobos();
                if light.head == Head::Spot && !gobos.is_empty() {
                    values.insert(Attribute::Gobo, gobos[number % gobos.len()]);
                    if let Some(spin) = light.spin(Attribute::GoboRotation, fast) {
                        values.insert(Attribute::GoboRotation, spin);
                    }
                } else if light.head == Head::Beam && fast {
                    add_prism(values, light);
                }
            }
        }
    }

    /// The looks of one colour scheme, in a folder of their own.
    fn bank(&mut self, scheme: &Scheme, positions: &Option<Positions>, choices: &Choices) {
        let taken = |name: &str| {
            let old = self
                .project
                .scenes
                .iter()
                .any(|s| s.settings.folder == name);
            old || self
                .out
                .looks
                .scenes
                .iter()
                .any(|s| s.settings.folder == name)
        };
        let folder = free_name(&scheme.name, |name| {
            name == LOOPS || name == LASERS || taken(name)
        });
        let rig = self.rig;
        let every: Vec<&Light> = rig.lights.iter().collect();
        let coloured = rig.coloured();
        // White lights would wash out the colours of a calm look.
        let lit = if coloured.is_empty() {
            every.clone()
        } else {
            coloured.clone()
        };
        let mixing = rig.only(|l| l.colour == Colour::Mixes);
        let colours = &scheme.colours;
        let presets: Vec<PresetId> = if coloured.is_empty() {
            Vec::new()
        } else {
            colours.iter().map(|c| self.colour(*c)).collect()
        };
        // The strobes stay white, unless white is one of the colours.
        self.colours = Some(colours.clone());
        let hits = [Energy::Build, Energy::Drop];
        let in_steps = ["two-step", "roller", "fly out", "can-can"];
        let white = !coloured.is_empty() && hits.iter().any(|e| choices.energies.contains(e));
        let white = white.then(|| self.colour([1.0; 3]));

        let zoned = rig.zoned();
        let zones: Vec<FixtureId> = zoned.iter().flat_map(|l| l.zones.clone()).collect();
        let patterned = rig.patterned();
        // Zones that share their ultraviolet lamps cannot be told apart here, and do not need to be.
        let glowing = rig.only(|l| l.has(Attribute::Uv) && !l.is_partial());
        let plain = |light: &&&Light| !zoned.iter().any(|zoned| zoned.id == light.id);

        for (name, energy) in RECIPES {
            if !choices.energies.contains(&energy) {
                continue;
            }
            let random = &mut Random::new(choices.seed, &format!("{}/{name}", scheme.name));
            if hits.contains(&energy) || in_steps.contains(&name) {
                let bank = Bank {
                    maker: self,
                    split: self.split(&coloured, colours.len(), random),
                    colours: &presets,
                    scheme: colours,
                    white,
                    positions: positions.as_ref(),
                };
                if let Some(mut shots) = bank.shots(name, random) {
                    self.dress(energy, &mut shots, random);
                    let name = format!("{folder} {name}");
                    self.scene(name, &folder, Some(energy), None, shots);
                }
                continue;
            }
            let several = colours.len() > 1;
            let possible = match name {
                "drift" => several && !mixing.is_empty(),
                "color chase" => several && self.places(&mixing, false) > 1,
                "swap" => several && self.places(&coloured, false) > 1,
                "wave" => self.places(&lit, false) > 2,
                "zone wave" | "zone chase" => !zoned.is_empty(),
                "zone ripple" | "zone spin" | "zone drums" => !patterned.is_empty(),
                "zone rain" => patterned.iter().any(|l| l.grid || l.upright),
                "zone theater" => self.places(&patterned, false) >= 2 * THEATER as usize,
                "blacklight" => !glowing.is_empty(),
                "tornado" => rig.lights.iter().any(|l| !l.roll(true).is_empty()),
                "center out" => self.places(&every, false) >= HAS_MIDDLE,
                "chase" | "sparkle" => self.places(&every, false) > 2,
                "hits" => self.places(&every, false) > 1,
                _ => true,
            };
            if !possible {
                continue;
            }
            let used = match name {
                "center out" | "zone chase" | "pulse" | "chase" | "sparkle" | "hits" | "strobe"
                | "blacklight" | "tornado" | "zone spin" | "zone theater" | "zone drums" => &every,
                _ => &lit,
            };
            let mut look = Look::default();
            for light in used {
                turn_on(&mut look, light);
            }
            let paint = |look: &mut Look, groups: &[Vec<FixtureId>], turn: usize| {
                for (i, lights) in groups.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
                    look.presets.push(PresetUse {
                        preset: presets[(i + turn) % presets.len()],
                        fixtures: lights.iter().copied().collect(),
                    });
                }
            };
            let movers: Vec<&Light> = used.iter().filter(|l| l.reach.is_some()).copied().collect();
            let aim = |look: &mut Look, choose: &dyn Fn(&Positions) -> PresetId| {
                if let (Some(positions), false) = (positions, movers.is_empty()) {
                    look.presets.push(PresetUse {
                        preset: choose(positions),
                        fixtures: ids(&movers).into_iter().collect(),
                    });
                }
            };
            let split = self.split(&coloured, colours.len(), random);
            let split = match name {
                "zone rain" | "zone spin" | "zone theater" | "zone drums" => {
                    self.light_colours(&coloured, colours.len())
                }
                _ => split,
            };
            let across = random.pick(&[Travel::Across, Travel::Back]);
            let anywhere = random.pick(&[across, Travel::CenterOut, Travel::OutsideIn]);
            let swing = random.pick(&[Motion::Eight, Motion::Sides, Motion::Circle]);
            let mut title = name;
            let mut zoom = None;
            let mut more = Vec::new();
            // The patterns inside of lights leave the others to a slow or a hard beat.
            let others = |look: &mut Look, kind: EffectKind| {
                let zoned = |l: &&&Light| !patterned.iter().any(|zoned| zoned.id == l.id);
                let others: Vec<&Light> = used.iter().filter(zoned).copied().collect();
                if !others.is_empty() {
                    look.add_effect(self.effect(ids(&others), 0.0, 0.0, kind));
                }
            };
            match name {
                "wash" => {
                    paint(&mut look, &split, 0);
                    let fan = random.flip();
                    aim(&mut look, &|p| if fan { p.fan } else { p.cross });
                }
                "drift" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.forward);
                    let kind = colour_effect(colours, 0.0, 8.0);
                    self.over(&mut look, &mixing, false, anywhere, 180.0, &kind);
                    self.movement(&mut look, &movers, Motion::Circle, [30.0, 20.0], 32.0);
                }
                "breathe" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                    self.over(&mut look, &lit, false, anywhere, 180.0, &swell(0.3, 8.0));
                    let breath = [
                        (0.0, 0.3, Line::Smooth),
                        (0.5, 1.0, Line::Smooth),
                        (1.0, 0.3, Line::Linear),
                    ];
                    zoom = Some((breath, 180.0, 8.0));
                    self.movement(&mut look, &movers, Motion::Eight, [30.0, 15.0], 16.0);
                }
                "wave" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.forward);
                    self.over(&mut look, &lit, false, across, 360.0, &swell(0.05, 4.0));
                    self.movement(&mut look, &movers, swing, [60.0, 30.0], 8.0);
                }
                "center out" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                    let how = random.pick(&[Travel::CenterOut, Travel::OutsideIn]);
                    if how == Travel::OutsideIn {
                        title = "outside in";
                    }
                    self.over(&mut look, &every, false, how, 270.0, &hit(0.05, 2.0));
                    self.movement(&mut look, &movers, Motion::UpDown, [0.0, 30.0], 8.0);
                }
                "zone wave" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                    let mixing = zoned.iter().filter(|l| l.colour == Colour::Mixes);
                    let mixing: Vec<_> = mixing.flat_map(|l| l.zones.clone()).collect();
                    if several && !mixing.is_empty() {
                        self.colour_zones(&mut look, &mixing, anywhere, colours);
                    } else {
                        let kind = swell(0.05, 4.0);
                        look.add_effect(self.through_zones(zones.clone(), anywhere, kind));
                    }
                    let others: Vec<&Light> = lit.iter().filter(plain).copied().collect();
                    self.run(&mut look, travel(&others, across), 360.0, &swell(0.3, 4.0));
                    self.movement(&mut look, &movers, swing, [40.0, 20.0], 8.0);
                }
                "zone chase" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.cross);
                    self.chase_zones(&mut look, &zones, anywhere, 2.0);
                    let others: Vec<&Light> = every.iter().filter(plain).copied().collect();
                    if !others.is_empty() {
                        look.add_effect(self.effect(ids(&others), 0.0, 0.0, hit(0.05, 1.0)));
                    }
                    self.movement(&mut look, &movers, Motion::UpDown, [0.0, 40.0], 4.0);
                }
                "color chase" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.cross);
                    let along = self.along(&mixing, anywhere);
                    let longest = along.iter().map(|(_, _, length)| *length).max();
                    let halves = matches!(anywhere, Travel::CenterOut | Travel::OutsideIn);
                    let longest = longest.unwrap_or(1) * if halves { 2 } else { 1 };
                    // Twice around as soon as every colour still gets two lights next to each other.
                    let rounds = if longest >= 4 * colours.len() {
                        2.0
                    } else {
                        1.0
                    };
                    let kind = colour_effect(colours, 1.0, 0.0);
                    self.over(&mut look, &mixing, false, anywhere, 360.0 * rounds, &kind);
                    self.movement(&mut look, &movers, swing, [60.0, 30.0], 8.0);
                }
                "swap" => {
                    // Every step links to the same presets, one place further on.
                    for turn in 1..colours.len() {
                        let mut next = look.clone();
                        paint(&mut next, &split, turn);
                        aim(&mut next, &|p| if turn % 2 == 1 { p.cross } else { p.fan });
                        more.push(next);
                    }
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                }
                "pulse" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.forward);
                    look.add_effect(self.effect(ids(&every), 0.0, 0.0, hit(0.05, 1.0)));
                    // Lenses are slow, so they take a whole bar.
                    let punch = [
                        (0.0, 1.0, Line::Linear),
                        (0.7, 0.0, Line::Linear),
                        (1.0, 1.0, Line::Linear),
                    ];
                    zoom = Some((punch, 0.0, 4.0));
                    self.movement(&mut look, &movers, Motion::UpDown, [0.0, 50.0], 4.0);
                }
                "blacklight" => {
                    // Pure ultraviolet, with a little colour around it.
                    let glows = |id: &FixtureId| glowing.iter().any(|l| l.id == fixture_of(*id));
                    let mut colourful = split.clone();
                    for lights in &mut colourful {
                        lights.retain(|id| !glows(id));
                    }
                    paint(&mut look, &colourful, 0);
                    aim(&mut look, &|p| p.forward);
                    for light in &glowing {
                        let lamps = light.mode.defaults().into_keys();
                        let lamps = lamps.filter(|a| a.is_colour() || a.is_filter());
                        let values = look.values.entry(light.id).or_default();
                        // A closed filter keeps the colours of the other lamps back.
                        values.extend(lamps.map(|a| (a, if a.is_filter() { 1.0 } else { 0.0 })));
                        values.insert(Attribute::Uv, 1.0);
                    }
                    let dark = |l: &&Light| !glows(&l.id);
                    let whites = every.iter().copied().filter(|l| dark(l) && !l.has_colour());
                    light_up(&mut look, &whites.collect::<Vec<_>>(), 0.0);
                    let around: Vec<&Light> = coloured.iter().copied().filter(dark).collect();
                    if !around.is_empty() {
                        let kind = &quiet(0.05, 0.35, 16.0);
                        self.over(&mut look, &around, false, anywhere, 360.0, kind);
                    }
                    self.movement(&mut look, &movers, Motion::Circle, [30.0, 20.0], 32.0);
                }
                "tornado" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                    for light in every.iter().filter(|l| !l.is_partial()) {
                        let values = look.values.entry(light.id).or_default();
                        values.extend(light.roll(true));
                    }
                    self.over(&mut look, &every, false, across, 360.0, &hit(0.2, 2.0));
                    // The heads that turn by themselves only tilt, and the others circle with them.
                    self.movement(&mut look, &movers, Motion::Circle, [90.0, 40.0], 4.0);
                }
                "zone ripple" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                    let offset = random.pick(&[0.0, 0.25, 0.5]);
                    let mixes = |l: &&Light| l.colour == Colour::Mixes;
                    let (mixing, rest): (Vec<_>, Vec<_>) =
                        patterned.iter().copied().partition(mixes);
                    if several && !mixing.is_empty() {
                        let kind = colour_effect(colours, 0.0, 4.0 / colours.len() as f32);
                        self.inside(&mut look, &mixing, OUT, &kind, offset, false);
                        self.inside(&mut look, &rest, OUT, &hit(0.1, 2.0), offset, false);
                    } else {
                        self.inside(&mut look, &patterned, OUT, &hit(0.1, 2.0), offset, false);
                    }
                    others(&mut look, swell(0.3, 4.0));
                    self.movement(&mut look, &movers, swing, [40.0, 20.0], 8.0);
                }
                "zone rain" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.up);
                    let upright = |l: &&Light| l.grid || l.upright;
                    let (falling, flat): (Vec<_>, Vec<_>) =
                        patterned.iter().copied().partition(upright);
                    // Neighbours are far apart in the round, so that it does not look like a wave.
                    self.inside(&mut look, &falling, DOWN, &hit(0.0, 2.0), 0.382, false);
                    self.inside(&mut look, &flat, ANYWHERE, &hit(0.0, 4.0), 0.382, false);
                    others(&mut look, swell(0.2, 8.0));
                    self.movement(&mut look, &movers, Motion::Circle, [30.0, 20.0], 16.0);
                }
                "zone spin" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.cross);
                    let (round, flat): (Vec<_>, Vec<_>) =
                        patterned.iter().copied().partition(|l| l.grid);
                    let (along, upright): (Vec<_>, Vec<_>) =
                        flat.into_iter().partition(|l| !l.upright);
                    for (lights, pattern) in [(round, AROUND), (along, RIGHT), (upright, DOWN)] {
                        self.inside(&mut look, &lights, pattern, &hit(0.0, 2.0), 0.0, true);
                    }
                    others(&mut look, hit(0.05, 1.0));
                    self.movement(&mut look, &movers, Motion::Circle, [50.0, 30.0], 4.0);
                }
                "zone theater" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                    look.add_effect(self.theater(&patterned, across, 2.0));
                    others(&mut look, hit(0.05, 2.0));
                    self.movement(&mut look, &movers, Motion::Sides, [60.0, 0.0], 8.0);
                }
                "zone drums" => {
                    paint(&mut look, &split, 0);
                    let rings = self.rings(&patterned);
                    if several {
                        // The kick and the snare have a colour each.
                        let has_colour = |id: &FixtureId| {
                            coloured.iter().any(|light| light.id == fixture_of(*id))
                        };
                        let mut colourful = rings.clone();
                        for ring in &mut colourful {
                            ring.retain(has_colour);
                        }
                        paint(&mut look, &colourful, 0);
                    }
                    aim(&mut look, &|p| p.cross);
                    for (zones, kind) in rings.into_iter().zip(two_step(1.0)) {
                        look.add_effect(self.effect(zones, 0.0, 0.0, kind));
                    }
                    others(&mut look, two_step(1.0)[1].clone());
                    self.movement(&mut look, &movers, Motion::UpDown, [0.0, 40.0], 4.0);
                }
                "chase" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                    self.chase(&mut look, &every, false, anywhere, 2.0);
                    self.movement(&mut look, &movers, Motion::Circle, [50.0, 30.0], 4.0);
                }
                "sparkle" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.up);
                    self.sparkle(&mut look, &every, random, 2.0);
                    self.movement(&mut look, &movers, swing, [70.0, 40.0], 8.0);
                }
                "hits" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.cross);
                    for (half, start) in self.halves(&every, false).into_iter().zip([0.0, 180.0]) {
                        look.add_effect(self.effect(half, start, 0.0, blink(0.5, 2.0)));
                    }
                    self.movement(&mut look, &movers, Motion::Sides, [60.0, 0.0], 4.0);
                }
                _ => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.forward);
                    // The strobe channel of every model has other speeds, and together they would
                    // flash faster than the limit. The dimmers keep all lights in step.
                    let flashing = rig.only(|l| l.kind != Kind::Blinder);
                    let (flashing, glowing) = if flashing.is_empty() {
                        (every.clone(), Vec::new())
                    } else {
                        (flashing, rig.kind(Kind::Blinder))
                    };
                    light_up(&mut look, &glowing, 0.3);
                    turn_white(&mut look, &every);
                    look.add_effect(self.effect(
                        ids(&flashing),
                        0.0,
                        0.0,
                        flash(self.strobe_limit),
                    ));
                }
            }
            let timing = StepTiming {
                name: String::new(),
                fade: Time::Beats(if energy == Energy::Calm { 2.0 } else { 0.0 }),
                wait: Wait::Beats(if more.is_empty() { STAY } else { 4.0 }),
            };
            let steps = std::iter::once(look).chain(more);
            let mut steps: Vec<_> = steps.map(|look| (timing.clone(), look)).collect();
            self.dress(energy, &mut steps, random);
            if let Some((points, spread, beats)) = zoom {
                self.zoom_along(&mut steps[0].1, &points, spread, beats);
            }
            self.scene(
                format!("{folder} {title}"),
                &folder,
                Some(energy),
                None,
                steps,
            );
        }
    }

    /// Scenes for lasers alone. One that is there already is not added again.
    fn lasers(&mut self, lasers: &Lasers, seed: u32) {
        let old = &self.project.scenes;
        let folder = |scene: &&Shared<Scene>| scene.settings.folder == LASERS;
        for (name, shots) in lasers.looks(seed) {
            let same = |scene: &Scene| {
                let steps = scene.steps.iter().map(|step| &step.look.values);
                steps.eq(shots.iter().map(|(_, look)| &look.values))
            };
            let mut there = old.iter().filter(folder);
            if there.any(|scene| scene.settings.name.starts_with(name) && same(scene)) {
                continue;
            }
            let taken = |name: &str| {
                let mut there = old.iter().filter(folder);
                there.any(|scene| scene.settings.name == name)
            };
            self.scene(free_name(name, taken), LASERS, None, None, shots);
        }
    }

    /// Parts of a look, to play on top of any scene. They do not depend on the seed, so making more
    /// looks later does not add them again.
    fn loops(&mut self, strobe: bool) {
        let every: Vec<&Light> = self.rig.lights.iter().collect();
        let movers = self.rig.movers();
        let mut loops: Vec<(&str, Look)> = Vec::new();
        let mut add = |name, make: &dyn Fn(&mut Look)| {
            let mut look = Look::default();
            make(&mut look);
            loops.push((name, look));
        };
        add("Dimmer pulse", &|look| {
            look.add_effect(self.effect(ids(&every), 0.0, 0.0, hit(0.05, 1.0)));
        });
        if self.places(&every, true) > 2 {
            add("Dimmer wave", &|look| {
                self.over(look, &every, true, Travel::Across, 360.0, &swell(0.05, 4.0));
            });
            add("Dimmer chase", &|look| {
                self.chase(look, &every, true, Travel::Across, 2.0)
            });
            add("Dimmer sparkle", &|look| {
                self.sparkle(look, &every, &mut Random::new(0, LOOPS), 2.0);
            });
        }
        if self.places(&every, true) >= HAS_MIDDLE {
            add("Dimmer center out", &|look| {
                self.over(
                    look,
                    &every,
                    true,
                    Travel::CenterOut,
                    270.0,
                    &hit(0.05, 2.0),
                );
            });
        }
        let zoned = self.rig.zoned();
        let zones: Vec<FixtureId> = zoned.iter().flat_map(|l| l.zones.clone()).collect();
        if !zones.is_empty() {
            add("Zone chase", &|look| {
                self.chase_zones(look, &zones, Travel::Across, 2.0)
            });
        }
        let blinders = self.rig.kind(Kind::Blinder);
        if !blinders.is_empty() {
            add("Blinder hits", &|look| {
                look.add_effect(self.effect(ids(&blinders), 0.0, 0.0, hit(0.0, 4.0)));
            });
        }
        // Only the white parts, so that the colours next to them do what the scene below says.
        let barred = self
            .rig
            .only(|l| !l.zones.is_empty() && !l.white_zones.is_empty());
        let bars: Vec<FixtureId> = barred
            .iter()
            .flat_map(|l| l.white_zones.iter().map(|(id, _)| *id))
            .collect();
        let with_bars = |look: &mut Look, kind: EffectKind| {
            turn_white(look, &barred);
            for id in &bars {
                let values = look.values.entry(*id).or_default();
                values.insert(Attribute::Dimmer, 0.0);
            }
            look.add_effect(self.effect(bars.clone(), 0.0, 0.0, kind));
        };
        let bar_strobing = format!("White bars {} a second", self.strobe_limit);
        if !bars.is_empty() {
            add("White bars on the snare", &|look| {
                with_bars(look, two_step(1.0)[1].clone());
            });
            if strobe {
                add(&bar_strobing, &|look| {
                    with_bars(look, flash(self.strobe_limit));
                });
            }
        }
        // With its speed in the name, so that another limit gives another loop.
        let strobing = format!("Strobe {} a second", self.strobe_limit);
        if strobe {
            add(&strobing, &|look| {
                look.add_effect(self.effect(ids(&every), 0.0, 0.0, flash(self.strobe_limit)));
            });
        }
        if !movers.is_empty() {
            for (name, motion, size) in [
                ("Move in circles", Motion::Circle, [60.0, 40.0]),
                ("Move in eights", Motion::Eight, [70.0, 30.0]),
                ("Move side to side", Motion::Sides, [80.0, 0.0]),
                ("Move up and down", Motion::UpDown, [0.0, 50.0]),
            ] {
                add(name, &|look| {
                    self.movement(look, &movers, motion, size, 8.0)
                });
            }
        }
        for (name, look) in loops {
            let mut old = self.project.scenes.iter().map(|s| &s.settings);
            let taken = |name: &str| {
                let mut old = self.project.scenes.iter().map(|s| &s.settings);
                old.any(|s| s.folder == LOOPS && s.name == name)
            };
            if self.same_rig && old.any(|s| s.folder == LOOPS && s.name == name) {
                continue;
            }
            let timing = StepTiming {
                name: String::new(),
                fade: Time::Ms(0.0),
                wait: Wait::Beats(STAY),
            };
            let name = free_name(name, taken);
            self.scene(name, LOOPS, None, None, vec![(timing, look)]);
        }
    }
}

/// From calm to wild, as they appear in the scene list.
pub(crate) const RECIPES: [(&str, Energy); 31] = [
    ("wash", Energy::Calm),
    ("drift", Energy::Calm),
    ("breathe", Energy::Calm),
    ("blacklight", Energy::Calm),
    ("wave", Energy::Groove),
    ("center out", Energy::Groove),
    ("color chase", Energy::Groove),
    ("swap", Energy::Groove),
    ("zone wave", Energy::Groove),
    ("zone ripple", Energy::Groove),
    ("zone rain", Energy::Groove),
    ("build", Energy::Build),
    ("climb", Energy::Build),
    ("drop", Energy::Drop),
    ("slam", Energy::Drop),
    ("strobe chase", Energy::Drop),
    ("halftime", Energy::Drop),
    ("two-step", Energy::Peak),
    ("roller", Energy::Peak),
    ("fly out", Energy::Peak),
    ("can-can", Energy::Peak),
    ("pulse", Energy::Peak),
    ("chase", Energy::Peak),
    ("zone chase", Energy::Peak),
    ("zone spin", Energy::Peak),
    ("zone theater", Energy::Peak),
    ("zone drums", Energy::Peak),
    ("tornado", Energy::Peak),
    ("sparkle", Energy::Peak),
    ("hits", Energy::Peak),
    ("strobe", Energy::Strobe),
];
