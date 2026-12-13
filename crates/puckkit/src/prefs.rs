//! Per-app pet preferences persisted atomically as `state.json`.

use std::env;
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicU64, Ordering};

use puck_client::sanitize_segment;
use serde::{Deserialize, Serialize};

use crate::layout::{PetSize, Point};

/// Schema number written to and required from `state.json`.
pub const PREFS_SCHEMA: u32 = 1;

/// App directory name used when the app id sanitizes to nothing.
const FALLBACK_APP_ID: &str = "default";

/// Directory below the config base that holds every app directory.
const PUCK_DIR: &str = "puck";

/// File name of the preferences inside the app directory.
const STATE_FILE: &str = "state.json";

/// Config base below the home directory on macOS.
const MACOS_CONFIG_DIR: &str = "Library/Application Support";

/// Config base below the home directory on other Unix systems without `$XDG_CONFIG_HOME`.
const UNIX_CONFIG_DIR: &str = ".config";

/// Number of saves started by this process, which keeps their temp file names apart.
static SAVE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// What the pet remembers between runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PetPrefs {
    /// Schema number; files with another number are ignored.
    pub schema: u32,
    /// Where the pet window was left, or `None` to start in the default corner.
    pub position: Option<Point>,
    /// Whether the pet was hidden.
    pub hidden: bool,
    /// Preset size of the pet window.
    pub size: PetSize,
    /// Id of the chosen pack, or `None` for the configured default.
    pub pack_id: Option<String>,
}

impl Default for PetPrefs {
    /// Starts with the default corner, a visible Medium pet, and the configured pack.
    fn default() -> Self {
        Self {
            schema: PREFS_SCHEMA,
            position: None,
            hidden: false,
            size: PetSize::default(),
            pack_id: None,
        }
    }
}

impl PetPrefs {
    /// Reads the preferences at `path`, falling back to the defaults for anything unusable.
    pub fn load(path: &Path) -> PetPrefs {
        read_current_schema(path).unwrap_or_default()
    }

    /// Writes the preferences to `path` through a synced temp file and an atomic rename.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let json = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        create_parent_dir(path)?;
        let temp = temp_path_for(path);
        let replaced = write_synced(&temp, json.as_bytes()).and_then(|()| fs::rename(&temp, path));
        replaced.inspect_err(|_| remove_leftover(&temp))
    }
}

/// Returns `<config base>/puck/<sanitized app id>/state.json`, or `None` without a home.
pub fn default_path(app_id: &str) -> Option<PathBuf> {
    let app_dir = sanitize_segment(app_id, FALLBACK_APP_ID);
    let base = config_base()?;
    Some(base.join(PUCK_DIR).join(app_dir).join(STATE_FILE))
}

/// Reads and parses `path`, accepting only the current schema.
fn read_current_schema(path: &Path) -> Option<PetPrefs> {
    let text = fs::read_to_string(path).ok()?;
    let prefs: PetPrefs = serde_json::from_str(&text).ok()?;
    (prefs.schema == PREFS_SCHEMA).then_some(prefs)
}

/// Creates the directory that will hold `path`.
fn create_parent_dir(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => fs::create_dir_all(dir),
        _ => Ok(()),
    }
}

/// Returns a sibling of `path` for the new content, unique per process and per save.
fn temp_path_for(path: &Path) -> PathBuf {
    let save = SAVE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.{save}.tmp", process::id()));
    path.with_file_name(name)
}

/// Writes `bytes` to a new file at `path` and forces them to disk before returning.
fn write_synced(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // `create_new` fails instead of reusing a file that another save may still be writing.
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// Removes the temp file of a failed save; there is nothing more to do when this fails too.
fn remove_leftover(temp: &Path) {
    let _ = fs::remove_file(temp);
}

/// Returns the config base for the running system from the environment.
fn config_base() -> Option<PathBuf> {
    let home = env::var_os("HOME");
    let xdg_config = env::var_os("XDG_CONFIG_HOME");
    let macos = cfg!(target_os = "macos");
    config_base_from(home.as_deref(), xdg_config.as_deref(), macos)
}

/// Picks `~/Library/Application Support` on macOS, else `$XDG_CONFIG_HOME`, else `~/.config`.
fn config_base_from(
    home: Option<&OsStr>,
    xdg_config: Option<&OsStr>,
    macos: bool,
) -> Option<PathBuf> {
    let home = absolute(home);
    if macos {
        return home.map(|home| home.join(MACOS_CONFIG_DIR));
    }
    match absolute(xdg_config) {
        Some(xdg_config) => Some(xdg_config.to_path_buf()),
        None => home.map(|home| home.join(UNIX_CONFIG_DIR)),
    }
}

/// Returns the variable's value when it is set to an absolute path.
fn absolute(var: Option<&OsStr>) -> Option<&Path> {
    var.map(Path::new).filter(|path| path.is_absolute())
}

/// Unit tests for preference directory selection.
#[cfg(test)]
#[path = "../tests/unit/prefs.rs"]
mod tests;
