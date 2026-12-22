//! Autoscripting for the window. Looks are made again for every call, because the same choices
//! always give the same ones.

use hertz_autoscript::{Choices, LeftOut, Made, Preview, Scheme};
use hertz_engine::{Command, Engine};
use hertz_model::SceneId;
use serde::Serialize;
use tauri::State;

/// What would be added.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    scenes: Vec<Made>,
    groups: usize,
    presets: usize,
    palettes: usize,
    left_out: Vec<LeftOut>,
}

#[tauri::command]
pub fn autoscript_schemes() -> Vec<Scheme> {
    hertz_autoscript::schemes()
}

#[tauri::command(async)]
pub fn autoscript_plan(engine: State<Engine>, choices: Choices) -> Result<Plan, String> {
    let script = hertz_autoscript::script(&engine.project()?, &choices)?;
    Ok(Plan {
        scenes: script.made,
        groups: script.looks.groups.len(),
        presets: script.looks.presets.len(),
        palettes: script.looks.palettes.len(),
        left_out: script.left_out,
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
    let made = made.ok_or("The show has changed. Choose the look again.")?;
    let on_top = made.energy.is_none();
    hertz_autoscript::preview(project, script.looks, scene, on_top, bpm)
}

#[tauri::command(async)]
pub fn autoscript_add(engine: State<Engine>, choices: Choices) -> Result<(), String> {
    let script = hertz_autoscript::script(&engine.project()?, &choices)?;
    engine.apply(Command::AddLooks {
        looks: script.looks,
    })
}
