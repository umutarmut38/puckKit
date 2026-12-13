//! Socket reactor: one thread polls the listener and every client, so lines arrive in order.

use std::io::{self, ErrorKind, Read};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use super::{TransportCommand, deliver_line};

/// Milliseconds one `poll` waits; it bounds how late the reactor notices a shutdown.
const POLL_TIMEOUT_MS: libc::c_int = 10;

/// Pause after a failed `accept` or `poll`, so a persistent error cannot spin the reactor.
const ERROR_BACKOFF: Duration = Duration::from_millis(100);

/// Bytes read from one client at a time.
const READ_CHUNK_BYTES: usize = 8 * 1024;

/// Longest line a client may send; a client that sends more without a newline is dropped.
const MAX_LINE_BYTES: usize = 1024 * 1024;

/// A connected client and the start of the line that has not ended yet.
struct Client {
    /// Non-blocking stream to the client.
    stream: UnixStream,
    /// Bytes received since the last newline.
    pending: Vec<u8>,
}

/// Whether a client stays connected after it was read.
#[derive(Debug, PartialEq, Eq)]
enum ClientStatus {
    /// The client may send more.
    Open,
    /// The client left, failed, or was cut off.
    Closed,
}

/// What `poll` found: whether the listener has a connection waiting, and which clients have input.
struct Readiness {
    /// A connection waits to be accepted.
    listener: bool,
    /// One flag per client, in the order of the client list.
    clients: Vec<bool>,
}

/// Serves `listener` and its clients until `stop` is set, then closes them all.
pub(super) fn serve<F>(listener: UnixListener, stop: &AtomicBool, mut on_cmd: F)
where
    F: FnMut(TransportCommand),
{
    let mut clients: Vec<Client> = Vec::new();
    while !stop.load(Ordering::Acquire) {
        let ready = wait_for_input(&listener, &clients);
        // Clients go first and in connection order; a client accepted now is read on the next pass.
        read_ready_clients(&mut clients, &ready.clients, &mut on_cmd);
        if ready.listener {
            accept_waiting_clients(&listener, &mut clients);
        }
    }
}

/// Waits for input on the listener or any client, for at most one poll interval.
fn wait_for_input(listener: &UnixListener, clients: &[Client]) -> Readiness {
    let descriptors = std::iter::once(listener.as_raw_fd())
        .chain(clients.iter().map(|client| client.stream.as_raw_fd()));
    let mut polled: Vec<libc::pollfd> = descriptors.map(poll_for_input).collect();
    // SAFETY: `polled` holds `polled.len()` initialized entries that `poll` fills in.
    let status = unsafe {
        libc::poll(
            polled.as_mut_ptr(),
            polled.len() as libc::nfds_t,
            POLL_TIMEOUT_MS,
        )
    };
    if status < 0 {
        report_poll_error(&io::Error::last_os_error());
        return Readiness::nothing(clients.len());
    }
    // A hang-up or an error also counts: reading is what shows the client has gone.
    let mut events = polled.iter().map(|entry| entry.revents != 0);
    Readiness {
        listener: events.next().unwrap_or(false),
        clients: events.collect(),
    }
}

/// Builds the `poll` entry that asks whether `fd` has input.
fn poll_for_input(fd: RawFd) -> libc::pollfd {
    libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }
}

/// Reads each client that has input, in connection order, and forgets the ones that closed.
fn read_ready_clients<F: FnMut(TransportCommand)>(
    clients: &mut Vec<Client>,
    ready: &[bool],
    on_cmd: &mut F,
) {
    let mut ready = ready.iter();
    clients.retain_mut(|client| {
        let has_input = ready.next().copied().unwrap_or(false);
        !has_input || client.read_available(on_cmd) == ClientStatus::Open
    });
}

/// Accepts every connection that waits, so connections join in the order they were made.
fn accept_waiting_clients(listener: &UnixListener, clients: &mut Vec<Client>) {
    loop {
        match listener.accept() {
            Ok((stream, _)) => add_client(stream, clients),
            Err(err) if err.kind() == ErrorKind::WouldBlock => return,
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(err) => return report_accept_error(&err),
        }
    }
}

/// Starts serving an accepted stream, or reports why it cannot be.
fn add_client(stream: UnixStream, clients: &mut Vec<Client>) {
    // Some systems let an accepted socket inherit the blocking mode of the listener.
    match stream.set_nonblocking(true) {
        Ok(()) => clients.push(Client {
            stream,
            pending: Vec::new(),
        }),
        Err(err) => report_accept_error(&err),
    }
}

impl Readiness {
    /// Returns a result in which no descriptor has input.
    fn nothing(client_count: usize) -> Self {
        Self {
            listener: false,
            clients: vec![false; client_count],
        }
    }
}

impl Client {
    /// Reads what the client has sent and delivers the lines that are complete.
    fn read_available<F: FnMut(TransportCommand)>(&mut self, on_cmd: &mut F) -> ClientStatus {
        let mut chunk = [0; READ_CHUNK_BYTES];
        match self.stream.read(&mut chunk) {
            Ok(0) => self.finish(on_cmd),
            Ok(count) => self.receive(&chunk[..count], on_cmd),
            Err(err) if matches!(err.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => {
                ClientStatus::Open
            }
            Err(err) => close_after_error(&err),
        }
    }

    /// Adds received bytes and delivers each line they complete, in the order they arrived.
    fn receive<F: FnMut(TransportCommand)>(
        &mut self,
        bytes: &[u8],
        on_cmd: &mut F,
    ) -> ClientStatus {
        self.pending.extend_from_slice(bytes);
        let mut start = 0;
        while let Some(length) = self.pending[start..].iter().position(|&byte| byte == b'\n') {
            deliver_line(&self.pending[start..start + length], on_cmd);
            start += length + 1;
        }
        self.pending.drain(..start);
        if self.pending.len() > MAX_LINE_BYTES {
            return close_after_long_line();
        }
        ClientStatus::Open
    }

    /// Delivers the last line of a client that left without ending it with a newline.
    fn finish<F: FnMut(TransportCommand)>(&mut self, on_cmd: &mut F) -> ClientStatus {
        deliver_line(&self.pending, on_cmd);
        ClientStatus::Closed
    }
}

/// Logs a failed read and gives up on the client.
fn close_after_error(err: &io::Error) -> ClientStatus {
    eprintln!("[puck] client read failed: {err}");
    ClientStatus::Closed
}

/// Logs a line that never ends and gives up on the client.
fn close_after_long_line() -> ClientStatus {
    eprintln!("[puck] closing a client whose line is longer than {MAX_LINE_BYTES} bytes");
    ClientStatus::Closed
}

/// Logs a failed `accept` and backs off before the next one.
fn report_accept_error(err: &io::Error) {
    eprintln!("[puck] accept failed: {err}");
    thread::sleep(ERROR_BACKOFF);
}

/// Logs a failed `poll`, except for a signal that interrupted it, and backs off.
fn report_poll_error(err: &io::Error) {
    if err.kind() == ErrorKind::Interrupted {
        return;
    }
    eprintln!("[puck] poll failed: {err}");
    thread::sleep(ERROR_BACKOFF);
}
