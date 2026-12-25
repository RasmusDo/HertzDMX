use hertz_model::{Fixture, Project, PROJECT_VERSION};
use hertz_project::{load, save, MediaStore, ProjectError};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::Path;
use tempfile::{tempdir, TempDir};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

/// A folder for the show and the media store of one computer.
struct Computer {
    folder: TempDir,
    media: MediaStore,
}

impl Computer {
    fn new() -> Self {
        let folder = tempdir().unwrap();
        let media = MediaStore::new(folder.path().join("media"));
        Self { folder, media }
    }
}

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
            size: 1.5,
            orientation: Default::default(),
            folder: "Väggar".into(),
            limits: None,
        }],
        ..Default::default()
    }
}

#[test]
fn a_saved_project_loads_unchanged_and_replaces_the_old_file() {
    let pc = Computer::new();
    let path = pc.folder.path().join("Show åäö.hertz");
    save(&path, &Project::default(), &pc.media).unwrap();
    save(&path, &project(), &pc.media).unwrap();
    let opened = load(&path, &pc.media).unwrap();
    assert_eq!(opened.project, project());
    assert!(opened.missing.is_empty());
    assert_eq!(fs::read_dir(pc.folder.path()).unwrap().count(), 1);
}

#[test]
fn a_show_brings_its_audio_to_another_computer() {
    let (pc, mac) = (Computer::new(), Computer::new());
    // Larger than the copy buffer, and not a multiple of it.
    let sound: Vec<u8> = (0..700_001u32)
        .map(|n| (n.wrapping_mul(n) >> 7) as u8)
        .collect();
    let original = pc.folder.path().join("Intro låt.mp3");
    fs::write(&original, &sound).unwrap();
    let file = pc.media.import(&original).unwrap();
    assert_eq!(file.name, "Intro låt.mp3");
    assert_eq!(file.size, sound.len() as u64);
    assert_eq!(pc.media.import(&original).unwrap(), file);
    // The show must not depend on the original.
    fs::remove_file(&original).unwrap();

    let mut show = project();
    show.media.push(file.clone());
    let path = pc.folder.path().join("show.hertz");
    save(&path, &show, &pc.media).unwrap();

    let copy = mac.folder.path().join("show.hertz");
    fs::copy(&path, &copy).unwrap();
    for _ in 0..2 {
        let opened = load(&copy, &mac.media).unwrap();
        assert_eq!(opened.project, show);
        assert!(opened.missing.is_empty());
        let unpacked = mac.media.path(&file.id).unwrap();
        assert_eq!(fs::read(unpacked).unwrap(), sound);
        save(&copy, &opened.project, &mac.media).unwrap();
    }
    // Nothing temporary is left behind.
    let stored = fs::read_dir(mac.folder.path().join("media")).unwrap();
    assert_eq!(stored.count(), 1);
}

#[test]
fn missing_and_damaged_audio_is_reported_but_the_show_opens() {
    let (pc, mac) = (Computer::new(), Computer::new());
    let mut show = project();
    for name in ["good.mp3", "damaged.mp3", "missing.mp3"] {
        let path = pc.folder.path().join(name);
        fs::write(&path, format!("sound of {name}")).unwrap();
        show.media.push(pc.media.import(&path).unwrap());
    }
    let stored = |index: usize| pc.media.path(&show.media[index].id).unwrap();
    fs::write(stored(1), "something else").unwrap();
    fs::remove_file(stored(2)).unwrap();

    let path = pc.folder.path().join("show.hertz");
    save(&path, &show, &pc.media).unwrap();
    let opened = load(&path, &mac.media).unwrap();
    assert_eq!(opened.project, show);
    assert_eq!(opened.missing, ["damaged.mp3", "missing.mp3"]);
    assert!(mac.media.path(&show.media[0].id).is_some());
    assert!(mac.media.path(&show.media[1].id).is_none());
}

#[test]
fn newer_invalid_and_damaged_files_are_refused() {
    let pc = Computer::new();
    let path = pc.folder.path().join("show.hertz");
    let mut newer = project();
    newer.version = PROJECT_VERSION + 1;
    save(&path, &newer, &pc.media).unwrap();
    assert!(matches!(load(&path, &pc.media), Err(ProjectError::TooNew)));

    let mut invalid = project();
    invalid.fixtures[0].address = 511;
    save(&path, &invalid, &pc.media).unwrap();
    assert!(matches!(
        load(&path, &pc.media),
        Err(ProjectError::Invalid(_))
    ));

    fs::write(&path, b"not a zip").unwrap();
    assert!(matches!(load(&path, &pc.media), Err(ProjectError::Zip(_))));

    let badly_shaped = [
        r#"[]"#,
        r#"{ "version": 0 }"#,
        r#"{ "profiles": [] }"#,
        r#"{ "version": 1, "profiles": [3, { "modes": "none" }], "fixtures": [] }"#,
        r#"{ "version": 2, "profiles": [], "fixtures": [],
             "media": [{ "id": "../../show", "name": "x", "size": 1 }] }"#,
    ];
    for json in badly_shaped {
        write_show(&path, json);
        let result = load(&path, &pc.media);
        assert!(matches!(result, Err(ProjectError::Json(_))), "{json}");
    }
}

fn write_show(path: &Path, json: &str) {
    let mut zip = ZipWriter::new(fs::File::create(path).unwrap());
    zip.start_file("show.json", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(json.as_bytes()).unwrap();
    zip.finish().unwrap();
}

/// Every file in `tests/shows` was saved by the build it is named after. They must open forever.
#[test]
fn shows_from_every_earlier_version_open() {
    let pc = Computer::new();
    let mut versions = Vec::new();
    for file in fs::read_dir("tests/shows").unwrap() {
        let path = file.unwrap().path();
        let opened = load(&path, &pc.media).unwrap_or_else(|e| panic!("{path:?}: {e}"));
        assert_eq!(opened.project.version, PROJECT_VERSION);
        assert!(!opened.project.fixtures.is_empty());

        let copy = pc.folder.path().join("copy.hertz");
        save(&copy, &opened.project, &pc.media).unwrap();
        assert_eq!(load(&copy, &pc.media).unwrap(), opened);

        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        versions.push(name.split('-').nth(1).unwrap().parse::<u32>().unwrap());
    }
    for version in 1..PROJECT_VERSION {
        assert!(versions.contains(&version), "no show from {version}");
    }
}

#[test]
fn the_first_build_keeps_its_16_bit_channels() {
    let pc = Computer::new();
    let path = Path::new("tests/shows/version-1-first-build.hertz");
    let project = load(path, &pc.media).unwrap().project;
    let mode = project.mode_of(&project.fixtures[1]).unwrap();
    let fine: Vec<u8> = mode.channels.iter().map(|channel| channel.fine).collect();
    assert_eq!(fine, [0, 1, 0, 1, 0, 0, 0, 0, 0]);
}

#[test]
fn a_show_with_scenes_and_mappings_loses_nothing() {
    let pc = Computer::new();
    for name in [
        "version-1-scenes",
        "version-2-folders",
        "version-3-timeline",
        "version-4-palettes",
        "version-4-laser",
        "version-5-laser-limits",
        "version-6-touch-pages",
        "version-7-random",
        "version-8-patterns",
        "version-9-light-sizes",
        "version-10-zones",
        "version-11-inside",
    ] {
        let path = format!("tests/shows/{name}.hertz");
        let path = Path::new(&path);
        let mut zip = ZipArchive::new(fs::File::open(path).unwrap()).unwrap();
        let before: Value = serde_json::from_reader(zip.by_name("show.json").unwrap()).unwrap();
        let after = serde_json::to_value(load(path, &pc.media).unwrap().project).unwrap();
        for (key, value) in before.as_object().unwrap() {
            if key != "version" {
                holds(&after[key], value, key);
            }
        }
    }
}

/// New versions may add to a show, but everything that was in it must still be there.
fn holds(after: &Value, before: &Value, place: &str) {
    match before {
        Value::Object(fields) => {
            for (key, value) in fields {
                holds(&after[key], value, &format!("{place}.{key}"));
            }
        }
        Value::Array(items) => {
            assert_eq!(after.as_array().map(Vec::len), Some(items.len()), "{place}");
            for (index, value) in items.iter().enumerate() {
                holds(&after[index], value, &format!("{place}[{index}]"));
            }
        }
        _ => assert_eq!(after, before, "{place}"),
    }
}
