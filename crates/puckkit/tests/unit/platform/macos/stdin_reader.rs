//! Unit tests for the stdin reader, with a real pipe in place of stdin.

use std::fs::File;
use std::io::Write;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use puck_client::{Message, StateMessage};

use super::*;

/// Longest a test waits for the reader before it fails.
const PATIENCE: Duration = Duration::from_secs(5);

/// A `quit` line.
const QUIT_LINE: &[u8] = b"{\"v\":1,\"type\":\"quit\"}\n";

/// Creates a pipe, and returns its read end and its write end.
fn pipe() -> (OwnedFd, File) {
    let mut fds = [0; 2];
    // SAFETY: `fds` has room for the two descriptors that `pipe` fills in.
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    // SAFETY: `pipe` just created both descriptors, and nothing else owns them.
    unsafe { (OwnedFd::from_raw_fd(fds[0]), File::from_raw_fd(fds[1])) }
}

/// Starts a reader on `fd`, and returns it with the receiver of what it delivers.
fn read_from(fd: &OwnedFd) -> (StdinReader, Receiver<TransportCommand>) {
    let (tx, rx) = mpsc::channel();
    let reader = StdinReader::spawn_on(fd.as_raw_fd(), move |command| {
        let _ = tx.send(command);
    });
    (reader, rx)
}

/// Returns the next command that the reader delivers.
fn next(rx: &Receiver<TransportCommand>) -> TransportCommand {
    rx.recv_timeout(PATIENCE).expect("the reader delivers")
}

/// Returns a `state` message that carries `name`.
fn state(name: &str) -> TransportCommand {
    TransportCommand::Message(Message::State(StateMessage::new(name)))
}

/// Drops `reader` and fails unless that finishes in time, which means that its thread has ended.
fn drop_in_time(reader: StdinReader) {
    let (done_tx, done_rx) = mpsc::channel();
    thread::spawn(move || {
        drop(reader);
        let _ = done_tx.send(());
    });
    done_rx
        .recv_timeout(PATIENCE)
        .expect("dropping the reader joins its thread");
}

/// A reader that was dropped while the pipe stayed open reads nothing more, so that the reader of
/// the next run gets every later line, `quit` among them.
#[test]
fn dropping_the_reader_leaves_later_lines_to_the_next_reader() {
    let (read_end, mut write_end) = pipe();
    let (first, first_rx) = read_from(&read_end);
    write_end
        .write_all(b"{\"v\":1,\"type\":\"state\",\"state\":\"idle\"}\n")
        .unwrap();
    assert_eq!(next(&first_rx), state("idle"));

    drop_in_time(first);
    let (_second, second_rx) = read_from(&read_end);
    write_end
        .write_all(b"{\"v\":1,\"type\":\"state\",\"state\":\"working\"}\n")
        .unwrap();
    write_end.write_all(QUIT_LINE).unwrap();
    drop(write_end);

    assert_eq!(next(&second_rx), state("working"));
    assert_eq!(next(&second_rx), TransportCommand::Message(Message::Quit));
    assert_eq!(next(&second_rx), TransportCommand::Eof);
    // The first reader delivered nothing more, and in particular no end of input.
    assert_eq!(first_rx.try_recv(), Err(TryRecvError::Disconnected));
}

/// A line that arrives in pieces is delivered whole, and the end of the pipe ends the input after
/// a last line that has no newline.
#[test]
fn lines_in_pieces_arrive_whole_and_a_closed_pipe_ends_with_eof() {
    let (read_end, mut write_end) = pipe();
    let (_reader, rx) = read_from(&read_end);

    write_end.write_all(b"{\"v\":1,\"type\":\"qu").unwrap();
    // Long enough for the reader to read the first piece on its own.
    thread::sleep(2 * Duration::from_millis(STOP_CHECK_MS as u64));
    write_end
        .write_all(b"it\"}\n{\"v\":1,\"type\":\"quit\"}")
        .unwrap();
    drop(write_end);

    let quit = TransportCommand::Message(Message::Quit);
    assert_eq!(next(&rx), quit);
    assert_eq!(next(&rx), quit);
    assert_eq!(next(&rx), TransportCommand::Eof);
}
