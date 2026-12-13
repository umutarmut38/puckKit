//! Connects to a running `puck serve` daemon over its default Unix socket and cycles moods.

use std::io;
use std::thread;
use std::time::Duration;

use puck_client::{EventMessage, SocketClient, StateMessage, Tone, states};

/// Drives a running `puck serve` daemon through a few states and packs.
fn main() -> io::Result<()> {
    let mut pet = SocketClient::connect_named("default")?;

    pet.state(
        StateMessage::new(states::WORKING)
            .title("Syncing repository")
            .detail("Connected over Unix socket"),
    )?;
    thread::sleep(Duration::from_secs(3));

    pet.set_pack("axo-lab")?;
    pet.event(
        EventMessage::new(states::HAPPY)
            .title("Switched to AXO-LAB")
            .detail("Same state, fresh pack")
            .tone(Tone::Ok)
            .hold_secs(4),
    )?;
    thread::sleep(Duration::from_secs(4));

    pet.set_pack("cathode")?;
    pet.state(StateMessage::new(states::IDLE).title("Standing by"))?;
    Ok(())
}
