//! Entry point of the `puck` binary: parses the command line and runs the chosen command.

/// Command line grammar: flags, subcommands, and value choices.
mod cli;

/// One function per subcommand.
mod commands;

/// Failures reported to the user.
mod error;

use std::process::ExitCode;

use clap::Parser;

use cli::Cli;

/// Parses the arguments, runs the command, and turns its result into the exit code.
fn main() -> ExitCode {
    let cli = Cli::parse();
    match commands::run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("[puck] error: {err}");
            ExitCode::FAILURE
        }
    }
}
