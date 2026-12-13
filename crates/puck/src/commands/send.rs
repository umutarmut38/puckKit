//! Client commands: each sends one message to a running daemon and exits.

use std::io;
use std::path::Path;

use puck_client::{EventMessage, Message, SocketClient, StateMessage, is_safe_click_url};

use super::{socket_name, socket_path};
use crate::cli::{BubbleArgs, EventArgs, PackArgs, StateArgs, TargetArgs};
use crate::error::CliError;

/// Sends a continuous status.
pub fn state(args: StateArgs) -> Result<(), CliError> {
    let bubble = checked(args.bubble)?;
    let message = StateMessage {
        state: args.state,
        title: bubble.title.unwrap_or_default(),
        detail: bubble.detail.unwrap_or_default(),
        tone: bubble.tone.into(),
        click_url: bubble.url,
    };
    deliver(&args.target, &Message::State(message))
}

/// Sends a transient reaction.
pub fn event(args: EventArgs) -> Result<(), CliError> {
    let bubble = checked(args.bubble)?;
    let defaults = EventMessage::new(args.state);
    let message = EventMessage {
        title: bubble.title.unwrap_or_default(),
        detail: bubble.detail.unwrap_or_default(),
        tone: bubble.tone.into(),
        hold_secs: args.hold.unwrap_or(defaults.hold_secs),
        sticky_bubble: args.sticky,
        click_url: bubble.url,
        ..defaults
    };
    deliver(&args.target, &Message::Event(message))
}

/// Switches the pack of the daemon.
pub fn pack(args: PackArgs) -> Result<(), CliError> {
    deliver(&args.target, &Message::Pack { id: args.id })
}

/// Asks the daemon to shut down.
pub fn stop(target: &TargetArgs) -> Result<(), CliError> {
    deliver(target, &Message::Quit)
}

/// Connects to the daemon of `target`, writes `message`, and disconnects.
fn deliver(target: &TargetArgs, message: &Message) -> Result<(), CliError> {
    let path = socket_path(target);
    let mut client = connect(target, &path).map_err(cannot_connect(&path))?;
    client.send(message).map_err(cannot_send(&path))
}

/// Connects to the explicit socket as given, and to a named one only if its owner is the user.
fn connect(target: &TargetArgs, path: &Path) -> io::Result<SocketClient> {
    match target.socket {
        Some(_) => SocketClient::connect(path),
        None => SocketClient::connect_named(socket_name(target)),
    }
}

/// Returns the bubble content when its link is safe, before any connection is made.
fn checked(bubble: BubbleArgs) -> Result<BubbleArgs, CliError> {
    match &bubble.url {
        Some(url) if !is_safe_click_url(url) => Err(CliError::UnsafeUrl(url.clone())),
        _ => Ok(bubble),
    }
}

/// Builds the error for a socket that could not be connected to.
fn cannot_connect(path: &Path) -> impl FnOnce(io::Error) -> CliError {
    let path = path.to_path_buf();
    move |source| CliError::Connect { path, source }
}

/// Builds the error for a message that could not be written.
fn cannot_send(path: &Path) -> impl FnOnce(io::Error) -> CliError {
    let path = path.to_path_buf();
    move |source| CliError::Send { path, source }
}
