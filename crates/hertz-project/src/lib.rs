//! `.hertz` files: a zip archive with the whole show inside, so it opens on any computer. Also
//! keeps backups, and unsaved work that a crash would lose.

mod backups;
mod media;
mod upgrade;

pub use backups::{Backup, Backups, Restored};
pub use media::MediaStore;

use hertz_model::{ModelError, Project};
use media::StoreError;
use serde::{de::DeserializeOwned, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use zip::result::ZipError;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const SHOW: &str = "show.json";
/// Audio files are stored in this folder of the archive, named by their ID.
const MEDIA: &str = "media";
/// Stops a damaged or hostile file from filling the memory.
const MAX_JSON_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("Could not read or write the file: {0}")]
    Io(#[from] io::Error),
    #[error("This is not a valid Hertz project: {0}")]
    Zip(#[from] ZipError),
    #[error("The project data is damaged: {0}")]
    Json(#[from] serde_json::Error),
    #[error("This project was saved by a newer version of Hertz. Update Hertz to open it.")]
    TooNew,
    #[error("The project is too large to open.")]
    TooLarge,
    #[error(transparent)]
    Invalid(#[from] ModelError),
    #[error("That backup no longer exists.")]
    NoBackup,
}

#[derive(Debug, PartialEq)]
pub struct Opened {
    pub project: Project,
    /// Names of audio files that are not in the file or are damaged. The rest of the show works.
    pub missing: Vec<String>,
}

/// Saves the show with its audio. A crash while saving cannot damage the previous save.
pub fn save(path: &Path, project: &Project, media: &MediaStore) -> Result<(), ProjectError> {
    write_archive(path, |zip| {
        add_json(zip, SHOW, project)?;
        for file in &project.media {
            // Already reported as missing when the project was opened.
            let Some(source) = media.path(&file.id) else {
                continue;
            };
            let options = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Stored)
                .large_file(file.size >= u64::from(u32::MAX));
            zip.start_file(format!("{MEDIA}/{}", file.id), options)?;
            io::copy(&mut File::open(source)?, zip)?;
        }
        Ok(())
    })
}

/// Opens a show from this or any older version, and unpacks its audio into `media`.
pub fn load(path: &Path, media: &MediaStore) -> Result<Opened, ProjectError> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    let project = read_show(&mut zip)?;
    let missing = unpack_media(&mut zip, &project, media)?;
    Ok(Opened { project, missing })
}

fn read_show(zip: &mut ZipArchive<File>) -> Result<Project, ProjectError> {
    // Upgraded before it is read, because another version may have a different shape.
    let mut show = read_json(zip, SHOW)?;
    upgrade::upgrade(&mut show)?;
    let project: Project = serde_json::from_value(show)?;
    project.validate()?;
    Ok(project)
}

fn unpack_media(
    zip: &mut ZipArchive<File>,
    project: &Project,
    media: &MediaStore,
) -> Result<Vec<String>, ProjectError> {
    let mut missing = Vec::new();
    for file in &project.media {
        if media.path(&file.id).is_some() {
            continue;
        }
        let stored = match zip.by_name(&format!("{MEDIA}/{}", file.id)) {
            Ok(source) => media.store(source, Some(file)),
            Err(ZipError::Io(error)) => Err(error.into()),
            Err(_) => Err(StoreError::Damaged),
        };
        match stored {
            Ok(_) => {}
            Err(StoreError::Damaged) => missing.push(file.name.clone()),
            // A full disk, for example. Opening without the audio would lose it on the next save.
            Err(StoreError::Io(error)) => return Err(error.into()),
        }
    }
    Ok(missing)
}

/// Writes to a temporary file first, so that `path` always holds a complete archive.
fn write_archive(
    path: &Path,
    fill: impl FnOnce(&mut ZipWriter<File>) -> Result<(), ProjectError>,
) -> Result<(), ProjectError> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = Path::new(&temporary);
    let write = || {
        let mut zip = ZipWriter::new(File::create(temporary)?);
        fill(&mut zip)?;
        zip.finish()?.sync_all()?;
        Ok(fs::rename(temporary, path)?)
    };
    let result = write();
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

fn add_json(
    zip: &mut ZipWriter<File>,
    name: &str,
    value: &impl Serialize,
) -> Result<(), ProjectError> {
    zip.start_file(name, SimpleFileOptions::default())?;
    zip.write_all(&serde_json::to_vec_pretty(value)?)?;
    Ok(())
}

fn read_json<T: DeserializeOwned>(
    zip: &mut ZipArchive<File>,
    name: &str,
) -> Result<T, ProjectError> {
    let mut json = Vec::new();
    zip.by_name(name)?
        .take(MAX_JSON_BYTES + 1)
        .read_to_end(&mut json)?;
    if json.len() as u64 > MAX_JSON_BYTES {
        return Err(ProjectError::TooLarge);
    }
    Ok(serde_json::from_slice(&json)?)
}
