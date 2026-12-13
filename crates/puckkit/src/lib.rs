//! puckKit core engine: pet pack loading, animation, layout, and the native desktop shell.

/// Manifest-driven animation state machine and speech bubble rules.
pub mod animator;

/// Builder that configures an embedded pet and runs it.
mod config;

/// Host context patched by `hello` messages, and the click action it implies.
pub mod host;

/// Pure screen layout math: pet sizes, corner snapping, clamping, mirroring, and bubble placement.
pub mod layout;

/// Pet pack format, validator, loader, and registry.
pub mod pack;

/// Starter packs compiled into the binary behind per-pack Cargo features.
pub mod packs;

/// Platform runner boundary: the native overlay on macOS, an unsupported-platform error elsewhere.
mod platform;

/// Per-app preferences persisted atomically as JSON.
pub mod prefs;

/// Stdin and Unix socket transports that deliver wire messages to the pet.
pub mod transport;

/// Crate-root re-exports of the embedded pet builder.
pub use config::{PuckConfig, RunError};
