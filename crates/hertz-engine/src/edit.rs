//! Changes to the saved looks: groups, presets, scenes, masters and the programmer.

use crate::playback::Reach;
use crate::show::{State, StepPlace};
use hertz_model::{
    fixture_of, is_among, next_id, rest_id, zone_of, Attribute, Clip, Effect, EffectId, EffectKind,
    FixtureId, Group, GroupId, Look, Master, MasterId, MasterKind, Palette, PaletteId, Preset,
    PresetId, PresetKind, PresetUse, Project, Scene, SceneId, SceneSettings, Shared, Step, StepId,
    StepTiming, TimelineId, TouchContent, TouchPage, TouchPageId, Values, MAIN_MASTER,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// Finished groups, palettes, presets and scenes that may use each other, and buttons for them.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NewLooks {
    pub groups: Vec<Group>,
    pub palettes: Vec<Palette>,
    pub presets: Vec<Preset>,
    pub scenes: Vec<Scene>,
    /// New Touch pages have the number 0. Any other replaces the page with that number.
    pub pages: Vec<TouchPage>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ScenePlace {
    pub scene: SceneId,
    pub folder: String,
}

impl NewLooks {
    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
            && self.palettes.is_empty()
            && self.presets.is_empty()
            && self.scenes.is_empty()
            && self.pages.is_empty()
    }
}

/// Clips for a new lane at the top of a timeline. They get their lane and their numbers when they
/// are added.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewLane {
    pub timeline: TimelineId,
    pub name: String,
    pub clips: Vec<Clip>,
}

/// Values for each part of a light by itself, as in a frame.
type Fixed = BTreeMap<FixtureId, Values>;

fn has(reach: &Reach, part: FixtureId, attribute: Attribute) -> bool {
    reach.get(&part).is_some_and(|all| all.contains(&attribute))
}

fn reach_of(fixed: &Fixed) -> Reach {
    let keys = fixed
        .iter()
        .map(|(part, values)| (*part, values.keys().copied().collect()));
    keys.collect()
}

fn add_reach(reach: &mut Reach, more: Reach) {
    for (part, attributes) in more {
        reach.entry(part).or_default().extend(attributes);
    }
}

const EMPTY_PROGRAMMER: &str = "The programmer is empty. Set some values or start an effect first.";

impl State {
    /// Removes every trace of these fixtures, because their numbers can be used again.
    pub fn forget_fixtures(&mut self, gone: &BTreeSet<FixtureId>) {
        self.project.controls.forget_fixtures(gone);
        for page in &mut self.project.touch_pages {
            page.forget_fixtures(gone);
        }
        for group in &mut self.project.groups {
            group.fixtures.retain(|id| !is_among(*id, gone));
        }
        for master in &mut self.project.masters {
            if let MasterKind::Group { fixtures, .. } = &mut master.kind {
                fixtures.retain(|id| !is_among(*id, gone));
            }
        }
        for preset in &mut self.project.presets {
            match &mut preset.edit().kind {
                PresetKind::Selection { fixtures, .. } => {
                    fixtures.retain(|id| !is_among(*id, gone))
                }
                PresetKind::Values { own, .. } => own.retain(|id, _| !is_among(*id, gone)),
                PresetKind::Look { .. } => {}
            }
        }
        self.each_look(|look| look.forget_fixtures(gone));
    }

    /// Visits the programmer, every look preset and every scene step.
    fn each_look(&mut self, mut change: impl FnMut(&mut Look)) {
        change(&mut self.programmer);
        for preset in &mut self.project.presets {
            if matches!(preset.kind, PresetKind::Look { .. }) {
                if let PresetKind::Look { look } = &mut preset.edit().kind {
                    change(look);
                }
            }
        }
        for scene in &mut self.project.scenes {
            for step in &mut scene.edit().steps {
                change(&mut step.look);
            }
        }
    }

    /// Adds everything under the numbers it already has. Nothing in the show may use them yet, and
    /// everything the new looks point to must exist.
    pub fn add_looks(&mut self, new: NewLooks) -> Result<(), String> {
        let project = &mut self.project;
        project.groups.extend(new.groups.iter().cloned());
        project.palettes.extend(new.palettes);
        let presets = new.presets.iter().cloned().map(Shared::new);
        project.presets.extend(presets);
        let scenes = new.scenes.iter().cloned().map(Shared::new);
        project.scenes.extend(scenes);
        project.validate().map_err(|e| e.to_string())?;

        let known = |id: &FixtureId| project.light_of(*id).is_some();
        let groups: BTreeSet<_> = project.groups.iter().map(|g| g.id).collect();
        let sound = new.groups.iter().all(|g| g.fixtures.iter().all(known))
            && new.presets.iter().all(|p| match &p.kind {
                PresetKind::Selection {
                    fixtures: picked,
                    groups: picked_groups,
                } => picked.iter().all(known) && picked_groups.iter().all(|id| groups.contains(id)),
                PresetKind::Values { own, .. } => own.keys().all(known),
                PresetKind::Look { look } => is_complete(project, look),
            })
            && new.scenes.iter().all(|s| is_complete_scene(project, s));
        if !sound {
            return Err("The new looks use something that is not in the show.".into());
        }
        new.pages
            .into_iter()
            .try_for_each(|page| self.save_touch_page(page))
    }

    pub fn save_group(&mut self, mut group: Group) -> Result<(), String> {
        let groups = &mut self.project.groups;
        group.id = number(group.id, groups.iter().map(|g| g.id), "group")?;
        upsert(groups, group, |g| g.id);
        Ok(())
    }

    pub fn save_palette(&mut self, mut palette: Palette) -> Result<(), String> {
        if palette.colours.is_empty() {
            return Err("A palette needs at least one color.".into());
        }
        let palettes = &mut self.project.palettes;
        palette.id = number(palette.id, palettes.iter().map(|p| p.id), "palette")?;
        upsert(palettes, palette, |p| p.id);
        Ok(())
    }

    pub fn delete_palette(&mut self, id: PaletteId) {
        self.project.palettes.retain(|p| p.id != id);
        self.project.controls.forget_palette(id);
        for page in &mut self.project.touch_pages {
            page.forget_palette(id);
        }
    }

    pub fn save_touch_page(&mut self, mut page: TouchPage) -> Result<(), String> {
        if !page.is_valid() {
            return Err("A button or fader does not fit on the page.".into());
        }
        let exists = |content: &TouchContent| match content {
            TouchContent::Control { action, .. } => self.project.has_targets(action),
            TouchContent::Stage | TouchContent::Text => true,
        };
        if !page.items.iter().all(|item| exists(&item.content)) {
            return Err("A button or fader controls something that is not in the project.".into());
        }
        let pages = &mut self.project.touch_pages;
        page.id = number(page.id, pages.iter().map(|p| p.id), "touch page")?;
        upsert(pages, page, |p| p.id);
        Ok(())
    }

    pub fn delete_touch_page(&mut self, id: TouchPageId) {
        self.project.touch_pages.retain(|p| p.id != id);
    }

    /// Effects, masters and selection presets keep the fixtures the group had.
    pub fn delete_group(&mut self, id: GroupId) {
        let members = self.project.members(&[], &[id]);
        self.project.controls.forget_group(id, &members);
        for page in &mut self.project.touch_pages {
            page.forget_group(id, &members);
        }
        let unlink = |fixtures: &mut Vec<FixtureId>, groups: &mut Vec<GroupId>| {
            if groups.contains(&id) {
                groups.retain(|g| *g != id);
                let known: BTreeSet<_> = fixtures.iter().copied().collect();
                fixtures.extend(members.iter().filter(|f| !known.contains(f)));
            }
        };
        for master in &mut self.project.masters {
            if let MasterKind::Group { fixtures, groups } = &mut master.kind {
                unlink(fixtures, groups);
            }
        }
        for preset in &mut self.project.presets {
            if let PresetKind::Selection { fixtures, groups } = &mut preset.edit().kind {
                unlink(fixtures, groups);
            }
        }
        self.each_look(|look| {
            for effect in &mut look.effects {
                unlink(&mut effect.fixtures, &mut effect.groups);
            }
        });
        self.project.groups.retain(|g| g.id != id);
    }

    pub fn save_master(&mut self, mut master: Master) -> Result<(), String> {
        let masters = &mut self.project.masters;
        master.id = number(master.id, masters.iter().map(|m| m.id), "master")?;
        upsert(masters, master, |m| m.id);
        Ok(())
    }

    /// Whatever followed the master falls back to the scene's or the main one.
    pub fn delete_master(&mut self, id: MasterId) {
        let forget = |master: &mut Option<MasterId>| {
            if *master == Some(id) {
                *master = None;
            }
        };
        for scene in &mut self.project.scenes {
            let settings = &mut scene.edit().settings;
            forget(&mut settings.beat_master);
            forget(&mut settings.speed_master);
        }
        self.each_look(|look| {
            for effect in &mut look.effects {
                forget(&mut effect.beat_master);
                forget(&mut effect.speed_master);
            }
        });
        self.project.masters.retain(|m| m.id != id);
        self.project.controls.forget_master(id);
        for page in &mut self.project.touch_pages {
            page.forget_master(id);
        }
    }

    pub fn save_preset(&mut self, mut preset: Preset) -> Result<(), String> {
        let presets = &mut self.project.presets;
        preset.id = number(preset.id, presets.iter().map(|p| p.id), "preset")?;
        upsert(&mut self.project.presets, Shared::new(preset), |p| p.id);
        // Checked for all of them, because a preset that others link to may just have become a look.
        let mut presets = self.project.presets.iter();
        if presets.any(|p| self.project.has_nested_look(p)) {
            return Err("A look preset cannot contain another look preset.".into());
        }
        Ok(())
    }

    /// Stores what the programmer holds as a preset, for the given fixtures and attributes or
    /// for everything when those are empty.
    pub fn record_preset(
        &mut self,
        mut preset: Preset,
        fixtures: &[FixtureId],
        attributes: &BTreeSet<Attribute>,
    ) -> Result<(), String> {
        let picked: BTreeSet<_> = fixtures.iter().copied().collect();
        let wanted = |id: FixtureId| picked.is_empty() || is_among(id, &picked);
        match &mut preset.kind {
            PresetKind::Selection { .. } => {
                return Err("A selection preset is saved from the selection.".into())
            }
            PresetKind::Values { values, own } => {
                let mut fixed = Fixed::new();
                for used in &self.programmer.presets {
                    self.lay_preset(&mut fixed, used);
                }
                for (id, values) in &self.programmer.values {
                    self.lay(&mut fixed, *id, values);
                }
                fixed.retain(|part, _| wanted(*part));
                for (part, values) in &mut fixed {
                    self.complete_colour(*part, values);
                    values.retain(|a, _| attributes.is_empty() || attributes.contains(a));
                }
                let mut found = Look::default();
                self.gather(&mut found, &fixed, &Reach::new());
                let mut fixed = found.values;
                if fixed.is_empty() {
                    return Err(EMPTY_PROGRAMMER.into());
                }
                // The first picked fixture also sets the value for fixtures added later. A zone only
                // does when it was picked by itself, or its value would go to the whole light.
                let first = fixtures.iter().find_map(|id| fixed.get(id));
                let whole = || fixed.iter().find(|(id, _)| zone_of(**id).is_none());
                let first = first.or_else(|| Some(whole()?.1));
                *values = first.cloned().unwrap_or_default();
                let lights: BTreeSet<_> = fixed.keys().copied().collect();
                fixed.retain(|id, own| {
                    let has_light = zone_of(*id).is_some() && lights.contains(&fixture_of(*id));
                    own != values || has_light
                });
                *own = fixed;
            }
            PresetKind::Look { look } => {
                let mut copy = self.programmer.clone();
                let linked: Vec<_> = copy.presets.iter().map(|used| used.preset).collect();
                for id in linked {
                    let kind = self.project.preset(id).map(|p| &p.kind);
                    if matches!(kind, Some(PresetKind::Look { .. })) {
                        self.unlink(&mut copy, id);
                    }
                }
                if !picked.is_empty() {
                    let mut others = BTreeSet::new();
                    for light in self.project.fixtures.iter().map(|f| f.id) {
                        if !picked.iter().any(|id| fixture_of(*id) == light) {
                            others.insert(light);
                        } else if !picked.contains(&light) {
                            let parts = self.project.parts_at(light).into_keys();
                            let parts = parts.map(|part| self.id_of_part(part));
                            others.extend(parts.filter(|id| !picked.contains(id)));
                        }
                    }
                    self.release(&mut copy, &others);
                }
                if copy.is_empty() {
                    return Err(EMPTY_PROGRAMMER.into());
                }
                *look = copy;
            }
        }
        self.save_preset(preset)
    }

    /// A colour is only the same everywhere when all its parts are set, so the parts that were left
    /// alone are added.
    fn complete_colour(&self, part: FixtureId, values: &mut Values) {
        let is_colour = |a: &Attribute| a.is_colour() || a.is_filter();
        if !values.keys().any(is_colour) {
            return;
        }
        let resting = self.project.parts_at(part).remove(&part);
        for (attribute, value) in resting.unwrap_or_default() {
            if is_colour(&attribute) {
                values.entry(attribute).or_insert(value);
            }
        }
    }

    /// Sets values on every part that a light or zone stands for.
    fn lay(&self, fixed: &mut Fixed, id: FixtureId, values: &Values) {
        for (part, values) in self.project.spread(id, values) {
            fixed.entry(part).or_default().extend(values);
        }
    }

    /// Sets everything fixed that a preset holds.
    fn lay_preset(&self, fixed: &mut Fixed, used: &PresetUse) {
        let Some(preset) = self.project.preset(used.preset) else {
            return;
        };
        match &preset.kind {
            PresetKind::Selection { .. } => {}
            PresetKind::Values { .. } => {
                let all = used.fixtures.iter().flat_map(|id| preset.values_on(*id));
                all.for_each(|(id, values)| self.lay(fixed, id, &values));
            }
            PresetKind::Look { look } => {
                for used in &look.presets {
                    self.lay_preset(fixed, used);
                }
                for (id, values) in &look.values {
                    self.lay(fixed, *id, values);
                }
            }
        }
    }

    /// Everything that these uses of presets set, for each part by itself.
    fn covered_by(&self, presets: &[PresetUse]) -> Reach {
        let mut fixed = Fixed::new();
        presets
            .iter()
            .for_each(|used| self.lay_preset(&mut fixed, used));
        reach_of(&fixed)
    }

    fn is_zoned(&self, id: FixtureId) -> bool {
        let light = self.project.light_of(id);
        light.is_some_and(|fixture| self.project.zone_count(fixture) > 0)
    }

    /// The number that a look has to use for one part of a light, because the number of a light with
    /// zones stands for all of it there.
    fn id_of_part(&self, part: FixtureId) -> FixtureId {
        if zone_of(part).is_none() && self.is_zoned(part) {
            rest_id(part)
        } else {
            part
        }
    }

    /// Adds these values to a look, below those it has already and without what is in `except`.
    /// Where all parts of a light have the same value, the light gets it as a whole.
    fn gather(&self, look: &mut Look, fixed: &Fixed, except: &Reach) {
        for (part, values) in fixed {
            let light = fixture_of(*part);
            let zoned = self.is_zoned(*part);
            let all = if zoned {
                self.project.parts_at(light)
            } else {
                Fixed::new()
            };
            for (attribute, value) in values {
                if has(except, *part, *attribute) {
                    continue;
                }
                let known = |id: FixtureId| {
                    look.values
                        .get(&id)
                        .is_some_and(|v| v.contains_key(attribute))
                };
                if zoned && known(light) {
                    continue;
                }
                let same = |(other, resting): (&FixtureId, &Values)| {
                    !resting.contains_key(attribute)
                        || (fixed.get(other).and_then(|v| v.get(attribute)) == Some(value)
                            && !has(except, *other, *attribute))
                };
                let id = if zoned && !all.iter().all(same) {
                    self.id_of_part(*part)
                } else {
                    light
                };
                let id = if zoned { id } else { *part };
                look.values
                    .entry(id)
                    .or_default()
                    .entry(*attribute)
                    .or_insert(*value);
            }
        }
    }

    /// Takes attributes out of the values of a look. A value for a whole light stays on the parts
    /// that keep it.
    fn take_values(&self, look: &mut Look, taken: &Reach) {
        let mut left = Vec::new();
        look.values.retain(|id, values| {
            let parts = self.project.spread(*id, values);
            let mut gone: BTreeSet<Attribute> = BTreeSet::new();
            for (part, own) in &parts {
                gone.extend(own.keys().filter(|a| has(taken, *part, **a)));
            }
            for (part, own) in parts {
                let kept = own
                    .into_iter()
                    .filter(|(a, _)| gone.contains(a) && !has(taken, part, *a));
                left.extend(kept.map(|(attribute, value)| (part, attribute, value)));
            }
            values.retain(|attribute, _| !gone.contains(attribute));
            !values.is_empty()
        });
        for (part, attribute, value) in left {
            let own = look.values.entry(self.id_of_part(part)).or_default();
            own.entry(attribute).or_insert(value);
        }
    }

    /// Replaces the links to a preset with what it holds, so the look stays the same.
    fn unlink(&self, look: &mut Look, id: PresetId) {
        while let Some(index) = look.presets.iter().position(|used| used.preset == id) {
            let used = look.presets.remove(index);
            let mut fixed = Fixed::new();
            self.lay_preset(&mut fixed, &used);
            let later = self.covered_by(&look.presets[index..]);
            self.gather(look, &fixed, &later);
            let kind = self.project.preset(id).map(|p| &p.kind);
            if let Some(PresetKind::Look { look: inner }) = kind {
                for effect in &inner.effects {
                    look.add_effect(effect.clone());
                }
            }
        }
    }

    pub fn delete_preset(&mut self, id: PresetId) {
        let before = self.clone();
        self.each_look(|look| before.unlink(look, id));
        self.project.presets.retain(|p| p.id != id);
        self.project.controls.forget_preset(id);
        for page in &mut self.project.touch_pages {
            page.forget_preset(id);
        }
    }

    /// Links a preset in the programmer. It replaces what it covers: earlier values set by hand
    /// and earlier presets for the same thing.
    pub fn use_preset(
        &mut self,
        id: PresetId,
        fixtures: BTreeSet<FixtureId>,
    ) -> Result<(), String> {
        let preset = self
            .project
            .preset(id)
            .ok_or("That preset is no longer in the project.")?;
        match preset.kind {
            PresetKind::Selection { .. } => {
                return Err("A selection preset only picks fixtures.".into())
            }
            PresetKind::Values { .. } if fixtures.is_empty() => {
                return Err("Select the fixtures for this preset first.".into())
            }
            _ => {}
        }
        let mut look = std::mem::take(&mut self.programmer);
        self.link(
            &mut look,
            PresetUse {
                preset: id,
                fixtures,
            },
        );
        self.programmer = look;
        Ok(())
    }

    fn link(&self, look: &mut Look, used: PresetUse) {
        let covered = self.covered_by(std::slice::from_ref(&used));
        self.take_values(look, &covered);
        look.presets.retain_mut(|earlier| {
            if earlier.preset == used.preset && used.fixtures.is_superset(&earlier.fixtures) {
                return false;
            }
            // A look preset may also carry effects, so only another use of it replaces it.
            if !self.is_look(earlier.preset) {
                let preset = earlier.preset;
                earlier.fixtures.retain(|id| {
                    let old = self.covered_by(&[PresetUse {
                        preset,
                        fixtures: [*id].into(),
                    }]);
                    let mut all = old
                        .iter()
                        .flat_map(|(part, own)| own.iter().map(|a| (*part, *a)));
                    old.is_empty() || !all.all(|(part, a)| has(&covered, part, a))
                });
                return !earlier.fixtures.is_empty();
            }
            true
        });
        look.presets.push(used);
    }

    fn is_look(&self, id: PresetId) -> bool {
        let preset = self.project.preset(id);
        preset.is_some_and(|p| matches!(p.kind, PresetKind::Look { .. }))
    }

    /// Takes fixtures out of a look, including out of the groups its effects follow.
    fn release(&self, look: &mut Look, fixtures: &BTreeSet<FixtureId>) {
        // The rest of a light stays when only some of its zones go.
        let zones = fixtures
            .iter()
            .filter(|id| !fixtures.contains(&fixture_of(**id)));
        let mut taken = Reach::new();
        for (part, values) in zones.flat_map(|id| self.project.parts_at(*id)) {
            taken.insert(part, values.into_keys().collect());
        }
        if !taken.is_empty() {
            *look = self.without(std::mem::take(look), &taken);
        }
        let fixtures: BTreeSet<_> = fixtures
            .iter()
            .copied()
            .filter(|id| zone_of(*id).is_none())
            .collect();
        if fixtures.is_empty() {
            return;
        }
        let linked: Vec<_> = look.presets.iter().map(|used| used.preset).collect();
        for id in linked.into_iter().filter(|id| self.is_look(*id)) {
            self.unlink(look, id);
        }
        for effect in &mut look.effects {
            let members = self.project.members(&effect.fixtures, &effect.groups);
            if members.iter().any(|id| is_among(*id, &fixtures)) {
                effect.fixtures = members;
                effect.groups.clear();
            }
        }
        look.forget_fixtures(&fixtures);
        look.presets.retain(|used| !used.fixtures.is_empty());
        look.effects
            .retain(|e| !e.fixtures.is_empty() || !e.groups.is_empty());
    }

    /// Empties the programmer for these fixtures, or for all of them when none are given.
    pub fn release_programmer(&mut self, fixtures: &BTreeSet<FixtureId>) {
        let mut look = std::mem::take(&mut self.programmer);
        if !fixtures.is_empty() {
            self.release(&mut look, fixtures);
            self.programmer = look;
        }
    }

    /// The look of a step, or the programmer.
    fn look_mut(&mut self, step: Option<StepPlace>) -> Result<&mut Look, String> {
        match step {
            Some(StepPlace { scene, step }) => Ok(&mut self.step_mut(scene, step)?.look),
            None => Ok(&mut self.programmer),
        }
    }

    pub fn save_effect(
        &mut self,
        effect: Effect,
        step: Option<StepPlace>,
        replace: bool,
    ) -> Result<(), String> {
        if replace {
            let mut moved = Reach::new();
            for id in self.project.members(&effect.fixtures, &effect.groups) {
                add_reach(&mut moved, self.uses(&effect, id));
            }
            let effects = std::mem::take(&mut self.look_mut(step)?.effects);
            let left = self.let_go_of_effects(effects, &moved, Some(effect.id));
            self.look_mut(step)?.effects = left;
        }
        let look = self.look_mut(step)?;
        if effect.id == 0 {
            look.add_effect(effect);
            return Ok(());
        }
        let old = look.effects.iter_mut().find(|e| e.id == effect.id);
        *old.ok_or(if step.is_some() {
            "That effect is no longer in the step."
        } else {
            "That effect is no longer in the programmer."
        })? = effect;
        Ok(())
    }

    pub fn delete_effect(&mut self, id: EffectId, step: Option<StepPlace>) -> Result<(), String> {
        self.look_mut(step)?.effects.retain(|e| e.id != id);
        Ok(())
    }

    pub fn set_effects(
        &mut self,
        effects: Vec<Effect>,
        step: Option<StepPlace>,
    ) -> Result<(), String> {
        let mut next = next_id(effects.iter().map(|e| e.id));
        let mut known = BTreeSet::from([0]);
        let numbered = effects.into_iter().map(|mut effect| {
            if !known.insert(effect.id) {
                effect.id = next;
                next += 1;
            }
            effect
        });
        self.look_mut(step)?.effects = numbered.collect();
        Ok(())
    }

    /// Makes a scene with the programmer as its first step, or with only some of its attributes.
    pub fn create_scene(
        &mut self,
        name: String,
        folder: String,
        attributes: &BTreeSet<Attribute>,
    ) -> Result<(), String> {
        let id = next_id(self.project.scenes.iter().map(|s| s.id));
        self.project.scenes.push(Shared::new(Scene {
            id,
            settings: SceneSettings {
                folder,
                ..SceneSettings::new(name)
            },
            steps: Vec::new(),
        }));
        let whole = self.programmer.clone();
        if !attributes.is_empty() {
            let mut others = Reach::new();
            for fixture in &self.project.fixtures {
                for (part, values) in self.project.parts_at(fixture.id) {
                    let all = values.into_keys().chain([Attribute::Dimmer]);
                    let all = all.filter(|a| !attributes.contains(a));
                    others.insert(part, all.collect());
                }
            }
            self.let_go(&others);
        }
        let added = self.add_step(id, None, StepTiming::default());
        self.programmer = whole;
        added
    }

    /// Takes these attributes of these lights out of the programmer. What it holds besides them
    /// stays the same.
    pub fn let_go(&mut self, taken: &Reach) {
        let look = std::mem::take(&mut self.programmer);
        self.programmer = self.without(look, taken);
    }

    fn without(&self, mut look: Look, taken: &Reach) -> Look {
        let linked: Vec<_> = look.presets.iter().map(|used| used.preset).collect();
        for id in linked.into_iter().filter(|id| self.is_look(*id)) {
            let touches = |used: &PresetUse| {
                used.preset == id
                    && self
                        .parts_of(used)
                        .keys()
                        .any(|part| taken.contains_key(part))
            };
            if look.presets.iter().any(touches) {
                self.unlink(&mut look, id);
            }
        }
        for at in (0..look.presets.len()).rev() {
            let preset = look.presets[at].preset;
            if self.is_look(preset) {
                continue;
            }
            for id in look.presets[at].fixtures.clone() {
                let fixtures = [id].into();
                let mut fixed = Fixed::new();
                self.lay_preset(&mut fixed, &PresetUse { preset, fixtures });
                let mut all = fixed
                    .iter()
                    .flat_map(|(part, own)| own.keys().map(|a| (*part, *a)));
                if !all.any(|(part, a)| has(taken, part, a)) {
                    continue;
                }
                look.presets[at].fixtures.remove(&id);
                // The rest of the preset turns into values, unless a later preset wins.
                let mut gone = self.covered_by(&look.presets[at + 1..]);
                add_reach(&mut gone, taken.clone());
                self.gather(&mut look, &fixed, &gone);
            }
        }
        look.presets
            .retain(|used| !used.fixtures.is_empty() || self.is_look(used.preset));
        self.take_values(&mut look, taken);
        look.effects = self.let_go_of_effects(std::mem::take(&mut look.effects), taken, None);
        look
    }

    /// These effects without what is taken. An effect can come back in parts. `whole` stays as it is.
    fn let_go_of_effects(
        &self,
        effects: Vec<Effect>,
        taken: &Reach,
        whole: Option<EffectId>,
    ) -> Vec<Effect> {
        let mut look = Look::default();
        let mut partly = Vec::new();
        for mut effect in effects {
            if whole == Some(effect.id) {
                look.effects.push(effect);
                continue;
            }
            let members = self.project.members(&effect.fixtures, &effect.groups);
            let mut kept = Vec::new();
            // Lights that lose only some curves of the effect, by the curves that they keep.
            let mut split: BTreeMap<BTreeSet<Attribute>, Vec<FixtureId>> = BTreeMap::new();
            let mut changed = false;
            for id in &members {
                let uses = self.uses(&effect, *id);
                let mut touched = uses
                    .iter()
                    .flat_map(|(part, own)| own.iter().map(|a| (*part, *a)));
                if !touched.any(|(part, a)| has(taken, part, a)) {
                    kept.push(*id);
                    continue;
                }
                changed = true;
                for (part, own) in &uses {
                    let left: BTreeSet<_> = own
                        .iter()
                        .copied()
                        .filter(|a| !has(taken, *part, *a))
                        .collect();
                    let part = if zone_of(*id).is_none() {
                        self.id_of_part(*part)
                    } else {
                        *id
                    };
                    if left == *own && !left.is_empty() {
                        kept.push(part);
                    } else if !left.is_empty() {
                        split.entry(left).or_default().push(part);
                    }
                }
            }
            for (left, fixtures) in split {
                let mut part = effect.clone();
                (part.fixtures, part.groups) = (fixtures, Vec::new());
                if let EffectKind::Curve { curves, .. } = &mut part.kind {
                    curves.retain(|curve| left.contains(&curve.attribute));
                }
                partly.push(part);
            }
            if changed {
                // Lights that the effect could never move are no reason to keep it.
                if kept.iter().all(|id| self.uses(&effect, *id).is_empty()) {
                    kept.clear();
                }
                (effect.fixtures, effect.groups) = (kept, Vec::new());
            }
            if !effect.fixtures.is_empty() || !effect.groups.is_empty() {
                look.effects.push(effect);
            }
        }
        partly.into_iter().for_each(|part| look.add_effect(part));
        look.effects
    }

    /// What an effect moves on each part of a light or zone.
    fn uses(&self, effect: &Effect, id: FixtureId) -> Reach {
        let parts = self.project.parts_at(id).into_iter();
        let moved = parts.map(|(part, values)| (part, effect.kind.moves(&values)));
        moved.filter(|(_, moved)| !moved.is_empty()).collect()
    }

    /// Everything that a preset in a look changes, with its values or its effects.
    fn parts_of(&self, used: &PresetUse) -> Reach {
        let mut all = self.covered_by(std::slice::from_ref(used));
        if let Some(PresetKind::Look { look }) = self.project.preset(used.preset).map(|p| &p.kind) {
            for effect in &look.effects {
                for id in self.project.members(&effect.fixtures, &effect.groups) {
                    add_reach(&mut all, self.uses(effect, id));
                }
            }
        }
        all
    }

    pub fn save_scene(&mut self, mut scene: Scene) -> Result<(), String> {
        scene.id = number(scene.id, self.project.scenes.iter().map(|s| s.id), "scene")?;
        if !is_complete_scene(&self.project, &scene) {
            return Err("The scene uses something that is not in the show.".into());
        }
        let steps: BTreeSet<_> = scene.steps.iter().map(|s| s.id).collect();
        let old = self.project.scene(scene.id);
        let gone = old.iter().flat_map(|old| &old.steps).map(|s| s.id);
        for step in gone.filter(|id| !steps.contains(id)).collect::<Vec<_>>() {
            self.forget_step_timing(scene.id, step);
        }
        upsert(&mut self.project.scenes, Shared::new(scene), |s| s.id);
        self.project.validate().map_err(|e| e.to_string())
    }

    pub fn delete_scene(&mut self, id: SceneId) {
        self.project.scenes.retain(|s| s.id != id);
        self.forget_scene_clips(id);
        self.project.controls.forget_scene(id);
        for page in &mut self.project.touch_pages {
            page.forget_scene(id);
        }
    }

    pub fn arrange_scenes(&mut self, places: Vec<ScenePlace>) -> Result<(), String> {
        let mut order = BTreeMap::new();
        for (index, ScenePlace { scene, folder }) in places.into_iter().enumerate() {
            let moved = self.project.scenes.iter().find(|s| s.id == scene);
            // Editing makes a copy for undo, so scenes that stay in their folder are left alone.
            if moved.is_none_or(|s| s.settings.folder != folder) {
                self.scene_mut(scene)?.settings.folder = folder;
            }
            order.entry(scene).or_insert(index);
        }
        let place = |scene: &Shared<Scene>| order.get(&scene.id).copied().unwrap_or(usize::MAX);
        self.project.scenes.sort_by_key(place);
        Ok(())
    }

    pub fn scene_mut(&mut self, id: SceneId) -> Result<&mut Scene, String> {
        let scenes = &mut self.project.scenes;
        let scene = scenes.iter_mut().find(|s| s.id == id);
        Ok(scene
            .ok_or("That scene is no longer in the project.")?
            .edit())
    }

    pub fn step_mut(&mut self, scene: SceneId, step: StepId) -> Result<&mut Step, String> {
        let steps = &mut self.scene_mut(scene)?.steps;
        let step = steps.iter_mut().find(|s| s.id == step);
        step.ok_or_else(|| "That step is no longer in the scene.".into())
    }

    /// Stores the programmer as a new step, after the given one or last.
    pub fn add_step(
        &mut self,
        scene: SceneId,
        after: Option<StepId>,
        timing: StepTiming,
    ) -> Result<(), String> {
        let look = self.stored_programmer()?;
        let steps = &mut self.scene_mut(scene)?.steps;
        let after = after.and_then(|id| steps.iter().position(|s| s.id == id));
        let id = next_id(steps.iter().map(|s| s.id));
        let index = after.map_or(steps.len(), |i| i + 1);
        steps.insert(index, Step { id, timing, look });
        Ok(())
    }

    /// Replaces a step with the programmer, or adds the programmer to what the step holds.
    pub fn store_step(&mut self, scene: SceneId, id: StepId, merge: bool) -> Result<(), String> {
        let stored = self.stored_programmer()?;
        let mut look = Look::default();
        if merge {
            look = std::mem::take(&mut self.step_mut(scene, id)?.look);
            for used in stored.presets {
                self.link(&mut look, used);
            }
            for (fixture, values) in stored.values {
                look.put(fixture, values);
            }
            for effect in stored.effects {
                look.add_effect(effect);
            }
        } else {
            look.clone_from(&stored);
        }
        self.step_mut(scene, id)?.look = look;
        Ok(())
    }

    fn stored_programmer(&self) -> Result<Look, String> {
        if self.programmer.is_empty() {
            return Err(EMPTY_PROGRAMMER.into());
        }
        Ok(self.programmer.clone())
    }

    pub fn duplicate_step(&mut self, scene: SceneId, step: StepId) -> Result<(), String> {
        let steps = &mut self.scene_mut(scene)?.steps;
        let at = steps.iter().position(|s| s.id == step);
        let at = at.ok_or("That step is no longer in the scene.")?;
        let copy = Step {
            id: next_id(steps.iter().map(|s| s.id)),
            ..steps[at].clone()
        };
        steps.insert(at + 1, copy);
        Ok(())
    }

    pub fn delete_step(&mut self, scene: SceneId, step: StepId) -> Result<(), String> {
        self.scene_mut(scene)?.steps.retain(|s| s.id != step);
        self.forget_step_timing(scene, step);
        Ok(())
    }

    pub fn move_step(&mut self, scene: SceneId, step: StepId, to: usize) -> Result<(), String> {
        let steps = &mut self.scene_mut(scene)?.steps;
        let from = steps.iter().position(|s| s.id == step);
        let step = steps.remove(from.ok_or("That step is no longer in the scene.")?);
        steps.insert(to.min(steps.len()), step);
        Ok(())
    }

    /// Puts a step in the programmer, to change it there and store it again.
    pub fn load_step(&mut self, scene: SceneId, step: StepId) -> Result<(), String> {
        self.programmer = self.step_mut(scene, step)?.look.clone();
        Ok(())
    }
}

/// Whether everything that a look points to is in the show.
fn is_complete(project: &Project, look: &Look) -> bool {
    let known = |id: &FixtureId| project.light_of(*id).is_some();
    let effects: BTreeSet<_> = look.effects.iter().map(|e| e.id).collect();
    effects.len() == look.effects.len()
        && !effects.contains(&0)
        && look.values.keys().all(known)
        && look
            .presets
            .iter()
            .all(|used| project.preset(used.preset).is_some() && used.fixtures.iter().all(known))
        && look.effects.iter().all(|e| {
            e.fixtures.iter().all(known)
                && e.groups.iter().all(|id| project.group(*id).is_some())
                && has_master(project, e.beat_master)
                && has_master(project, e.speed_master)
        })
}

fn is_complete_scene(project: &Project, scene: &Scene) -> bool {
    has_master(project, scene.settings.beat_master)
        && has_master(project, scene.settings.speed_master)
        && scene
            .steps
            .iter()
            .all(|step| is_complete(project, &step.look))
}

fn has_master(project: &Project, id: Option<MasterId>) -> bool {
    id.is_none_or(|id| id == MAIN_MASTER || project.master(id).is_some())
}

/// 0 becomes the next free number. Any other number must already exist.
pub(crate) fn number(
    id: u32,
    mut used: impl Iterator<Item = u32>,
    what: &str,
) -> Result<u32, String> {
    if id == 0 {
        Ok(next_id(used))
    } else if used.any(|other| other == id) {
        Ok(id)
    } else {
        Err(format!("That {what} is no longer in the project."))
    }
}

pub(crate) fn upsert<T>(items: &mut Vec<T>, item: T, id: impl Fn(&T) -> u32) {
    match items.iter_mut().find(|other| id(other) == id(&item)) {
        Some(old) => *old = item,
        None => items.push(item),
    }
}
