//! Opening and saving projects, automatic backups, and unsaved work after a crash.

use hertz_control::Controls;
use hertz_engine::{Engine, Snapshot};
use hertz_model::{Look, Project};
use hertz_project::{Backup, Backups, MediaStore, ProjectError, Restored};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

/// The most work a crash can cost.
const PROTECT_EVERY: Duration = Duration::from_secs(10);
/// How often work in progress joins the list of backups. Saving also adds one.
const KEEP_EVERY: Duration = Duration::from_secs(10 * 60);

pub struct Projects {
    engine: Engine,
    /// Held for a whole open or save, so that a backup never mixes two projects.
    files: Mutex<Files>,
}

struct Files {
    backups: Backups,
    path: Option<PathBuf>,
    /// Unsaved work of an earlier run, until the user has decided about it.
    recovered: Option<Backup>,
    /// What the recovery copy holds.
    protected: Option<(Project, Look)>,
    last_kept: Instant,
    /// When an agent last changed the show, for a backup from before it starts again.
    agent_edit: Option<Instant>,
    /// The user chose to close Hertz without saving.
    discarded: bool,
}

/// What the window needs to know when it opens or reloads.
#[derive(Debug, Serialize)]
pub struct ProjectStatus {
    path: Option<PathBuf>,
    recovered: Option<Backup>,
}

impl Projects {
    fn new(engine: Engine, backups: Backups) -> Self {
        let recovered = backups.recover().unwrap_or_default().into_iter().next();
        Self {
            engine,
            files: Mutex::new(Files {
                backups,
                path: None,
                recovered,
                protected: None,
                last_kept: Instant::now(),
                agent_edit: None,
                discarded: false,
            }),
        }
    }

    fn files(&self) -> MutexGuard<'_, Files> {
        self.files.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The sound files of every project on this computer.
    pub fn media(&self) -> MediaStore {
        self.files().backups.media().clone()
    }

    fn status(&self) -> ProjectStatus {
        let files = self.files();
        ProjectStatus {
            path: files.path.clone(),
            recovered: files.recovered.clone(),
        }
    }

    fn new_project(&self) -> Result<(), String> {
        let mut files = self.files();
        files.leave(&self.engine.snapshot()?);
        files.path = None;
        self.engine.load(Project::default())
    }

    /// Returns the names of audio files that are missing.
    fn open(&self, path: PathBuf) -> Result<Vec<String>, String> {
        let mut files = self.files();
        let opened = hertz_project::load(&path, files.backups.media()).map_err(text)?;
        files.leave(&self.engine.snapshot()?);
        // The file may come from another computer, so this one has no backup of it yet.
        let _ = files.backups.keep(&opened.project, Some(&path));
        files.path = Some(path);
        self.engine.load(opened.project)?;
        Ok(opened.missing)
    }

    fn save(&self, path: PathBuf) -> Result<(), String> {
        let mut files = self.files();
        let project = self.engine.project()?;
        hertz_project::save(&path, &project, files.backups.media()).map_err(text)?;
        self.engine.mark_saved(project.clone())?;
        // The project itself is safe now. A backup that fails is reported by the next `protect`.
        let _ = files.backups.keep(&project, Some(&path));
        files.settle();
        files.path = Some(path);
        Ok(())
    }

    /// Opens a backup as unsaved changes to the project it belongs to, so that nothing on disk
    /// changes until the user saves. Returns the names of audio files that are missing.
    fn restore(&self, id: &str) -> Result<Vec<String>, String> {
        let mut files = self.files();
        let mut restored = files.backups.load(id).map_err(text)?;
        // If the project file is gone or cannot be read, saving asks for a new place.
        let saved = restored.path.take().and_then(|path| {
            let saved = hertz_project::load(&path, files.backups.media()).ok()?;
            Some((path, saved.project))
        });
        if !restored.missing.is_empty() && saved.is_some() {
            // Opening the project file may have brought the audio back.
            restored = files.backups.load(id).map_err(text)?;
        }
        let Restored {
            project,
            programmer,
            missing,
            ..
        } = restored;
        files.leave(&self.engine.snapshot()?);
        files.recovered = None;
        let (path, saved) = saved.unzip();
        files.path = path;
        self.engine
            .restore(project, programmer, saved.unwrap_or_default())?;
        // Safe again before the next crash.
        let _ = files.protect(&self.engine.snapshot()?);
        Ok(missing)
    }

    /// The name of the open project, without the ending of its file.
    pub fn name(&self) -> String {
        let files = self.files();
        let name = files.path.as_deref().and_then(Path::file_stem);
        name.map_or("Untitled".into(), |name| name.to_string_lossy().into())
    }

    /// Adds a backup when an agent starts to change the show, because undo only goes back so far.
    pub fn keep_for_agent(&self, project: &Project) {
        let mut files = self.files();
        let working = files.agent_edit.is_some_and(|t| t.elapsed() < KEEP_EVERY);
        if !working {
            // Undo is still there when the disk is full.
            let _ = files.backups.keep(project, files.path.as_deref());
        }
        files.agent_edit = Some(Instant::now());
    }

    /// Runs every few seconds.
    fn back_up(&self) -> Result<(), String> {
        let mut files = self.files();
        files.protect(&self.engine.snapshot()?).map_err(text)
    }

    fn finish(&self) {
        let mut files = self.files();
        if let Ok(show) = self.engine.snapshot() {
            if show.unsaved && !files.discarded {
                // Closed without a question, as when the computer shuts down. The next start offers
                // the changes. Values in the programmer alone are not worth asking about.
                let _ = files.protect(&show);
            } else {
                files.leave(&show);
            }
        }
        let _ = files.backups.finish();
    }
}

impl Files {
    fn protect(&mut self, show: &Snapshot) -> Result<(), ProjectError> {
        let programmer = programmer(show);
        if !show.unsaved && programmer.is_empty() {
            self.settle();
            return Ok(());
        }
        let work = (show.project.clone(), programmer);
        if self.protected.as_ref() == Some(&work) {
            return Ok(());
        }
        let path = self.path.as_deref();
        self.backups.protect(&work.0, &work.1, path)?;
        if show.unsaved && self.last_kept.elapsed() >= KEEP_EVERY {
            self.backups.keep(&show.project, path)?;
            self.last_kept = Instant::now();
        }
        self.protected = Some(work);
        Ok(())
    }

    /// Before the show is replaced or closed. Changes that the user gives up stay in the list of
    /// backups, in case that was a mistake.
    fn leave(&mut self, show: &Snapshot) {
        if show.unsaved {
            let path: Option<&Path> = self.path.as_deref();
            let _ = self.backups.keep(&show.project, path);
        }
        self.settle();
    }

    fn settle(&mut self) {
        let _ = self.backups.settle();
        self.protected = None;
        self.last_kept = Instant::now();
        self.agent_edit = None;
    }
}

/// Values set by hand that no scene or preset holds yet.
fn programmer(show: &Snapshot) -> Look {
    Look {
        values: show.programmer.clone(),
        presets: show.programmer_presets.clone(),
        effects: show.programmer_effects.clone(),
    }
}

fn text(error: ProjectError) -> String {
    error.to_string()
}

pub fn start(app: &AppHandle, engine: Engine) -> Result<(), tauri::Error> {
    let backups = Backups::start(app.path().app_local_data_dir()?);
    app.manage(Projects::new(engine, backups));
    let app = app.clone();
    std::thread::spawn(move || {
        let mut failed = false;
        loop {
            std::thread::sleep(PROTECT_EVERY);
            let result = app.state::<Projects>().back_up();
            // Reported once, not every few seconds.
            if let (Err(error), false) = (&result, failed) {
                let _ = app.emit("backup-failed", error);
            }
            failed = result.is_err();
        }
    });
    Ok(())
}

/// Call when Hertz closes in the normal way.
pub fn finish(app: &AppHandle) {
    app.state::<Projects>().finish();
}

#[tauri::command(async)]
pub fn project_status(projects: State<Projects>) -> ProjectStatus {
    projects.status()
}

#[tauri::command(async)]
pub fn new_project(projects: State<Projects>, controls: State<Controls>) -> Result<(), String> {
    projects.new_project()?;
    controls.reset();
    Ok(())
}

#[tauri::command(async)]
pub fn open_project(
    projects: State<Projects>,
    controls: State<Controls>,
    path: PathBuf,
) -> Result<Vec<String>, String> {
    let missing = projects.open(path)?;
    controls.reset();
    Ok(missing)
}

#[tauri::command(async)]
pub fn save_project(projects: State<Projects>, path: PathBuf) -> Result<(), String> {
    projects.save(path)
}

/// Newest first.
#[tauri::command(async)]
pub fn backups(projects: State<Projects>) -> Result<Vec<Backup>, String> {
    projects.files().backups.list().map_err(text)
}

#[tauri::command(async)]
pub fn restore_backup(
    projects: State<Projects>,
    controls: State<Controls>,
    id: String,
) -> Result<Vec<String>, String> {
    let missing = projects.restore(&id)?;
    controls.reset();
    Ok(missing)
}

/// The unsaved work stays in the list of backups.
#[tauri::command(async)]
pub fn decline_recovery(projects: State<Projects>) {
    projects.files().recovered = None;
}

/// The user agreed to close Hertz without saving.
#[tauri::command(async)]
pub fn discard_changes(projects: State<Projects>) {
    projects.files().discarded = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use hertz_engine::Command;
    use hertz_model::Group;
    use tempfile::{tempdir, TempDir};

    fn run(folder: &TempDir) -> Projects {
        let backups = Backups::start(folder.path().join("data"));
        Projects::new(Engine::start(|_| {}), backups)
    }

    fn add_group(projects: &Projects, name: &str) {
        let group = Group {
            id: 0,
            name: name.into(),
            fixtures: Vec::new(),
            folder: String::new(),
        };
        projects.engine.apply(Command::SaveGroup { group }).unwrap();
    }

    fn groups(projects: &Projects) -> Vec<String> {
        let project = projects.engine.project().unwrap();
        project.groups.into_iter().map(|group| group.name).collect()
    }

    fn unsaved(projects: &Projects) -> bool {
        projects.engine.snapshot().unwrap().unsaved
    }

    #[test]
    fn an_agent_starts_with_a_backup() {
        let folder = tempdir().unwrap();
        let projects = run(&folder);
        assert_eq!(projects.name(), "Untitled");
        for name in ["user", "agent", "agent again"] {
            add_group(&projects, name);
            projects.keep_for_agent(&projects.engine.project().unwrap());
        }
        let backups = projects.files().backups.list().unwrap();
        assert_eq!(backups.len(), 1);
        projects.restore(&backups[0].id).unwrap();
        assert_eq!(groups(&projects), ["user"]);
    }

    #[test]
    fn unsaved_work_comes_back_after_a_crash_without_touching_the_file() {
        let folder = tempdir().unwrap();
        let path = folder.path().join("Club.hertz");
        let first = run(&folder);
        add_group(&first, "saved");
        first.save(path.clone()).unwrap();
        add_group(&first, "unsaved");
        first.back_up().unwrap();
        // Dropped without `finish`, which is what a crash looks like from outside.
        drop(first);

        let second = run(&folder);
        let recovered = second.status().recovered.unwrap();
        assert_eq!(second.restore(&recovered.id).unwrap(), [""; 0]);
        assert_eq!(groups(&second), ["saved", "unsaved"]);
        assert_eq!(second.status().path, Some(path.clone()));
        assert!(second.status().recovered.is_none() && unsaved(&second));

        // A second crash right away loses nothing either.
        drop(second);
        let third = run(&folder);
        let recovered = third.status().recovered.unwrap();
        third.open(path.clone()).unwrap();
        assert_eq!(groups(&third), ["saved"]);
        third.restore(&recovered.id).unwrap();
        third.save(path.clone()).unwrap();
        assert!(!unsaved(&third));
        third.finish();
        drop(third);

        let fourth = run(&folder);
        assert!(fourth.status().recovered.is_none());
        fourth.open(path).unwrap();
        assert_eq!(groups(&fourth), ["saved", "unsaved"]);
    }

    #[test]
    fn work_that_was_not_stored_comes_back_after_a_crash_but_not_after_closing() {
        let folder = tempdir().unwrap();
        let first = run(&folder);
        let kind = hertz_model::effect_templates()[0].kind.clone();
        let effect = serde_json::from_value(serde_json::json!({ "kind": kind })).unwrap();
        let command = Command::SaveEffect {
            effect,
            step: None,
            replace: false,
            gesture: None,
        };
        first.engine.apply(command).unwrap();
        first.save(folder.path().join("Club.hertz")).unwrap();
        first.back_up().unwrap();
        let before = first.engine.snapshot().unwrap();
        assert!(!before.unsaved && !programmer(&before).is_empty());
        drop(first);

        let second = run(&folder);
        let recovered = second.status().recovered.unwrap();
        second.restore(&recovered.id).unwrap();
        let after = second.engine.snapshot().unwrap();
        assert_eq!(programmer(&after), programmer(&before));
        assert!(!after.unsaved);
        second.back_up().unwrap();
        second.finish();
        drop(second);
        assert!(run(&folder).status().recovered.is_none());
    }

    #[test]
    fn only_changes_the_user_did_not_discard_are_offered_after_closing() {
        let folder = tempdir().unwrap();
        let first = run(&folder);
        add_group(&first, "discarded");
        first.back_up().unwrap();
        first.files().discarded = true;
        first.finish();
        drop(first);

        let second = run(&folder);
        assert!(second.status().recovered.is_none());
        assert_eq!(second.files().backups.list().unwrap().len(), 1);
        add_group(&second, "forgotten");
        second.finish();
        drop(second);

        let third = run(&folder);
        let recovered = third.status().recovered.unwrap();
        third.restore(&recovered.id).unwrap();
        assert_eq!(groups(&third), ["forgotten"]);
    }

    #[test]
    fn a_file_that_cannot_be_opened_leaves_the_show_alone() {
        let folder = tempdir().unwrap();
        let projects = run(&folder);
        add_group(&projects, "current");
        let path = folder.path().join("broken.hertz");
        std::fs::write(&path, "nonsense").unwrap();
        assert!(projects.open(path).is_err());
        assert_eq!(groups(&projects), ["current"]);
        assert!(projects.status().path.is_none() && unsaved(&projects));

        projects.new_project().unwrap();
        assert!(!unsaved(&projects));
        let kept = projects.files().backups.list().unwrap();
        projects.restore(&kept[0].id).unwrap();
        assert_eq!(groups(&projects), ["current"]);
    }
}
