//! Puts groups, presets, palettes and scenes together.

use crate::colours::{self, Rgb, Scheme};
use crate::drops::{light_up, Bank};
use crate::random::Random;
use crate::rig::{alternate, full, ids, lines, rows, Colour, Kind, LeftOut, Light, Rig};
use crate::travel::{
    blink, colours as colour_effect, flash, hit, mirror, spark, swell, travel, Motion, Run, Travel,
    HAS_MIDDLE,
};
use hertz_engine::NewLooks;
use hertz_model::{
    next_id, Attribute, Effect, EffectKind, FixtureId, Group, GroupId, Look, Palette, Phase,
    Preset, PresetId, PresetKind, PresetUse, Project, Scene, SceneId, SceneSettings, Step,
    StepTiming, Time, Values, Wait,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

/// The folder of the groups, and the one for loops that go on top of any look.
pub const GROUPS: &str = "Auto groups";
pub const LOOPS: &str = "Loops";
const ALL: &str = "All lights";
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
    /// Flashes per second. Every strobe is this fast, and nothing flashes faster at any tempo.
    pub strobe_limit: f32,
}

/// The lowest one still allows a pulse on every beat.
const STROBE_LIMITS: RangeInclusive<f32> = 3.0..=15.0;

/// One new scene, for the list in the interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    pub scene: SceneId,
    pub name: String,
    pub folder: String,
    /// Empty for the loops, which only change part of a look.
    pub energy: Option<Energy>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Script {
    pub looks: NewLooks,
    pub made: Vec<Made>,
    pub left_out: Vec<LeftOut>,
}

/// Makes looks without changing the show. Everything has numbers that are free in `project`.
pub fn script(project: &Project, choices: &Choices) -> Result<Script, String> {
    let rig = Rig::new(project, &choices.fixtures);
    if rig.lights.is_empty() {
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
    maker.groups();
    let positions = maker.positions();
    if rig.coloured().is_empty() {
        // Colours make no difference to these lights.
        let white = Scheme {
            name: "White light".into(),
            colours: vec![[1.0; 3]],
        };
        if !choices.schemes.is_empty() {
            maker.bank(&white, &positions, choices);
        }
    } else {
        for scheme in &choices.schemes {
            maker.palette(scheme);
            maker.bank(scheme, &positions, choices);
        }
    }
    if choices.loops {
        maker.loops(choices.energies.contains(&Energy::Strobe));
    }
    let mut script = maker.out;
    if script.made.is_empty() {
        script.looks = NewLooks::default();
    }
    script.left_out.clone_from(&rig.left_out);
    Ok(script)
}

pub(crate) struct Maker<'a> {
    project: &'a Project,
    pub rig: &'a Rig<'a>,
    pub strobe_limit: f32,
    /// The lights and their order are the same as the last time, so earlier results still fit.
    same_rig: bool,
    /// Every group that effects can follow, by its lights.
    by_lights: BTreeMap<Vec<FixtureId>, GroupId>,
    first_page: u32,
    out: Script,
}

pub(crate) struct Positions {
    pub forward: PresetId,
    pub fan: PresetId,
    pub cross: PresetId,
    pub up: PresetId,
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
            same_rig: false,
            by_lights: by_lights.map(|g| (g.fixtures.clone(), g.id)).collect(),
            first_page: project
                .presets
                .iter()
                .map(|p| p.page + 1)
                .max()
                .unwrap_or(0),
            out: Script::default(),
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
        let whites = self.rig.only(|l| !l.has_colour() && l.reach.is_none());
        self.group("White lights", &whites);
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
        if fixtures.len() < 2 || self.by_lights.contains_key(&fixtures) {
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
    fn positions(&mut self) -> Option<Positions> {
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
            if self.same_rig {
                // Keeps what the user changed about the position.
                let old = self.project.presets.iter();
                let mut old = old.filter(|p| matches!(p.kind, PresetKind::Values { .. }));
                if let Some(preset) = old.find(|p| p.name == name) {
                    return preset.id;
                }
            }
            let values = |light: &Light| {
                let [pan, tilt] = light.turn(aim(light));
                Values::from([
                    (Attribute::Pan, (0.5 + pan).clamp(0.0, 1.0)),
                    (Attribute::Tilt, (0.5 + tilt).clamp(0.0, 1.0)),
                ])
            };
            let own: BTreeMap<_, _> = movers.iter().map(|l| (l.id, values(l))).collect();
            // For moving lights added later.
            let values = values(movers[movers.len() / 2]);
            self.preset(name, PresetKind::Values { values, own })
        };
        Some(Positions {
            forward: make("Forward", &|_| [0.0, LEAN]),
            fan: make("Fan out", &|light| [side(light) * FAN, LEAN]),
            cross: make("Cross", &|light| [-side(light) * FAN, LEAN]),
            up: make("Straight up", &|_| [0.0, 0.0]),
        })
    }

    fn colour(&mut self, colour: Rgb) -> PresetId {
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
        if old
            .iter()
            .chain(palettes.iter())
            .any(|p| p.colours == scheme.colours)
        {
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
        Effect {
            id: 0,
            groups: group.into_iter().copied().collect(),
            fixtures: if group.is_some() { vec![] } else { fixtures },
            zones: false,
            pattern: Default::default(),
            phase: Phase {
                start: start.rem_euclid(360.0),
                spread,
            },
            beat_master: None,
            speed_master: None,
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
    pub fn chase(&self, look: &mut Look, lights: &[&Light], how: Travel, beats: f32) {
        for run in travel(lights, how) {
            let part = (if run.length > 6 { 2.0 } else { 1.0 }) / run.length.max(2) as f32;
            self.run(look, vec![run], 360.0, &blink(part, beats));
        }
    }

    pub fn sparkle(&self, look: &mut Look, lights: &[&Light], random: &mut Random, beats: f32) {
        let mut mixed = ids(lights);
        random.shuffle(&mut mixed);
        look.add_effect(self.effect(mixed, 0.0, 360.0, spark(0.25, beats)));
    }

    pub fn movement(
        &self,
        look: &mut Look,
        movers: &[&Light],
        motion: Motion,
        degrees: [f32; 2],
        beats: f32,
    ) {
        // The same angle is another part of the range on another model.
        let mut models: Vec<([f32; 2], Vec<&Light>)> = Vec::new();
        for light in movers {
            let size = light.turn(degrees);
            match models.iter_mut().find(|(other, _)| *other == size) {
                Some((_, lights)) => lights.push(light),
                None => models.push((size, vec![light])),
            }
        }
        for (size, lights) in models {
            let kind = motion.kind(size, beats);
            if motion.mirrors() {
                for line in lines(&lights) {
                    for run in mirror(&line, false) {
                        let (start, spread) = run.phase(90.0);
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
                let (how, spread) = match motion {
                    Motion::UpDown => (Travel::CenterOut, 180.0),
                    _ => (Travel::Across, 360.0),
                };
                self.run(look, travel(&lights, how), spread, &kind);
            }
        }
    }

    /// Gives every light one of `count` colours, in a pattern that follows the stage.
    fn split(
        &self,
        lights: &[&'a Light<'a>],
        count: usize,
        random: &mut Random,
    ) -> Vec<Vec<&'a Light<'a>>> {
        #[derive(Clone, Copy)]
        enum Pattern {
            Same,
            Kinds,
            EveryOther,
            Middle,
            Rows,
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
        }
        if patterns.is_empty() {
            patterns.push(Pattern::Same);
        }
        let mut result = vec![Vec::new(); count];
        match random.pick(&patterns) {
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
        result
    }

    // Scenes.

    fn scene(
        &mut self,
        name: String,
        folder: &str,
        energy: Option<Energy>,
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
            restart_effects: matches!(energy, Some(Energy::Build | Energy::Drop)),
            folder: folder.into(),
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
        });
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
        let folder = free_name(&scheme.name, |name| name == LOOPS || taken(name));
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
        let hits = [Energy::Build, Energy::Drop];
        let white = !coloured.is_empty() && hits.iter().any(|e| choices.energies.contains(e));
        let white = white.then(|| self.colour([1.0; 3]));

        for (name, energy) in RECIPES {
            if !choices.energies.contains(&energy) {
                continue;
            }
            let random = &mut Random::new(choices.seed, &format!("{}/{name}", scheme.name));
            if hits.contains(&energy) {
                let bank = Bank {
                    maker: self,
                    split: self.split(&coloured, colours.len(), random),
                    colours: &presets,
                    white,
                    positions: positions.as_ref(),
                };
                if let Some(shots) = bank.shots(name, random) {
                    let name = format!("{folder} {name}");
                    self.scene(name, &folder, Some(energy), shots);
                }
                continue;
            }
            let several = colours.len() > 1;
            let possible = match name {
                "drift" => several && !mixing.is_empty(),
                "color chase" => several && mixing.len() > 1,
                "swap" => several && coloured.len() > 1,
                "wave" => lit.len() > 2,
                "center out" => every.len() >= HAS_MIDDLE,
                "chase" | "sparkle" => every.len() > 2,
                "hits" => every.len() > 1,
                _ => true,
            };
            if !possible {
                continue;
            }
            let used = match name {
                "center out" | "pulse" | "chase" | "sparkle" | "hits" | "strobe" => &every,
                _ => &lit,
            };
            let mut look = Look::default();
            for light in used {
                look.values.insert(light.id, full(light));
            }
            let paint = |look: &mut Look, groups: &[Vec<&Light>], turn: usize| {
                for (i, lights) in groups.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
                    look.presets.push(PresetUse {
                        preset: presets[(i + turn) % presets.len()],
                        fixtures: ids(lights).into_iter().collect(),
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
            let across = random.pick(&[Travel::Across, Travel::Back]);
            let anywhere = random.pick(&[across, Travel::CenterOut, Travel::OutsideIn]);
            let swing = random.pick(&[Motion::Eight, Motion::Sides, Motion::Circle]);
            let mut title = name;
            let mut more = Vec::new();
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
                    self.run(&mut look, travel(&mixing, anywhere), 180.0, &kind);
                    self.movement(&mut look, &movers, Motion::Circle, [30.0, 20.0], 32.0);
                }
                "breathe" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                    self.run(&mut look, travel(&lit, anywhere), 180.0, &swell(0.3, 8.0));
                    self.movement(&mut look, &movers, Motion::Eight, [30.0, 15.0], 16.0);
                }
                "wave" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.forward);
                    self.run(&mut look, travel(&lit, across), 360.0, &swell(0.05, 4.0));
                    self.movement(&mut look, &movers, swing, [60.0, 30.0], 8.0);
                }
                "center out" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                    let how = random.pick(&[Travel::CenterOut, Travel::OutsideIn]);
                    if how == Travel::OutsideIn {
                        title = "outside in";
                    }
                    self.run(&mut look, travel(&every, how), 270.0, &hit(0.05, 2.0));
                    self.movement(&mut look, &movers, Motion::UpDown, [0.0, 30.0], 8.0);
                }
                "color chase" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.cross);
                    let longest = lines(&mixing).iter().map(Vec::len).max().unwrap_or(1);
                    // Twice around as soon as every colour still gets two lights next to each other.
                    let rounds = if longest >= 4 * colours.len() {
                        2.0
                    } else {
                        1.0
                    };
                    let kind = colour_effect(colours, 1.0, 0.0);
                    self.run(&mut look, travel(&mixing, anywhere), 360.0 * rounds, &kind);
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
                    self.movement(&mut look, &movers, Motion::UpDown, [0.0, 50.0], 4.0);
                }
                "chase" => {
                    paint(&mut look, &split, 0);
                    aim(&mut look, &|p| p.fan);
                    self.chase(&mut look, &every, anywhere, 2.0);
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
                    for (half, start) in alternate(&every).iter().zip([0.0, 180.0]) {
                        look.add_effect(self.effect(ids(half), start, 0.0, blink(0.5, 2.0)));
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
            let steps = steps.map(|look| (timing.clone(), look)).collect();
            self.scene(format!("{folder} {title}"), &folder, Some(energy), steps);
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
        if every.len() > 2 {
            add("Dimmer wave", &|look| {
                self.run(
                    look,
                    travel(&every, Travel::Across),
                    360.0,
                    &swell(0.05, 4.0),
                );
            });
            add("Dimmer chase", &|look| {
                self.chase(look, &every, Travel::Across, 2.0)
            });
            add("Dimmer sparkle", &|look| {
                self.sparkle(look, &every, &mut Random::new(0, LOOPS), 2.0);
            });
        }
        if every.len() >= HAS_MIDDLE {
            add("Dimmer center out", &|look| {
                self.run(
                    look,
                    travel(&every, Travel::CenterOut),
                    270.0,
                    &hit(0.05, 2.0),
                );
            });
        }
        let blinders = self.rig.kind(Kind::Blinder);
        if !blinders.is_empty() {
            add("Blinder hits", &|look| {
                look.add_effect(self.effect(ids(&blinders), 0.0, 0.0, hit(0.0, 4.0)));
            });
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
            self.scene(name, LOOPS, None, vec![(timing, look)]);
        }
    }
}

/// From calm to wild, as they appear in the scene list.
pub(crate) const RECIPES: [(&str, Energy); 17] = [
    ("wash", Energy::Calm),
    ("drift", Energy::Calm),
    ("breathe", Energy::Calm),
    ("wave", Energy::Groove),
    ("center out", Energy::Groove),
    ("color chase", Energy::Groove),
    ("swap", Energy::Groove),
    ("build", Energy::Build),
    ("climb", Energy::Build),
    ("drop", Energy::Drop),
    ("slam", Energy::Drop),
    ("strobe chase", Energy::Drop),
    ("pulse", Energy::Peak),
    ("chase", Energy::Peak),
    ("sparkle", Energy::Peak),
    ("hits", Energy::Peak),
    ("strobe", Energy::Strobe),
];
