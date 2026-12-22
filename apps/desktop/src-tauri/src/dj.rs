//! Lets the main tempo follow DJ players.

use crate::{read_settings, settings_file, write_settings};
use hertz_engine::Engine;
use hertz_sync::{Sync, SyncSettings, SyncStatus};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::{AppHandle, Emitter, Manager, State};

const SETTINGS: &str = "dj.json";

pub struct Dj {
    sync: Sync,
    /// The latest one, for a window that opens later.
    status: Arc<Mutex<SyncStatus>>,
}

pub fn start(app: &AppHandle, engine: &Engine) {
    // Damaged settings must not stop Hertz from opening. They leave the sync off.
    let settings = dj_settings(app.clone()).unwrap_or_default();
    let status = Arc::new(Mutex::default());
    let (handle, last) = (app.clone(), status.clone());
    let (sync, clock) = Sync::start(settings, move |status: SyncStatus| {
        *last.lock().unwrap_or_else(PoisonError::into_inner) = status.clone();
        // Nothing is listening while the window loads, so a failed send is fine.
        let _ = handle.emit("dj-changed", status);
    });
    // Only fails when the engine has stopped, which every command reports.
    let _ = engine.set_tempo_source(Box::new(clock));
    app.manage(Dj { sync, status });
}

#[tauri::command(async)]
pub fn dj_status(dj: State<Dj>) -> SyncStatus {
    let status = dj.status.lock();
    status.unwrap_or_else(PoisonError::into_inner).clone()
}

#[tauri::command(async)]
pub fn dj_settings(app: AppHandle) -> Result<SyncSettings, String> {
    read_settings(&settings_file(&app, SETTINGS)?)
}

#[tauri::command(async)]
pub fn set_dj_settings(
    app: AppHandle,
    dj: State<Dj>,
    settings: SyncSettings,
) -> Result<(), String> {
    dj.sync.set_settings(settings.clone());
    write_settings(&settings_file(&app, SETTINGS)?, &settings)
}
