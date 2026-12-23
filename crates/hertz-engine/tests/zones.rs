//! Zones of a light used by themselves, with the strobe that has a white bar and segments.

// The other tests use the rest of it.
#[allow(dead_code)]
mod stage;

use hertz_model::{zone_id, Project};
use serde_json::{json, Value};
use stage::{ms, Stage};

const STROBE: &str = "varytec/colors-nervestrobe-hp";
/// The mode with two halves: bar dimmer, strobe and flash length, then dimmer, strobe, two times
/// red, green, blue and white, and the programs.
const HALVES: usize = 3;
const BAR: u32 = 1;
const TOP: u32 = 2;
const BOTTOM: u32 = 3;

fn strobes(count: usize) -> Stage {
    let mut stage = Stage::new(&[]);
    stage.patch(STROBE, HALVES, count);
    stage
}

fn zone(light: u32, zone: u32) -> u32 {
    zone_id(light, zone as u16)
}

/// What the bar and both halves show, as red, green, blue and white after the dimmer.
fn seen(stage: &Stage, light: usize) -> [[u8; 4]; 3] {
    let dmx: [u8; 64] = stage.dmx();
    let dmx = &dmx[(light - 1) * 16..];
    let after =
        |value: u8, dimmer: u8| (f32::from(value) * f32::from(dimmer) / 255.0).round() as u8;
    let half = |from: usize| std::array::from_fn(|i| after(dmx[from + i], dmx[3]));
    [[0, 0, 0, dmx[0]], half(5), half(9)]
}

fn values(stage: &Stage, id: u32) -> Value {
    json!(stage.show.snapshot().programmer.get(&id))
}

fn scene(stage: &mut Stage, name: &str) {
    stage.send(json!({ "type": "createScene", "name": name }));
    stage.send(json!({ "type": "clearProgrammer" }));
}

const DARK: [u8; 4] = [0; 4];

#[test]
fn a_light_sets_its_zones_and_a_zone_can_differ() {
    let mut stage = strobes(1);
    assert_eq!(seen(&stage, 1), [DARK; 3]);
    stage.set(
        1,
        json!({ "dimmer": 1.0, "red": 1.0, "green": 0.0, "blue": 0.0 }),
    );
    assert_eq!(
        seen(&stage, 1),
        [[0, 0, 0, 255], [255, 0, 0, 0], [255, 0, 0, 0]]
    );

    stage.set(zone(1, BAR), json!({ "dimmer": 0.0 }));
    stage.set(
        zone(1, BOTTOM),
        json!({ "red": 0.0, "blue": 1.0, "dimmer": 0.4 }),
    );
    assert_eq!(seen(&stage, 1), [DARK, [255, 0, 0, 0], [0, 0, 102, 0]]);
    let live = &stage.frame().fixtures[0];
    assert_eq!(live.zones[2].colour, [0.0, 0.0, 1.0]);
    assert_eq!((live.intensity, live.zones[0].intensity), (1.0, 0.0));

    // A new value for the whole light wins over the old one of the zone.
    stage.send(json!({
        "type": "setValues", "fixtures": [1], "gesture": 1, "values": { "blue": 0.0, "red": 1.0 },
    }));
    assert_eq!(seen(&stage, 1)[2], [102, 0, 0, 0]);
    assert_eq!(values(&stage, zone(1, BOTTOM)), json!({ "dimmer": 0.4f32 }));
    stage.send(json!({ "type": "undo" }));
    assert_eq!(seen(&stage, 1)[2], [0, 0, 102, 0]);
}

#[test]
fn masters_and_highlight_reach_single_zones() {
    let mut stage = strobes(1);
    stage.set(1, json!({ "dimmer": 1.0, "green": 0.0, "blue": 0.0 }));
    let master = |fixtures: &[u32]| {
        json!({ "type": "saveMaster", "master": {
            "id": 0, "name": "Zone", "kind": { "type": "group", "fixtures": fixtures },
        } })
    };
    stage.send(master(&[zone(1, TOP)]));
    stage.send(json!({ "type": "setGroupMaster", "master": 1, "value": 0.2 }));
    stage.send(json!({ "type": "setGrandMaster", "value": 0.5 }));
    assert_eq!(
        seen(&stage, 1),
        [[0, 0, 0, 128], [26, 0, 0, 0], [128, 0, 0, 0]]
    );
    // The light and its zone in one master count once.
    stage.send(master(&[1, zone(1, TOP)]));
    stage.send(json!({ "type": "setGroupMaster", "master": 2, "value": 0.5 }));
    assert_eq!(seen(&stage, 1)[1], [13, 0, 0, 0]);
    stage.send(json!({ "type": "setBlackout", "on": true }));
    assert_eq!(seen(&stage, 1), [DARK; 3]);
    stage.send(json!({ "type": "setBlackout", "on": false }));

    let mut stage = strobes(2);
    stage.send(json!({ "type": "setHighlight", "fixtures": [zone(1, BAR)] }));
    assert_eq!(seen(&stage, 1), [[0, 0, 0, 255], DARK, DARK]);
    assert_eq!(seen(&stage, 2), [DARK; 3]);
    stage.send(json!({ "type": "setHighlight", "fixtures": [2] }));
    assert_eq!(seen(&stage, 2), [[0, 0, 0, 255], [255; 4], [255; 4]]);
}

#[test]
fn the_whole_light_takes_one_step_unless_an_effect_uses_zones() {
    let effect = |fixtures: &[u32], zones: bool| {
        json!({
            "fixtures": fixtures, "zones": zones,
            "phase": { "start": 0.0, "spread": 360.0 },
            "pattern": { "direction": "picked", "mirror": false, "together": 1, "repeat": 0 },
            "kind": {
                "type": "curve", "duration": ms(1200), "loop": true,
                "curves": [{ "attribute": "dimmer", "points": [
                    { "x": 0.0, "y": 1.0, "line": { "type": "hold" } },
                    { "x": 0.16, "y": 0.0, "line": { "type": "hold" } },
                ] }],
            },
        })
    };
    let lit = |stage: &Stage| {
        let both = [seen(stage, 1), seen(stage, 2)].concat();
        both.iter()
            .map(|zone| zone.iter().any(|v| *v > 0))
            .collect::<Vec<_>>()
    };
    let mut stage = strobes(2);
    stage.effect(effect(&[1, 2], false));
    assert_eq!(lit(&stage), [true, true, true, false, false, false]);
    // Zones that were picked by themselves still go together with their light.
    let mut stage = strobes(2);
    stage.effect(effect(&[zone(1, BAR), 2, zone(1, TOP)], false));
    assert_eq!(lit(&stage), [true, true, false, false, false, false]);

    let mut stage = strobes(2);
    stage.effect(effect(&[1, 2], true));
    for step in 0..6 {
        let expected: Vec<_> = (0..6).map(|i| i == step).collect();
        assert_eq!(lit(&stage), expected);
        stage.wait(200);
    }
}

#[test]
fn each_light_can_run_the_pattern_through_its_own_zones() {
    let lit = |inside: Value| {
        let mut stage = strobes(2);
        stage.effect(json!({
            "fixtures": [1, 2], "zones": true,
            "phase": { "start": 0.0, "spread": 360.0 },
            "pattern": { "direction": "picked", "inside": inside },
            "kind": {
                "type": "curve", "duration": ms(1200), "loop": true,
                "curves": [{ "attribute": "dimmer", "points": [
                    { "x": 0.0, "y": 1.0, "line": { "type": "hold" } },
                    { "x": 0.33, "y": 0.0, "line": { "type": "hold" } },
                ] }],
            },
        }));
        let mut rounds = Vec::new();
        for _ in 0..3 {
            let on = |light| {
                let zones = seen(&stage, light);
                zones.iter().position(|zone| zone.iter().any(|v| *v > 0))
            };
            rounds.push([on(1), on(2)].map(|zone| zone.expect("one zone is lit")));
            stage.wait(400);
        }
        rounds
    };
    assert_eq!(lit(json!({})), [[0, 0], [1, 1], [2, 2]]);
    assert_eq!(lit(json!({ "alternate": true })), [[0, 2], [1, 1], [2, 0]]);
    // Two lights share the offset, so the second one is a third of a round behind.
    assert_eq!(lit(json!({ "offset": 240.0 })), [[0, 2], [1, 0], [2, 1]]);
}

#[test]
fn colours_reach_the_white_bar_only_as_white() {
    let colour = |colour: [f32; 3]| {
        json!({
            "fixtures": [1],
            "kind": { "type": "colour", "colours": [colour], "delay": ms(100), "fade": ms(0) },
        })
    };
    for (given, bar) in [([1.0, 0.0, 0.0], 0), ([1.0, 1.0, 1.0], 255)] {
        let mut stage = strobes(1);
        stage.set(1, json!({ "dimmer": 1.0 }));
        stage.effect(colour(given));
        let expected = given.map(|v| (v * 255.0) as u8);
        assert_eq!(seen(&stage, 1)[0], [0, 0, 0, bar]);
        assert_eq!(seen(&stage, 1)[1][..3], expected);
    }
}

#[test]
fn a_scene_on_one_zone_only_takes_that_zone() {
    let mut stage = strobes(1);
    stage.set(
        zone(1, TOP),
        json!({ "red": 0.0, "green": 1.0, "blue": 0.0, "dimmer": 1.0 }),
    );
    scene(&mut stage, "Green top");
    stage.set(
        1,
        json!({ "dimmer": 1.0, "red": 1.0, "green": 0.0, "blue": 0.0, "strobe": 0.5 }),
    );
    let strobe = stage.dmx::<16>()[4];
    stage.send(json!({ "type": "go", "scene": 1 }));
    stage.wait(1000);
    assert_eq!(
        seen(&stage, 1),
        [[0, 0, 0, 255], [0, 255, 0, 0], [255, 0, 0, 0]]
    );
    // What belongs to no zone stays in the programmer too.
    assert_eq!(stage.dmx::<16>()[4], strobe);
    assert_eq!(values(&stage, 1), json!({ "strobe": 0.5f32 }));
    stage.send(json!({ "type": "undo" }));
    assert_eq!(values(&stage, 1)["red"], 1.0);
}

#[test]
fn an_effect_on_the_light_goes_on_in_the_other_zones() {
    for zones in [false, true] {
        let mut stage = strobes(2);
        stage.set(zone(1, TOP), json!({ "dimmer": 0.2 }));
        scene(&mut stage, "Dim top");
        stage.effect(json!({
            "fixtures": [1, 2], "zones": zones,
            "kind": {
                "type": "curve", "duration": ms(1000), "loop": true,
                "curves": [{ "attribute": "dimmer", "points": [{ "x": 0.0, "y": 1.0 }] }],
            },
        }));
        stage.send(json!({ "type": "go", "scene": 1 }));
        stage.wait(1000);
        let first = seen(&stage, 1);
        assert_eq!([first[0][3], first[1][0], first[2][0]], [255, 51, 255]);
        assert_eq!(seen(&stage, 2)[1][0], 255);
        let effects = stage.show.snapshot().programmer_effects;
        assert_eq!(effects.len(), 1);
        assert!(!effects[0].fixtures.contains(&zone(1, TOP)));
    }
}

#[test]
fn a_scene_on_the_light_ends_scenes_on_its_zones_and_the_other_way() {
    let running = |stage: &Stage| {
        let scenes = stage.frame().scenes;
        scenes.iter().map(|s| s.scene).collect::<Vec<_>>()
    };
    let mut stage = strobes(1);
    stage.set(1, json!({ "red": 0.5 }));
    scene(&mut stage, "Light");
    for part in [TOP, BOTTOM] {
        stage.set(zone(1, part), json!({ "red": 1.0 }));
        scene(&mut stage, "Zone");
    }
    stage.send(json!({ "type": "go", "scene": 2 }));
    stage.wait(1500);
    stage.send(json!({ "type": "go", "scene": 1 }));
    stage.wait(1500);
    assert_eq!(running(&stage), [1]);
    // One zone is not enough to cover the light. All that have red are.
    stage.send(json!({ "type": "go", "scene": 2 }));
    stage.wait(1500);
    assert_eq!(running(&stage), [1, 2]);
    stage.send(json!({ "type": "go", "scene": 3 }));
    stage.wait(1500);
    assert_eq!(running(&stage), [2, 3]);
}

#[test]
fn presets_work_on_zones_and_remember_them() {
    let preset = |name: &str| json!({ "name": name, "kind": { "type": "values", "values": {} } });
    let mut stage = strobes(2);
    // Another colour in the bottom half.
    stage.set(1, json!({ "red": 1.0, "green": 0.0, "blue": 0.0 }));
    stage.set(zone(1, BOTTOM), json!({ "red": 0.0, "blue": 1.0 }));
    let record = json!({
        "type": "recordPreset", "preset": preset("Two colors"), "fixtures": [1],
        "attributes": ["red", "green", "blue"],
    });
    stage.send(record);
    stage.send(json!({ "type": "clearProgrammer" }));
    stage.set(1, json!({ "dimmer": 1.0 }));
    stage.send(json!({ "type": "usePreset", "preset": 1, "fixtures": [1] }));
    assert_eq!(seen(&stage, 1)[1..], [[255, 0, 0, 0], [0, 0, 255, 0]]);

    // A preset on one zone wins over what the light has, and releasing it gives nothing back.
    stage.set(1, json!({ "red": 0.0, "green": 1.0, "blue": 0.0 }));
    stage.send(json!({ "type": "usePreset", "preset": 1, "fixtures": [zone(1, TOP)] }));
    assert_eq!(seen(&stage, 1)[1..], [[255, 0, 0, 0], [0, 255, 0, 0]]);

    // Deleting the preset keeps the look.
    stage.send(json!({ "type": "deletePreset", "preset": 1 }));
    assert_eq!(seen(&stage, 1)[1..], [[255, 0, 0, 0], [0, 255, 0, 0]]);
}

#[test]
fn a_preset_from_one_zone_does_not_colour_the_whole_light() {
    let record = |fixtures: &[u32]| {
        json!({
            "type": "recordPreset", "fixtures": fixtures,
            "preset": { "name": "Red", "kind": { "type": "values", "values": {} } },
        })
    };
    let mut stage = strobes(2);
    stage.set(
        zone(1, TOP),
        json!({ "red": 1.0, "green": 0.0, "blue": 0.0, "dimmer": 1.0 }),
    );
    stage.send(record(&[1]));
    stage.send(record(&[zone(1, TOP)]));
    stage.send(json!({ "type": "clearProgrammer" }));
    stage.send(json!({ "type": "usePreset", "preset": 1, "fixtures": [1] }));
    assert_eq!(seen(&stage, 1), [DARK, [255, 0, 0, 0], DARK]);
    // Recorded from the zone itself, it is a colour for anything.
    stage.send(json!({ "type": "usePreset", "preset": 2, "fixtures": [2] }));
    assert_eq!(seen(&stage, 2)[2], [255, 0, 0, 0]);
}

#[test]
fn a_look_preset_can_be_taken_apart_by_zone() {
    let mut stage = strobes(1);
    stage.set(
        1,
        json!({ "red": 1.0, "green": 0.0, "blue": 0.0, "dimmer": 1.0 }),
    );
    let look = json!({ "type": "look", "look": {} });
    stage.send(json!({
        "type": "recordPreset", "preset": { "name": "Red", "kind": look }, "fixtures": [],
    }));
    stage.send(json!({ "type": "clearProgrammer" }));
    stage.set(zone(1, TOP), json!({ "red": 0.0, "green": 1.0 }));
    scene(&mut stage, "Green top");
    stage.send(json!({ "type": "usePreset", "preset": 1 }));
    assert_eq!(seen(&stage, 1)[1], [255, 0, 0, 0]);
    stage.send(json!({ "type": "go", "scene": 1 }));
    stage.wait(1000);
    assert_eq!(seen(&stage, 1)[1..], [[0, 255, 0, 0], [255, 0, 0, 0]]);
}

#[test]
fn releasing_and_removing_know_about_zones() {
    let mut stage = strobes(2);
    stage.set(
        1,
        json!({ "dimmer": 1.0, "green": 0.0, "blue": 0.0, "strobe": 0.5 }),
    );
    stage.send(json!({ "type": "releaseProgrammer", "fixtures": [zone(1, TOP)] }));
    assert_eq!(seen(&stage, 1), [[0, 0, 0, 255], DARK, [255, 0, 0, 0]]);
    assert_eq!(values(&stage, 1)["strobe"], 0.5);
    stage.send(json!({ "type": "releaseProgrammer", "fixtures": [1] }));
    assert_eq!(stage.show.snapshot().programmer.len(), 0);

    let members = [zone(1, BAR), zone(2, BAR)];
    stage.send(json!({ "type": "saveGroup", "group": { "name": "Bars", "fixtures": members } }));
    stage.set(zone(1, BAR), json!({ "dimmer": 1.0 }));
    // A zone cannot be removed without its light.
    let before = stage.show.project().clone();
    stage.send(json!({ "type": "unpatch", "fixtures": [zone(1, BAR)] }));
    assert_eq!(*stage.show.project(), before);
    stage.send(json!({ "type": "unpatch", "fixtures": [1] }));
    let project = stage.show.project();
    assert_eq!(project.groups[0].fixtures, [zone(2, BAR)]);
    assert_eq!(stage.show.snapshot().programmer.len(), 0);
    stage.send(json!({ "type": "undo" }));
    assert_eq!(*stage.show.project(), before);
}

#[test]
fn a_mode_without_a_zone_ignores_it_until_it_is_back() {
    let mut stage = strobes(1);
    stage.set(zone(1, BOTTOM), json!({ "dimmer": 1.0 }));
    let set_mode = |mode: usize| json!({ "type": "setMode", "fixtures": [1], "mode": mode });
    stage.send(set_mode(0));
    // Only the strobe channel is not at 0, because it is open.
    assert_eq!(stage.dmx(), [0, 2, 0]);
    stage.send(set_mode(HALVES));
    assert_eq!(seen(&stage, 1)[2], [255, 255, 255, 0]);
}

#[test]
fn a_laser_has_no_zones() {
    let mut stage = strobes(1);
    stage.set(zone(1, BAR), json!({ "dimmer": 1.0 }));
    let mut project: Project = stage.show.project().clone();
    let laser = hertz_fixtures::builtin();
    let laser = laser
        .iter()
        .find(|p| p.id == "shehds/3w-rgb-laser")
        .unwrap();
    // Even a laser with several parts stays whole, so that its limits hold for all of it.
    let mut laser = laser.clone();
    laser.modes[0].pixels = vec![Default::default(), Default::default()];
    laser.modes[0].channels[0].pixel = Some(0);
    project.fixtures[0].profile_id = laser.id.clone();
    project.fixtures[0].mode = 0;
    project.profiles = vec![laser];
    let mut show = hertz_engine::Show::new(project);
    let mut send = |command: Value| {
        show.apply(serde_json::from_value(command).unwrap())
            .unwrap()
    };
    send(json!({ "type": "setLasers", "on": true }));
    send(json!({
        "type": "setValues", "fixtures": [zone(1, BAR)], "gesture": 1, "values": { "other1": 1.0 },
    }));
    send(json!({
        "type": "holdValues", "key": 1, "fixtures": [zone(1, BAR)], "values": { "other1": 1.0 },
    }));
    assert!(show.snapshot().programmer.is_empty());
    let frame = show.render();
    assert!(frame.fixtures[0].zones.is_empty());
    assert_eq!(frame.universes[&1][0], 0);
}

fn library(id: &str) -> hertz_model::FixtureProfile {
    let folder = std::env::temp_dir().join("hertz-no-own-fixtures");
    hertz_fixtures::Library::open(folder).get(id).unwrap()
}

#[test]
fn a_light_from_an_older_show_gets_zones_and_looks_the_same() {
    let new = library("ofl/uking/zq-b20-mini-spider-light");
    let mut old = new.clone();
    for mode in &mut old.modes {
        mode.pixels.clear();
        mode.channels.iter_mut().for_each(|c| c.pixel = None);
    }
    let mode = new.modes.iter().position(|m| m.zone_count() == 2).unwrap();
    let look =
        json!({ "dimmer": 0.5, "red": 1.0, "green": 0.2, "blue": 0.0, "white": 0.4, "tilt": 0.3 });
    let show = |profile: &hertz_model::FixtureProfile, id: &str| {
        let mut profile = profile.clone();
        profile.id = id.into();
        let mut stage = Stage::new(&[]);
        stage.send(json!({
            "type": "patch", "profile": profile, "mode": mode, "name": "", "count": 1,
            "universe": 1, "address": 1, "gap": 0, "overflow": false,
        }));
        stage.set(1, look.clone());
        stage
    };
    // Lights that the user adjusted are left alone, so this one still has no zones.
    let whole: [u8; 15] = show(&old, "custom/spider").dmx();
    let stage = show(&old, "ofl/spider");
    assert_eq!(stage.dmx(), whole);
    let opened = hertz_engine::Show::new(stage.show.project().clone());
    assert_eq!(opened.project().profiles[0].modes[mode].zone_count(), 2);
    assert!(!opened.snapshot().unsaved);
    assert_eq!(show(&new, "ofl/spider").dmx(), whole);
}

#[test]
fn an_adjusted_light_replaces_the_old_one_everywhere() {
    let mut stage = strobes(2);
    stage.set(2, json!({ "dimmer": 1.0, "red": 1.0 }));
    let mut changed = stage.show.project().profiles[0].clone();
    changed.id = "custom/mine".into();
    changed.modes[HALVES].channels.swap(5, 6);
    let adjust = |from: &str, profile: &hertz_model::FixtureProfile| json!({ "type": "adjust", "from": from, "profile": profile });
    let before = stage.dmx::<32>();
    stage.send(adjust(STROBE, &changed));
    let project = stage.show.project();
    assert_eq!(project.profiles.len(), 1);
    assert!(project
        .fixtures
        .iter()
        .all(|f| f.profile_id == "custom/mine"));
    let after = stage.dmx::<32>();
    assert_eq!(
        (before[16 + 5], before[16 + 6]),
        (after[16 + 6], after[16 + 5])
    );

    let mut try_to = |profile: &hertz_model::FixtureProfile| {
        let command = adjust("custom/mine", profile);
        let result = stage.show.apply(serde_json::from_value(command).unwrap());
        result.unwrap_err()
    };
    let mut longer = changed.clone();
    let channel = longer.modes[0].channels[0].clone();
    longer.modes[0].channels.push(channel);
    assert!(try_to(&longer).contains("keep its modes"));
    let mut laser = changed.clone();
    laser.categories = vec!["Laser".into()];
    assert!(try_to(&laser).contains("Lasers"));

    stage.send(json!({ "type": "undo" }));
    assert_eq!(stage.show.project().fixtures[0].profile_id, STROBE);
    assert_eq!(stage.dmx::<32>(), before);
}

#[test]
fn limits_also_reach_the_light_from_before_it_was_adjusted() {
    let mut stage = strobes(1);
    let mut changed = stage.show.project().profiles[0].clone();
    changed.id = "custom/mine".into();
    stage.send(json!({ "type": "adjust", "from": STROBE, "profile": changed }));
    let limits = serde_json::to_value(hertz_model::LaserLimits::default()).unwrap();
    stage.send(json!({ "type": "setLimits", "fixtures": [1], "limits": limits }));
    let refused = json!({ "type": "adjust", "from": "custom/mine", "profile": changed });
    let refused = stage.show.apply(serde_json::from_value(refused).unwrap());
    assert!(refused.unwrap_err().contains("Lasers"));
    stage.send(json!({ "type": "undo" }));
    let light = &stage.show.project().fixtures[0];
    assert_eq!(light.profile_id, STROBE);
    assert!(light.limits.is_some());
}

#[test]
fn a_trial_shows_a_mode_that_is_not_saved_yet() {
    let mut stage = strobes(2);
    let mode = stage.show.project().profiles[0].modes[HALVES].clone();
    let saved = stage.show.project().clone();
    let try_out = |mode: &hertz_model::Mode, zone: Option<u16>, levels: Value| {
        json!({ "type": "setTrial", "trial": {
            "fixture": 1, "mode": mode, "zone": zone, "levels": levels,
        } })
    };
    stage.set(2, json!({ "dimmer": 1.0 }));
    let other = seen(&stage, 2);

    stage.send(try_out(&mode, Some(TOP as u16), json!([])));
    assert_eq!(seen(&stage, 1), [DARK, [255; 4], DARK]);
    stage.send(try_out(&mode, Some(BAR as u16), json!([])));
    assert_eq!(seen(&stage, 1), [[0, 0, 0, 255], DARK, DARK]);
    // Two channels change places in the light that is being adjusted.
    let mut swapped = mode.clone();
    let (first, second) = (mode.channels[5].pixel, mode.channels[9].pixel);
    (swapped.channels[5].pixel, swapped.channels[9].pixel) = (second, first);
    stage.send(try_out(&swapped, Some(TOP as u16), json!([])));
    assert_eq!(seen(&stage, 1)[1], [0, 255, 255, 255]);

    // One channel by itself, with everything open that could hide it.
    stage.send(try_out(&mode, None, json!([[6, 200]])));
    assert_eq!(seen(&stage, 1)[1], [0, 200, 0, 0]);
    assert_eq!(seen(&stage, 2), other, "no other light changes");
    stage.send(json!({ "type": "setBlackout", "on": true }));
    assert!(stage.dmx::<16>()[5..].iter().all(|byte| *byte == 0));
    stage.send(json!({ "type": "setBlackout", "on": false }));

    stage.send(json!({ "type": "setTrial", "trial": null }));
    assert_eq!(seen(&stage, 1)[1][1], 0);
    assert_eq!(*stage.show.project(), saved);
}

#[test]
fn a_laser_cannot_be_tried() {
    let mut stage = Stage::new(&[]);
    stage.patch("shehds/3w-rgb-laser", 0, 1);
    let mode = stage.show.project().profiles[0].modes[0].clone();
    let trial = json!({ "type": "setTrial", "trial": {
        "fixture": 1, "mode": mode, "zone": 0, "levels": [[0, 255]],
    } });
    let refused = stage.show.apply(serde_json::from_value(trial).unwrap());
    assert!(refused.unwrap_err().contains("laser"));

    // Nor when it becomes one while it is being tried.
    let mut stage = strobes(1);
    let mode = stage.show.project().profiles[0].modes[HALVES].clone();
    stage.send(json!({ "type": "setTrial", "trial": {
        "fixture": 1, "mode": mode, "zone": 0, "levels": [[0, 255]],
    } }));
    assert_eq!(stage.dmx::<1>(), [255]);
    let limits = serde_json::to_value(hertz_model::LaserLimits::default()).unwrap();
    stage.send(json!({ "type": "setLimits", "fixtures": [1], "limits": limits }));
    assert_eq!(stage.dmx::<1>(), [0]);
}

#[test]
fn an_effect_notices_when_its_group_changes() {
    let mut stage = strobes(3);
    let group = |id: u32, lights: &[u32]| {
        json!({ "type": "saveGroup", "group": {
            "id": id, "name": "A", "fixtures": lights,
        } })
    };
    stage.send(group(0, &[1, 2]));
    let id = stage.show.project().groups[0].id;
    stage.effect(json!({
        "fixtures": [], "groups": [id],
        "kind": {
            "type": "curve", "duration": ms(1000), "loop": true,
            "curves": [{ "attribute": "dimmer", "points": [{ "x": 0.0, "y": 1.0 }] }],
        },
    }));
    let lit = |stage: &Stage| [1, 2, 3].map(|light| seen(stage, light)[0][3] > 0);
    assert_eq!(lit(&stage), [true, true, false]);
    stage.send(group(id, &[2, 3]));
    assert_eq!(lit(&stage), [false, true, true]);
    stage.send(json!({ "type": "undo" }));
    assert_eq!(lit(&stage), [true, true, false]);
}
