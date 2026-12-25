//! Lets the tempo and the lights follow the music that a microphone hears.

use crate::{read_settings, settings_file, write_settings};
use hertz_audio::{Microphone, MicrophoneDevice, MicrophoneSettings, MicrophoneStatus};
use hertz_autoscript::sound_rig;
use hertz_engine::Engine;
use std::sync::{Arc, Mutex, PoisonError};
use tauri::{AppHandle, Emitter, Manager, State};

const SETTINGS: &str = "microphone.json";

pub struct Ears {
    microphone: Microphone,
    /// The latest one, for a window that opens later.
    status: Arc<Mutex<MicrophoneStatus>>,
}

pub fn start(app: &AppHandle, engine: &Engine) {
    // Damaged settings must not stop Hertz from opening. The dialog shows the error.
    let settings = microphone_settings(app.clone()).unwrap_or_default();
    let status = Arc::new(Mutex::default());
    let (handle, last) = (app.clone(), status.clone());
    let (microphone, hearing) = Microphone::start(settings, move |status: MicrophoneStatus| {
        *last.lock().unwrap_or_else(PoisonError::into_inner) = status.clone();
        // Nothing is listening while the window loads, so a failed send is fine.
        let _ = handle.emit("microphone-changed", status);
    });
    // Only fails when the engine has stopped, which every command reports.
    let _ = engine.set_listener(Box::new(hearing), sound_rig);
    app.manage(Ears { microphone, status });
}

#[tauri::command(async)]
pub fn microphone_status(ears: State<Ears>) -> MicrophoneStatus {
    let status = ears.status.lock();
    status.unwrap_or_else(PoisonError::into_inner).clone()
}

#[tauri::command(async)]
pub fn microphones(ears: State<Ears>) -> Vec<MicrophoneDevice> {
    ears.microphone.devices()
}

#[tauri::command(async)]
pub fn microphone_settings(app: AppHandle) -> Result<MicrophoneSettings, String> {
    read_settings(&settings_file(&app, SETTINGS)?)
}

#[tauri::command(async)]
pub fn set_microphone_settings(
    app: AppHandle,
    ears: State<Ears>,
    settings: MicrophoneSettings,
) -> Result<(), String> {
    ears.microphone.set_settings(settings.clone());
    write_settings(&settings_file(&app, SETTINGS)?, &settings)
}
