//! Nothing in a show can push a laser over its limits or turn it on by itself.

// The other tests use the rest of it.
#[allow(dead_code)]
mod stage;

use hertz_model::{Attribute, FixtureProfile, OtherId, Project};
use serde_json::{json, Value};
use stage::{ms, Stage};

fn library(id: &str) -> FixtureProfile {
    hertz_fixtures::Library::open("no such folder")
        .get(id)
        .unwrap()
}

/// The 3W laser from Shehds as fixture 1, in the mode with 12 or 25 channels.
fn stage(mode: usize) -> Stage {
    let mut stage = Stage::new(&[]);
    patch(&mut stage, library("shehds/3w-rgb-laser"), mode, Some(1));
    stage
}

fn patch(stage: &mut Stage, profile: FixtureProfile, mode: usize, address: Option<u16>) {
    stage.send(json!({
        "type": "patch", "profile": profile, "mode": mode, "name": "", "count": 1,
        "universe": 1, "address": address,
    }));
}

fn lasers(on: bool) -> Value {
    json!({ "type": "setLasers", "on": on })
}

fn limits(change: Value) -> Value {
    let mut limits = json!({
        "size": 0.5, "sizeDirection": "higherIsLarger", "brightness": 0.5,
        "pan": [0.25, 0.75], "tilt": [0.25, 0.75], "programs": false,
    });
    for (key, value) in change.as_object().unwrap() {
        limits[key] = value.clone();
    }
    json!({ "type": "setLimits", "fixtures": [1], "limits": limits })
}

/// Manual control is 42 to 83 on channel 1.
const ON: f32 = 62.0 / 255.0;

fn everything(value: f32) -> Value {
    let laser = library("shehds/3w-rgb-laser");
    let keys = laser.modes[1].defaults().into_keys();
    serde_json::to_value(keys.map(|a| (a, value)).collect::<hertz_model::Values>()).unwrap()
}

/// Position, size and program channels of the long mode are where the default limits allow them.
fn assert_inside(bytes: &[u8]) {
    assert!(
        matches!(bytes[0], 0..=83 | 252..=255),
        "a program runs: {bytes:?}"
    );
    // Horizontal and vertical movement of both patterns.
    for slot in [7, 8, 19, 20] {
        let byte = bytes[slot - 1];
        assert!((33..=95).contains(&byte), "outside the area: {bytes:?}");
    }
    // The direction of the size is not known yet, so it stays in the middle.
    for slot in [9, 21] {
        let byte = bytes[slot - 1];
        assert!((31..=32).contains(&byte), "wrong size: {bytes:?}");
    }
}

#[test]
fn a_laser_is_dark_until_it_is_allowed_and_turned_on() {
    let mut stage = stage(0);
    assert_eq!(stage.dmx::<1>(), [0]);
    stage.send(lasers(true));
    assert_eq!(stage.dmx::<1>(), [0]);
    stage.set(1, json!({ "other1": ON }));
    assert_eq!(stage.dmx::<1>(), [62]);
    assert!(stage.frame().fixtures[0].intensity > 0.0);

    for (dark, light) in [
        (lasers(false), lasers(true)),
        (
            json!({ "type": "setBlackout", "on": true }),
            json!({ "type": "setBlackout", "on": false }),
        ),
        (
            json!({ "type": "setGrandMaster", "value": 0.0 }),
            json!({ "type": "setGrandMaster", "value": 1.0 }),
        ),
        (json!({ "type": "stopAll" }), lasers(true)),
    ] {
        stage.send(dark);
        assert_eq!(stage.dmx::<1>(), [0]);
        assert_eq!(stage.frame().fixtures[0].intensity, 0.0);
        stage.send(light);
        assert_eq!(stage.dmx::<1>(), [62]);
    }
}

#[test]
fn a_cut_laser_stays_dark_through_highlight_flash_and_scenes() {
    let mut stage = stage(1);
    stage.set(1, json!({ "other1": ON }));
    stage.send(json!({ "type": "createScene", "name": "Laser" }));
    stage.send(json!({ "type": "go", "scene": 1 }));
    stage.send(json!({ "type": "setHighlight", "fixtures": [1] }));
    stage.send(json!({
        "type": "holdValues", "key": 1, "fixtures": [1], "values": everything(1.0),
    }));
    stage.wait(100);
    assert_eq!(stage.dmx::<1>(), [0]);
    stage.send(json!({ "type": "undo" }));
    assert_eq!(stage.dmx::<1>(), [0]);
}

#[test]
fn no_source_crosses_the_limits() {
    let looks = (0..=64).map(|i| i as f32 / 64.0);
    let mut stage = stage(1);
    stage.send(lasers(true));
    for value in looks {
        stage.set(1, everything(value));
        assert_inside(&stage.dmx::<25>());
        stage.send(json!({ "type": "clearProgrammer" }));
        stage.send(json!({
            "type": "holdValues", "key": 1, "fixtures": [1], "values": everything(value),
        }));
        assert_inside(&stage.dmx::<25>());
        stage.send(json!({ "type": "setHighlight", "fixtures": [1] }));
        assert_inside(&stage.dmx::<25>());
        stage.send(json!({ "type": "setHighlight", "fixtures": [] }));
        stage.send(json!({ "type": "releaseValues", "key": 1 }));
    }
    // An effect that sweeps the whole range, on a light that hangs upside down.
    stage.send(json!({
        "type": "setOrientation", "fixtures": [1],
        "orientation": { "invertPan": true, "invertTilt": true, "swap": true },
    }));
    stage.effect(json!({
        "fixtures": [1],
        "kind": {
            "type": "position", "duration": ms(1000),
            "path": { "shape": { "type": "circle" }, "size": [1.0, 1.0], "center": [0.5, 0.5] },
        },
    }));
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..40 {
        stage.wait(25);
        let bytes = stage.dmx::<25>();
        assert_inside(&bytes);
        seen.insert(bytes[6]);
    }
    assert!(seen.contains(&33) && seen.contains(&95), "{seen:?}");
}

#[test]
fn the_size_holds_both_ways_until_its_direction_is_known() {
    let mut stage = stage(0);
    stage.send(lasers(true));
    let sizes = |stage: &mut Stage| {
        [0.0, 1.0].map(|size| {
            stage.set(1, json!({ "zoom": size }));
            stage.dmx::<9>()[8]
        })
    };
    let at = |direction: &str| limits(json!({ "size": 0.75, "sizeDirection": direction }));
    stage.send(at("unknown"));
    assert_eq!(sizes(&mut stage), [16, 47]);
    stage.send(at("higherIsLarger"));
    assert_eq!(sizes(&mut stage), [0, 47]);
    stage.send(at("higherIsSmaller"));
    assert_eq!(sizes(&mut stage), [16, 63]);
}

#[test]
fn programs_of_the_laser_need_permission() {
    let mut stage = stage(0);
    stage.send(lasers(true));
    // Auto animations, and a size that keeps growing.
    stage.set(1, json!({ "other1": 0.4, "other9": 0.6 }));
    assert_eq!(stage.dmx::<1>(), [0]);
    assert!(stage.dmx::<9>()[8] < 64);
    stage.send(limits(json!({ "programs": true })));
    assert_eq!(stage.dmx::<1>(), [102]);
    assert_eq!(stage.dmx::<9>()[8], 153);
}

#[test]
fn undo_never_loosens_a_limit() {
    let mut stage = stage(0);
    stage.set(1, json!({ "other1": ON }));
    stage.send(limits(json!({ "size": 0.1 })));
    stage.set(1, json!({ "zoom": 1.0 }));
    stage.send(json!({ "type": "undo" }));
    stage.send(json!({ "type": "undo" }));
    let size = |stage: &Stage| stage.show.project().fixtures[0].limits.unwrap().size;
    assert_eq!(size(&stage), 0.1);
    stage.send(json!({ "type": "redo" }));
    assert_eq!(size(&stage), 0.1);
    let broken = limits(json!({ "pan": [0.8, 0.2] }));
    assert!(stage.try_send(broken).is_err());
    assert_eq!(size(&stage), 0.1);
}

#[test]
fn another_light_on_the_same_addresses_cannot_change_a_laser() {
    let mut stage = stage(0);
    let dimmer = library("generic/dimmer");
    patch(&mut stage, dimmer, 0, Some(1));
    stage.set(2, json!({ "dimmer": 1.0 }));
    stage.send(lasers(true));
    assert_eq!(stage.dmx::<1>(), [0]);
}

#[test]
fn opening_a_show_cuts_the_lasers_and_gives_old_ones_limits() {
    let mut stage = stage(0);
    stage.send(lasers(true));
    let mut old: Project = stage.show.project().clone();
    old.fixtures[0].limits = None;
    let show = hertz_engine::Show::new(old.clone());
    assert!(!show.snapshot().lasers && !show.snapshot().unsaved);
    assert!(show.project().fixtures[0].limits.is_some());
    let show = hertz_engine::Show::restore(old.clone(), Default::default(), old);
    assert!(!show.snapshot().lasers && !show.snapshot().unsaved);
}

/// Colors and dimmers of other lasers are capped, also where a strobe shares the dimmer channel.
#[test]
fn brightness_is_capped_where_the_laser_can_be_dimmed() {
    let mut stage = Stage::new(&["dimmer-rgbw-strobe"]);
    stage.set(1, json!({ "dimmer": 1.0 }));
    assert_eq!(stage.dmx::<1>(), [255]);
    // Any light can be treated as a laser, for profiles that do not say what they are.
    stage.send(limits(json!({})));
    assert_eq!(stage.dmx::<1>(), [0]);
    stage.send(lasers(true));
    assert_eq!(stage.dmx::<1>(), [127]);
    stage.send(json!({ "type": "setLimits", "fixtures": [1], "limits": null }));
    assert_eq!(stage.dmx::<1>(), [255]);
}

/// Imported lasers get the same protection where their file says what a channel does.
#[test]
fn every_laser_in_the_library_starts_dark_and_stays_in_its_area() {
    let library = hertz_fixtures::Library::open("no such folder");
    let found = library.search("laser", 500);
    let lasers = found
        .iter()
        .filter(|f| f.categories.iter().any(|c| c == "Laser"));
    let mut count = 0;
    for summary in lasers {
        let profile = library.get(&summary.id).unwrap();
        for index in 0..profile.modes.len() {
            let mut stage = Stage::new(&[]);
            patch(&mut stage, profile.clone(), index, Some(1));
            let mode = &stage.show.project().profiles[0].modes[index].clone();
            stage.send(self::lasers(true));
            let dark = stage.frame().fixtures[0].intensity;
            let controlled = mode.has(Attribute::Dimmer) || mode.has(Attribute::Shutter);
            assert!(!controlled || dark == 0.0, "{} is lit", summary.id);
            let all = |value: f32| {
                let keys = mode.defaults().into_keys();
                let values: hertz_model::Values = keys.map(|a| (a, value)).collect();
                serde_json::to_value(values).unwrap()
            };
            let limits = stage.show.project().fixtures[0].limits.unwrap();
            for step in 0..=16 {
                stage.set(1, all(step as f32 / 16.0));
                let sent = stage.frame().universes[&1].to_vec();
                let mut bytes = sent[..mode.channels.len()].to_vec();
                let before = bytes.clone();
                mode.limit(&mut bytes, &limits);
                assert_eq!(bytes, before, "{} is not settled", summary.id);
            }
            count += 1;
        }
    }
    assert!(count >= 8, "only {count} modes");
}

#[test]
fn both_patterns_have_a_control_of_their_own() {
    let mut stage = stage(1);
    stage.send(lasers(true));
    stage.set(1, json!({ "pan": 0.3, "pan2": 0.7, "zoom2": 0.5 }));
    let bytes = stage.dmx::<25>();
    assert_eq!((bytes[6], bytes[18]), (39, 89));
    let mode = &library("shehds/3w-rgb-laser").modes[1];
    assert_eq!(mode.channels.len(), 25);
    assert_eq!(mode.channels[12].attribute, Attribute::Other(OtherId(20)));
}
