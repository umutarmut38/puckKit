//! Spawns `puck` as a child sidecar and steps through a short sequence of moods and events.

use std::io;
use std::thread;
use std::time::Duration;

use puck_client::{EventMessage, Sidecar, SpawnConfig, StateMessage, Tone, states};

/// Launches `puck` on stdio, drives a demo workflow, and exits cleanly when dropped.
fn main() -> io::Result<()> {
    let config = SpawnConfig::new("puck")
        .app("sidecar-demo")
        .pet("cathode")
        .stdio_flag(true)
        .focus_current_pid();
    let mut pet = Sidecar::spawn(config)?;

    pet.state(
        StateMessage::new(states::WORKING)
            .title("Building workspace")
            .detail("3 crates queued"),
    )?;
    thread::sleep(Duration::from_secs(3));

    pet.state(
        StateMessage::new(states::THINKING)
            .title("Running checks")
            .detail("fmt + clippy + tests"),
    )?;
    thread::sleep(Duration::from_secs(3));

    pet.event(
        EventMessage::new(states::CELEBRATE)
            .title("All checks green!")
            .detail("Ready to ship")
            .tone(Tone::Ok)
            .hold_secs(4)
            .sticky(true),
    )?;
    thread::sleep(Duration::from_secs(4));

    pet.state(StateMessage::new(states::IDLE))?;
    thread::sleep(Duration::from_secs(1));
    Ok(())
}
