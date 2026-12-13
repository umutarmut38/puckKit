//! Integration tests for the puck-client sidecar and Unix socket transports.

use std::io::{BufRead, BufReader, ErrorKind};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use puck_client::{
    EventMessage, HelloMessage, Message, Patch, Sidecar, SocketClient, SpawnConfig, StateMessage,
    default_socket_path, ensure_socket_dir, parse_line, sanitize_segment, states,
};

/// Longest time a test waits for a child process to report something.
const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// Path segments lose traversal sequences and illegal characters.
#[test]
fn sanitize_segment_blocks_traversal_and_illegal_chars() {
    assert_eq!(sanitize_segment("../other", "default"), "other");
    assert_eq!(sanitize_segment("a/b\\c", "default"), "a_b_c");
    assert_eq!(sanitize_segment("..", "default"), "default");
    assert_eq!(sanitize_segment("", "default"), "default");
    assert_eq!(sanitize_segment("my-app_1", "default"), "my-app_1");
    let sock = default_socket_path("../../evil");
    assert!(
        sock.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .ends_with(".sock")
    );
    assert!(!sock.to_string_lossy().contains(".."));
}

/// Separator runs collapse, non-ASCII is replaced, and the result is capped at 64 characters.
#[test]
fn sanitize_segment_collapses_runs_and_caps_length() {
    assert_eq!(sanitize_segment("a..b", "d"), "a.b");
    assert_eq!(sanitize_segment("a___b", "d"), "a_b");
    assert_eq!(sanitize_segment("__x__", "d"), "x");
    assert_eq!(sanitize_segment("héllo wörld", "d"), "h_llo_w_rld");
    assert_eq!(sanitize_segment("é", "d"), "d");
    assert_eq!(sanitize_segment(&"a".repeat(100), "d"), "a".repeat(64));
    let cut_on_separator = format!("{}_b", "a".repeat(63));
    assert_eq!(sanitize_segment(&cut_on_separator, "d"), "a".repeat(63));
}

/// Removes a path in the default socket directory when a test ends, even by a failed assertion.
struct RemoveOnDrop(PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Returns the default socket path of a name made for `test`, with its directory created.
fn named_socket_path(test: &str) -> PathBuf {
    let path = default_socket_path(&format!("{test}-{}", std::process::id()));
    ensure_socket_dir(&path).unwrap();
    path
}

/// The default socket directory is named by the kernel's user ID, never by `$USER`.
#[test]
fn default_socket_path_is_keyed_by_the_owner_of_new_files() {
    let owner = tempfile::tempfile().unwrap().metadata().unwrap().uid();
    let xdg_runtime =
        std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| Path::new(dir).is_absolute());
    let expected_dir = match xdg_runtime {
        Some(dir) => PathBuf::from(dir).join("puck"),
        None => std::env::temp_dir().join(format!("puck-{owner}")),
    };

    let path = default_socket_path("demo");

    assert_eq!(path, expected_dir.join("demo.sock"));
}

/// A live socket of this user in its private directory is connected to by name.
#[test]
fn connect_named_reaches_a_daemon_in_a_private_directory() {
    let path = named_socket_path("reaches");
    let _cleanup = RemoveOnDrop(path.clone());
    let listener = UnixListener::bind(&path).unwrap();
    let name = path.file_stem().unwrap().to_str().unwrap();

    let client = SocketClient::connect_named(name).unwrap();

    drop(client);
    assert!(listener.accept().is_ok());
}

/// A missing socket is reported as missing, so the CLI can ask whether the daemon runs.
#[test]
fn connect_named_reports_a_missing_daemon() {
    let path = named_socket_path("missing");
    let name = path.file_stem().unwrap().to_str().unwrap();

    let err = SocketClient::connect_named(name).unwrap_err();

    assert_eq!(err.kind(), ErrorKind::NotFound);
}

/// A plain file or a symlink at the default socket path is refused, even a link to a live socket.
#[test]
fn connect_named_rejects_a_plain_file_and_a_symlink() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real.sock");
    let _listener = UnixListener::bind(&real).unwrap();
    let path = named_socket_path("untrusted");
    let _cleanup = RemoveOnDrop(path.clone());
    let name = path.file_stem().unwrap().to_str().unwrap();

    std::fs::write(&path, "not a socket").unwrap();
    let plain = SocketClient::connect_named(name).unwrap_err();
    std::fs::remove_file(&path).unwrap();
    std::os::unix::fs::symlink(&real, &path).unwrap();
    let link = SocketClient::connect_named(name).unwrap_err();

    assert_eq!(plain.kind(), ErrorKind::PermissionDenied);
    assert_eq!(link.kind(), ErrorKind::PermissionDenied);
}

/// Every typed helper arrives at a listening socket as one NDJSON line.
#[test]
fn socket_client_delivers_ndjson_messages() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("sub").join("test.sock");
    ensure_socket_dir(&sock).unwrap();
    let listener = UnixListener::bind(&sock).unwrap();

    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        BufReader::new(stream)
            .lines()
            .map(|l| parse_line(&l.unwrap()).unwrap())
            .collect::<Vec<_>>()
    });

    let mut client = SocketClient::connect(&sock).unwrap();
    client
        .hello(HelloMessage {
            app: Patch::Value("demo".into()),
            ..HelloMessage::default()
        })
        .unwrap();
    client
        .state(StateMessage::new(states::WORKING).title("Build"))
        .unwrap();
    client
        .event(EventMessage::new(states::HAPPY).title("Green"))
        .unwrap();
    client.set_pack("axo-lab").unwrap();
    client.quit().unwrap();
    drop(client);

    let received = server.join().unwrap();
    assert_eq!(received.len(), 5);
    assert!(matches!(received[0], Message::Hello(_)));
    assert!(matches!(received[1], Message::State(_)));
    assert!(matches!(received[2], Message::Event(_)));
    assert_eq!(
        received[3],
        Message::Pack {
            id: "axo-lab".into()
        }
    );
    assert_eq!(received[4], Message::Quit);
}

/// Missing socket directories are created private, level by level, and reuse is harmless.
#[test]
fn ensure_socket_dir_creates_private_directories() {
    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("a").join("b").join("test.sock");

    ensure_socket_dir(&sock).unwrap();
    ensure_socket_dir(&sock).unwrap();

    assert_eq!(dir_mode(&dir.path().join("a")), 0o700);
    assert_eq!(dir_mode(&dir.path().join("a").join("b")), 0o700);
}

/// An existing directory open to group or others is rejected and its mode is left unchanged.
#[test]
fn ensure_socket_dir_rejects_existing_permissive_parent() {
    let dir = tempfile::tempdir().unwrap();
    for mode in [0o755, 0o750, 0o705, 0o777] {
        let shared = dir.path().join(format!("shared-{mode:o}"));
        std::fs::create_dir(&shared).unwrap();
        std::fs::set_permissions(&shared, std::fs::Permissions::from_mode(mode)).unwrap();

        let err = ensure_socket_dir(&shared.join("test.sock")).unwrap_err();

        assert_eq!(err.kind(), ErrorKind::PermissionDenied, "mode {mode:o}");
        assert_eq!(dir_mode(&shared), mode);
    }
}

/// A symlink is never followed, even when it points at a private directory.
#[test]
fn ensure_socket_dir_rejects_symlinked_parent() {
    let dir = tempfile::tempdir().unwrap();
    let private = dir.path().join("private");
    ensure_socket_dir(&private.join("test.sock")).unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&private, &link).unwrap();

    let err = ensure_socket_dir(&link.join("test.sock")).unwrap_err();

    assert_eq!(err.kind(), ErrorKind::PermissionDenied);
    assert_eq!(dir_mode(&private), 0o700);
}

/// The sidecar receives hello, state, and quit lines and is reaped when dropped.
#[test]
fn sidecar_streams_hello_and_messages_and_exits_cleanly_on_drop() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("captured.ndjson");
    let ready = dir.path().join("ready");
    let script =
        "printf ok > \"$2\"; while IFS= read -r line; do printf '%s\n' \"$line\"; done > \"$1\"";

    let mut sidecar = Sidecar::spawn(
        SpawnConfig::new("/bin/sh")
            .args([
                "-c",
                script,
                "sh",
                out.to_str().unwrap(),
                ready.to_str().unwrap(),
            ])
            .hello(HelloMessage {
                app: Patch::Value("demo".into()),
                focus_pid: Patch::Value(123),
                ..HelloMessage::default()
            }),
    )
    .unwrap();
    wait_for_file(&ready);
    sidecar.state(StateMessage::new(states::WORKING)).unwrap();
    sidecar.quit().unwrap();
    drop(sidecar);

    let msgs = read_messages(&out);
    assert_eq!(msgs.len(), 3);
    assert!(matches!(msgs[0], Message::Hello(_)));
    assert!(matches!(msgs[1], Message::State(_)));
    assert_eq!(msgs[2], Message::Quit);
}

/// `focus_current_pid` adds this process to a hello and sends one even when none was configured.
#[test]
fn sidecar_focus_current_pid_fills_hello_focus_pid() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("captured.ndjson");
    let script = "IFS= read -r line && printf '%s\n' \"$line\" > \"$1\"";

    let mut sidecar = Sidecar::spawn(
        SpawnConfig::new("/bin/sh")
            .args(["-c", script, "sh", out.to_str().unwrap()])
            .focus_current_pid()
            .hello(HelloMessage {
                app: Patch::Value("demo".into()),
                ..HelloMessage::default()
            }),
    )
    .unwrap();
    wait_for_exit(&mut sidecar);
    drop(sidecar);

    let msgs = read_messages(&out);
    assert_eq!(
        msgs,
        vec![Message::Hello(HelloMessage {
            app: Patch::Value("demo".into()),
            focus_pid: Patch::Value(std::process::id()),
            ..HelloMessage::default()
        })]
    );
}

/// A child that ignores stdin EOF is given 500 ms, then killed and reaped.
#[test]
fn sidecar_drop_kills_child_that_ignores_stdin_eof() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("pid");
    let script = format!("echo $$ > '{}'; exec sleep 30", pid_file.display());
    let sidecar = Sidecar::spawn(SpawnConfig::new("/bin/sh").args(["-c", &script])).unwrap();
    let pid = wait_for_pid(&pid_file);

    let started = Instant::now();
    drop(sidecar);

    assert!(started.elapsed() >= Duration::from_millis(500));
    assert!(started.elapsed() < WAIT_LIMIT);
    assert!(!process_exists(pid));
}

/// `is_alive` turns false once the child exits, and later sends fail instead of hanging.
#[test]
fn sidecar_reports_exit_and_rejects_later_sends() {
    let mut sidecar = Sidecar::spawn(SpawnConfig::new("/bin/sh").args(["-c", "exit 0"])).unwrap();

    let deadline = Instant::now() + WAIT_LIMIT;
    while sidecar.is_alive() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }

    assert!(!sidecar.is_alive());
    assert!(sidecar.state(StateMessage::new(states::IDLE)).is_err());
}

/// Reads a capture file back into parsed protocol messages.
fn read_messages(path: &Path) -> Vec<Message> {
    let text = std::fs::read_to_string(path).unwrap();
    text.lines().filter_map(parse_line).collect()
}

/// Returns the permission bits of a directory.
fn dir_mode(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

/// Waits until `path` appears on disk.
fn wait_for_file(path: &Path) {
    let deadline = Instant::now() + WAIT_LIMIT;
    while !path.exists() {
        assert!(
            Instant::now() < deadline,
            "child never created {}",
            path.display()
        );
        thread::sleep(Duration::from_millis(10));
    }
}

/// Waits until the sidecar child exits on its own.
fn wait_for_exit(sidecar: &mut Sidecar) {
    let deadline = Instant::now() + WAIT_LIMIT;
    while sidecar.is_alive() {
        assert!(Instant::now() < deadline, "child never exited");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Waits until the child script has written its process ID.
fn wait_for_pid(pid_file: &Path) -> u32 {
    let deadline = Instant::now() + WAIT_LIMIT;
    loop {
        let pid = std::fs::read_to_string(pid_file)
            .ok()
            .and_then(|text| text.trim().parse().ok());
        if let Some(pid) = pid {
            return pid;
        }
        assert!(Instant::now() < deadline, "child never wrote its pid");
        thread::sleep(Duration::from_millis(10));
    }
}

/// Returns true while a process with this ID still exists.
fn process_exists(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .output()
        .unwrap()
        .status
        .success()
}
