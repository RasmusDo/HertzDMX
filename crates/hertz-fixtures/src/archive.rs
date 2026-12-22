//! Reads zip files that may be damaged or hostile.

use std::io::{Read, Seek};
use zip::ZipArchive;

const MAX_FILES: usize = 20_000;
const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

pub struct Archive<R> {
    zip: ZipArchive<R>,
    left: u64,
}

impl<R: Read + Seek> Archive<R> {
    pub fn open(reader: R) -> Result<Self, String> {
        let zip = ZipArchive::new(reader).map_err(|e| e.to_string())?;
        if zip.len() > MAX_FILES {
            return Err("it holds too many files".into());
        }
        Ok(Self {
            zip,
            left: MAX_TOTAL_BYTES,
        })
    }

    pub fn names(&self) -> Vec<String> {
        self.zip
            .file_names()
            .filter_map(|name| Some(name.ok()?.into_owned()))
            .collect()
    }

    /// Reads one file. The limit covers everything read from the archive together.
    pub fn read(&mut self, name: &str) -> Result<Vec<u8>, String> {
        let file = self.zip.by_name(name).map_err(|e| e.to_string())?;
        let mut data = Vec::new();
        file.take(self.left + 1)
            .read_to_end(&mut data)
            .map_err(|e| e.to_string())?;
        self.left = self
            .left
            .checked_sub(data.len() as u64)
            .ok_or("it is too large")?;
        Ok(data)
    }
}
