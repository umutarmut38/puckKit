//! Unit tests for taking over the stop signals and giving the earlier handlers back.
//!
//! They use SIGUSR1 and SIGUSR2, which nothing else in the test process raises, and run one at a
//! time because the stop flag is shared.

use std::sync::atomic::AtomicUsize;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::*;

/// Keeps the tests that touch the shared stop flag from running side by side.
static SERIAL: Mutex<()> = Mutex::new(());

/// Counts the calls of `earlier_handler`.
static EARLIER_CALLS: AtomicUsize = AtomicUsize::new(0);

/// A handler that was in place before the pet took over.
extern "C" fn earlier_handler(_signal: libc::c_int) {
    EARLIER_CALLS.fetch_add(1, Ordering::SeqCst);
}

/// Waits for the other signal tests to finish.
fn serial() -> MutexGuard<'static, ()> {
    SERIAL.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Returns the handler address that `signal` has now.
fn handler_of(signal: libc::c_int) -> libc::sighandler_t {
    // SAFETY: a null new action only reads the current one into the zeroed `current`.
    let mut current: libc::sigaction = unsafe { mem::zeroed() };
    unsafe { libc::sigaction(signal, ptr::null(), &mut current) };
    current.sa_sigaction
}

/// Makes `earlier_handler` the handler of `signal` and returns the action it replaced.
fn set_earlier_handler(signal: libc::c_int) -> libc::sigaction {
    // SAFETY: the zeroed action is completed with a handler and an empty mask before use.
    let mut action: libc::sigaction = unsafe { mem::zeroed() };
    action.sa_sigaction = earlier_handler as *const () as libc::sighandler_t;
    unsafe { libc::sigemptyset(&mut action.sa_mask) };
    let mut replaced: libc::sigaction = unsafe { mem::zeroed() };
    unsafe { libc::sigaction(signal, &action, &mut replaced) };
    replaced
}

/// Sends `signal` to this thread, which handles it before `raise` returns.
fn raise(signal: libc::c_int) {
    // SAFETY: only the handlers installed by these tests can run.
    unsafe { libc::raise(signal) };
}

/// While the guard lives the stop handler gets the signal, and dropping it brings the earlier
/// handler back so that a signal reaches the caller again.
#[test]
fn dropping_the_guard_restores_the_earlier_handler() {
    let _serial = serial();
    EARLIER_CALLS.store(0, Ordering::SeqCst);
    let original = set_earlier_handler(libc::SIGUSR1);
    let earlier = handler_of(libc::SIGUSR1);

    let guard = StopSignals::install_for(&[libc::SIGUSR1]);
    raise(libc::SIGUSR1);

    assert!(take_stop_signal());
    assert_eq!(EARLIER_CALLS.load(Ordering::SeqCst), 0);
    assert_ne!(handler_of(libc::SIGUSR1), earlier);

    drop(guard);
    raise(libc::SIGUSR1);

    assert_eq!(handler_of(libc::SIGUSR1), earlier);
    assert_eq!(EARLIER_CALLS.load(Ordering::SeqCst), 1);
    assert!(!take_stop_signal());
    // SAFETY: `original` was returned by `sigaction` for this signal.
    unsafe { libc::sigaction(libc::SIGUSR1, &original, ptr::null_mut()) };
}

/// A signal that had the default disposition has it again after the guard is gone.
#[test]
fn default_disposition_comes_back() {
    let _serial = serial();

    let guard = StopSignals::install_for(&[libc::SIGUSR2]);
    assert_ne!(handler_of(libc::SIGUSR2), libc::SIG_DFL);
    drop(guard);

    assert_eq!(handler_of(libc::SIGUSR2), libc::SIG_DFL);
}

/// A stop signal that was never handled does not end the next run.
#[test]
fn install_forgets_a_stale_stop_signal() {
    let _serial = serial();
    STOP_SIGNALLED.store(true, Ordering::SeqCst);

    let _guard = StopSignals::install_for(&[libc::SIGUSR2]);

    assert!(!take_stop_signal());
}
