//! Unit tests for argument building, stdio handling, and binary lookup.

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

/// Stderr defaults to `Inherit`, updates through the builders, and keeps `SpawnConfig` cloneable.
#[test]
fn stderr_defaults_to_inherit_and_updates_via_builders() {
    let default_cfg = SpawnConfig::new("puck");
    assert_eq!(default_cfg.stderr, SidecarStderr::Inherit);

    let null_cfg = default_cfg.clone().stderr_null();
    assert_eq!(null_cfg.stderr, SidecarStderr::Null);

    let log_cfg = null_cfg.clone().stderr_log("logs/pet.log");
    assert_eq!(
        log_cfg.stderr,
        SidecarStderr::LogFile(PathBuf::from("logs/pet.log"))
    );

    let reset_cfg = log_cfg.stderr(SidecarStderr::Inherit);
    assert_eq!(reset_cfg.stderr, SidecarStderr::Inherit);
}

/// `Sidecar::spawn` always silences child stdout to `/dev/null`.
#[test]
fn spawn_silences_stdout() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("stdout-null");
    let config = SpawnConfig::new("/bin/sh").args([
        "-c",
        "[ /dev/stdout -ef /dev/null ] && printf silenced > \"$1\"",
        "sh",
        marker.to_str().unwrap(),
    ]);

    let mut sidecar = Sidecar::spawn(config).unwrap();
    wait_until_exited(&mut sidecar);
    drop(sidecar);

    assert_eq!(fs::read_to_string(&marker).unwrap(), "silenced");
}

/// `stderr_null` routes child stderr to `/dev/null`.
#[test]
fn stderr_null_discards_child_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("stderr-null");
    let config = SpawnConfig::new("/bin/sh")
        .args([
            "-c",
            "[ /dev/stderr -ef /dev/null ] && printf discarded > \"$1\"",
            "sh",
            marker.to_str().unwrap(),
        ])
        .stderr_null();

    let mut sidecar = Sidecar::spawn(config).unwrap();
    wait_until_exited(&mut sidecar);
    drop(sidecar);

    assert_eq!(fs::read_to_string(&marker).unwrap(), "discarded");
}

/// `stderr_log` creates missing parent directories and appends child stderr across runs.
#[test]
fn stderr_log_creates_parent_dirs_and_appends_child_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("nested").join("logs").join("pet.log");

    for line in ["first warning", "second warning"] {
        let config = SpawnConfig::new("/bin/sh")
            .args(["-c", "printf '%s\n' \"$1\" >&2", "sh", line])
            .stderr_log(&log);
        let mut sidecar = Sidecar::spawn(config).unwrap();
        wait_until_exited(&mut sidecar);
        drop(sidecar);
    }

    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "first warning\nsecond warning\n"
    );
}

/// An unwritable `stderr_log` path fails before spawning the child process.
#[test]
fn stderr_log_error_prevents_spawning_child() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let config = SpawnConfig::new("/bin/sh")
        .args(["-c", "printf ran > \"$1\"", "sh", marker.to_str().unwrap()])
        .stderr_log(dir.path());

    assert!(Sidecar::spawn(config).is_err());
    assert!(!marker.exists());
}

/// Waits for a short-lived shell child to exit so slow hosts do not kill it on `Drop`.
fn wait_until_exited(sidecar: &mut Sidecar) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while sidecar.is_alive() {
        assert!(Instant::now() < deadline, "sidecar child never exited");
        thread::sleep(Duration::from_millis(10));
    }
}
