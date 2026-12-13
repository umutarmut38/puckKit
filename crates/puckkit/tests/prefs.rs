//! Integration tests for atomic per-app preferences.

use std::fs;
use std::path::Component;
use std::sync::Barrier;
use std::thread;

use puckkit::layout::{PetSize, Point};
use puckkit::prefs::{PetPrefs, default_path};
use tempfile::tempdir;

/// Returns prefs with every field set to a non-default value.
fn customized() -> PetPrefs {
    PetPrefs {
        position: Some(Point::new(120.5, 64.0)),
        hidden: true,
        size: PetSize::Large,
        pack_id: Some("cathode".to_owned()),
        ..PetPrefs::default()
    }
}

/// Saved preferences load back unchanged, including the pack choice.
#[test]
fn saves_and_loads_every_field() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("state.json");

    customized().save(&path).unwrap();

    assert_eq!(PetPrefs::load(&path), customized());
}

/// Saving creates missing directories, replaces old content, and leaves no temp file behind.
#[test]
fn save_creates_directories_and_replaces_the_file_atomically() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("puck").join("app").join("state.json");

    PetPrefs::default().save(&path).unwrap();
    customized().save(&path).unwrap();

    assert_eq!(PetPrefs::load(&path), customized());
    let names: Vec<_> = fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["state.json"]);
}

/// Concurrent saves never fail, never expose partial content, and leave no temp file behind.
#[test]
fn concurrent_saves_stay_atomic() {
    const WRITERS: usize = 8;
    const SAVES_PER_WRITER: usize = 10;
    let dir = tempdir().unwrap();
    let path = dir.path().join("state.json");
    let prefs_of = |writer: usize| PetPrefs {
        pack_id: Some(format!("writer-{writer}")),
        ..customized()
    };
    prefs_of(0).save(&path).unwrap();
    let start = Barrier::new(WRITERS + 1);

    thread::scope(|scope| {
        for writer in 0..WRITERS {
            let (path, start, prefs) = (&path, &start, prefs_of(writer));
            scope.spawn(move || {
                start.wait();
                for _ in 0..SAVES_PER_WRITER {
                    prefs.save(path).unwrap();
                }
            });
        }
        start.wait();
        for _ in 0..WRITERS * SAVES_PER_WRITER {
            let seen = PetPrefs::load(&path);
            assert!(
                (0..WRITERS).any(|writer| seen == prefs_of(writer)),
                "a load saw partial or default content: {seen:?}"
            );
        }
    });

    let names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["state.json"]);
}

/// Missing, corrupt, and wrong-schema files all fall back to the defaults.
#[test]
fn falls_back_to_defaults_for_missing_corrupt_or_wrong_schema_files() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("state.json");

    assert_eq!(PetPrefs::load(&path), PetPrefs::default());

    fs::write(&path, "{ not json").unwrap();
    assert_eq!(PetPrefs::load(&path), PetPrefs::default());

    fs::write(&path, r#"{"schema":99,"hidden":true,"size":"large"}"#).unwrap();
    assert_eq!(PetPrefs::load(&path), PetPrefs::default());

    fs::write(&path, r#"{"schema":1,"size":"gigantic"}"#).unwrap();
    assert_eq!(PetPrefs::load(&path), PetPrefs::default());
}

/// A file that lacks some fields keeps the defaults for those fields.
#[test]
fn missing_fields_keep_their_defaults() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("state.json");
    fs::write(&path, r#"{"schema":1,"hidden":true}"#).unwrap();

    let prefs = PetPrefs::load(&path);

    assert!(prefs.hidden);
    assert_eq!(prefs.size, PetSize::Medium);
    assert_eq!(prefs.position, None);
    assert_eq!(prefs.pack_id, None);
}

/// A hostile app id cannot climb out of the `puck/<app>` directory.
#[test]
fn default_path_sanitizes_the_app_id_into_one_segment() {
    let path = default_path("../evil/app").expect("HOME is set");

    assert!(path.ends_with("puck/evil_app/state.json"), "{path:?}");
    assert!(path.components().all(|part| part != Component::ParentDir));
}
