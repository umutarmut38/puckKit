//! Sidecar transport: spawns a pet process and streams NDJSON messages over its stdin.

use std::env;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::protocol::{EventMessage, HelloMessage, Message, Patch, StateMessage, write_line};

/// How long `Drop` waits for the child to exit after its stdin closes before killing it.
const SHUTDOWN_GRACE: Duration = Duration::from_millis(500);

/// Pause between exit checks while waiting for the child.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Where the spawned sidecar process sends its standard error stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum SidecarStderr {
    /// Inherit the parent process's standard error (default).
    #[default]
    Inherit,
    /// Discard standard error, keeping full-screen TUI hosts clean.
    Null,
    /// Append standard error to a log file, creating missing parent directories first.
    LogFile(PathBuf),
}

/// How to find, start, and greet a sidecar process.
#[derive(Debug, Clone)]
pub struct SpawnConfig {
    /// Executable path, or a bare name looked up next to the current executable and on `PATH`.
    program: PathBuf,
    /// Extra arguments, passed after the flags generated from the other fields.
    args: Vec<OsString>,
    /// Preferences namespace passed as `--app`.
    app: Option<String>,
    /// Pet pack ID or directory passed as `--pet`.
    pet: Option<String>,
    /// Handshake sent right after the process starts.
    hello: Option<HelloMessage>,
    /// Put this process's ID in the handshake so a bubble click focuses its window.
    focus_current_pid: bool,
    /// Pass `--stdio` to force sidecar mode.
    stdio_flag: bool,
    /// Destination for the child's standard error stream.
    stderr: SidecarStderr,
}

impl SpawnConfig {
    /// Starts a config for `program`; a name without a directory is searched for at spawn time.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            app: None,
            pet: None,
            hello: None,
            focus_current_pid: false,
            stdio_flag: false,
            stderr: SidecarStderr::Inherit,
        }
    }

    /// Adds one extra argument.
    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    /// Adds several extra arguments.
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(args.into_iter().map(|arg| arg.as_ref().to_owned()));
        self
    }

    /// Sets the preferences namespace, passed as `--app <app>`.
    pub fn app(mut self, app: impl Into<String>) -> Self {
        self.app = Some(app.into());
        self
    }

    /// Sets the pet pack ID or directory, passed as `--pet <pet>`.
    pub fn pet(mut self, pet: impl Into<String>) -> Self {
        self.pet = Some(pet.into());
        self
    }

    /// Sets the handshake sent right after the process starts.
    pub fn hello(mut self, hello: HelloMessage) -> Self {
        self.hello = Some(hello);
        self
    }

    /// Makes the handshake carry this process's ID as `focus_pid`, even without `hello`.
    pub fn focus_current_pid(mut self) -> Self {
        self.focus_current_pid = true;
        self
    }

    /// Sets whether `--stdio` is passed to force sidecar mode.
    pub fn stdio_flag(mut self, on: bool) -> Self {
        self.stdio_flag = on;
        self
    }

    /// Sets the destination for the child's standard error stream.
    pub fn stderr(mut self, stderr: SidecarStderr) -> Self {
        self.stderr = stderr;
        self
    }

    /// Discards the child's standard error stream so it cannot draw over a full-screen TUI.
    pub fn stderr_null(mut self) -> Self {
        self.stderr = SidecarStderr::Null;
        self
    }

    /// Appends the child's standard error stream to `path`, creating parent directories if needed.
    pub fn stderr_log(mut self, path: impl Into<PathBuf>) -> Self {
        self.stderr = SidecarStderr::LogFile(path.into());
        self
    }

    /// Builds the argument list: generated flags first, then the extra arguments.
    fn cli_args(&self) -> Vec<OsString> {
        let mut args = Vec::new();
        if self.stdio_flag {
            args.push(OsString::from("--stdio"));
        }
        for (flag, value) in [("--app", &self.app), ("--pet", &self.pet)] {
            if let Some(value) = value {
                args.push(OsString::from(flag));
                args.push(OsString::from(value));
            }
        }
        args.extend(self.args.iter().cloned());
        args
    }

    /// Builds the handshake to send at startup, if one was asked for.
    fn initial_hello(&self) -> Option<HelloMessage> {
        if !self.focus_current_pid {
            return self.hello.clone();
        }
        let mut hello = self.hello.clone().unwrap_or_default();
        hello.focus_pid = Patch::Value(std::process::id());
        Some(hello)
    }
}

/// A running sidecar process driven over its stdin; dropping it shuts the process down.
#[derive(Debug)]
pub struct Sidecar {
    /// Child process; its piped stdin is taken only when shutting down.
    child: Child,
}

impl Sidecar {
    /// Starts the sidecar with piped stdin, silenced stdout, and the configured stderr policy.
    pub fn spawn(config: SpawnConfig) -> io::Result<Self> {
        let program = resolve_program(&config.program);
        let stderr = open_stderr(&config.stderr)?;
        let child = Command::new(program)
            .args(config.cli_args())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(stderr)
            .spawn()?;
        let mut sidecar = Self { child };
        if let Some(hello) = config.initial_hello() {
            sidecar.hello(hello)?;
        }
        Ok(sidecar)
    }

    /// Sends one message as an NDJSON line.
    pub fn send(&mut self, msg: &Message) -> io::Result<()> {
        let stdin = self.child.stdin.as_mut().ok_or_else(stdin_closed)?;
        write_line(stdin, msg)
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

    /// Asks the sidecar to shut down gracefully.
    pub fn quit(&mut self) -> io::Result<()> {
        self.send(&Message::Quit)
    }

    /// Returns true while the process has not exited yet.
    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Closes stdin and reaps the process; same as dropping the sidecar.
    pub fn close(self) {
        drop(self);
    }

    /// Waits up to `grace` for the child to exit and returns whether it did.
    fn wait_for_exit(&mut self, grace: Duration) -> bool {
        let deadline = Instant::now() + grace;
        while self.is_alive() && Instant::now() < deadline {
            thread::sleep(POLL_INTERVAL);
        }
        !self.is_alive()
    }

    /// Kills the child and collects its exit status so no zombie remains.
    fn kill_and_reap(&mut self) {
        // A failure here means the child is already gone, and `Drop` has no way to report it.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for Sidecar {
    /// Closes stdin so the sidecar sees EOF, then kills it if it has not exited within 500 ms.
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        if !self.wait_for_exit(SHUTDOWN_GRACE) {
            self.kill_and_reap();
        }
    }
}

/// Finds the executable of `program`, preferring a file next to the current executable.
fn resolve_program(program: &Path) -> PathBuf {
    // A path with a directory is used as is, and a bare name that is not found next to this
    // executable is left for the `PATH` lookup at spawn time.
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    resolve_program_in(program, exe_dir.as_deref())
}

/// Same as `resolve_program`, with the current executable's directory passed in.
fn resolve_program_in(program: &Path, exe_dir: Option<&Path>) -> PathBuf {
    if has_directory_part(program) {
        return program.to_path_buf();
    }
    exe_dir
        .map(|dir| dir.join(program))
        .filter(|sibling| sibling.is_file())
        .unwrap_or_else(|| program.to_path_buf())
}

/// Returns true for `./puck` and `/usr/bin/puck`, false for a bare `puck`.
fn has_directory_part(program: &Path) -> bool {
    program
        .parent()
        .is_some_and(|dir| !dir.as_os_str().is_empty())
}

/// Opens the `Stdio` handle described by `stderr`, creating parent directories for log files.
fn open_stderr(stderr: &SidecarStderr) -> io::Result<Stdio> {
    match stderr {
        SidecarStderr::Inherit => Ok(Stdio::inherit()),
        SidecarStderr::Null => Ok(Stdio::null()),
        SidecarStderr::LogFile(path) => {
            if let Some(parent) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
                fs::create_dir_all(parent)?;
            }
            let file = OpenOptions::new().create(true).append(true).open(path)?;
            Ok(Stdio::from(file))
        }
    }
}

/// Builds the error for sending after stdin was closed.
fn stdin_closed() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "sidecar stdin is closed")
}

/// Unit tests for argument building, stdio handling, and binary lookup.
#[cfg(test)]
#[path = "../tests/unit/sidecar.rs"]
mod tests;
