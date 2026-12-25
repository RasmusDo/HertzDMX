#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agents;
mod autoscript;
mod control;
mod dj;
mod fixtures;
mod microphone;
mod outputs;
mod projects;
mod sound;

use hertz_control::Controls;
use hertz_engine::{Command, Engine, Event, Planned, Snapshot};
use hertz_model::{EffectTemplate, Project};
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::window::Color;
use tauri::{
    AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};

/// The label of the window that shows only the stage. `capabilities/stage.json` names it too.
const STAGE: &str = "stage";

#[tauri::command(async)]
fn apply(engine: State<Engine>, command: Command) -> Result<(), String> {
    engine.apply(command)
}

/// What the window gets after a change.
#[derive(Clone, Serialize)]
struct Update<'a> {
    /// Left out when it is still the same, so that moving a fader stays quick in a large show.
    project: Option<&'a Project>,
    #[serde(flatten)]
    show: &'a Snapshot,
}

impl<'a> Update<'a> {
    fn since(previous: Option<&Snapshot>, show: &'a Snapshot) -> Self {
        let same = previous.is_some_and(|previous| previous.project == show.project);
        let project = (!same).then_some(&show.project);
        Self { project, show }
    }
}

#[tauri::command(async)]
fn snapshot(engine: State<Engine>) -> Result<serde_json::Value, String> {
    let show = engine.snapshot()?;
    serde_json::to_value(Update::since(None, &show)).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn plan(engine: State<Engine>, command: Command) -> Result<Vec<Planned>, String> {
    hertz_engine::plan(engine.project()?, command)
}

#[tauri::command]
fn effect_templates() -> Vec<EffectTemplate> {
    hertz_model::effect_templates()
}

/// Opens the stage view in a window of its own, or brings it to the front. On Windows this may not
/// run on the main thread, because the new window waits for it.
#[tauri::command(async)]
fn open_stage(app: AppHandle) -> Result<(), String> {
    let opened = match app.get_webview_window(STAGE) {
        Some(window) => window
            .unminimize()
            .and_then(|()| window.show())
            .and_then(|()| window.set_focus()),
        None => WebviewWindowBuilder::new(&app, STAGE, WebviewUrl::default())
            .title("Hertz stage view")
            .inner_size(960.0, 620.0)
            .min_inner_size(420.0, 300.0)
            .background_color(Color(8, 9, 10, 255))
            .build()
            .map(|_| ()),
    };
    opened.map_err(|e| format!("The stage view could not open: {e}"))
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
    let mut args = std::env::args_os().skip(1);
    if args.next().is_some_and(|arg| arg == agents::BRIDGE) {
        // The app that started this shows its error output to the user.
        if let Err(error) = hertz_agent::run_bridge(args.next().unwrap_or_default().into()) {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    stay_awake();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let mut previous: Option<Arc<Snapshot>> = None;
            let engine = Engine::start(move |event| {
                // Nothing is listening while the window loads, so a failed send is fine.
                let _ = match event {
                    Event::Changed(snapshot) => {
                        let snapshot: Arc<Snapshot> = snapshot.into();
                        if let Some(controls) = handle.try_state::<Controls>() {
                            controls.show_changed(snapshot.clone());
                        }
                        let update = Update::since(previous.as_deref(), &snapshot);
                        let sent = handle.emit("show-changed", update);
                        previous = Some(snapshot);
                        sent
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
            fixtures::start(app.handle())?;
            app.manage(control::start(app.handle(), engine.clone()));
            projects::start(app.handle(), engine.clone())?;
            sound::start(app.handle(), &engine)?;
            dj::start(app.handle(), &engine);
            microphone::start(app.handle(), &engine);
            agents::start(app.handle(), engine.clone());
            app.manage(engine);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Hertz ends with its main window. A stage view left open would keep it running unseen.
            if window.label() == "main" && matches!(event, WindowEvent::Destroyed) {
                if let Some(stage) = window.get_webview_window(STAGE) {
                    let _ = stage.destroy();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            apply,
            snapshot,
            plan,
            effect_templates,
            open_stage,
            projects::project_status,
            projects::new_project,
            projects::open_project,
            projects::save_project,
            projects::backups,
            projects::restore_backup,
            projects::decline_recovery,
            projects::discard_changes,
            outputs::output_settings,
            outputs::set_output_settings,
            outputs::output_networks,
            outputs::find_devices,
            fixtures::library_problems,
            fixtures::library_search,
            fixtures::library_profile,
            fixtures::library_import,
            fixtures::library_adjust,
            fixtures::library_delete,
            fixtures::share_user,
            fixtures::share_sign_in,
            fixtures::share_sign_out,
            fixtures::share_search,
            fixtures::share_download,
            control::control_status,
            control::control_key,
            control::release_keys,
            control::learn_control,
            control::set_control_layer,
            control::control_settings,
            control::set_control_settings,
            autoscript::autoscript_schemes,
            autoscript::autoscript_plan,
            autoscript::autoscript_preview,
            autoscript::autoscript_song,
            autoscript::autoscript_add,
            sound::import_sound,
            sound::waveform,
            sound::find_tempo,
            sound::sound_status,
            sound::sound_devices,
            sound::sound_settings,
            sound::set_sound_settings,
            dj::dj_status,
            dj::dj_track,
            dj::dj_waveform,
            dj::dj_settings,
            dj::set_dj_settings,
            microphone::microphone_status,
            microphone::microphones,
            microphone::microphone_settings,
            microphone::set_microphone_settings,
            agents::agent_status,
            agents::agent_setup,
            agents::set_agent_settings
        ])
        .build(tauri::generate_context!())
        .expect("Hertz could not start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                outputs::stop(&app.state::<Engine>());
                projects::finish(app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use hertz_engine::Show;

    #[test]
    fn the_project_is_sent_only_when_it_changed() {
        let mut show = Show::default();
        let first = show.snapshot();
        show.apply(Command::SetGrandMaster { value: 0.5 }).unwrap();
        let faded = show.snapshot();
        show.apply(Command::SetPresetFade {
            fade: hertz_model::Time::Ms(700.0),
        })
        .unwrap();
        let edited = show.snapshot();

        let json = |previous, show| serde_json::to_value(Update::since(previous, show)).unwrap();
        assert!(json(None, &first)["project"].is_object());
        let update = json(Some(&first), &faded);
        assert!(update["project"].is_null());
        assert_eq!(update["grandMaster"], 0.5);
        assert!(json(Some(&faded), &edited)["project"].is_object());
    }
}
