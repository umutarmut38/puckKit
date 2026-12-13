//! Integration tests for the NDJSON stream reader and the Unix socket server.

use std::fs;
use std::io::{Cursor, ErrorKind, Read, Write};
use std::os::unix::fs::{FileTypeExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use puck_client::{Message, SocketClient, StateMessage, ensure_socket_dir};
use puckkit::transport::{
    SocketError, SocketHandle, TransportCommand, UnixSocketServer, read_ndjson_stream,
};
use tempfile::{TempDir, tempdir};

/// Longest time a test waits for a command to arrive over a socket.
const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// How long a test waits to be sure that no further command arrives.
const QUIET_PERIOD: Duration = Duration::from_millis(200);

/// Stale sockets that the bind race test lets two daemons fight over.
const RACE_ROUNDS: usize = 25;

/// Clients that the ordering test connects one after the other.
const SEQUENTIAL_CLIENTS: usize = 20;

/// Builds a `state` message that carries `state` and nothing else.
fn state(name: &str) -> Message {
    Message::State(StateMessage::new(name))
}

/// Returns a socket path inside a private directory below `dir`, as `puck serve` creates them.
fn private_socket_path(dir: &TempDir) -> PathBuf {
    let path = dir.path().join("run").join("puck.sock");
    ensure_socket_dir(&path).unwrap();
    path
}

/// Binds `path`, starts accepting, and returns the handle with the receiver of all commands.
fn serve(path: &Path) -> (SocketHandle, Receiver<TransportCommand>) {
    let (tx, rx) = mpsc::channel();
    let server = UnixSocketServer::bind(path.to_path_buf()).unwrap();
    let handle = server.spawn_accept_loop(move |cmd| {
        let _ = tx.send(cmd);
    });
    (handle, rx)
}

/// Waits for the next command to arrive.
fn next(rx: &Receiver<TransportCommand>) -> TransportCommand {
    rx.recv_timeout(WAIT_LIMIT).expect("a command arrives")
}

/// Valid lines become messages, invalid lines are skipped, and `Eof` ends the stream on request.
#[test]
fn stream_reader_emits_valid_lines_skips_invalid_ones_and_reports_eof() {
    let input = concat!(
        "{\"v\":1,\"type\":\"state\",\"state\":\"working\"}\n",
        "not json\n",
        "\n",
        "{\"v\":2,\"type\":\"state\",\"state\":\"future\"}\n",
        "\u{1}\u{2}\n",
        "{\"v\":1,\"type\":\"quit\"}\r\n",
        "{\"v\":1,\"type\":\"state\",\"state\":\"idle\"}",
    );
    let mut commands = Vec::new();

    read_ndjson_stream(Cursor::new(input), true, |cmd| commands.push(cmd));

    assert_eq!(
        commands,
        [
            TransportCommand::Message(state("working")),
            TransportCommand::Message(Message::Quit),
            TransportCommand::Message(state("idle")),
            TransportCommand::Eof,
        ]
    );
}

/// Bytes that are not UTF-8 spoil only their own line, and `Eof` is silent when not requested.
#[test]
fn stream_reader_survives_invalid_utf8_and_omits_eof_on_request() {
    let mut input = vec![0xff, 0xfe, b'\n'];
    input.extend(b"{\"v\":1,\"type\":\"quit\"}\n");
    let mut commands = Vec::new();

    read_ndjson_stream(Cursor::new(input), false, |cmd| commands.push(cmd));

    assert_eq!(commands, [TransportCommand::Message(Message::Quit)]);
}

/// Invalid UTF-8 inside a string field rejects the whole line instead of becoming `U+FFFD`.
#[test]
fn stream_reader_rejects_invalid_utf8_inside_a_string_field() {
    let mut input = b"{\"v\":1,\"type\":\"state\",\"state\":\"wor".to_vec();
    input.extend([0xff, 0xfe]);
    input.extend(b"king\"}\n");
    let mut commands = Vec::new();

    read_ndjson_stream(Cursor::new(input), false, |cmd| commands.push(cmd));

    assert_eq!(commands, []);
}

/// A stale socket is replaced, a live daemon is respected, and dropping the handle unlinks it.
#[test]
fn unix_socket_server_recovers_stale_socket_and_rejects_live_daemon() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    drop(UnixListener::bind(&path).unwrap());
    assert!(path.exists(), "the dropped listener leaves a stale file");

    let (handle, rx) = serve(&path);
    let second = UnixSocketServer::bind(path.clone());

    assert!(matches!(second, Err(SocketError::AlreadyRunning(ref busy)) if *busy == path));
    assert!(
        path.exists(),
        "the live socket must survive the failed bind"
    );

    for name in ["one", "two", "three"] {
        let mut client = SocketClient::connect(&path).unwrap();
        client.state(StateMessage::new(name)).unwrap();
        drop(client);
        assert_eq!(next(&rx), TransportCommand::Message(state(name)));
    }

    drop(handle);

    assert!(!path.exists(), "dropping the handle unlinks the socket");
    assert!(SocketClient::connect(&path).is_err());
}

/// A client that stays connected does not stop other clients from being served.
#[test]
fn persistent_client_does_not_block_later_clients() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    let (handle, rx) = serve(&path);

    let mut persistent = SocketClient::connect(&path).unwrap();
    persistent.state(StateMessage::new("working")).unwrap();
    assert_eq!(next(&rx), TransportCommand::Message(state("working")));

    let mut short_lived = SocketClient::connect(&path).unwrap();
    short_lived.state(StateMessage::new("happy")).unwrap();
    short_lived.quit().unwrap();
    drop(short_lived);
    assert_eq!(next(&rx), TransportCommand::Message(state("happy")));
    assert_eq!(next(&rx), TransportCommand::Message(Message::Quit));

    persistent.state(StateMessage::new("idle")).unwrap();
    assert_eq!(next(&rx), TransportCommand::Message(state("idle")));

    drop(handle);
    assert!(!path.exists());
}

/// Dropping the handle closes a client that is still connected and silences its callbacks.
#[test]
fn dropping_the_handle_closes_a_served_persistent_client() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    let (handle, rx) = serve(&path);
    let mut persistent = UnixStream::connect(&path).unwrap();
    persistent.set_read_timeout(Some(WAIT_LIMIT)).unwrap();
    persistent
        .write_all(b"{\"v\":1,\"type\":\"state\",\"state\":\"working\"}\n")
        .unwrap();
    assert_eq!(next(&rx), TransportCommand::Message(state("working")));

    drop(handle);

    assert!(!path.exists());
    assert_eq!(
        persistent.read(&mut [0; 8]).unwrap(),
        0,
        "the server closed the client"
    );
    let _ = persistent.write_all(b"{\"v\":1,\"type\":\"quit\"}\n");
    assert_eq!(
        rx.try_recv(),
        Err(TryRecvError::Disconnected),
        "no thread keeps the callback after the drop"
    );
}

/// Dropping the handle still ends the reactor thread when someone already removed the socket file.
#[test]
fn dropping_the_handle_ends_the_accept_thread_after_the_socket_file_is_removed() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    let (handle, rx) = serve(&path);
    fs::remove_file(&path).unwrap();

    drop(handle);

    assert_eq!(
        rx.try_recv(),
        Err(TryRecvError::Disconnected),
        "no thread keeps the callback after the drop"
    );
}

/// Missing parent directories are created private.
#[test]
fn bind_creates_missing_directories_private() {
    let dir = tempdir().unwrap();
    let nested = dir.path().join("a").join("b").join("puck.sock");

    let server = UnixSocketServer::bind(nested.clone()).unwrap();

    assert_eq!(server.path(), nested);
    assert!(
        fs::symlink_metadata(&nested)
            .unwrap()
            .file_type()
            .is_socket()
    );
    let mode = fs::metadata(nested.parent().unwrap())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
}

/// A file that is not a socket is reported and never deleted.
#[test]
fn bind_refuses_to_delete_a_plain_file() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    fs::write(&path, "keep me").unwrap();

    let refused = UnixSocketServer::bind(path.clone());

    assert!(
        matches!(refused, Err(SocketError::Io(ref err)) if err.kind() == ErrorKind::AlreadyExists)
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "keep me");
}

/// A socket directory that others can enter is rejected before anything is bound.
#[test]
fn bind_rejects_a_socket_directory_open_to_others() {
    let dir = tempdir().unwrap();
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o755)).unwrap();

    let result = UnixSocketServer::bind(dir.path().join("puck.sock"));

    assert!(matches!(result, Err(SocketError::Io(_))));
}

/// Lines that are malformed, not UTF-8, or split across writes never spoil their neighbours.
#[test]
fn socket_clients_skip_bad_lines_and_reassemble_split_ones() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    let (handle, rx) = serve(&path);
    let mut client = UnixStream::connect(&path).unwrap();
    let writes: [&[u8]; 3] = [
        b"{\"v\":1,\"type\":\"state\",\"state\":\"one\"}\n{broken\n",
        b"{\"v\":1,\"type\":\"state\",\"state\":\"w\xffx\"}\n{\"v\":1,\"type\":\"sta",
        b"te\",\"state\":\"two\"}\n",
    ];

    for write in writes {
        client.write_all(write).unwrap();
        // Lets the server read each part on its own, so the split line is rebuilt from two reads.
        thread::sleep(Duration::from_millis(30));
    }

    assert_eq!(next(&rx), TransportCommand::Message(state("one")));
    assert_eq!(next(&rx), TransportCommand::Message(state("two")));
    assert!(
        rx.recv_timeout(QUIET_PERIOD).is_err(),
        "bad lines add nothing"
    );
    drop(handle);
}

/// A client that never ends its line is cut off once the line is too long, and nobody else is.
#[test]
fn socket_drops_a_client_whose_line_never_ends() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    let (handle, rx) = serve(&path);
    let mut endless = UnixStream::connect(&path).unwrap();

    let _ = endless.write_all(&vec![b'a'; 2 * 1024 * 1024]);
    let _ = endless.write_all(b"\n{\"v\":1,\"type\":\"quit\"}\n");

    let mut other = SocketClient::connect(&path).unwrap();
    other.state(StateMessage::new("fine")).unwrap();
    assert_eq!(next(&rx), TransportCommand::Message(state("fine")));
    assert!(
        rx.recv_timeout(QUIET_PERIOD).is_err(),
        "the cut-off client delivers nothing"
    );
    drop(handle);
}

/// Clients that connect and send one after the other arrive in that order, beside a silent one.
#[test]
fn sequential_clients_arrive_in_order_beside_a_quiet_persistent_client() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    let (handle, rx) = serve(&path);
    let _quiet = SocketClient::connect(&path).unwrap();

    for index in 0..SEQUENTIAL_CLIENTS {
        let mut client = SocketClient::connect(&path).unwrap();
        client
            .state(StateMessage::new(format!("step-{index}")))
            .unwrap();
    }

    for index in 0..SEQUENTIAL_CLIENTS {
        assert_eq!(
            next(&rx),
            TransportCommand::Message(state(&format!("step-{index}")))
        );
    }
    drop(handle);
}

/// Two daemons that find the same stale socket at once cannot both take it over.
#[test]
fn racing_binds_on_a_stale_socket_have_exactly_one_winner() {
    for _ in 0..RACE_ROUNDS {
        let dir = tempdir().unwrap();
        let path = private_socket_path(&dir);
        drop(UnixListener::bind(&path).unwrap());
        let start = Arc::new(Barrier::new(2));
        let racers: Vec<_> = (0..2)
            .map(|_| {
                let (path, start) = (path.clone(), Arc::clone(&start));
                thread::spawn(move || {
                    start.wait();
                    UnixSocketServer::bind(path)
                })
            })
            .collect();

        let (winners, losers): (Vec<_>, Vec<_>) = racers
            .into_iter()
            .map(|racer| racer.join().unwrap())
            .partition(Result::is_ok);

        assert_eq!(winners.len(), 1);
        assert!(matches!(losers[0], Err(SocketError::AlreadyRunning(ref busy)) if *busy == path));
        let winner = winners.into_iter().next().unwrap().unwrap();
        let (tx, rx) = mpsc::channel();
        let handle = winner.spawn_accept_loop(move |cmd| {
            let _ = tx.send(cmd);
        });
        let mut client = SocketClient::connect(&path).unwrap();
        client.state(StateMessage::new("alive")).unwrap();
        assert_eq!(next(&rx), TransportCommand::Message(state("alive")));
        drop(handle);
    }
}

/// A live listener that holds no lock, such as an older daemon, is still found and respected.
#[test]
fn bind_rejects_a_live_listener_that_holds_no_lock() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    let _live = UnixListener::bind(&path).unwrap();

    let result = UnixSocketServer::bind(path.clone());

    assert!(matches!(result, Err(SocketError::AlreadyRunning(ref busy)) if *busy == path));
    assert!(UnixStream::connect(&path).is_ok(), "the live socket stays");
}

/// The lock ends with the daemon, so the next daemon can bind the same path.
#[test]
fn bind_succeeds_again_after_the_previous_daemon_ended() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    drop(serve(&path));

    let (handle, rx) = serve(&path);
    let mut client = SocketClient::connect(&path).unwrap();
    client.state(StateMessage::new("again")).unwrap();

    assert_eq!(next(&rx), TransportCommand::Message(state("again")));
    drop(handle);
}

/// A socket that someone else bound at the path in the meantime is not unlinked by the old handle.
#[test]
fn dropping_the_handle_keeps_a_socket_that_replaced_its_own() {
    let dir = tempdir().unwrap();
    let path = private_socket_path(&dir);
    let (handle, _rx) = serve(&path);
    fs::remove_file(&path).unwrap();
    let replacement = UnixListener::bind(&path).unwrap();

    drop(handle);

    let file_type = fs::symlink_metadata(&path).unwrap().file_type();
    assert!(file_type.is_socket(), "the replacement is still there");
    let client = UnixStream::connect(&path).unwrap();
    drop(client);
    assert!(replacement.accept().is_ok(), "and it still accepts clients");
}
