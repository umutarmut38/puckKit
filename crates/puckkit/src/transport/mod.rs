//! Command transports that deliver NDJSON wire messages from stdin or a Unix socket.

/// The single thread that serves every client of a Unix socket.
#[cfg(unix)]
mod reactor;

/// The bound Unix socket: its lock, stale socket recovery, and teardown.
#[cfg(unix)]
mod socket;

use std::io::{self, BufRead};
use std::path::PathBuf;
use std::str;
use std::thread;

use puck_client::{Message, parse_line};

/// The server of a Unix socket, before and while it accepts clients.
#[cfg(unix)]
pub use socket::{SocketHandle, UnixSocketServer};

/// What a transport delivers to the pet.
#[derive(Debug, Clone, PartialEq)]
pub enum TransportCommand {
    /// A valid wire message.
    Message(Message),
    /// The input stream ended.
    Eof,
}

/// Everything that can go wrong while binding a Unix socket.
#[derive(Debug, thiserror::Error)]
pub enum SocketError {
    /// Another daemon already listens on the socket.
    #[error("another daemon is already listening on {}", .0.display())]
    AlreadyRunning(PathBuf),
    /// The socket directory or file could not be prepared.
    #[error("socket error: {0}")]
    Io(io::Error),
}

/// Reads NDJSON from stdin on a background thread and ends with `Eof` when stdin closes.
pub fn spawn_stdin_reader<F>(on_cmd: F)
where
    F: Fn(TransportCommand) + Send + 'static,
{
    thread::spawn(move || read_ndjson_stream(io::stdin().lock(), true, on_cmd));
}

/// Delivers every valid line of `reader` to `on_cmd`, then `Eof` when `emit_eof` is set.
pub fn read_ndjson_stream<R: BufRead, F: FnMut(TransportCommand)>(
    reader: R,
    emit_eof: bool,
    mut on_cmd: F,
) {
    // Splitting on bytes keeps a line that is not UTF-8 from ending the stream; it is skipped.
    for line in reader.split(b'\n').map_while(Result::ok) {
        deliver_line(&line, &mut on_cmd);
    }
    if emit_eof {
        on_cmd(TransportCommand::Eof);
    }
}

/// Delivers `line` when it is a wire message, and says on stderr why it is skipped when not.
fn deliver_line(line: &[u8], on_cmd: &mut impl FnMut(TransportCommand)) {
    // Decoding strictly keeps replacement characters out of titles and ids.
    let Ok(text) = str::from_utf8(line) else {
        eprintln!("[puck] ignoring non-UTF-8 wire line");
        return;
    };
    if text.trim().is_empty() {
        return;
    }
    match parse_line(text) {
        Some(message) => on_cmd(TransportCommand::Message(message)),
        None => report_malformed_json(text),
    }
}

/// Logs a line that is not JSON; JSON that is no known message comes from a newer sender.
fn report_malformed_json(text: &str) {
    if serde_json::from_str::<serde_json::Value>(text).is_err() {
        eprintln!("[puck] ignoring malformed NDJSON line");
    }
}
