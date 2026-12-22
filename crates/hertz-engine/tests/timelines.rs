//! Plays timelines against a clock the test controls.

mod stage;

use hertz_model::{Heard, Playing, Project, SoundOutput};
use serde_json::{json, Value};
use stage::{beats, ms, Stage};

fn play(from_ms: Option<f64>) -> Value {
    json!({ "type": "playTimeline", "timeline": 1, "fromMs": from_ms })
}

fn seek(position_ms: f64) -> Value {
    json!({ "type": "seekTimeline", "timeline": 1, "positionMs": position_ms })
}

fn scene_clip(scene: u32, start: f64, length: f64, more: Value) -> Value {
    let mut clip = json!({
        "lane": 1, "startMs": start, "lengthMs": length,
        "content": { "type": "scene", "scene": scene },
    });
    for (key, value) in more.as_object().unwrap() {
        let target = if ["offsetMs", "id", "lane"].contains(&key.as_str()) {
            &mut clip
        } else {
            &mut clip["content"]
        };
        target[key] = value.clone();
    }
    clip
}

fn points(points: &[(f64, f32)]) -> Value {
    let points = points.iter();
    points
        .map(|(at, value)| json!({ "atMs": at, "value": value }))
        .collect()
}

trait TimelineStage {
    fn timeline(&mut self, clips: Value);
    fn settings(&mut self, more: Value);
    fn level(&self) -> u8;
    fn position(&self) -> Option<f64>;
}

impl TimelineStage for Stage {
    fn timeline(&mut self, clips: Value) {
        self.send(json!({ "type": "createTimeline", "name": "Show" }));
        self.send(json!({ "type": "saveClips", "timeline": 1, "clips": clips }));
    }

    fn settings(&mut self, more: Value) {
        let mut settings = json!({ "name": "Show", "bpm": 120, "fadeOut": ms(0) });
        for (key, value) in more.as_object().unwrap() {
            settings[key] = value.clone();
        }
        self.send(json!({ "type": "setTimelineSettings", "timeline": 1, "settings": settings }));
    }

    fn level(&self) -> u8 {
        self.dmx::<1>()[0]
    }

    fn position(&self) -> Option<f64> {
        let timelines = self.frame().timelines;
        timelines.first().map(|timeline| timeline.position_ms)
    }
}

/// Scene 1 holds the light at 20 percent and scene 2 at 100 percent. Both fade in for 200 ms.
fn two_scenes() -> Stage {
    let mut stage = Stage::dimmers(1);
    stage.scene(json!({}), &[(0.2, ms(200), ms(1000))]);
    stage.scene(json!({}), &[(1.0, ms(200), ms(1000))]);
    stage
}

#[test]
fn clips_play_at_their_time_and_fade_into_each_other() {
    let mut stage = two_scenes();
    stage.timeline(json!([
        scene_clip(1, 1000.0, 1000.0, json!({})),
        scene_clip(2, 2000.0, 1000.0, json!({})),
        scene_clip(2, 4000.0, 1000.0, json!({})),
    ]));
    stage.send(play(None));
    stage.wait(500);
    assert_eq!(stage.level(), 0);
    stage.wait(600);
    assert_eq!(stage.level(), 26, "halfway into the first clip's fade");
    stage.wait(800);
    assert_eq!(stage.level(), 51);
    stage.wait(200);
    assert_eq!(
        stage.level(),
        153,
        "fading from the first clip, not from black"
    );
    stage.wait(800);
    assert_eq!(stage.level(), 255);
    stage.wait(200);
    assert_eq!(stage.level(), 0, "nothing in the gap");
    stage.wait(1000);
    assert_eq!(stage.level(), 128, "after a gap it fades in from black");
    stage.wait(1000);
    assert_eq!((stage.level(), stage.position()), (0, None), "the end");
}

#[test]
fn a_position_looks_the_same_however_playback_got_there() {
    let build = || {
        let mut stage = Stage::new(&["dimmer-rgb", "moving-head-rgbw"]);
        stage.effect(json!({
            "fixtures": [1], "groups": [],
            "kind": { "type": "colour", "colours": [[1, 0, 0], [0, 0, 1]], "delay": beats(0.5), "fade": ms(130) },
        }));
        stage.effect(json!({
            "fixtures": [1, 2], "groups": [], "phase": { "start": 0, "spread": 180 },
            "kind": {
                "type": "curve", "duration": ms(900), "loop": true,
                "curves": [{ "attribute": "dimmer", "points": [{ "x": 0, "y": 0 }, { "x": 1, "y": 1 }] }],
            },
        }));
        stage.scene(
            json!({ "restartEffects": true }),
            &[(0.5, ms(300), beats(1.0)), (0.8, beats(0.5), ms(410))],
        );
        let speed = json!([
            { "atMs": 0, "value": 0.5, "line": { "type": "smooth" } },
            { "atMs": 1500, "value": 3 },
            { "atMs": 3000, "value": 0.1 },
        ]);
        stage.timeline(json!([
            scene_clip(
                1,
                200.0,
                2800.0,
                json!({ "speed": speed, "offsetMs": 350.0 })
            ),
            scene_clip(
                1,
                3000.0,
                4000.0,
                json!({ "opacity": points(&[(0.0, 0.0), (4000.0, 1.0)]) })
            ),
        ]));
        stage
    };
    let mut played = build();
    played.send(play(None));
    let mut jumped = build();
    let mut split = build();
    for at in [900.0, 3100.0, 5210.0] {
        split.send(
            json!({ "type": "splitClips", "timeline": 1, "clips": [1, 2, 3, 4], "atMs": at }),
        );
    }
    let clips = &split.show.project().timelines[0].clips;
    assert_eq!(clips.len(), 5);
    let mut looks = std::collections::BTreeSet::new();
    for step in 1..270u32 {
        let at = f64::from(step) * 25.0;
        played.wait(25);
        jumped.send(seek(at));
        split.send(seek(at));
        let look: [u8; 16] = played.dmx();
        assert_eq!(look, jumped.dmx(), "jumped to {at}");
        assert_eq!(look, split.dmx(), "split clips at {at}");
        looks.insert(look);
    }
    assert!(looks.len() > 200, "the test show should move");
}

#[test]
fn curves_and_step_timing_belong_to_one_clip() {
    let mut stage = Stage::dimmers(1);
    stage.scene(
        json!({}),
        &[
            (1.0, ms(0), json!({ "unit": "user" })),
            (0.4, ms(0), ms(100)),
        ],
    );
    let timing = json!([{ "step": 1, "wait": beats(1.0) }]);
    stage.timeline(json!([
        scene_clip(
            1,
            0.0,
            1000.0,
            json!({ "opacity": points(&[(0.0, 0.0), (1000.0, 1.0)]) })
        ),
        scene_clip(1, 1000.0, 1000.0, json!({ "timing": timing })),
    ]));
    stage.send(play(None));
    stage.wait(500);
    assert_eq!(
        stage.level(),
        128,
        "a step that waits for the user stays on"
    );
    stage.wait(600);
    assert_eq!(stage.level(), 255);
    stage.wait(425);
    assert_eq!(stage.level(), 102, "this clip moves on after one beat");
    // The scene itself is unchanged.
    stage.send(json!({ "type": "stopTimeline" }));
    stage.send(json!({ "type": "go", "scene": 1 }));
    stage.wait(2000);
    assert_eq!(stage.level(), 255);
}

#[test]
fn effects_follow_the_speed_curve_without_jumping() {
    let mut stage = Stage::dimmers(1);
    stage.effect(json!({
        "fixtures": [1], "groups": [],
        "kind": {
            "type": "curve", "duration": ms(1000), "loop": true,
            "curves": [{ "attribute": "dimmer", "points": [{ "x": 0, "y": 0 }, { "x": 1, "y": 1 }] }],
        },
    }));
    stage.send(json!({ "type": "createScene", "name": "Ramp" }));
    stage.send(json!({ "type": "clearProgrammer" }));
    let timing = json!({ "fade": ms(0), "wait": ms(1000) });
    stage.send(json!({ "type": "setStepTiming", "scene": 1, "step": 1, "timing": timing }));
    let speed = json!([
        { "atMs": 0, "value": 1, "line": { "type": "hold" } },
        { "atMs": 500, "value": 0, "line": { "type": "hold" } },
        { "atMs": 1000, "value": 2 },
    ]);
    stage.timeline(json!([scene_clip(
        1,
        0.0,
        2000.0,
        json!({ "speed": speed })
    )]));
    let mut at = |position| {
        stage.send(seek(position));
        stage.level()
    };
    assert_eq!(at(250.0), 64);
    assert_eq!((at(500.0), at(900.0), at(1000.0)), (128, 128, 128));
    assert_eq!(at(1125.0), 191);
}

#[test]
fn whatever_is_changed_by_hand_wins_over_the_timeline() {
    let mut stage = two_scenes();
    stage.scene(json!({}), &[(0.6, ms(0), ms(1000))]);
    stage.timeline(json!([scene_clip(2, 0.0, 60_000.0, json!({}))]));
    stage.send(json!({ "type": "go", "scene": 1 }));
    stage.wait(1000);
    stage.send(play(None));
    stage.wait(1000);
    assert_eq!(stage.level(), 255, "above the scene that was already on");
    stage.send(json!({ "type": "go", "scene": 3, "onTop": true }));
    stage.wait(100);
    assert_eq!(stage.level(), 153, "a scene started by hand goes on top");
    stage.set(1, json!({ "dimmer": 0.1 }));
    assert_eq!(stage.level(), 26, "the programmer is above both");
    stage.send(json!({ "type": "clearProgrammer" }));
    stage.send(json!({ "type": "stop", "scene": 3 }));
    stage.wait(25);
    assert_eq!(stage.level(), 255, "the timeline takes over again");
    assert!(stage.position().unwrap() > 1000.0);

    stage.settings(json!({ "fadeOut": ms(1000) }));
    stage.send(json!({ "type": "stopTimeline" }));
    stage.wait(500);
    assert_eq!(stage.level(), 153, "halfway from the timeline to scene 1");
    assert!(stage.frame().timelines[0].fading_out);
    stage.wait(500);
    assert_eq!((stage.level(), stage.position()), (51, None));
}

#[test]
fn lanes_stack_from_the_bottom_and_can_be_muted() {
    let mut stage = two_scenes();
    stage.timeline(json!([
        scene_clip(1, 0.0, 5000.0, json!({})),
        scene_clip(2, 0.0, 5000.0, json!({ "lane": 2 })),
    ]));
    stage.send(seek(1000.0));
    assert_eq!(stage.level(), 51);
    let lane = |id, muted| json!({ "type": "saveLane", "timeline": 1, "lane": { "id": id, "name": "", "muted": muted } });
    stage.send(lane(1, true));
    assert_eq!(stage.level(), 255);
    stage.send(lane(1, false));
    stage.send(json!({ "type": "moveLane", "timeline": 1, "lane": 1, "to": 1 }));
    assert_eq!(stage.level(), 255);
    stage.send(json!({ "type": "deleteLane", "timeline": 1, "lane": 2 }));
    assert_eq!(stage.level(), 51);
    let new = json!({ "type": "saveLane", "timeline": 1, "lane": { "name": "Top" }, "to": 0 });
    stage.send(new);
    let lanes = &stage.show.project().timelines[0].lanes;
    assert_eq!(lanes.iter().map(|l| l.id).collect::<Vec<_>>(), [2, 1]);
}

#[test]
fn playback_pauses_loops_and_ends() {
    let mut stage = two_scenes();
    stage.timeline(json!([scene_clip(1, 0.0, 1000.0, json!({}))]));
    stage.send(play(Some(400.0)));
    stage.wait(100);
    stage.send(json!({ "type": "pauseTimeline" }));
    stage.wait(5000);
    assert_eq!((stage.position(), stage.level()), (Some(500.0), 51));
    assert!(stage.frame().timelines[0].paused);
    stage.send(play(None));
    stage.settings(json!({ "loop": true }));
    stage.wait(3700);
    assert_eq!(stage.position(), Some(200.0));
    stage.settings(json!({ "loop": false }));
    stage.wait(800);
    assert_eq!(stage.position(), None);

    // Undoing the timeline away stops it.
    stage.send(play(None));
    for _ in 0..4 {
        stage.send(json!({ "type": "undo" }));
    }
    assert!(stage.show.project().timelines.is_empty());
    assert_eq!(stage.position(), None);
    assert!(stage.try_send(play(None)).is_err());
}

#[test]
fn deleting_things_cleans_up_the_timeline() {
    let mut stage = two_scenes();
    let media = json!({ "id": "ab".repeat(32), "name": "Song.mp3", "size": 5 });
    stage.timeline(json!([
        scene_clip(1, 0.0, 100.0, json!({})),
        scene_clip(
            2,
            0.0,
            100.0,
            json!({ "timing": [{ "step": 1, "fade": ms(5) }] })
        ),
    ]));
    let song = json!({
        "lane": 2, "startMs": 0, "lengthMs": 100, "content": { "type": "audio", "media": media["id"] },
    });
    let mut save = json!({ "type": "saveClips", "timeline": 1, "clips": [song] });
    assert!(stage.try_send(save.clone()).is_err(), "unknown sound");
    save["media"] = json!([media]);
    stage.send(save);
    assert_eq!(stage.show.project().media.len(), 1);

    let copy = json!({ "type": "duplicateTimeline", "timeline": 1, "name": "Copy" });
    stage.send(copy);
    stage.send(json!({ "type": "deleteScene", "scene": 1 }));
    stage.send(json!({ "type": "deleteStep", "scene": 2, "step": 1 }));
    let json = serde_json::to_string(stage.show.project()).unwrap();
    let project: Project = serde_json::from_str(&json).unwrap();
    assert_eq!(project, *stage.show.project());
    project.validate().unwrap();
    for timeline in &project.timelines {
        assert_eq!(timeline.clips.len(), 2);
    }
    assert!(!json.contains(r#""step":1"#));

    stage.send(json!({ "type": "deleteClips", "timeline": 1, "clips": [3] }));
    assert_eq!(
        stage.show.project().media.len(),
        1,
        "the copy still uses it"
    );
    stage.send(json!({ "type": "deleteTimeline", "timeline": 2 }));
    assert!(stage.show.project().media.is_empty());
    stage.send(json!({ "type": "undo" }));
    assert_eq!(stage.show.project().media.len(), 1);
}

#[test]
fn clips_that_do_not_fit_are_refused() {
    let mut stage = two_scenes();
    stage.timeline(json!([scene_clip(1, 0.0, 100.0, json!({}))]));
    for (what, clip) in [
        ("missing scene", scene_clip(9, 0.0, 100.0, json!({}))),
        (
            "missing lane",
            scene_clip(1, 0.0, 100.0, json!({ "lane": 9 })),
        ),
        (
            "missing clip",
            scene_clip(1, 0.0, 100.0, json!({ "id": 9 })),
        ),
        ("early start", scene_clip(1, -1.0, 100.0, json!({}))),
        ("no length", scene_clip(1, 0.0, 0.0, json!({}))),
    ] {
        let save = json!({ "type": "saveClips", "timeline": 1, "clips": [clip] });
        assert!(stage.try_send(save).is_err(), "{what}");
    }
    assert_eq!(stage.show.project().timelines[0].clips.len(), 1);
}

/// A sound card that starts late and runs a little slow.
#[derive(Default)]
struct SlowSound {
    start: u64,
    ready_in: u32,
    from: f64,
    frames: u32,
}

impl SoundOutput for SlowSound {
    fn follow(&mut self, playing: Option<Playing>) -> Heard {
        let Some(playing) = playing else {
            return Heard::Nothing;
        };
        if playing.start != self.start {
            self.start = playing.start;
            self.ready_in = 10;
            self.from = playing.position_ms;
            self.frames = 0;
        }
        if self.ready_in > 0 {
            self.ready_in -= 1;
            return Heard::Soon;
        }
        self.frames += 1;
        Heard::At(self.from + f64::from(self.frames) * 24.9)
    }
}

#[test]
fn lights_wait_for_the_sound_and_stay_with_it() {
    let mut stage = two_scenes();
    stage.timeline(json!([scene_clip(1, 0.0, 600_000.0, json!({}))]));
    let mut sound = SlowSound::default();
    let mut run = |stage: &mut Stage, frames: u32| {
        let mut positions = Vec::new();
        for _ in 0..frames {
            stage.wait(25);
            stage.show.follow_sound(&mut sound);
            positions.push(stage.position().unwrap());
        }
        (sound.from + f64::from(sound.frames) * 24.9, positions)
    };
    stage.send(play(Some(5000.0)));
    // The engine asks for sound right after the command, before the next frame.
    let (_, positions) = run(&mut stage, 1);
    assert!(positions[0] < 5030.0);
    let (_, positions) = run(&mut stage, 8);
    assert_eq!(positions[0], positions[7], "waiting for the sound");
    let (heard, positions) = run(&mut stage, 20_000);
    let last = *positions.last().unwrap();
    assert!((heard - last).abs() < 2.0, "{heard} {last}");
    let steps = positions[2..].windows(2).map(|pair| pair[1] - pair[0]);
    assert!(steps.clone().all(|step| (20.0..30.0).contains(&step)));

    stage.send(seek(100_000.0));
    run(&mut stage, 5);
    let (heard, positions) = run(&mut stage, 100);
    assert!((heard - positions[99]).abs() < 2.0);
}

/// A sound player that got stuck.
struct Stuck;

impl SoundOutput for Stuck {
    fn follow(&mut self, _: Option<Playing>) -> Heard {
        Heard::Soon
    }
}

#[test]
fn lights_go_on_without_sound_that_never_starts() {
    let mut stage = two_scenes();
    stage.timeline(json!([scene_clip(1, 0.0, 600_000.0, json!({}))]));
    stage.send(play(None));
    for _ in 0..200 {
        stage.wait(25);
        stage.show.follow_sound(&mut Stuck);
    }
    assert!((3000.0..4000.0).contains(&stage.position().unwrap()));
}
