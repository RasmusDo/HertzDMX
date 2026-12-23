//! Makes looks for whole shows and plays them on the real engine.

use hertz_autoscript::{
    preview, schemes, script, Choices, Energy, Function, Parts, Preview, Reason, Script,
};
use hertz_engine::{Command, Place, Show};
use hertz_model::{
    zone_id, Attribute, EffectKind, FixtureId, FixtureProfile, LaserLimits, PresetKind, Project,
    SceneId, SizeDirection, Values,
};
use serde_json::json;
use std::collections::BTreeSet;
use std::time::Duration;

const HEAD: &str = "generic/moving-head-rgbw";
const PAR: &str = "generic/dimmer-rgbw-strobe";
const WHITE: &str = "generic/dimmer";

fn builtin(id: &str) -> FixtureProfile {
    let mut library = hertz_fixtures::builtin().into_iter();
    library.find(|p| p.id == id).unwrap()
}

/// Lights at these places on the stage, numbered from 1.
fn show(lights: &[(FixtureProfile, f32, f32)]) -> Show {
    let mut show = Show::default();
    for (profile, ..) in lights {
        show.apply(Command::Patch {
            profile: Box::new(profile.clone()),
            mode: 0,
            name: String::new(),
            count: 1,
            place: Place {
                universe: 1,
                address: None,
                gap: 0,
                overflow: true,
            },
        })
        .unwrap();
    }
    let places = lights.iter().enumerate();
    let positions = places
        .map(|(i, (_, x, y))| (i as FixtureId + 1, *x, *y))
        .collect();
    show.apply(Command::PlaceFixtures { positions }).unwrap();
    show
}

/// Moving heads 1 to 4 at the back and pars 5 to 9 at the front, patched from right to left.
fn club() -> Show {
    let heads = (0..4).map(|i| (builtin(HEAD), 7.0 - i as f32 * 2.0, 0.0));
    let pars = (0..5).map(|i| (builtin(PAR), 8.0 - i as f32 * 2.0, 3.0));
    show(&heads.chain(pars).collect::<Vec<_>>())
}

fn choices(names: &[&str]) -> Choices {
    let wanted = |name: &String| names.contains(&name.as_str());
    Choices {
        seed: 1,
        fixtures: BTreeSet::new(),
        schemes: schemes().into_iter().filter(|s| wanted(&s.name)).collect(),
        energies: [
            Energy::Calm,
            Energy::Groove,
            Energy::Build,
            Energy::Drop,
            Energy::Peak,
            Energy::Strobe,
        ]
        .into(),
        loops: true,
        lasers: false,
        strobe_limit: 4.0,
        trail: 0.5,
        one_set: false,
        parts: None,
    }
}

fn add(show: &mut Show, choices: &Choices) -> Script {
    let made = script(show.project(), choices).unwrap();
    let looks = made.looks.clone();
    show.apply(Command::AddLooks { looks, lane: None }).unwrap();
    made
}

fn scene(script: &Script, name: &str) -> SceneId {
    let found = script.made.iter().find(|m| m.name == name);
    found
        .unwrap_or_else(|| panic!("no {name} in {:?}", script.made))
        .scene
}

fn play(project: &Project, script: &Script, name: &str) -> Preview {
    let on_top = script
        .made
        .iter()
        .any(|m| m.name == name && m.energy.is_none());
    let looks = script.looks.clone();
    preview(project.clone(), looks, scene(script, name), on_top, 120.0).unwrap()
}

/// How bright and where a light is in every frame.
fn track(preview: &Preview, light: FixtureId) -> Vec<(u8, u8, u8)> {
    let at = preview.fixtures.iter().position(|id| *id == light).unwrap() * 6;
    let frames = preview.frames.iter();
    frames
        .map(|f| (f[at].max(f[at + 1]).max(f[at + 2]), f[at + 3], f[at + 4]))
        .collect()
}

#[test]
fn everything_is_added_and_removed_in_one_step() {
    let mut show = club();
    let before = show.project().clone();
    let made = add(&mut show, &choices(&["Ocean", "Neon"]));
    let project = show.project();
    assert_eq!(project.scenes.len(), made.made.len());
    assert_eq!(project.palettes.len(), 2);
    // Ocean has every recipe, and so does Neon.
    assert_eq!(made.made.iter().filter(|m| m.folder == "Ocean").count(), 22);
    assert_eq!(made.made.iter().filter(|m| m.folder == "Neon").count(), 22);
    assert_eq!(made.made.iter().filter(|m| m.folder == "Loops").count(), 10);
    show.apply(Command::Undo).unwrap();
    assert_eq!(*show.project(), before);
}

#[test]
fn groups_follow_the_stage() {
    let made = script(club().project(), &choices(&["Ocean"])).unwrap();
    let groups = made.looks.groups.iter();
    let groups: Vec<_> = groups.map(|g| (&g.name[..], &g.fixtures[..])).collect();
    // The rows are the same lights as the moving heads and the color lights, so they are not repeated.
    let expected: [(&str, &[FixtureId]); 7] = [
        ("All lights", &[9, 4, 8, 3, 7, 2, 6, 1, 5]),
        ("Moving heads", &[4, 3, 2, 1]),
        ("Color lights", &[9, 8, 7, 6, 5]),
        ("Left side", &[9, 4, 8, 3]),
        ("Right side", &[2, 6, 1, 5]),
        ("Every other 1", &[4, 2, 9, 7, 5]),
        ("Every other 2", &[3, 1, 8, 6]),
    ];
    assert_eq!(groups, expected);
}

#[test]
fn the_seed_decides_and_nothing_else_does() {
    let show = club();
    let make = |choices: &Choices| script(show.project(), choices).unwrap();
    let first = choices(&["Ocean", "Neon"]);
    assert_eq!(make(&first), make(&first));
    let second = Choices {
        seed: 2,
        ..first.clone()
    };
    assert_ne!(make(&first), make(&second));

    // Taking one scheme away leaves the looks of the other one as they were.
    let looks = |script: &Script| {
        let scenes = script.looks.scenes.iter();
        let neon = scenes.filter(|s| s.settings.folder == "Neon");
        let effects = neon.map(|s| s.steps[0].look.effects.clone());
        effects.collect::<Vec<_>>()
    };
    assert_eq!(looks(&make(&first)), looks(&make(&choices(&["Neon"]))));
}

#[test]
fn a_second_run_keeps_what_the_user_changed() {
    let mut show = club();
    add(&mut show, &choices(&["Ocean"]));
    let mut forward = show
        .project()
        .presets
        .iter()
        .find(|p| p.name == "Forward")
        .map(|p| hertz_model::Preset::clone(p))
        .unwrap();
    let aim = Values::from([(Attribute::Pan, 0.4), (Attribute::Tilt, 0.9)]);
    forward.kind = PresetKind::Values {
        values: aim,
        own: Default::default(),
    };
    let id = forward.id;
    let preset = forward.clone();
    show.apply(Command::SavePreset {
        preset,
        gesture: None,
    })
    .unwrap();
    let before = show.project().clone();

    let made = add(&mut show, &choices(&["Ocean"]));
    let project = show.project();
    assert_eq!(project.groups, before.groups);
    assert_eq!(project.presets, before.presets);
    assert_eq!(project.palettes, before.palettes);
    assert_eq!(project.scenes[..before.scenes.len()], before.scenes);
    // Only the bank of looks is new, in a folder of its own, and it uses the changed position.
    assert!(made.made.iter().all(|m| m.folder == "Ocean 2"));
    let wave = project.scene(scene(&made, "Ocean 2 wave")).unwrap();
    assert!(wave.steps[0].look.presets.iter().any(|p| p.preset == id));
}

#[test]
fn center_out_is_the_same_on_both_sides() {
    let show = club();
    for seed in 0..8 {
        let choices = Choices {
            seed,
            ..choices(&["Ocean"])
        };
        let made = script(show.project(), &choices).unwrap();
        let both = ["Ocean center out", "Ocean outside in"];
        let name = both
            .into_iter()
            .find(|n| made.made.iter().any(|m| m.name == *n));
        let preview = play(show.project(), &made, name.unwrap());
        for (left, right) in [(9, 5), (8, 6), (4, 1), (3, 2)] {
            let light = |id| track(&preview, id).iter().map(|t| t.0).collect::<Vec<_>>();
            assert_eq!(light(left), light(right), "seed {seed}, {left} and {right}");
        }
        assert_ne!(track(&preview, 9), track(&preview, 7));
    }
}

#[test]
fn a_pair_at_the_sides_works_together_in_center_out() {
    let pars = (0..6).map(|i| (builtin(PAR), i as f32, 0.0));
    let blinders = [0.0, 5.0].map(|x| (builtin(WHITE), x, 2.0));
    let show = show(&pars.chain(blinders).collect::<Vec<_>>());
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let preview = play(show.project(), &made, "Dimmer center out");
    assert_eq!(track(&preview, 7), track(&preview, 8));
}

#[test]
fn moving_heads_mirror_each_other() {
    let show = club();
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    for name in ["Move in eights", "Move side to side"] {
        let preview = play(show.project(), &made, name);
        for (left, right) in [(4, 1), (3, 2)] {
            let pairs = track(&preview, left)
                .into_iter()
                .zip(track(&preview, right));
            for ((_, pan, tilt), (_, other_pan, other_tilt)) in pairs {
                let sum = i32::from(pan) + i32::from(other_pan);
                assert!((254..=256).contains(&sum), "{name}: {pan} and {other_pan}");
                assert!(tilt.abs_diff(other_tilt) <= 1, "{name}");
            }
        }
        let pans: BTreeSet<_> = track(&preview, 4).iter().map(|t| t.1).collect();
        assert!(pans.len() > 10, "{name} stands still");
    }
}

#[test]
fn a_wave_runs_from_left_to_right() {
    let show = club();
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let preview = play(show.project(), &made, "Dimmer wave");
    // The brightest moment lasts a few frames. 4 beats at 120 BPM and 40 frames per second are 80 frames.
    let peak = |id| {
        let round = track(&preview, id)[80..160].to_vec();
        (0..80).max_by_key(|i| round[*i].0).unwrap() as i32
    };
    let later = |a, b| (peak(b) - peak(a)).rem_euclid(80);
    for (a, b) in [(9, 8), (8, 7), (7, 6), (6, 5)] {
        assert!(later(a, b).abs_diff(16) <= 2, "{a} and {b}");
    }
    for (a, b) in [(4, 3), (3, 2), (2, 1)] {
        assert!(later(a, b).abs_diff(20) <= 2, "{a} and {b}");
    }
}

#[test]
fn lights_that_cannot_take_part_are_left_out() {
    let with = |category: &str| FixtureProfile {
        id: category.into(),
        categories: vec![category.into()],
        ..builtin(PAR)
    };
    let mut plug = builtin(WHITE);
    plug.id = "plug".into();
    plug.modes[0].channels[0].attribute = Attribute::Control;
    let show = show(&[
        (builtin(PAR), 0.0, 0.0),
        (with("Laser"), 1.0, 0.0),
        (with("Hazer"), 2.0, 0.0),
        (plug, 3.0, 0.0),
        (builtin(PAR), 4.0, 0.0),
    ]);
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let left_out: Vec<_> = made
        .left_out
        .iter()
        .map(|l| (l.fixture, l.reason))
        .collect();
    let expected = [(2, Reason::Laser), (3, Reason::Fog), (4, Reason::CannotDim)];
    assert_eq!(left_out, expected);
    for scene in &made.looks.scenes {
        for step in &scene.steps {
            let used = step.look.values.keys();
            let used = used.chain(step.look.effects.iter().flat_map(|e| &e.fixtures));
            assert!(used.into_iter().all(|id| [1, 5].contains(id)));
        }
    }
    let nothing = script(&Project::default(), &choices(&["Ocean"]));
    assert!(nothing.is_err());
}

#[test]
fn white_lights_alone_get_one_bank_without_colours() {
    let lights: Vec<_> = (0..6).map(|i| (builtin(WHITE), i as f32, 0.0)).collect();
    let made = script(show(&lights).project(), &choices(&["Ocean", "Neon"])).unwrap();
    let folders: BTreeSet<_> = made.made.iter().map(|m| &m.folder[..]).collect();
    assert_eq!(folders, ["Loops", "White light"].into());
    assert!(made.looks.palettes.is_empty() && made.looks.presets.is_empty());
}

#[test]
fn picked_lights_are_the_only_ones_used() {
    let show = club();
    let choices = Choices {
        fixtures: [5, 6, 7].into(),
        ..choices(&["Ocean"])
    };
    let made = script(show.project(), &choices).unwrap();
    let preview = play(show.project(), &made, "Ocean wash");
    assert!(track(&preview, 6).iter().any(|t| t.0 > 200));
    assert!(track(&preview, 1).iter().all(|t| t.0 == 0));
}

#[test]
fn a_colour_wheel_turns_to_the_closest_colour() {
    use hertz_model::{Channel, Mode, Range};
    let slot = |from, to, colour: &str| Range {
        from,
        to,
        colours: vec![colour.into()],
        ..Range::default()
    };
    let wheel = Channel {
        ranges: vec![
            slot(0, 9, "#ffffff"),
            slot(10, 19, "#ff0000"),
            slot(20, 29, "#0000ff"),
        ],
        ..Channel::new(Attribute::ColourWheel)
    };
    let spot = FixtureProfile {
        id: "spot".into(),
        modes: vec![Mode {
            name: String::new(),
            channels: vec![Channel::new(Attribute::Dimmer), wheel],
            pixels: Vec::new(),
        }],
        ..builtin(WHITE)
    };
    let show = show(&[(spot, 0.0, 0.0)]);
    let made = script(show.project(), &choices(&["Police"])).unwrap();
    let preset = |name: &str| {
        let preset = made.looks.presets.iter().find(|p| p.name == name);
        preset.unwrap().values_for(1)[&Attribute::ColourWheel] * 255.0
    };
    assert!((10.0..20.0).contains(&preset("Red")));
    assert!((20.0..30.0).contains(&preset("Blue")));
}

/// Real lights at places without any order. Whatever comes out must fit in the show, survive saving
/// and give light.
#[test]
fn any_rig_gets_looks_that_play() {
    let folder = std::env::temp_dir().join(format!("hertz-autoscript-{}", std::process::id()));
    let library = hertz_fixtures::Library::open(&folder);
    let found = library.search("", 5000);
    // A simple generator is enough to mix the lights and their places.
    let mut state = 7u32;
    let mut random = |below: usize| {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (state >> 16) as usize % below
    };
    let mut played = 0;
    for round in 0..16 {
        let count = 1 + random(14);
        let lights: Vec<_> = (0..count)
            .map(|_| {
                let profile = library.get(&found[random(found.len())].id).unwrap();
                let place = |random: &mut dyn FnMut(usize) -> usize| random(80) as f32 / 10.0;
                (profile, place(&mut random), place(&mut random))
            })
            .collect();
        let mut show = show(&lights);
        let choices = Choices {
            seed: round,
            ..choices(&["Fire", "Neon", "Gold"])
        };
        let Ok(made) = script(show.project(), &choices) else {
            continue;
        };
        add(&mut show, &choices);
        let json = serde_json::to_string(show.project()).unwrap();
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(back, *show.project());
        back.validate().unwrap();

        let empty = Show::new(back).project().clone();
        for look in made.made.iter().skip(round as usize % 9).step_by(9) {
            let project = Project {
                groups: Vec::new(),
                palettes: Vec::new(),
                presets: Vec::new(),
                scenes: Vec::new(),
                ..empty.clone()
            };
            let on_top = look.energy.is_none();
            let looks = made.looks.clone();
            let preview = preview(project, looks, look.scene, on_top, 128.0).unwrap();
            let mut bright = false;
            for frame in &preview.frames {
                for light in frame.chunks(6) {
                    bright |= light[..3].iter().any(|part| *part > 60);
                }
            }
            assert!(bright, "round {round}: {} stays dark", look.name);
            played += 1;
        }
    }
    assert!(played > 30, "only {played} looks were played");
}

#[test]
fn every_effect_but_a_strobe_is_timed_in_beats() {
    let made = script(club().project(), &choices(&["Ocean"])).unwrap();
    let scenes = made.looks.scenes.iter();
    for effect in scenes.flat_map(|s| &s.steps).flat_map(|s| &s.look.effects) {
        let json = serde_json::to_value(&effect.kind).unwrap();
        let times: Vec<_> = match effect.kind {
            EffectKind::Colour { .. } => vec![&json["delay"], &json["fade"]],
            _ => vec![&json["duration"]],
        };
        let strobe = json!({ "unit": "ms", "value": 250.0 });
        assert!(times
            .iter()
            .all(|time| time["unit"] == "beats" || **time == strobe));
    }
}

/// Two strobes, two blinders, four washes and two moving heads.
fn festival() -> Show {
    let of = |category: &str, base: &str| FixtureProfile {
        id: category.into(),
        categories: vec![category.into()],
        ..builtin(base)
    };
    let row = |profile: FixtureProfile, count: usize, y: f32| {
        (0..count).map(move |i| (profile.clone(), i as f32 * 2.0, y))
    };
    let lights = row(of("Strobe", PAR), 2, 0.0)
        .chain(row(of("Blinder", WHITE), 2, 1.0))
        .chain(row(builtin(PAR), 4, 2.0))
        .chain(row(builtin(HEAD), 2, 3.0));
    show(&lights.collect::<Vec<_>>())
}

const STROBES: [FixtureId; 2] = [1, 2];
const BLINDERS: [FixtureId; 2] = [3, 4];
const HEADS: [FixtureId; 2] = [9, 10];

/// Lights with a white bar and colour segments, in one of their modes, with four washes in front.
fn nerves(count: usize, mode: usize) -> Show {
    let mut strobe = builtin("varytec/colors-nervestrobe-hp");
    strobe.modes = vec![strobe.modes.swap_remove(mode)];
    let strobes = (0..count).map(|i| (strobe.clone(), i as f32 * 2.0, 0.0));
    let washes = (0..4).map(|i| (builtin(PAR), i as f32 * 2.0, 3.0));
    show(&strobes.chain(washes).collect::<Vec<_>>())
}

/// The brightness, pan and strobe channel of every light and then of every zone, 100 times a second
/// for 16 beats.
fn watch(show: &Show, script: &Script, scene: SceneId, bpm: f32) -> Vec<Vec<[f32; 3]>> {
    let mut show = Show::new(show.project().clone());
    let looks = script.looks.clone();
    show.advance(Duration::ZERO);
    show.apply(Command::AddLooks { looks, lane: None }).unwrap();
    show.apply(Command::SetTempo { master: 0, bpm }).unwrap();
    show.apply(Command::Go {
        scene,
        step: None,
        on_top: true,
    })
    .unwrap();
    let count = (16.0 * 60.0 / bpm * 100.0) as u32;
    let frames = (0..count).map(|i| {
        show.advance(Duration::from_millis(10) * i);
        let lights = show.render().fixtures;
        let bright = |level: f32, colour: [f32; 3]| level * colour.into_iter().fold(0.0, f32::max);
        let zones = lights.iter().flat_map(|l| &l.zones);
        let zones = zones.map(|z| [bright(z.intensity, z.colour), 0.5, z.strobe]);
        let whole = lights.iter().map(|l| {
            let pan = l.pan.unwrap_or(0.5);
            [bright(l.intensity, l.colour), pan, l.strobe]
        });
        whole.chain(zones).collect()
    });
    frames.collect()
}

/// When the brightness jumps up by a tenth of all light or more.
fn jumps(levels: impl Iterator<Item = f32>) -> Vec<usize> {
    let levels: Vec<f32> = levels.collect();
    let mut jumps: Vec<usize> = Vec::new();
    for (i, pair) in levels.windows(2).enumerate() {
        // One hit can go up in two frames.
        let same = jumps.last().is_some_and(|last| i - last < 3);
        if pair[1] - pair[0] > 0.1 && !same {
            jumps.push(i);
        }
    }
    jumps
}

/// The most jumps within any second.
fn busiest(jumps: &[usize]) -> usize {
    let within = |start: usize| {
        let near = jumps.iter().filter(|j| (start..start + 99).contains(*j));
        near.count()
    };
    jumps.iter().map(|start| within(*start)).max().unwrap_or(0)
}

#[test]
fn the_stage_never_flashes_faster_than_the_limit() {
    let bars = segments(pixel_bar(), 2);
    let tilting = segments(from_library("JDC1"), 1);
    for show in [
        festival(),
        club(),
        nerves(3, 5),
        nerves(1, 3),
        bars,
        tilting,
    ] {
        for (limit, bpm) in [
            (3.0, 90.0),
            (4.0, 128.0),
            (4.0, 174.0),
            (8.0, 140.0),
            (15.0, 174.0),
        ] {
            // The lights with zones are slow to play, and one tempo shows what they do.
            let first = &show.project().fixtures[0];
            if show.project().zone_count(first) > 0 && limit != 4.0 {
                continue;
            }
            let choices = Choices {
                strobe_limit: limit,
                ..choices(&["Ocean"])
            };
            let made = script(show.project(), &choices).unwrap();
            for look in &made.made {
                let fast = matches!(
                    look.energy,
                    Some(Energy::Build | Energy::Drop | Energy::Strobe)
                );
                if !fast && !look.name.starts_with("Strobe") {
                    continue;
                }
                let frames = watch(&show, &made, look.scene, bpm);
                assert!(frames.iter().flatten().all(|light| light[2] == 0.0));
                let count = frames[0].len();
                let whole = frames
                    .iter()
                    .map(|f| f.iter().map(|l| l[0]).sum::<f32>() / count as f32);
                let mut most = busiest(&jumps(whole));
                for light in 0..count {
                    most = most.max(busiest(&jumps(frames.iter().map(|f| f[light][0]))));
                }
                // The hit on the next beat can follow the last flash a little sooner.
                assert!(
                    most <= limit as usize + 1,
                    "{} at {bpm}: {most} flashes a second, not {limit}",
                    look.name
                );
            }
        }
    }
}

#[test]
fn every_kind_of_light_does_what_it_is_good_at_in_a_drop() {
    let show = festival();
    for seed in 0..6 {
        let choices = Choices {
            seed,
            ..choices(&["Ocean"])
        };
        let made = script(show.project(), &choices).unwrap();
        for name in ["Ocean drop", "Ocean slam"] {
            let frames = watch(&show, &made, scene(&made, name), 120.0);
            let hits = |id: FixtureId| {
                let light = frames.iter().map(|f| f[id as usize - 1][0]);
                jumps(light).len()
            };
            for (strobe, blinder) in STROBES.into_iter().zip(BLINDERS) {
                assert!(hits(strobe) >= 7, "{name}: {}", hits(strobe));
                assert!((1..=4).contains(&hits(blinder)), "{name}");
            }
            for head in HEADS {
                let pans = frames.iter().map(|f| f[head as usize - 1][1]);
                let jumped = pans.clone().zip(pans.skip(1));
                let jumped = jumped.filter(|(a, b)| (a - b).abs() > 0.02).count();
                assert!(jumped >= 2, "{name}: head {head} jumped {jumped} times");
            }
        }
    }
}

#[test]
fn a_build_up_gets_faster_and_ends_in_the_dark() {
    let show = festival();
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    for name in ["Ocean build", "Ocean climb"] {
        let frames = watch(&show, &made, scene(&made, name), 120.0);
        // A beat is 50 frames.
        let brightest = |beats: std::ops::Range<usize>| {
            let frames = &frames[beats.start * 50 + 3..beats.end * 50 - 3];
            let whole = frames.iter().map(|f| f.iter().map(|l| l[0]).sum::<f32>());
            whole.fold(0.0, f32::max)
        };
        let levels = [0..4, 4..8, 8..12, 12..15].map(brightest);
        assert!(levels.is_sorted(), "{name}: {levels:?}");
        assert_eq!(brightest(15..16), 0.0, "{name}");
    }
}

/// The brightness of one zone of light 1 in every frame.
fn zone(show: &Show, frames: &[Vec<[f32; 3]>], zone: usize) -> Vec<f32> {
    let lights = show.project().fixtures.len();
    frames.iter().map(|f| f[lights + zone - 1][0]).collect()
}

#[test]
fn the_white_bar_of_a_strobe_flashes_and_its_segments_keep_the_colour() {
    // One zone for all colours, two halves and twelve segments.
    for mode in [2, 3, 5] {
        let show = nerves(3, mode);
        let made = script(show.project(), &choices(&["Ocean"])).unwrap();
        let frames = watch(&show, &made, scene(&made, "Ocean drop"), 120.0);
        let (bar, colours) = (zone(&show, &frames, 1), zone(&show, &frames, 2));
        // The first two beats are a burst, and then come six beats of colour.
        assert_eq!(jumps(bar[2..100].iter().copied()).len(), 3, "mode {mode}");
        assert!(colours[2..98].iter().all(|level| *level > 0.9));
        assert!(bar[103..398].iter().all(|level| *level < 0.01));
        assert!(jumps(colours[103..398].iter().copied()).len() >= 2);
    }
}

#[test]
fn one_strobe_with_segments_is_enough_for_a_chase() {
    let show = nerves(1, 4);
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    for name in ["Ocean strobe chase", "Ocean zone chase"] {
        let frames = watch(&show, &made, scene(&made, name), 120.0);
        // Always some segments are lit and never all of them.
        for frame in frames[2..98].iter().step_by(7) {
            let lit = frame[6..].iter().filter(|zone| zone[0] > 0.1).count();
            assert!((1..=6).contains(&lit), "{name}: {lit} segments");
        }
        let first = zone(&show, &frames, 2);
        assert!(first[..100].iter().any(|level| *level > 0.1), "{name}");
    }
    let wave = watch(&show, &made, scene(&made, "Ocean zone wave"), 120.0);
    assert!(wave[10][6..].iter().all(|zone| zone[0] > 0.3));
    // Lights without zones get none of these looks.
    let made = script(club().project(), &choices(&["Ocean"])).unwrap();
    assert!(!made
        .made
        .iter()
        .any(|m| m.name.to_lowercase().contains("zone")));
}

#[test]
fn every_mode_of_a_strobe_with_zones_gives_light() {
    for mode in 0..6 {
        let mut show = nerves(2, mode);
        show.apply(Command::Unpatch {
            fixtures: [3, 4, 5, 6].into(),
        })
        .unwrap();
        let made = script(show.project(), &choices(&["Ocean"])).unwrap();
        for look in made.made.iter().filter(|look| look.energy.is_some()) {
            let preview = play(show.project(), &made, &look.name);
            assert_eq!(preview.frames[0].len() / 6, 2 + preview.zones.len());
            let bright = preview.frames.iter().flatten().any(|part| *part > 180);
            assert!(bright, "mode {mode}: {} stays dark", look.name);
        }
    }
}

/// A light from the library, with its longest mode first. Lights are patched in their first mode, and
/// the longest one has it all.
fn from_library(name: &str) -> FixtureProfile {
    let folder = std::env::temp_dir().join(format!("hertz-heads-{}", std::process::id()));
    let library = hertz_fixtures::Library::open(&folder);
    let found = library.search(name, 20).into_iter();
    let found = found.map(|s| library.get(&s.id).unwrap());
    let mut found = found.filter(|p| p.name == name);
    let mut profile = found.next().unwrap_or_else(|| panic!("no {name}"));
    let length = |mode: &hertz_model::Mode| std::cmp::Reverse(mode.channels.len());
    profile.modes.sort_by_key(length);
    profile
}

/// Beams, spots and washes from the library, each kind in a row of its own.
fn heads() -> Show {
    let kinds = ["Sharpy", "Auro Spot 300", "Rogue R2 Wash"].map(from_library);
    let lights = kinds.iter().enumerate().flat_map(|(row, profile)| {
        (0..4).map(move |i| (profile.clone(), 2.0 * i as f32, 2.0 * row as f32))
    });
    show(&lights.collect::<Vec<_>>())
}

const FUNCTIONS: [Function; 5] = [
    Function::Movement,
    Function::Beam,
    Function::Dimmer,
    Function::Strobe,
    Function::Colour,
];

fn parts(functions: &[Function], speed: f32) -> Choices {
    Choices {
        parts: Some(Parts {
            functions: functions.iter().copied().collect(),
            speed,
        }),
        ..choices(&["Neon"])
    }
}

/// The frame in which the pan of a light is the furthest to one side, in one round of this length.
fn turning_point(preview: &Preview, light: FixtureId, round: usize) -> i32 {
    let track = track(preview, light)[..round].to_vec();
    let far = track.iter().map(|t| t.1).max().unwrap();
    // It stays there for a few frames.
    let there: Vec<_> = (0..round).filter(|i| track[*i].1 == far).collect();
    there[there.len() / 2] as i32
}

#[test]
fn moving_heads_trail_each_other_by_the_chosen_time() {
    let lights: Vec<_> = (0..5).map(|i| (builtin(HEAD), i as f32, 0.0)).collect();
    let show = show(&lights);
    // 8 beats at 120 BPM and 40 frames per second.
    let round = 160;
    for (trail, speed, frames) in [(0.5, 1.0, 10), (0.25, 1.0, 5), (1.0, 2.0, 10)] {
        let choices = Choices {
            trail,
            ..parts(&[Function::Movement], speed)
        };
        let made = script(show.project(), &choices).unwrap();
        let preview = play(show.project(), &made, "Sweep");
        let round = (round as f32 / speed) as usize;
        for (one, next) in [(1, 2), (2, 3), (3, 4), (4, 5)] {
            let [one, next] = [one, next].map(|id| turning_point(&preview, id, round));
            let later = (next - one).rem_euclid(round as i32);
            assert!(later.abs_diff(frames) <= 2, "{later} instead of {frames}");
        }
        let together = play(show.project(), &made, "Sweep together");
        assert_eq!(track(&together, 1), track(&together, 5));
    }
}

#[test]
fn snaps_go_from_light_to_light() {
    let lights: Vec<_> = (0..8).map(|i| (builtin(HEAD), i as f32, 0.0)).collect();
    let show = show(&lights);
    let first_jump = |preview: &Preview, light| {
        let track = track(preview, light);
        // The first step has nothing to come from.
        (20..track.len())
            .find(|i| track[*i].1 != track[i - 1].1)
            .unwrap()
    };
    let make = |trail| {
        let choices = Choices {
            trail,
            ..parts(&[Function::Movement], 1.0)
        };
        let made = script(show.project(), &choices).unwrap();
        play(show.project(), &made, "Snap fan and cross")
    };
    // From the middle to the side, a quarter of a beat apart.
    let trailing = make(0.25);
    let jumps = [4, 3, 2, 1].map(|light| first_jump(&trailing, light));
    for pair in jumps.windows(2) {
        assert!(pair[1].abs_diff(pair[0] + 5) <= 1, "{jumps:?}");
    }
    let together = make(0.0);
    assert_eq!(first_jump(&together, 1), first_jump(&together, 4));
}

#[test]
fn beams_move_further_than_spots() {
    let show = heads();
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let preview = play(show.project(), &made, "Move side to side");
    let width = |light| {
        let track = track(&preview, light);
        let pans = track.iter().map(|t| t.1);
        let project = show.project();
        let mode = project.mode_of(project.fixture(light).unwrap()).unwrap();
        let pan = mode.channels.iter().find(|c| c.attribute == Attribute::Pan);
        let [from, to] = pan.and_then(|c| c.degrees).unwrap_or([0.0, 540.0]);
        f32::from(pans.clone().max().unwrap() - pans.min().unwrap()) / 255.0 * (to - from).abs()
    };
    let [beam, spot, wash] = [1, 5, 9].map(width);
    assert!(
        beam > wash + 10.0 && wash > spot + 10.0,
        "{beam} {spot} {wash}"
    );
}

#[test]
fn spots_show_gobos_and_beams_a_prism() {
    let show = heads();
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let values = |name: &str, light| {
        let id = scene(&made, name);
        let scene = made.looks.scenes.iter().find(|s| s.id == id).unwrap();
        scene.steps[0].look.values[&light].clone()
    };
    for name in ["Ocean wave", "Ocean two-step"] {
        assert!(values(name, 5)
            .get(&Attribute::Gobo)
            .is_some_and(|v| *v > 0.0));
        assert_eq!(values(name, 9).get(&Attribute::Gobo), None);
    }
    assert!(values("Ocean two-step", 1)[&Attribute::Prism] > 0.0);
    // Set and not left out, or the prism of the look before would stay in.
    assert_eq!(values("Ocean wash", 1)[&Attribute::Prism], 0.0);
}

#[test]
fn a_calm_look_takes_the_gobos_of_the_look_before_away() {
    let mut show = heads();
    let made = add(&mut show, &choices(&["Ocean"]));
    show.advance(Duration::ZERO);
    let mut gobo = |name: &str, seconds: u64| {
        let scene = scene(&made, name);
        show.apply(Command::Go {
            scene,
            step: None,
            on_top: false,
        })
        .unwrap();
        show.advance(Duration::from_secs(seconds));
        show.render().fixtures[4].gobo.unwrap()
    };
    assert!(gobo("Ocean wave", 5) > 0.0);
    assert_eq!(gobo("Ocean wash", 15), 0.0);
}

/// The first light of a look at its first step.
fn values_in(made: &Script, name: &str, light: FixtureId) -> Values {
    let id = scene(made, name);
    let scene = made.looks.scenes.iter().find(|s| s.id == id).unwrap();
    scene.steps[0].look.values[&light].clone()
}

#[test]
fn beams_are_wide_in_calm_looks_and_narrow_in_loud_ones() {
    // The zoom channel of the first goes from narrow to wide, and the one of the second the other way.
    for (name, narrow_is_high) in [("Rogue R2 Wash", false), ("BTX-Titan", true)] {
        let show = segments(from_library(name), 3);
        let made = script(show.project(), &choices(&["Ocean"])).unwrap();
        let zoom = |look| values_in(&made, look, 1)[&Attribute::Zoom];
        let (calm, loud) = (zoom("Ocean wash"), zoom("Ocean drop"));
        assert_eq!(calm < loud, narrow_is_high, "{name}: {calm} and {loud}");
        assert!((calm - loud).abs() > 0.5, "{name}: {calm} and {loud}");
    }
}

#[test]
fn unusual_lamps_give_light() {
    for name in [
        "UV Eco Bar",
        "LED SLS-6 UV Floor",
        "CW/WW Fader",
        "CUEPIX Blinder WW2",
    ] {
        let show = segments(from_library(name), 3);
        let made = script(show.project(), &choices(&["Ocean"])).unwrap();
        for look in made.made.iter().filter(|m| m.energy.is_some()) {
            let preview = play(show.project(), &made, &look.name);
            let lit = |light| track(&preview, light).iter().any(|t| t.0 > 60);
            assert!((1..=3).all(lit), "{name} stays dark in {}", look.name);
        }
        let made = script(show.project(), &parts(&[Function::Dimmer], 1.0)).unwrap();
        let preview = play(show.project(), &made, "Full");
        assert!(track(&preview, 1)[5].0 > 60, "{name} stays dark at full");
    }
}

#[test]
fn ultraviolet_lights_glow_and_do_not_blind() {
    let uv = (0..2).map(|i| (from_library("UV Eco Bar"), 3.0 * i as f32, 0.0));
    let six = (0..2).map(|i| (from_library("SIXPAR 100"), 3.0 * i as f32, 1.0));
    let pars = (0..4).map(|i| (builtin(PAR), i as f32, 3.0));
    let show = show(&uv.chain(six).chain(pars).collect::<Vec<_>>());
    let made = script(show.project(), &choices(&["Fire"])).unwrap();
    let blinders = made.made.iter().any(|m| m.name == "Blinder hits");
    assert!(!blinders);
    let preview = play(show.project(), &made, "Fire blacklight");
    let last = preview.frames.last().unwrap();
    for light in 0..4 {
        // Ultraviolet is drawn as violet, and Fire has no blue in it.
        assert!(last[light * 6 + 2] > 200, "light {light}");
        assert!(last[light * 6 + 2] > last[light * 6], "light {light}");
    }
    assert!((5..=8).all(|par| track(&preview, par).iter().all(|t| t.0 < 100)));
}

#[test]
fn lights_with_one_motor_or_several_heads_move() {
    for name in [
        "Boston 60",
        "8x 3W LED Spider Effect",
        "Impression X4 Bar 10",
    ] {
        let show = segments(from_library(name), 3);
        let made = script(show.project(), &choices(&["Ocean"])).unwrap();
        // Not all of them have colours to choose from.
        let chase = made.made.iter().find(|m| m.name.ends_with(" chase"));
        for look in [
            &chase.unwrap().name[..],
            "Move side to side",
            "Move up and down",
        ] {
            let preview = play(show.project(), &made, look);
            let tilts: BTreeSet<_> = track(&preview, 1).iter().map(|t| t.2).collect();
            assert!(tilts.len() > 8, "{name} stands still in {look}");
        }
    }
    // The two rows of a spider light tilt against each other.
    let show = segments(from_library("8x 3W LED Spider Effect"), 1);
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let id = scene(&made, "Move up and down");
    let scene = made.looks.scenes.iter().find(|s| s.id == id).unwrap();
    let effect = &scene.steps[0].look.effects[0];
    assert!(effect.zones && effect.phase.spread == 360.0);
    // A strobe that tilts is still a strobe.
    let show = segments(from_library("JDC1"), 2);
    let choices = Choices {
        fixtures: [1].into(),
        ..parts(&[Function::Movement], 1.0)
    };
    let made = script(show.project(), &choices).unwrap();
    assert!(made.made.iter().all(|m| m.folder == "Strobes"));
}

#[test]
fn heads_that_turn_without_an_end_do_so_in_drops_only() {
    let show = segments(from_library("MagicBlade FX"), 2);
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let turn = |look| values_in(&made, look, 1)[&Attribute::PanRotation];
    assert_eq!(turn("Ocean wash"), 0.0);
    for look in ["Ocean drop", "Ocean tornado"] {
        // Between the slowest and the fastest speed in one direction.
        assert!((0.5..0.62).contains(&turn(look)), "{look}: {}", turn(look));
    }
    let made = script(club().project(), &choices(&["Ocean"])).unwrap();
    assert!(!made.made.iter().any(|m| m.name.ends_with("tornado")));
}

#[test]
fn every_light_runs_the_patterns_through_its_own_zones() {
    let show = segments(pixel_bar(), 3);
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let bar = |frame: &[[u8; 3]], number: usize| -> Vec<u8> {
        let zones = frame[number * 12..][..12].iter();
        zones.map(|zone| *zone.iter().max().unwrap()).collect()
    };
    let frames = |name| zones_of(&play(show.project(), &made, name), 0..36);
    for frame in frames("Ocean zone spin").iter().skip(5).step_by(7) {
        // Every other bar runs the other way at the same time.
        assert_eq!(bar(frame, 0), bar(frame, 2));
        assert_ne!(bar(frame, 0), bar(frame, 1));
    }
    // The kick is in the middle of every bar, and the snare one beat later at the ends.
    let drums = frames("Ocean zone drums");
    for (at, middle) in [(2, true), (22, false)] {
        for number in 0..3 {
            let levels = bar(&drums[at], number);
            assert_eq!(levels[5] > 60, middle, "{at}: {levels:?}");
            assert_eq!(levels[0] > 60, !middle, "{at}: {levels:?}");
        }
    }
    for frame in frames("Ocean zone theater").iter().skip(5).step_by(7) {
        let lit = frame.iter().filter(|zone| **zone != [0; 3]).count();
        assert_eq!(lit, 9);
    }
}

#[test]
fn a_pattern_goes_around_in_a_panel() {
    let show = segments(from_library("Flash Matrix 250"), 1);
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let preview = play(show.project(), &made, "White light zone spin");
    let zones = &preview.zones;
    // Where the brightest zones are, as an angle.
    let angle = |frame: usize| {
        let bytes = &preview.frames[frame][6..];
        let brightest = (0..zones.len()).max_by_key(|zone| bytes[zone * 6]).unwrap();
        let [x, y] = zones[brightest].middle;
        x.atan2(-y).to_degrees()
    };
    // A round takes 40 frames, so a quarter of it takes 10.
    for quarter in 0..4 {
        let turned = (angle(12 + quarter * 10) - angle(2 + quarter * 10)).rem_euclid(360.0);
        assert!((50.0..130.0).contains(&turned), "{quarter}: {turned}");
    }
}

/// Then the next scene of a function replaces the one before, and the others go on.
#[test]
fn the_scenes_of_one_function_change_the_same_things() {
    let blades = segments(from_library("MagicBlade FX"), 2);
    for show in [heads(), festival(), club(), segments(nerve(), 1), blades] {
        for function in FUNCTIONS {
            let mut show = Show::new(show.project().clone());
            let made = add(&mut show, &parts(&[function], 1.0));
            assert!(made.made.iter().all(|m| m.function == Some(function)));
            if made.made.is_empty() && show.project().fixtures.len() == 1 {
                // A strobe has nothing that moves.
                assert!(matches!(function, Function::Movement | Function::Beam));
                continue;
            }
            if function != Function::Beam {
                assert!(made.made.len() > 3, "{function:?} has {}", made.made.len());
            }
            let project = show.project();
            for made in &made.made {
                for step in &project.scene(made.scene).unwrap().steps {
                    let look = &step.look;
                    let mut used: BTreeSet<Attribute> = BTreeSet::new();
                    for values in look.values.values() {
                        used.extend(values.keys());
                    }
                    for preset in &look.presets {
                        for light in &preset.fixtures {
                            let preset = project.preset(preset.preset).unwrap();
                            used.extend(preset.values_for(*light).keys());
                        }
                    }
                    for effect in &look.effects {
                        match &effect.kind {
                            EffectKind::Colour { .. } => {
                                used.insert(Attribute::Red);
                            }
                            EffectKind::Position { .. } => {
                                used.insert(Attribute::Pan);
                            }
                            EffectKind::Curve { curves, .. } => {
                                used.extend(curves.iter().map(|c| c.attribute));
                            }
                        }
                    }
                    let fits = |a: &Attribute| match function {
                        Function::Movement => matches!(
                            a,
                            Attribute::Pan
                                | Attribute::Tilt
                                | Attribute::PanRotation
                                | Attribute::TiltRotation
                        ),
                        Function::Beam => matches!(
                            a,
                            Attribute::Zoom
                                | Attribute::Gobo
                                | Attribute::GoboRotation
                                | Attribute::Prism
                                | Attribute::PrismRotation
                        ),
                        Function::Dimmer => *a == Attribute::Dimmer,
                        Function::Strobe => *a == Attribute::Dimmer || a.is_white(),
                        Function::Colour => {
                            a.is_colour() || a.is_filter() || *a == Attribute::ColourWheel
                        }
                    };
                    assert!(used.iter().all(fits), "{}: {used:?}", made.name);
                    assert!(!used.is_empty(), "{} does nothing", made.name);
                }
            }
        }
    }
}

#[test]
fn hits_and_strobes_for_some_lights_stay_below_the_limit() {
    let show = festival();
    for (limit, bpm, speed) in [(4.0, 174.0, 1.0), (4.0, 174.0, 2.0), (12.0, 174.0, 2.0)] {
        let choices = Choices {
            strobe_limit: limit,
            ..parts(&[Function::Strobe, Function::Dimmer], speed)
        };
        let made = script(show.project(), &choices).unwrap();
        for look in &made.made {
            // These move over the stage, so no light flashes faster than the others.
            if look.name.contains("hase") || look.name.contains("andom") {
                continue;
            }
            let frames = watch(&show, &made, look.scene, bpm);
            for light in 0..frames[0].len() {
                let level = |frame: &Vec<[f32; 3]>| frame[light].into_iter().fold(0.0, f32::max);
                let most = busiest(&jumps(frames.iter().map(level)));
                assert!(
                    most <= limit as usize + 1,
                    "{}: {most} at {limit}",
                    look.name
                );
            }
        }
    }
}

#[test]
fn a_group_gives_its_name_to_the_folder() {
    let mut show = club();
    add(&mut show, &choices(&["Ocean"]));
    let choices = Choices {
        fixtures: [1, 2, 3, 4].into(),
        ..parts(&[Function::Movement, Function::Dimmer], 1.0)
    };
    let made = add(&mut show, &choices);
    assert!(made.made.iter().all(|m| m.folder == "Moving heads"));
    // They point where the looks point.
    assert!(made.looks.presets.is_empty());
    let again = add(&mut show, &choices);
    assert!(again.made.iter().all(|m| m.folder == "Moving heads 2"));
}

#[test]
fn one_set_of_looks_follows_all_palettes() {
    let mut show = club();
    let choices = Choices {
        one_set: true,
        ..choices(&["Ocean", "Neon", "Police"])
    };
    let made = add(&mut show, &choices);
    let folders: BTreeSet<_> = made.made.iter().map(|m| &m.folder[..]).collect();
    assert_eq!(folders, ["Auto", "Loops"].into());
    assert_eq!(show.project().palettes.len(), 3);
    assert_eq!(hertz_autoscript::in_show(show.project()).len(), 22);

    // Every light of a look takes a colour of the palette.
    let palette = show.project().palettes.iter().find(|p| p.name == "Police");
    let palette = palette.unwrap().clone();
    show.apply(Command::UsePalette {
        palette: Some(palette.id),
    })
    .unwrap();
    show.advance(Duration::ZERO);
    show.apply(Command::Go {
        scene: scene(&made, "Auto wash"),
        step: None,
        on_top: false,
    })
    .unwrap();
    show.advance(Duration::from_secs(10));
    for light in show.render().fixtures {
        let near = |c: &[f32; 3]| (0..3).all(|i| (c[i] - light.colour[i]).abs() < 0.02);
        assert!(palette.colours.iter().any(near), "{:?}", light.colour);
    }
}

/// Lights in a row that all have segments: pixel bars, or strobes with a white bar as zone 1.
fn segments(profile: FixtureProfile, count: usize) -> Show {
    let lights = (0..count).map(|i| (profile.clone(), 2.0 * i as f32, 0.0));
    show(&lights.collect::<Vec<_>>())
}

fn pixel_bar() -> FixtureProfile {
    from_library("Pixel Bar 12 MKII")
}

fn nerve() -> FixtureProfile {
    let mut strobe = builtin("varytec/colors-nervestrobe-hp");
    strobe.modes.swap(0, 4);
    strobe
}

/// The colour of these zones in every frame. All lights in the show have zones.
fn zones_of(preview: &Preview, zones: impl Iterator<Item = usize> + Clone) -> Vec<Vec<[u8; 3]>> {
    let lights = preview.fixtures.len();
    let colour = |frame: &Vec<u8>, zone: usize| {
        let at = (lights + zone) * 6;
        [frame[at], frame[at + 1], frame[at + 2]]
    };
    let frames = preview.frames.iter();
    frames
        .map(|frame| zones.clone().map(|zone| colour(frame, zone)).collect())
        .collect()
}

#[test]
fn everything_runs_through_the_zones() {
    for (profile, first) in [(pixel_bar(), 0), (nerve(), 1)] {
        for count in [1, 3] {
            let show = segments(profile.clone(), count);
            let whole = script(show.project(), &choices(&["Ocean"])).unwrap();
            let single = script(show.project(), &parts(&FUNCTIONS, 1.0)).unwrap();
            for (made, name) in [
                (&whole, "Ocean wash"),
                (&whole, "Ocean drift"),
                (&whole, "Ocean breathe"),
                (&whole, "Ocean wave"),
                (&whole, "Ocean color chase"),
                (&whole, "Ocean swap"),
                (&whole, "Ocean climb"),
                (&whole, "Ocean two-step"),
                (&whole, "Ocean roller"),
                (&whole, "Ocean strobe chase"),
                (&whole, "Ocean chase"),
                (&whole, "Ocean sparkle"),
                (&whole, "Ocean hits"),
                (&whole, "Dimmer wave"),
                (&whole, "Dimmer chase"),
                (&single, "Wave"),
                (&single, "Center out"),
                (&single, "Chase"),
                (&single, "Random"),
                (&single, "Strobe in turns"),
                (&single, "Strobe chase"),
                (&single, "Zone colors"),
                (&single, "Zone color swap"),
                (&single, "Color wave"),
                (&single, "Color chase"),
            ] {
                let preview = play(show.project(), made, name);
                // The segments of the first light, without its white bar.
                let frames = zones_of(&preview, first..12);
                let differ = |zones: &Vec<[u8; 3]>| zones.iter().any(|zone| *zone != zones[0]);
                let differ = frames.iter().filter(|zones| differ(zones)).count();
                assert!(
                    differ * 12 > frames.len(),
                    "{name} with {count}: {differ} of {}",
                    frames.len()
                );
            }
        }
    }
}

#[test]
fn a_preset_gives_the_zones_all_colours_of_a_scheme() {
    let show = segments(pixel_bar(), 2);
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let presets = &made.looks.presets;
    let preset = presets.iter().find(|p| p.name == "Ocean on zones").unwrap();
    let colours: BTreeSet<_> = (1..=3)
        .map(|zone| format!("{:?}", preset.values_for(zone_id(1, zone))))
        .collect();
    let scheme = schemes().into_iter().find(|s| s.name == "Ocean").unwrap();
    assert_eq!(colours.len(), scheme.colours.len().min(3));
    // Lights without zones need no such preset.
    let made = script(club().project(), &choices(&["Ocean"])).unwrap();
    assert!(!made.looks.presets.iter().any(|p| p.name.contains("zones")));
}

#[test]
fn picked_zones_are_the_only_ones_that_light_up() {
    for (profile, zones) in [
        (pixel_bar(), vec![3, 4, 5, 6]),
        (nerve(), vec![2, 3, 4, 5]),
        (nerve(), vec![1]),
        (nerve(), vec![1, 7]),
    ] {
        let show = segments(profile, 2);
        let picked: BTreeSet<_> = zones.iter().map(|zone| zone_id(1, *zone)).collect();
        let whole = Choices {
            fixtures: picked.clone(),
            loops: false,
            ..choices(&["Ocean"])
        };
        let single = Choices {
            fixtures: picked,
            ..parts(&[Function::Dimmer, Function::Strobe, Function::Colour], 1.0)
        };
        for choices in [whole, single] {
            let made = script(show.project(), &choices).unwrap();
            assert!(made.made.len() >= 5, "{zones:?}: {:?}", made.made);
            assert!(made.looks.groups.is_empty());
            for look in &made.made {
                let looks = made.looks.clone();
                let preview =
                    preview(show.project().clone(), looks, look.scene, false, 120.0).unwrap();
                let count = preview.zones.len();
                let lit = |zone: usize| {
                    let mut frames = zones_of(&preview, zone..zone + 1).into_iter();
                    frames.any(|zones| zones[0].iter().any(|part| *part > 100))
                };
                let picked = |zone: &usize| zones.contains(&(*zone as u16 + 1));
                let (inside, outside): (Vec<_>, Vec<_>) = (0..count).partition(picked);
                for zone in outside {
                    assert!(!lit(zone), "{}: {zone} of {zones:?} is lit", look.name);
                }
                // Colours alone give no light.
                if look.function.is_none() {
                    assert!(
                        inside.into_iter().any(lit),
                        "{} of {zones:?} is dark",
                        look.name
                    );
                }
            }
        }
    }
}

#[test]
fn neighbours_differ_in_every_row() {
    let bars = (0..4).map(|i| (pixel_bar(), 2.0 * i as f32, 0.0));
    let strobes = (0..2).map(|i| (nerve(), 1.5 + 3.0 * i as f32, 1.4));
    let pars = (0..4).map(|i| (builtin(PAR), 2.0 * i as f32, 2.8));
    let show = show(&bars.chain(strobes).chain(pars).collect::<Vec<_>>());
    let made = script(show.project(), &choices(&["Ocean"])).unwrap();
    let preview = play(show.project(), &made, "Ocean hits");
    let lit = |light: FixtureId| track(&preview, light)[2].0 > 0;
    for pair in [[7, 8], [8, 9], [9, 10]] {
        assert_ne!(lit(pair[0]), lit(pair[1]), "{pair:?}");
    }
    let bar = zones_of(&preview, 0..12)[2].clone();
    for pair in bar.windows(2) {
        assert_ne!(pair[0] == [0; 3], pair[1] == [0; 3], "{bar:?}");
    }
}

/// Two pars and two lasers of this kind, with the looks for all of them.
fn with_lasers(name: &str) -> (Show, Script) {
    let lasers = (0..2).map(|i| (from_library(name), 3.0 * i as f32, 0.0));
    let pars = (0..2).map(|i| (builtin(PAR), 3.0 * i as f32, 2.0));
    let mut show = show(&lasers.chain(pars).collect::<Vec<_>>());
    let limits = LaserLimits {
        size_direction: SizeDirection::HigherIsSmaller,
        pan: [0.3, 0.5],
        ..LaserLimits::default()
    };
    show.apply(Command::SetLimits {
        fixtures: vec![1, 2],
        limits: Some(limits),
    })
    .unwrap();
    let choices = Choices {
        lasers: true,
        ..choices(&["Ocean"])
    };
    let made = add(&mut show, &choices);
    (show, made)
}

const LASER: &str = "3W RGB laser (12/25 channels)";

#[test]
fn lasers_get_looks_of_their_own_and_stay_dark_until_they_are_turned_on() {
    let (mut show, made) = with_lasers(LASER);
    assert!(made.left_out.is_empty());
    let looks: Vec<_> = made.made.iter().filter(|m| m.folder == "Lasers").collect();
    assert!(looks.len() > 5, "{looks:?}");
    for scene in &show.project().scenes {
        let lasers = scene.settings.folder == "Lasers";
        for step in &scene.steps {
            let effects = step.look.effects.iter().flat_map(|e| &e.fixtures);
            let presets = step.look.presets.iter().flat_map(|p| &p.fixtures);
            let used = step.look.values.keys().chain(effects).chain(presets);
            for light in used {
                assert_eq!([1, 2].contains(light), lasers, "{}", scene.settings.name);
            }
        }
    }

    let profile = from_library(LASER);
    let channels = &profile.modes[0].channels;
    let mut time = Duration::ZERO;
    show.advance(time);
    assert!(!show.snapshot().lasers);
    for look in looks {
        for on in [false, true] {
            show.apply(Command::SetLasers { on }).unwrap();
            show.apply(Command::Go {
                scene: look.scene,
                step: None,
                on_top: false,
            })
            .unwrap();
            let mut was_on = false;
            for _ in 0..100 {
                time += Duration::from_millis(100);
                show.advance(time);
                let rendered = show.render();
                let fixture = show.project().fixture(1).unwrap();
                let start = usize::from(fixture.address) - 1;
                let bytes = &rendered.universes[&fixture.universe][start..][..channels.len()];
                was_on |= bytes[0] >= 42;
                for (channel, byte) in channels.iter().zip(bytes) {
                    let mut ranges = channel.ranges.iter();
                    let range = ranges.find(|r| (r.from..=r.to).contains(byte));
                    assert!(!range.is_some_and(|r| r.moves), "{}", look.name);
                }
            }
            assert_eq!(was_on, on, "{}", look.name);
        }
    }
}

#[test]
fn looks_for_lasers_stay_inside_the_area_by_themselves() {
    let (mut show, made) = with_lasers(LASER);
    let scenes = show.project().scenes.iter();
    let effects = scenes
        .filter(|s| s.settings.folder == "Lasers")
        .flat_map(|s| s.steps.iter().flat_map(|step| &step.look.effects));
    let mut moving = 0;
    for effect in effects {
        if let EffectKind::Position { path, relative, .. } = &effect.kind {
            let (low, high) = (
                path.center[0] - path.size[0] / 2.0,
                path.center[0] + path.size[0] / 2.0,
            );
            assert!(!relative && low >= 0.3 && high <= 0.5, "{low} to {high}");
            moving += 1;
        }
    }
    assert_eq!(moving, 4);
    // The preview shows the lasers and leaves the real ones as they are.
    show.apply(Command::Undo).unwrap();
    let preview = play(show.project(), &made, "Laser pattern");
    let at = |light| track(&preview, light)[20].0;
    assert!(at(1) > 60 && at(2) > 60);
    assert_eq!((at(3), at(4)), (0, 0));
    assert!(!show.snapshot().lasers);
}

#[test]
fn looks_for_lasers_have_to_be_asked_for_and_come_once() {
    let (mut show, first) = with_lasers(LASER);
    let count = |made: &Script| made.made.iter().filter(|m| m.folder == "Lasers").count();
    let again = Choices {
        lasers: true,
        ..choices(&["Ocean"])
    };
    assert!(count(&first) > 5);
    assert_eq!(count(&add(&mut show, &again)), 0);
    let without = script(show.project(), &choices(&["Ocean"])).unwrap();
    assert_eq!(count(&without), 0);
    assert_eq!(without.left_out.len(), 2);
    // Nobody can tell which part of this one is the laser.
    let (_, made) = with_lasers("Multi FX Bar");
    assert_eq!((count(&made), made.left_out.len()), (0, 2));
    // Pattern 7 of this one looks like a swastika.
    let (show, made) = with_lasers("Diamond PRO 2.8");
    assert!(count(&made) > 5);
    for scene in &show.project().scenes {
        for values in scene.steps.iter().flat_map(|s| s.look.values.values()) {
            let pattern = values.get(&Attribute::Effect).map(|v| (v * 255.0).round());
            assert_ne!(pattern, Some(6.0), "{}", scene.settings.name);
        }
    }
}

/// The brightest that the white and the coloured lamps of light 1 get in a scene, on DMX, with this
/// one on top.
fn tube_and_colours(show: &Show, scenes: &[SceneId]) -> (u8, u8) {
    let project = show.project().clone();
    let mode = project.mode_of(&project.fixtures[0]).unwrap();
    let whites = mode.zones().into_iter().filter(|zone| zone.only_white);
    let whites: BTreeSet<_> = whites.map(|zone| zone.number - 1).collect();
    let mut playing = Show::new(project.clone());
    playing.advance(Duration::ZERO);
    for (number, scene) in scenes.iter().enumerate() {
        playing
            .apply(Command::Go {
                scene: *scene,
                step: None,
                on_top: number > 0,
            })
            .unwrap();
    }
    let mut most = (0, 0);
    for frame in 1..300 {
        playing.advance(Duration::from_millis(20) * frame);
        // The first scene fades in for a second.
        if frame <= 55 {
            continue;
        }
        let bytes = &playing.render().universes[&project.fixtures[0].universe];
        let start = usize::from(project.fixtures[0].address) - 1;
        for (channel, byte) in mode.channels.iter().zip(&bytes[start..]) {
            let tube = channel.pixel.is_some_and(|pixel| whites.contains(&pixel));
            if tube && channel.attribute == Attribute::White {
                most.0 = most.0.max(*byte);
            } else if channel.attribute == Attribute::Blue {
                most.1 = most.1.max(*byte);
            }
        }
    }
    most
}

#[test]
fn the_tube_of_a_strobe_only_flashes_when_it_should() {
    let jdc = from_library("JDC1");
    let modes = jdc.modes.len();
    let lights = (0..modes).map(|mode| {
        let mut light = jdc.clone();
        light.modes.swap(0, mode);
        light
    });
    for light in lights.chain([nerve(), from_library("Pan T Bot")]) {
        let place = format!("{} {}", light.name, light.modes[0].name);
        let mut show = segments(light, 2);
        let made = add(&mut show, &choices(&["Ocean"]));
        let wash = scene(&made, "Ocean wash");
        for look in ["Ocean wash", "Ocean breathe", "Ocean pulse"] {
            let (tube, colours) = tube_and_colours(&show, &[scene(&made, look)]);
            assert_eq!(tube, 0, "{place}: {look}");
            assert!(colours > 100, "{place}: {look}");
        }
        for look in ["Ocean drop", "Ocean strobe"] {
            let (tube, _) = tube_and_colours(&show, &[scene(&made, look)]);
            assert!(tube > 200, "{place}: {look}");
        }
        for name in ["White bars on the snare", "White bars 4 a second"] {
            let (tube, colours) = tube_and_colours(&show, &[wash, scene(&made, name)]);
            assert!(tube > 200 && colours > 100, "{place}: {name}");
        }
    }
    let made = script(club().project(), &choices(&["Ocean"])).unwrap();
    assert!(!made.made.iter().any(|m| m.name.starts_with("White bars")));
}
