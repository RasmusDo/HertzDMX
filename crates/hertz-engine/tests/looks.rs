//! Plays whole shows against a clock the test controls. Commands are written as JSON, exactly as
//! the interface sends them.

mod stage;

use hertz_engine::Phase;
use hertz_model::{effect_templates, Project};
use serde_json::{json, Value};
use stage::{beats, ms, Stage};

fn user() -> Value {
    json!({ "unit": "user" })
}

fn bpm(stage: &Stage) -> f32 {
    stage.frame().beats[0].bpm
}

fn go(scene: u32) -> Value {
    json!({ "type": "go", "scene": scene })
}

fn next(scene: u32) -> Value {
    json!({ "type": "next", "scene": scene })
}

fn stop(scene: u32) -> Value {
    json!({ "type": "stop", "scene": scene })
}

fn dimmer_curve(points: Value, duration: Value) -> Value {
    json!({
        "type": "curve", "duration": duration, "loop": true,
        "curves": [{ "attribute": "dimmer", "points": points }],
    })
}

fn ramp() -> Value {
    json!([{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }])
}

#[test]
fn steps_fade_wait_and_loop() {
    let mut stage = Stage::dimmers(1);
    stage.scene(json!({}), &[(1.0, ms(200), ms(200)), (0.0, ms(200), ms(0))]);
    stage.send(go(1));
    for expected in [0, 128, 255, 255, 255, 128, 0, 128, 255] {
        assert_eq!(stage.dmx(), [expected]);
        stage.wait(100);
    }
}

#[test]
fn steps_shorter_than_a_frame_keep_their_speed() {
    let mut stage = Stage::dimmers(1);
    let steps = [0.0, 0.2, 0.4, 0.6, 0.8].map(|level| (level, ms(0), ms(10)));
    stage.scene(json!({}), &steps);
    stage.send(go(1));
    // 25 ms is two and a half steps, so the half must carry over to the next frame.
    let steps = (0..5).map(|_| {
        let [value] = stage.dmx();
        stage.wait(25);
        value / 51
    });
    assert_eq!(steps.collect::<Vec<_>>(), [0, 2, 0, 2, 0]);
}

#[test]
fn a_scene_without_any_time_in_it_does_not_hang() {
    let mut stage = Stage::dimmers(1);
    stage.scene(
        json!({}),
        &[(1.0, ms(0), ms(0)), (0.0, beats(0.0), beats(0.0))],
    );
    stage.send(go(1));
    stage.wait(100);
    assert_eq!(stage.frame().scenes.len(), 1);
}

#[test]
fn user_waits_make_a_cue_list_that_ends_on_the_last_step() {
    let mut stage = Stage::dimmers(1);
    stage.scene(
        json!({ "loop": false }),
        &[
            (0.2, ms(0), user()),
            (0.4, ms(0), user()),
            (0.6, ms(0), ms(100)),
        ],
    );
    stage.send(go(1));
    stage.wait(60_000);
    assert_eq!(stage.dmx(), [51]);
    assert_eq!(stage.frame().scenes[0].phase, Phase::WaitForUser);
    stage.send(json!({ "type": "setNextStep", "scene": 1, "step": 3 }));
    assert_eq!(stage.frame().scenes[0].next_step, Some(3));
    stage.send(next(1));
    stage.wait(5000);
    assert_eq!(stage.dmx(), [153]);
    assert_eq!(stage.frame().scenes[0].phase, Phase::End);
    // A step queued after the end still plays.
    stage.send(json!({ "type": "setNextStep", "scene": 1, "step": 2 }));
    stage.wait(25);
    assert_eq!(stage.dmx(), [102]);
}

#[test]
fn next_during_a_fade_continues_from_the_mixed_look() {
    let mut stage = Stage::dimmers(1);
    stage.scene(
        json!({}),
        &[
            (1.0, ms(0), user()),
            (0.0, ms(1000), user()),
            (1.0, ms(1000), user()),
        ],
    );
    stage.send(go(1));
    stage.send(next(1));
    stage.wait(500);
    assert_eq!(stage.dmx(), [128]);
    stage.send(next(1));
    assert_eq!(stage.dmx(), [128]);
    stage.wait(500);
    assert_eq!(stage.dmx(), [191]);
}

#[test]
fn stop_fades_out_and_go_picks_up_from_there() {
    let mut stage = Stage::dimmers(1);
    stage.scene(json!({ "fadeOut": ms(1000) }), &[(1.0, ms(1000), user())]);
    stage.send(go(1));
    stage.wait(1000);
    stage.send(stop(1));
    stage.wait(500);
    assert_eq!(stage.dmx(), [128]);
    stage.send(go(1));
    assert_eq!(stage.dmx(), [128]);
    stage.wait(1000);
    assert_eq!(stage.dmx(), [255]);

    stage.send(stop(1));
    stage.wait(1000);
    assert_eq!(stage.dmx(), [0]);
    assert!(stage.frame().scenes.is_empty());

    stage.send(go(1));
    stage.wait(1000);
    stage.send(stop(1));
    stage.send(stop(1));
    assert_eq!(stage.dmx(), [0]);
}

#[test]
fn pause_holds_the_step_and_go_resumes_it() {
    let mut stage = Stage::dimmers(1);
    stage.scene(json!({}), &[(1.0, ms(1000), user())]);
    stage.send(go(1));
    stage.wait(500);
    stage.send(json!({ "type": "pause", "scene": 1 }));
    stage.wait(5000);
    assert_eq!(stage.dmx(), [128]);
    stage.send(go(1));
    stage.wait(250);
    assert_eq!(stage.dmx(), [191]);
}

#[test]
fn the_programmer_beats_scenes_and_the_latest_scene_beats_earlier_ones() {
    let mut stage = Stage::dimmers(2);
    stage.scene(json!({}), &[(0.2, ms(0), user())]);
    stage.scene(json!({}), &[(0.4, ms(0), user())]);
    stage.send(go(2));
    stage.send(go(1));
    assert_eq!(stage.dmx(), [51, 0]);
    stage.send(go(2));
    assert_eq!(stage.dmx(), [102, 0]);
    // Half of scene 2 lets half of scene 1 through.
    stage.send(json!({ "type": "setSceneLevel", "scene": 2, "value": 0.5 }));
    assert_eq!(stage.dmx(), [77, 0]);
    stage.set(1, json!({ "dimmer": 1.0 }));
    assert_eq!(stage.dmx(), [255, 0]);
    stage.send(json!({ "type": "setBlind", "on": true }));
    assert_eq!(stage.dmx(), [77, 0]);
}

#[test]
fn beat_steps_follow_the_tempo_and_stay_on_the_beat() {
    let mut stage = Stage::dimmers(1);
    stage.scene(
        json!({}),
        &[(1.0, ms(0), beats(1.0)), (0.0, ms(0), beats(1.0))],
    );
    // 120 BPM is a beat every 500 ms. Go comes 100 ms late, so the first step is that much shorter.
    stage.wait(1100);
    stage.send(go(1));
    stage.wait(375);
    assert_eq!(stage.dmx(), [255]);
    stage.wait(25);
    assert_eq!(stage.dmx(), [0]);
    stage.wait(250);
    // Half a beat is left, which takes 500 ms at the new tempo.
    stage.send(json!({ "type": "setTempo", "bpm": 60 }));
    stage.wait(475);
    assert_eq!(stage.dmx(), [0]);
    stage.wait(50);
    assert_eq!(stage.dmx(), [255]);
}

#[test]
fn taps_set_the_tempo_and_sync_moves_the_beat() {
    let mut stage = Stage::dimmers(1);
    let tap = json!({ "type": "tapTempo", "sync": true });
    let near = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{a} is not {b}");
    stage.send(tap.clone());
    near(bpm(&stage), 120.0);
    for _ in 0..4 {
        stage.wait(400);
        stage.send(tap.clone());
    }
    near(bpm(&stage), 150.0);
    assert_eq!(stage.frame().beats[0].beat.fract(), 0.0);
    // After a break only new taps count.
    stage.wait(10_000);
    stage.send(tap.clone());
    near(bpm(&stage), 150.0);
    stage.wait(600);
    stage.send(tap);
    near(bpm(&stage), 100.0);
    let double = json!({ "type": "scaleTempo", "factor": 2.0 });
    stage.send(double.clone());
    near(bpm(&stage), 200.0);
    stage.send(double);
    near(bpm(&stage), 360.0);
}

#[test]
fn a_curve_travels_over_the_fixtures_in_the_order_they_were_picked() {
    let mut stage = Stage::dimmers(4);
    let on_for_a_quarter = json!([
        { "x": 0.0, "y": 1.0, "line": { "type": "hold" } },
        { "x": 0.25, "y": 0.0 },
    ]);
    stage.effect(json!({
        "fixtures": [4, 2, 1, 3], "phase": { "spread": 360 },
        "kind": dimmer_curve(on_for_a_quarter, ms(400)),
    }));
    stage.wait(50);
    for expected in [4, 2, 1, 3, 4] {
        let levels = stage.dmx::<4>();
        let lit: Vec<_> = (1..=4).filter(|id| levels[id - 1] == 255).collect();
        assert_eq!(lit, [expected]);
        stage.wait(100);
    }
}

#[test]
fn the_interface_hears_how_far_each_effect_is() {
    let mut stage = Stage::dimmers(2);
    stage.effect(json!({ "fixtures": [1], "kind": dimmer_curve(ramp(), ms(400)) }));
    stage.effect(json!({ "fixtures": [2], "kind": {
        "type": "colour", "colours": [[1, 0, 0], [0, 0, 1]], "delay": ms(100), "fade": ms(300),
    } }));
    stage.wait(200);
    let frame = stage.frame();
    let at: Vec<_> = frame.effects.iter().map(|e| (e.effect, e.cycles)).collect();
    assert_eq!(at, [(1, 0.5), (2, 0.25)]);
}

#[test]
fn touch_pages_are_kept_and_follow_what_they_control() {
    let mut stage = Stage::dimmers(2);
    let items = |x: u8| {
        json!([
            { "id": 1, "x": x, "y": 0, "width": 2, "height": 1, "content": { "type": "control", "action": { "type": "scene", "scene": 1 } } },
            { "id": 2, "x": 0, "y": 1, "width": 1, "height": 4, "content": { "type": "control", "action": { "type": "level", "fixtures": [2], "attribute": "dimmer" } } },
            { "id": 3, "x": 4, "y": 0, "width": 6, "height": 5, "content": { "type": "stage" } },
        ])
    };
    let save = |id: u32, x: u8| json!({ "type": "saveTouchPage", "page": { "id": id, "name": "Main", "items": items(x) }, "gesture": 7 });
    let left = |stage: &Stage| -> Vec<(u32, u8)> {
        let pages = stage.show.project().touch_pages.iter();
        pages
            .flat_map(|p| p.items.iter().map(|i| (i.id, i.x)))
            .collect()
    };
    stage.send(
        json!({ "type": "setValues", "fixtures": [1], "values": { "dimmer": 1 }, "gesture": 1 }),
    );
    stage.send(json!({ "type": "createScene", "name": "One" }));
    stage.send(save(0, 0));
    stage.send(json!({ "type": "clearProgrammer" }));
    // One drag is one undo step.
    stage.send(save(1, 1));
    stage.send(save(1, 2));
    stage.send(json!({ "type": "undo" }));
    assert_eq!(left(&stage), [(1, 0), (2, 0), (3, 4)]);

    stage.send(json!({ "type": "deleteScene", "scene": 1 }));
    stage.send(json!({ "type": "unpatch", "fixtures": [2] }));
    assert_eq!(left(&stage), [(3, 4)]);
    assert!(stage.try_send(save(1, 15)).is_err());
    assert!(stage.try_send(save(9, 0)).is_err());
    // The scene and the light are gone.
    assert!(stage.try_send(save(1, 0)).is_err());
    stage.send(json!({ "type": "deleteTouchPage", "page": 1 }));
    assert!(stage.show.project().touch_pages.is_empty());
}

#[test]
fn a_touch_button_goes_with_its_mapping_layer() {
    let mut stage = Stage::dimmers(1);
    let controls = |ids: &[u32]| {
        let layers: Vec<_> = ids
            .iter()
            .map(|id| json!({ "id": id, "name": "Layer" }))
            .collect();
        json!({ "type": "setControls", "controls": { "layers": layers, "mappings": [] } })
    };
    let button = |layer: u32| json!({ "id": layer, "x": 0, "y": 0, "width": 2, "height": 1, "content": { "type": "control", "action": { "type": "layer", "layer": layer } } });
    stage.send(controls(&[1, 2]));
    stage.send(json!({ "type": "saveTouchPage", "page": { "name": "Main", "items": [button(1), button(2)] } }));
    stage.send(controls(&[2]));
    let page = stage.show.project().touch_pages[0].clone();
    assert_eq!(page.items.iter().map(|i| i.id).collect::<Vec<_>>(), [2]);
    // The page can still be changed.
    stage.send(json!({ "type": "saveTouchPage", "page": page }));
}

#[test]
fn random_curves_pulse_other_lights_every_time() {
    let start = |lights: u32, every: Value, length: Value| {
        let mut stage = Stage::dimmers(9);
        let mut kind = dimmer_curve(json!([{ "x": 0, "y": 1 }, { "x": 1, "y": 0 }]), length);
        kind["random"] = json!({ "every": every, "lights": lights });
        stage.effect(json!({ "fixtures": [1, 2, 3, 4, 5, 6, 7, 8], "kind": kind }));
        stage
    };
    let lit = |stage: &Stage| -> Vec<usize> {
        let levels = stage.dmx::<9>();
        (1..=9).filter(|id| levels[id - 1] > 0).collect()
    };

    // One at a time. Every light comes up in each round, and none twice in a row.
    let mut stage = start(1, ms(100), ms(100));
    let mut picks = Vec::new();
    for _ in 0..400 {
        let now = lit(&stage);
        assert_eq!(now.len(), 1);
        picks.push(now[0]);
        stage.wait(100);
    }
    assert!(picks.windows(2).all(|two| two[0] != two[1]));
    let mut rounds: Vec<_> = picks.chunks(8).map(<[_]>::to_vec).collect();
    rounds.dedup();
    assert!(rounds.len() > 45, "the order repeats");
    for round in &mut rounds {
        round.sort();
        assert_eq!(*round, [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    // Three at once fade together, and the others wait in the dark.
    let mut stage = start(3, ms(400), ms(200));
    for _ in 0..20 {
        let first = lit(&stage);
        assert_eq!(first.len(), 3);
        stage.wait(100);
        assert_eq!(lit(&stage), first);
        assert!(first.iter().all(|id| stage.dmx::<9>()[id - 1] == 128));
        assert_eq!(stage.frame().effects[0].places.len(), 8);
        stage.wait(100);
        assert!(lit(&stage).is_empty());
        stage.wait(200);
    }

    // Long pulses overlap, also when only one of the times follows the beat.
    let mut stage = start(1, beats(0.5), ms(1000));
    stage.wait(2100);
    assert_eq!(lit(&stage).len(), 4);
}

#[test]
fn random_curves_take_any_number_of_lights_and_any_time() {
    let lit = |lights: u32, every: Value, length: Value| {
        let mut stage = Stage::dimmers(3);
        let mut kind = dimmer_curve(json!([{ "x": 0, "y": 1 }, { "x": 1, "y": 0 }]), length);
        kind["random"] = json!({ "every": every, "lights": lights });
        stage.effect(json!({ "fixtures": [1, 2, 3], "kind": kind }));
        stage.wait(250);
        stage.dmx::<3>().iter().filter(|level| **level > 0).count()
    };
    assert_eq!(lit(0, ms(100), ms(100)), 1);
    assert_eq!(lit(99, ms(100), ms(100)), 3);
    assert_eq!(lit(1, ms(0), ms(100)), 0);
    assert_eq!(lit(1, beats(0.0), ms(100)), 0);
    assert_eq!(lit(1, ms(100), ms(0)), 0);
    assert_eq!(lit(1, beats(-1.0), beats(-5.0)), 0);
    assert_eq!(lit(1, ms(1), beats(1e9)), 3);
}

#[test]
fn random_pulses_that_overlap_on_one_light_do_not_jump() {
    let mut stage = Stage::dimmers(3);
    let swell = json!([
        { "x": 0.0, "y": 0.0, "line": { "type": "smooth" } },
        { "x": 0.5, "y": 1.0, "line": { "type": "smooth" } },
        { "x": 1.0, "y": 0.0 },
    ]);
    let mut kind = dimmer_curve(swell, ms(2000));
    kind["random"] = json!({ "every": ms(300), "lights": 1 });
    stage.effect(json!({ "fixtures": [1, 2, 3], "kind": kind }));
    let mut before = stage.dmx::<3>();
    let mut brightest = 0;
    for _ in 0..2000 {
        stage.wait(10);
        let now = stage.dmx::<3>();
        for (from, to) in before.iter().zip(now) {
            assert!(from.abs_diff(to) <= 6, "{before:?} to {now:?}");
        }
        brightest = brightest.max(now[0]);
        before = now;
    }
    assert!(brightest > 250);
}

#[test]
fn a_new_tempo_does_not_pick_other_random_lights() {
    let mut stage = Stage::dimmers(8);
    let mut kind = dimmer_curve(json!([{ "x": 0, "y": 1 }, { "x": 1, "y": 0 }]), ms(2000));
    kind["random"] = json!({ "every": beats(1.0), "lights": 1 });
    stage.effect(json!({ "fixtures": [1, 2, 3, 4, 5, 6, 7, 8], "kind": kind }));
    stage.wait(20_100);
    let brightest = |stage: &Stage| {
        let levels = stage.dmx::<8>();
        (0..8).max_by_key(|at| levels[*at])
    };
    let before = brightest(&stage);
    for bpm in [60, 180, 90] {
        stage.send(json!({ "type": "setTempo", "master": 0, "bpm": bpm }));
        stage.wait(10);
        assert_eq!(brightest(&stage), before);
    }
}

#[test]
fn palettes_are_kept_in_the_project_and_can_be_undone() {
    let mut stage = Stage::dimmers(1);
    let save = |id: u32, name: &str| json!({ "type": "savePalette", "palette": { "id": id, "name": name, "colours": [[1, 0, 0], [0, 0, 1]] } });
    let names = |stage: &Stage| -> Vec<_> {
        let palettes = stage.show.project().palettes.iter();
        palettes.map(|p| (p.id, p.name.clone())).collect()
    };
    stage.send(save(0, "Warm"));
    stage.send(save(0, "Cold"));
    stage.send(save(1, "Sunset"));
    assert_eq!(names(&stage), [(1, "Sunset".into()), (2, "Cold".into())]);
    stage.send(json!({ "type": "deletePalette", "palette": 1 }));
    assert_eq!(names(&stage), [(2, "Cold".into())]);
    stage.send(json!({ "type": "undo" }));
    assert_eq!(names(&stage), [(1, "Sunset".into()), (2, "Cold".into())]);

    let empty = json!({ "type": "savePalette", "palette": { "name": "Empty", "colours": [] } });
    assert!(stage.try_send(empty).is_err());
    assert!(stage.try_send(save(9, "Gone")).is_err());

    // Shows from before palettes still open.
    let mut old = serde_json::to_value(stage.show.project()).unwrap();
    old.as_object_mut().unwrap().remove("palettes");
    let old: Project = serde_json::from_value(old).unwrap();
    assert!(old.palettes.is_empty() && old.validate().is_ok());
}

#[test]
fn speed_masters_scale_timed_effects_without_a_jump_and_leave_beats_alone() {
    let mut stage = Stage::dimmers(2);
    stage.send(
        json!({ "type": "saveMaster", "master": { "name": "Fast", "kind": { "type": "speed" } } }),
    );
    for (fixture, duration) in [(1, ms(1000)), (2, beats(2.0))] {
        stage.effect(json!({
            "fixtures": [fixture], "speedMaster": 1, "kind": dimmer_curve(ramp(), duration),
        }));
    }
    let speed = |value: f32| json!({ "type": "setSpeed", "master": 1, "value": value });
    stage.wait(500);
    assert_eq!(stage.dmx(), [128, 128]);
    stage.send(speed(0.0));
    stage.wait(250);
    assert_eq!(stage.dmx(), [128, 191]);
    stage.send(speed(2.0));
    stage.wait(125);
    assert_eq!(stage.dmx(), [191, 223]);
}

#[test]
fn colour_effects_hold_then_fade_and_turn_other_colours_off() {
    let mut stage = Stage::new(&["rgbw", "dimmer"]);
    stage.set(1, json!({ "white": 1.0 }));
    stage.effect(json!({
        "fixtures": [1, 2],
        "kind": {
            "type": "colour", "colours": [[1, 0, 0], [0, 0, 1]],
            "delay": ms(100), "fade": ms(100),
        },
    }));
    for expected in [
        [255, 0, 0, 0, 0],
        [255, 0, 0, 0, 0],
        [255, 0, 0, 0, 0],
        [128, 0, 128, 0, 0],
        [0, 0, 255, 0, 0],
        [0, 0, 255, 0, 0],
        [0, 0, 255, 0, 0],
        [128, 0, 128, 0, 0],
        [255, 0, 0, 0, 0],
    ] {
        assert_eq!(stage.dmx(), expected);
        stage.wait(50);
    }
}

#[test]
fn effects_run_through_the_scene_or_restart_on_every_step() {
    for (restart, expected) in [(false, 191), (true, 64)] {
        let mut stage = Stage::dimmers(1);
        stage.effect(json!({ "fixtures": [1], "kind": dimmer_curve(ramp(), ms(1000)) }));
        let timing = json!({ "fade": ms(0), "wait": ms(500) });
        stage.send(json!({ "type": "createScene", "name": "Ramp" }));
        stage.send(json!({ "type": "setStepTiming", "scene": 1, "step": 1, "timing": timing }));
        stage.send(json!({ "type": "addStep", "scene": 1, "timing": timing }));
        stage.send(
            json!({ "type": "setSceneSettings", "scene": 1, "settings": {
            "name": "Ramp", "loop": true, "fadeOut": ms(0), "restartEffects": restart,
        } }),
        );
        stage.send(json!({ "type": "clearProgrammer" }));
        stage.wait(300);
        stage.send(go(1));
        stage.wait(750);
        assert_eq!(stage.dmx(), [expected]);
    }
}

#[test]
fn a_scene_goes_from_the_effects_of_one_step_to_those_of_the_next() {
    let mut stage = Stage::dimmers(2);
    let steady = |level: f32| dimmer_curve(json!([{ "x": 0, "y": level }]), ms(1000));
    let save = |id: u32, step: u32, level: f32| json!({ "type": "saveEffect", "effect": { "id": id, "fixtures": [1], "kind": steady(level) }, "step": { "scene": 1, "step": step }, "gesture": 5 });
    stage.set(2, json!({ "dimmer": 1.0 }));
    stage.send(json!({ "type": "createScene", "name": "Chases" }));
    let timing = json!({ "fade": ms(100), "wait": ms(400) });
    stage.send(json!({ "type": "setStepTiming", "scene": 1, "step": 1, "timing": timing }));
    stage.send(json!({ "type": "clearProgrammer" }));
    stage.send(save(0, 1, 0.2));
    stage.send(json!({ "type": "duplicateStep", "scene": 1, "step": 1 }));
    stage.send(save(1, 2, 0.4));
    // One drag is one undo step.
    stage.send(save(1, 2, 0.6));
    assert!(stage.show.snapshot().programmer_effects.is_empty());

    stage.send(go(1));
    stage.wait(250);
    assert_eq!(stage.dmx(), [51, 255]);
    stage.wait(300);
    assert_eq!(stage.dmx(), [102, 255]);
    stage.wait(100);
    assert_eq!(stage.dmx(), [153, 255]);
    stage.send(json!({ "type": "undo" }));
    assert_eq!(stage.dmx(), [51, 255]);
    let gone = json!({ "type": "deleteEffect", "effect": 1, "step": { "scene": 1, "step": 2 } });
    stage.send(gone);
    assert_eq!(stage.dmx(), [0, 255]);
    assert!(stage.try_send(save(1, 2, 1.0)).is_err());
    assert!(stage.try_send(save(0, 9, 1.0)).is_err());
}

#[test]
fn position_effects_move_around_the_position_below() {
    let mut stage = Stage::new(&["moving-head-rgbw"]);
    stage.set(1, json!({ "pan": 0.25, "tilt": 0.5 }));
    stage.effect(json!({
        "fixtures": [1],
        "kind": {
            "type": "position", "duration": ms(1000), "relative": true,
            "path": { "shape": { "type": "circle" }, "size": [0.2, 0.4], "center": [0.9, 0.9] },
        },
    }));
    for expected in [[0.35, 0.5], [0.25, 0.7], [0.15, 0.5], [0.25, 0.3]] {
        let live = stage.frame().fixtures.remove(0);
        let round = |v: Option<f32>| (v.unwrap() * 1000.0).round() / 1000.0;
        assert_eq!([round(live.pan), round(live.tilt)], expected);
        stage.wait(250);
    }
}

#[test]
fn every_ready_made_effect_changes_the_light() {
    for template in effect_templates() {
        let mut stage = Stage::new(&["moving-head-rgbw", "rgb"]);
        stage.set(1, json!({ "dimmer": 0.5 }));
        stage.set(2, json!({ "red": 1.0 }));
        let before = stage.dmx::<12>();
        stage.effect(json!({
            "fixtures": [1, 2], "phase": { "spread": 180 }, "kind": template.kind,
        }));
        stage.wait(700);
        assert_ne!(stage.dmx::<12>(), before, "{}", template.name);
    }
}

#[test]
fn dimmer_effects_work_on_lights_without_a_dimmer() {
    let mut stage = Stage::new(&["rgb"]);
    stage.set(1, json!({ "red": 1.0, "green": 0.5 }));
    let half = json!([{ "x": 0.0, "y": 0.5 }]);
    stage.effect(json!({ "fixtures": [1], "kind": dimmer_curve(half, ms(1000)) }));
    assert_eq!(stage.dmx(), [128, 64, 0]);
    assert_eq!(stage.frame().fixtures[0].intensity, 0.5);
}

#[test]
fn editing_a_preset_updates_every_look_that_uses_it() {
    let mut stage = Stage::new(&["rgb", "rgb"]);
    let preset = |id: u32, values: Value| {
        json!({ "type": "savePreset", "preset": {
            "id": id, "name": "Warm",
            "kind": { "type": "values", "values": values, "own": { "2": { "red": 0.2 } } },
        } })
    };
    stage.send(preset(0, json!({ "red": 1.0, "green": 0.0 })));
    stage.set(1, json!({ "red": 0.4, "blue": 1.0 }));
    // The preset replaces the red that was set by hand and leaves blue alone.
    stage.send(json!({ "type": "usePreset", "preset": 1, "fixtures": [1, 2] }));
    assert_eq!(stage.dmx(), [255, 0, 255, 51, 0, 0]);
    stage.send(json!({ "type": "createScene", "name": "Warm" }));
    stage.send(json!({ "type": "clearProgrammer" }));
    stage.send(go(1));
    stage.wait(500);
    stage.send(preset(1, json!({ "red": 0.6, "green": 1.0 })));
    assert_eq!(stage.dmx(), [153, 255, 255, 51, 255, 0]);
    // Deleting it keeps the look.
    let links = |stage: &Stage| {
        let step = &stage.show.project().scenes[0].steps[0];
        step.look.presets.len()
    };
    stage.send(json!({ "type": "deletePreset", "preset": 1 }));
    assert_eq!(stage.dmx(), [153, 255, 255, 51, 255, 0]);
    assert_eq!(links(&stage), 0);
    stage.send(json!({ "type": "undo" }));
    assert_eq!(links(&stage), 1);
}

#[test]
fn recording_a_preset_keeps_a_value_for_each_fixture() {
    let mut stage = Stage::new(&["moving-head-rgbw", "moving-head-rgbw"]);
    stage.set(1, json!({ "pan": 0.2, "tilt": 0.4, "red": 0.5 }));
    stage.set(2, json!({ "pan": 0.8, "tilt": 0.4 }));
    stage.send(json!({
        "type": "recordPreset", "attributes": ["pan", "tilt"],
        "preset": { "name": "Center", "kind": { "type": "values", "values": {} } },
    }));
    stage.send(json!({ "type": "clearProgrammer" }));
    stage.send(json!({ "type": "usePreset", "preset": 1, "fixtures": [1, 2] }));
    let live = stage.frame().fixtures;
    assert_eq!((live[0].pan, live[1].pan), (Some(0.2), Some(0.8)));
    assert_eq!((live[0].tilt, live[1].tilt), (Some(0.4), Some(0.4)));
    // Red was not recorded, so it is back at its default.
    assert_eq!(live[0].colour, [1.0; 3]);
}

#[test]
fn look_presets_bring_their_own_fixtures_and_effects() {
    let mut stage = Stage::dimmers(2);
    stage.set(1, json!({ "dimmer": 0.4 }));
    stage.effect(json!({ "fixtures": [2], "kind": dimmer_curve(ramp(), ms(1000)) }));
    stage.send(json!({
        "type": "recordPreset",
        "preset": { "name": "Look", "kind": { "type": "look", "look": {} } },
    }));
    stage.send(json!({ "type": "clearProgrammer" }));
    stage.wait(300);
    // The effect starts when the preset is used.
    stage.send(json!({ "type": "usePreset", "preset": 1 }));
    assert_eq!(stage.dmx(), [102, 0]);
    stage.wait(500);
    assert_eq!(stage.dmx(), [102, 128]);
    let nested = json!({ "type": "savePreset", "preset": { "name": "Nested", "kind": {
        "type": "look", "look": { "presets": [{ "preset": 1, "fixtures": [] }] },
    } } });
    assert!(stage.try_send(nested).is_err());
}

#[test]
fn presets_fade_in_from_the_stage_and_a_hand_on_a_fader_wins_at_once() {
    let mut stage = Stage::dimmers(2);
    for level in [0.2, 1.0] {
        stage.send(json!({ "type": "savePreset", "preset": {
            "name": "Level", "kind": { "type": "values", "values": { "dimmer": level } },
        } }));
    }
    stage.send(json!({ "type": "usePreset", "preset": 1, "fixtures": [1, 2] }));
    stage.send(json!({ "type": "setPresetFade", "fade": ms(1000) }));
    stage.send(json!({ "type": "usePreset", "preset": 2, "fixtures": [1, 2] }));
    assert_eq!(stage.dmx(), [51, 51]);
    stage.wait(500);
    assert_eq!(stage.dmx(), [153, 153]);
    stage.set(1, json!({ "dimmer": 0.0 }));
    assert_eq!(stage.dmx(), [0, 153]);
    stage.wait(500);
    assert_eq!(stage.dmx(), [0, 255]);
    // Only the released fixture fades to what lies below.
    stage.set(1, json!({ "dimmer": 0.4 }));
    stage.send(json!({ "type": "releaseProgrammer", "fixtures": [2], "fade": ms(1000) }));
    stage.wait(500);
    assert_eq!(stage.dmx(), [102, 128]);
    stage.wait(500);
    assert_eq!(stage.dmx(), [102, 0]);
}

#[test]
fn held_values_leave_the_programmer_and_undo_alone() {
    let mut stage = Stage::new(&["dimmer-rgb"]);
    let hold = |key: u32, values: Value| json!({ "type": "holdValues", "key": key, "fixtures": [1], "values": values });
    let release = |key: u32| json!({ "type": "releaseValues", "key": key });
    stage.set(1, json!({ "dimmer": 0.4, "green": 0.0 }));
    let programmer = stage.show.snapshot().programmer;
    stage.send(hold(1, json!({ "dimmer": 1.0 })));
    stage.send(hold(2, json!({ "dimmer": 0.2, "blue": 0.0 })));
    assert_eq!(stage.dmx(), [51, 255, 0, 0]);
    // Buttons can be let go in any order.
    stage.send(release(2));
    assert_eq!(stage.dmx(), [255, 255, 0, 255]);
    stage.send(json!({ "type": "setGrandMaster", "value": 0.5 }));
    assert_eq!(stage.dmx(), [128, 255, 0, 255]);
    stage.send(json!({ "type": "setGrandMaster", "value": 1.0 }));
    stage.send(release(1));
    assert_eq!(stage.dmx(), [102, 255, 0, 255]);
    assert_eq!(stage.show.snapshot().programmer, programmer);
    stage.send(hold(1, json!({ "dimmer": 1.0 })));
    stage.send(json!({ "type": "stopAll" }));
    assert_eq!(stage.dmx(), [102, 255, 0, 255]);
}

#[test]
fn group_masters_follow_their_group_and_can_be_held() {
    let mut stage = Stage::dimmers(3);
    let group = |id: u32, fixtures: Value| {
        json!({ "type": "saveGroup",
            "group": { "id": id, "name": "Front", "fixtures": fixtures } })
    };
    let hold = |master: u32, value: Value| json!({ "type": "holdMaster", "master": master, "value": value });
    stage.send(group(0, json!([1])));
    stage.send(json!({ "type": "saveMaster", "master": {
        "name": "Front", "kind": { "type": "group", "fixtures": [3], "groups": [1] },
    } }));
    for fixture in 1..=3 {
        stage.set(fixture, json!({ "dimmer": 1.0 }));
    }
    stage.send(json!({ "type": "setGroupMaster", "master": 1, "value": 0.5 }));
    assert_eq!(stage.dmx(), [128, 255, 128]);
    stage.send(group(1, json!([1, 2])));
    stage.send(json!({ "type": "setGrandMaster", "value": 0.5 }));
    assert_eq!(stage.dmx(), [64, 64, 64]);
    stage.send(hold(0, json!(1.0)));
    stage.send(hold(1, json!(0.0)));
    assert_eq!(stage.dmx(), [0, 0, 0]);
    stage.send(hold(1, json!(null)));
    assert_eq!(stage.dmx(), [128, 128, 128]);
    stage.send(json!({ "type": "setBlackout", "on": true }));
    assert_eq!(stage.dmx(), [0, 0, 0]);
}

#[test]
fn steps_can_be_edited_while_the_scene_runs() {
    let mut stage = Stage::dimmers(2);
    stage.scene(json!({}), &[(0.2, ms(0), user()), (0.4, ms(0), user())]);
    stage.send(go(1));
    let store = |merge: bool| json!({ "type": "storeStep", "scene": 1, "step": 1, "merge": merge });
    stage.send(json!({ "type": "loadStep", "scene": 1, "step": 1 }));
    stage.set(1, json!({ "dimmer": 1.0 }));
    stage.send(store(false));
    stage.send(json!({ "type": "clearProgrammer" }));
    assert_eq!(stage.dmx(), [255, 0]);
    stage.set(2, json!({ "dimmer": 0.6 }));
    stage.send(store(true));
    stage.send(json!({ "type": "clearProgrammer" }));
    assert_eq!(stage.dmx(), [255, 153]);
    // Steps keep their number when they move, so the scene stays where it is.
    stage.send(json!({ "type": "moveStep", "scene": 1, "step": 1, "to": 1 }));
    assert_eq!(stage.dmx(), [255, 153]);
    stage.send(json!({ "type": "deleteStep", "scene": 1, "step": 1 }));
    stage.wait(25);
    assert_eq!(stage.dmx(), [102, 0]);
    stage.send(json!({ "type": "deleteScene", "scene": 1 }));
    assert_eq!(stage.dmx(), [0, 0]);
    stage.send(json!({ "type": "undo" }));
    assert!(stage.frame().scenes.is_empty());
}

#[test]
fn an_unpatched_fixture_leaves_every_look() {
    let mut stage = Stage::dimmers(2);
    stage.send(json!({ "type": "saveGroup", "group": { "name": "All", "fixtures": [1, 2] } }));
    stage.set(1, json!({ "dimmer": 1.0 }));
    stage.set(2, json!({ "dimmer": 1.0 }));
    stage.send(json!({ "type": "createScene", "name": "On" }));
    stage.send(json!({ "type": "unpatch", "fixtures": [2] }));
    let project = stage.show.project();
    assert_eq!(project.groups[0].fixtures, [1]);
    assert_eq!(project.scenes[0].steps[0].look.values.len(), 1);
}

#[test]
fn playback_and_masters_are_not_saved_or_undone() {
    let mut stage = Stage::dimmers(1);
    stage.scene(json!({}), &[(1.0, ms(0), user())]);
    let project = stage.show.project().clone();
    stage.show.mark_saved(project);
    stage.send(go(1));
    stage.send(json!({ "type": "setTempo", "bpm": 90 }));
    stage.send(json!({ "type": "setSpeed", "value": 2.0 }));
    stage.send(json!({ "type": "undo" }));
    // Undo went back past the last scene edit, and the live controls stayed.
    let snapshot = stage.show.snapshot();
    assert_eq!(snapshot.speeds[&0], 2.0);
    assert_eq!(bpm(&stage), 90.0);
    stage.send(json!({ "type": "redo" }));
    assert!(!stage.show.snapshot().unsaved);
}

#[test]
fn looks_survive_saving_and_older_files_still_open() {
    let mut stage = Stage::new(&["rgb", "dimmer"]);
    stage.send(json!({ "type": "savePreset", "preset": {
        "name": "Red", "fade": beats(2.0),
        "kind": { "type": "values", "values": { "red": 1.0 }, "own": { "1": { "red": 0.5 } } },
    } }));
    stage.send(json!({ "type": "usePreset", "preset": 1, "fixtures": [1] }));
    stage.set(2, json!({ "dimmer": 0.3 }));
    for template in effect_templates() {
        stage.effect(json!({ "fixtures": [1], "kind": template.kind }));
    }
    stage.send(json!({
        "type": "recordPreset",
        "preset": { "name": "Look", "kind": { "type": "look", "look": {} } },
    }));
    stage.send(json!({ "type": "createScene", "name": "Scene" }));
    let project = stage.show.project();
    let saved = serde_json::to_value(project).unwrap();
    let opened: Project = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(&opened, project);
    opened.validate().unwrap();

    let old = json!({
        "version": 1, "profiles": saved["profiles"], "fixtures": saved["fixtures"],
    });
    let opened: Project = serde_json::from_value(old).unwrap();
    assert!(opened.scenes.is_empty());

    // A look preset that contains itself would never finish rendering.
    let mut endless = saved;
    endless["presets"][1]["kind"]["look"]["presets"][0]["preset"] = json!(2);
    let opened: Project = serde_json::from_value(endless).unwrap();
    assert!(opened.validate().is_err());
}

#[test]
fn folders_are_kept_and_can_be_undone() {
    let mut stage = Stage::dimmers(2);
    stage.send(json!({ "type": "setFolder", "fixtures": [1, 2], "folder": " Truss " }));
    stage.send(json!({ "type": "setFolder", "fixtures": [2], "folder": "" }));
    let folders = |stage: &Stage| -> Vec<String> {
        let fixtures = &stage.show.project().fixtures;
        fixtures.iter().map(|f| f.folder.clone()).collect()
    };
    assert_eq!(folders(&stage), ["Truss", ""]);
    stage.send(json!({ "type": "undo" }));
    assert_eq!(folders(&stage), ["Truss", "Truss"]);
    assert!(stage
        .try_send(json!({ "type": "setFolder", "fixtures": [9], "folder": "A" }))
        .is_err());
}

#[test]
fn values_can_differ_between_lights_in_one_change() {
    let mut stage = Stage::dimmers(3);
    stage.send(json!({ "type": "setEach", "gesture": 1, "values": [
        [1, { "dimmer": 0.0 }], [2, { "dimmer": 0.5 }], [3, { "dimmer": 2.0, "red": 1.0 }],
    ] }));
    assert_eq!(stage.dmx(), [0, 128, 255]);
    stage.send(json!({ "type": "undo" }));
    assert_eq!(stage.dmx(), [0, 0, 0]);
}

#[test]
fn a_plan_shows_where_lights_go_without_moving_them() {
    let stage = Stage::new(&["rgb", "dimmer"]);
    let project = stage.show.project();
    let plan = |command: Value| {
        let command = serde_json::from_value(command).unwrap();
        hertz_engine::plan(project.clone(), command).map(|lights| {
            let place = |l: &hertz_engine::Planned| (l.id, l.universe, l.address, l.clash);
            lights.iter().map(place).collect::<Vec<_>>()
        })
    };
    let add = |address: Value| {
        json!({
            "type": "patch", "profile": project.profiles[0], "mode": 0, "name": "", "count": 2,
            "universe": 1, "address": address, "gap": 1,
        })
    };
    let expected = [(3, 1, 5, false), (4, 1, 9, false)];
    assert_eq!(plan(add(Value::Null)).unwrap(), expected);
    let expected = [(3, 1, 1, true), (4, 1, 5, false)];
    assert_eq!(plan(add(json!(1))).unwrap(), expected);
    assert!(plan(add(json!(510))).is_err());
    let move_up = json!({
        "type": "readdressAll", "fixtures": [2, 1], "universe": 2, "address": 1,
    });
    let expected = [(1, 2, 2, false), (2, 2, 1, false)];
    assert_eq!(plan(move_up).unwrap(), expected);
    assert!(plan(json!({ "type": "undo" })).is_err());
}

#[test]
fn the_monitor_knows_where_each_value_comes_from() {
    let mut stage = Stage::new(&["moving-head-rgbw", "dimmer"]);
    let sources = |stage: &Stage| stage.show.render().sources[&1][..10].to_vec();
    assert_eq!(sources(&stage), [0; 10]);

    stage.set(2, json!({ "dimmer": 1.0 }));
    stage.send(json!({ "type": "createScene", "name": "Scene" }));
    stage.send(json!({ "type": "clearProgrammer" }));
    stage.send(json!({ "type": "go", "scene": 1 }));
    stage.wait(1000);
    // The fine byte belongs to the same pan as the coarse one.
    stage.set(1, json!({ "pan": 0.2 }));
    assert_eq!(sources(&stage), [2, 2, 0, 0, 0, 0, 0, 0, 0, 1]);
    stage.set(2, json!({ "dimmer": 1.0 }));
    assert_eq!(sources(&stage)[9], 2);
    stage.send(json!({ "type": "setHighlight", "fixtures": [2] }));
    assert_eq!(sources(&stage)[9], 3);
}

#[test]
fn lights_move_along_the_addresses_together() {
    let mut stage = Stage::new(&["rgb", "dimmer", "rgb"]);
    let addresses = |stage: &Stage| -> Vec<u16> {
        let fixtures = &stage.show.project().fixtures;
        fixtures.iter().map(|f| f.address).collect()
    };
    let shift = |by: i32| json!({ "type": "moveAddresses", "fixtures": [1, 2], "by": by });
    stage.send(shift(10));
    assert_eq!(addresses(&stage), [11, 14, 5]);
    for by in [-11, 500, i32::MAX] {
        assert!(stage.try_send(shift(by)).is_err());
    }
    assert_eq!(addresses(&stage), [11, 14, 5]);
}

#[test]
fn finished_looks_are_added_together_or_not_at_all() {
    let mut stage = Stage::dimmers(2);
    let effect = |group: u32, fixture: u32| {
        json!({
            "id": 1, "fixtures": [fixture], "groups": [group],
            "kind": {
                "type": "curve", "duration": beats(1.0), "loop": true,
                "curves": [{ "attribute": "dimmer", "points": [{ "x": 0, "y": 1 }] }],
            },
        })
    };
    let looks = |preset: u32, effect: Value| {
        json!({ "type": "addLooks", "looks": {
            "groups": [{ "id": 1, "name": "All", "fixtures": [1, 2] }],
            "presets": [{ "id": 1, "name": "Full", "kind": { "type": "values", "values": { "dimmer": 1 } } }],
            "scenes": [{
                "id": 1, "name": "Both", "loop": true, "fadeOut": ms(0),
                "steps": [{
                    "id": 1, "fade": ms(0), "wait": ms(1000),
                    "look": { "values": {}, "presets": [{ "preset": preset, "fixtures": [1] }], "effects": [effect] },
                }],
            }],
        }})
    };
    let before = stage.show.project().clone();
    for (preset, effect) in [(2, effect(1, 1)), (1, effect(2, 1)), (1, effect(1, 3))] {
        assert!(stage.try_send(looks(preset, effect)).is_err());
        assert_eq!(*stage.show.project(), before);
    }
    stage.send(looks(1, effect(1, 1)));
    stage.send(json!({ "type": "go", "scene": 1 }));
    stage.wait(25);
    assert_eq!(stage.dmx(), [255, 255]);
    // The numbers are taken now.
    assert!(stage.try_send(looks(1, effect(1, 1))).is_err());
    stage.send(json!({ "type": "undo" }));
    assert_eq!(*stage.show.project(), before);
}

#[test]
fn new_looks_bring_their_touch_buttons() {
    let mut stage = Stage::dimmers(1);
    let button = |id: u32, scene: u32| {
        json!({
            "id": id, "x": 2 * id, "y": 0, "width": 2, "height": 1,
            "content": { "type": "control", "action": { "type": "scene", "scene": scene } },
        })
    };
    let looks = |scene: u32, page: Value| {
        json!({ "type": "addLooks", "looks": {
            "scenes": [{ "id": scene, "name": "New", "loop": true, "fadeOut": ms(0), "steps": [] }],
            "pages": [page],
        }})
    };
    stage.send(looks(
        1,
        json!({ "id": 0, "name": "Looks", "items": [button(1, 1)] }),
    ));
    let page = stage.show.project().touch_pages[0].clone();
    assert_eq!((page.id, page.items.len()), (1, 1));

    // A page that is there already gets more buttons.
    let before = stage.show.project().clone();
    let both = [button(1, 1), button(2, 2)];
    stage.send(looks(2, json!({ "id": 1, "name": "Looks", "items": both })));
    assert_eq!(stage.show.project().touch_pages.len(), 1);
    assert_eq!(stage.show.project().touch_pages[0].items.len(), 2);
    stage.send(json!({ "type": "undo" }));
    assert_eq!(*stage.show.project(), before);

    // Without the scene for a button, nothing is added.
    let missing = looks(2, json!({ "id": 0, "name": "", "items": [button(1, 9)] }));
    assert!(stage.try_send(missing).is_err());
    assert_eq!(*stage.show.project(), before);
}

#[test]
fn a_new_tempo_keeps_a_colour_effect_on_its_step() {
    let mut stage = Stage::new(&["rgb"]);
    // At 120 BPM, a step takes one beat of 500 ms plus 100 ms.
    let colours = json!([
        [0, 0, 0],
        [0.2, 0, 0],
        [0.4, 0, 0],
        [0.6, 0, 0],
        [0.8, 0, 0],
        [1, 0, 0]
    ]);
    stage.effect(json!({
        "id": 0, "fixtures": [1], "kind": {
            "type": "colour", "colours": colours, "delay": beats(1.0), "fade": ms(100),
        },
    }));
    let tempo = |bpm: u32| json!({ "type": "setTempo", "bpm": bpm });
    // Halfway through step 4 of the 17th round.
    stage.wait(600 * (16 * 6 + 3) + 300);
    let before = stage.frame().effects[0].cycles;
    assert!((before * 6.0 - 99.5).abs() < 0.001, "{before}");
    assert_eq!(stage.dmx::<1>(), [153]);
    for bpm in [60, 174, 90] {
        stage.send(tempo(bpm));
        let after = stage.frame().effects[0].cycles;
        assert!((after - before).abs() < 1e-9, "{before} became {after}");
        assert_eq!(stage.dmx::<1>(), [153]);
    }
    stage.send(tempo(60));
    // From here a step takes 1100 ms.
    stage.wait(550);
    assert_eq!(stage.dmx::<1>(), [204]);
    stage.wait(1100);
    assert_eq!(stage.dmx::<1>(), [255]);
}

#[test]
fn scenes_can_be_put_in_another_order_and_folder_while_they_run() {
    let mut stage = Stage::dimmers(1);
    for level in [0.2, 0.4, 0.6] {
        stage.scene(json!({}), &[(level, ms(0), ms(0))]);
    }
    let order = |stage: &Stage| -> Vec<_> {
        let scenes = stage.show.project().scenes.iter();
        scenes.map(|s| (s.id, s.settings.folder.clone())).collect()
    };
    let before = order(&stage);
    stage.send(go(1));
    let lit = stage.dmx::<1>();
    let place = |scene: u32, folder: &str| json!({ "scene": scene, "folder": folder });
    stage
        .send(json!({ "type": "arrangeScenes", "scenes": [place(3, "Intro"), place(1, "Intro")] }));
    assert_eq!(
        order(&stage),
        [(3, "Intro".into()), (1, "Intro".into()), (2, String::new())]
    );
    assert_eq!(stage.dmx(), lit);
    stage.send(json!({ "type": "undo" }));
    assert_eq!(order(&stage), before);
    assert!(stage
        .try_send(json!({ "type": "arrangeScenes", "scenes": [place(9, "")] }))
        .is_err());
}

/// The scenes that are not on their way out.
fn running(stage: &Stage) -> Vec<u32> {
    let scenes = serde_json::to_value(stage.frame().scenes).unwrap();
    let scenes = scenes.as_array().unwrap().iter();
    let staying = scenes.filter(|s| s["phase"] != "fadeOut");
    staying
        .map(|s| s["scene"].as_u64().unwrap() as u32)
        .collect()
}

/// Makes a scene of these values without a fade and leaves the programmer empty.
fn scene_of(stage: &mut Stage, values: &[(u32, Value)]) {
    for (fixture, values) in values {
        stage.set(*fixture, values.clone());
    }
    stage.send(json!({ "type": "createScene", "name": "Scene" }));
    stage.send(json!({ "type": "clearProgrammer" }));
}

#[test]
fn a_pressed_scene_ends_what_it_covers_and_leaves_the_rest() {
    let mut stage = Stage::new(&["moving-head-rgbw", "moving-head-rgbw"]);
    let both = |values: Value| [(1, values.clone()), (2, values)];
    scene_of(&mut stage, &both(json!({ "red": 0.0, "blue": 1.0 })));
    scene_of(&mut stage, &both(json!({ "red": 1.0, "blue": 0.0 })));
    scene_of(&mut stage, &both(json!({ "pan": 0.8 })));
    scene_of(&mut stage, &[(1, json!({ "red": 0.5, "blue": 0.5 }))]);
    let press = |stage: &mut Stage, scene| {
        stage.send(go(scene));
        stage.wait(600);
    };
    press(&mut stage, 1);
    press(&mut stage, 3);
    stage.send(go(2));
    stage.wait(100);
    // Blue can still be seen while red fades in.
    assert_eq!(running(&stage), [1, 3, 2]);
    stage.wait(500);
    assert_eq!(running(&stage), [3, 2]);
    // One light of two leaves something for red to show.
    press(&mut stage, 4);
    assert_eq!(running(&stage), [3, 2, 4]);
    stage.send(stop(4));
    stage.wait(600);
    assert_eq!(stage.frame().fixtures[0].colour[0], 1.0);

    // A held button gives everything back, and a scene that is turned down covers nothing.
    stage.send(json!({ "type": "go", "scene": 1, "onTop": true }));
    stage.wait(600);
    assert_eq!(running(&stage), [3, 2, 1]);
    stage.send(go(1));
    stage.send(json!({ "type": "setSceneLevel", "scene": 1, "value": 0.5 }));
    stage.wait(600);
    assert_eq!(running(&stage), [3, 2, 1]);
}

#[test]
fn a_pressed_scene_takes_its_part_out_of_the_programmer() {
    let mut stage = Stage::new(&["moving-head-rgbw", "moving-head-rgbw"]);
    scene_of(&mut stage, &[(1, json!({ "dimmer": 1.0, "red": 0.0 }))]);
    let time = beats(4.0);
    let curves = json!([{ "attribute": "dimmer", "points": ramp() }, { "attribute": "pan", "points": ramp() }]);
    for id in [1, 2] {
        stage.set(id, json!({ "red": 1.0, "tilt": 0.2 }));
    }
    stage.effect(json!({
        "fixtures": [1, 2],
        "kind": { "type": "curve", "curves": curves, "duration": time, "loop": true },
    }));
    let before = stage.show.snapshot();
    // The programmer is kept while it is blind.
    stage.send(json!({ "type": "setBlind", "on": true }));
    stage.send(go(1));
    assert_eq!(stage.show.snapshot().programmer, before.programmer);
    stage.send(json!({ "type": "setBlind", "on": false }));

    let red = |stage: &Stage| stage.frame().fixtures[0].colour[0];
    assert_eq!(red(&stage), 1.0);
    stage.send(go(1));
    assert_eq!(red(&stage), 1.0);
    stage.wait(250);
    assert!((red(&stage) - 0.5).abs() < 0.01);
    stage.wait(250);
    assert_eq!(red(&stage), 0.0);
    let after = stage.show.snapshot();
    let values = |id| serde_json::to_value(&after.programmer[&id]).unwrap();
    assert_eq!(values(1).as_object().unwrap().len(), 1);
    assert_eq!(values(2).as_object().unwrap().len(), 2);
    // Light 1 keeps only the movement of the effect.
    let effects = serde_json::to_value(&after.programmer_effects).unwrap();
    assert_eq!(effects[0]["fixtures"], json!([2]));
    assert_eq!(effects[1]["fixtures"], json!([1]));
    assert_eq!(effects[1]["kind"]["curves"][0]["attribute"], "pan");
    assert_eq!(effects[1]["kind"]["curves"].as_array().unwrap().len(), 1);

    stage.send(json!({ "type": "undo" }));
    let undone = stage.show.snapshot();
    assert_eq!(undone.programmer, before.programmer);
    assert_eq!(undone.programmer_effects, before.programmer_effects);
}

#[test]
fn a_pressed_scene_leaves_what_a_preset_does_besides_it() {
    let mut stage = Stage::new(&["moving-head-rgbw", "moving-head-rgbw"]);
    scene_of(&mut stage, &[(1, json!({ "red": 0.0 }))]);
    stage.send(json!({ "type": "savePreset", "preset": {
        "name": "Look", "kind": { "type": "values", "values": { "red": 1.0, "tilt": 0.7 }, "own": {} },
    } }));
    stage.send(json!({ "type": "usePreset", "preset": 1, "fixtures": [1, 2] }));
    stage.wait(5000);
    stage.send(go(1));
    stage.wait(600);
    let show = stage.show.snapshot();
    assert_eq!(show.programmer_presets[0].fixtures, [2].into());
    assert_eq!(
        serde_json::to_value(&show.programmer).unwrap(),
        json!({ "1": { "tilt": 0.7_f32 } })
    );
}

#[test]
fn saving_a_scene_hands_the_lights_over_without_a_jump() {
    let mut stage = Stage::new(&["moving-head-rgbw", "moving-head-rgbw"]);
    let fixtures = json!([1, 2]);
    stage.effect(json!({
        "fixtures": fixtures, "phase": { "spread": 360 }, "kind": dimmer_curve(ramp(), beats(8.0)),
    }));
    stage.wait(1300);
    // It joins the timeline of the first one.
    stage.effect(json!({ "fixtures": fixtures, "kind": {
        "type": "colour", "colours": [[1, 0, 0], [0, 0, 1]], "delay": beats(0.0), "fade": beats(4.0),
    } }));
    stage.wait(1000);
    let before = stage.dmx::<20>();
    stage.send(json!({ "type": "createScene", "name": "Wave", "folder": "Looks", "start": true }));
    assert_eq!(stage.dmx::<20>(), before);
    let show = stage.show.snapshot();
    assert!(show.programmer_effects.is_empty());
    assert_eq!(show.project.scenes[0].settings.folder, "Looks");
    assert_eq!(running(&stage), [1]);

    stage.send(json!({ "type": "undo" }));
    let show = stage.show.snapshot();
    assert!(show.project.scenes.is_empty());
    assert_eq!(show.programmer_effects.len(), 2);

    // Only the color is stored, and the dimmer goes on by hand.
    stage.send(json!({
        "type": "createScene", "name": "Color", "start": true,
        "attributes": ["red", "green", "blue", "white"],
    }));
    let show = stage.show.snapshot();
    assert_eq!(show.project.scenes[0].steps[0].look.effects.len(), 1);
    assert_eq!(show.programmer_effects.len(), 1);
    assert_eq!(stage.dmx::<20>(), before);

    // While the programmer is blind, nothing on stage changes.
    stage.send(json!({ "type": "setBlind", "on": true }));
    let before = stage.dmx::<20>();
    stage.send(json!({ "type": "createScene", "name": "Later", "start": true }));
    assert!(stage.show.snapshot().programmer_effects.is_empty());
    assert_eq!(running(&stage), [1]);
    assert_eq!(stage.dmx::<20>(), before);
}

#[test]
fn an_effect_travels_over_the_stage_by_its_pattern() {
    let mut stage = Stage::dimmers(4);
    stage.send(json!({ "type": "placeFixtures", "positions": [[1, 0, 0], [2, 1, 0], [3, 2, 0], [4, 3, 0]] }));
    let points = json!([
        { "x": 0.0, "y": 1.0, "line": { "type": "hold" } }, { "x": 0.5, "y": 0.0 },
    ]);
    let mut effect = json!({
        "fixtures": [2, 4, 1, 3], "phase": { "spread": 360 }, "pattern": { "direction": "out" },
        "kind": dimmer_curve(points, beats(2.0)),
    });
    stage.effect(effect.clone());
    stage.wait(100);
    assert_eq!(stage.dmx(), [0, 255, 255, 0]);
    stage.wait(500);
    assert_eq!(stage.dmx(), [255, 0, 0, 255]);
    effect["id"] = json!(1);
    effect["pattern"] = json!({ "direction": "left", "repeat": 2 });
    stage.effect(effect);
    assert_eq!(stage.dmx(), [255, 0, 255, 0]);
}

#[test]
fn an_effect_can_replace_what_moves_the_same_functions() {
    let mut stage = Stage::new(&["moving-head-rgbw", "moving-head-rgbw", "moving-head-rgbw"]);
    let dimmer = dimmer_curve(ramp(), beats(4.0));
    let colour = json!({ "type": "colour", "colours": [[1, 0, 0]], "delay": beats(1.0), "fade": beats(0.0) });
    stage.effect(json!({ "fixtures": [1, 2, 3], "kind": dimmer.clone() }));
    stage.effect(json!({ "fixtures": [1, 2, 3], "kind": colour }));
    let replace = |stage: &mut Stage, id: u32, fixtures: Value| {
        let effect = json!({ "id": id, "fixtures": fixtures, "kind": dimmer.clone() });
        stage.send(json!({ "type": "saveEffect", "effect": effect, "replace": true }));
    };
    let lights = |stage: &Stage| -> Vec<_> {
        let effects = stage.show.snapshot().programmer_effects.clone();
        effects.iter().map(|e| (e.id, e.fixtures.clone())).collect()
    };
    replace(&mut stage, 0, json!([2]));
    assert_eq!(
        lights(&stage),
        [(1, vec![1, 3]), (2, vec![1, 2, 3]), (3, vec![2])]
    );
    replace(&mut stage, 1, json!([1, 2, 3]));
    assert_eq!(lights(&stage), [(1, vec![1, 2, 3]), (2, vec![1, 2, 3])]);
}

#[test]
fn a_changed_scene_takes_its_lights_back_without_a_jump() {
    let mut stage = Stage::new(&["moving-head-rgbw"]);
    scene_of(&mut stage, &[(1, json!({ "dimmer": 1.0 }))]);
    stage.send(json!({ "type": "loadStep", "scene": 1, "step": 1 }));
    stage.effect(json!({ "fixtures": [1], "kind": dimmer_curve(ramp(), beats(8.0)) }));
    stage.wait(900);
    let before = stage.dmx::<9>();
    stage
        .send(json!({ "type": "storeStep", "scene": 1, "step": 1, "merge": false, "start": true }));
    assert_eq!(stage.dmx::<9>(), before);
    let show = stage.show.snapshot();
    assert!(show.programmer_effects.is_empty() && show.programmer.is_empty());
    assert_eq!(show.project.scenes[0].steps[0].look.effects.len(), 1);
    stage.send(json!({ "type": "undo" }));
    let show = stage.show.snapshot();
    assert_eq!(show.programmer_effects.len(), 1);
    assert!(show.project.scenes[0].steps[0].look.effects.is_empty());
}

#[test]
fn a_new_step_can_take_over_the_lights_at_once() {
    let mut stage = Stage::new(&["moving-head-rgbw"]);
    scene_of(&mut stage, &[(1, json!({ "dimmer": 1.0 }))]);
    stage.send(json!({ "type": "loadStep", "scene": 1, "step": 1 }));
    stage.effect(json!({ "fixtures": [1], "kind": dimmer_curve(ramp(), beats(8.0)) }));
    stage.wait(900);
    let before = stage.dmx::<9>();
    stage.send(json!({ "type": "addStep", "scene": 1, "start": true }));
    assert_eq!(stage.dmx::<9>(), before);
    let show = stage.show.snapshot();
    assert!(show.programmer_effects.is_empty());
    assert_eq!(show.project.scenes[0].steps.len(), 2);
    stage.send(json!({ "type": "undo" }));
    let show = stage.show.snapshot();
    assert_eq!(show.programmer_effects.len(), 1);
    assert_eq!(show.project.scenes[0].steps.len(), 1);
}

#[test]
fn a_chase_that_takes_over_fades_the_lights_that_it_reaches_later() {
    let mut stage = Stage::dimmers(2);
    let full = json!({ "dimmer": 1.0 });
    scene_of(&mut stage, &[(1, full.clone()), (2, full.clone())]);
    scene_of(&mut stage, &[(1, full.clone())]);
    stage.set(2, full);
    stage.send(json!({ "type": "addStep", "scene": 2 }));
    stage.send(json!({ "type": "clearProgrammer" }));
    stage.send(go(1));
    stage.wait(2000);
    stage.send(go(2));
    let mut last = 255;
    for _ in 0..50 {
        stage.wait(20);
        let [_, second] = stage.dmx::<2>();
        assert!(last - second < 30, "it jumped from {last} to {second}");
        last = second;
    }
    assert_eq!(stage.dmx(), [255, 0]);
    assert_eq!(running(&stage), [2]);
}

#[test]
fn storing_the_same_again_keeps_the_history() {
    let mut stage = Stage::dimmers(1);
    // A dimmer cannot pan, so no scene ever takes this over.
    let points = json!([{ "attribute": "pan", "points": ramp() }]);
    let kind = json!({ "type": "curve", "curves": points, "duration": beats(4.0), "loop": true });
    stage.set(1, json!({ "dimmer": 1.0 }));
    stage.effect(json!({ "fixtures": [1], "kind": kind }));
    stage.send(json!({ "type": "createScene", "name": "Scene", "start": true }));
    let store =
        json!({ "type": "storeStep", "scene": 1, "step": 1, "merge": false, "start": true });
    stage.send(store.clone());
    stage.send(store);
    for _ in 0..2 {
        stage.send(json!({ "type": "undo" }));
    }
    assert!(stage.show.snapshot().project.scenes.is_empty());
    assert!(stage.show.snapshot().can_undo);
}

#[test]
fn lights_are_drawn_larger_together_and_one_undo_takes_it_back() {
    let mut stage = Stage::dimmers(3);
    let sizes = |stage: &Stage| -> Vec<f32> {
        let fixtures = &stage.show.project().fixtures;
        fixtures.iter().map(|f| f.size).collect()
    };
    let size =
        |size: f32| json!({ "type": "setSize", "fixtures": [1, 3], "size": size, "gesture": 7 });
    for step in [1.2, 1.6, 2.0] {
        stage.send(size(step));
    }
    assert_eq!(sizes(&stage), [2.0, 1.0, 2.0]);
    // Too small to click, and larger than any stage.
    for wrong in [0.0, 0.4, 5.0] {
        assert!(stage.try_send(size(wrong)).is_err());
    }
    stage.send(json!({ "type": "undo" }));
    assert_eq!(sizes(&stage), [1.0, 1.0, 1.0]);
}
