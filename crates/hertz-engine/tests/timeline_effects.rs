//! Effects that play during a part of a loop, and the ways through the lights that came with them.

// The other tests use the rest of it.
#[allow(dead_code)]
mod stage;

use serde_json::{json, Value};
use stage::{beats, ms, Stage};

/// One beat at the tempo that a show starts with.
const BEAT: u64 = 500;

fn curve(points: &[(f32, f32, &str)], length: f32) -> Value {
    let point =
        |(x, y, line): &(f32, f32, &str)| json!({ "x": x, "y": y, "line": { "type": line } });
    json!({
        "type": "curve", "duration": beats(length), "loop": true,
        "curves": [{ "attribute": "dimmer", "points": points.iter().map(point).collect::<Vec<_>>() }],
    })
}

fn full() -> Value {
    curve(&[(0.0, 1.0, "hold")], 4.0)
}

/// Lit for the first quarter of its round.
fn quarter(length: f32) -> Value {
    curve(&[(0.0, 1.0, "hold"), (0.25, 0.0, "hold")], length)
}

fn effect(count: u32, kind: Value, more: Value) -> Value {
    let mut effect = json!({
        "fixtures": (1..=count).collect::<Vec<_>>(), "phase": { "start": 0.0, "spread": 0.0 }, "kind": kind,
    });
    effect
        .as_object_mut()
        .unwrap()
        .extend(more.as_object().unwrap().clone());
    effect
}

fn dmx<const N: usize>(stage: &mut Stage, wait: u64) -> [u8; N] {
    stage.wait(wait);
    stage.dmx()
}

#[test]
fn an_effect_plays_in_its_part_of_the_loop() {
    let mut stage = Stage::dimmers(1);
    stage.set(1, json!({ "dimmer": 0.2 }));
    stage.effect(effect(
        1,
        full(),
        json!({ "during": { "start": 1.0, "length": 2.0, "every": 4.0 } }),
    ));
    // Half a beat into each beat, over two rounds of the loop.
    let mut seen = vec![dmx::<1>(&mut stage, BEAT / 2)[0]];
    for _ in 0..7 {
        seen.push(dmx::<1>(&mut stage, BEAT)[0]);
    }
    assert_eq!(seen, [51, 255, 255, 51, 51, 255, 255, 51]);
    let beat = stage.frame().effects[0].beat.unwrap();
    assert!((beat - 3.5).abs() < 1e-6, "{beat}");
}

#[test]
fn it_fades_and_changes_its_strength() {
    let fading = json!({ "during": { "start": 0.0, "length": 4.0, "every": 8.0, "fadeIn": 2.0, "fadeOut": 1.0 } });
    let mut stage = Stage::dimmers(1);
    stage.set(1, json!({ "dimmer": 1.0 }));
    stage.effect(effect(1, full(), fading));
    // A dimmer fades from dark, not from what the light does without it.
    assert_eq!(stage.dmx(), [0]);
    let seen: Vec<_> = (0..4).map(|_| dmx::<1>(&mut stage, BEAT)[0]).collect();
    assert_eq!(seen, [128, 255, 255, 255]);
    assert_eq!(dmx::<1>(&mut stage, 7 * BEAT + BEAT / 2)[0], 128);

    let growing =
        json!({ "during": { "start": 0.0, "length": 4.0, "every": 4.0, "from": 0.2, "to": 1.0 } });
    let mut stage = Stage::dimmers(1);
    stage.effect(effect(1, full(), growing));
    assert_eq!(stage.dmx(), [51]);
    assert_eq!(dmx::<1>(&mut stage, 2 * BEAT), [153]);
}

#[test]
fn it_begins_anew_every_time_also_in_milliseconds() {
    for length in [beats(4.0), ms(2000)] {
        let mut kind = quarter(4.0);
        kind["duration"] = length.clone();
        // The loop is no multiple of the round, so the round would drift without a new start.
        let part = json!({ "during": { "start": 1.0, "length": 2.0, "every": 3.0 } });
        let mut stage = Stage::dimmers(1);
        stage.effect(effect(1, kind, part));
        let mut seen = vec![dmx::<1>(&mut stage, BEAT / 2)[0]];
        for _ in 0..5 {
            seen.push(dmx::<1>(&mut stage, BEAT)[0]);
        }
        assert_eq!(seen, [0, 255, 0, 0, 255, 0], "{length}");
    }
}

#[test]
fn a_curve_that_plays_once_does_so_in_every_loop() {
    let mut hit = quarter(4.0);
    hit["loop"] = json!(false);
    let mut stage = Stage::dimmers(1);
    let part = json!({ "during": { "start": 0.0, "length": 8.0, "every": 8.0 } });
    stage.effect(effect(1, hit, part));
    let mut seen = vec![dmx::<1>(&mut stage, BEAT / 2)[0]];
    for _ in 0..8 {
        seen.push(dmx::<1>(&mut stage, BEAT)[0]);
    }
    assert_eq!(seen, [255, 0, 0, 0, 0, 0, 0, 0, 255]);
}

#[test]
fn a_muted_effect_does_nothing() {
    let mut stage = Stage::dimmers(1);
    stage.effect(effect(1, full(), json!({ "muted": true })));
    assert_eq!(stage.dmx(), [0]);
}

#[test]
fn rounds_can_go_back_and_forth_or_start_over() {
    let along = |turns: &str| {
        json!({
            "phase": { "start": 0.0, "spread": 360.0 }, "pattern": { "direction": "right", "turns": turns },
        })
    };
    let lit = |stage: &mut Stage| -> Vec<Vec<usize>> {
        let mut seen = Vec::new();
        for step in 0..8 {
            let wait = if step == 0 { BEAT / 2 } else { BEAT };
            let now: [u8; 4] = dmx(stage, wait);
            seen.push((0..4).filter(|light| now[*light] > 0).collect());
        }
        seen
    };
    // Each light is lit for one beat, and one way takes four.
    let mut stage = Stage::dimmers(4);
    stage.effect(effect(4, quarter(4.0), along("backAndForth")));
    let there = [[0], [1], [2], [3]];
    let back = [[3], [2], [1], [0]];
    assert_eq!(lit(&mut stage), [there, back].concat());

    let mut stage = Stage::dimmers(4);
    let stays = curve(&[(0.0, 1.0, "hold"), (1.0, 0.0, "hold")], 4.0);
    stage.effect(effect(4, stays, along("startOver")));
    let fills = [vec![0], vec![0, 1], vec![0, 1, 2], vec![0, 1, 2, 3]];
    assert_eq!(lit(&mut stage), [fills.clone(), fills].concat());
}

/// Red and blue, which take one beat each to become the other.
fn colours(style: &str) -> Value {
    json!({
        "type": "colour", "colours": [[1, 0, 0], [0, 0, 1]], "style": style, "delay": beats(0.0), "fade": beats(1.0),
    })
}

#[test]
fn colours_fade_in_from_the_ones_below() {
    let mut stage = Stage::new(&["rgbw"]);
    stage.set(1, json!({ "green": 1.0, "blue": 0.0 }));
    let part = json!({ "during": { "start": 0.0, "length": 4.0, "every": 4.0, "fadeIn": 4.0 } });
    let mut still = colours("round");
    still["fade"] = beats(0.0);
    stage.effect(effect(1, still, part));
    let [red, green, blue, _]: [u8; 4] = dmx(&mut stage, 2 * BEAT);
    assert_eq!([green, blue], [128, 0]);
    assert!(red >= 128, "{red}");
}

#[test]
fn colours_without_any_time_stand_side_by_side() {
    let mut stage = Stage::new(&["rgbw"; 6]);
    let mut still = colours("round");
    still["colours"] = json!([[1, 0, 0], [0, 1, 0], [0, 0, 1]]);
    still["fade"] = beats(0.0);
    let spread = json!({ "phase": { "start": 0.0, "spread": 360.0 } });
    stage.effect(effect(6, still, spread));
    let seen: [u8; 24] = dmx(&mut stage, BEAT);
    let lit = |light: &[u8]| light.iter().position(|level| *level == 255).unwrap();
    let order: Vec<_> = seen.chunks(4).map(lit).collect();
    assert_eq!(order, [0, 0, 1, 1, 2, 2]);
}

#[test]
fn liquid_and_flames_mix_the_colours_and_differ_between_lights() {
    for style in ["liquid", "flames"] {
        let mut stage = Stage::new(&["rgbw"; 6]);
        stage.effect(effect(
            6,
            colours(style),
            json!({ "phase": { "start": 0.0, "spread": 360.0 } }),
        ));
        let mut frames = Vec::new();
        for _ in 0..8 {
            let seen: [u8; 24] = dmx(&mut stage, BEAT / 4);
            for light in seen.chunks(4) {
                let sum = u16::from(light[0]) + u16::from(light[2]);
                assert!(
                    sum.abs_diff(255) <= 1 && light[1] == 0,
                    "{style}: {light:?}"
                );
            }
            assert!(seen.chunks(4).any(|light| light != &seen[..4]), "{style}");
            frames.push(seen);
        }
        assert!(frames.windows(2).all(|pair| pair[0] != pair[1]), "{style}");
    }
}

#[test]
fn a_fan_opens_from_the_middle() {
    let mut stage = Stage::new(&["moving-head-rgbw"; 3]);
    let sides = json!({ "type": "points", "points": [[-0.5, 0.0], [0.5, 0.0]] });
    let kind = json!({
        "type": "position", "duration": beats(4.0), "relative": true, "fan": true,
        "path": { "shape": sides, "size": [0.4, 0.4], "center": [0.5, 0.5] },
    });
    stage.effect(effect(
        3,
        kind,
        json!({ "pattern": { "direction": "right" } }),
    ));
    let pans = |stage: &Stage| -> Vec<f32> {
        let lights = stage.frame().fixtures.into_iter();
        lights.map(|l| (l.pan.unwrap() * 100.0).round()).collect()
    };
    assert_eq!(pans(&stage), [70.0, 50.0, 30.0]);
    stage.wait(2 * BEAT);
    assert_eq!(pans(&stage), [30.0, 50.0, 70.0]);
}

#[test]
fn all_effects_change_together_and_go_on_where_they_are() {
    let mut stage = Stage::dimmers(2);
    let hits = |id: u32| {
        let mut hits = effect(1, quarter(4.0), json!({ "id": id }));
        hits["during"] = json!({ "start": 0.0, "length": 8.0, "every": 8.0 });
        hits
    };
    let set = |effects: Value| json!({ "type": "setEffects", "effects": effects });
    stage.send(set(json!([hits(0), hits(0)])));
    let ids = |stage: &Stage| -> Vec<u32> {
        let effects = &stage.show.snapshot().programmer_effects;
        effects.iter().map(|e| e.id).collect()
    };
    assert_eq!(ids(&stage), [1, 2]);
    // Another half beat in, one is taken away and one comes, and the first does not start over.
    stage.wait(BEAT / 2 + 3 * BEAT);
    stage.send(set(json!([hits(2), hits(0)])));
    assert_eq!(ids(&stage), [2, 3]);
    let beats: Vec<_> = stage.frame().effects.iter().map(|e| e.beat).collect();
    assert!(
        beats.iter().all(|b| (b.unwrap() - 3.5).abs() < 1e-6),
        "{beats:?}"
    );
    stage.send(json!({ "type": "undo" }));
    assert_eq!(ids(&stage), [1, 2]);
}

#[test]
fn effects_play_from_any_beat() {
    let mut stage = Stage::dimmers(1);
    let late = json!({ "during": { "start": 6.0, "length": 2.0, "every": 8.0 } });
    let mut timed = effect(1, quarter(4.0), late);
    timed["kind"]["duration"] = ms(2000);
    stage.effect(timed);
    assert_eq!(stage.dmx(), [0]);
    stage.wait(BEAT / 4);
    stage.send(json!({ "type": "playEffectsFrom", "beat": 6.0 }));
    // It stays on the beat of the music.
    assert_eq!(dmx::<1>(&mut stage, BEAT / 4), [255]);
    let beat = stage.frame().effects[0].beat.unwrap();
    assert!((beat - 6.5).abs() < 1e-6, "{beat}");
    assert_eq!(dmx::<1>(&mut stage, BEAT), [0]);
}
