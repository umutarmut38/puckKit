//! Failures a `puck` command reports to the user.

use std::io;
use std::path::PathBuf;

use puckkit::RunError;

/// Everything that can make a `puck` command fail.
#[derive(Debug, thiserror::Error)]
pub enum CliError {
    /// The click URL is not an `http(s)` link.
    #[error("refusing --url `{0}`: only http:// and https:// links are allowed")]
    UnsafeUrl(String),
    /// No daemon could be reached on the socket.
    #[error("cannot connect to the daemon at {}: {source}; is `puck serve` running?", path.display())]
    Connect {
        /// Socket the connection was tried on.
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
    /// The message could not be written to the daemon.
    #[error("cannot send to the daemon at {}: {source}", path.display())]
    Send {
        /// Socket the message was written to.
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
    /// The pet could not start or stopped with an error.
    #[error("{0}")]
    Run(RunError),
}
