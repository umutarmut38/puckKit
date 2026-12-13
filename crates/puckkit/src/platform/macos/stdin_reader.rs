//! Stdin reader that can be stopped, so that a run which ends leaves stdin to the next run.

use std::io::{self, BufReader, ErrorKind, Read};
use std::os::fd::RawFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use crate::transport::{TransportCommand, read_ndjson_stream};

/// How long the reader waits for input, in milliseconds, before it looks at its stop flag again.
const STOP_CHECK_MS: libc::c_int = 20;

/// Delivers the NDJSON lines of stdin until it is stopped, and stops and joins when dropped.
pub(super) struct StdinReader {
    /// Asks the thread to end.
    stop: Arc<AtomicBool>,
    /// The thread, until it is joined.
    thread: Option<JoinHandle<()>>,
}

/// A file descriptor whose reads give up once `stop` is set, which looks like the end of input.
struct StoppableFd {
    /// The descriptor to read; it stays open and belongs to the caller.
    fd: RawFd,
    /// Set when the reader has to end.
    stop: Arc<AtomicBool>,
}

impl StdinReader {
    /// Starts delivering the lines of stdin to `on_command`.
    pub(super) fn spawn(on_command: impl Fn(TransportCommand) + Send + 'static) -> Self {
        Self::spawn_on(libc::STDIN_FILENO, on_command)
    }

    /// Starts delivering the lines of `fd`, so that a test can use a pipe in place of stdin.
    fn spawn_on(fd: RawFd, on_command: impl Fn(TransportCommand) + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let source = StoppableFd {
            fd,
            stop: Arc::clone(&stop),
        };
        let thread = thread::spawn(move || read_until_stopped(source, on_command));
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for StdinReader {
    /// Stops the thread and waits for it, so that it reads nothing more from the descriptor.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // A panic of the thread was reported on stderr already.
            let _ = thread.join();
        }
    }
}

impl Read for StoppableFd {
    /// Waits for input in short steps, and reports the end of the input once `stop` is set.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let ready = wait_readable(self.fd)?;
            // Checked after the wait and before the read, so that the bytes still unread when the
            // reader is stopped stay in the descriptor for the next reader.
            if self.stop.load(Ordering::Acquire) {
                return Ok(0);
            }
            if ready {
                // `read_until` retries a read that a signal interrupted.
                return read_fd(self.fd, buf);
            }
        }
    }
}

/// Delivers every line of `source` and, if its input really ends, then `Eof`.
fn read_until_stopped(source: StoppableFd, on_command: impl Fn(TransportCommand)) {
    let stop = Arc::clone(&source.stop);
    read_ndjson_stream(BufReader::new(source), false, &on_command);
    // A stopped reader belongs to a run that is over, and nobody wants its end of input.
    if !stop.load(Ordering::Acquire) {
        on_command(TransportCommand::Eof);
    }
}

/// Waits up to `STOP_CHECK_MS` for `fd`, and returns whether a read, or its failure, is due.
///
/// A closed writer and an invalid descriptor count as due, so that the read reports them.
fn wait_readable(fd: RawFd) -> io::Result<bool> {
    let mut entry = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: `entry` is one live `pollfd`, which is the count of 1 that is passed.
    let ready = unsafe { libc::poll(&mut entry, 1, STOP_CHECK_MS) };
    if ready >= 0 {
        return Ok(ready > 0);
    }
    interrupted_as_not_ready(io::Error::last_os_error())
}

/// Reads what `fd` holds into `buf`, and returns 0 when its writers have closed.
fn read_fd(fd: RawFd, buf: &mut [u8]) -> io::Result<usize> {
    // SAFETY: `buf` is a live, writable slice of the length that is passed.
    let read = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
    usize::try_from(read).map_err(|_| io::Error::last_os_error())
}

/// Treats a wait that a signal interrupted as one that found no input, and fails on any other error.
fn interrupted_as_not_ready(err: io::Error) -> io::Result<bool> {
    if err.kind() == ErrorKind::Interrupted {
        Ok(false)
    } else {
        Err(err)
    }
}

/// Unit tests that use a real pipe in place of stdin.
#[cfg(test)]
#[path = "../../../tests/unit/platform/macos/stdin_reader.rs"]
mod tests;
