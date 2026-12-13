//! Platform runner boundary: the native overlay on macOS, an unsupported-platform error elsewhere.

use std::path::PathBuf;
use std::sync::mpsc;

use crate::transport::TransportCommand;

/// The AppKit shell that draws the pet and its speech bubble.
#[cfg(target_os = "macos")]
mod macos;

/// Stand-in shell that refuses to run.
#[cfg(not(target_os = "macos"))]
mod unsupported;

/// The native shell's `run`, which blocks the main thread until the pet quits.
#[cfg(target_os = "macos")]
pub(crate) use macos::run;

/// The stand-in shell's `run`, which always fails.
#[cfg(not(target_os = "macos"))]
pub(crate) use unsupported::run;

/// Where the running pet gets its commands from.
// Without a native shell nothing reads the payloads.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) enum CommandSource {
    /// Newline-delimited JSON on stdin, which ends the pet when it closes.
    Stdio,
    /// Clients of a Unix socket at this path.
    Socket(PathBuf),
    /// A channel the host application feeds.
    Receiver(mpsc::Receiver<TransportCommand>),
}
