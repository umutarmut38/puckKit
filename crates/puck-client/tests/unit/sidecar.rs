//! Unit tests for argument building and binary lookup.

use super::*;

/// Generated flags come first, then the extra arguments in the order they were added.
#[test]
fn cli_args_put_generated_flags_before_extra_args() {
    let config = SpawnConfig::new("puck")
        .arg("--size")
        .args(["small"])
        .pet("axo-lab")
        .app("demo")
        .stdio_flag(true);

    assert_eq!(
        config.cli_args(),
        [
            "--stdio", "--app", "demo", "--pet", "axo-lab", "--size", "small"
        ]
    );
}

/// A config without options passes only its extra arguments.
#[test]
fn cli_args_are_empty_by_default() {
    assert!(SpawnConfig::new("puck").cli_args().is_empty());
}

/// A path with a directory part is never searched for.
#[test]
fn resolve_program_uses_paths_with_a_directory_as_is() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("puck"), "").unwrap();

    for program in ["./puck", "bin/puck", "/usr/bin/puck"] {
        let resolved = resolve_program_in(Path::new(program), Some(dir.path()));
        assert_eq!(resolved, Path::new(program));
    }
}

/// A bare name prefers the binary next to the current executable.
#[test]
fn resolve_program_prefers_sibling_of_current_exe() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("puck"), "").unwrap();

    let resolved = resolve_program_in(Path::new("puck"), Some(dir.path()));

    assert_eq!(resolved, dir.path().join("puck"));
}

/// A bare name without a sibling stays bare so the OS searches `PATH`.
#[test]
fn resolve_program_leaves_bare_name_for_path_lookup() {
    let dir = tempfile::tempdir().unwrap();

    assert_eq!(
        resolve_program_in(Path::new("puck"), Some(dir.path())),
        Path::new("puck")
    );
    assert_eq!(
        resolve_program_in(Path::new("puck"), None),
        Path::new("puck")
    );
}
