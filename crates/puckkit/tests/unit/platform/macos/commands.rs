//! Unit tests for the run guard and the cancellable forwarder that keep an old run's commands from
//! reaching a later run.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use puck_client::Message;

use super::*;

/// Commands that a run received.
type Log = Arc<Mutex<Vec<TransportCommand>>>;

/// Longest a test waits for a thread before it fails.
const PATIENCE: Duration = Duration::from_secs(5);

/// Creates an empty log.
fn new_log() -> Log {
    Arc::new(Mutex::new(Vec::new()))
}

/// Returns a delivery that records into `log` only while `id` is the active run of `slot`,
/// like the main-queue block of `deliver`, and counts every attempt in `attempts`.
fn guarded(
    slot: &Arc<RunSlot>,
    id: u64,
    log: &Log,
    attempts: &Arc<AtomicU64>,
) -> impl Fn(TransportCommand) + Send + 'static {
    let (slot, log, attempts) = (Arc::clone(slot), Arc::clone(log), Arc::clone(attempts));
    move |command| {
        attempts.fetch_add(1, Ordering::SeqCst);
        slot.if_active(id, || log.lock().unwrap().push(command));
    }
}

/// Waits until `done` holds.
fn wait_until(done: impl Fn() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "timed out");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Returns a copy of what `log` holds.
fn commands(log: &Log) -> Vec<TransportCommand> {
    log.lock().unwrap().clone()
}

/// Returns whether `id` is the active run of `slot`.
fn runs_for(slot: &RunSlot, id: u64) -> bool {
    let mut ran = false;
    slot.if_active(id, || ran = true);
    ran
}

/// A newer run makes the earlier run stale, and a stale run cannot end the newer one.
#[test]
fn a_newer_run_makes_the_earlier_run_stale() {
    let slot = RunSlot::new();
    let first = slot.begin();
    assert!(runs_for(&slot, first));

    let second = slot.begin();
    assert_ne!(first, second);
    assert!(!runs_for(&slot, first));
    assert!(runs_for(&slot, second));

    slot.end(first);
    assert!(runs_for(&slot, second));

    slot.end(second);
    assert!(!runs_for(&slot, second));
}

/// The forwarder passes commands on and reports a closed channel as the end of the input.
#[test]
fn forwarder_delivers_commands_and_reports_a_closed_channel_as_eof() {
    let slot = Arc::new(RunSlot::new());
    let id = slot.begin();
    let (log, attempts) = (new_log(), Arc::new(AtomicU64::new(0)));
    let (tx, rx) = mpsc::channel();
    let _forwarder = Forwarder::spawn(rx, guarded(&slot, id, &log, &attempts));

    tx.send(TransportCommand::Message(Message::Quit)).unwrap();
    drop(tx);

    wait_until(|| commands(&log).len() == 2);
    assert_eq!(
        commands(&log),
        [
            TransportCommand::Message(Message::Quit),
            TransportCommand::Eof
        ]
    );
}

/// Dropping the forwarder joins its thread, which drops the host's channel so that the host's
/// sends fail instead of queueing up for a run that is over.
#[test]
fn dropping_the_forwarder_stops_its_thread_and_closes_the_channel() {
    let slot = Arc::new(RunSlot::new());
    let id = slot.begin();
    let (log, attempts) = (new_log(), Arc::new(AtomicU64::new(0)));
    let (tx, rx) = mpsc::channel();
    let forwarder = Forwarder::spawn(rx, guarded(&slot, id, &log, &attempts));

    drop(forwarder);

    assert!(tx.send(TransportCommand::Message(Message::Quit)).is_err());
    assert!(commands(&log).is_empty());
}

/// When run A has quit and run B has begun, the host dropping A's sender sends no end of input to B.
#[test]
fn a_stopped_receiver_of_an_old_run_cannot_end_the_next_run() {
    let slot = Arc::new(RunSlot::new());
    let attempts = Arc::new(AtomicU64::new(0));
    let (log_a, log_b) = (new_log(), new_log());
    let (tx_a, rx_a) = mpsc::channel();
    let (tx_b, rx_b) = mpsc::channel();

    let run_a = slot.begin();
    let forwarder_a = Forwarder::spawn(rx_a, guarded(&slot, run_a, &log_a, &attempts));
    slot.end(run_a);
    drop(forwarder_a);
    let run_b = slot.begin();
    let _forwarder_b = Forwarder::spawn(rx_b, guarded(&slot, run_b, &log_b, &attempts));

    drop(tx_a);
    tx_b.send(TransportCommand::Message(Message::Quit)).unwrap();

    wait_until(|| !commands(&log_b).is_empty());
    assert_eq!(commands(&log_b), [TransportCommand::Message(Message::Quit)]);
    assert!(commands(&log_a).is_empty());
    assert_eq!(attempts.load(Ordering::SeqCst), 1);
}

/// A forwarder that is still alive when the next run begins is refused by the run id alone, so a
/// command that waited in the main queue past its run is dropped.
#[test]
fn a_stale_run_id_refuses_late_deliveries() {
    let slot = Arc::new(RunSlot::new());
    let attempts = Arc::new(AtomicU64::new(0));
    let (log_a, log_b) = (new_log(), new_log());
    let (tx_a, rx_a) = mpsc::channel();

    let run_a = slot.begin();
    let _forwarder_a = Forwarder::spawn(rx_a, guarded(&slot, run_a, &log_a, &attempts));
    let run_b = slot.begin();
    let run_b_delivery = guarded(&slot, run_b, &log_b, &attempts);
    drop(tx_a);

    // Run A's forwarder tried to deliver the end of input, and the run id refused it.
    wait_until(|| attempts.load(Ordering::SeqCst) == 1);
    assert!(commands(&log_a).is_empty());
    assert!(commands(&log_b).is_empty());

    // The guard of run B itself still lets its own commands through.
    run_b_delivery(TransportCommand::Eof);
    assert_eq!(commands(&log_b), [TransportCommand::Eof]);
}
