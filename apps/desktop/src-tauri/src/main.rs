#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod control;
mod fixtures;
mod projects;
mod sound;

use hertz_control::Controls;
use hertz_engine::{Command, Engine, Event, Snapshot};
use hertz_model::{DmxOutput, EffectTemplate, Project};
use hertz_output::{ArtNetConfig, ArtNetOutput};
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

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

#[tauri::command]
fn effect_templates() -> Vec<EffectTemplate> {
    hertz_model::effect_templates()
}

#[tauri::command(async)]
fn outputs(app: AppHandle) -> Result<Vec<ArtNetConfig>, String> {
    read_settings(&settings_file(&app, OUTPUTS)?)
}

#[tauri::command(async)]
fn set_outputs(
    app: AppHandle,
    engine: State<Engine>,
    outputs: Vec<ArtNetConfig>,
) -> Result<(), String> {
    start_outputs(&engine, &outputs)?;
    write_settings(&settings_file(&app, OUTPUTS)?, &outputs)
}

const OUTPUTS: &str = "outputs.json";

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
            // Bad settings must not stop Hertz from opening. The output window shows the error.
            let configs = settings_file(app.handle(), OUTPUTS);
            if let Ok(configs) = configs.and_then(|path| read_settings::<Vec<_>>(&path)) {
                let _ = start_outputs(&engine, &configs);
            }
            fixtures::start(app.handle())?;
            app.manage(control::start(app.handle(), engine.clone()));
            projects::start(app.handle(), engine.clone())?;
            sound::start(app.handle(), &engine)?;
            app.manage(engine);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            apply,
            snapshot,
            effect_templates,
            projects::project_status,
            projects::new_project,
            projects::open_project,
            projects::save_project,
            projects::backups,
            projects::restore_backup,
            projects::decline_recovery,
            projects::discard_changes,
            outputs,
            set_outputs,
            fixtures::library_problems,
            fixtures::library_search,
            fixtures::library_profile,
            fixtures::library_import,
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
            sound::import_sound,
            sound::waveform,
            sound::sound_status,
            sound::sound_devices,
            sound::sound_settings,
            sound::set_sound_settings
        ])
        .build(tauri::generate_context!())
        .expect("Hertz could not start")
        .run(|app, event| {
            if let RunEvent::Exit = event {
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
