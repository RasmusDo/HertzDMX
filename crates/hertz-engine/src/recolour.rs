//! Shows scenes in the colours of the palette that is on. The scenes keep their own colours, so
//! every scene works with every palette, and looks as it was made when none is on.

use crate::effects::{cast_size, Known, Masters};
use crate::layers::{render_look, Frame, Rgb};
use hertz_model::{
    fixture_of, zone_of, Attribute, Effect, EffectKind, Look, Mode, Palette, PresetId, PresetKind,
    Project, Scene, SceneId, Shared, Values,
};
use std::cell::LazyCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// Below this a colour is off, and has nothing that could change.
const DARK: f32 = 0.02;
/// With this much of every part, a colour counts as white. Warm white is just that.
const PALE: f32 = 0.4;
/// Colours that are closer than this are the same one, such as red on two kinds of lights.
const SAME: f32 = 0.02;
/// A colour that is further than this from every colour of the scene stays as it is.
const NEAR: f32 = 0.12;

fn distance(a: Rgb, b: Rgb) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum()
}

/// The colour with its strongest part at full, and how bright it was. Dark and bright versions of a
/// colour are then the same one.
fn pure(colour: Rgb) -> Option<(Rgb, f32)> {
    let level = colour.into_iter().fold(0.0, f32::max);
    (level >= DARK).then(|| (colour.map(|part| part / level), level))
}

/// Which colours turn into which.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Swaps(Vec<(Rgb, Rgb)>);

impl Swaps {
    /// The first colour becomes the first one of the palette, and so on. A palette with fewer
    /// colours starts over.
    fn new(colours: &[Rgb], palette: &Palette) -> Self {
        let colours = colours.iter().filter_map(|colour| Some(pure(*colour)?.0));
        Self(
            colours
                .zip(palette.colours.iter().copied().cycle())
                .collect(),
        )
    }

    pub fn pairs(&self) -> &[(Rgb, Rgb)] {
        &self.0
    }

    /// The new colour, as bright as the old one. `None` leaves it alone.
    pub fn swap(&self, colour: Rgb) -> Option<Rgb> {
        let (pure, level) = pure(colour)?;
        let far = |(from, _): &(Rgb, Rgb)| distance(*from, pure);
        let closest = self.0.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
        (far(closest) <= NEAR).then(|| closest.1.map(|part| part * level))
    }
}

/// What a wheel of a light can show, as the value for the wheel and the colour.
fn wheel(mode: &Mode, attribute: Attribute) -> impl Iterator<Item = (f32, Rgb)> + '_ {
    let channel = mode.channels.iter();
    let mut channel = channel.filter(move |c| c.attribute == attribute && c.fine == 0);
    let ranges = channel.next().map_or(&[][..], |c| &c.ranges);
    ranges
        .iter()
        .filter(|r| r.colours.len() == 1)
        .map(move |range| {
            let value = (f32::from(range.from) + f32::from(range.to)) / 2.0 / 255.0;
            (value, mode.colour(&[(attribute, value)].into()))
        })
}

/// Where to turn a wheel for the slot that is closest to a colour.
pub fn closest_slot(mode: &Mode, attribute: Attribute, colour: Rgb) -> Option<f32> {
    let wanted = pure(colour)?.0;
    let far = |slot: &(f32, Rgb)| distance(slot.1, wanted);
    let closest = wheel(mode, attribute).min_by(|a, b| far(a).total_cmp(&far(b)));
    closest.map(|(value, _)| value)
}

pub fn shows_colour(attribute: Attribute) -> bool {
    attribute.is_colour()
        || attribute.is_filter()
        || matches!(attribute, Attribute::ColourWheel | Attribute::ColourWheel2)
}

/// The colour that these values ask for by themselves, whatever the light shows below them.
pub fn colour_of(mode: &Mode, zone: Option<u16>, values: &Values) -> Option<Rgb> {
    let colours = values.iter().filter(|(a, _)| shows_colour(**a));
    let values: Values = colours.map(|(a, value)| (*a, *value)).collect();
    let pixel = zone.and_then(|zone| zone.checked_sub(1));
    (!values.is_empty()).then(|| mode.colour_in(pixel, &values))
}

/// A colour in a scene.
struct Used {
    colour: Rgb,
    lights: usize,
    /// The steps that have it.
    steps: BTreeSet<usize>,
}

/// The colours that a palette replaces in a scene that does not say so itself.
#[derive(Default)]
struct Found {
    used: Vec<Used>,
    step: usize,
}

impl Found {
    fn add(&mut self, colour: Rgb, lights: usize) {
        let Some((colour, _)) = pure(colour) else {
            return;
        };
        if lights == 0 || colour.into_iter().fold(1.0, f32::min) >= PALE {
            return;
        }
        let mut known = self.used.iter_mut();
        match known.find(|used| distance(used.colour, colour) < SAME) {
            Some(used) => {
                used.lights += lights;
                used.steps.insert(self.step);
            }
            None => self.used.push(Used {
                colour,
                lights,
                steps: [self.step].into(),
            }),
        }
    }

    /// Adds the next step.
    fn add_look(&mut self, look: &Look, project: &Project, resting: &Frame) {
        self.step += 1;
        let clocks = Default::default();
        let origin = Default::default();
        let still = Look {
            effects: Vec::new(),
            ..look.clone()
        };
        let no_swaps = |_| None;
        let fixed = render_look(
            &still,
            resting,
            Known {
                project,
                casts: &Default::default(),
            },
            &clocks,
            Masters::default(),
            |_| &origin,
            no_swaps,
        );
        for (id, values) in &fixed {
            let mode = project.fixture(fixture_of(*id));
            let mode = mode.and_then(|fixture| project.mode_of(fixture));
            if let Some(colour) = mode.and_then(|mode| colour_of(mode, zone_of(*id), values)) {
                self.add(colour, 1);
            }
        }
        let presets = look.presets.iter().filter_map(|used| {
            let PresetKind::Look { look } = &project.preset(used.preset)?.kind else {
                return None;
            };
            Some(&look.effects)
        });
        for effect in presets.flatten().chain(&look.effects) {
            self.add_effect(effect, project);
        }
    }

    fn add_effect(&mut self, effect: &Effect, project: &Project) {
        if let EffectKind::Colour { colours, .. } = &effect.kind {
            let lights = cast_size(effect, project);
            for colour in colours {
                self.add(*colour, lights);
            }
        }
    }

    /// The colour of most lights becomes the main one. When the palette has fewer colours than the
    /// scene, those that are on together still become different ones where they can.
    fn swaps(mut self, palette: &Palette) -> Swaps {
        self.used.sort_by_key(|used| Reverse(used.lights));
        let mut taken: Vec<(usize, Used)> = Vec::new();
        for used in self.used {
            let clash = |i: usize| {
                let same = || taken.iter().filter(|(other, _)| *other == i);
                let together = same().map(|(_, other)| other.steps.intersection(&used.steps));
                (together.map(Iterator::count).sum::<usize>(), same().count())
            };
            if let Some(i) = (0..palette.colours.len()).min_by_key(|i| clash(*i)) {
                taken.push((i, used));
            }
        }
        let taken = taken.into_iter();
        Swaps(
            taken
                .map(|(i, used)| (used.colour, palette.colours[i]))
                .collect(),
        )
    }
}

/// Everything that decides which colours a scene has, besides the scene itself.
type Base = (
    Palette,
    Vec<hertz_model::FixtureProfile>,
    Vec<hertz_model::Fixture>,
    Vec<Shared<hertz_model::Preset>>,
);

/// The palette that is on, with what it does to each scene and look preset.
pub struct Recolour {
    base: Base,
    scenes: BTreeMap<SceneId, (Shared<Scene>, Swaps)>,
    presets: BTreeMap<PresetId, Swaps>,
}

impl Recolour {
    /// Keeps what `old` found for scenes that are still the same, because this runs with every edit.
    pub fn new(
        project: &Project,
        palette: &Palette,
        resting: impl Fn() -> Frame,
        old: Option<Self>,
    ) -> Self {
        // Often nothing has to be looked up.
        let resting = LazyCell::new(resting);
        let same = old.filter(|old| {
            old.base.0 == *palette
                && old.base.1 == project.profiles
                && old.base.2 == project.fixtures
                && old.base.3 == project.presets
        });
        let mut new = same.unwrap_or_else(|| {
            let looks = project.presets.iter().filter_map(|preset| {
                let PresetKind::Look { look } = &preset.kind else {
                    return None;
                };
                let mut found = Found::default();
                found.add_look(look, project, &resting);
                Some((preset.id, found.swaps(palette)))
            });
            Self {
                presets: looks.collect(),
                scenes: BTreeMap::new(),
                base: (
                    palette.clone(),
                    project.profiles.clone(),
                    project.fixtures.clone(),
                    project.presets.clone(),
                ),
            }
        });
        let mut known = std::mem::take(&mut new.scenes);
        for scene in &project.scenes {
            let same = known.remove(&scene.id).filter(|(old, _)| old == scene);
            let found = same.unwrap_or_else(|| {
                if let Some(colours) = &scene.settings.colours {
                    return (scene.clone(), Swaps::new(colours, palette));
                }
                let mut found = Found::default();
                for step in &scene.steps {
                    found.add_look(&step.look, project, &resting);
                }
                (scene.clone(), found.swaps(palette))
            });
            new.scenes.insert(scene.id, found);
        }
        new
    }

    pub fn palette(&self) -> &Palette {
        &self.base.0
    }

    pub fn of_scene(&self, id: SceneId) -> Option<&Swaps> {
        self.scenes.get(&id).map(|(_, swaps)| swaps)
    }

    /// For a look preset that is on by hand. Single colours that were set by hand always stay.
    pub fn of_preset(&self, id: PresetId) -> Option<&Swaps> {
        self.presets.get(&id)
    }

    pub fn scenes(&self) -> impl Iterator<Item = (SceneId, &Swaps)> {
        self.scenes.iter().map(|(id, (_, swaps))| (*id, swaps))
    }
}
