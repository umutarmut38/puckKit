//! Unix socket transport: a client for the `puck serve` daemon and the socket path rules.

use std::env;
use std::ffi::OsStr;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::protocol::{EventMessage, HelloMessage, Message, StateMessage, write_line};

/// Socket name used when the caller's name sanitizes to nothing.
const DEFAULT_SOCKET_NAME: &str = "default";

/// Owner ID that no file has (`(uid_t)-1`), used when the effective user ID cannot be found.
const UNKNOWN_EUID: u32 = u32::MAX;

/// Mode of the probe file that reveals the effective user ID.
const PROBE_FILE_MODE: u32 = 0o600;

/// Maximum attempts to allocate a fresh probe filename when a stale file collides.
const MAX_PROBE_ATTEMPTS: usize = 8;

/// Monotonic counter keeping concurrent euid probe files distinct within one process.
static PROBE_SEQ: AtomicU64 = AtomicU64::new(0);

/// Mode of directories that hold sockets: readable and writable by the owner only.
const PRIVATE_DIR_MODE: u32 = 0o700;

/// Permission bits that give the group or others access to a directory.
const GROUP_AND_OTHER_BITS: u32 = 0o077;

/// Longest path segment `sanitize_segment` returns.
const MAX_SEGMENT_LEN: usize = 64;

/// Characters that may not start, end, or repeat inside a sanitized segment.
const SEPARATORS: [char; 2] = ['.', '_'];

/// Connection to a running `puck serve` daemon that sends the same messages as a sidecar.
#[derive(Debug)]
pub struct SocketClient {
    /// Open stream to the daemon.
    stream: UnixStream,
}

impl SocketClient {
    /// Connects to the daemon listening on `path`.
    pub fn connect(path: impl AsRef<Path>) -> io::Result<Self> {
        let stream = UnixStream::connect(path)?;
        Ok(Self { stream })
    }

    /// Connects to the default socket of `name` after checking that the current user owns it.
    pub fn connect_named(name: &str) -> io::Result<Self> {
        let path = default_socket_path(name);
        require_own_socket(&path)?;
        Self::connect(path)
    }

    /// Sends one message as an NDJSON line.
    pub fn send(&mut self, msg: &Message) -> io::Result<()> {
        write_line(&mut self.stream, msg)
    }

    /// Sends a handshake that patches the host context.
    pub fn hello(&mut self, hello: HelloMessage) -> io::Result<()> {
        self.send(&Message::Hello(hello))
    }

    /// Sends a continuous ambient status.
    pub fn state(&mut self, state: StateMessage) -> io::Result<()> {
        self.send(&Message::State(state))
    }

    /// Sends a transient reaction.
    pub fn event(&mut self, event: EventMessage) -> io::Result<()> {
        self.send(&Message::Event(event))
    }

    /// Switches the pet pack at runtime.
    pub fn set_pack(&mut self, id: impl Into<String>) -> io::Result<()> {
        self.send(&Message::Pack { id: id.into() })
    }

    /// Asks the daemon to shut down gracefully.
    pub fn quit(&mut self) -> io::Result<()> {
        self.send(&Message::Quit)
    }
}

/// Returns `$XDG_RUNTIME_DIR/puck/<name>.sock`, else `$TMPDIR/puck-<euid>/<name>.sock`.
pub fn default_socket_path(name: &str) -> PathBuf {
    // The whole path must fit `sun_path`, which is 104 bytes on macOS. That leaves about 40
    // characters for the name under the usual `$TMPDIR`; a longer path fails when it is bound.
    let file_name = format!("{}.sock", sanitize_segment(name, DEFAULT_SOCKET_NAME));
    socket_dir().join(file_name)
}

/// Creates missing directories above `socket_path` as `0700`; the last must be private and ours.
pub fn ensure_socket_dir(socket_path: &Path) -> io::Result<()> {
    let dir = holding_dir(socket_path);
    // A directory that exists is never chmodded, so a shared one such as `/tmp` is rejected.
    DirBuilder::new()
        .recursive(true)
        .mode(PRIVATE_DIR_MODE)
        .create(dir)?;
    require_private_dir(dir)
}

/// Turns untrusted text into one safe file name of at most 64 characters, or returns `fallback`.
pub fn sanitize_segment(raw: &str, fallback: &str) -> String {
    // Characters outside ASCII `[A-Za-z0-9._-]` become `_`, runs of `.` or `_` collapse to one so
    // `..` cannot survive, and leading and trailing `.` and `_` are stripped.
    let mapped: String = raw.chars().map(legal_or_underscore).collect();
    let collapsed = collapse_separator_runs(&mapped);
    let capped: String = collapsed
        .trim_matches(SEPARATORS)
        .chars()
        .take(MAX_SEGMENT_LEN)
        .collect();
    let segment = capped.trim_end_matches(SEPARATORS);
    if segment.is_empty() {
        return fallback.to_owned();
    }
    segment.to_owned()
}

/// Returns the directory that holds `socket_path`, which is `.` for a bare file name.
fn holding_dir(socket_path: &Path) -> &Path {
    match socket_path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

/// Returns the directory that holds the default sockets of the current user.
fn socket_dir() -> PathBuf {
    let xdg_runtime = env::var_os("XDG_RUNTIME_DIR");
    let euid = current_euid(None).unwrap_or(UNKNOWN_EUID);
    socket_dir_from(xdg_runtime.as_deref(), &env::temp_dir(), euid)
}

/// Picks the absolute `$XDG_RUNTIME_DIR/puck`, else `<temp>/puck-<euid>`.
fn socket_dir_from(xdg_runtime: Option<&OsStr>, temp: &Path, euid: u32) -> PathBuf {
    let xdg_runtime = xdg_runtime.map(Path::new).filter(|dir| dir.is_absolute());
    match xdg_runtime {
        Some(dir) => dir.join("puck"),
        None => temp.join(format!("puck-{euid}")),
    }
}

/// Returns the effective user ID, caching the first successful kernel probe.
fn current_euid(fallback_dir: Option<&Path>) -> Option<u32> {
    static EUID: OnceLock<u32> = OnceLock::new();
    if let Some(&uid) = EUID.get() {
        return Some(uid);
    }
    let uid = probe_euid(fallback_dir).ok()?;
    let _ = EUID.set(uid);
    Some(uid)
}

/// Reads the effective user ID from `/proc/self` or a probe file in `$TMPDIR` or `fallback_dir`.
fn probe_euid(fallback_dir: Option<&Path>) -> io::Result<u32> {
    // On Linux `/proc/self` reports the kernel effective UID even when `$TMPDIR` is read-only.
    if let Ok(metadata) = fs::metadata("/proc/self") {
        return Ok(metadata.uid());
    }
    // Elsewhere `std` has no `geteuid`, so the kernel stamps a probe file with our effective UID.
    let temp_dir = env::temp_dir();
    match probe_euid_in(&temp_dir) {
        Ok(uid) => Ok(uid),
        Err(err) => match fallback_dir {
            Some(dir) => probe_euid_in(dir),
            None => Err(err),
        },
    }
}

/// Creates and unlinks a `0600` probe file inside `dir` to read the kernel-assigned owner UID.
fn probe_euid_in(dir: &Path) -> io::Result<u32> {
    let pid = process::id();
    for _ in 0..MAX_PROBE_ATTEMPTS {
        let seq = PROBE_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(".puck-euid-{pid}-{seq}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(PROBE_FILE_MODE)
            .open(&path)
        {
            Ok(probe) => {
                let owner = probe.metadata().map(|metadata| metadata.uid());
                // The probe is already open, so a failed unlink only leaves an empty file behind.
                let _ = fs::remove_file(&path);
                return owner;
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not allocate a unique euid probe file",
    ))
}

/// Keeps ASCII letters, digits, `.`, `_`, and `-`; replaces everything else with `_`.
fn legal_or_underscore(c: char) -> char {
    if c.is_ascii_alphanumeric() || c == '-' || SEPARATORS.contains(&c) {
        return c;
    }
    '_'
}

/// Collapses each run of the same separator (`.` or `_`) into a single character.
fn collapse_separator_runs(text: &str) -> String {
    let mut collapsed = String::with_capacity(text.len());
    for c in text.chars() {
        let repeats_separator = SEPARATORS.contains(&c) && collapsed.ends_with(c);
        if !repeats_separator {
            collapsed.push(c);
        }
    }
    collapsed
}

/// Rejects a symlink, a directory of another user, or one that group or others can access.
fn require_private_dir(dir: &Path) -> io::Result<()> {
    let metadata = fs::symlink_metadata(dir)?;
    if !metadata.is_dir() {
        return Err(untrusted(
            "socket directory",
            dir,
            "is not a real directory",
        ));
    }
    if Some(metadata.uid()) != current_euid(Some(dir)) {
        return Err(untrusted(
            "socket directory",
            dir,
            "belongs to another user",
        ));
    }
    if metadata.mode() & GROUP_AND_OTHER_BITS != 0 {
        return Err(untrusted(
            "socket directory",
            dir,
            "is accessible to group or others",
        ));
    }
    Ok(())
}

/// Requires a socket of the current user inside a private directory of the current user.
fn require_own_socket(path: &Path) -> io::Result<()> {
    let dir = holding_dir(path);
    require_private_dir(dir)?;
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.file_type().is_socket() {
        return Err(untrusted("socket", path, "is not a socket"));
    }
    if Some(metadata.uid()) != current_euid(Some(dir)) {
        return Err(untrusted("socket", path, "belongs to another user"));
    }
    Ok(())
}

/// Builds the `PermissionDenied` error for a socket or socket directory that cannot be trusted.
fn untrusted(kind: &str, path: &Path, reason: &str) -> io::Error {
    let message = format!("{kind} {} {reason}", path.display());
    io::Error::new(io::ErrorKind::PermissionDenied, message)
}

/// Unit tests for socket directory selection.
#[cfg(test)]
#[path = "../tests/unit/socket.rs"]
mod tests;
