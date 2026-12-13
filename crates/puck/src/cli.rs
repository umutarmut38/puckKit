//! Command line grammar of `puck`: the flags, subcommands, and value choices clap parses.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use puck_client::Tone;
use puckkit::layout::PetSize;

/// App name used for the menu title and saved preferences when `--app` is not given.
pub const DEFAULT_APP: &str = "puck";

/// Parsed command line of `puck`.
#[derive(Debug, Parser)]
#[command(
    name = "puck",
    version,
    about = "Floating desktop companion pet driven by NDJSON"
)]
pub struct Cli {
    /// Run as a sidecar that reads NDJSON from stdin, even when stdin is a terminal.
    #[arg(long)]
    pub stdio: bool,
    /// Pet settings of the sidecar.
    #[command(flatten)]
    pub pet: PetArgs,
    /// Subcommand to run; without one, `puck` runs as a sidecar or prints its usage.
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// The `puck` subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run the pet as a foreground daemon that listens on a Unix socket.
    Serve(ServeArgs),
    /// Send a continuous status to a running daemon.
    State(StateArgs),
    /// Send a transient reaction to a running daemon.
    Event(EventArgs),
    /// Switch the pet pack of a running daemon.
    Pack(PackArgs),
    /// Ask a running daemon to shut down.
    Stop(TargetArgs),
    /// List the built-in and user pet packs.
    List,
}

/// Settings of a pet that runs in this process.
#[derive(Debug, Args)]
pub struct PetArgs {
    /// Pack id or directory the pet starts with.
    #[arg(long, value_name = "ID|PATH")]
    pub pet: Option<String>,
    /// App name that titles the menu and names the saved preferences.
    #[arg(long, default_value = DEFAULT_APP)]
    pub app: String,
    /// Pet size of a first run, before a size is saved.
    #[arg(long, value_enum)]
    pub size: Option<SizeArg>,
}

/// Arguments of `puck serve`.
#[derive(Debug, Args)]
pub struct ServeArgs {
    /// Socket the daemon listens on.
    #[command(flatten)]
    pub target: TargetArgs,
    /// Pet settings of the daemon.
    #[command(flatten)]
    pub pet: PetArgs,
}

/// Arguments of `puck state`.
#[derive(Debug, Args)]
pub struct StateArgs {
    /// State name such as `working` or `happy`, or a custom state of the pack.
    pub state: String,
    /// Speech bubble content.
    #[command(flatten)]
    pub bubble: BubbleArgs,
    /// Daemon that receives the status.
    #[command(flatten)]
    pub target: TargetArgs,
}

/// Arguments of `puck event`.
#[derive(Debug, Args)]
pub struct EventArgs {
    /// State name such as `celebrate` or `error`, or a custom state of the pack.
    pub state: String,
    /// Speech bubble content.
    #[command(flatten)]
    pub bubble: BubbleArgs,
    /// Seconds the reaction plays; `0` holds it until the next state or event.
    #[arg(long, value_name = "SECS")]
    pub hold: Option<u64>,
    /// Keep the bubble visible until it is clicked or replaced.
    #[arg(long)]
    pub sticky: bool,
    /// Daemon that receives the reaction.
    #[command(flatten)]
    pub target: TargetArgs,
}

/// Arguments of `puck pack`.
#[derive(Debug, Args)]
pub struct PackArgs {
    /// Pack id or directory; the daemon resolves a directory against its own working directory.
    #[arg(value_name = "ID|PATH")]
    pub id: String,
    /// Daemon that switches its pack.
    #[command(flatten)]
    pub target: TargetArgs,
}

/// Speech bubble content shared by `puck state` and `puck event`.
#[derive(Debug, Args)]
pub struct BubbleArgs {
    /// Bubble headline.
    pub title: Option<String>,
    /// Bubble body text.
    #[arg(long)]
    pub detail: Option<String>,
    /// Bubble tone.
    #[arg(long, value_enum, default_value_t = ToneArg::Info)]
    pub tone: ToneArg,
    /// `http(s)` link opened when the bubble is clicked.
    #[arg(long)]
    pub url: Option<String>,
}

/// Which daemon socket a command uses: a named default socket or an explicit path.
#[derive(Debug, Args)]
pub struct TargetArgs {
    /// Name of the default socket; defaults to `default`.
    #[arg(long, conflicts_with = "socket")]
    pub name: Option<String>,
    /// Path of the socket, instead of the default socket of `--name`.
    #[arg(long)]
    pub socket: Option<PathBuf>,
}

/// Speech bubble tones as they are spelled on the command line.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ToneArg {
    /// Neutral information.
    Info,
    /// Success.
    Ok,
    /// Needs a look soon.
    Warn,
    /// Failure.
    Error,
}

/// Pet sizes as they are spelled on the command line.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SizeArg {
    /// 64 points.
    Small,
    /// 96 points.
    Medium,
    /// 128 points.
    Large,
}

impl From<ToneArg> for Tone {
    /// Maps the command line spelling to the wire tone.
    fn from(tone: ToneArg) -> Self {
        match tone {
            ToneArg::Info => Tone::Info,
            ToneArg::Ok => Tone::Ok,
            ToneArg::Warn => Tone::Warn,
            ToneArg::Error => Tone::Error,
        }
    }
}

impl From<SizeArg> for PetSize {
    /// Maps the command line spelling to the pet size preset.
    fn from(size: SizeArg) -> Self {
        match size {
            SizeArg::Small => PetSize::Small,
            SizeArg::Medium => PetSize::Medium,
            SizeArg::Large => PetSize::Large,
        }
    }
}
