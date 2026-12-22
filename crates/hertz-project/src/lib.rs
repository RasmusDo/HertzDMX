//! `.hertz` files: a zip archive with the whole show inside, so it opens on any computer.

use hertz_model::{ModelError, Project, PROJECT_VERSION};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

const SHOW: &str = "show.json";
/// Stops a damaged or hostile file from filling the memory.
const MAX_SHOW_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("Could not read or write the file: {0}")]
    Io(#[from] std::io::Error),
    #[error("This is not a valid Hertz project: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("The project data is damaged: {0}")]
    Json(#[from] serde_json::Error),
    #[error("This project was saved by a newer version of Hertz. Update Hertz to open it.")]
    TooNew,
    #[error("The project is too large to open.")]
    TooLarge,
    #[error(transparent)]
    Invalid(#[from] ModelError),
}

/// Writes to a temporary file first, so a crash cannot damage the previous save.
pub fn save(path: &Path, project: &Project) -> Result<(), ProjectError> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = Path::new(&temporary);
    let result = write(temporary, project).and_then(|()| Ok(fs::rename(temporary, path)?));
    if result.is_err() {
        let _ = fs::remove_file(temporary);
    }
    result
}

fn write(path: &Path, project: &Project) -> Result<(), ProjectError> {
    let mut zip = ZipWriter::new(File::create(path)?);
    zip.start_file(SHOW, SimpleFileOptions::default())?;
    zip.write_all(&serde_json::to_vec_pretty(project)?)?;
    zip.finish()?.sync_all()?;
    Ok(())
}

pub fn load(path: &Path) -> Result<Project, ProjectError> {
    let mut zip = ZipArchive::new(File::open(path)?)?;
    let mut json = Vec::new();
    zip.by_name(SHOW)?
        .take(MAX_SHOW_BYTES + 1)
        .read_to_end(&mut json)?;
    if json.len() as u64 > MAX_SHOW_BYTES {
        return Err(ProjectError::TooLarge);
    }
    // Check the version before the rest, because a newer file may have a different shape.
    let value: serde_json::Value = serde_json::from_slice(&json)?;
    if value["version"].as_u64() > Some(u64::from(PROJECT_VERSION)) {
        return Err(ProjectError::TooNew);
    }
    let project: Project = serde_json::from_value(value)?;
    project.validate()?;
    Ok(project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use hertz_model::Fixture;

    fn project() -> Project {
        Project {
            profiles: hertz_fixtures::builtin(),
            fixtures: vec![Fixture {
                id: 1,
                name: "Vägg 1".into(),
                profile_id: "generic/rgb".into(),
                mode: 0,
                universe: 1,
                address: 10,
                x: 2.0,
                y: 3.5,
                orientation: Default::default(),
                folder: "Väggar".into(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn a_saved_project_loads_unchanged_and_replaces_the_old_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("Show åäö.hertz");
        save(&path, &Project::default()).unwrap();
        save(&path, &project()).unwrap();
        assert_eq!(load(&path).unwrap(), project());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[test]
    fn newer_invalid_and_damaged_files_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("show.hertz");
        let mut newer = project();
        newer.version = PROJECT_VERSION + 1;
        save(&path, &newer).unwrap();
        assert!(matches!(load(&path), Err(ProjectError::TooNew)));

        let mut invalid = project();
        invalid.fixtures[0].address = 511;
        save(&path, &invalid).unwrap();
        assert!(matches!(load(&path), Err(ProjectError::Invalid(_))));

        fs::write(&path, b"not a zip").unwrap();
        assert!(matches!(load(&path), Err(ProjectError::Zip(_))));
    }
}
