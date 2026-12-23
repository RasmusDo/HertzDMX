//! Plays a new look on a copy of the show, so that it can be seen before it is added.

use crate::colours::paint;
use crate::drops::turn_white;
use crate::rig::{turn_on, Rig};
use crate::script::LASERS;
use hertz_engine::{Command, LiveFixture, NewLooks, Show};
use hertz_model::{
    FixtureId, Look, Mode, Project, Scene, SceneId, SceneSettings, Step, StepTiming, Time, Wait,
    MAIN_MASTER,
};
use serde::Serialize;
use std::collections::BTreeSet;
use std::time::Duration;

/// As often as the lights get new values, so that a fast strobe looks the same.
const FRAMES_PER_SECOND: u32 = 40;
const BEATS: f32 = 16.0;

/// Frames for the interface to play in a loop.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub frames_per_second: u32,
    pub fixtures: Vec<FixtureId>,
    /// The parts of lights that show something of their own.
    pub zones: Vec<PreviewZone>,
    /// For every fixture and then every zone in turn: red, green, blue, pan, tilt and strobe from 0 to 255. The colour
    /// includes the intensity.
    pub frames: Vec<Vec<u8>>,
}

/// Where a part of a light is on the stage view.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewZone {
    pub fixture: FixtureId,
    pub middle: [f32; 2],
    /// Half its width and height.
    pub half: [f32; 2],
}

fn zones(project: &Project) -> Vec<PreviewZone> {
    let zoned = project
        .fixtures
        .iter()
        .filter(|f| project.zone_count(f) > 0);
    let zones = zoned.flat_map(|fixture| {
        let zones = project.mode_of(fixture).map(Mode::zones);
        zones
            .unwrap_or_default()
            .into_iter()
            .map(|zone| PreviewZone {
                fixture: fixture.id,
                middle: [
                    fixture.x + zone.place[0] * fixture.size,
                    fixture.y + zone.place[1] * fixture.size,
                ],
                half: zone.half.map(|half| half * fixture.size),
            })
    });
    zones.collect()
}

/// `on_top` shows the look over lights that are on, for loops that only change part of a look.
pub fn preview(
    project: Project,
    mut looks: NewLooks,
    scene: SceneId,
    on_top: bool,
    bpm: f32,
) -> Result<Preview, String> {
    let everything = BTreeSet::new();
    let left_out = Rig::new(&project, &everything).left_out;
    let mut left_out: BTreeSet<_> = left_out.iter().map(|light| light.fixture).collect();
    let mut scenes = looks
        .scenes
        .iter()
        .chain(project.scenes.iter().map(|s| &**s));
    let lasers = scenes.find(|s| s.id == scene && s.settings.folder == LASERS);
    let on_top = on_top && lasers.is_none();
    let shown = lasers.map(|scene| {
        let steps = scene.steps.iter();
        let shown = steps.flat_map(|step| step.look.values.keys().copied());
        shown.collect::<BTreeSet<FixtureId>>()
    });
    let mut below = None;
    if on_top {
        let old = project.scenes.iter().map(|s| s.id);
        let id = hertz_model::next_id(old.chain(looks.scenes.iter().map(|s| s.id)));
        let rig = Rig::new(&project, &everything);
        let mut look = Look::default();
        for light in &rig.lights {
            turn_on(&mut look, light);
        }
        // Without a colour, lights that mix one would stay dark.
        let coloured = rig.coloured();
        let (white, own) = paint([1.0; 3], &coloured);
        for light in &coloured {
            let values = look.values.entry(light.id).or_default();
            values.extend(&white);
            values.extend(own.get(&light.id).into_iter().flatten());
        }
        turn_white(&mut look, &coloured);
        looks.scenes.push(Scene {
            id,
            settings: SceneSettings::new(String::new()),
            steps: vec![Step {
                id: 1,
                timing: StepTiming {
                    name: String::new(),
                    fade: Time::Ms(0.0),
                    wait: Wait::User,
                },
                look,
            }],
        });
        below = Some(id);
    }
    let mut show = Show::new(project);
    show.advance(Duration::ZERO);
    if let Some(shown) = shown {
        left_out.retain(|light| !shown.contains(light));
        // Only in this copy of the show, which has no outputs. The real lasers stay as they are.
        show.apply(Command::SetLasers { on: true })?;
    }
    show.apply(Command::AddLooks { looks, lane: None })?;
    show.apply(Command::SetTempo {
        master: MAIN_MASTER,
        bpm,
    })?;
    for scene in below.into_iter().chain([scene]) {
        show.apply(Command::Go {
            scene,
            step: None,
            on_top: true,
        })?;
    }

    let seconds = BEATS * 60.0 / bpm.max(1.0);
    // Slow tempos would make the preview long to wait for and large to send.
    let count = ((seconds * FRAMES_PER_SECOND as f32).round() as u32).clamp(1, 640);
    let mut preview = Preview {
        frames_per_second: FRAMES_PER_SECOND,
        fixtures: show.project().fixtures.iter().map(|f| f.id).collect(),
        zones: zones(show.project()),
        frames: Vec::with_capacity(count as usize),
    };
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    for frame in 0..count {
        show.advance(Duration::from_secs(1) * frame / FRAMES_PER_SECOND);
        let lights = show.render().fixtures;
        // A smoke machine, for example, has no dimmer and would look like a light that is on.
        let used = |light: &LiveFixture| !left_out.contains(&light.id);
        let whole = lights.iter().map(|light| {
            let level = if used(light) { light.intensity } else { 0.0 };
            let aim = [light.pan, light.tilt].map(|value| value.unwrap_or(0.5));
            (light.colour, level, aim, light.strobe)
        });
        let zones = lights.iter().flat_map(|light| {
            let parts = light.zones.iter();
            parts.map(move |zone| {
                let level = if used(light) { zone.intensity } else { 0.0 };
                (zone.colour, level, [0.5; 2], zone.strobe)
            })
        });
        let bytes = whole.chain(zones).flat_map(|(colour, level, aim, strobe)| {
            let [red, green, blue] = colour.map(|part| byte(part * level));
            let [pan, tilt] = aim.map(byte);
            [red, green, blue, pan, tilt, byte(strobe)]
        });
        preview.frames.push(bytes.collect());
    }
    Ok(preview)
}
