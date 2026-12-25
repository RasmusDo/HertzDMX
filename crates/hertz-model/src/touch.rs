//! Pages for the touch screen, with buttons and faders that the user placed. They are part of the show.

use crate::{
    Action, ButtonMode, FixtureId, GroupId, Layer, MasterId, MasterKind, PaletteId, PresetId,
    Project, SceneId, TimelineId, MAIN_MASTER,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

pub type TouchPageId = u32;
pub type TouchItemId = u32;

/// Every page is a grid of this size, stretched over the screen it is shown on.
pub const TOUCH_COLUMNS: u8 = 16;
pub const TOUCH_ROWS: u8 = 9;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchPage {
    #[serde(default)]
    pub id: TouchPageId,
    pub name: String,
    /// The last one is on top.
    #[serde(default)]
    pub items: Vec<TouchItem>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchItem {
    /// Unique within its page.
    pub id: TouchItemId,
    /// The left and top cell it covers, from 0.
    pub x: u8,
    pub y: u8,
    pub width: u8,
    pub height: u8,
    /// Empty shows the name of what it controls.
    #[serde(default)]
    pub label: String,
    /// An angle on the color wheel. Empty uses the normal color.
    #[serde(default)]
    pub hue: Option<u16>,
    pub content: TouchContent,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TouchContent {
    /// A fader for an action with a level, and a button for any other.
    Control {
        /// A preset without fixtures is for the selected ones.
        action: Action,
        #[serde(default)]
        button: ButtonMode,
    },
    /// The stage view, to see the lights and select them.
    Stage,
    /// Only shows its label.
    Text,
}

impl TouchPage {
    pub fn is_valid(&self) -> bool {
        let mut ids = BTreeSet::from([0]);
        self.items
            .iter()
            .all(|item| ids.insert(item.id) && item.is_on_the_page())
    }

    fn keep(&mut self, keep: impl Fn(&mut Action) -> bool) {
        self.items.retain_mut(|item| match &mut item.content {
            TouchContent::Control { action, .. } => keep(action),
            TouchContent::Stage | TouchContent::Text => true,
        });
    }

    /// Removes a control when all its fixtures are gone. Without any, it would act on others.
    pub fn forget_fixtures(&mut self, gone: &BTreeSet<FixtureId>) {
        self.keep(|action| {
            let had_lights = action.has_lights();
            action.forget_fixtures(gone);
            !had_lights || action.has_lights()
        });
    }

    pub fn forget_group(&mut self, group: GroupId, members: &[FixtureId]) {
        self.keep(|action| {
            let had_lights = action.has_lights();
            action.forget_group(group, members);
            !had_lights || action.has_lights()
        });
    }

    pub fn forget_preset(&mut self, gone: PresetId) {
        self.keep(|action| !action.uses_preset(gone));
    }

    pub fn forget_scene(&mut self, gone: SceneId) {
        self.keep(|action| !action.uses_scene(gone));
    }

    pub fn forget_timeline(&mut self, gone: TimelineId) {
        self.keep(|action| !action.uses_timeline(gone));
    }

    pub fn forget_palette(&mut self, gone: PaletteId) {
        self.keep(|action| !action.uses_palette(gone));
    }

    pub fn forget_master(&mut self, gone: MasterId) {
        self.keep(|action| !action.uses_master(gone));
    }

    /// Removes the buttons for any other mapping layer.
    pub fn keep_layers(&mut self, layers: &[Layer]) {
        self.keep(|action| match action {
            Action::Layer { layer } => layers.iter().any(|l| l.id == *layer),
            _ => true,
        });
    }
}

impl Project {
    /// Whether everything an action is about is in the project.
    pub fn has_targets(&self, action: &Action) -> bool {
        let master = |id: MasterId, right: fn(&MasterKind) -> bool| {
            self.masters.iter().any(|m| m.id == id && right(&m.kind))
        };
        let lights = |fixtures: &[FixtureId], groups: &[GroupId]| {
            // A zone that the light has no longer, after a change of its mode, can come back.
            fixtures
                .iter()
                .all(|id| self.fixture(crate::fixture_of(*id)).is_some())
                && groups
                    .iter()
                    .all(|id| self.groups.iter().any(|g| g.id == *id))
        };
        match action {
            Action::Level {
                fixtures, groups, ..
            } => lights(fixtures, groups),
            Action::Preset {
                preset,
                fixtures,
                groups,
            } => self.preset(*preset).is_some() && lights(fixtures, groups),
            Action::Scene { scene }
            | Action::NextStep { scene }
            | Action::PauseScene { scene }
            | Action::SceneLevel { scene } => self.scene(*scene).is_some(),
            Action::Timeline { timeline } => self.timeline(*timeline).is_some(),
            Action::GroupMaster { master: id } => {
                master(*id, |kind| matches!(kind, MasterKind::Group { .. }))
            }
            Action::Speed { master: id } => {
                *id == MAIN_MASTER || master(*id, |kind| matches!(kind, MasterKind::Speed))
            }
            Action::TapTempo { master: id }
            | Action::SyncBeat { master: id }
            | Action::DoubleTempo { master: id }
            | Action::HalfTempo { master: id } => {
                *id == MAIN_MASTER || master(*id, |kind| matches!(kind, MasterKind::Beat))
            }
            Action::Palette { palette } => {
                *palette == 0 || self.palettes.iter().any(|p| p.id == *palette)
            }
            Action::Layer { layer } => self.controls.layers.iter().any(|l| l.id == *layer),
            Action::Blackout
            | Action::GrandMaster
            | Action::ClearProgrammer
            | Action::Undo
            | Action::Redo
            | Action::Blind
            | Action::StopAll
            | Action::PauseTimeline
            | Action::Visuals => true,
        }
    }
}

impl TouchItem {
    fn is_on_the_page(&self) -> bool {
        let fits = |start: u8, size: u8, limit: u8| {
            size > 0 && u16::from(start) + u16::from(size) <= u16::from(limit)
        };
        fits(self.x, self.width, TOUCH_COLUMNS)
            && fits(self.y, self.height, TOUCH_ROWS)
            && self.hue.is_none_or(|hue| hue < 360)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn page(items: serde_json::Value) -> TouchPage {
        serde_json::from_value(json!({ "id": 1, "name": "Main", "items": items })).unwrap()
    }

    fn item(id: u32, action: serde_json::Value) -> serde_json::Value {
        json!({ "id": id, "x": 0, "y": 0, "width": 2, "height": 1,
            "content": { "type": "control", "action": action } })
    }

    #[test]
    fn items_stay_on_the_page_and_have_their_own_number() {
        let blackout = json!({ "type": "blackout" });
        let good = item(1, blackout.clone());
        assert!(page(json!([good, item(2, blackout.clone())])).is_valid());
        assert!(!page(json!([good, good])).is_valid());
        assert!(!page(json!([item(0, blackout)])).is_valid());
        for (key, value) in [("x", 15), ("y", 9), ("width", 0), ("hue", 360)] {
            let mut bad = good.clone();
            bad[key] = value.into();
            assert!(!page(json!([bad])).is_valid(), "{key}");
        }
    }

    #[test]
    fn a_control_goes_when_nothing_is_left_of_what_it_was_for() {
        let level = |fixtures: &[u32], groups: &[u32]| json!({ "type": "level", "fixtures": fixtures, "groups": groups, "attribute": "dimmer" });
        let mut page = page(json!([
            item(1, level(&[1, 2], &[])),
            item(2, level(&[1], &[])),
            item(3, level(&[], &[7])),
            item(4, json!({ "type": "preset", "preset": 3 })),
        ]));
        page.forget_fixtures(&[1].into());
        let left = |page: &TouchPage| page.items.iter().map(|i| i.id).collect::<Vec<_>>();
        // A preset for the selected lights never had its own.
        assert_eq!(left(&page), [1, 3, 4]);
        page.forget_group(7, &[5, 6]);
        assert_eq!(left(&page), [1, 3, 4]);
        page.forget_fixtures(&[5, 6].into());
        page.forget_preset(3);
        assert_eq!(left(&page), [1]);
    }
}
