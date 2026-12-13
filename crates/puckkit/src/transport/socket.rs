//! Unix socket server: owns the socket file for the life of a daemon and removes only its own.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};

use puck_client::ensure_socket_dir;

use super::reactor;
use super::{SocketError, TransportCommand};

/// Mode of the lock file: readable and writable by the owner only.
const LOCK_FILE_MODE: u32 = 0o600;

/// Suffix of the lock file that sits next to the socket file.
const LOCK_SUFFIX: &str = ".lock";

/// A bound Unix socket that is not accepting clients yet.
#[derive(Debug)]
pub struct UnixSocketServer {
    /// Path of the socket file.
    path: PathBuf,
    /// Listener bound to `path`.
    listener: UnixListener,
    /// Lock file that keeps every other daemon off this path, held until the server is gone.
    lock: File,
    /// Identity of the socket file that `listener` created.
    identity: FileIdentity,
}

/// Keeps a socket served until dropped, which closes every client and unlinks its own socket file.
#[derive(Debug)]
pub struct SocketHandle {
    /// Path of the socket file.
    path: PathBuf,
    /// Identity of the socket file this handle created, so a replacement is never unlinked.
    identity: FileIdentity,
    /// Tells the reactor thread to end.
    stop: Arc<AtomicBool>,
    /// Thread that serves the clients, until it has been joined.
    reactor_thread: Option<JoinHandle<()>>,
    /// Lock file that stays locked until the handle is gone.
    _lock: File,
}

/// The device and inode of a file, which tell a socket from a later file at the same path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileIdentity {
    /// Device the file lives on.
    dev: u64,
    /// Inode number of the file on that device.
    ino: u64,
}

impl UnixSocketServer {
    /// Binds `path` after creating its private directory, replacing a stale socket file.
    pub fn bind(path: PathBuf) -> Result<Self, SocketError> {
        ensure_socket_dir(&path).map_err(SocketError::Io)?;
        let lock = lock_beside(&path)?;
        reclaim_stale_socket(&path)?;
        let listener = UnixListener::bind(&path).map_err(SocketError::Io)?;
        let identity = FileIdentity::of(&path).map_err(SocketError::Io)?;
        // The reactor polls, so it can end without a connection arriving.
        listener.set_nonblocking(true).map_err(SocketError::Io)?;
        Ok(Self {
            path,
            listener,
            lock,
            identity,
        })
    }

    /// Returns the path of the socket file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Serves every client on one thread, in the order their connections and lines arrive.
    pub fn spawn_accept_loop<F>(self, on_cmd: F) -> SocketHandle
    where
        F: FnMut(TransportCommand) + Send + 'static,
    {
        let Self {
            path,
            listener,
            lock,
            identity,
        } = self;
        let stop = Arc::new(AtomicBool::new(false));
        let reactor_thread = {
            let stop = Arc::clone(&stop);
            thread::spawn(move || reactor::serve(listener, &stop, on_cmd))
        };
        SocketHandle {
            path,
            identity,
            stop,
            reactor_thread: Some(reactor_thread),
            _lock: lock,
        }
    }
}

impl Drop for SocketHandle {
    /// Ends the reactor, which closes every client, then unlinks the socket file if it is ours.
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.join_reactor_thread();
        remove_own_socket_file(&self.path, self.identity);
    }
}

impl SocketHandle {
    /// Waits until the reactor thread has ended and dropped every client.
    fn join_reactor_thread(&mut self) {
        // Dropping the handle inside the command callback would wait on its own thread forever,
        // so the callback must hand a message to the handle's owner instead.
        // A panic inside the thread has nothing left to clean up.
        if let Some(thread) = self.reactor_thread.take() {
            let _ = thread.join();
        }
    }
}

impl FileIdentity {
    /// Reads the identity of the file at `path` without following a symlink.
    fn of(path: &Path) -> io::Result<Self> {
        let metadata = fs::symlink_metadata(path)?;
        Ok(Self {
            dev: metadata.dev(),
            ino: metadata.ino(),
        })
    }
}

/// Takes the exclusive lock beside the socket file, or reports the daemon that holds it.
fn lock_beside(path: &Path) -> Result<File, SocketError> {
    let lock_path = lock_path_of(path).map_err(SocketError::Io)?;
    let lock = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .mode(LOCK_FILE_MODE)
        .open(lock_path)
        .map_err(SocketError::Io)?;
    // SAFETY: `flock` only uses the descriptor of `lock`, which stays open during the call.
    let status = unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if status == 0 {
        return Ok(lock);
    }
    Err(lock_error(path, io::Error::last_os_error()))
}

/// Returns the path of the lock file that belongs to the socket file at `path`.
fn lock_path_of(path: &Path) -> io::Result<PathBuf> {
    let file_name = path.file_name().ok_or_else(|| {
        io::Error::new(ErrorKind::InvalidInput, "the socket path has no file name")
    })?;
    let mut lock_name = OsString::from(file_name);
    lock_name.push(LOCK_SUFFIX);
    Ok(path.with_file_name(lock_name))
}

/// Turns a failed lock attempt into `AlreadyRunning` when another daemon holds the lock.
fn lock_error(socket_path: &Path, err: io::Error) -> SocketError {
    if err.kind() == ErrorKind::WouldBlock {
        return SocketError::AlreadyRunning(socket_path.to_path_buf());
    }
    SocketError::Io(err)
}

/// Unlinks a stale socket file at `path` and rejects a live daemon or a file that is no socket.
fn reclaim_stale_socket(path: &Path) -> Result<(), SocketError> {
    let file_type = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata.file_type(),
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(SocketError::Io(err)),
    };
    if !file_type.is_socket() {
        return Err(SocketError::Io(not_a_socket(path)));
    }
    // A daemon from before the lock existed shows itself by accepting this connection.
    match UnixStream::connect(path) {
        Ok(_) => Err(SocketError::AlreadyRunning(path.to_path_buf())),
        Err(err) if err.kind() == ErrorKind::ConnectionRefused => {
            fs::remove_file(path).map_err(SocketError::Io)
        }
        Err(err) => Err(SocketError::Io(err)),
    }
}

/// Unlinks the socket file when it is still the one this daemon created.
fn remove_own_socket_file(path: &Path, identity: FileIdentity) {
    // Someone else's file at the path is left alone, and a file that is gone needs no removal.
    if FileIdentity::of(path).is_ok_and(|current| current == identity) {
        let _ = fs::remove_file(path);
    }
}

/// Builds the error for a path that holds something other than a socket.
fn not_a_socket(path: &Path) -> io::Error {
    let message = format!("{} exists and is not a socket", path.display());
    io::Error::new(ErrorKind::AlreadyExists, message)
}
