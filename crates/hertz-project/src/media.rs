use crate::ProjectError;
use hertz_model::{MediaFile, MediaId};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// The audio of every project used lately on this computer, as ordinary files to play from. Files
/// are named by their contents, so they never change and are never stored twice.
#[derive(Debug, Clone)]
pub struct MediaStore {
    folder: PathBuf,
}

/// Why a file could not be stored.
pub(crate) enum StoreError {
    /// The file itself is damaged or is not the one that was asked for.
    Damaged,
    Io(io::Error),
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl MediaStore {
    /// The folder is created when the first file arrives.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    /// Copies a file from this computer in, so the show keeps working if the original is moved.
    pub fn import(&self, path: &Path) -> Result<MediaFile, ProjectError> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let (id, size) = self.store(File::open(path)?, None).map_err(|e| match e {
            StoreError::Io(error) => ProjectError::Io(error),
            StoreError::Damaged => ProjectError::Io(io::ErrorKind::InvalidData.into()),
        })?;
        Ok(MediaFile {
            id,
            name: name.into_owned(),
            size,
        })
    }

    /// Where to read a file, or nothing if this computer does not have it.
    pub fn path(&self, id: &MediaId) -> Option<PathBuf> {
        let path = self.folder.join(id.as_str());
        path.is_file().then_some(path)
    }

    /// Copies everything from `source`. With `expected`, anything else is refused.
    pub(crate) fn store(
        &self,
        mut source: impl Read,
        expected: Option<&MediaFile>,
    ) -> Result<(MediaId, u64), StoreError> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        fs::create_dir_all(&self.folder)?;
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let temporary = Temporary(
            self.folder
                .join(format!("{}-{number}.tmp", std::process::id())),
        );
        let mut file = File::create(&temporary.0)?;
        let mut hash = Sha256::new();
        let mut size = 0;
        let mut buffer = vec![0; 256 * 1024];
        loop {
            let length = match source.read(&mut buffer) {
                Ok(0) => break,
                Ok(length) => length,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                // What a zip archive reports when its checksum or compression is wrong.
                Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                    return Err(StoreError::Damaged)
                }
                Err(e) => return Err(e.into()),
            };
            size += length as u64;
            if expected.is_some_and(|expected| size > expected.size) {
                return Err(StoreError::Damaged);
            }
            hash.update(&buffer[..length]);
            file.write_all(&buffer[..length])?;
        }
        let id = MediaId::new(hash.finalize().into());
        if expected.is_some_and(|expected| expected.id != id) {
            return Err(StoreError::Damaged);
        }
        if self.path(&id).is_none() {
            // On disk before it gets its name, so a power cut cannot leave half a file behind.
            file.sync_all()?;
            drop(file);
            fs::rename(&temporary.0, self.folder.join(id.as_str()))?;
        }
        Ok((id, size))
    }

    /// Deletes everything else. Only safe while no Hertz is using the store.
    pub(crate) fn keep_only(&self, used: &BTreeSet<MediaId>) -> io::Result<()> {
        let files = match fs::read_dir(&self.folder) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            files => files?,
        };
        for file in files {
            let file = file?;
            let id = file.file_name().into_string().ok().map(MediaId::try_from);
            if !matches!(id, Some(Ok(id)) if used.contains(&id)) {
                fs::remove_file(file.path())?;
            }
        }
        Ok(())
    }
}

/// Removes the file if it still has its temporary name.
struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
