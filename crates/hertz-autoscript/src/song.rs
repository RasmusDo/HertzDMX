//! Places looks along the music on a timeline.

use crate::drops;
use crate::parts::{below, compare, split, Below, Power, SHORT};
use crate::random::Random;
use crate::script::{Energy, Made, RECIPES};
use hertz_engine::NewLane;
use hertz_model::{Automation, Clip, ClipContent, MediaId, Project, SceneId, Timeline, TimelineId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

const BEATS_PER_BAR: f64 = 4.0;
/// How far below the loudest bars a part can be, in decibels.
const PEAK: f64 = 2.0;
const GROOVE: f64 = 7.5;
/// In a peak with more looks than this, every other look is quieter. A peak that never rests wears
/// off, and some songs are equally loud from start to end.
const LONG_PEAK: usize = 4;
/// A bar this many decibels below the loud ones has no height in the interface.
const QUIET: f64 = 16.0;
/// Sounds this close together go on without a break.
const TOUCHING_MS: f64 = 0.5;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Song {
    pub timeline: TimelineId,
    /// How many bars a look stays on.
    pub bars: usize,
    /// Uses the looks that were added to the show before, with every change the user made, instead
    /// of new ones.
    pub in_show: bool,
    /// What the user chose for a part, by its place in the song, instead of what Hertz heard.
    pub energies: BTreeMap<usize, Energy>,
}

/// A stretch of the song that sounds the same throughout.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub start_ms: f64,
    pub end_ms: f64,
    pub energy: Energy,
    /// How loud each bar is, from 0.0 to 1.0.
    pub levels: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Placed {
    pub start_ms: f64,
    pub end_ms: f64,
    /// Where in the look it starts, when there is no room for all of it.
    pub offset_ms: f64,
    pub scene: SceneId,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Along {
    pub parts: Vec<Part>,
    /// In order and without gaps, except where the music has one.
    pub clips: Vec<Placed>,
}

impl Along {
    pub fn lane(&self, timeline: TimelineId) -> NewLane {
        let clip = |placed: &Placed| Clip {
            id: 0,
            lane: 0,
            start_ms: placed.start_ms,
            length_ms: placed.end_ms - placed.start_ms,
            offset_ms: placed.offset_ms,
            content: ClipContent::Scene {
                scene: placed.scene,
                timing: Vec::new(),
                opacity: Automation::default(),
                speed: Automation::default(),
            },
        };
        NewLane {
            timeline,
            name: "Autoscript".into(),
            clips: self.clips.iter().map(clip).collect(),
        }
    }
}

/// The looks in the show that autoscripting made. They are found by their names, so a look that the
/// user renamed is left out.
pub fn in_show(project: &Project) -> Vec<Made> {
    let scenes = project.scenes.iter();
    let scenes = scenes.filter(|scene| !scene.settings.folder.is_empty());
    let made = scenes.filter_map(|scene| {
        let settings = &scene.settings;
        let title = settings.name.strip_prefix(&settings.folder)?;
        let title = title.strip_prefix(' ')?;
        let (_, energy) = RECIPES.iter().find(|(name, _)| {
            // It is the same recipe in the other direction.
            *name == title || (*name == "center out" && title == "outside in")
        })?;
        Some(Made {
            scene: scene.id,
            name: settings.name.clone(),
            folder: settings.folder.clone(),
            energy: Some(*energy),
            function: None,
        })
    });
    made.collect()
}

/// Chooses looks for every part of the music on a timeline and changes them on the first beat of a
/// bar. `hear` measures a sound between two times.
pub fn along(
    project: &Project,
    looks: &[Made],
    seed: u32,
    song: &Song,
    hear: impl Fn(&MediaId, f64, f64) -> Power,
) -> Result<Along, String> {
    let timeline = project.timeline(song.timeline);
    let timeline = timeline.ok_or("That timeline is no longer in the project.")?;
    let looks = Looks::new(looks, seed)?;
    let stretches: Vec<Vec<f64>> = stretches(timeline)
        .into_iter()
        .map(|stretch| edges(timeline, stretch))
        .collect();
    let powers = |edges: &Vec<f64>| -> Vec<Power> {
        let bars = edges.windows(2);
        bars.map(|bar| power(timeline, bar[0], bar[1], &hear))
            .collect()
    };
    let powers: Vec<Power> = stretches.iter().flat_map(powers).collect();
    if powers.is_empty() {
        return Err("Add a sound file to this timeline first.".into());
    }
    let levels = compare(&powers).ok_or("There is nothing to hear on this timeline.")?;

    let mut result = Along {
        parts: Vec::new(),
        clips: Vec::new(),
    };
    let mut place = Place {
        looks,
        next: BTreeMap::new(),
        every: song.bars.max(1),
    };
    let mut rest = &levels[..];
    for edges in &stretches {
        let (bars, later) = rest.split_at(edges.len() - 1);
        rest = later;
        let ranges = heard(bars);
        let first = result.parts.len();
        for (i, (range, heard)) in ranges.iter().enumerate() {
            let chosen = song.energies.get(&(first + i)).copied();
            let level = |[all, _]: &Below| (1.0 - all / QUIET).max(0.0) as f32;
            result.parts.push(Part {
                start_ms: edges[range.start],
                end_ms: edges[range.end],
                energy: chosen.unwrap_or(*heard),
                levels: bars[range.clone()].iter().map(level).collect(),
            });
        }
        for (i, (range, _)) in ranges.iter().enumerate() {
            let number = first + i;
            let energy = result.parts[number].energy;
            let next = result.parts.get(number + 1).map(|part| part.energy);
            let before = number.checked_sub(1).filter(|before| *before >= first);
            let before = before.map(|before| result.parts[before].energy);
            let rises = energy != Energy::Peak && next == Some(Energy::Peak);
            let drops = energy == Energy::Peak && before.is_some_and(|e| e != Energy::Peak);
            let lead_in = if rises {
                place.lead_in(number, range.len())
            } else {
                None
            };
            let end = range.end - lead_in.map_or(0, |(bars, _)| bars);
            let mut chosen = place.part(number, energy, range.start..end);
            let drop = drops.then(|| place.special(number, Energy::Drop)).flatten();
            if let Some(scene) = drop {
                // The first look comes after the drop, unless there is hardly any time left for it.
                let after = range.start + drops::BARS;
                let left = range.end.saturating_sub(after);
                let first = chosen
                    .iter()
                    .rposition(|(bar, _)| *bar <= after)
                    .unwrap_or(0);
                chosen.drain(..first);
                chosen[0].0 = after;
                if left < SHORT {
                    chosen.clear();
                }
                chosen.insert(0, (range.start, scene));
            }
            chosen.extend(lead_in.map(|(_, scene)| (end, scene)));
            let bar_ms = BEATS_PER_BAR * 60_000.0 / f64::from(timeline.settings.bpm);
            for (bar, scene) in chosen {
                // A build-up with little time only shows its end, right before the drop.
                let skipped = match lead_in {
                    Some((bars, build)) if build == scene && bar == end && bars < drops::BARS => {
                        drops::BARS - bars
                    }
                    _ => 0,
                };
                // The same look again simply stays on.
                if let Some(last) = result.clips.last_mut() {
                    last.end_ms = last.end_ms.min(edges[bar]);
                    if last.scene == scene && last.end_ms >= edges[bar] {
                        last.end_ms = edges[range.end];
                        continue;
                    }
                }
                result.clips.push(Placed {
                    start_ms: edges[bar],
                    end_ms: edges[range.end],
                    offset_ms: skipped as f64 * bar_ms,
                    scene,
                });
            }
        }
    }
    Ok(result)
}

/// The parts of the music and how much energy each has.
fn heard(bars: &[Below]) -> Vec<(Range<usize>, Energy)> {
    let mut parts: Vec<(Range<usize>, Energy)> = Vec::new();
    for range in split(bars) {
        let energy = match below(&bars[range.clone()]) {
            below if below <= PEAK => Energy::Peak,
            below if below <= GROOVE => Energy::Groove,
            _ => Energy::Calm,
        };
        match parts.last_mut() {
            // A song that fades out is not worth a new look for every bar.
            Some((last, same)) if *same == energy && last.len().min(range.len()) < SHORT => {
                last.end = range.end;
            }
            _ => parts.push((range, energy)),
        }
    }
    parts
}

/// Where there is music without a break, in milliseconds.
fn stretches(timeline: &Timeline) -> Vec<Range<f64>> {
    let clips = timeline.clips.iter();
    let clips = clips.filter(|c| c.media().is_some() && !timeline.is_muted(c.lane));
    let mut sounds: Vec<_> = clips.map(|c| c.start_ms..c.end_ms()).collect();
    sounds.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut joined: Vec<Range<f64>> = Vec::new();
    for sound in sounds {
        match joined.last_mut() {
            Some(last) if sound.start <= last.end + TOUCHING_MS => {
                last.end = last.end.max(sound.end);
            }
            _ => joined.push(sound),
        }
    }
    joined
}

/// The start of every bar in a stretch, and its end. What is left at either side is a bar of its
/// own when it is long enough, and otherwise belongs to the bar next to it.
fn edges(timeline: &Timeline, stretch: Range<f64>) -> Vec<f64> {
    let bar = BEATS_PER_BAR * 60_000.0 / f64::from(timeline.settings.bpm);
    let first = timeline.settings.first_beat_ms;
    let number = |ms: f64| (ms - first) / bar;
    let from = (number(stretch.start) + 0.5).ceil() as i64;
    let to = (number(stretch.end) - 0.5).floor() as i64;
    let mut edges = vec![stretch.start];
    edges.extend((from..=to).map(|i| first + i as f64 * bar));
    edges.push(stretch.end);
    edges
}

/// How loud everything on the timeline is together.
fn power(
    timeline: &Timeline,
    from_ms: f64,
    to_ms: f64,
    hear: &impl Fn(&MediaId, f64, f64) -> Power,
) -> Power {
    let mut sum = [0.0; 2];
    for clip in &timeline.clips {
        let (from, to) = (from_ms.max(clip.start_ms), to_ms.min(clip.end_ms()));
        let ClipContent::Audio { media, volume } = &clip.content else {
            continue;
        };
        if from >= to || timeline.is_muted(clip.lane) {
            continue;
        }
        let (from, to) = (clip.content_ms(from), clip.content_ms(to));
        let volume = volume.at((from + to) / 2.0).powi(2);
        let share = ((to - from) / (to_ms - from_ms)) as f32;
        let heard = hear(media, from, to);
        sum = [0, 1].map(|i| sum[i] + heard[i] * volume * share);
    }
    sum
}

/// The looks to choose from, in a random order.
struct Looks {
    /// One for each colour scheme.
    folders: Vec<BTreeMap<Energy, Vec<SceneId>>>,
}

impl Looks {
    fn new(looks: &[Made], seed: u32) -> Result<Self, String> {
        let names: BTreeSet<_> = looks.iter().map(|look| &look.folder).collect();
        let folder = |name: &String| {
            let mut folder: BTreeMap<Energy, Vec<SceneId>> = BTreeMap::new();
            for look in looks.iter().filter(|look| look.folder == *name) {
                if let Some(energy) = look.energy {
                    folder.entry(energy).or_default().push(look.scene);
                }
            }
            for (energy, scenes) in &mut folder {
                Random::new(seed, &format!("{name}/{energy:?}")).shuffle(scenes);
            }
            folder
        };
        let mut folders: Vec<_> = names.into_iter().map(folder).collect();
        let lasting =
            |energy: &Energy| matches!(energy, Energy::Calm | Energy::Groove | Energy::Peak);
        folders.retain(|folder| folder.keys().any(lasting));
        if folders.is_empty() {
            return Err("Choose calm, groove or peak looks to place along the music.".into());
        }
        Random::new(seed, "song").shuffle(&mut folders);
        Ok(Self { folders })
    }

    /// Every part has other colours than the one before it.
    fn folder(&self, part: usize) -> usize {
        part % self.folders.len()
    }

    /// Looks with this energy, or else with the one closest to it.
    fn like(&self, folder: usize, energy: Energy) -> (Energy, &[SceneId]) {
        let order = match energy {
            Energy::Calm => [Energy::Calm, Energy::Groove, Energy::Peak],
            Energy::Groove => [Energy::Groove, Energy::Calm, Energy::Peak],
            Energy::Peak | Energy::Build | Energy::Drop | Energy::Strobe => {
                [Energy::Peak, Energy::Groove, Energy::Calm]
            }
        };
        let mut found = order.iter().filter_map(|energy| {
            let scenes = self.folders[folder].get(energy)?;
            Some((*energy, &scenes[..]))
        });
        found.next().unwrap_or((energy, &[]))
    }
}

struct Place {
    looks: Looks,
    /// Which look comes next, so that a folder shows all of its looks before one comes again.
    next: BTreeMap<(usize, Energy), usize>,
    every: usize,
}

impl Place {
    /// A look for one moment, in the colours of this part.
    fn special(&mut self, number: usize, energy: Energy) -> Option<SceneId> {
        let folder = self.looks.folder(number);
        let scenes = self.looks.folders[folder].get(&energy)?;
        let next = self.next.entry((folder, energy)).or_default();
        let scene = scenes[*next % scenes.len()];
        *next += 1;
        Some(scene)
    }

    /// What leads from a part of this length into a peak, and how many bars it takes.
    fn lead_in(&mut self, number: usize, bars: usize) -> Option<(usize, SceneId)> {
        if bars < SHORT {
            return None;
        }
        if let Some(scene) = self.special(number, Energy::Build) {
            let whole = bars >= 2 * drops::BARS;
            return Some((if whole { drops::BARS } else { drops::BARS / 2 }, scene));
        }
        Some((1, self.special(number, Energy::Strobe)?))
    }

    /// The bars where looks begin in one part of the song.
    fn part(&mut self, number: usize, energy: Energy, bars: Range<usize>) -> Vec<(usize, SceneId)> {
        let folder = self.looks.folder(number);
        // The last look stays a little longer rather than changing again for a short rest.
        let count = ((bars.len() + self.every / 2) / self.every).max(1);
        let looks = (0..count).map(|i| {
            let rests = energy == Energy::Peak && count > LONG_PEAK && i % 2 == 1;
            let energy = if rests { Energy::Groove } else { energy };
            let (energy, scenes) = self.looks.like(folder, energy);
            let next = self.next.entry((folder, energy)).or_default();
            let scene = scenes[*next % scenes.len()];
            *next += 1;
            (bars.start + i * self.every, scene)
        });
        looks.collect()
    }
}
