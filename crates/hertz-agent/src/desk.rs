//! What the tools do. Every edit is worked out on a copy of the show, checked there, and then
//! applied as one undo step.

use crate::check::{check_patch, Limit};
use crate::items::{
    attributes, check_time, from_preset, from_scene, rounded, to_group, to_page, to_palette,
    to_preset, to_scene, GroupItem, PageItem, PaletteItem, PresetItem, SceneItem,
};
use hertz_autoscript::{Choices, Energy, Function, Parts, Scheme, FASTEST_BPM};
use hertz_engine::{edited, Command, Engine, NewLooks, Place};
use hertz_fixtures::Summary;
use hertz_model::{
    next_id, Automation, Clip, ClipContent, FixtureId, FixtureProfile, Lane, Look, PresetKind,
    Project, SceneId, Time, TimelineId, TimelineSettings,
};
use serde::{de::DeserializeOwned, Deserialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const GUIDE: &str = include_str!("guide.md");
const FOUND: usize = 20;
/// How often an edit is worked out again when the user changes the show at the same moment.
const TRIES: usize = 5;
const MOST_LIGHTS: u16 = 512;

/// What the agents need from the app around the engine.
pub trait Host: Send + Sync {
    fn search(&self, query: &str, limit: usize) -> Vec<Summary>;
    fn profile(&self, id: &str) -> Result<FixtureProfile, String>;
    /// The name of the open project.
    fn project_name(&self) -> String;
    /// Called before every edit, with the show as it is.
    fn back_up(&self, project: &Project);
    /// Called after every edit, with what was done.
    fn edited(&self, agent: Option<&str>, what: &str);
}

type Answer = Result<Value, String>;
type Edits = Result<Vec<Command>, String>;

pub struct Desk<'a> {
    pub engine: &'a Engine,
    pub host: &'a dyn Host,
    /// Flashes per second.
    pub strobe_limit: f32,
    pub agent: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List<T> {
    items: Vec<T>,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Kind {
    Fixture,
    Group,
    Palette,
    Preset,
    Scene,
    TouchPage,
    Timeline,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Picked {
    kind: Kind,
    #[serde(default)]
    ids: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    query: String,
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
enum ModeName {
    Name(String),
    Index(usize),
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct NewLights {
    profile: String,
    mode: Option<ModeName>,
    #[serde(default)]
    name: String,
    #[serde(default = "one")]
    count: u16,
    #[serde(default = "one")]
    universe: u16,
    address: Option<u16>,
    #[serde(default)]
    folder: String,
    #[serde(default)]
    positions: Vec<[f32; 2]>,
}

fn one() -> u16 {
    1
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ChangedLight {
    id: FixtureId,
    name: Option<String>,
    folder: Option<String>,
    x: Option<f32>,
    y: Option<f32>,
    size: Option<f32>,
    universe: Option<u16>,
    address: Option<u16>,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TimelineItem {
    id: Option<TimelineId>,
    name: Option<String>,
    bpm: Option<f32>,
    first_beat_ms: Option<f64>,
    #[serde(rename = "loop")]
    looped: Option<bool>,
    fade_out: Option<Time>,
    #[serde(default)]
    lanes: Vec<LaneItem>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct LaneItem {
    name: String,
    clips: Vec<ClipItem>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClipItem {
    scene: SceneId,
    start: Time,
    length: Time,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Make {
    #[serde(default)]
    schemes: Vec<SchemeItem>,
    #[serde(default)]
    energies: BTreeSet<Energy>,
    /// Scenes for one thing each instead of whole looks.
    #[serde(default)]
    functions: BTreeSet<Function>,
    #[serde(default = "usual_speed")]
    speed: f32,
    #[serde(default = "usual_trail")]
    trail: f32,
    #[serde(default)]
    fixtures: BTreeSet<FixtureId>,
    #[serde(default)]
    loops: bool,
    #[serde(default)]
    one_set: bool,
    #[serde(default = "first_seed")]
    seed: u32,
}

fn first_seed() -> u32 {
    1
}

fn usual_speed() -> f32 {
    1.0
}

fn usual_trail() -> f32 {
    0.5
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
enum SchemeItem {
    /// One that Hertz knows.
    Name(String),
    Own(Scheme),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Preview {
    scene: SceneId,
    #[serde(default = "usual_bpm")]
    bpm: f32,
    #[serde(default = "usual_beats")]
    beats: f32,
}

fn usual_bpm() -> f32 {
    120.0
}

fn usual_beats() -> f32 {
    8.0
}

fn read<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    serde_json::from_value(args)
        .map_err(|e| format!("{e}. The tool's schema and `read_guide` show the format."))
}

fn count(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

/// Names the item that an error is about.
fn each<T, R>(
    items: Vec<T>,
    mut work: impl FnMut(T) -> Result<R, String>,
) -> Result<Vec<R>, String> {
    let items = items.into_iter().enumerate();
    let done = items.map(|(i, item)| work(item).map_err(|e| format!("Item {}: {e}", i + 1)));
    done.collect()
}

impl Desk<'_> {
    pub fn call(&self, tool: &str, args: Value) -> Answer {
        match tool {
            "read_guide" => Ok(GUIDE.into()),
            "get_show" => self.overview(),
            "get_items" => self.items(read(args)?),
            "search_fixtures" => Ok(self.search(&read(args)?)),
            "preview_scene" => self.preview(read(args)?),
            "add_fixtures" => self.add_lights(read(args)?),
            "edit_fixtures" => self.edit_lights(read(args)?),
            "save_groups" => self.save_groups(read(args)?),
            "save_palettes" => self.save_palettes(read(args)?),
            "save_presets" => self.save_presets(read(args)?),
            "save_scenes" => self.save_scenes(read(args)?),
            "save_touch_pages" => self.save_pages(read(args)?),
            "save_timelines" => self.save_timelines(read(args)?),
            "make_looks" => self.make_looks(read(args)?),
            "delete_items" => self.delete(read(args)?),
            _ => Err(format!("There is no tool called \"{tool}\".")),
        }
    }

    // Reading.

    fn overview(&self) -> Answer {
        let show = self.engine.project()?;
        let types = show.profiles.iter().map(|profile| {
            let used = show.fixtures.iter().filter(|f| f.profile_id == profile.id);
            let modes: BTreeSet<_> = used.map(|f| f.mode).collect();
            let modes = modes.into_iter().filter_map(|index| {
                let mode = profile.modes.get(index)?;
                let light = show
                    .fixtures
                    .iter()
                    .find(|f| f.profile_id == profile.id && f.mode == index)?;
                let mut known = json!({
                    "mode": index,
                    "name": mode.name,
                    "channels": mode.footprint(),
                    "zones": show.zone_count(light),
                    "attributes": attributes(&show, light.id),
                });
                if show.zone_count(light) > 0 {
                    let zones = mode.zones();
                    let places = zones.iter().map(|zone| zone.place);
                    known["zonePlaces"] = places.collect();
                    let white = zones.iter().filter(|zone| zone.only_white);
                    known["whiteZones"] = white.map(|zone| zone.number).collect();
                }
                Some(known)
            });
            json!({
                "profile": profile.id,
                "name": format!("{} {}", profile.manufacturer, profile.name).trim(),
                "categories": profile.categories,
                "laser": profile.is_laser(),
                "modes": modes.collect::<Vec<_>>(),
            })
        });
        let fixtures = show.fixtures.iter().map(|f| {
            let mut light = json!({
                "id": f.id, "name": f.name, "profile": f.profile_id, "mode": f.mode,
                "universe": f.universe, "address": f.address, "x": f.x, "y": f.y,
            });
            if !f.folder.is_empty() {
                light["folder"] = json!(f.folder);
            }
            if f.limits.is_some() {
                light["laser"] = true.into();
            }
            light
        });
        let presets = show.presets.iter().map(|p| {
            let kind = match p.kind {
                PresetKind::Selection { .. } => "select",
                PresetKind::Values { .. } => "values",
                PresetKind::Look { .. } => "look",
            };
            json!({ "id": p.id, "name": p.name, "kind": kind })
        });
        let scenes = show.scenes.iter().map(|s| {
            json!({ "id": s.id, "name": s.settings.name, "folder": s.settings.folder, "steps": s.steps.len() })
        });
        let timelines = show.timelines.iter().map(|t| {
            json!({ "id": t.id, "name": t.settings.name, "bpm": t.settings.bpm, "lengthMs": t.length_ms() })
        });
        let pages = show
            .touch_pages
            .iter()
            .map(|p| json!({ "id": p.id, "name": p.name, "items": p.items.len() }));
        Ok(rounded(json!({
            "project": self.host.project_name(),
            "fixtureTypes": types.collect::<Vec<_>>(),
            "fixtures": fixtures.collect::<Vec<_>>(),
            "groups": show.groups,
            "palettes": show.palettes,
            "presets": presets.collect::<Vec<_>>(),
            "scenes": scenes.collect::<Vec<_>>(),
            "masters": show.masters,
            "touchPages": pages.collect::<Vec<_>>(),
            "timelines": timelines.collect::<Vec<_>>(),
            "strobeLimit": self.strobe_limit,
        })))
    }

    fn items(&self, Picked { kind, ids }: Picked) -> Answer {
        let show = self.engine.project()?;
        let known = ids_of(&show, kind);
        if let Some(id) = ids.iter().find(|id| !known.contains(id)) {
            return Err(format!("{id} is not in the show. These are: {known:?}."));
        }
        let wanted = |id: u32| ids.is_empty() || ids.contains(&id);
        let all: Vec<Value> = match kind {
            Kind::Fixture => show
                .fixtures
                .iter()
                .filter(|f| wanted(f.id))
                .map(|f| json!(f))
                .collect(),
            Kind::Group => show
                .groups
                .iter()
                .filter(|g| wanted(g.id))
                .map(|g| json!(g))
                .collect(),
            Kind::Palette => show
                .palettes
                .iter()
                .filter(|p| wanted(p.id))
                .map(|p| json!(p))
                .collect(),
            Kind::Preset => show
                .presets
                .iter()
                .filter(|p| wanted(p.id))
                .map(|p| from_preset(p))
                .collect(),
            Kind::Scene => show
                .scenes
                .iter()
                .filter(|s| wanted(s.id))
                .map(|s| from_scene(s))
                .collect(),
            Kind::TouchPage => show
                .touch_pages
                .iter()
                .filter(|p| wanted(p.id))
                .map(|p| json!(p))
                .collect(),
            Kind::Timeline => show
                .timelines
                .iter()
                .filter(|t| wanted(t.id))
                .map(|t| json!(t))
                .collect(),
        };
        Ok(rounded(all.into()))
    }

    fn search(&self, search: &Search) -> Value {
        let found = self
            .host
            .search(&search.query, FOUND)
            .into_iter()
            .map(|light| {
                let modes = light
                    .modes
                    .iter()
                    .map(|m| json!({ "name": m.name, "channels": m.channels }));
                json!({
                    "profile": light.id,
                    "manufacturer": light.manufacturer,
                    "name": light.name,
                    "categories": light.categories,
                    "modes": modes.collect::<Vec<_>>(),
                })
            });
        found.collect()
    }

    /// Plays a scene on a copy of the show and says what each light does, for agents that cannot see.
    fn preview(&self, Preview { scene, bpm, beats }: Preview) -> Answer {
        const COLUMNS: usize = 16;
        if !(1.0..=360.0).contains(&bpm) || !(0.5..=16.0).contains(&beats) {
            return Err("`bpm` goes from 1 to 360, and `beats` from 0.5 to 16.".into());
        }
        let show = self.engine.project()?;
        if show.scene(scene).is_none() {
            return Err(format!("There is no scene {scene} in the show."));
        }
        let preview = hertz_autoscript::preview(show, NewLooks::default(), scene, false, bpm)?;
        let seconds = beats * 60.0 / bpm;
        let every = seconds / COLUMNS as f32;
        let frames: Vec<_> = (0..COLUMNS)
            .filter_map(|i| {
                let frame = i as f32 * every * preview.frames_per_second as f32;
                preview.frames.get(frame.round() as usize)
            })
            .collect();
        let mut lights = BTreeMap::new();
        let mut aims = BTreeMap::new();
        let mut dark = Vec::new();
        let ids = preview.fixtures.iter().copied();
        let mut zones = BTreeMap::new();
        let zone_ids = preview.zones.iter().map(|zone| {
            let number: &mut u16 = zones.entry(zone.fixture).or_default();
            *number += 1;
            hertz_model::zone_id(zone.fixture, *number)
        });
        for (i, id) in ids.chain(zone_ids).enumerate() {
            let own: Vec<&[u8]> = frames
                .iter()
                .map(|frame| &frame[i * 6..i * 6 + 6])
                .collect();
            if own.iter().all(|light| light[..3] == [0; 3]) {
                dark.push(id);
                continue;
            }
            let colours = own
                .iter()
                .map(|l| format!("#{:02x}{:02x}{:02x}", l[0], l[1], l[2]));
            lights.insert(id, shorter(colours.collect()));
            if own.iter().any(|l| l[3..5] != own[0][3..5]) {
                let aim = own
                    .iter()
                    .map(|l| [l[3], l[4]].map(|v| f32::from(v) / 255.0));
                aims.insert(id, aim.collect::<Vec<_>>());
            }
        }
        Ok(rounded(json!({
            "secondsBetweenColumns": every,
            "beatsBetweenColumns": beats / COLUMNS as f32,
            "colours": lights,
            "panAndTilt": aims,
            "alwaysDark": dark,
            "note": "Colours include the brightness. A light with one colour does not change. Lasers and smoke machines are left out and count as dark. The project was not changed and no light was turned on.",
        })))
    }

    // Editing.

    /// Works out an edit, checks it and applies it. The answer comes from the show before and after.
    fn edit(
        &self,
        what: &str,
        work: impl Fn(&Project) -> Edits,
        answer: impl Fn(&Project, &Project) -> Value,
    ) -> Answer {
        for _ in 0..TRIES {
            let before = self.engine.project()?;
            let edits = work(&before)?;
            let after = edited(&before, edits.clone())?;
            check_patch(&before, &after)?;
            if after == before {
                return Ok(json!({ "changed": false, "note": "The show is like this already." }));
            }
            self.host.back_up(&before);
            let result = answer(&before, &after);
            if self.engine.edit(before, edits)? {
                self.host.edited(self.agent.as_deref(), what);
                return Ok(rounded(result));
            }
        }
        Err("The user is changing the show right now. Try again in a moment.".into())
    }

    /// Edits that save items of one kind. The answer has the number and name of each.
    fn save(
        &self,
        what: &str,
        kind: Kind,
        sent: &[Option<u32>],
        work: impl Fn(&Project) -> Edits,
    ) -> Answer {
        self.edit(what, work, |before, after| {
            let old = ids_of(before, kind);
            let mut new = ids_of(after, kind)
                .into_iter()
                .filter(|id| !old.contains(id));
            // New ones get their numbers in the order they were sent.
            let saved = sent
                .iter()
                .filter_map(|id| id.filter(|id| *id > 0).or_else(|| new.next()));
            let saved = saved.map(|id| json!({ "id": id, "name": name_of(after, kind, id) }));
            json!({ "saved": saved.collect::<Vec<_>>() })
        })
    }

    fn save_groups(&self, List { items }: List<GroupItem>) -> Answer {
        let ids: Vec<_> = items.iter().map(|i| i.id).collect();
        let what = format!("Saved {}", count(items.len(), "group", "groups"));
        self.save(&what, Kind::Group, &ids, |show| {
            each(items.clone(), |item| {
                Ok(Command::SaveGroup {
                    group: to_group(show, item)?,
                })
            })
        })
    }

    fn save_palettes(&self, List { items }: List<PaletteItem>) -> Answer {
        let ids: Vec<_> = items.iter().map(|i| i.id).collect();
        let what = format!("Saved {}", count(items.len(), "palette", "palettes"));
        self.save(&what, Kind::Palette, &ids, |show| {
            each(items.clone(), |item| {
                let palette = to_palette(show, item)?;
                Ok(Command::SavePalette {
                    palette,
                    gesture: None,
                })
            })
        })
    }

    fn save_presets(&self, List { items }: List<PresetItem>) -> Answer {
        let ids: Vec<_> = items.iter().map(|i| i.id).collect();
        let what = format!("Saved {}", count(items.len(), "preset", "presets"));
        self.save(&what, Kind::Preset, &ids, |show| {
            let mut taken = show.presets.iter().map(|p| (p.page, p.slot)).collect();
            each(items.clone(), |item| {
                let preset = to_preset(show, item, &mut taken)?;
                let old = show.preset(preset.id).map(|p| &p.kind);
                let before = match old {
                    Some(PresetKind::Look { look }) => vec![look],
                    _ => Vec::new(),
                };
                self.limit(before).preset(show, &preset.kind, old)?;
                Ok(Command::SavePreset {
                    preset,
                    gesture: None,
                })
            })
        })
    }

    fn save_scenes(&self, List { items }: List<SceneItem>) -> Answer {
        let ids: Vec<_> = items.iter().map(|i| i.id).collect();
        let what = format!("Saved {}", count(items.len(), "scene", "scenes"));
        self.save(&what, Kind::Scene, &ids, |show| {
            each(items.clone(), |item| {
                let scene = to_scene(show, item)?;
                let old = show.scene(scene.id);
                let before = old.iter().flat_map(|old| old.steps.iter().map(|s| &s.look));
                self.limit(before.collect()).scene(show, &scene, old)?;
                Ok(Command::SaveScene { scene })
            })
        })
    }

    fn save_pages(&self, List { items }: List<PageItem>) -> Answer {
        let ids: Vec<_> = items.iter().map(|i| i.id).collect();
        let what = format!("Saved {}", count(items.len(), "Touch page", "Touch pages"));
        self.save(&what, Kind::TouchPage, &ids, |show| {
            each(items.clone(), |item| {
                let page = to_page(show, item)?;
                Ok(Command::SaveTouchPage {
                    page,
                    gesture: None,
                })
            })
        })
    }

    fn save_timelines(&self, List { items }: List<TimelineItem>) -> Answer {
        let ids: Vec<_> = items.iter().map(|i| i.id).collect();
        let what = format!("Saved {}", count(items.len(), "timeline", "timelines"));
        self.save(&what, Kind::Timeline, &ids, |show| {
            let mut free = next_id(show.timelines.iter().map(|t| t.id));
            let edits = each(items.clone(), |item| self.timeline(show, item, &mut free))?;
            Ok(edits.into_iter().flatten().collect())
        })
    }

    fn timeline(&self, show: &Project, item: TimelineItem, free: &mut TimelineId) -> Edits {
        let mut edits = Vec::new();
        let id = item.id.filter(|id| *id > 0);
        let old = match id {
            Some(id) => Some(show.timeline(id).ok_or_else(|| {
                format!(
                    "There is no timeline {id} in the show. Leave the id out to make a new one."
                )
            })?),
            None => None,
        };
        let name = item
            .name
            .or(old.map(|t| t.settings.name.clone()))
            .unwrap_or_default();
        if name.trim().is_empty() {
            return Err("Give the new timeline a name.".into());
        }
        let mut settings = old.map_or_else(
            || TimelineSettings::new(String::new()),
            |t| t.settings.clone(),
        );
        settings.name = name.trim().into();
        if let Some(bpm) = item.bpm.filter(|bpm| *bpm != settings.bpm) {
            if !(1.0..=FASTEST_BPM).contains(&bpm) {
                return Err(format!("Agents can use 1 to {FASTEST_BPM} BPM, so that nothing gets faster than the strobe limit."));
            }
            settings.bpm = bpm;
        }
        settings.first_beat_ms = item.first_beat_ms.unwrap_or(settings.first_beat_ms);
        settings.looped = item.looped.unwrap_or(settings.looped);
        if let Some(fade) = item.fade_out {
            check_time(fade)?;
            settings.fade_out = fade;
        }
        let timeline = id.unwrap_or(*free);
        if old.is_none() {
            *free += 1;
            edits.push(Command::CreateTimeline {
                name: settings.name.clone(),
            });
        }
        let beat = 60_000.0 / f64::from(settings.bpm);
        let start_ms = |time| match time {
            Time::Ms(ms) => f64::from(ms),
            Time::Beats(beats) => settings.first_beat_ms + f64::from(beats) * beat,
        };
        let length_ms = |time| match time {
            Time::Ms(ms) => f64::from(ms),
            Time::Beats(beats) => f64::from(beats) * beat,
        };
        // A new timeline starts with these two.
        let mut lanes: Vec<(u32, String)> = old.map_or_else(
            || vec![(1, "Lights".into()), (2, "Audio".into())],
            |old| old.lanes.iter().map(|l| (l.id, l.name.clone())).collect(),
        );
        let mut all = Vec::new();
        for lane in item.lanes {
            let known = lanes
                .iter()
                .find(|(_, name)| *name == lane.name)
                .map(|(id, _)| *id);
            let number = known.unwrap_or_else(|| next_id(lanes.iter().map(|(id, _)| *id)));
            if known.is_none() {
                lanes.push((number, lane.name.clone()));
                let new = Lane {
                    id: 0,
                    name: lane.name,
                    muted: false,
                };
                edits.push(Command::SaveLane {
                    timeline,
                    lane: new,
                    to: Some(0),
                });
            }
            let here = old
                .iter()
                .flat_map(|old| &old.clips)
                .filter(|c| c.lane == number);
            let scenes = here.filter(|c| matches!(c.content, ClipContent::Scene { .. }));
            let clips: BTreeSet<_> = scenes.map(|c| c.id).collect();
            if !clips.is_empty() {
                edits.push(Command::DeleteClips { timeline, clips });
            }
            let clips = each(lane.clips, |clip| {
                if show.scene(clip.scene).is_none() {
                    return Err(format!("There is no scene {} in the show.", clip.scene));
                }
                let (start_ms, length_ms) = (start_ms(clip.start), length_ms(clip.length));
                all.push((start_ms / 1000.0, length_ms / 1000.0));
                Ok(Clip {
                    id: 0,
                    lane: number,
                    start_ms,
                    length_ms,
                    offset_ms: 0.0,
                    content: ClipContent::Scene {
                        scene: clip.scene,
                        timing: Vec::new(),
                        opacity: Automation::default(),
                        speed: Automation::default(),
                    },
                })
            })?;
            edits.push(Command::SaveClips {
                timeline,
                clips,
                media: Vec::new(),
                gesture: None,
            });
        }
        self.limit(Vec::new()).clips(all)?;
        edits.push(Command::SetTimelineSettings { timeline, settings });
        Ok(edits)
    }

    fn add_lights(&self, List { items }: List<NewLights>) -> Answer {
        let mut profiles = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let at = |e: String| format!("Item {}: {e}", i + 1);
            let profile = self.host.profile(&item.profile).map_err(at)?;
            let mode = mode_of(&profile, item.mode.as_ref()).map_err(at)?;
            if !item.positions.is_empty() && item.positions.len() != usize::from(item.count) {
                return Err(at("give a position for each light, or none at all.".into()));
            }
            if !(1..=MOST_LIGHTS).contains(&item.count) {
                return Err(at(format!(
                    "add between 1 and {MOST_LIGHTS} lights at a time."
                )));
            }
            if !item.positions.iter().flatten().all(|at| at.is_finite()) {
                return Err(at("a position is not a number.".into()));
            }
            profiles.push((profile, mode));
        }
        let lights: usize = items.iter().map(|i| usize::from(i.count)).sum();
        let what = format!("Added {}", count(lights, "light", "lights"));
        let work = |show: &Project| {
            let mut edits = Vec::new();
            let mut first = next_id(show.fixtures.iter().map(|f| f.id));
            for (item, (profile, mode)) in items.iter().zip(&profiles) {
                edits.push(Command::Patch {
                    profile: Box::new(profile.clone()),
                    mode: *mode,
                    name: item.name.clone(),
                    count: item.count,
                    place: Place {
                        universe: item.universe,
                        address: item.address,
                        gap: 0,
                        overflow: item.address.is_none(),
                    },
                });
                let ids: Vec<_> = (first..first + u32::from(item.count)).collect();
                first += u32::from(item.count);
                if !item.folder.is_empty() {
                    let (fixtures, folder) = (ids.clone(), item.folder.clone());
                    edits.push(Command::SetFolder { fixtures, folder });
                }
                let positions = ids
                    .iter()
                    .zip(&item.positions)
                    .map(|(id, [x, y])| (*id, *x, *y));
                edits.push(Command::PlaceFixtures {
                    positions: positions.collect(),
                });
            }
            Ok(edits)
        };
        self.edit(&what, work, |before, after| {
            let new = after.fixtures.iter().filter(|f| before.fixture(f.id).is_none());
            let new = new.map(|f| {
                json!({ "id": f.id, "name": f.name, "universe": f.universe, "address": f.address, "x": f.x, "y": f.y })
            });
            json!({ "added": new.collect::<Vec<_>>() })
        })
    }

    fn edit_lights(&self, List { items }: List<ChangedLight>) -> Answer {
        let what = format!("Changed {}", count(items.len(), "light", "lights"));
        let work = |show: &Project| {
            let edits = each(items.clone(), |item| {
                let id = item.id;
                let light = show
                    .fixture(id)
                    .ok_or_else(|| format!("There is no light {id} in the show."))?;
                let fixtures = vec![id];
                let mut edits = Vec::new();
                if let Some(name) = item.name {
                    edits.push(Command::Rename {
                        fixtures: fixtures.clone(),
                        name,
                    });
                }
                if let Some(folder) = item.folder {
                    edits.push(Command::SetFolder {
                        fixtures: fixtures.clone(),
                        folder,
                    });
                }
                let (x, y) = (item.x.unwrap_or(light.x), item.y.unwrap_or(light.y));
                if !x.is_finite() || !y.is_finite() {
                    return Err("The position is not a number.".into());
                }
                edits.push(Command::PlaceFixtures {
                    positions: vec![(id, x, y)],
                });
                if let Some(size) = item.size {
                    edits.push(Command::SetSize {
                        fixtures,
                        size,
                        gesture: None,
                    });
                }
                if item.universe.is_some() || item.address.is_some() {
                    edits.push(Command::Readdress {
                        fixture: id,
                        universe: item.universe.unwrap_or(light.universe),
                        address: item.address.unwrap_or(light.address),
                    });
                }
                Ok(edits)
            })?;
            Ok(edits.into_iter().flatten().collect())
        };
        self.edit(&what, work, |_, _| json!({ "changed": true }))
    }

    fn make_looks(&self, make: Make) -> Answer {
        let known = hertz_autoscript::schemes();
        let schemes = make.schemes.into_iter().map(|scheme| match scheme {
            SchemeItem::Own(scheme) => Ok(scheme),
            SchemeItem::Name(name) => {
                let found = known.iter().find(|s| s.name.eq_ignore_ascii_case(&name));
                found.cloned().ok_or_else(|| {
                    let names: Vec<_> = known.iter().map(|s| s.name.as_str()).collect();
                    format!("There is no scheme \"{name}\". Hertz knows {}, or send your own with a name and colours.", names.join(", "))
                })
            }
        });
        let choices = Choices {
            seed: make.seed,
            fixtures: make.fixtures,
            schemes: schemes.collect::<Result<_, _>>()?,
            energies: make.energies,
            loops: make.loops,
            strobe_limit: self.strobe_limit,
            trail: make.trail,
            // AI apps leave lasers as the user has them.
            lasers: false,
            one_set: make.one_set,
            parts: (!make.functions.is_empty()).then_some(Parts {
                functions: make.functions,
                speed: make.speed,
            }),
        };
        let work = |show: &Project| {
            let looks = hertz_autoscript::script(show, &choices)?.looks;
            if looks.is_empty() {
                return Err("There is nothing to make. Choose schemes and energies, or functions that these lights have.".into());
            }
            Ok(vec![Command::AddLooks { looks, lane: None }])
        };
        self.edit("Made looks with Autoscript", work, |before, after| {
            let new = |kind| {
                let old = ids_of(before, kind);
                let new = ids_of(after, kind)
                    .into_iter()
                    .filter(|id| !old.contains(id));
                let new = new.map(|id| json!({ "id": id, "name": name_of(after, kind, id) }));
                new.collect::<Vec<_>>()
            };
            json!({
                "scenes": new(Kind::Scene),
                "groups": new(Kind::Group),
                "presets": new(Kind::Preset),
                "palettes": new(Kind::Palette),
            })
        })
    }

    fn delete(&self, Picked { kind, ids }: Picked) -> Answer {
        if ids.is_empty() {
            return Err("Say which ids to delete.".into());
        }
        let names = match kind {
            Kind::Fixture => ["light", "lights"],
            Kind::Group => ["group", "groups"],
            Kind::Palette => ["palette", "palettes"],
            Kind::Preset => ["preset", "presets"],
            Kind::Scene => ["scene", "scenes"],
            Kind::TouchPage => ["Touch page", "Touch pages"],
            Kind::Timeline => ["timeline", "timelines"],
        };
        let what = format!("Deleted {}", count(ids.len(), names[0], names[1]));
        let work = |show: &Project| {
            let known = ids_of(show, kind);
            if let Some(id) = ids.iter().find(|id| !known.contains(id)) {
                return Err(format!("{id} is not in the show. These are: {known:?}."));
            }
            if kind == Kind::Fixture {
                let fixtures = ids.iter().copied().collect();
                return Ok(vec![Command::Unpatch { fixtures }]);
            }
            let edits = ids.iter().map(|id| match kind {
                Kind::Group => Command::DeleteGroup { group: *id },
                Kind::Palette => Command::DeletePalette { palette: *id },
                Kind::Preset => Command::DeletePreset { preset: *id },
                Kind::Scene => Command::DeleteScene { scene: *id },
                Kind::TouchPage => Command::DeleteTouchPage { page: *id },
                Kind::Timeline => Command::DeleteTimeline { timeline: *id },
                Kind::Fixture => unreachable!("handled above"),
            });
            Ok(edits.collect())
        };
        self.edit(&what, work, |_, _| json!({ "deleted": ids }))
    }

    fn limit<'b>(&self, before: Vec<&'b Look>) -> Limit<'b> {
        Limit {
            per_second: self.strobe_limit,
            before,
        }
    }
}

fn mode_of(profile: &FixtureProfile, wanted: Option<&ModeName>) -> Result<usize, String> {
    let modes = &profile.modes;
    let found = match wanted {
        Some(ModeName::Index(index)) => Some(*index).filter(|i| *i < modes.len()),
        Some(ModeName::Name(name)) => modes.iter().position(|m| m.name == *name),
        None => (modes.len() == 1).then_some(0),
    };
    found.ok_or_else(|| {
        let names: Vec<_> = modes.iter().map(|m| format!("\"{}\"", m.name)).collect();
        format!(
            "choose one of the modes of this light: {}.",
            names.join(", ")
        )
    })
}

fn ids_of(show: &Project, kind: Kind) -> Vec<u32> {
    match kind {
        Kind::Fixture => show.fixtures.iter().map(|f| f.id).collect(),
        Kind::Group => show.groups.iter().map(|g| g.id).collect(),
        Kind::Palette => show.palettes.iter().map(|p| p.id).collect(),
        Kind::Preset => show.presets.iter().map(|p| p.id).collect(),
        Kind::Scene => show.scenes.iter().map(|s| s.id).collect(),
        Kind::TouchPage => show.touch_pages.iter().map(|p| p.id).collect(),
        Kind::Timeline => show.timelines.iter().map(|t| t.id).collect(),
    }
}

fn name_of(show: &Project, kind: Kind, id: u32) -> Option<&str> {
    match kind {
        Kind::Fixture => show.fixture(id).map(|f| f.name.as_str()),
        Kind::Group => show.group(id).map(|g| g.name.as_str()),
        Kind::Palette => show
            .palettes
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.as_str()),
        Kind::Preset => show.preset(id).map(|p| p.name.as_str()),
        Kind::Scene => show.scene(id).map(|s| s.settings.name.as_str()),
        Kind::TouchPage => show
            .touch_pages
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.name.as_str()),
        Kind::Timeline => show.timeline(id).map(|t| t.settings.name.as_str()),
    }
}

/// A light that does not change needs only one color.
fn shorter(mut colours: Vec<String>) -> Vec<String> {
    if colours.windows(2).all(|pair| pair[0] == pair[1]) {
        colours.truncate(1);
    }
    colours
}
