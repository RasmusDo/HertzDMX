use crate::{
    add_json, read_json, read_show, unpack_media, write_archive, MediaStore, ProjectError, SHOW,
};
use hertz_model::{Look, MediaId, Project};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use zip::ZipArchive;

const INFO: &str = "backup.json";
const PROGRAMMER: &str = "programmer.json";
const EXTENSION: &str = "hertz";
const LOCK: &str = "lock";

/// The newest backups of each show, whenever they were made.
const NEWEST: usize = 30;
const HOUR: u64 = 60 * 60 * 1000;
const DAY: u64 = 24 * HOUR;
/// Older than that, only the last backup of each show stays.
const LONGEST: u64 = 30 * DAY;

/// Copies of shows on this computer. The audio stays in the media store, so a backup is small.
///
/// While the show has unsaved changes, one recovery copy follows them. It is still there at the next
/// start only if Hertz ended without settling the changes.
#[derive(Debug)]
pub struct Backups {
    folder: PathBuf,
    media: MediaStore,
    /// Names this run's recovery copy, so that two running copies of Hertz stay apart.
    session: String,
    /// Locked for as long as this run lasts. The system unlocks it after a crash.
    session_lock: Option<File>,
    /// Shared by every running Hertz. Whoever gets it alone may delete unused audio.
    media_lock: Option<File>,
}

/// One backup, as shown in a list.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    pub id: String,
    /// When it was made, in milliseconds since 1970.
    pub time: u64,
    /// The project file it belongs to. Empty if the show was never saved.
    pub path: Option<PathBuf>,
}

/// A backup that was read back.
#[derive(Debug)]
pub struct Restored {
    pub path: Option<PathBuf>,
    pub project: Project,
    /// Values that were not stored in the show yet. Only recovery copies have them.
    pub programmer: Look,
    /// As in `Opened`.
    pub missing: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Info {
    time: u64,
    path: Option<PathBuf>,
    /// Audio that must not be deleted while this backup exists.
    media: BTreeSet<MediaId>,
}

impl Backups {
    /// Starts a new run. `folder` holds the backups and the media store.
    ///
    /// Problems with the disk show up when a backup is written, because they must not stop Hertz
    /// from opening.
    pub fn start(folder: impl Into<PathBuf>) -> Self {
        let folder = folder.into();
        let session = format!("{}-{}", now(), std::process::id());
        let mut backups = Self {
            media: MediaStore::new(folder.join("media")),
            folder,
            session,
            session_lock: None,
            media_lock: None,
        };
        let _ = fs::create_dir_all(backups.recovery_folder());
        let _ = fs::create_dir_all(backups.history_folder());
        // Waits if another Hertz is tidying up right now, which takes a moment.
        backups.media_lock = File::create(backups.folder.join("media.lock"))
            .ok()
            .filter(|lock| lock.lock_shared().is_ok());
        backups.session_lock = File::create(backups.session_lock_path())
            .ok()
            .filter(|lock| lock.try_lock().is_ok());
        backups
    }

    pub fn media(&self) -> &MediaStore {
        &self.media
    }

    /// Updates the recovery copy with unsaved work.
    pub fn protect(
        &self,
        project: &Project,
        programmer: &Look,
        path: Option<&Path>,
    ) -> Result<(), ProjectError> {
        self.write(&self.recovery_path(), project, programmer, path, now())
    }

    /// Drops the recovery copy, because the work was saved or given up.
    pub fn settle(&self) -> Result<(), ProjectError> {
        remove(&self.recovery_path())
    }

    /// Adds a backup to the list, unless the newest one of this show is the same.
    pub fn keep(&self, project: &Project, path: Option<&Path>) -> Result<(), ProjectError> {
        self.keep_at(project, path, now())
    }

    fn keep_at(
        &self,
        project: &Project,
        path: Option<&Path>,
        time: u64,
    ) -> Result<(), ProjectError> {
        let newest = self.list()?.into_iter().find(|b| b.path.as_deref() == path);
        if let Some(newest) = newest {
            let same = File::open(self.history_path(&newest.id))
                .map_err(ProjectError::from)
                .and_then(|file| read_show(&mut ZipArchive::new(file)?))
                .is_ok_and(|kept| kept == *project);
            if same {
                return Ok(());
            }
        }
        let to = self.free_history_path(time);
        self.write(&to, project, &Look::default(), path, time)?;
        self.prune(time)
    }

    /// Every backup, newest first.
    pub fn list(&self) -> Result<Vec<Backup>, ProjectError> {
        let files = archives(&self.history_folder())?;
        let mut backups: Vec<Backup> = files.iter().filter_map(|path| describe(path)).collect();
        backups.sort_by(|a, b| (b.time, &b.id).cmp(&(a.time, &a.id)));
        Ok(backups)
    }

    pub fn load(&self, id: &str) -> Result<Restored, ProjectError> {
        // Only names from the list, never a path from elsewhere.
        let backup = self.list()?.into_iter().find(|backup| backup.id == id);
        let backup = backup.ok_or(ProjectError::NoBackup)?;
        let mut zip = ZipArchive::new(File::open(self.history_path(id))?)?;
        let project = read_show(&mut zip)?;
        let missing = unpack_media(&mut zip, &project, &self.media)?;
        Ok(Restored {
            path: backup.path,
            project,
            // Most backups have none. Damage here must not cost the rest of the show.
            programmer: read_json(&mut zip, PROGRAMMER).unwrap_or_default(),
            missing,
        })
    }

    /// Moves unsaved work from runs that ended without settling it to the list of backups, and
    /// returns it, newest first.
    pub fn recover(&self) -> Result<Vec<Backup>, ProjectError> {
        let mut found = Vec::new();
        for path in archives(&self.recovery_folder())? {
            let lock = path.with_extension(LOCK);
            if path == self.recovery_path() || is_locked(&lock) {
                continue;
            }
            if let Some(info) = describe(&path) {
                let kept = self.free_history_path(info.time);
                fs::rename(&path, &kept)?;
                found.extend(describe(&kept));
            } else {
                // Damaged, so there is nothing to offer. Kept aside instead of deleted.
                fs::rename(&path, path.with_extension("damaged"))?;
            }
        }
        self.remove_old_locks()?;
        found.sort_by_key(|backup| std::cmp::Reverse(backup.time));
        Ok(found)
    }

    /// Clears up after runs that have ended.
    fn remove_old_locks(&self) -> Result<(), ProjectError> {
        for lock in files(&self.recovery_folder(), LOCK)? {
            if lock != self.session_lock_path() && !is_locked(&lock) {
                // Left behind by a crash during a write.
                remove(&lock.with_extension(format!("{EXTENSION}.tmp")))?;
                remove(&lock)?;
            }
        }
        Ok(())
    }

    /// Ends the run and deletes audio that no backup needs. Project files hold their own audio.
    pub fn finish(&mut self) -> Result<(), ProjectError> {
        if self.session_lock.take().is_some() && !self.recovery_path().exists() {
            remove(&self.session_lock_path())?;
        }
        let Some(lock) = self.media_lock.take() else {
            return Ok(());
        };
        lock.unlock()?;
        match lock.try_lock() {
            Ok(()) => self.tidy_media(),
            Err(TryLockError::WouldBlock) => Ok(()),
            Err(TryLockError::Error(error)) => Err(error.into()),
        }
    }

    fn tidy_media(&self) -> Result<(), ProjectError> {
        let mut backups = archives(&self.history_folder())?;
        backups.extend(archives(&self.recovery_folder())?);
        let mut used = BTreeSet::new();
        for path in backups {
            // An unreadable backup may still need its audio, so nothing is deleted then.
            used.extend(read_info(&path)?.media);
        }
        Ok(self.media.keep_only(&used)?)
    }

    fn write(
        &self,
        to: &Path,
        project: &Project,
        programmer: &Look,
        path: Option<&Path>,
        time: u64,
    ) -> Result<(), ProjectError> {
        if let Some(folder) = to.parent() {
            fs::create_dir_all(folder)?;
        }
        let info = Info {
            time,
            path: path.map(Path::to_owned),
            media: project.media.iter().map(|file| file.id.clone()).collect(),
        };
        write_archive(to, |zip| {
            add_json(zip, INFO, &info)?;
            if !programmer.is_empty() {
                add_json(zip, PROGRAMMER, programmer)?;
            }
            add_json(zip, SHOW, project)
        })
    }

    /// Deletes backups that have too many newer neighbours.
    fn prune(&self, now: u64) -> Result<(), ProjectError> {
        let mut shows: BTreeMap<Option<PathBuf>, Vec<Backup>> = BTreeMap::new();
        for backup in self.list()? {
            shows.entry(backup.path.clone()).or_default().push(backup);
        }
        for backups in shows.into_values() {
            let times: Vec<u64> = backups.iter().map(|backup| backup.time).collect();
            for (backup, keep) in backups.iter().zip(worth_keeping(&times, now)) {
                if !keep {
                    remove(&self.history_path(&backup.id))?;
                }
            }
        }
        Ok(())
    }

    fn history_folder(&self) -> PathBuf {
        self.folder.join("backups")
    }

    fn history_path(&self, id: &str) -> PathBuf {
        self.history_folder().join(id).with_extension(EXTENSION)
    }

    fn free_history_path(&self, time: u64) -> PathBuf {
        (0..)
            .map(|number| self.history_path(&format!("{time}-{number}")))
            .find(|path| !path.exists())
            .expect("some number is free")
    }

    fn recovery_folder(&self) -> PathBuf {
        self.folder.join("recovery")
    }

    fn recovery_path(&self) -> PathBuf {
        let name = format!("{}.{EXTENSION}", self.session);
        self.recovery_folder().join(name)
    }

    fn session_lock_path(&self) -> PathBuf {
        self.recovery_path().with_extension(LOCK)
    }
}

/// Which backups of one show stay, given their times with the newest first: the newest ones, the
/// last of each hour for a day and the last of each day for a month.
fn worth_keeping(times: &[u64], now: u64) -> Vec<bool> {
    let mut previous: Option<u64> = None;
    let decide = |(index, time): (usize, &u64)| {
        let age = now.saturating_sub(*time);
        let last_of = |period: u64| previous.is_none_or(|newer| newer / period != time / period);
        let keep = index == 0
            || age < LONGEST && (index < NEWEST || last_of(DAY) || age < DAY && last_of(HOUR));
        previous = Some(*time);
        keep
    };
    times.iter().enumerate().map(decide).collect()
}

fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or(Duration::ZERO).as_millis() as u64
}

fn archives(folder: &Path) -> io::Result<Vec<PathBuf>> {
    files(folder, EXTENSION)
}

fn files(folder: &Path, extension: &str) -> io::Result<Vec<PathBuf>> {
    let files = match fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        files => files?,
    };
    let paths = files.flatten().map(|file| file.path());
    Ok(paths
        .filter(|path| path.extension().is_some_and(|e| e == extension))
        .collect())
}

fn read_info(path: &Path) -> Result<Info, ProjectError> {
    read_json(&mut ZipArchive::new(File::open(path)?)?, INFO)
}

fn describe(path: &Path) -> Option<Backup> {
    let info = read_info(path).ok()?;
    Some(Backup {
        id: path.file_stem()?.to_str()?.to_owned(),
        time: info.time,
        path: info.path,
    })
}

/// True while the Hertz that made this lock is still running.
fn is_locked(path: &Path) -> bool {
    File::open(path).is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

fn remove(path: &Path) -> Result<(), ProjectError> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hertz_model::{Attribute, Group};

    fn show(name: &str) -> Project {
        Project {
            groups: vec![Group {
                id: 1,
                name: name.into(),
                fixtures: Vec::new(),
                folder: String::new(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn unsaved_work_is_found_only_after_a_run_that_ended_badly() {
        let folder = tempfile::tempdir().unwrap();
        let path = Path::new("Club.hertz");
        let mut crashed = Backups::start(folder.path());
        crashed.session = "crashed".into();
        crashed.session_lock = File::create(crashed.session_lock_path()).ok();
        crashed.session_lock.as_ref().unwrap().try_lock().unwrap();
        let programmer = Look {
            values: [(1, [(Attribute::Red, 0.3)].into())].into(),
            ..Default::default()
        };
        let empty = Look::default();
        crashed.protect(&show("1"), &empty, Some(path)).unwrap();
        crashed
            .protect(&show("2"), &programmer, Some(path))
            .unwrap();

        // Another Hertz starts while the first one is still running.
        let mut other = Backups::start(folder.path());
        other.session = "other".into();
        assert_eq!(other.recover().unwrap(), []);

        drop(crashed);
        let found = other.recover().unwrap();
        assert_eq!(found.len(), 1);
        let restored = other.load(&found[0].id).unwrap();
        assert_eq!(restored.path.as_deref(), Some(path));
        assert_eq!(restored.project, show("2"));
        assert_eq!(restored.programmer, programmer);

        // Offered once, and still in the list afterwards.
        assert_eq!(other.recover().unwrap(), []);
        assert_eq!(other.list().unwrap(), found);

        other.protect(&show("saved"), &empty, None).unwrap();
        other.settle().unwrap();
        other.finish().unwrap();
        drop(other);
        assert_eq!(Backups::start(folder.path()).recover().unwrap(), []);
    }

    #[test]
    fn a_damaged_recovery_copy_does_not_get_in_the_way() {
        let folder = tempfile::tempdir().unwrap();
        let backups = Backups::start(folder.path());
        let recovery = folder.path().join("recovery");
        fs::write(recovery.join("1.hertz"), b"half a fi").unwrap();
        fs::write(recovery.join("1.lock"), b"").unwrap();
        fs::write(recovery.join("1.hertz.tmp"), b"").unwrap();
        assert_eq!(backups.recover().unwrap(), []);
        assert!(recovery.join("1.damaged").exists());
        assert!(!recovery.join("1.lock").exists() && !recovery.join("1.hertz.tmp").exists());
        assert!(backups.session_lock_path().exists());
    }

    #[test]
    fn equal_backups_are_kept_once_and_shows_stay_apart() {
        let folder = tempfile::tempdir().unwrap();
        let backups = Backups::start(folder.path());
        let (a, b) = (Some(Path::new("A.hertz")), Some(Path::new("B.hertz")));
        backups.keep_at(&show("one"), a, 1000).unwrap();
        backups.keep_at(&show("one"), a, 2000).unwrap();
        backups.keep_at(&show("one"), b, 2000).unwrap();
        backups.keep_at(&show("two"), a, 3000).unwrap();
        backups.keep_at(&show("one"), a, 4000).unwrap();
        let list = backups.list().unwrap();
        let times: Vec<_> = list.iter().map(|b| (b.path.as_deref(), b.time)).collect();
        assert_eq!(times, [(a, 4000), (a, 3000), (b, 2000), (a, 1000)]);
        assert!(matches!(
            backups.load("../recovery/1"),
            Err(ProjectError::NoBackup)
        ));
    }

    #[test]
    fn old_backups_thin_out_but_the_last_one_stays() {
        const MINUTE: u64 = 60 * 1000;
        let now = 1000 * DAY;
        // One every ten minutes for 40 days.
        let times: Vec<u64> = (0..40 * 144).map(|n| now - n * 10 * MINUTE).collect();
        let kept: Vec<u64> = times
            .iter()
            .zip(worth_keeping(&times, now))
            .filter_map(|(time, keep)| keep.then_some((now - time) / MINUTE))
            .collect();
        assert!((0..30).all(|n| kept.contains(&(n * 10))));
        // The newest 30 cover five hours. Then 19 hours and 29 days have one each.
        assert_eq!(kept.len(), 30 + 19 + 29);
        assert_eq!(worth_keeping(&[now - 90 * DAY], now), [true]);
        let old = [now - 90 * DAY, now - 91 * DAY];
        assert_eq!(worth_keeping(&old, now), [true, false]);
        // A clock that was wrong for a while must not delete anything new.
        assert_eq!(worth_keeping(&[now + DAY, now], now), [true, true]);
    }

    #[test]
    fn audio_is_deleted_only_when_nothing_needs_it() {
        let folder = tempfile::tempdir().unwrap();
        let mut backups = Backups::start(folder.path());
        let add = |name: &str| {
            let path = folder.path().join(name);
            fs::write(&path, name).unwrap();
            backups.media().import(&path).unwrap()
        };
        let (used, unused) = (add("used.mp3"), add("unused.mp3"));
        let project = Project {
            media: vec![used.clone()],
            ..Default::default()
        };
        backups.keep(&project, None).unwrap();

        // Another Hertz may be using the other file.
        let mut other = Backups::start(folder.path());
        backups.finish().unwrap();
        assert!(backups.media().path(&unused.id).is_some());
        other.finish().unwrap();
        assert!(backups.media().path(&unused.id).is_none());
        assert!(backups.media().path(&used.id).is_some());
    }
}
