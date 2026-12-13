//! Commands that run the pet in this process: the foreground daemon and the stdin sidecar.

use std::io::{self, IsTerminal};

use puckkit::PuckConfig;

use super::{base_config, socket_path};
use crate::cli::{PetArgs, ServeArgs};
use crate::error::CliError;

/// What `puck` prints on a terminal when it has nothing to run.
const USAGE: &str = "\
puck: floating companion pet driven by NDJSON signals

Usage:
  puck serve [--name <name>] [--pet <id|path>]  run the pet as a foreground daemon
  puck --stdio [--pet <id|path>]                run the pet as a sidecar that reads stdin
  puck state|event|pack|stop ...                send signals to a running daemon
  puck list                                     list the available pet packs

Run `puck --help` for every option.
";

/// Runs the pet as a daemon on its socket until it receives `quit`, a menu Quit, or a signal.
pub fn serve(args: ServeArgs) -> Result<(), CliError> {
    let socket = socket_path(&args.target);
    pet_config(args.pet)
        .run_socket(socket)
        .map_err(CliError::Run)
}

/// Runs the pet as a sidecar that reads stdin until it closes, or prints the usage on a terminal.
pub fn sidecar(stdio: bool, pet: PetArgs) -> Result<(), CliError> {
    if !stdio && io::stdin().is_terminal() {
        return print_usage();
    }
    pet_config(pet).run_stdio().map_err(CliError::Run)
}

/// Builds the configuration of the pet that runs in this process.
fn pet_config(pet: PetArgs) -> PuckConfig {
    let mut config = base_config(pet.app);
    if let Some(id) = pet.pet {
        config = config.initial_pack_id(id);
    }
    if let Some(size) = pet.size {
        config = config.initial_size(size.into());
    }
    config
}

/// Points a user who ran `puck` by hand at the commands that do something.
fn print_usage() -> Result<(), CliError> {
    print!("{USAGE}");
    Ok(())
}
