//! Unit tests for socket directory selection and the effective user ID.

use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;

use super::*;

/// An absolute `$XDG_RUNTIME_DIR` wins over the temp directory.
#[test]
fn socket_dir_prefers_absolute_xdg_runtime_dir() {
    let dir = socket_dir_from(Some(OsStr::new("/run/user/501")), Path::new("/tmp"), 501);
    assert_eq!(dir, Path::new("/run/user/501/puck"));
}

/// Without a usable `$XDG_RUNTIME_DIR` the directory under the temp directory is named by the ID.
#[test]
fn socket_dir_falls_back_to_per_euid_temp_dir() {
    for xdg_runtime in [None, Some(OsStr::new("")), Some(OsStr::new("relative/run"))] {
        let dir = socket_dir_from(xdg_runtime, Path::new("/var/tmp"), 501);
        assert_eq!(dir, Path::new("/var/tmp/puck-501"));
    }
}

/// The effective user ID is the owner the kernel gives to a file this process creates.
#[test]
fn current_euid_is_the_owner_of_new_files() {
    let file = tempfile::tempfile().unwrap();
    let expected = file.metadata().unwrap().uid();

    assert_eq!(current_euid(None), Some(expected));
    assert_ne!(current_euid(None), Some(UNKNOWN_EUID));
}

/// Probing a custom directory succeeds and leaves no probe file behind.
#[test]
fn probe_euid_in_reads_owner_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let file = tempfile::tempfile().unwrap();
    let expected = file.metadata().unwrap().uid();

    assert_eq!(probe_euid_in(dir.path()).unwrap(), expected);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// Concurrent probes in the same directory never collide on probe filenames.
#[test]
fn probe_euid_in_is_safe_under_concurrent_threads() {
    let dir = tempfile::tempdir().unwrap();
    let file = tempfile::tempfile().unwrap();
    let expected = file.metadata().unwrap().uid();

    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..16)
            .map(|_| scope.spawn(|| probe_euid_in(dir.path()).unwrap()))
            .collect();
        for handle in handles {
            assert_eq!(handle.join().unwrap(), expected);
        }
    });
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

/// Returns the path of a socket file inside a private directory below `dir`.
fn private_socket_path(dir: &Path) -> PathBuf {
    let path = dir.join("private").join("test.sock");
    ensure_socket_dir(&path).unwrap();
    path
}

/// A live socket of this user in a private directory passes the daemon check.
#[test]
fn require_own_socket_accepts_a_socket_in_a_private_dir() {
    let dir = tempfile::tempdir().unwrap();
    let path = private_socket_path(dir.path());
    let _listener = UnixListener::bind(&path).unwrap();

    require_own_socket(&path).unwrap();
}

/// A socket in a directory that group or others can enter is rejected, and a missing one is not.
#[test]
fn require_own_socket_rejects_a_permissive_parent_and_reports_a_missing_socket() {
    let dir = tempfile::tempdir().unwrap();
    let path = private_socket_path(dir.path());
    let _listener = UnixListener::bind(&path).unwrap();
    let absent = path.with_file_name("absent.sock");
    assert_eq!(
        require_own_socket(&absent).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    fs::set_permissions(path.parent().unwrap(), fs::Permissions::from_mode(0o750)).unwrap();

    let err = require_own_socket(&path).unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
}

/// A symlinked directory is rejected even when it leads to a private directory with a socket.
#[test]
fn require_own_socket_rejects_a_symlinked_parent() {
    let dir = tempfile::tempdir().unwrap();
    let path = private_socket_path(dir.path());
    let _listener = UnixListener::bind(&path).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(path.parent().unwrap(), &link).unwrap();

    let err = require_own_socket(&link.join("test.sock")).unwrap_err();

    assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
}
