//! Parts of a show as agents read and write them. What they get is what they can send back, and
//! lights with the same values stand together, because a show can have hundreds of them.

use crate::check::check_effect;
use hertz_autoscript::lights_in;
use hertz_model::{
    fixture_of, next_id, zone_of, Attribute, Effect, FixtureId, Group, GroupId, Look, MasterId,
    Palette, PaletteId, Preset, PresetId, PresetKind, PresetUse, Project, Scene, SceneId,
    SceneSettings, Step, StepId, StepTiming, Time, TouchItem, TouchPage, TouchPageId, Values, Wait,
};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub type Rgb = [f32; 3];

const SLOTS_PER_PAGE: u32 = 48;

/// Reads a part of the show itself, and also refuses fields that it does not have. Agents would
/// otherwise never notice a wrong name.
pub fn strict<T: DeserializeOwned + Serialize>(value: Value) -> Result<T, String> {
    fn unknown(sent: &Value, read: &Value) -> Option<String> {
        match (sent, read) {
            (Value::Object(sent), Value::Object(read)) => {
                sent.iter().find_map(|(key, value)| match read.get(key) {
                    Some(read) => unknown(value, read),
                    None if value.is_null() => None,
                    None => Some(key.clone()),
                })
            }
            (Value::Array(sent), Value::Array(read)) => {
                sent.iter().zip(read).find_map(|(a, b)| unknown(a, b))
            }
            _ => None,
        }
    }
    let read: T = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    let back = serde_json::to_value(&read).map_err(|e| e.to_string())?;
    match unknown(&value, &back) {
        Some(field) => Err(format!("unknown field `{field}`")),
        None => Ok(read),
    }
}

/// The same values for some lights.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetValues {
    #[serde(default)]
    pub fixtures: Vec<FixtureId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<GroupId>,
    /// Turned into what each light needs for it.
    #[serde(default, skip_serializing)]
    pub colour: Option<Rgb>,
    #[serde(default)]
    pub values: Values,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UsedPreset {
    pub preset: PresetId,
    #[serde(default)]
    pub fixtures: Vec<FixtureId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<GroupId>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LookItem {
    pub set: Vec<SetValues>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<UsedPreset>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<Value>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StepItem {
    id: Option<StepId>,
    name: Option<String>,
    fade: Option<Time>,
    wait: Option<Wait>,
    #[serde(default)]
    set: Vec<SetValues>,
    #[serde(default)]
    presets: Vec<UsedPreset>,
    #[serde(default)]
    effects: Vec<Value>,
}

/// What is left out stays as it is when a scene is replaced, here and in the other items.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SceneItem {
    pub id: Option<SceneId>,
    name: Option<String>,
    folder: Option<String>,
    #[serde(rename = "loop")]
    looped: Option<bool>,
    fade_out: Option<Time>,
    beat_master: Option<MasterId>,
    speed_master: Option<MasterId>,
    restart_effects: Option<bool>,
    colours: Option<Vec<Rgb>>,
    steps: Option<Vec<StepItem>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupItem {
    pub id: Option<GroupId>,
    name: Option<String>,
    fixtures: Option<Vec<FixtureId>>,
    folder: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaletteItem {
    pub id: Option<PaletteId>,
    name: Option<String>,
    colours: Option<Vec<Rgb>>,
}

/// One of `look`, `select` or values decides which kind it is.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetItem {
    pub id: Option<PresetId>,
    name: Option<String>,
    fade: Option<Time>,
    colour: Option<Rgb>,
    values: Option<Values>,
    own: Option<Vec<SetValues>>,
    look: Option<LookItem>,
    select: Option<Selection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Selection {
    #[serde(default)]
    fixtures: Vec<FixtureId>,
    #[serde(default)]
    groups: Vec<GroupId>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageItem {
    pub id: Option<TouchPageId>,
    name: Option<String>,
    items: Option<Vec<Value>>,
}

fn named(new: Option<String>, old: Option<&str>, what: &str) -> Result<String, String> {
    let name = new.as_deref().or(old).unwrap_or_default().trim();
    if name.is_empty() {
        Err(format!("Give the new {what} a name."))
    } else {
        Ok(name.into())
    }
}

/// The item to replace, or nothing for a new one.
fn existing<'a, T>(
    id: Option<u32>,
    find: impl FnOnce(u32) -> Option<&'a T>,
    what: &str,
) -> Result<Option<&'a T>, String> {
    match id {
        None | Some(0) => Ok(None),
        Some(id) => find(id).map(Some).ok_or_else(|| {
            format!("There is no {what} {id} in the show. Leave the id out to make a new one.")
        }),
    }
}

pub fn check_colour(colour: &Rgb) -> Result<(), String> {
    if colour.iter().all(|part| (0.0..=1.0).contains(part)) {
        Ok(())
    } else {
        Err("Colours are red, green and blue from 0.0 to 1.0, so 255 is 1.0.".into())
    }
}

fn check_values(values: &Values) -> Result<(), String> {
    match values.values().all(|value| (0.0..=1.0).contains(value)) {
        true => Ok(()),
        false => Err("Values go from 0.0 to 1.0, so DMX 255 is 1.0.".into()),
    }
}

pub fn check_time(time: Time) -> Result<(), String> {
    let (Time::Ms(length) | Time::Beats(length)) = time;
    if length >= 0.0 && length.is_finite() {
        Ok(())
    } else {
        Err("A time cannot be below zero.".into())
    }
}

fn check_wait(wait: Wait) -> Result<(), String> {
    match wait {
        Wait::Ms(length) => check_time(Time::Ms(length)),
        Wait::Beats(length) => check_time(Time::Beats(length)),
        Wait::User => Ok(()),
    }
}

/// Every light and zone that is meant, each of them in the show.
pub fn members(
    project: &Project,
    fixtures: &[FixtureId],
    groups: &[GroupId],
) -> Result<Vec<FixtureId>, String> {
    for id in fixtures {
        if project.light_of(*id).is_none() {
            return Err(format!("There is no light {id} in the show."));
        }
    }
    for id in groups {
        if project.group(*id).is_none() {
            return Err(format!("There is no group {id} in the show."));
        }
    }
    Ok(project.members(fixtures, groups))
}

/// Everything that can be set on a light or zone.
pub fn attributes(project: &Project, id: FixtureId) -> BTreeSet<Attribute> {
    let parts = project.parts_at(id).into_values();
    let mut all: BTreeSet<_> = parts.flat_map(Values::into_keys).collect();
    // Lights without a dimmer are dimmed through their colours.
    if all.iter().any(|a| a.is_colour() || a.is_filter()) {
        all.insert(Attribute::Dimmer);
    }
    all.remove(&Attribute::Unused);
    all
}

fn text(attributes: &BTreeSet<Attribute>) -> String {
    let names = attributes.iter().map(|a| json!(a));
    let names: Vec<_> = names.filter_map(|n| n.as_str().map(String::from)).collect();
    names.join(", ")
}

/// Adds the same values for some lights to a look.
fn put(project: &Project, look: &mut Look, set: &SetValues) -> Result<(), String> {
    let lights = members(project, &set.fixtures, &set.groups)?;
    if lights.is_empty() {
        return Err("Every entry in `set` needs fixtures or groups.".into());
    }
    check_values(&set.values)?;
    let known: BTreeSet<_> = lights
        .iter()
        .flat_map(|id| attributes(project, *id))
        .collect();
    if let Some(wrong) = set.values.keys().find(|a| !known.contains(a)) {
        let wrong = text(&[*wrong].into());
        let known = text(&known);
        return Err(format!(
            "None of these lights has \"{wrong}\". They have: {known}."
        ));
    }
    if let Some(colour) = set.colour {
        check_colour(&colour)?;
        let whole = lights.iter().map(|id| fixture_of(*id)).collect();
        let shown = lights_in(project, &whole, colour).lights;
        if shown.is_empty() {
            return Err("None of these lights can show a colour. Leave `colour` out.".into());
        }
        for id in &lights {
            if let Some(values) = shown.get(&fixture_of(*id)) {
                look.put(*id, values.clone());
            }
        }
    }
    for id in &lights {
        let own = attributes(project, *id);
        let mut values = set.values.clone();
        values.retain(|attribute, _| own.contains(attribute));
        look.put(*id, values);
    }
    Ok(())
}

pub fn to_look(project: &Project, item: LookItem) -> Result<Look, String> {
    let mut look = Look::default();
    for set in &item.set {
        put(project, &mut look, set)?;
    }
    for used in item.presets {
        let id = used.preset;
        let preset = project
            .preset(id)
            .ok_or_else(|| format!("There is no preset {id} in the show."))?;
        let fixtures: BTreeSet<_> = members(project, &used.fixtures, &used.groups)?
            .into_iter()
            .collect();
        match preset.kind {
            PresetKind::Selection { .. } => {
                return Err(format!(
                    "Preset {id} only picks lights, so a look cannot use it."
                ))
            }
            PresetKind::Values { .. } if fixtures.is_empty() => {
                return Err(format!("Say which fixtures or groups use the preset {id}."))
            }
            _ => {}
        }
        look.presets.push(PresetUse {
            preset: id,
            fixtures,
        });
    }
    let mut effects = Vec::new();
    for (i, effect) in item.effects.into_iter().enumerate() {
        let effect: Effect = strict(effect).map_err(|e| format!("Effect {}: {e}", i + 1))?;
        check_effect(project, &effect).map_err(|e| format!("Effect {}: {e}", i + 1))?;
        effects.push(effect);
    }
    let taken = number(effects.iter().map(|e| e.id), "effects")?;
    for (effect, id) in effects.iter_mut().zip(taken) {
        effect.id = id;
    }
    look.effects = effects;
    Ok(look)
}

/// Gives everything without a number a free one, and keeps the others.
fn number(ids: impl Iterator<Item = u32> + Clone, what: &str) -> Result<Vec<u32>, String> {
    let mut seen = BTreeSet::new();
    if !ids.clone().filter(|id| *id > 0).all(|id| seen.insert(id)) {
        return Err(format!("Two {what} have the same id."));
    }
    let mut next = next_id(ids.clone());
    Ok(ids
        .map(|id| {
            if id > 0 {
                return id;
            }
            next += 1;
            next - 1
        })
        .collect())
}

pub fn to_scene(project: &Project, item: SceneItem) -> Result<Scene, String> {
    let old = existing(item.id, |id| project.scene(id), "scene")?;
    let name = named(item.name, old.map(|s| s.settings.name.as_str()), "scene")?;
    let mut settings = old.map_or_else(
        || SceneSettings::new(String::new()),
        |old| old.settings.clone(),
    );
    settings.name = name;
    if let Some(folder) = item.folder {
        settings.folder = folder.trim().into();
    }
    if let Some(time) = item.fade_out {
        check_time(time)?;
        settings.fade_out = time;
    }
    if let Some(colours) = item.colours {
        colours.iter().try_for_each(check_colour)?;
        settings.colours = Some(colours);
    }
    settings.looped = item.looped.unwrap_or(settings.looped);
    settings.restart_effects = item.restart_effects.unwrap_or(settings.restart_effects);
    settings.beat_master = item.beat_master.or(settings.beat_master);
    settings.speed_master = item.speed_master.or(settings.speed_master);
    let steps = match (item.steps, old) {
        (Some(steps), _) if !steps.is_empty() => {
            let ids = number(steps.iter().map(|s| s.id.unwrap_or(0)), "steps")?;
            let steps = steps.into_iter().zip(ids).enumerate();
            let steps = steps.map(|(i, (step, id))| {
                to_step(project, step, id).map_err(|e| format!("Step {}: {e}", i + 1))
            });
            steps.collect::<Result<_, _>>()?
        }
        (None, Some(old)) => old.steps.clone(),
        _ => return Err(format!("The scene \"{}\" needs a step.", settings.name)),
    };
    Ok(Scene {
        id: old.map_or(0, |s| s.id),
        settings,
        steps,
    })
}

fn to_step(project: &Project, item: StepItem, id: StepId) -> Result<Step, String> {
    let usual = StepTiming::default();
    let timing = StepTiming {
        name: item.name.unwrap_or_default(),
        fade: item.fade.unwrap_or(usual.fade),
        wait: item.wait.unwrap_or(usual.wait),
    };
    check_time(timing.fade)?;
    check_wait(timing.wait)?;
    let look = LookItem {
        set: item.set,
        presets: item.presets,
        effects: item.effects,
    };
    let look = to_look(project, look)?;
    if look.is_empty() {
        return Err("A step needs `set`, `presets` or `effects`.".into());
    }
    Ok(Step { id, timing, look })
}

pub fn to_group(project: &Project, item: GroupItem) -> Result<Group, String> {
    let old = existing(item.id, |id| project.group(id), "group")?;
    let fixtures = match (item.fixtures, old) {
        (Some(fixtures), _) => members(project, &fixtures, &[])?,
        (None, Some(old)) => old.fixtures.clone(),
        (None, None) => return Err("Say which fixtures are in the new group.".into()),
    };
    Ok(Group {
        id: old.map_or(0, |g| g.id),
        name: named(item.name, old.map(|g| g.name.as_str()), "group")?,
        fixtures,
        folder: item
            .folder
            .or(old.map(|g| g.folder.clone()))
            .unwrap_or_default(),
    })
}

pub fn to_palette(project: &Project, item: PaletteItem) -> Result<Palette, String> {
    let find = |id| project.palettes.iter().find(|p| p.id == id);
    let old = existing(item.id, find, "palette")?;
    let colours = item.colours.or(old.map(|p| p.colours.clone()));
    let colours = colours.unwrap_or_default();
    colours.iter().try_for_each(check_colour)?;
    Ok(Palette {
        id: old.map_or(0, |p| p.id),
        name: named(item.name, old.map(|p| p.name.as_str()), "palette")?,
        colours,
    })
}

/// `taken` holds the places in the preset grid that are in use.
pub fn to_preset(
    project: &Project,
    item: PresetItem,
    taken: &mut BTreeSet<(u32, u32)>,
) -> Result<Preset, String> {
    let old = existing(item.id, |id| project.preset(id), "preset")?;
    let name = named(item.name, old.map(|p| p.name.as_str()), "preset")?;
    let has_values = item.values.is_some() || item.colour.is_some() || item.own.is_some();
    let kind = match (item.look, item.select, has_values) {
        (Some(look), None, false) => PresetKind::Look {
            look: to_look(project, look)?,
        },
        (None, Some(select), false) => {
            members(project, &select.fixtures, &select.groups)?;
            PresetKind::Selection {
                fixtures: select.fixtures,
                groups: select.groups,
            }
        }
        (None, None, true) => {
            let mut values = Values::new();
            let mut own = Look::default();
            if let Some(colour) = item.colour {
                check_colour(&colour)?;
                let shown = lights_in(project, &BTreeSet::new(), colour);
                values = shown.values;
                for (id, light) in shown.lights {
                    // Only where it is not the same, such as on a color wheel.
                    if light.iter().any(|(a, v)| values.get(a) != Some(v)) {
                        own.put(id, light);
                    }
                }
            }
            let more = item.values.unwrap_or_default();
            check_values(&more)?;
            values.extend(more);
            for set in item.own.iter().flatten() {
                put(project, &mut own, set)?;
            }
            if values.is_empty() && own.values.is_empty() {
                return Err("The preset is empty.".into());
            }
            PresetKind::Values {
                values,
                own: own.values,
            }
        }
        (None, None, false) if old.is_some() => old.expect("checked").kind.clone(),
        _ => {
            return Err(
                "A preset has one of these: `look`, `select`, or `colour`, `values` and `own`."
                    .into(),
            )
        }
    };
    if let Some(fade) = item.fade {
        check_time(fade)?;
    }
    let (page, slot) = old.map_or_else(
        || {
            let mut places = (0..).map(|i| (i / SLOTS_PER_PAGE, i % SLOTS_PER_PAGE));
            places
                .find(|place| !taken.contains(place))
                .unwrap_or((0, 0))
        },
        |old| (old.page, old.slot),
    );
    taken.insert((page, slot));
    Ok(Preset {
        id: old.map_or(0, |p| p.id),
        name,
        page,
        slot,
        fade: item.fade.or(old.and_then(|p| p.fade)),
        kind,
    })
}

pub fn to_page(project: &Project, item: PageItem) -> Result<TouchPage, String> {
    let find = |id| project.touch_pages.iter().find(|p| p.id == id);
    let old = existing(item.id, find, "touch page")?;
    let name = named(item.name, old.map(|p| p.name.as_str()), "touch page")?;
    let mut items = Vec::new();
    let Some(sent) = item.items else {
        let old = old.ok_or("A new touch page needs items.")?;
        let page = TouchPage {
            name,
            ..old.clone()
        };
        return Ok(page);
    };
    for (i, mut value) in sent.into_iter().enumerate() {
        if let Some(fields) = value.as_object_mut() {
            fields.entry("id").or_insert(json!(0));
        }
        let item: TouchItem = strict(value).map_err(|e| format!("Item {}: {e}", i + 1))?;
        items.push(item);
    }
    let ids = number(items.iter().map(|i| i.id), "items")?;
    for (item, id) in items.iter_mut().zip(ids) {
        item.id = id;
    }
    Ok(TouchPage {
        id: old.map_or(0, |p| p.id),
        name,
        items,
    })
}

fn sets(values: &BTreeMap<FixtureId, Values>) -> Vec<SetValues> {
    let mut sets: Vec<SetValues> = Vec::new();
    // Zones come after the lights they belong to, or the lights would replace them.
    let (lights, zones): (Vec<_>, Vec<_>) =
        values.iter().partition(|(id, _)| zone_of(**id).is_none());
    for all in [lights, zones] {
        let first = sets.len();
        for (id, values) in all {
            match sets[first..].iter_mut().find(|set| set.values == *values) {
                Some(set) => set.fixtures.push(*id),
                None => sets.push(SetValues {
                    fixtures: vec![*id],
                    values: values.clone(),
                    ..SetValues::default()
                }),
            }
        }
    }
    sets
}

fn from_look(look: &Look) -> LookItem {
    let presets = look.presets.iter().map(|used| UsedPreset {
        preset: used.preset,
        fixtures: used.fixtures.iter().copied().collect(),
        groups: Vec::new(),
    });
    LookItem {
        set: sets(&look.values),
        presets: presets.collect(),
        effects: look.effects.iter().map(|e| json!(e)).collect(),
    }
}

/// Most numbers in a show have 32 bits, which come out as 0.30000001192092896 otherwise.
pub fn rounded(value: Value) -> Value {
    match value {
        Value::Number(n) if n.is_f64() => {
            let exact = n.as_f64().unwrap_or_default();
            let short = exact as f32;
            // Sent back, the short number is the same one again.
            let short = short
                .to_string()
                .parse()
                .ok()
                .filter(|_| f64::from(short) == exact);
            json!(short.unwrap_or(exact))
        }
        Value::Array(all) => all.into_iter().map(rounded).collect(),
        Value::Object(all) => {
            Value::Object(all.into_iter().map(|(k, v)| (k, rounded(v))).collect())
        }
        other => other,
    }
}

pub fn from_scene(scene: &Scene) -> Value {
    let mut item = json!(scene.settings);
    item["id"] = scene.id.into();
    let steps = scene.steps.iter().map(|step| {
        let mut item = json!(step.timing);
        item["id"] = step.id.into();
        if let (Some(item), Value::Object(look)) =
            (item.as_object_mut(), json!(from_look(&step.look)))
        {
            item.extend(look);
        }
        item
    });
    item["steps"] = steps.collect();
    item
}

pub fn from_preset(preset: &Preset) -> Value {
    let mut item = json!({ "id": preset.id, "name": preset.name, "fade": preset.fade });
    match &preset.kind {
        PresetKind::Look { look } => item["look"] = json!(from_look(look)),
        PresetKind::Selection { fixtures, groups } => {
            item["select"] = json!({ "fixtures": fixtures, "groups": groups });
        }
        PresetKind::Values { values, own } => {
            item["values"] = json!(values);
            item["own"] = json!(sets(own));
        }
    }
    item
}
