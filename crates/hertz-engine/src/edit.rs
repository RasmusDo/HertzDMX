//! Changes to the saved looks: groups, presets, scenes, masters and the programmer.

use crate::playback::Reach;
use crate::show::{State, StepPlace};
use hertz_model::{
    next_id, Attribute, Clip, Effect, EffectId, EffectKind, FixtureId, Group, GroupId, Look,
    Master, MasterId, MasterKind, Palette, PaletteId, Preset, PresetId, PresetKind, PresetUse,
    Scene, SceneId, SceneSettings, Shared, Step, StepId, StepTiming, TimelineId, TouchContent,
    TouchPage, TouchPageId, Values, MAIN_MASTER,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

/// Finished groups, palettes, presets and scenes that may use each other.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NewLooks {
    pub groups: Vec<Group>,
    pub palettes: Vec<Palette>,
    pub presets: Vec<Preset>,
    pub scenes: Vec<Scene>,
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

const EMPTY_PROGRAMMER: &str = "The programmer is empty. Set some values or start an effect first.";

impl State {
    /// Removes every trace of these fixtures, because their numbers can be used again.
    pub fn forget_fixtures(&mut self, gone: &BTreeSet<FixtureId>) {
        self.project.controls.forget_fixtures(gone);
        for page in &mut self.project.touch_pages {
            page.forget_fixtures(gone);
        }
        for group in &mut self.project.groups {
            group.fixtures.retain(|id| !gone.contains(id));
        }
        for master in &mut self.project.masters {
            if let MasterKind::Group { fixtures, .. } = &mut master.kind {
                fixtures.retain(|id| !gone.contains(id));
            }
        }
        for preset in &mut self.project.presets {
            match &mut preset.edit().kind {
                PresetKind::Selection { fixtures, .. } => fixtures.retain(|id| !gone.contains(id)),
                PresetKind::Values { own, .. } => own.retain(|id, _| !gone.contains(id)),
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

        let fixtures: BTreeSet<_> = project.fixtures.iter().map(|f| f.id).collect();
        let groups: BTreeSet<_> = project.groups.iter().map(|g| g.id).collect();
        let presets: BTreeSet<_> = project.presets.iter().map(|p| p.id).collect();
        let masters: BTreeSet<_> = project.masters.iter().map(|m| m.id).collect();
        let known_master =
            |id: Option<MasterId>| id.is_none_or(|id| id == MAIN_MASTER || masters.contains(&id));
        let complete = |look: &Look| {
            let effects: BTreeSet<_> = look.effects.iter().map(|e| e.id).collect();
            effects.len() == look.effects.len()
                && !effects.contains(&0)
                && look.values.keys().all(|id| fixtures.contains(id))
                && look.presets.iter().all(|used| {
                    presets.contains(&used.preset) && used.fixtures.is_subset(&fixtures)
                })
                && look.effects.iter().all(|e| {
                    e.fixtures.iter().all(|id| fixtures.contains(id))
                        && e.groups.iter().all(|id| groups.contains(id))
                        && known_master(e.beat_master)
                        && known_master(e.speed_master)
                })
        };
        let sound = new
            .groups
            .iter()
            .all(|g| g.fixtures.iter().all(|id| fixtures.contains(id)))
            && new.presets.iter().all(|p| match &p.kind {
                PresetKind::Selection {
                    fixtures: picked,
                    groups: picked_groups,
                } => {
                    picked.iter().all(|id| fixtures.contains(id))
                        && picked_groups.iter().all(|id| groups.contains(id))
                }
                PresetKind::Values { own, .. } => own.keys().all(|id| fixtures.contains(id)),
                PresetKind::Look { look } => complete(look),
            })
            && new.scenes.iter().all(|s| {
                known_master(s.settings.beat_master)
                    && known_master(s.settings.speed_master)
                    && s.steps.iter().all(|step| complete(&step.look))
            });
        if sound {
            Ok(())
        } else {
            Err("The new looks use something that is not in the show.".into())
        }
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
        let wanted = |id: &FixtureId| fixtures.is_empty() || fixtures.contains(id);
        match &mut preset.kind {
            PresetKind::Selection { .. } => {
                return Err("A selection preset is saved from the selection.".into())
            }
            PresetKind::Values { values, own } => {
                let mut fixed: BTreeMap<FixtureId, Values> = BTreeMap::new();
                for used in &self.programmer.presets {
                    for (id, attributes) in self.project.coverage(used) {
                        let all = self.preset_values(used.preset, id);
                        let covered = all.into_iter().filter(|(a, _)| attributes.contains(a));
                        fixed.entry(id).or_default().extend(covered);
                    }
                }
                for (id, values) in &self.programmer.values {
                    fixed.entry(*id).or_default().extend(values);
                }
                for (id, values) in &mut fixed {
                    self.complete_colour(*id, values);
                }
                fixed.retain(|id, values| {
                    values.retain(|a, _| attributes.is_empty() || attributes.contains(a));
                    wanted(id) && !values.is_empty()
                });
                // The first picked fixture also sets the value for fixtures added later.
                let first = fixtures.iter().find_map(|id| fixed.get(id));
                let first = first.or_else(|| fixed.values().next());
                *values = first.ok_or(EMPTY_PROGRAMMER)?.clone();
                fixed.retain(|_, own| own != values);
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
                if !fixtures.is_empty() {
                    let others = self.project.fixtures.iter().map(|f| f.id);
                    let others = others.filter(|id| !wanted(id)).collect();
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
    fn complete_colour(&self, id: FixtureId, values: &mut Values) {
        let is_colour = |a: &Attribute| a.is_colour() || a.is_filter();
        if !values.keys().any(is_colour) {
            return;
        }
        let fixture = self.project.fixture(id);
        if let Some(mode) = fixture.and_then(|f| self.project.mode_of(f)) {
            for (attribute, value) in mode.defaults() {
                if is_colour(&attribute) {
                    values.entry(attribute).or_insert(value);
                }
            }
        }
    }

    /// The fixed values a preset gives one fixture.
    fn preset_values(&self, id: PresetId, fixture: FixtureId) -> Values {
        let Some(preset) = self.project.preset(id) else {
            return Values::new();
        };
        let PresetKind::Look { look } = &preset.kind else {
            return preset.values_for(fixture);
        };
        let mut result = Values::new();
        for used in look
            .presets
            .iter()
            .filter(|u| u.fixtures.contains(&fixture))
        {
            result.extend(self.preset_values(used.preset, fixture));
        }
        result.extend(look.values.get(&fixture).into_iter().flatten());
        result
    }

    /// Replaces the links to a preset with what it holds, so the look stays the same.
    fn unlink(&self, look: &mut Look, id: PresetId) {
        while let Some(index) = look.presets.iter().position(|used| used.preset == id) {
            let used = look.presets.remove(index);
            let mut covered = self.project.coverage(&used);
            for later in &look.presets[index..] {
                for (fixture, attributes) in self.project.coverage(later) {
                    if let Some(covered) = covered.get_mut(&fixture) {
                        covered.retain(|a| !attributes.contains(a));
                    }
                }
            }
            for (fixture, attributes) in covered {
                let values = self.preset_values(id, fixture);
                let target = look.values.entry(fixture).or_default();
                for attribute in attributes {
                    if let Some(value) = values.get(&attribute) {
                        target.entry(attribute).or_insert(*value);
                    }
                }
            }
            look.values.retain(|_, values| !values.is_empty());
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
        let covered = self.project.coverage(&used);
        for (fixture, attributes) in &covered {
            if let Some(values) = look.values.get_mut(fixture) {
                values.retain(|a, _| !attributes.contains(a));
            }
        }
        look.values.retain(|_, values| !values.is_empty());
        look.presets.retain_mut(|earlier| {
            if earlier.preset == used.preset && used.fixtures.is_superset(&earlier.fixtures) {
                return false;
            }
            let before = self.project.coverage(earlier);
            // A look preset may also carry effects, so only another use of it replaces it.
            if !self.is_look(earlier.preset) {
                earlier.fixtures.retain(|id| {
                    let (Some(old), Some(new)) = (before.get(id), covered.get(id)) else {
                        return true;
                    };
                    !old.is_subset(new)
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
        let linked: Vec<_> = look.presets.iter().map(|used| used.preset).collect();
        for id in linked.into_iter().filter(|id| self.is_look(*id)) {
            self.unlink(look, id);
        }
        for effect in &mut look.effects {
            let members = self.project.members(&effect.fixtures, &effect.groups);
            if members.iter().any(|id| fixtures.contains(id)) {
                effect.fixtures = members;
                effect.groups.clear();
            }
        }
        look.forget_fixtures(fixtures);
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
            let members = self.project.members(&effect.fixtures, &effect.groups);
            let moved = members.iter().map(|id| (*id, self.uses(&effect, *id)));
            let moved = moved.collect();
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
            let lights = self.project.fixtures.iter().filter_map(|fixture| {
                let all = self.project.mode_of(fixture)?.defaults().into_keys();
                let others = all.chain([Attribute::Dimmer]);
                Some((
                    fixture.id,
                    others.filter(|a| !attributes.contains(a)).collect(),
                ))
            });
            let others = lights.collect();
            self.let_go(&others);
        }
        let added = self.add_step(id, None, StepTiming::default());
        self.programmer = whole;
        added
    }

    /// Takes these attributes of these lights out of the programmer. What it holds besides them
    /// stays the same.
    pub fn let_go(&mut self, taken: &Reach) {
        let mut look = std::mem::take(&mut self.programmer);
        let linked: Vec<_> = look.presets.iter().map(|used| used.preset).collect();
        for id in linked.into_iter().filter(|id| self.is_look(*id)) {
            let touches = |used: &PresetUse| {
                used.preset == id && self.members_of(used).any(|id| taken.contains_key(&id))
            };
            if look.presets.iter().any(touches) {
                self.unlink(&mut look, id);
            }
        }
        for at in (0..look.presets.len()).rev() {
            for (id, attributes) in self.project.coverage(&look.presets[at]) {
                let Some(taken) = taken.get(&id).filter(|t| !t.is_disjoint(&attributes)) else {
                    continue;
                };
                if self.is_look(look.presets[at].preset) {
                    continue;
                }
                look.presets[at].fixtures.remove(&id);
                // The rest of the preset turns into values, unless a later preset wins.
                let later = look.presets[at + 1..].iter();
                let later: BTreeSet<_> = later
                    .filter_map(|used| self.project.coverage(used).remove(&id))
                    .flatten()
                    .collect();
                let values = self.preset_values(look.presets[at].preset, id);
                for (attribute, value) in values {
                    if !taken.contains(&attribute) && !later.contains(&attribute) {
                        let own = look.values.entry(id).or_default();
                        own.entry(attribute).or_insert(value);
                    }
                }
            }
        }
        look.presets
            .retain(|used| !used.fixtures.is_empty() || self.is_look(used.preset));
        look.values.retain(|id, values| {
            values.retain(|a, _| !taken.get(id).is_some_and(|taken| taken.contains(a)));
            !values.is_empty()
        });
        look.effects = self.let_go_of_effects(std::mem::take(&mut look.effects), taken, None);
        self.programmer = look;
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
            for id in &members {
                let uses = self.uses(&effect, *id);
                let left: BTreeSet<_> = match taken.get(id) {
                    Some(taken) => uses.difference(taken).copied().collect(),
                    None => uses.clone(),
                };
                if left == uses {
                    kept.push(*id);
                } else if !left.is_empty() {
                    split.entry(left).or_default().push(*id);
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
            if kept.len() < members.len() {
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

    /// What an effect moves on one light.
    fn uses(&self, effect: &Effect, id: FixtureId) -> BTreeSet<Attribute> {
        let fixture = self.project.fixture(id);
        let Some(mode) = fixture.and_then(|f| self.project.mode_of(f)) else {
            return BTreeSet::new();
        };
        let all = mode.defaults();
        let colours = || all.keys().filter(|a| a.is_colour() || a.is_filter());
        match &effect.kind {
            EffectKind::Colour { .. } => colours().copied().collect(),
            EffectKind::Curve { curves, .. } => {
                let moved = curves.iter().map(|curve| curve.attribute);
                moved
                    .filter(|a| {
                        all.contains_key(a)
                            || (*a == Attribute::Dimmer && colours().next().is_some())
                    })
                    .collect()
            }
            EffectKind::Position { .. } => {
                let moved = [Attribute::Pan, Attribute::Tilt].into_iter();
                moved.filter(|a| all.contains_key(a)).collect()
            }
        }
    }

    /// The lights that a preset in a look changes, with its values or its effects.
    fn members_of<'a>(&'a self, used: &'a PresetUse) -> impl Iterator<Item = FixtureId> + 'a {
        let effects = match self.project.preset(used.preset).map(|p| &p.kind) {
            Some(PresetKind::Look { look }) => &look.effects[..],
            _ => &[],
        };
        let moved = effects
            .iter()
            .flat_map(|e| self.project.members(&e.fixtures, &e.groups));
        self.project.coverage(used).into_keys().chain(moved)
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
                look.values.entry(fixture).or_default().extend(values);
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
