#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod control;
mod outputs;

use hertz_control::Controls;
use hertz_engine::{Command, Engine, Event, Snapshot};
use hertz_model::{FixtureProfile, Project};
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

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
fn new_project(engine: State<Engine>, controls: State<Controls>) -> Result<(), String> {
    engine.load(Project::default())?;
    controls.reset();
    Ok(())
}

#[tauri::command(async)]
fn open_project(
    engine: State<Engine>,
    controls: State<Controls>,
    path: PathBuf,
) -> Result<(), String> {
    engine.load(hertz_project::load(&path).map_err(|e| e.to_string())?)?;
    controls.reset();
    Ok(())
}

#[tauri::command(async)]
fn save_project(engine: State<Engine>, path: PathBuf) -> Result<(), String> {
    let project = engine.project()?;
    hertz_project::save(&path, &project).map_err(|e| e.to_string())?;
    engine.mark_saved(project)
}

/// Outputs and MIDI devices belong to this computer, so they stay out of the project file.
fn settings_file(app: &AppHandle, name: &str) -> Result<PathBuf, String> {
    let folder = app.path().app_config_dir().map_err(|e| e.to_string())?;
    Ok(folder.join(name))
}

fn read_settings<T: DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    match fs::read(path) {
        Ok(json) => serde_json::from_slice(&json)
            .map_err(|e| format!("The saved settings are damaged: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(format!("The settings could not be read: {e}")),
    }
}

fn write_settings(path: &Path, settings: &impl Serialize) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    fs::write(path, json).map_err(|e| format!("The settings could not be saved: {e}"))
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
                    Event::Changed(snapshot) => {
                        let snapshot: Arc<Snapshot> = snapshot.into();
                        if let Some(controls) = handle.try_state::<Controls>() {
                            controls.show_changed(snapshot.clone());
                        }
                        handle.emit("show-changed", &*snapshot)
                    }
                    Event::Frame(frame) => {
                        if let Some(controls) = handle.try_state::<Controls>() {
                            controls.live(&frame);
                        }
                        handle.emit("live-frame", frame)
                    }
                };
            });
            app.manage(outputs::start(app.handle(), &engine));
            app.manage(control::start(app.handle(), engine.clone()));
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
            outputs::output_settings,
            outputs::set_output_settings,
            outputs::output_networks,
            control::control_status,
            control::control_key,
            control::release_keys,
            control::learn_control,
            control::set_control_layer,
            control::control_settings,
            control::set_control_settings
        ])
        .build(tauri::generate_context!())
        .expect("Hertz could not start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                outputs::stop(&app.state::<Engine>());
            }
        });
}
