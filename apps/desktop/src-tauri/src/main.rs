#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use hertz_engine::{Command, Engine, Event, Snapshot};
use hertz_model::{DmxOutput, FixtureProfile, Project};
use hertz_output::{ArtNetConfig, ArtNetOutput};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command(async)]
fn apply(engine: State<Engine>, command: Command) -> Result<(), String> {
    engine.apply(command)
}

#[tauri::command(async)]
fn snapshot(engine: State<Engine>) -> Result<Snapshot, String> {
    engine.snapshot()
}

#[tauri::command]
fn fixture_library() -> Vec<FixtureProfile> {
    hertz_fixtures::builtin()
}

#[tauri::command(async)]
fn new_project(engine: State<Engine>) -> Result<(), String> {
    engine.load(Project::default())
}

#[tauri::command(async)]
fn open_project(engine: State<Engine>, path: PathBuf) -> Result<(), String> {
    engine.load(hertz_project::load(&path).map_err(|e| e.to_string())?)
}

#[tauri::command(async)]
fn save_project(engine: State<Engine>, path: PathBuf) -> Result<(), String> {
    let project = engine.project()?;
    hertz_project::save(&path, &project).map_err(|e| e.to_string())?;
    engine.mark_saved(project)
}

#[tauri::command(async)]
fn outputs(app: AppHandle) -> Result<Vec<ArtNetConfig>, String> {
    read_outputs(&outputs_file(&app)?)
}

#[tauri::command(async)]
fn set_outputs(
    app: AppHandle,
    engine: State<Engine>,
    outputs: Vec<ArtNetConfig>,
) -> Result<(), String> {
    start_outputs(&engine, &outputs)?;
    let path = outputs_file(&app)?;
    let json = serde_json::to_vec_pretty(&outputs).map_err(|e| e.to_string())?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    fs::write(path, json).map_err(|e| format!("The output settings could not be saved: {e}"))
}

/// Output settings belong to this computer, so they stay out of the project file.
fn outputs_file(app: &AppHandle) -> Result<PathBuf, String> {
    let folder = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(folder.join("outputs.json"))
}

fn read_outputs(path: &Path) -> Result<Vec<ArtNetConfig>, String> {
    match fs::read(path) {
        Ok(json) => serde_json::from_slice(&json)
            .map_err(|e| format!("The saved output settings are damaged: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(format!("The output settings could not be read: {e}")),
    }
}

fn start_outputs(engine: &Engine, configs: &[ArtNetConfig]) -> Result<(), String> {
    let mut outputs: Vec<Box<dyn DmxOutput>> = Vec::new();
    for config in configs {
        config.validate()?;
        if config.enabled {
            let output = ArtNetOutput::open(config.clone())
                .map_err(|e| format!("Art-Net could not start: {e}"))?;
            outputs.push(Box::new(output));
        }
    }
    engine.set_outputs(outputs)
}

/// macOS slows down apps in the background and lets an idle computer sleep. Neither may happen
/// while Hertz controls lights.
#[cfg(target_os = "macos")]
fn stay_awake() {
    use objc2_foundation::{ns_string, NSActivityOptions, NSProcessInfo};
    let activity = NSProcessInfo::processInfo().beginActivityWithOptions_reason(
        NSActivityOptions::UserInitiated | NSActivityOptions::LatencyCritical,
        ns_string!("Controlling lights"),
    );
    // The activity ends when it is released, so it is kept until Hertz closes.
    std::mem::forget(activity);
}

#[cfg(not(target_os = "macos"))]
fn stay_awake() {}

fn main() {
    stay_awake();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let engine = Engine::start(move |event| {
                // Nothing is listening while the window loads, so a failed send is fine.
                let _ = match event {
                    Event::Changed(snapshot) => handle.emit("show-changed", snapshot),
                    Event::Frame(frame) => handle.emit("live-frame", frame),
                };
            });
            // Bad settings must not stop Hertz from opening. The output window shows the error.
            if let Ok(configs) = outputs_file(app.handle()).and_then(|path| read_outputs(&path)) {
                let _ = start_outputs(&engine, &configs);
            }
            app.manage(engine);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            apply,
            snapshot,
            fixture_library,
            new_project,
            open_project,
            save_project,
            outputs,
            set_outputs
        ])
        .run(tauri::generate_context!())
        .expect("Hertz could not start");
}
