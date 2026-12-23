//! Finds fixtures and keeps the ones that the user imported or made.

use crate::{archive::Archive, builtin, gdtf, ofl};
use hertz_model::{FixtureProfile, Source};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Cursor, ErrorKind, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// A copy of the Open Fixture Library. See `data/README.md`.
static BUNDLED: &[u8] = include_bytes!("../data/open-fixture-library.zip");
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum LibraryError {
    #[error("Could not read or write \"{0}\": {1}")]
    Io(String, std::io::Error),
    #[error("\"{0}\" could not be imported: {1}.")]
    Import(String, String),
    #[error("Hertz can import .gdtf, .json and .zip fixture files.")]
    UnknownType,
    #[error("That fixture is not in the library.")]
    Missing,
    #[error("Only fixtures that you added can be deleted.")]
    BuiltIn,
    #[error("Give the fixture a name and at least one mode with 1 to 512 channels.")]
    Incomplete,
    #[error("Lasers cannot be adjusted, because their limits need the channels as they are.")]
    Laser,
}

/// What a list of fixtures needs to show. The full profile comes from `Library::get`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: String,
    pub manufacturer: String,
    pub name: String,
    pub aliases: Vec<String>,
    pub categories: Vec<String>,
    pub modes: Vec<ModeSummary>,
    pub source: Option<Source>,
    /// True for fixtures that the user imported or made, which can be deleted.
    pub own: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeSummary {
    pub name: String,
    pub channels: u16,
}

/// The result of an import. One bad file does not stop the others.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub added: Vec<Summary>,
    pub errors: Vec<String>,
}

pub struct Library {
    folder: PathBuf,
    own: BTreeMap<String, FixtureProfile>,
    /// Problems with saved fixtures, found when the library was opened.
    pub problems: Vec<String>,
}

impl Summary {
    fn new(profile: &FixtureProfile, own: bool) -> Self {
        let modes = profile.modes.iter().map(|mode| ModeSummary {
            name: mode.name.clone(),
            channels: mode.footprint(),
        });
        Self {
            id: profile.id.clone(),
            manufacturer: profile.manufacturer.clone(),
            name: profile.name.clone(),
            aliases: profile.aliases.clone(),
            categories: profile.categories.clone(),
            modes: modes.collect(),
            source: profile.source.clone(),
            own,
        }
    }
}

impl Library {
    /// Opens the library, with the user's own fixtures in `folder`. The first call in a program
    /// also reads the bundled fixtures, which takes a moment.
    pub fn open(folder: impl Into<PathBuf>) -> Self {
        let mut library = Self {
            folder: folder.into(),
            own: BTreeMap::new(),
            problems: Vec::new(),
        };
        bundled();
        let files = match fs::read_dir(&library.folder) {
            Ok(files) => files,
            Err(e) => {
                if e.kind() != ErrorKind::NotFound {
                    library
                        .problems
                        .push(io_error(&library.folder, e).to_string());
                }
                return library;
            }
        };
        for path in files.flatten().map(|file| file.path()) {
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            match read_own(&path) {
                Ok(profile) => {
                    library.own.insert(profile.id.clone(), profile);
                }
                Err(e) => library.problems.push(e.to_string()),
            }
        }
        library
    }

    /// Fixtures that match every word of `query`, best matches first. An empty query lists
    /// everything in alphabetical order.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Summary> {
        let words = SearchText::new(query).words;
        let own = self.own.values().map(|profile| Summary::new(profile, true));
        let bundled = bundled()
            .fixtures
            .iter()
            .filter(|entry| !self.own.contains_key(&entry.summary.id));

        let mut found: Vec<(u32, Summary)> = Vec::new();
        for summary in own {
            if let Some(rank) = SearchText::of(&summary).rank(&words) {
                found.push((rank, summary));
            }
        }
        let mut hits: Vec<(u32, &Summary)> = bundled
            .filter_map(|entry| Some((entry.text.rank(&words)?, &entry.summary)))
            .collect();
        hits.sort_by_cached_key(|(rank, summary)| (*rank, order(summary)));
        found.extend(
            hits.into_iter()
                .take(limit)
                .map(|(rank, summary)| (rank, summary.clone())),
        );
        found.sort_by_cached_key(|(rank, summary)| (*rank, order(summary)));
        found.truncate(limit);
        found.into_iter().map(|(_, summary)| summary).collect()
    }

    pub fn get(&self, id: &str) -> Result<FixtureProfile, LibraryError> {
        if let Some(profile) = self.own.get(id) {
            return Ok(profile.clone());
        }
        let bundle = bundled();
        let entry = bundle
            .fixtures
            .iter()
            .find(|entry| entry.summary.id == id)
            .ok_or(LibraryError::Missing)?;
        match &entry.origin {
            Origin::Generic(profile) => Ok(FixtureProfile::clone(profile)),
            Origin::Ofl(file) => {
                // It was read once when the library was opened, so it can be read again.
                let mut archive = Archive::open(Cursor::new(BUNDLED))
                    .map_err(|e| LibraryError::Import(file.clone(), e))?;
                let mut profile = read_ofl(&mut archive, file, &bundle.manufacturers)
                    .map_err(|e| LibraryError::Import(file.clone(), e))?;
                profile.aliases = entry.summary.aliases.clone();
                Ok(profile)
            }
        }
    }

    /// Adds fixtures from a file. An imported fixture replaces an older one with the same ID.
    pub fn import(&mut self, path: &Path) -> Result<Imported, LibraryError> {
        let name = file_name(path);
        let refuse = |e: String| LibraryError::Import(name.clone(), e);
        let extension = path.extension().and_then(|e| e.to_str());
        let mut result = Imported::default();
        let mut add = |file: String, profile: Result<FixtureProfile, String>| {
            let saved = profile
                .map_err(|e| LibraryError::Import(file, e))
                .and_then(|profile| self.add(profile));
            match saved {
                Ok(summary) => result.added.push(summary),
                Err(e) => result.errors.push(e.to_string()),
            }
        };
        match extension.map(str::to_lowercase).as_deref() {
            Some("json") => add(name, read_json(&read_file(path)?)),
            Some("gdtf") => add(name, gdtf::read(Cursor::new(read_file(path)?))),
            Some("zip") => {
                let mut archive = Archive::open(Cursor::new(read_file(path)?)).map_err(refuse)?;
                let bundle = read_bundle(&mut archive).map_err(refuse)?;
                if bundle.is_empty() {
                    return Err(refuse("it holds no fixtures".into()));
                }
                for (file, profile) in bundle {
                    add(file, profile);
                }
            }
            _ => return Err(LibraryError::UnknownType),
        }
        Ok(result)
    }

    /// Saves a profile among the user's own fixtures.
    pub fn add(&mut self, profile: FixtureProfile) -> Result<Summary, LibraryError> {
        if profile.name.trim().is_empty() || !profile.is_valid() {
            return Err(LibraryError::Incomplete);
        }
        let path = self.folder.join(own_file(&profile.id));
        let temporary = path.with_extension("tmp");
        fs::create_dir_all(&self.folder)
            .and_then(|()| fs::write(&temporary, serde_json::to_vec_pretty(&profile)?))
            .and_then(|()| fs::rename(&temporary, &path))
            .map_err(|e| io_error(&path, e))?;
        let summary = Summary::new(&profile, true);
        self.own.insert(profile.id.clone(), profile);
        Ok(summary)
    }

    /// Saves a fixture that the user made or changed, and returns it with its ID. A profile that
    /// is not custom yet becomes a new fixture, so the original stays as it was.
    pub fn save_custom(
        &mut self,
        mut profile: FixtureProfile,
    ) -> Result<FixtureProfile, LibraryError> {
        if !profile.id.starts_with("custom/") {
            let base = format!(
                "custom/{}",
                slug(&format!("{} {}", profile.manufacturer, profile.name))
            );
            let mut ids = std::iter::once(base.clone())
                .chain((2u32..).map(|number| format!("{base}-{number}")));
            profile.id = ids
                .find(|id| !self.own.contains_key(id))
                .expect("the numbers do not run out");
        }
        self.add(profile.clone())?;
        Ok(profile)
    }

    /// Saves a version of a fixture that the user adjusted. It has to keep its modes and channels.
    pub fn adjust(
        &mut self,
        old: &FixtureProfile,
        mut new: FixtureProfile,
    ) -> Result<FixtureProfile, LibraryError> {
        // The limits of a laser depend on what its channels are.
        if old.is_laser() || new.is_laser() {
            return Err(LibraryError::Laser);
        }
        let shape = |profile: &FixtureProfile| -> Vec<_> {
            profile.modes.iter().map(|m| m.channels.len()).collect()
        };
        if shape(old) != shape(&new) {
            return Err(LibraryError::Incomplete);
        }
        new.settle_changes(old);
        self.save_custom(new)
    }

    /// Deletes a fixture that the user imported or made. Projects keep their own copy.
    pub fn delete(&mut self, id: &str) -> Result<(), LibraryError> {
        if !self.own.contains_key(id) {
            let known = bundled().fixtures.iter().any(|e| e.summary.id == id);
            return Err(if known {
                LibraryError::BuiltIn
            } else {
                LibraryError::Missing
            });
        }
        let path = self.folder.join(own_file(id));
        match fs::remove_file(&path) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(io_error(&path, e)),
            _ => {}
        }
        self.own.remove(id);
        Ok(())
    }
}

fn order(summary: &Summary) -> (String, String) {
    (
        summary.manufacturer.to_lowercase(),
        summary.name.to_lowercase(),
    )
}

/// Text prepared for searching, so that "par64" and "PAR 64" both find "PAR-64".
pub(crate) struct SearchText {
    pub words: Vec<String>,
    joined: String,
}

impl SearchText {
    pub fn new(text: &str) -> Self {
        let words: Vec<String> = text
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect();
        let joined = words.concat();
        Self { words, joined }
    }

    fn of(summary: &Summary) -> Self {
        let aliases = summary.aliases.join(" ");
        Self::new(&format!(
            "{} {} {aliases}",
            summary.manufacturer, summary.name
        ))
    }

    /// Lower is better. Nothing if a word is not found at all.
    pub fn rank(&self, words: &[String]) -> Option<u32> {
        words
            .iter()
            .map(|word| {
                if self.words.contains(word) {
                    Some(0)
                } else if self.words.iter().any(|w| w.starts_with(word)) {
                    Some(1)
                } else {
                    self.joined.contains(word).then_some(2)
                }
            })
            .sum()
    }
}

struct Bundle {
    fixtures: Vec<Entry>,
    manufacturers: BTreeMap<String, String>,
}

struct Entry {
    summary: Summary,
    text: SearchText,
    origin: Origin,
}

enum Origin {
    Generic(Box<FixtureProfile>),
    /// Path of the file in the bundled archive.
    Ofl(String),
}

fn bundled() -> &'static Bundle {
    static BUNDLE: OnceLock<Bundle> = OnceLock::new();
    BUNDLE.get_or_init(|| {
        let generic = builtin().into_iter().map(|profile| Entry {
            summary: Summary::new(&profile, false),
            text: SearchText::of(&Summary::new(&profile, false)),
            origin: Origin::Generic(Box::new(profile)),
        });
        let mut archive =
            Archive::open(Cursor::new(BUNDLED)).expect("the bundled library is tested");
        let manufacturers = read_manufacturers(&mut archive);
        let fixtures = read_bundle(&mut archive).expect("the bundled library is tested");
        let ofl = fixtures.into_iter().filter_map(|(file, profile)| {
            let summary = Summary::new(&profile.ok()?, false);
            Some(Entry {
                text: SearchText::of(&summary),
                summary,
                origin: Origin::Ofl(file),
            })
        });
        Bundle {
            fixtures: generic.chain(ofl).collect(),
            manufacturers,
        }
    })
}

type ReadFixture = (String, Result<FixtureProfile, String>);

/// Every fixture in an Open Fixture Library archive, or in a zip of single fixture files.
fn read_bundle<R: Read + Seek>(archive: &mut Archive<R>) -> Result<Vec<ReadFixture>, String> {
    let manufacturers = read_manufacturers(archive);
    let mut fixtures = Vec::new();
    let mut redirects = Vec::new();
    let mut names = archive.names();
    names.sort();
    for file in names {
        if !file.ends_with(".json") || file.ends_with("manufacturers.json") {
            continue;
        }
        let json = archive.read(&file)?;
        if let Ok(redirect) = serde_json::from_slice::<ofl::Redirect>(&json) {
            redirects.push((file, redirect));
            continue;
        }
        let profile = read_ofl_json(&json, &file, &manufacturers);
        fixtures.push((file, profile));
    }
    for (file, redirect) in redirects {
        let (manufacturer, _) = ofl_key(&file, &redirect.name);
        let target = format!("ofl/{}", redirect.redirect_to);
        let alias = format!(
            "{} {}",
            manufacturer_name(&manufacturer, &manufacturers),
            redirect.name
        );
        for profile in fixtures.iter_mut().filter_map(|(_, p)| p.as_mut().ok()) {
            if profile.id == target {
                profile.aliases.push(alias.clone());
            }
        }
    }
    Ok(fixtures)
}

fn read_ofl<R: Read + Seek>(
    archive: &mut Archive<R>,
    file: &str,
    manufacturers: &BTreeMap<String, String>,
) -> Result<FixtureProfile, String> {
    read_ofl_json(&archive.read(file)?, file, manufacturers)
}

/// The library's own downloads say in the file which fixture it is. Its source files only say so
/// in their path.
#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Identity {
    manufacturer_key: String,
    fixture_key: String,
}

fn read_ofl_json(
    json: &[u8],
    file: &str,
    manufacturers: &BTreeMap<String, String>,
) -> Result<FixtureProfile, String> {
    let given: Identity = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let (mut manufacturer, mut fixture) = ofl_key(file, "");
    if !given.manufacturer_key.is_empty() && !given.fixture_key.is_empty() {
        manufacturer = given.manufacturer_key;
        fixture = given.fixture_key;
    }
    ofl::read(
        json,
        &format!("{manufacturer}/{fixture}"),
        &manufacturer_name(&manufacturer, manufacturers),
    )
}

/// "fixtures/american-dj/auto-spot-150.json" is "american-dj" and "auto-spot-150".
fn ofl_key(file: &str, fallback: &str) -> (String, String) {
    let mut parts = file.trim_end_matches(".json").rsplit('/');
    let fixture = parts.next().unwrap_or(fallback).to_owned();
    let manufacturer = parts.next().unwrap_or("unknown").to_owned();
    (manufacturer, fixture)
}

fn read_manufacturers<R: Read + Seek>(archive: &mut Archive<R>) -> BTreeMap<String, String> {
    let names = archive.names();
    let Some(file) = names.iter().find(|n| n.ends_with("manufacturers.json")) else {
        return BTreeMap::new();
    };
    let json = archive.read(file).unwrap_or_default();
    let all: BTreeMap<String, serde_json::Value> =
        serde_json::from_slice(&json).unwrap_or_default();
    all.into_iter()
        .filter_map(|(key, value)| Some((key, value["name"].as_str()?.to_owned())))
        .collect()
}

fn manufacturer_name(key: &str, manufacturers: &BTreeMap<String, String>) -> String {
    if let Some(name) = manufacturers.get(key) {
        return name.clone();
    }
    // Reading the bundled library itself always finds the name above.
    if let Some(name) = bundled_manufacturers().get(key) {
        return name.clone();
    }
    let words = key.split('-').map(|word| {
        let mut letters = word.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        first.chain(letters).collect::<String>()
    });
    words.collect::<Vec<_>>().join(" ")
}

fn bundled_manufacturers() -> &'static BTreeMap<String, String> {
    static NAMES: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        Archive::open(Cursor::new(BUNDLED))
            .map(|mut archive| read_manufacturers(&mut archive))
            .unwrap_or_default()
    })
}

/// A single .json file: one of Hertz's own profiles or one from the Open Fixture Library.
fn read_json(json: &[u8]) -> Result<FixtureProfile, String> {
    let value: serde_json::Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    if value.get("availableChannels").is_some() || value.get("templateChannels").is_some() {
        return if value.get("fixtureKey").is_some() {
            read_ofl_json(json, "", &BTreeMap::new())
        } else {
            Err("it does not say which manufacturer it belongs to. Use the \"Open Fixture Library JSON\" download on the fixture's page".into())
        };
    }
    let profile: FixtureProfile = serde_json::from_value(value).map_err(|e| e.to_string())?;
    if own_folder_id(&profile.id) {
        Ok(profile)
    } else {
        Err("its ID has to start with \"custom/\"".into())
    }
}

/// IDs that can belong to the user's own fixtures.
fn own_folder_id(id: &str) -> bool {
    let known: BTreeSet<&str> = ["custom", "ofl", "gdtf"].into();
    id.split_once('/')
        .is_some_and(|(kind, rest)| known.contains(kind) && !rest.is_empty())
}

fn read_own(path: &Path) -> Result<FixtureProfile, LibraryError> {
    let refuse = |e: String| LibraryError::Import(file_name(path), e);
    let mut profile: FixtureProfile =
        serde_json::from_slice(&read_file(path)?).map_err(|e| refuse(e.to_string()))?;
    if !profile.is_valid() {
        return Err(refuse("its channels are damaged".into()));
    }
    // It may have been imported before Hertz could find zones.
    profile.find_zones();
    Ok(profile)
}

fn read_file(path: &Path) -> Result<Vec<u8>, LibraryError> {
    let read = || {
        let file = fs::File::open(path)?;
        if file.metadata()?.len() > MAX_FILE_BYTES {
            return Err(std::io::Error::other("the file is too large"));
        }
        let mut data = Vec::new();
        file.take(MAX_FILE_BYTES).read_to_end(&mut data)?;
        Ok(data)
    };
    read().map_err(|e| io_error(path, e))
}

fn io_error(path: &Path, error: std::io::Error) -> LibraryError {
    LibraryError::Io(file_name(path), error)
}

fn file_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or(path.as_os_str());
    name.to_string_lossy().into_owned()
}

/// A file name that is safe on every system and different for every ID.
fn own_file(id: &str) -> String {
    let mut name = String::new();
    for c in id.chars() {
        match c {
            'a'..='z' | '0'..='9' | '-' => name.push(c),
            '/' => name.push('.'),
            other => name.push_str(&format!("_{:x}_", u32::from(other))),
        }
    }
    format!("{name}.json")
}

pub(crate) fn slug(text: &str) -> String {
    let words = SearchText::new(text).words.join("-");
    let short: String = words.chars().take(60).collect();
    if short.is_empty() {
        "fixture".into()
    } else {
        short
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hertz_model::{Attribute, Channel, Mode, Values};
    use std::io::Write;

    fn library() -> (tempfile::TempDir, Library) {
        let folder = tempfile::tempdir().unwrap();
        let library = Library::open(folder.path().join("fixtures"));
        assert!(library.problems.is_empty());
        (folder, library)
    }

    fn send(mode: &Mode, set: &[(Attribute, f32)], master: f32) -> Vec<u8> {
        let mut values = mode.defaults();
        values.extend(set.iter().copied());
        mode.apply_master(&mut values, master);
        mode.encode(&values)
    }

    fn mode<'a>(profile: &'a FixtureProfile, name: &str) -> &'a Mode {
        profile.modes.iter().find(|m| m.name == name).unwrap()
    }

    #[test]
    fn every_bundled_fixture_loads_and_goes_dark() {
        let mut archive = Archive::open(Cursor::new(BUNDLED)).unwrap();
        let fixtures = read_bundle(&mut archive).unwrap();
        assert!(fixtures.len() > 600);
        for (file, profile) in fixtures {
            let profile = profile.unwrap_or_else(|e| panic!("{file}: {e}"));
            assert!(profile.is_valid(), "{file}");
            let source = profile.source.as_ref().unwrap();
            assert!(!source.authors.is_empty(), "{file}");
            for mode in &profile.modes {
                let full: Values = mode.defaults().into_keys().map(|a| (a, 1.0)).collect();
                let mut dark = full.clone();
                mode.apply_master(&mut dark, 0.0);
                let bytes = mode.encode(&dark);
                for (channel, byte) in mode.channels.iter().zip(bytes) {
                    let Channel { attribute, .. } = channel;
                    // Slots that can change function and shared channels are tested by hand.
                    if !channel.ranges.is_empty() || !channel.alternatives.is_empty() {
                        continue;
                    }
                    let place = format!("{file}, {}, {attribute:?}", mode.name);
                    if *attribute == Attribute::Dimmer
                        || attribute.is_colour() && !mode.is_dimmed(*attribute)
                    {
                        assert_eq!(byte, 0, "{place}");
                    } else if attribute.is_filter() && !mode.is_dimmed(*attribute) {
                        assert_eq!(byte, 255, "{place}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_moving_head_gets_wheels_angles_and_a_safe_dimmer() {
        use Attribute::*;
        let (_folder, library) = library();
        let profile = library.get("ofl/american-dj/auto-spot-150").unwrap();
        assert_eq!(profile.manufacturer, "American DJ");
        let mode = mode(&profile, "Full Color");
        let channel = |a| mode.channels.iter().find(|c| c.attribute == a).unwrap();
        assert_eq!(channel(Pan).degrees, Some([0.0, 540.0]));
        assert_eq!(channel(Gobo).ranges[2].label, "Gobo 2");
        assert_eq!(channel(ColourWheel).ranges[1].colours, ["#0000ff"]);

        let slot = mode.channels.iter().position(|c| c.attribute == Dimmer);
        let shared = |set: &[_], master| send(mode, set, master)[slot.unwrap()];
        assert_eq!(shared(&[], 1.0), 0);
        assert_eq!(shared(&[(Dimmer, 1.0)], 1.0), 131);
        assert_eq!(shared(&[(Dimmer, 1.0)], 0.8), 106);
        assert_eq!(shared(&[(Dimmer, 1.0), (Strobe, 1.0)], 1.0), 252);
        assert_eq!(shared(&[(Dimmer, 1.0), (Strobe, 1.0)], 0.0), 0);
    }

    #[test]
    fn the_tube_of_a_strobe_is_apart_from_its_colours() {
        let (_folder, library) = library();
        let profile = library.get("ofl/glp/jdc1").unwrap();
        for (mode, tubes) in profile.modes.iter().zip([1, 1, 13, 13, 1, 1]) {
            let zones = mode.zones();
            let white = zones.iter().filter(|zone| zone.only_white).count();
            assert_eq!(white, tubes, "{}", mode.name);
            assert!(zones.iter().any(|zone| zone.mixes), "{}", mode.name);
            // Dark until a dimmer is raised, also for each zone by itself.
            let parts = mode.resting_parts();
            for (zone, resting) in zones.iter().zip(&parts.zones) {
                let level = resting[&Attribute::Dimmer];
                let lit = resting.iter().any(|(a, v)| a.is_colour() && *v > 0.0);
                assert!(level == 0.0 || !lit, "{}, {}", mode.name, zone.label);
            }
        }
        // The blades of a fan are not a tube.
        let fan = library.get("ofl/briteq/bt-ledrotor").unwrap();
        assert!(!fan.modes.iter().flat_map(Mode::zones).any(|z| z.only_white));
    }

    #[test]
    fn search_ignores_spelling_details() {
        let (_folder, library) = library();
        let first = |query: &str| library.search(query, 5).first().map(|s| s.id.clone());
        let spot = Some("ofl/american-dj/auto-spot-150".to_owned());
        for query in ["auto spot 150", "AUTOSPOT american", "150 auto-spot"] {
            assert_eq!(first(query), spot, "{query}");
        }
        assert_eq!(first("no such light"), None);
        assert_eq!(library.search("", 7).len(), 7);
        // Sold under another brand as well.
        let redirected = library.search("", usize::MAX);
        let alias = redirected.iter().find(|s| !s.aliases.is_empty()).unwrap();
        assert!(library
            .search(&alias.aliases[0], 5)
            .iter()
            .any(|s| s.id == alias.id));
        assert_eq!(library.get(&alias.id).unwrap().aliases, alias.aliases);
    }

    #[test]
    fn own_fixtures_are_saved_found_and_deleted() {
        let (folder, mut library) = library();
        let mut profile = library.get("generic/rgb").unwrap();
        profile.manufacturer = "Åke's".into();
        profile.name = "Bar / 1".into();
        let first = library.save_custom(profile.clone()).unwrap();
        let second = library.save_custom(profile).unwrap();
        assert_eq!(first.id, "custom/åke-s-bar-1");
        assert_ne!(first.id, second.id);

        let mut changed = first.clone();
        changed.name = "Bar 9".into();
        assert_eq!(library.save_custom(changed).unwrap().id, first.id);

        let mut library = Library::open(folder.path().join("fixtures"));
        assert_eq!(library.get(&first.id).unwrap().name, "Bar 9");
        assert!(library.search("åke bar 9", 5)[0].own);
        library.delete(&first.id).unwrap();
        assert!(library.get(&first.id).is_err());
        assert!(matches!(
            library.delete("generic/rgb"),
            Err(LibraryError::BuiltIn)
        ));

        let library = Library::open(folder.path().join("fixtures"));
        assert_eq!(library.search("åke", 5).len(), 1);
    }

    #[test]
    fn an_adjusted_light_stays_dark_until_its_dimmer_is_raised() {
        use hertz_model::Attribute::*;
        let (_folder, mut library) = library();
        let old = library.get("varytec/colors-nervestrobe-hp").unwrap();
        let halves = 3;
        let mut new = old.clone();
        // Two colours change places, and nothing else.
        new.modes[halves].channels[5].attribute = Green;
        new.modes[halves].channels[6].attribute = Red;
        new.modes[halves].channels[5].default = 0.0;
        let saved = library.adjust(&old, new.clone()).unwrap();
        assert!(saved.id.starts_with("custom/"));
        let defaults = |p: &FixtureProfile| -> Vec<f32> {
            p.modes[halves].channels.iter().map(|c| c.default).collect()
        };
        assert_eq!(defaults(&saved), defaults(&old));
        assert_eq!(saved.modes[0], old.modes[0]);

        let old = library.get("generic/rgb").unwrap();
        let mut new = old.clone();
        new.modes[0].channels[0].attribute = Dimmer;
        new.modes[0].channels[0].default = 1.0;
        let saved = library.adjust(&old, new).unwrap();
        assert_eq!(saved.modes[0].channels[0].default, 0.0);

        let laser = library.get("shehds/3w-rgb-laser").unwrap();
        let mut harmless = laser.clone();
        harmless.categories.clear();
        for (old, new) in [(&laser, laser.clone()), (&laser, harmless)] {
            assert!(matches!(library.adjust(old, new), Err(LibraryError::Laser)));
        }
        let mut longer = old.clone();
        longer.modes[0]
            .channels
            .push(old.modes[0].channels[0].clone());
        assert!(library.adjust(&old, longer).is_err());
    }

    #[test]
    fn a_damaged_file_is_reported_and_the_rest_still_opens() {
        let (folder, mut library) = library();
        let profile = library.get("generic/rgb").unwrap();
        library.save_custom(profile).unwrap();
        let fixtures = folder.path().join("fixtures");
        fs::write(fixtures.join("broken.json"), "{").unwrap();
        let library = Library::open(&fixtures);
        assert_eq!(library.problems.len(), 1);
        assert!(library.problems[0].contains("broken.json"));
        assert!(library.get("custom/generic-rgb").is_ok());
    }

    #[test]
    fn gdtf_files_can_be_imported() {
        let (folder, mut library) = library();
        let path = folder.path().join("Acme@Spot.GDTF");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        let options = zip::write::SimpleFileOptions::default();
        zip.start_file("description.xml", options).unwrap();
        let xml = r#"<GDTF><FixtureType Name="Spot" Manufacturer="Acme" FixtureTypeID="AB-1"><DMXModes>
            <DMXMode Name="Basic"><DMXChannels><DMXChannel Offset="1" Geometry="Body">
            <LogicalChannel Attribute="Dimmer"><ChannelFunction Attribute="Dimmer"/></LogicalChannel>
            </DMXChannel></DMXChannels></DMXMode></DMXModes></FixtureType></GDTF>"#;
        zip.write_all(xml.as_bytes()).unwrap();
        zip.finish().unwrap();

        let added = library.import(&path).unwrap().added;
        assert_eq!(added[0].id, "gdtf/ab-1");
        let library = Library::open(folder.path().join("fixtures"));
        assert_eq!(library.search("acme spot", 5)[0].id, "gdtf/ab-1");
        let profile = library.get("gdtf/ab-1").unwrap();
        assert_eq!(profile.modes[0].channels[0].attribute, Attribute::Dimmer);
    }

    #[test]
    fn downloads_from_the_open_fixture_library_can_be_imported() {
        let (folder, mut library) = library();
        let mut archive = Archive::open(Cursor::new(BUNDLED)).unwrap();
        let json = archive.read("fixtures/generic/desk-channel.json").unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(&json).unwrap();

        // The library's source files do not say who made the light.
        let bare = folder.path().join("bare.json");
        fs::write(&bare, json.to_string()).unwrap();
        let result = library.import(&bare).unwrap();
        assert!(result.added.is_empty() && result.errors.len() == 1);

        json["manufacturerKey"] = "american-dj".into();
        json["fixtureKey"] = "new-light".into();
        json["name"] = "New light".into();
        let single = folder.path().join("light.json");
        fs::write(&single, json.to_string()).unwrap();
        let result = library.import(&single).unwrap();
        assert_eq!(result.added[0].manufacturer, "American DJ");
        assert_eq!(result.added[0].id, "ofl/american-dj/new-light");

        let path = folder.path().join("Lights.ZIP");
        let mut zip = zip::ZipWriter::new(fs::File::create(&path).unwrap());
        for (name, text) in [
            (
                "manufacturers.json",
                r#"{"mine":{"name":"My Brand"}}"#.into(),
            ),
            ("mine/good.json", json.to_string()),
            ("mine/bad.json", "{}".to_owned()),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let result = library.import(&path).unwrap();
        assert_eq!((result.added.len(), result.errors.len()), (1, 1));
        assert!(result.errors[0].contains("mine/bad.json"));

        assert!(matches!(
            library.import(&folder.path().join("light.txt")),
            Err(LibraryError::UnknownType)
        ));
    }

    #[test]
    fn hertz_profiles_can_be_shared_as_files() {
        let (folder, mut library) = library();
        let profile = library.get("generic/rgbw").unwrap();
        let path = folder.path().join("shared.json");
        fs::write(&path, serde_json::to_vec(&profile).unwrap()).unwrap();
        // It must not hide a built-in light.
        assert_eq!(library.import(&path).unwrap().errors.len(), 1);
        let custom = library.save_custom(profile).unwrap();
        library.delete(&custom.id).unwrap();
        fs::write(&path, serde_json::to_vec(&custom).unwrap()).unwrap();
        assert_eq!(library.import(&path).unwrap().added[0].id, custom.id);
    }
}
