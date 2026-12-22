//! Makes looks for whole shows and plays them on the real engine.

use hertz_autoscript::{preview, schemes, script, Choices, Energy, Preview, Reason, Script};
use hertz_engine::{Command, Place, Show};
use hertz_model::{
    Attribute, EffectKind, FixtureId, FixtureProfile, PresetKind, Project, SceneId, Values,
};
use std::collections::BTreeSet;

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
        energies: [Energy::Calm, Energy::Groove, Energy::Peak, Energy::Strobe].into(),
        loops: true,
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
    assert_eq!(made.made.iter().filter(|m| m.folder == "Ocean").count(), 12);
    assert_eq!(made.made.iter().filter(|m| m.folder == "Neon").count(), 12);
    assert_eq!(made.made.iter().filter(|m| m.folder == "Loops").count(), 9);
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
    // 4 beats at 120 BPM and 20 frames per second are 40 frames.
    let peak = |id| {
        let round = track(&preview, id)[40..80].to_vec();
        (0..40).max_by_key(|i| round[*i].0).unwrap() as i32
    };
    let later = |a, b| (peak(b) - peak(a)).rem_euclid(40);
    for (a, b) in [(9, 8), (8, 7), (7, 6), (6, 5)] {
        assert_eq!(later(a, b), 8, "{a} and {b}");
    }
    for (a, b) in [(4, 3), (3, 2), (2, 1)] {
        assert_eq!(later(a, b), 10, "{a} and {b}");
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
fn every_effect_is_timed_in_beats() {
    let made = script(club().project(), &choices(&["Ocean"])).unwrap();
    let scenes = made.looks.scenes.iter();
    for effect in scenes.flat_map(|s| &s.steps).flat_map(|s| &s.look.effects) {
        let json = serde_json::to_value(&effect.kind).unwrap();
        let times: Vec<_> = match effect.kind {
            EffectKind::Colour { .. } => vec![&json["delay"], &json["fade"]],
            _ => vec![&json["duration"]],
        };
        assert!(times.iter().all(|time| time["unit"] == "beats"));
    }
}
