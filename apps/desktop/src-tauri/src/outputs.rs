//! Keeps the DMX outputs of this computer.

use crate::{read_settings, settings_file, write_settings};
use hertz_engine::Engine;
use hertz_output::{Found, NetworkInfo, OutputConfig, Outputs, Uuid};
use tauri::{AppHandle, State};

const SETTINGS: &str = "outputs.json";
/// Identifies this computer to sACN devices.
const SENDER: &str = "sender.json";

pub fn start(app: &AppHandle, engine: &Engine) -> Outputs {
    let outputs = Outputs::new(sender(app));
    // Bad settings must not stop Hertz from opening. The output window shows the error.
    if let Ok(configs) = output_settings(app.clone()) {
        let _ = open(&outputs, engine, &configs);
    }
    outputs
}

/// Turns lasers off, because devices keep the last values they got, and tells sACN devices that
/// Hertz is leaving.
pub fn stop(engine: &Engine) {
    let _ = engine.close_outputs();
}

fn sender(app: &AppHandle) -> Uuid {
    let Ok(path) = settings_file(app, SENDER) else {
        return Uuid::new_v4();
    };
    if let Ok(Some(sender)) = read_settings(&path) {
        return sender;
    }
    let sender = Uuid::new_v4();
    // If this fails, devices see a new sender after a restart, which only delays them a little.
    let _ = write_settings(&path, &sender);
    sender
}

fn open(outputs: &Outputs, engine: &Engine, configs: &[OutputConfig]) -> Result<(), String> {
    engine.set_outputs(outputs.open(configs)?)
}

#[tauri::command(async)]
pub fn output_settings(app: AppHandle) -> Result<Vec<OutputConfig>, String> {
    read_settings(&settings_file(&app, SETTINGS)?)
}

#[tauri::command(async)]
pub fn set_output_settings(
    app: AppHandle,
    engine: State<Engine>,
    outputs: State<Outputs>,
    settings: Vec<OutputConfig>,
) -> Result<(), String> {
    open(&outputs, &engine, &settings)?;
    write_settings(&settings_file(&app, SETTINGS)?, &settings)
}

/// The networks that sACN can be sent to.
#[tauri::command(async)]
pub fn output_networks() -> Result<Vec<NetworkInfo>, String> {
    hertz_output::networks().map_err(|e| format!("The networks could not be listed: {e}"))
}

/// Takes a few seconds and sends no DMX.
#[tauri::command(async)]
pub fn find_devices(outputs: State<Outputs>) -> Result<Found, String> {
    outputs.find_devices()
}
