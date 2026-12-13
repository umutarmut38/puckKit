//! Minimal branded companion binary embedding `puckkit` directly without the `puck` CLI.

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use puckkit::layout::PetSize;
use puckkit::pack::Pack;
use puckkit::{PuckConfig, RunError, packs};

/// Runs a branded stdio sidecar using an optional pack directory or an embedded starter pack.
fn main() -> ExitCode {
    if let Err(err) = run() {
        eprintln!("[custom-pet] {err}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

/// Loads the requested pack and enters the blocking stdio overlay loop.
fn run() -> Result<(), RunError> {
    let pack = match env::args_os().nth(1) {
        Some(path) => Pack::from_dir(&PathBuf::from(path)).map_err(RunError::Pack)?,
        None => packs::load_embedded("kitsune-9").map_err(RunError::Pack)?,
    };

    PuckConfig::new("custom-pet")
        .pack(pack)
        .initial_size(PetSize::Medium)
        .run_stdio()
}
