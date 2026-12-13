//! Integration tests for the `puck` command line: pack listing and the socket client subcommands.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use puck_client::{EventMessage, Message, StateMessage, Tone, ensure_socket_dir};
use puckkit::transport::{TransportCommand, UnixSocketServer};
use tempfile::tempdir;

/// Longest time a test waits for a command to arrive over a socket.
const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// Ids of the starter packs that `puck list` shows on a fresh home directory.
const STARTER_PACKS: [&str; 8] = [
    "cathode",
    "axo-lab",
    "kitsune-9",
    "mino-09",
    "ariadne",
    "corvus-x",
    "onibot",
    "bastet-v2",
];

/// Runs `puck` with `args` and an empty home that is also its temp directory.
fn puck(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_puck"))
        .args(args)
        .env("HOME", home)
        .env("TMPDIR", home)
        .env_remove("XDG_RUNTIME_DIR")
        .output()
        .expect("the puck binary runs")
}

/// Waits for the next message to arrive at the server.
fn next_message(rx: &Receiver<TransportCommand>) -> Message {
    match rx.recv_timeout(WAIT_LIMIT).expect("a command arrives") {
        TransportCommand::Message(message) => message,
        TransportCommand::Eof => panic!("a socket never reports end of input"),
    }
}

/// `puck list` names every starter pack and succeeds.
#[test]
fn puck_list_prints_all_eight_starter_packs() {
    let home = tempdir().unwrap();

    let output = puck(home.path(), &["list"]);

    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    for id in STARTER_PACKS {
        assert!(stdout.contains(id), "`{id}` is missing from:\n{stdout}");
    }
}

/// Each client subcommand sends exactly one NDJSON message with the flags it was given.
#[test]
fn puck_cli_client_subcommands_deliver_expected_ndjson_over_socket() {
    let home = tempdir().unwrap();
    let sock = home.path().join("run").join("puck.sock");
    let sock_arg = sock.to_str().unwrap();
    let (tx, rx) = mpsc::channel();
    let server = UnixSocketServer::bind(sock.clone()).unwrap();
    let _handle = server.spawn_accept_loop(move |cmd| {
        let _ = tx.send(cmd);
    });
    let invocations: [&[&str]; 4] = [
        &[
            "state",
            "working",
            "Running tests",
            "--detail",
            "3/5",
            "--tone",
            "info",
            "--socket",
            sock_arg,
        ],
        &[
            "event",
            "celebrate",
            "Green!",
            "--hold",
            "6",
            "--sticky",
            "--url",
            "https://example.com",
            "--socket",
            sock_arg,
        ],
        &["pack", "kitsune-9", "--socket", sock_arg],
        &["stop", "--socket", sock_arg],
    ];

    for args in invocations {
        let output = puck(home.path(), args);
        assert!(output.status.success(), "{args:?}: {output:?}");
    }

    let received: Vec<Message> = invocations.iter().map(|_| next_message(&rx)).collect();

    let expected = [
        Message::State(
            StateMessage::new("working")
                .title("Running tests")
                .detail("3/5")
                .tone(Tone::Info),
        ),
        Message::Event(
            EventMessage::new("celebrate")
                .title("Green!")
                .hold_secs(6)
                .sticky(true)
                .click_url("https://example.com"),
        ),
        Message::Pack {
            id: "kitsune-9".to_owned(),
        },
        Message::Quit,
    ];
    assert_eq!(received, expected);
}

/// A named target refuses a file that only sits where the socket should be, and reaches a daemon.
#[test]
fn puck_cli_named_target_refuses_a_plain_file_and_reaches_a_real_daemon() {
    let home = tempdir().unwrap();
    let owner = home.path().metadata().unwrap().uid();
    let sock = home.path().join(format!("puck-{owner}")).join("named.sock");
    ensure_socket_dir(&sock).unwrap();
    fs::write(&sock, "not a socket").unwrap();
    let args = ["state", "working", "--name", "named"];

    let refused = puck(home.path(), &args);

    assert!(!refused.status.success(), "{refused:?}");
    let stderr = String::from_utf8(refused.stderr).unwrap();
    assert!(stderr.contains("is not a socket"), "{stderr}");
    fs::remove_file(&sock).unwrap();
    let (tx, rx) = mpsc::channel();
    let server = UnixSocketServer::bind(sock).unwrap();
    let _handle = server.spawn_accept_loop(move |cmd| {
        let _ = tx.send(cmd);
    });

    let accepted = puck(home.path(), &args);

    assert!(accepted.status.success(), "{accepted:?}");
    assert_eq!(
        next_message(&rx),
        Message::State(StateMessage::new("working"))
    );
}

/// A click URL that is not `http(s)` is refused before anything is sent to the daemon.
#[test]
fn puck_rejects_unsafe_click_url_on_cli() {
    let home = tempdir().unwrap();
    let sock = home.path().join("run").join("puck.sock");
    let (tx, rx) = mpsc::channel();
    let server = UnixSocketServer::bind(sock.clone()).unwrap();
    let _handle = server.spawn_accept_loop(move |cmd| {
        let _ = tx.send(cmd);
    });
    let sock_arg = sock.to_str().unwrap();

    for subcommand in ["state", "event"] {
        let args = [
            subcommand,
            "working",
            "--url",
            "file:///etc/passwd",
            "--socket",
            sock_arg,
        ];

        let output = puck(home.path(), &args);

        assert!(!output.status.success(), "{subcommand}: {output:?}");
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("http"), "{subcommand} stderr: {stderr}");
        assert!(stderr.contains("file:///etc/passwd"), "{stderr}");
    }
    assert!(
        rx.recv_timeout(Duration::from_millis(300)).is_err(),
        "nothing reaches the daemon"
    );
}
