//! Lets AI agents in, and tells the window what they do.

use crate::fixtures::Fixtures;
use crate::projects::Projects;
use crate::{settings_file, write_settings};
use hertz_agent::{Agents, Host, Settings};
use hertz_engine::Engine;
use hertz_fixtures::Summary;
use hertz_model::{FixtureProfile, Project};
use serde::Serialize;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

const SETTINGS: &str = "agents.json";
/// Starts Hertz without a window, to pass on the calls of an app. The settings file comes after it.
pub const BRIDGE: &str = "--mcp";
const REMEMBERED: usize = 50;

/// One change to the show.
#[derive(Debug, Clone, Serialize)]
pub struct Done {
    /// Milliseconds since 1970.
    time: u64,
    /// Not every app says its name.
    agent: Option<String>,
    what: String,
}

/// Sent as "agents-changed".
#[derive(Debug, Clone, Default, Serialize)]
pub struct Status {
    on: bool,
    error: Option<String>,
    /// The newest first.
    done: VecDeque<Done>,
}

/// What the dialog shows, for connecting an app.
#[derive(Serialize)]
pub struct Setup {
    settings: Settings,
    program: PathBuf,
    args: [String; 2],
}

struct Desktop {
    app: AppHandle,
    status: Arc<Mutex<Status>>,
}

pub struct Door {
    agents: Agents,
    status: Arc<Mutex<Status>>,
}

fn lock(status: &Mutex<Status>) -> MutexGuard<'_, Status> {
    status.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Host for Desktop {
    fn search(&self, query: &str, limit: usize) -> Vec<Summary> {
        self.app.state::<Fixtures>().search(query, limit)
    }

    fn profile(&self, id: &str) -> Result<FixtureProfile, String> {
        self.app.state::<Fixtures>().profile(id)
    }

    fn project_name(&self) -> String {
        self.app.state::<Projects>().name()
    }

    fn back_up(&self, project: &Project) {
        self.app.state::<Projects>().keep_for_agent(project);
    }

    fn edited(&self, agent: Option<&str>, what: &str) {
        let time = SystemTime::now().duration_since(UNIX_EPOCH);
        let mut status = lock(&self.status);
        status.done.push_front(Done {
            time: time.unwrap_or_default().as_millis() as u64,
            agent: agent.map(str::to_owned),
            what: what.into(),
        });
        status.done.truncate(REMEMBERED);
        let _ = self.app.emit("agents-changed", &*status);
    }
}

impl Door {
    fn set(&self, app: &AppHandle, settings: Settings) {
        let on = settings.on;
        let result = self.agents.set(settings);
        let mut status = lock(&self.status);
        status.on = on && result.is_ok();
        status.error = result.err();
        // Nothing is listening while the window loads, so a failed send is fine.
        let _ = app.emit("agents-changed", &*status);
    }
}

/// The key has to stay the same, because the apps of the user have it.
fn read(path: &Path) -> Result<Settings, String> {
    match std::fs::read(path) {
        Ok(json) => serde_json::from_slice(&json)
            .map_err(|e| format!("The saved settings are damaged: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let settings = Settings::new()?;
            save(path, &settings)?;
            Ok(settings)
        }
        Err(e) => Err(format!("The settings could not be read: {e}")),
    }
}

/// The key is only for this user.
fn save(path: &Path, settings: &Settings) -> Result<(), String> {
    write_settings(path, settings)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("The settings could not be saved: {e}"))?;
    }
    Ok(())
}

/// The program that apps start. Windows locks a program while it runs, and apps keep theirs running
/// all day, so there they get a copy. Hertz itself can then be updated and built.
fn program(settings: &Path) -> Result<PathBuf, String> {
    let hertz = std::env::current_exe().map_err(|e| e.to_string())?;
    if !cfg!(windows) {
        return Ok(hertz);
    }
    let copy = copy_path(settings);
    refresh(&hertz, &copy).map_err(|e| format!("The program for apps could not be saved: {e}"))?;
    Ok(copy)
}

fn copy_path(settings: &Path) -> PathBuf {
    settings.with_file_name(format!("hertz-agents{}", std::env::consts::EXE_SUFFIX))
}

/// Makes the copy if it is missing or from another version. One that an app is using right now stays
/// as it is, and is replaced the next time.
fn refresh(hertz: &Path, copy: &Path) -> std::io::Result<()> {
    let version = |path: &Path| {
        let file = std::fs::metadata(path)?;
        Ok::<_, std::io::Error>((file.len(), file.modified()?))
    };
    let new = version(hertz)?;
    if version(copy).is_ok_and(|old| old == new) {
        return Ok(());
    }
    match std::fs::copy(hertz, copy) {
        Err(e) if !copy.exists() => Err(e),
        _ => Ok(()),
    }
}

/// Needs the projects and the fixture library to be there already.
pub fn start(app: &AppHandle, engine: Engine) {
    let status = Arc::new(Mutex::default());
    let desktop = Desktop {
        app: app.clone(),
        status: status.clone(),
    };
    let door = Door {
        agents: Agents::new(engine, Arc::new(desktop)),
        status,
    };
    // Damaged settings must not stop Hertz from opening. They keep agents out.
    if let Ok(path) = settings_file(app, SETTINGS) {
        if let Ok(settings) = read(&path) {
            door.set(app, settings);
        }
        if copy_path(&path).exists() {
            // Copying takes a moment, and the window should not wait for it.
            std::thread::spawn(move || program(&path));
        }
    }
    app.manage(door);
}

#[tauri::command(async)]
pub fn agent_status(door: State<Door>) -> Status {
    lock(&door.status).clone()
}

#[tauri::command(async)]
pub fn agent_setup(app: AppHandle) -> Result<Setup, String> {
    let path = settings_file(&app, SETTINGS)?;
    Ok(Setup {
        settings: read(&path)?,
        program: program(&path)?,
        args: [BRIDGE.into(), path.display().to_string()],
    })
}

#[tauri::command(async)]
pub fn set_agent_settings(
    app: AppHandle,
    door: State<Door>,
    on: bool,
    strobe_limit: f32,
) -> Result<(), String> {
    let path = settings_file(&app, SETTINGS)?;
    let settings = Settings {
        on,
        strobe_limit,
        ..read(&path)?
    };
    save(&path, &settings)?;
    door.set(&app, settings);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_get_a_copy_that_follows_new_versions() {
        let folder = tempfile::tempdir().unwrap();
        let hertz = folder.path().join("hertz");
        let copy = copy_path(&folder.path().join(SETTINGS));
        assert!(refresh(&hertz, &copy).is_err());
        for version in ["one", "newer"] {
            std::fs::write(&hertz, version).unwrap();
            refresh(&hertz, &copy).unwrap();
            assert_eq!(std::fs::read_to_string(&copy).unwrap(), version);
        }
    }

    #[test]
    fn agents_are_kept_out_at_first_and_the_key_stays_the_same() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("new").join(SETTINGS);
        let first = read(&path).unwrap();
        assert!(!first.on && first.key.len() == 48);
        assert_eq!(read(&path).unwrap(), first);
        std::fs::write(&path, "{").unwrap();
        assert!(read(&path).is_err());
    }
}
