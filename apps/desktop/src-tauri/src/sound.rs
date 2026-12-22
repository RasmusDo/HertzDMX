//! Sound for the timelines: adding files, waveforms and the sound card.

use crate::projects::Projects;
use crate::{read_settings, settings_file, write_settings};
use hertz_audio::{Beat, Loudness, Sound, SoundDevice, SoundSettings, SoundStatus, Waveforms};
use hertz_engine::Engine;
use hertz_model::{MediaFile, MediaId};
use hertz_project::MediaStore;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};

const SETTINGS: &str = "sound.json";
const MISSING: &str = "This sound file is missing.";

/// Everything the commands below need.
pub struct Sounds {
    player: Sound,
    waveforms: Waveforms,
    loudness: Mutex<HashMap<MediaId, Arc<Loudness>>>,
    media: MediaStore,
    /// What the sound card reported last, for a window that opens later.
    status: Arc<Mutex<SoundStatus>>,
}

impl Sounds {
    /// How loud a sound is along its length. The first time takes a few seconds for a long mix.
    pub fn loudness(&self, media: &MediaId) -> Result<Arc<Loudness>, String> {
        let known = || self.loudness.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(loudness) = known().get(media) {
            return Ok(loudness.clone());
        }
        let file = self.media.path(media).ok_or(MISSING)?;
        let loudness = Arc::new(Loudness::of(&file).map_err(|e| e.to_string())?);
        known().insert(media.clone(), loudness.clone());
        Ok(loudness)
    }
}

/// A file that was just added. It joins the project with the first clip that uses it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Added {
    media: MediaFile,
    duration_ms: f64,
}

/// Call this after the projects have started, because they own the sound files.
pub fn start(app: &AppHandle, engine: &Engine) -> Result<(), tauri::Error> {
    let media = app.state::<Projects>().media();
    let waveforms = Waveforms::new(app.path().app_cache_dir()?.join("waveforms"));
    // Damaged settings must not stop Hertz from opening. The sound settings show the error.
    let settings = sound_settings(app.clone()).unwrap_or_default();
    let status = Arc::new(Mutex::default());
    let find = media.clone();
    let (handle, last) = (app.clone(), status.clone());
    let (player, output) = Sound::start(
        settings,
        Arc::new(move |id| find.path(id)),
        move |status: SoundStatus| {
            *last.lock().unwrap_or_else(PoisonError::into_inner) = status.clone();
            // Nothing is listening while the window loads, so a failed send is fine.
            let _ = handle.emit("sound-changed", status);
        },
    );
    // Only fails when the engine has stopped, which every command reports.
    let _ = engine.set_sound(Box::new(output));
    app.manage(Sounds {
        player,
        waveforms,
        loudness: Mutex::default(),
        media,
        status,
    });
    Ok(())
}

fn add(media: &MediaStore, waveforms: &Waveforms, path: &Path) -> Result<Added, String> {
    let file = media.import(path).map_err(|e| e.to_string())?;
    let stored = media.path(&file.id).ok_or(MISSING)?;
    // Reads the whole file, so one that cannot be played is refused here and not during a show.
    let waveform = waveforms
        .get(&file.id, &stored)
        .map_err(|e| e.to_string())?;
    Ok(Added {
        media: file,
        duration_ms: waveform.duration_ms,
    })
}

/// Copies a sound file into Hertz. Takes a few seconds for a long mix.
#[tauri::command(async)]
pub fn import_sound(sounds: State<Sounds>, path: PathBuf) -> Result<Added, String> {
    add(&sounds.media, &sounds.waveforms, &path)
}

/// The lowest and highest point of every slice in turn, one signed byte each. Takes 200, 40 or 5
/// slices per second.
#[tauri::command(async)]
pub fn waveform(
    sounds: State<Sounds>,
    media: MediaId,
    per_second: u32,
) -> Result<Response, String> {
    let file = sounds.media.path(&media).ok_or(MISSING)?;
    let waveform = sounds.waveforms.get(&media, &file);
    let waveform = waveform.map_err(|e| e.to_string())?;
    let peaks = waveform
        .peaks(per_second)
        .ok_or("Waveforms have 200, 40 or 5 slices per second.")?;
    let bytes: Vec<u8> = peaks.iter().flatten().map(|peak| *peak as u8).collect();
    Ok(Response::new(bytes))
}

/// Finds the tempo of a song and its first bar, or nothing when it has no steady beat.
#[tauri::command(async)]
pub fn find_tempo(sounds: State<Sounds>, media: MediaId) -> Result<Option<Beat>, String> {
    let file = sounds.media.path(&media).ok_or(MISSING)?;
    Beat::of(&file).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn sound_status(sounds: State<Sounds>) -> SoundStatus {
    let status = sounds.status.lock();
    status.unwrap_or_else(PoisonError::into_inner).clone()
}

#[tauri::command(async)]
pub fn sound_devices(sounds: State<Sounds>) -> Vec<SoundDevice> {
    sounds.player.devices()
}

#[tauri::command(async)]
pub fn sound_settings(app: AppHandle) -> Result<SoundSettings, String> {
    read_settings(&settings_file(&app, SETTINGS)?)
}

#[tauri::command(async)]
pub fn set_sound_settings(
    app: AppHandle,
    sounds: State<Sounds>,
    settings: SoundSettings,
) -> Result<(), String> {
    sounds.player.set_settings(settings.clone());
    write_settings(&settings_file(&app, SETTINGS)?, &settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_cannot_be_played_is_refused_when_it_is_added() {
        let folder = tempfile::tempdir().unwrap();
        let media = MediaStore::new(folder.path().join("media"));
        let waveforms = Waveforms::new(folder.path().join("waveforms"));
        let data = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../crates/hertz-audio/tests/data/sweep.mp3"
        );
        let added = add(&media, &waveforms, Path::new(data)).unwrap();
        assert_eq!(added.media.name, "sweep.mp3");
        assert!(added.duration_ms > 1000.0);

        let text = folder.path().join("notes.mp3");
        std::fs::write(&text, "not a sound").unwrap();
        let error = add(&media, &waveforms, &text).unwrap_err();
        assert!(error.contains("cannot play"), "{error}");
    }
}
