//! The main tempo following a DJ.

mod stage;

use hertz_model::OutsideBeat;
use serde_json::json;
use stage::{beats, ms, Stage};

/// A DJ who started a track at `start` milliseconds.
struct Dj {
    bpm: f32,
    start: f64,
}

impl Dj {
    fn beat(&self, now: u64) -> OutsideBeat {
        let beats = (now as f64 - self.start) * f64::from(self.bpm) / 60_000.0;
        OutsideBeat {
            bpm: self.bpm,
            bar: beats.rem_euclid(4.0),
        }
    }
}

/// Plays on while the tempo follows, and checks that the beat only ever goes forward.
fn follow(stage: &mut Stage, dj: &Dj, ms: u64) {
    for _ in 0..ms / 25 {
        let before = position(stage);
        stage.wait(25);
        assert!(position(stage) > before);
        stage.show.follow_tempo(Some(dj.beat(stage.now)));
    }
}

fn position(stage: &Stage) -> f64 {
    stage.frame().beats[0].beat
}

/// How far the tempo is from the beat of the DJ, at most half a beat.
fn off(stage: &Stage, dj: &Dj, scale: f64) -> f64 {
    let off = dj.beat(stage.now).bar * scale - position(stage);
    off - off.round()
}

#[test]
fn the_beat_catches_up_without_jumping() {
    let mut stage = Stage::dimmers(1);
    stage.wait(1000);
    for start in [1000.0, 1100.0, 1214.0, 1300.0, 1400.0] {
        let dj = Dj { bpm: 140.0, start };
        // Two beats.
        follow(&mut stage, &dj, 875);
        let off = off(&stage, &dj, 1.0);
        assert!(off.abs() < 0.03, "{off} beats off");
        assert_eq!(stage.frame().beats[0].bpm, 140.0);
    }
}

#[test]
fn scenes_change_on_the_beat_of_the_dj() {
    let mut stage = Stage::dimmers(1);
    stage.scene(
        json!({}),
        &[(1.0, ms(0), beats(1.0)), (0.0, ms(0), beats(1.0))],
    );
    // Started on its own beat, before the DJ comes in at another tempo and half a beat off.
    stage.send(json!({ "type": "go", "scene": 1 }));
    stage.wait(1000);
    let dj = Dj {
        bpm: 128.0,
        start: 1250.0,
    };
    follow(&mut stage, &dj, 20_000);
    let mut changes = 0;
    let mut last = stage.dmx::<1>();
    for _ in 0..400 {
        follow(&mut stage, &dj, 25);
        let now = stage.dmx::<1>();
        if now != last {
            // The first frame after the beat, which lasts 469 ms.
            let late = dj.beat(stage.now).bar.fract();
            assert!(late < 0.06, "{late} beats late");
            changes += 1;
        }
        last = now;
    }
    assert!((21..=22).contains(&changes), "{changes}");
}

#[test]
fn effects_run_in_time_with_the_dj() {
    let mut stage = Stage::dimmers(1);
    stage.wait(1000);
    // Goes from dark to full on every beat.
    let points = json!([{ "x": 0.0, "y": 0.0 }, { "x": 1.0, "y": 1.0 }]);
    stage.effect(json!({
        "id": 0, "fixtures": [1], "kind": {
            "type": "curve", "duration": beats(1.0), "loop": true,
            "curves": [{ "attribute": "dimmer", "points": points }],
        },
    }));
    let dj = Dj {
        bpm: 174.0,
        start: 1130.0,
    };
    follow(&mut stage, &dj, 5000);
    for _ in 0..200 {
        follow(&mut stage, &dj, 25);
        let shown = f64::from(stage.dmx::<1>()[0]) / 255.0;
        let off = shown - dj.beat(stage.now).bar.fract();
        assert!((off - off.round()).abs() < 0.01, "{off} beats off");
    }
}

#[test]
fn half_and_double_tempo_stay_on_the_beat() {
    let mut stage = Stage::dimmers(1);
    let dj = Dj {
        bpm: 140.0,
        start: 0.0,
    };
    follow(&mut stage, &dj, 1000);
    let scale = |factor: f32| json!({ "type": "scaleTempo", "factor": factor });
    stage.send(scale(0.5));
    follow(&mut stage, &dj, 3000);
    assert_eq!(stage.frame().beats[0].bpm, 70.0);
    assert!(off(&stage, &dj, 0.5).abs() < 0.01);
    stage.send(scale(2.0));
    stage.send(scale(2.0));
    follow(&mut stage, &dj, 3000);
    assert_eq!(stage.frame().beats[0].bpm, 280.0);
    assert!(off(&stage, &dj, 2.0).abs() < 0.01);
    assert!(stage.try_send(scale(1.5)).is_err());
    assert!(stage.try_send(scale(4.0)).is_err());
}

#[test]
fn the_tempo_goes_on_when_the_dj_is_gone() {
    let mut stage = Stage::dimmers(1);
    let dj = Dj {
        bpm: 140.0,
        start: 0.0,
    };
    follow(&mut stage, &dj, 2000);
    let tempo = json!({ "type": "setTempo", "bpm": 100 });
    for command in [
        tempo.clone(),
        json!({ "type": "tapTempo", "sync": true }),
        json!({ "type": "syncBeat" }),
    ] {
        assert!(stage.try_send(command).unwrap_err().contains("DJ"));
    }
    stage.show.follow_tempo(None);
    let before = position(&stage);
    stage.wait(6000);
    assert!((position(&stage) - before - 14.0).abs() < 0.001);
    stage.send(tempo);
    assert_eq!(stage.frame().beats[0].bpm, 100.0);
}
