//! Lets the main tempo follow DJ players.

use crate::{read_settings, settings_file, write_settings};
use hertz_engine::Engine;
use hertz_sync::{Sync, SyncSettings, SyncStatus, Track};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};

const SETTINGS: &str = "dj.json";

pub struct Dj {
    sync: Sync,
    /// The latest one, for a window that opens later.
    status: Arc<Mutex<SyncStatus>>,
}

impl Dj {
    fn status(&self) -> SyncStatus {
        let status = self.status.lock();
        status.unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Empty when the track is no longer on a deck.
    fn track(&self, version: u32) -> Option<Arc<Track>> {
        let tracks = self
            .status()
            .decks
            .into_iter()
            .filter_map(|deck| deck.track);
        let mut tracks = tracks.filter(|track| track.version == Some(version));
        tracks.next()?.data
    }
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
    dj.status()
}

/// The beats and phrases of a track, by the version that its deck shows.
#[tauri::command(async)]
pub fn dj_track(dj: State<Dj>, version: u32) -> Option<Track> {
    dj.track(version).as_deref().cloned()
}

/// Red, green, blue and height for each slice, either of the whole track or 150 per second.
#[tauri::command(async)]
pub fn dj_waveform(dj: State<Dj>, version: u32, detail: bool) -> Response {
    let track = dj.track(version).unwrap_or_default();
    let slices = if detail {
        &track.detail
    } else {
        &track.overview
    };
    Response::new(slices.as_flattened().to_vec())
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
