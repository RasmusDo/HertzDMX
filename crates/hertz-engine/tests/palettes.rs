//! Shows scenes and presets in the colours of the palette that is on.

// The other tests use the rest of it.
#[allow(dead_code)]
mod stage;

use serde_json::{json, Value};
use stage::{ms, Stage};

const RED: [f32; 3] = [1.0, 0.0, 0.0];
const GREEN: [f32; 3] = [0.0, 1.0, 0.0];
const BLUE: [f32; 3] = [0.0, 0.0, 1.0];
const WHITE: [f32; 3] = [1.0; 3];

fn colour([red, green, blue]: [f32; 3]) -> Value {
    json!({ "red": red, "green": green, "blue": blue })
}

fn palette(stage: &mut Stage, colours: &[[f32; 3]]) {
    stage.send(json!({ "type": "savePalette", "palette": { "name": "P", "colours": colours } }));
}

fn turn_on(stage: &mut Stage, palette: impl Into<Value>) {
    stage.send(json!({ "type": "usePalette", "palette": palette.into() }));
}

/// Stores what the programmer has as the next scene, and starts it.
fn play(stage: &mut Stage) {
    stage.send(json!({ "type": "createScene", "name": "Scene" }));
    stage.send(json!({ "type": "clearProgrammer" }));
    let scene = stage.show.project().scenes.len();
    let timing = json!({ "fade": ms(0), "wait": ms(1000) });
    stage.send(json!({ "type": "setStepTiming", "scene": scene, "step": 1, "timing": timing }));
    stage.send(json!({ "type": "go", "scene": scene }));
}

fn settings(stage: &mut Stage, scene: usize, colours: Value) {
    stage.send(
        json!({ "type": "setSceneSettings", "scene": scene, "settings": {
        "name": "Scene", "loop": true, "fadeOut": ms(0), "colours": colours,
    } }),
    );
}

#[test]
fn a_running_scene_takes_the_colours_of_the_palette_and_gets_its_own_ones_back() {
    let mut stage = Stage::new(&["rgb"; 4]);
    stage.set(1, colour([0.5, 0.0, 0.0]));
    stage.set(2, colour(BLUE));
    stage.set(3, colour(BLUE));
    stage.set(4, colour(WHITE));
    play(&mut stage);
    let own = [128, 0, 0, 0, 0, 255, 0, 0, 255, 255, 255, 255];
    assert_eq!(stage.dmx(), own);

    // Blue is the main colour, because more lights have it. White is left alone.
    palette(&mut stage, &[GREEN, [1.0, 0.0, 1.0]]);
    turn_on(&mut stage, 1);
    let green = [128, 0, 128, 0, 255, 0, 0, 255, 0, 255, 255, 255];
    assert_eq!(stage.dmx(), green);

    // A palette with one colour uses it for everything.
    palette(&mut stage, &[RED]);
    turn_on(&mut stage, 2);
    assert_eq!(
        stage.dmx(),
        [128, 0, 0, 255, 0, 0, 255, 0, 0, 255, 255, 255]
    );
    turn_on(&mut stage, Value::Null);
    assert_eq!(stage.dmx(), own);
}

#[test]
fn colours_that_are_on_together_stay_different() {
    let mut stage = Stage::new(&["rgb"; 5]);
    // Two steps with two colours each, so the third most used one is on with the first.
    let step = |stage: &mut Stage, main: [f32; 3], other: [f32; 3]| {
        for id in 1..=5 {
            stage.set(id, colour(if id <= 3 { main } else { other }));
        }
    };
    step(&mut stage, RED, BLUE);
    stage.send(json!({ "type": "createScene", "name": "Scene" }));
    step(&mut stage, GREEN, [1.0, 1.0, 0.0]);
    stage.send(json!({ "type": "addStep", "scene": 1 }));
    stage.send(json!({ "type": "clearProgrammer" }));
    palette(&mut stage, &[[1.0, 0.0, 1.0], [0.0, 1.0, 1.0]]);
    turn_on(&mut stage, 1);
    let swaps = &stage.show.snapshot().swaps[&1];
    let to = |from: [f32; 3]| swaps.iter().find(|(own, _)| *own == from).unwrap().1;
    assert_ne!(to(RED), to(BLUE));
    assert_ne!(to(GREEN), to([1.0, 1.0, 0.0]));
    assert_eq!(to(RED), [1.0, 0.0, 1.0]);
}

#[test]
fn a_scene_says_which_colours_change() {
    let mut stage = Stage::new(&["rgb"; 2]);
    stage.set(1, colour(RED));
    stage.set(2, colour(WHITE));
    play(&mut stage);
    palette(&mut stage, &[GREEN, BLUE]);
    turn_on(&mut stage, 1);
    assert_eq!(stage.dmx(), [0, 255, 0, 255, 255, 255]);
    settings(&mut stage, 1, json!([WHITE, RED]));
    assert_eq!(stage.dmx(), [0, 0, 255, 0, 255, 0]);
    settings(&mut stage, 1, json!([]));
    assert_eq!(stage.dmx(), [255, 0, 0, 255, 255, 255]);
    assert!(stage.show.snapshot().swaps.is_empty());
}

#[test]
fn colour_effects_and_scenes_that_start_later_follow() {
    let mut stage = Stage::new(&["rgb"]);
    palette(&mut stage, &[GREEN, BLUE]);
    turn_on(&mut stage, 1);
    stage.effect(json!({ "fixtures": [1], "kind": {
        "type": "colour", "colours": [RED, WHITE], "delay": ms(500), "fade": ms(0),
    } }));
    // An effect that is made by hand has the colours it was given.
    assert_eq!(stage.dmx(), [255, 0, 0]);
    play(&mut stage);
    assert_eq!(stage.dmx(), [0, 255, 0]);
    stage.wait(500);
    assert_eq!(stage.dmx(), [255; 3]);
}

#[test]
fn values_set_by_hand_stay_but_look_presets_follow() {
    let mut stage = Stage::new(&["rgb"; 2]);
    stage.set(2, colour(RED));
    stage.send(json!({ "type": "recordPreset", "preset": {
        "name": "Look", "kind": { "type": "look", "look": {} },
    } }));
    stage.send(json!({ "type": "clearProgrammer" }));
    palette(&mut stage, &[BLUE]);
    turn_on(&mut stage, 1);
    stage.set(1, colour(RED));
    stage.send(json!({ "type": "usePreset", "preset": 1 }));
    assert_eq!(stage.dmx(), [255, 0, 0, 0, 0, 255]);
}

#[test]
fn a_palette_fades_like_a_preset_and_edits_show_at_once() {
    let mut stage = Stage::new(&["rgb"]);
    stage.set(1, colour(RED));
    play(&mut stage);
    palette(&mut stage, &[BLUE]);
    stage.send(json!({ "type": "setPresetFade", "fade": ms(1000) }));
    turn_on(&mut stage, 1);
    assert_eq!(stage.dmx(), [255, 0, 0]);
    stage.wait(500);
    assert_eq!(stage.dmx(), [128, 0, 128]);
    stage.wait(500);
    assert_eq!(stage.dmx(), [0, 0, 255]);

    let green = json!({ "id": 1, "name": "P", "colours": [GREEN] });
    stage.send(json!({ "type": "savePalette", "palette": green }));
    assert_eq!(stage.dmx(), [0, 255, 0]);
    // Which palette is on is not an edit, so undo takes back the edit before it.
    stage.send(json!({ "type": "undo" }));
    assert_eq!(stage.dmx(), [0, 0, 255]);
    assert_eq!(stage.show.snapshot().palette, Some(1));
    stage.send(json!({ "type": "deletePalette", "palette": 1 }));
    assert_eq!(stage.dmx(), [255, 0, 0]);
    assert_eq!(stage.show.snapshot().palette, None);
    let gone = json!({ "type": "usePalette", "palette": 1 });
    assert!(stage.try_send(gone).is_err());
}

#[test]
fn a_covered_scene_still_ends_when_a_palette_is_on() {
    let mut stage = Stage::new(&["rgb"]);
    palette(&mut stage, &[GREEN]);
    turn_on(&mut stage, 1);
    for own in [RED, BLUE] {
        stage.set(1, colour(own));
        play(&mut stage);
        stage.wait(5000);
    }
    assert_eq!(stage.frame().scenes.len(), 1);
    assert_eq!(stage.dmx(), [0, 255, 0]);
}

#[test]
fn a_colour_wheel_turns_to_the_closest_colour() {
    let slot =
        |from: u8, colour: &str| json!({ "from": from, "to": from + 9, "colours": [colour] });
    let slots = [
        slot(0, "#ffffff"),
        slot(10, "#ff0000"),
        slot(20, "#0040ff"),
        slot(30, "#00ff00"),
    ];
    let mut stage = Stage::new(&[]);
    stage.send(json!({
        "type": "patch", "mode": 0, "name": "", "count": 1, "universe": 1, "address": null,
        "profile": { "id": "test/wheel", "manufacturer": "Test", "name": "Wheel", "modes": [{
            "name": "2 channel",
            "channels": [
                { "attribute": "dimmer", "default": 0.0 },
                { "attribute": "colourWheel", "default": 0.0, "ranges": slots },
            ],
        }] },
    }));
    stage.set(1, json!({ "dimmer": 0.4, "colourWheel": 15.0 / 255.0 }));
    play(&mut stage);
    assert_eq!(stage.dmx(), [102, 15]);
    for colours in [BLUE, WHITE] {
        palette(&mut stage, &[colours]);
    }
    turn_on(&mut stage, 1);
    let [dimmer, wheel] = stage.dmx();
    assert_eq!(dimmer, 102);
    assert!((20..30).contains(&wheel), "{wheel}");
    turn_on(&mut stage, 2);
    let [_, wheel] = stage.dmx();
    assert!(wheel < 10, "{wheel}");
}

#[test]
fn zones_and_scenes_on_a_timeline_follow() {
    let mut stage = Stage::new(&[]);
    // Three channels for the bar, then a dimmer, a strobe and two halves with four colours each.
    stage.patch("varytec/colors-nervestrobe-hp", 3, 1);
    stage.set(1, json!({ "dimmer": 1.0 }));
    stage.set(1, colour(RED));
    stage.set(hertz_model::zone_id(1, 3), colour(BLUE));
    play(&mut stage);
    let halves = |stage: &Stage| -> [u8; 8] {
        let dmx: [u8; 13] = stage.dmx();
        dmx[5..].try_into().unwrap()
    };
    assert_eq!(halves(&stage), [255, 0, 0, 0, 0, 0, 255, 0]);
    palette(&mut stage, &[GREEN, WHITE]);
    turn_on(&mut stage, 1);
    let changed = [0, 255, 0, 0, 255, 255, 255, 0];
    assert_eq!(halves(&stage), changed);

    stage.send(json!({ "type": "stopAll" }));
    stage.wait(5000);
    assert_eq!(halves(&stage), [0; 8]);
    stage.send(json!({ "type": "createTimeline", "name": "Show" }));
    stage.send(json!({ "type": "saveClips", "timeline": 1, "clips": [{
        "lane": 1, "startMs": 0.0, "lengthMs": 1000.0,
        "content": { "type": "scene", "scene": 1 },
    }] }));
    stage.send(json!({ "type": "playTimeline", "timeline": 1, "fromMs": 0.0 }));
    stage.wait(500);
    assert_eq!(halves(&stage), changed);
}
