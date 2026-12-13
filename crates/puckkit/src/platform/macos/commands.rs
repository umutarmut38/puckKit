//! Command delivery: moves commands from transport threads onto the main thread, for one run only.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use dispatch2::DispatchQueue;

use crate::config::RunError;
use crate::platform::CommandSource;
use crate::transport::{SocketHandle, TransportCommand, UnixSocketServer};

use super::stdin_reader::StdinReader;
use super::with_controller;

/// How long the forwarder waits for the host before it looks at its stop flag again.
const FORWARD_POLL: Duration = Duration::from_millis(50);

/// The run that deliveries on the main queue are for.
static RUNS: RunSlot = RunSlot::new();

/// Tells the runs of the pet apart, so that a command of an earlier run reaches no later one.
struct RunSlot {
    /// Id of the latest run that began; ids start at 1.
    last: AtomicU64,
    /// Id of the run that is active, or 0 when none is.
    active: AtomicU64,
}

/// A command source that is ready but does not deliver yet.
pub(super) enum Transport {
    /// Reads newline-delimited JSON from stdin.
    Stdio,
    /// A bound socket that is not accepting clients yet.
    Socket(UnixSocketServer),
    /// A channel that the host feeds.
    Receiver(mpsc::Receiver<TransportCommand>),
}

/// A started transport that delivers to one run until it is dropped.
///
/// Dropping it stops and joins every thread of the transport, and the run id refuses what was
/// still on its way to the main queue.
pub(super) struct Delivery {
    /// The run that the commands are for.
    run_id: u64,
    /// The stdin reader, kept so that dropping it leaves stdin to the next run.
    _stdin_reader: Option<StdinReader>,
    /// The served socket, kept so that dropping it joins its thread and unlinks the file.
    _socket: Option<SocketHandle>,
    /// The thread that forwards the host's channel, kept so that dropping it stops the thread.
    _forwarder: Option<Forwarder>,
}

/// A thread that forwards the host's channel until it is stopped.
struct Forwarder {
    /// Asks the thread to end.
    stop: Arc<AtomicBool>,
    /// The thread, until it is joined.
    thread: Option<JoinHandle<()>>,
}

impl Transport {
    /// Gets `source` ready, which binds the socket so that a busy socket fails before any window.
    pub(super) fn prepare(source: CommandSource) -> Result<Self, RunError> {
        match source {
            CommandSource::Stdio => Ok(Transport::Stdio),
            CommandSource::Socket(path) => UnixSocketServer::bind(path)
                .map(Transport::Socket)
                .map_err(RunError::Socket),
            CommandSource::Receiver(rx) => Ok(Transport::Receiver(rx)),
        }
    }

    /// Starts delivering commands for a new run; dropping the handle ends the run and the transport.
    pub(super) fn start(self) -> Delivery {
        let run_id = RUNS.begin();
        let on_command = move |command| deliver(run_id, command);
        let (stdin_reader, socket, forwarder) = match self {
            Transport::Stdio => (Some(StdinReader::spawn(on_command)), None, None),
            Transport::Socket(server) => (None, Some(server.spawn_accept_loop(on_command)), None),
            Transport::Receiver(rx) => (None, None, Some(Forwarder::spawn(rx, on_command))),
        };
        Delivery {
            run_id,
            _stdin_reader: stdin_reader,
            _socket: socket,
            _forwarder: forwarder,
        }
    }
}

impl Drop for Delivery {
    /// Ends the run first, so that nothing still on its way reaches a later run.
    fn drop(&mut self) {
        RUNS.end(self.run_id);
    }
}

impl Forwarder {
    /// Forwards `rx` to `deliver`, and treats a closed channel like the end of stdin.
    fn spawn(
        rx: mpsc::Receiver<TransportCommand>,
        deliver: impl Fn(TransportCommand) + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let thread_stop = Arc::clone(&stop);
        let thread = thread::spawn(move || forward_until_stopped(&rx, &thread_stop, deliver));
        Self {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Forwarder {
    /// Stops the thread and waits for it, which also drops the host's channel.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // A panic of the thread was reported on stderr already.
            let _ = thread.join();
        }
    }
}

impl RunSlot {
    /// Creates a slot with no run.
    const fn new() -> Self {
        Self {
            last: AtomicU64::new(0),
            active: AtomicU64::new(0),
        }
    }

    /// Starts a new run, which makes every earlier run stale, and returns its id.
    fn begin(&self) -> u64 {
        let id = self.last.fetch_add(1, Ordering::AcqRel) + 1;
        self.active.store(id, Ordering::Release);
        id
    }

    /// Ends run `id`, unless a newer run is active already.
    fn end(&self, id: u64) {
        let _ = self
            .active
            .compare_exchange(id, 0, Ordering::AcqRel, Ordering::Acquire);
    }

    /// Runs `f` only while `id` is the active run.
    fn if_active(&self, id: u64, f: impl FnOnce()) {
        if self.active.load(Ordering::Acquire) == id {
            f();
        }
    }
}

/// Hands `command` to the controller on the main thread, which is where AppKit must be used.
fn deliver(run_id: u64, command: TransportCommand) {
    DispatchQueue::main().exec_async(move || {
        // The queue may hold the command past the end of its run, and then nobody wants it.
        RUNS.if_active(run_id, || {
            with_controller(|controller| controller.handle_command(command));
        });
    });
}

/// Delivers what the host sends until `stop` is set, or until the host closes its channel.
fn forward_until_stopped(
    rx: &mpsc::Receiver<TransportCommand>,
    stop: &AtomicBool,
    deliver: impl Fn(TransportCommand),
) {
    while !stop.load(Ordering::Acquire) {
        match rx.recv_timeout(FORWARD_POLL) {
            Ok(command) => deliver(command),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                deliver(TransportCommand::Eof);
                return;
            }
        }
    }
}

/// Unit tests for the run guard and the cancellable forwarder.
#[cfg(test)]
#[path = "../../../tests/unit/platform/macos/commands.rs"]
mod tests;
