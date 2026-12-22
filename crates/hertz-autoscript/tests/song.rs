//! Places looks along music on a timeline and plays them on the real engine.

use hertz_autoscript::{along, in_show, Along, Energy, Made, Song};
use hertz_engine::{Command, NewLooks, Show};
use hertz_model::{ClipContent, MediaId, Project};
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::time::Duration;

/// A bar at 120 beats per minute.
const BAR: f64 = 2000.0;
const FIRST: f64 = 500.0;

const LOUD: [f32; 2] = [0.1, 0.05];
const MEDIUM: [f32; 2] = [0.03, 0.03];
const QUIET: [f32; 2] = [0.01, 0.0001];

fn song_id() -> MediaId {
    MediaId::new([1; 32])
}

/// Half a second before the first bar, then a song of 8 quiet, 16 medium, 24 loud, 8 quiet and
/// 8 loud bars.
fn hear(_: &MediaId, from: f64, to: f64) -> [f32; 2] {
    match ((from + to) / 2.0 - FIRST) / BAR {
        bar if bar < 8.0 => QUIET,
        bar if bar < 24.0 => MEDIUM,
        bar if bar < 48.0 => LOUD,
        bar if bar < 56.0 => QUIET,
        bar if bar < 64.0 => LOUD,
        _ => [0.0; 2],
    }
}

fn sound(id: u32, start: f64, length: f64, offset: f64) -> Value {
    json!({
        "id": id, "lane": 2, "startMs": start, "lengthMs": length, "offsetMs": offset,
        "content": { "type": "audio", "media": song_id() },
    })
}

fn from<T: DeserializeOwned>(json: Value) -> T {
    serde_json::from_value(json).unwrap()
}

/// Two colour schemes with two looks for each energy and a strobe.
fn show(clips: Value) -> Show {
    let names = [
        "wash",
        "drift",
        "swap",
        "outside in",
        "pulse",
        "chase",
        "strobe",
    ];
    let mut looks = Vec::new();
    for folder in ["Ocean", "Fire 2"] {
        for name in names {
            looks.push(json!({
                "id": looks.len() + 1, "name": format!("{folder} {name}"), "folder": folder,
                "loop": true, "fadeOut": { "unit": "ms", "value": 0 },
                "steps": [{
                    "id": 1, "fade": { "unit": "ms", "value": 0 }, "wait": { "unit": "beats", "value": 8 },
                    "look": { "values": {}, "presets": [], "effects": [] },
                }],
            }));
        }
    }
    Show::new(Project {
        media: from(json!([{ "id": song_id(), "name": "Song.mp3", "size": 1 }])),
        timelines: from(json!([{
            "id": 7, "name": "Song", "bpm": 120, "firstBeatMs": FIRST,
            "lanes": [{ "id": 1, "name": "Lights" }, { "id": 2, "name": "Audio" }],
            "clips": clips,
        }])),
        scenes: from(looks.into()),
        ..Project::default()
    })
}

fn whole() -> Show {
    show(json!([sound(1, 0.0, FIRST + 64.0 * BAR, 0.0)]))
}

fn choices() -> Song {
    Song {
        timeline: 7,
        bars: 8,
        in_show: true,
        energies: BTreeMap::new(),
    }
}

fn looks(show: &Show, energies: &[Energy]) -> Vec<Made> {
    let mut looks = in_show(show.project());
    looks.retain(|look| energies.contains(&look.energy.unwrap()));
    looks
}

const USUAL: [Energy; 3] = [Energy::Calm, Energy::Groove, Energy::Peak];
const ALL: [Energy; 4] = [Energy::Calm, Energy::Groove, Energy::Peak, Energy::Strobe];

fn place(show: &Show, energies: &[Energy], song: &Song) -> Along {
    along(show.project(), &looks(show, energies), 1, song, hear).unwrap()
}

/// The bar every look starts on, with its energy and folder.
fn starts(show: &Show, made: &Along) -> Vec<(f64, Energy, String)> {
    let looks = in_show(show.project());
    let clips = made.clips.iter().map(|clip| {
        let look = looks.iter().find(|look| look.scene == clip.scene).unwrap();
        let bar = (clip.start_ms - FIRST) / BAR;
        (bar, look.energy.unwrap(), look.folder.clone())
    });
    clips.collect()
}

#[test]
fn looks_follow_the_energy_of_the_music() {
    use Energy::{Calm, Groove, Peak};
    let show = whole();
    let made = place(&show, &USUAL, &choices());
    let parts: Vec<_> = made
        .parts
        .iter()
        .map(|p| (p.levels.len(), p.energy))
        .collect();
    assert_eq!(
        parts,
        [(8, Calm), (16, Groove), (24, Peak), (8, Calm), (8, Peak)]
    );

    let starts = starts(&show, &made);
    // The half second before the first bar belongs to the first look.
    let expected = [
        (-0.25, Calm),
        (8.0, Groove),
        (16.0, Groove),
        (24.0, Peak),
        (32.0, Peak),
        (40.0, Peak),
        (48.0, Calm),
        (56.0, Peak),
    ];
    let found: Vec<_> = starts
        .iter()
        .map(|(bar, energy, _)| (*bar, *energy))
        .collect();
    assert_eq!(found, expected);
    for pair in made.clips.windows(2) {
        assert_eq!(pair[0].end_ms, pair[1].start_ms);
        assert_ne!(pair[0].scene, pair[1].scene);
    }
    assert_eq!(made.clips.last().unwrap().end_ms, FIRST + 64.0 * BAR);
    // Every part has other colours than the one before it.
    assert_ne!(starts[0].2, starts[1].2);
    assert_eq!(starts[1].2, starts[2].2);
    assert_ne!(starts[2].2, starts[3].2);
}

#[test]
fn a_strobe_leads_into_a_peak_only_when_it_was_chosen() {
    let show = whole();
    let strobes = |energies: &[Energy]| -> Vec<f64> {
        let starts = starts(&show, &place(&show, energies, &choices()));
        let strobes = starts.iter().filter(|(_, e, _)| *e == Energy::Strobe);
        strobes.map(|(bar, ..)| *bar).collect()
    };
    assert!(strobes(&USUAL).is_empty());
    assert_eq!(strobes(&ALL), [23.0, 55.0]);
}

/// A look of each scheme that plays for one moment.
fn with_moments(names: &[&str]) -> Show {
    let show = whole();
    let mut project = show.project().clone();
    for folder in ["Ocean", "Fire 2"] {
        for name in names {
            let mut scene = hertz_model::Scene::clone(&project.scenes[0]);
            scene.id = project.scenes.len() as u32 + 1;
            scene.settings.name = format!("{folder} {name}");
            scene.settings.folder = folder.into();
            project.scenes.push(hertz_model::Shared::new(scene));
        }
    }
    Show::new(project)
}

#[test]
fn a_build_up_leads_into_every_drop() {
    use Energy::{Build, Drop, Groove, Peak};
    let show = with_moments(&["build", "drop"]);
    let energies = [ALL.as_slice(), &[Build, Drop]].concat();
    let made = place(&show, &energies, &choices());
    let starts = starts(&show, &made);
    let found: Vec<_> = starts.iter().map(|(bar, e, _)| (*bar, *e)).collect();
    // The strobe makes room for the build-up.
    let around = [
        (16.0, Groove),
        (20.0, Build),
        (24.0, Drop),
        (28.0, Peak),
        (32.0, Peak),
    ];
    assert_eq!(found[2..7], around);
    assert_eq!(found[found.len() - 3..][..2], [(52.0, Build), (56.0, Drop)]);
    // The drop has the colours of the peak, and the build-up those before it.
    assert_eq!(starts[2].2, starts[3].2);
    assert_ne!(starts[3].2, starts[4].2);
    assert_eq!(starts[4].2, starts[5].2);
    for pair in made.clips.windows(2) {
        assert_eq!(pair[0].end_ms, pair[1].start_ms);
    }
    assert!(made.clips.iter().all(|clip| clip.offset_ms == 0.0));
}

#[test]
fn a_short_part_only_gets_the_end_of_a_build_up() {
    let show = with_moments(&["build", "drop"]);
    // Six quiet bars between the loud ones.
    let hear = |_: &MediaId, from: f64, to: f64| match ((from + to) / 2.0 - FIRST) / BAR {
        bar if (32.0..38.0).contains(&bar) => QUIET,
        _ => LOUD,
    };
    let energies = [Energy::Calm, Energy::Peak, Energy::Build, Energy::Drop];
    let looks = looks(&show, &energies);
    let made = along(show.project(), &looks, 1, &choices(), hear).unwrap();
    let found = starts(&show, &made);
    let build = found.iter().position(|(_, e, _)| *e == Energy::Build);
    let build = build.unwrap();
    assert_eq!((found[build].0, found[build + 1].0), (36.0, 38.0));
    assert_eq!(made.clips[build].offset_ms, 2.0 * BAR);
    assert_eq!(made.lane(7).clips[build].offset_ms, 2.0 * BAR);
}

#[test]
fn a_long_peak_rests_and_the_user_can_choose_another_energy() {
    let show = whole();
    let mut song = choices();
    song.bars = 4;
    let energies = |song: &Song| -> Vec<Energy> {
        let starts = starts(&show, &place(&show, &USUAL, song));
        let peak = starts.iter().filter(|(bar, ..)| (24.0..48.0).contains(bar));
        peak.map(|(_, energy, _)| *energy).collect()
    };
    use Energy::{Calm, Groove, Peak};
    assert_eq!(energies(&song), [Peak, Groove, Peak, Groove, Peak, Groove]);
    song.energies.insert(2, Calm);
    assert_eq!(energies(&song), [Calm; 6]);
    // Without calm looks, the closest ones step in.
    let made = place(&show, &[Peak], &choices());
    assert!(starts(&show, &made)
        .iter()
        .all(|(_, energy, _)| *energy == Peak));
}

#[test]
fn music_in_pieces_is_heard_as_one_and_silence_stays_dark() {
    let show = show(json!([
        sound(1, 0.0, FIRST + 20.0 * BAR, 0.0),
        sound(2, FIRST + 20.0 * BAR, 28.0 * BAR, FIRST + 20.0 * BAR),
        // The rest comes after a break of 10 bars.
        sound(3, FIRST + 58.0 * BAR, 16.0 * BAR, FIRST + 48.0 * BAR),
    ]));
    let made = place(&show, &USUAL, &choices());
    let lengths: Vec<_> = made.parts.iter().map(|part| part.levels.len()).collect();
    assert_eq!(lengths, [8, 16, 24, 8, 8]);
    let dark = FIRST + 48.0 * BAR..FIRST + 58.0 * BAR;
    assert!(made.clips.iter().any(|clip| clip.end_ms == dark.start));
    assert!(made.clips.iter().any(|clip| clip.start_ms == dark.end));
    assert!(made
        .clips
        .iter()
        .all(|c| c.end_ms <= dark.start || c.start_ms >= dark.end));
}

#[test]
fn everything_goes_on_a_new_lane_in_one_step() {
    let mut show = whole();
    let before = show.project().clone();
    let made = place(&show, &USUAL, &choices());
    show.apply(Command::AddLooks {
        looks: NewLooks::default(),
        lane: Some(made.lane(7)),
    })
    .unwrap();
    let timeline = &show.project().timelines[0];
    assert_eq!(timeline.lanes[0].name, "Autoscript");
    assert_eq!(timeline.lanes[1..], before.timelines[0].lanes[..]);
    let (old, new) = timeline.clips.split_at(1);
    assert_eq!(old, before.timelines[0].clips);
    assert_eq!(new.len(), made.clips.len());
    assert!(new.iter().all(|clip| clip.lane == timeline.lanes[0].id));

    show.apply(Command::PlayTimeline {
        timeline: 7,
        from_ms: Some(FIRST + 50.0 * BAR),
    })
    .unwrap();
    show.advance(Duration::from_millis(20));
    show.apply(Command::Undo).unwrap();
    assert_eq!(*show.project(), before);

    // Nothing is added when a clip needs a scene that does not exist.
    let mut lane = made.lane(7);
    let ClipContent::Scene { scene, .. } = &mut lane.clips[0].content else {
        panic!()
    };
    *scene = 99;
    let looks = NewLooks::default();
    assert!(show
        .apply(Command::AddLooks {
            looks,
            lane: Some(lane)
        })
        .is_err());
    assert_eq!(*show.project(), before);
}

#[test]
fn what_cannot_work_says_why() {
    let error = |show: &Show, energies: &[Energy], hear: fn(&MediaId, f64, f64) -> [f32; 2]| {
        along(show.project(), &looks(show, energies), 1, &choices(), hear).unwrap_err()
    };
    assert!(error(&show(json!([])), &USUAL, hear).contains("Add a sound"));
    assert!(error(&whole(), &USUAL, |_, _, _| [0.0; 2]).contains("nothing to hear"));
    assert!(error(&whole(), &[Energy::Strobe], hear).contains("calm, groove or peak"));
}

#[test]
fn renamed_looks_and_other_scenes_are_not_taken_for_made_ones() {
    let mut show = whole();
    let count = in_show(show.project()).len();
    assert_eq!(count, 14);

    for (scene, name, folder) in [(1, "Intro", "Ocean"), (2, "drift", ""), (3, " swap", "")] {
        let mut settings = show.project().scenes[scene - 1].settings.clone();
        settings.name = name.into();
        settings.folder = folder.into();
        let scene = scene as u32;
        show.apply(Command::SetSceneSettings { scene, settings })
            .unwrap();
    }
    assert_eq!(in_show(show.project()).len(), count - 3);
}
