//! The fixture library and GDTF Share for the window.

use hertz_fixtures::{
    GdtfShare, Imported, Library, LibraryError, ShareError, ShareFixture, Summary,
};
use hertz_model::FixtureProfile;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use tauri::{AppHandle, Manager, State};

/// How many results a list shows. More are found by typing more.
const RESULTS: usize = 200;

pub struct Fixtures {
    folder: PathBuf,
    library: OnceLock<Mutex<Library>>,
    share: Mutex<GdtfShare>,
}

/// Opens the library in the background, because reading it takes a moment.
pub fn start(app: &AppHandle) -> Result<(), tauri::Error> {
    app.manage(Fixtures {
        folder: app.path().app_data_dir()?.join("fixtures"),
        library: OnceLock::new(),
        share: Mutex::default(),
    });
    let app = app.clone();
    std::thread::spawn(move || drop(app.state::<Fixtures>().library()));
    Ok(())
}

impl Fixtures {
    fn library(&self) -> MutexGuard<'_, Library> {
        let library = self
            .library
            .get_or_init(|| Mutex::new(Library::open(&self.folder)));
        library.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<Summary> {
        self.library().search(query, limit)
    }

    pub fn profile(&self, id: &str) -> Result<FixtureProfile, String> {
        self.library().get(id).map_err(library_error)
    }

    fn share(&self) -> MutexGuard<'_, GdtfShare> {
        self.share.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn library_error(error: LibraryError) -> String {
    error.to_string()
}

fn share_error(error: ShareError) -> String {
    error.to_string()
}

#[tauri::command(async)]
pub fn library_problems(fixtures: State<Fixtures>) -> Vec<String> {
    fixtures.library().problems.clone()
}

#[tauri::command(async)]
pub fn library_search(fixtures: State<Fixtures>, query: String) -> Vec<Summary> {
    fixtures.search(&query, RESULTS)
}

#[tauri::command(async)]
pub fn library_profile(fixtures: State<Fixtures>, id: String) -> Result<FixtureProfile, String> {
    fixtures.profile(&id)
}

#[tauri::command(async)]
pub fn library_import(fixtures: State<Fixtures>, paths: Vec<PathBuf>) -> Imported {
    let mut library = fixtures.library();
    let mut all = Imported::default();
    for path in paths {
        match library.import(&path) {
            Ok(result) => {
                all.added.extend(result.added);
                all.errors.extend(result.errors);
            }
            Err(e) => all.errors.push(e.to_string()),
        }
    }
    all
}

/// Saves an adjusted version of a fixture, and returns it as it should be used from now on.
#[tauri::command(async)]
pub fn library_adjust(
    fixtures: State<Fixtures>,
    old: FixtureProfile,
    new: FixtureProfile,
) -> Result<FixtureProfile, String> {
    fixtures.library().adjust(&old, new).map_err(library_error)
}

#[tauri::command(async)]
pub fn library_delete(fixtures: State<Fixtures>, id: String) -> Result<(), String> {
    fixtures.library().delete(&id).map_err(library_error)
}

#[tauri::command(async)]
pub fn share_user(fixtures: State<Fixtures>) -> Option<String> {
    fixtures.share().user().map(str::to_owned)
}

#[tauri::command(async)]
pub fn share_sign_in(
    fixtures: State<Fixtures>,
    user: String,
    password: String,
) -> Result<(), String> {
    fixtures
        .share()
        .sign_in(&user, &password)
        .map_err(share_error)
}

#[tauri::command(async)]
pub fn share_sign_out(fixtures: State<Fixtures>) {
    fixtures.share().sign_out();
}

#[tauri::command(async)]
pub fn share_search(fixtures: State<Fixtures>, query: String) -> Result<Vec<ShareFixture>, String> {
    fixtures
        .share()
        .search(&query, RESULTS)
        .map_err(share_error)
}

/// Downloads a fixture and adds it to the library.
#[tauri::command(async)]
pub fn share_download(fixtures: State<Fixtures>, revision_id: u64) -> Result<Summary, String> {
    let profile = fixtures
        .share()
        .download(revision_id)
        .map_err(share_error)?;
    fixtures.library().add(profile).map_err(library_error)
}
