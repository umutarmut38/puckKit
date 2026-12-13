//! Command dispatch: one function per subcommand, grouped by what they do.

/// The `puck list` command.
mod list;

/// Commands that run the pet in this process.
mod overlay;

/// Commands that send one message to a running daemon.
mod send;

use std::path::PathBuf;

use puck_client::default_socket_path;
use puckkit::PuckConfig;

use crate::cli::{Cli, Command, TargetArgs};
use crate::error::CliError;

/// Socket name used when neither `--name` nor `--socket` is given.
const DEFAULT_SOCKET_NAME: &str = "default";

/// Runs the subcommand the user chose, or the sidecar when there is none.
pub fn run(cli: Cli) -> Result<(), CliError> {
    match cli.command {
        Some(Command::Serve(args)) => overlay::serve(args),
        Some(Command::State(args)) => send::state(args),
        Some(Command::Event(args)) => send::event(args),
        Some(Command::Pack(args)) => send::pack(args),
        Some(Command::Stop(target)) => send::stop(&target),
        Some(Command::List) => list::list(),
        None => overlay::sidecar(cli.stdio, cli.pet),
    }
}

/// Starts the pet configuration shared by every command: starter packs plus user packs.
fn base_config(app: String) -> PuckConfig {
    PuckConfig::new(app)
        .with_embedded_packs()
        .discover_user_packs(true)
}

/// Returns the socket of `target`: the explicit path, else the default socket of its name.
fn socket_path(target: &TargetArgs) -> PathBuf {
    match &target.socket {
        Some(path) => path.clone(),
        None => default_socket_path(socket_name(target)),
    }
}

/// Returns the name of the default socket that `target` picks.
fn socket_name(target: &TargetArgs) -> &str {
    target.name.as_deref().unwrap_or(DEFAULT_SOCKET_NAME)
}
