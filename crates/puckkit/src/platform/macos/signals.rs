//! Stop signals: SIGINT and SIGTERM end the pet, and the handlers they replaced come back after.

use std::mem;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};

/// Signals that end the pet, so that `run` returns and a socket is unlinked.
const STOP_SIGNALS: [libc::c_int; 2] = [libc::SIGINT, libc::SIGTERM];

/// Set by the stop handler, and polled by the tick timer.
static STOP_SIGNALLED: AtomicBool = AtomicBool::new(false);

/// Routes the stop signals to the pet until it is dropped, then gives back the earlier handlers.
pub(super) struct StopSignals {
    /// Each signal that was taken over, with the action it had before.
    previous: Vec<(libc::c_int, libc::sigaction)>,
}

impl StopSignals {
    /// Takes over SIGINT and SIGTERM.
    pub(super) fn install() -> Self {
        Self::install_for(&STOP_SIGNALS)
    }

    /// Takes over `signals`, and forgets a stop signal that nobody handled in an earlier run.
    fn install_for(signals: &[libc::c_int]) -> Self {
        STOP_SIGNALLED.store(false, Ordering::Release);
        let previous = signals
            .iter()
            .filter_map(|&signal| replace(signal))
            .collect();
        Self { previous }
    }
}

impl Drop for StopSignals {
    fn drop(&mut self) {
        for (signal, action) in self.previous.iter().rev() {
            // SAFETY: `action` was filled in by `sigaction` for this signal.
            unsafe { libc::sigaction(*signal, action, ptr::null_mut()) };
        }
    }
}

/// Returns whether a stop signal arrived since the last call.
pub(super) fn take_stop_signal() -> bool {
    STOP_SIGNALLED.swap(false, Ordering::AcqRel)
}

/// Notes that a stop signal arrived.
extern "C" fn on_stop_signal(_signal: libc::c_int) {
    STOP_SIGNALLED.store(true, Ordering::Release);
}

/// Installs the stop handler for `signal` and returns the action it had, or `None` on failure.
fn replace(signal: libc::c_int) -> Option<(libc::c_int, libc::sigaction)> {
    // SAFETY: an all-zero `sigaction` is a valid value, and `sigemptyset` fills in its mask.
    let mut action: libc::sigaction = unsafe { mem::zeroed() };
    action.sa_sigaction = on_stop_signal as *const () as libc::sighandler_t;
    action.sa_flags = libc::SA_RESTART;
    unsafe { libc::sigemptyset(&mut action.sa_mask) };
    let mut previous: libc::sigaction = unsafe { mem::zeroed() };
    // SAFETY: both pointers refer to live values, and the handler only stores to an atomic,
    // which is async-signal-safe.
    let status = unsafe { libc::sigaction(signal, &action, &mut previous) };
    (status == 0).then_some((signal, previous))
}

/// Unit tests for taking over and giving back the handlers.
#[cfg(test)]
#[path = "../../../tests/unit/platform/macos/signals.rs"]
mod tests;
