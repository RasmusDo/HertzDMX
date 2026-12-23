use crate::server::TOOLS;
use crate::{Agents, Host, Settings};
use hertz_engine::{Command, Engine, Place};
use hertz_fixtures::{builtin, Library, Summary};
use hertz_model::{Attribute, FixtureProfile, LaserLimits, Project};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Fake {
    backups: Mutex<Vec<Project>>,
    log: Mutex<Vec<String>>,
}

impl Host for Fake {
    fn search(&self, query: &str, limit: usize) -> Vec<Summary> {
        Library::open("nowhere").search(query, limit)
    }
    fn profile(&self, id: &str) -> Result<FixtureProfile, String> {
        let library = Library::open("nowhere");
        library.get(id).map_err(|e| e.to_string())
    }
    fn project_name(&self) -> String {
        "Club".into()
    }
    fn back_up(&self, project: &Project) {
        self.backups.lock().unwrap().push(project.clone());
    }
    fn edited(&self, agent: Option<&str>, what: &str) {
        let agent = agent.unwrap_or("?");
        self.log.lock().unwrap().push(format!("{agent}: {what}"));
    }
}

struct Test {
    engine: Engine,
    host: Arc<Fake>,
    agents: Agents,
}

impl Test {
    /// Four color lights and two moving heads.
    fn new() -> Self {
        let engine = Engine::start(|_| {});
        let host = Arc::new(Fake::default());
        let agents = Agents::new(engine.clone(), host.clone());
        let settings = Settings {
            on: true,
            port: 0,
            ..Settings::new().unwrap()
        };
        agents.set(settings).unwrap();
        let test = Self {
            engine,
            host,
            agents,
        };
        test.patch(
            |p| p.modes[0].has(Attribute::Red) && !p.modes[0].has(Attribute::Pan),
            4,
        );
        test.patch(
            |p| p.modes[0].has(Attribute::Red) && p.modes[0].has(Attribute::Pan),
            2,
        );
        test
    }

    fn patch(&self, wanted: impl Fn(&FixtureProfile) -> bool, count: u16) {
        let mut profiles = builtin().into_iter();
        let profile = profiles.find(|p| wanted(p)).expect("such a light");
        self.patch_profile(profile, count);
    }

    fn patch_profile(&self, profile: FixtureProfile, count: u16) {
        let place = Place {
            universe: 1,
            address: None,
            gap: 0,
            overflow: false,
        };
        self.engine
            .apply(Command::Patch {
                profile: Box::new(profile),
                mode: 0,
                name: "Light".into(),
                count,
                place,
            })
            .unwrap();
    }

    fn call(&self, tool: &str, args: Value) -> Result<Value, String> {
        self.agents.call(tool, args, Some("Test".into()))
    }

    fn ok(&self, tool: &str, args: Value) -> Value {
        self.call(tool, args.clone())
            .unwrap_or_else(|e| panic!("{tool} {args}: {e}"))
    }

    fn refused(&self, tool: &str, args: Value) -> String {
        let before = self.project();
        let error = self.call(tool, args.clone()).expect_err(&args.to_string());
        assert_eq!(self.project(), before);
        error
    }

    fn project(&self) -> Project {
        self.engine.project().unwrap()
    }

    fn dimmer_scene(&self, effect_ms: f32) -> Value {
        json!({ "items": [{ "name": "Pulse", "steps": [{ "effects": [pulse(effect_ms)] }] }] })
    }
}

fn pulse(ms: f32) -> Value {
    json!({ "fixtures": [1], "kind": { "type": "curve", "loop": true, "duration": { "unit": "ms", "value": ms },
        "curves": [{ "attribute": "dimmer", "points": [{ "x": 0, "y": 1 }, { "x": 1, "y": 0 }] }] } })
}

#[test]
fn every_tool_does_something_and_the_guide_is_right() {
    let test = Test::new();
    let guide = test.ok("read_guide", json!({}));
    let mut effects = Vec::new();
    let mut saved = 0;
    for example in guide.as_str().unwrap().split("```json").skip(1) {
        let example: Value = serde_json::from_str(example.split("```").next().unwrap()).unwrap();
        let Some(first) = example["items"].get(0) else {
            effects.push(example);
            continue;
        };
        let tool = [
            ("steps", "save_scenes"),
            ("colour", "save_presets"),
            ("items", "save_touch_pages"),
            ("lanes", "save_timelines"),
        ];
        let tool = tool.iter().find(|(key, _)| first.get(key).is_some());
        test.ok(tool.unwrap().1, example);
        saved += 1;
    }
    assert_eq!((effects.len(), saved), (5, 4));
    test.ok(
        "save_scenes",
        json!({ "items": [{ "name": "Effects", "steps": [{ "effects": effects }] }] }),
    );

    for tool in TOOLS.iter() {
        let error = test.call(&tool.name, json!({ "nonsense": 1 })).err();
        assert!(
            !error.is_some_and(|e| e.contains("no tool")),
            "{}",
            tool.name
        );
    }
}

#[test]
fn agents_find_the_white_bar_of_a_strobe() {
    let test = Test::new();
    test.patch(|p| p.id == "varytec/colors-nervestrobe-hp", 1);
    let show = test.ok("get_show", json!({}));
    let types = show["fixtureTypes"].as_array().unwrap();
    let mode = &types
        .iter()
        .find(|t| t["profile"] == "varytec/colors-nervestrobe-hp");
    let mode = &mode.unwrap()["modes"][0];
    let zones = mode["zones"].as_u64().unwrap() as usize;
    assert_eq!(mode["zonePlaces"].as_array().unwrap().len(), zones);
    let white = mode["whiteZones"].as_array().unwrap();
    assert_eq!(white.len(), 1, "{mode}");

    // The bar flashes in the last beats, apart from the segments.
    let bar = 7 + 65536 * white[0].as_u64().unwrap();
    let effect = |during: Value| {
        json!({
            "fixtures": [bar], "zones": true, "during": during,
            "kind": { "type": "curve", "loop": true, "duration": { "unit": "beats", "value": 1.0 },
                "curves": [{ "attribute": "dimmer", "points": [{ "x": 0, "y": 1 }, { "x": 1, "y": 0 }] }] },
        })
    };
    let scene =
        |effect: Value| json!({ "items": [{ "name": "Bar", "steps": [{ "effects": [effect] }] }] });
    test.ok(
        "save_scenes",
        scene(effect(json!({ "start": 12, "length": 4, "every": 16 }))),
    );
    let saved = &test.project().scenes[0].steps[0].look.effects[0];
    assert_eq!(saved.during.unwrap().from, 1.0);
    // Outside the loop, and longer than the loop.
    for wrong in [
        json!({ "start": 14, "length": 4, "every": 16 }),
        json!({ "start": 0, "length": 0, "every": 16 }),
    ] {
        let error = test.call("save_scenes", scene(effect(wrong))).unwrap_err();
        assert!(error.contains("during"), "{error}");
    }
}

#[test]
fn blocks_in_a_row_do_not_count_as_one_flash() {
    let test = Test::new();
    let hits = |start: f32, every: f32| {
        json!({
            "fixtures": [1], "during": { "start": start, "length": 8, "every": every },
            "kind": { "type": "curve", "loop": true, "duration": { "unit": "beats", "value": 1.0 },
                "curves": [{ "attribute": "dimmer", "points": [{ "x": 0, "y": 1 }, { "x": 1, "y": 0 }] }] },
        })
    };
    let scene = |effects: Value| json!({ "items": [{ "name": "Hits", "steps": [{ "effects": effects }] }] });
    // Each one flashes three times a second at the fastest tempo.
    let row = json!([
        hits(0.0, 32.0),
        hits(8.0, 32.0),
        hits(16.0, 32.0),
        hits(24.0, 32.0)
    ]);
    test.ok("save_scenes", scene(row));
    let stacked = json!([
        hits(0.0, 32.0),
        hits(4.0, 32.0),
        hits(2.0, 32.0),
        hits(6.0, 32.0)
    ]);
    assert!(test.call("save_scenes", scene(stacked)).is_err());
}

#[test]
fn an_edit_is_one_undo_step_with_a_backup_from_before() {
    let test = Test::new();
    let before = test.project();
    let saved = test.ok(
        "save_groups",
        json!({ "items": [{ "name": "Left", "fixtures": [1, 2] }, { "name": "Right", "fixtures": [3, 4] }] }),
    );
    assert_eq!(
        saved,
        json!({ "saved": [{ "id": 1, "name": "Left" }, { "id": 2, "name": "Right" }] })
    );
    assert_eq!(
        *test.host.backups.lock().unwrap(),
        std::slice::from_ref(&before)
    );
    assert_eq!(*test.host.log.lock().unwrap(), ["Test: Saved 2 groups"]);
    test.engine.apply(Command::Undo).unwrap();
    assert_eq!(test.project(), before);

    // One bad item stops all of them.
    let error = test.refused(
        "save_groups",
        json!({ "items": [{ "name": "Good", "fixtures": [1] }, { "name": "Bad", "fixtures": [99] }] }),
    );
    assert_eq!(error, "Item 2: There is no light 99 in the show.");
}

#[test]
fn a_scene_comes_back_as_it_can_be_sent() {
    let test = Test::new();
    test.ok(
        "save_scenes",
        json!({ "items": [{ "name": "Red", "folder": "Mine", "steps": [
            { "set": [{ "fixtures": [1, 2, 5], "colour": [1, 0, 0], "values": { "dimmer": 0.5 } }] },
            { "wait": { "unit": "user" }, "effects": [pulse(1000.0)] },
        ] }] }),
    );
    let scene = test.ok("get_items", json!({ "kind": "scene", "ids": [1] }));
    let before = test.project();
    assert_eq!(
        before.scenes[0].steps[0].look.values[&1][&Attribute::Red],
        1.0
    );
    let same = test.ok("save_scenes", json!({ "items": scene }));
    assert_eq!(same["changed"], false, "{scene}");

    // What is left out stays.
    test.ok(
        "save_scenes",
        json!({ "items": [{ "id": 1, "name": "Blood" }] }),
    );
    let after = test.project();
    assert_eq!(after.scenes[0].settings.name, "Blood");
    assert_eq!(after.scenes[0].settings.folder, "Mine");
    assert_eq!(after.scenes[0].steps, before.scenes[0].steps);
}

#[test]
fn wrong_names_and_numbers_are_explained() {
    let test = Test::new();
    let look = |step: Value| json!({ "items": [{ "name": "New", "steps": [step] }] });
    let mut effect = pulse(1000.0);
    effect["speed"] = json!(2);
    for (step, words) in [
        (
            json!({ "set": [{ "fixtures": [1], "color": [1, 0, 0] }] }),
            "unknown field `color`",
        ),
        (
            json!({ "set": [{ "fixtures": [1], "values": { "dimmer": 255 } }] }),
            "255 is 1.0",
        ),
        (
            json!({ "set": [{ "fixtures": [1], "values": { "pan": 0.5 } }] }),
            "None of these lights has \"pan\"",
        ),
        (
            json!({ "set": [{ "values": { "dimmer": 1 } }] }),
            "needs fixtures or groups",
        ),
        (json!({ "effects": [effect] }), "unknown field `speed`"),
        (
            json!({ "presets": [{ "preset": 4, "fixtures": [1] }] }),
            "no preset 4",
        ),
        (json!({}), "A step needs"),
    ] {
        let error = test.refused("save_scenes", look(step));
        assert!(error.contains(words), "{error}");
    }
    let page = json!({ "items": [{ "name": "Page", "items": [
        { "x": 15, "y": 0, "width": 2, "height": 1, "content": { "type": "stage" } },
    ] }] });
    assert!(test
        .refused("save_touch_pages", page)
        .contains("does not fit"));
}

#[test]
fn nothing_flashes_faster_than_the_user_allows() {
    let test = Test::new();
    test.ok("save_scenes", test.dimmer_scene(250.0));
    assert!(test
        .refused("save_scenes", test.dimmer_scene(200.0))
        .contains("5.0 times"));

    let step = |step: Value| json!({ "items": [{ "name": "New", "steps": [step] }] });
    let on = json!([{ "fixtures": [1], "values": { "dimmer": 1 } }]);
    let off = json!([{ "fixtures": [1], "values": { "dimmer": 0 } }]);
    let quick = json!({ "unit": "ms", "value": 50 });
    let steps = json!({ "items": [{ "name": "New", "steps": [
        { "set": on, "fade": quick, "wait": quick }, { "set": off, "fade": quick, "wait": quick },
    ] }] });
    assert!(test.refused("save_scenes", steps).contains("steps"));
    // Both are slow enough, but not together.
    let both = step(json!({ "effects": [pulse(300.0), pulse(310.0)] }));
    assert!(test.refused("save_scenes", both).contains("together"));
    // Beats count at a fast tempo.
    let mut beats = pulse(0.0);
    beats["kind"]["duration"] = json!({ "unit": "beats", "value": 0.5 });
    test.refused("save_scenes", step(json!({ "effects": [beats] })));
    let colours = json!({ "fixtures": [1], "kind": { "type": "colour", "colours": [[1, 1, 1], [0, 0, 0]],
        "delay": { "unit": "ms", "value": 60 }, "fade": { "unit": "ms", "value": 0 } } });
    test.refused("save_scenes", step(json!({ "effects": [colours] })));
    let look = json!({ "items": [{ "name": "New", "look": { "effects": [pulse(100.0)] } }] });
    test.refused("save_presets", look);
    let clips = json!({ "items": [{ "name": "New", "lanes": [{ "name": "Lights", "clips": [
        { "scene": 1, "start": quick, "length": quick },
    ] }] }] });
    test.refused("save_timelines", clips);

    // What the user made faster stays when an agent changes something else.
    let mut faster = test.agents.settings.lock().unwrap().clone().unwrap();
    faster.strobe_limit = 12.0;
    test.agents.set(faster.clone()).unwrap();
    test.ok("save_scenes", test.dimmer_scene(100.0));
    faster.strobe_limit = 4.0;
    test.agents.set(faster).unwrap();
    let mut scene = test.ok("get_items", json!({ "kind": "scene", "ids": [2] }));
    scene[0]["name"] = "Mine".into();
    test.ok("save_scenes", json!({ "items": scene }));
}

#[test]
fn a_laser_stays_as_the_user_left_it() {
    let test = Test::new();
    let mut laser = builtin().remove(0);
    (laser.id, laser.categories) = ("laser".into(), vec!["Laser".into()]);
    test.patch_profile(laser, 1);
    let limits = LaserLimits {
        size: 0.1,
        ..LaserLimits::default()
    };
    test.engine
        .apply(Command::SetLimits {
            fixtures: vec![7],
            limits: Some(limits),
        })
        .unwrap();
    test.engine.apply(Command::SetLasers { on: true }).unwrap();
    let address = test.project().fixtures[6].address;
    for (tool, args) in [
        ("delete_items", json!({ "kind": "fixture", "ids": [7] })),
        (
            "edit_fixtures",
            json!({ "items": [{ "id": 7, "address": 400 }] }),
        ),
        // Another light on its channels would get around the limits.
        (
            "edit_fixtures",
            json!({ "items": [{ "id": 1, "address": address }] }),
        ),
        (
            "add_fixtures",
            json!({ "items": [{ "profile": builtin()[0].id, "mode": 0, "address": address }] }),
        ),
    ] {
        test.refused(tool, args);
    }
    test.ok(
        "edit_fixtures",
        json!({ "items": [{ "id": 7, "name": "Green", "x": 3 }] }),
    );
    let laser = test.project().fixtures[6].clone();
    assert_eq!((laser.name.as_str(), laser.limits), ("Green", Some(limits)));
    assert!(test.engine.snapshot().unwrap().lasers);
    assert!(!TOOLS.iter().any(|tool| tool.name.contains("laser")));
}

#[test]
fn makes_a_show_from_nothing() {
    let test = Test::new();
    test.ok(
        "delete_items",
        json!({ "kind": "fixture", "ids": [1, 2, 3, 4, 5, 6] }),
    );
    let found = test.ok("search_fixtures", json!({ "query": "generic rgb" }));
    let light = &found[0];
    let mode = &light["modes"][0]["name"];
    let added = test.ok("add_fixtures", json!({ "items": [{ "profile": light["profile"], "mode": mode, "name": "Par", "count": 3, "folder": "Front",
        "positions": [[0, 0], [2, 0], [4, 0]] }] }));
    let ids: Vec<_> = added["added"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].clone())
        .collect();
    let made = test.ok("make_looks", json!({ "energies": ["calm", "peak"], "schemes": ["Ocean", { "name": "Mine", "colours": [[1, 0, 0], [1, 1, 0]] }] }));
    let scene = made["scenes"][0]["id"].clone();
    let show = test.ok("get_show", json!({}));
    assert_eq!(show["project"], "Club");
    assert_eq!(show["fixtures"][1]["x"], 2.0);
    let preview = test.ok("preview_scene", json!({ "scene": scene }));
    assert!(preview["colours"]
        .as_object()
        .unwrap()
        .keys()
        .any(|id| ids.contains(&id.parse::<u32>().unwrap().into())));
    let single = test.ok(
        "make_looks",
        json!({ "functions": ["dimmer"], "speed": 2, "trail": 0, "schemes": ["Ocean"] }),
    );
    let names = single["scenes"].as_array().unwrap().iter();
    assert!(names.clone().any(|scene| scene["name"] == "Pulse"));
    // Everything that Autoscript makes can be read and sent back.
    let all = test.ok("get_items", json!({ "kind": "scene" }));
    assert_eq!(
        test.ok("save_scenes", json!({ "items": all }))["changed"],
        false
    );
}

#[test]
fn a_timeline_replaces_only_its_scenes() {
    let test = Test::new();
    test.ok("save_scenes", test.dimmer_scene(1000.0));
    let clip = |start: f32| json!({ "scene": 1, "start": { "unit": "beats", "value": start }, "length": { "unit": "beats", "value": 4 } });
    let timeline = |clips: Value| {
        json!({ "items": [{ "name": "Song", "bpm": 120, "firstBeatMs": 100, "lanes": [
        { "name": "Lights", "clips": clips }, { "name": "More", "clips": [clip(8.0)] },
    ] }] })
    };
    let saved = test.ok("save_timelines", timeline(json!([clip(0.0), clip(4.0)])));
    assert_eq!(saved["saved"][0]["id"], 1);
    let mut again = timeline(json!([clip(16.0)]));
    again["items"][0]["id"] = 1.into();
    test.ok("save_timelines", again);
    let project = test.project();
    let timeline = project.timeline(1).unwrap();
    let mut starts: Vec<_> = timeline.clips.iter().map(|c| c.start_ms).collect();
    starts.sort_by(f64::total_cmp);
    assert_eq!(starts, [4100.0, 8100.0]);
    assert_eq!(timeline.lanes.len(), 3);
}

#[test]
fn a_change_by_the_user_at_the_same_moment_is_not_lost() {
    let test = Test::new();
    let old = test.project();
    test.ok(
        "save_groups",
        json!({ "items": [{ "name": "First", "fixtures": [1] }] }),
    );
    assert_eq!(
        test.engine.edit(
            old,
            vec![Command::Unpatch {
                fixtures: [1].into()
            }]
        ),
        Ok(false)
    );
    assert_eq!(test.project().fixtures.len(), 6);
}

#[test]
fn the_bridge_finds_hertz_again_and_says_when_it_is_closed() {
    let test = Test::new();
    let mut settings = Settings {
        on: true,
        port: 0,
        ..Settings::new().unwrap()
    };
    settings.port = test.agents.set(settings.clone()).unwrap().unwrap();
    let path = std::env::temp_dir().join(format!("hertz-agent-{}.json", settings.key));
    let save = |settings: &Settings| {
        std::fs::write(&path, serde_json::to_vec(settings).unwrap()).unwrap();
    };
    let call = |tool: &str| {
        let remote = crate::Remote {
            tool: tool.into(),
            args: json!({}),
            agent: Some("Test".into()),
        };
        crate::bridge::pass_on(&path, &remote)
    };
    let closed = |answer: Result<Value, String>| answer.unwrap_err().contains("Hertz is not open");

    assert!(closed(call("get_show")));
    save(&settings);
    assert_eq!(call("get_show").unwrap()["project"], "Club");
    // What a tool itself refuses comes through as it is.
    assert!(!closed(call("get_items")));

    settings.on = false;
    test.agents.set(settings.clone()).unwrap();
    assert!(closed(call("get_show")));
    save(&settings);
    assert!(closed(call("get_show")));
    std::fs::remove_file(&path).unwrap();
}
