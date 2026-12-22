//! Connects MIDI controllers and the keyboard to the engine and the window.

use crate::{read_settings, settings_file, write_settings};
use hertz_control::{ControlSettings, ControlStatus, Controls, SystemMidi};
use hertz_engine::Engine;
use hertz_model::LayerId;
use tauri::{AppHandle, Emitter, State};

const SETTINGS: &str = "midi.json";

pub fn start(app: &AppHandle, engine: Engine) -> Controls {
    // Damaged settings must not stop Hertz from opening. The mapping window shows the error.
    let settings = control_settings(app.clone()).unwrap_or_default();
    let handle = app.clone();
    Controls::start(engine, SystemMidi::default, settings, move |status| {
        // Nothing is listening while the window loads, so a failed send is fine.
        let _ = handle.emit("control-changed", status);
    })
}

#[tauri::command(async)]
pub fn control_status(controls: State<Controls>) -> Result<ControlStatus, String> {
    controls.status()
}

#[tauri::command]
pub fn control_key(controls: State<Controls>, code: String, pressed: bool) {
    controls.key(code, pressed);
}

#[tauri::command]
pub fn release_keys(controls: State<Controls>) {
    controls.release_keys();
}

#[tauri::command]
pub fn learn_control(controls: State<Controls>, on: bool) {
    controls.learn(on);
}

#[tauri::command]
pub fn set_control_layer(controls: State<Controls>, layer: LayerId, on: bool) {
    controls.set_layer(layer, on);
}

#[tauri::command(async)]
pub fn control_settings(app: AppHandle) -> Result<ControlSettings, String> {
    read_settings(&settings_file(&app, SETTINGS)?)
}

#[tauri::command(async)]
pub fn set_control_settings(
    app: AppHandle,
    controls: State<Controls>,
    settings: ControlSettings,
) -> Result<(), String> {
    controls.set_settings(settings.clone());
    write_settings(&settings_file(&app, SETTINGS)?, &settings)
}
