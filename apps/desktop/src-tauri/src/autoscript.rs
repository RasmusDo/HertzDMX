//! Autoscripting for the window. Looks are made again for every call, because the same choices
//! always give the same ones.

use crate::sound::Sounds;
use hertz_autoscript::{Along, Choices, LeftOut, Made, Preview, Scheme, Script, Song};
use hertz_engine::{Command, Engine, NewLooks};
use hertz_model::{Clip, PaletteId, Project, SceneId, TouchPage};
use serde::Serialize;
use std::collections::BTreeMap;
use tauri::State;

/// What would be added.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    scenes: Vec<Made>,
    groups: usize,
    presets: usize,
    palettes: usize,
    /// The palettes for the color schemes, new or already in the show.
    schemes: Vec<PaletteId>,
    left_out: Vec<LeftOut>,
    /// The looks that were added to the show before.
    in_show: Vec<Made>,
}

#[tauri::command]
pub fn autoscript_schemes() -> Vec<Scheme> {
    hertz_autoscript::schemes()
}

#[tauri::command(async)]
pub fn autoscript_plan(engine: State<Engine>, choices: Choices) -> Result<Plan, String> {
    let project = engine.project()?;
    let script = hertz_autoscript::script(&project, &choices)?;
    Ok(Plan {
        scenes: script.made,
        groups: script.looks.groups.len(),
        presets: script.looks.presets.len(),
        palettes: script.looks.palettes.len(),
        schemes: script.palettes,
        left_out: script.left_out,
        in_show: hertz_autoscript::in_show(&project),
    })
}

#[tauri::command(async)]
pub fn autoscript_preview(
    engine: State<Engine>,
    choices: Choices,
    scene: SceneId,
    bpm: f32,
) -> Result<Preview, String> {
    let project = engine.project()?;
    let script = hertz_autoscript::script(&project, &choices)?;
    let made = script.made.iter().find(|made| made.scene == scene);
    // Looks that are in the show already play without the new ones.
    let looks = made.map_or(NewLooks::default(), |_| script.looks.clone());
    let on_top = made.is_some_and(|made| made.energy.is_none());
    hertz_autoscript::preview(project, looks, scene, on_top, bpm)
}

/// The looks to add, and where they go along the music.
fn place(
    project: &Project,
    sounds: &Sounds,
    choices: &Choices,
    song: &Song,
) -> Result<(NewLooks, Along), String> {
    let Script { looks, made, .. } = if song.in_show {
        let mut made = hertz_autoscript::in_show(project);
        made.retain(|look| look.energy.is_some_and(|e| choices.energies.contains(&e)));
        Script {
            made,
            ..Script::default()
        }
    } else {
        hertz_autoscript::script(project, choices)?
    };
    let timeline = project.timeline(song.timeline);
    let clips = timeline.map_or(&[][..], |timeline| &timeline.clips);
    let mut heard = BTreeMap::new();
    for media in clips.iter().filter_map(Clip::media) {
        if !heard.contains_key(media) {
            heard.insert(media.clone(), sounds.loudness(media)?);
        }
    }
    let along = hertz_autoscript::along(project, &made, choices.seed, song, |media, from, to| {
        heard[media].between(from, to)
    })?;
    Ok((looks, along))
}

/// Listens to the music and chooses looks for it, without changing the show.
#[tauri::command(async)]
pub fn autoscript_song(
    engine: State<Engine>,
    sounds: State<Sounds>,
    choices: Choices,
    song: Song,
) -> Result<Along, String> {
    let (_, along) = place(&engine.project()?, &sounds, &choices, &song)?;
    Ok(along)
}

#[tauri::command(async)]
pub fn autoscript_add(
    engine: State<Engine>,
    sounds: State<Sounds>,
    choices: Choices,
    song: Option<Song>,
    pages: Vec<TouchPage>,
) -> Result<(), String> {
    let project = engine.project()?;
    let (mut looks, lane) = match song {
        None => (hertz_autoscript::script(&project, &choices)?.looks, None),
        Some(song) => {
            let (looks, along) = place(&project, &sounds, &choices, &song)?;
            (looks, Some(along.lane(song.timeline)))
        }
    };
    // The buttons have the numbers of the scenes in the plan, which are the same in every call.
    looks.pages = pages;
    engine.apply(Command::AddLooks { looks, lane })
}
