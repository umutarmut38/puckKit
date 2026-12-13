//! Zero-UI host SDK for puckKit: the NDJSON wire protocol hosts use to drive a pet.

/// Wire protocol v1 types and NDJSON helpers.
pub mod protocol;

/// Sidecar process spawner that streams messages over piped stdin.
pub mod sidecar;

/// Unix socket client and default socket path rules.
pub mod socket;

/// Crate-root re-exports of the wire protocol API.
pub use protocol::{
    EventMessage, HelloMessage, Message, PROTOCOL_VERSION, Patch, StateMessage, Tone,
    is_safe_click_url, parse_line, states, to_line,
};

/// Crate-root re-exports of the sidecar API.
pub use sidecar::{Sidecar, SidecarStderr, SpawnConfig};

/// Crate-root re-exports of the Unix socket API.
pub use socket::{SocketClient, default_socket_path, ensure_socket_dir, sanitize_segment};
