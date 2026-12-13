//! Builder for an embedded pet: its packs, preferences, and the entry points that run it.

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use crate::layout::PetSize;
use crate::pack::{KeyedPack, Pack, PackError, PackRegistry};
use crate::packs;
use crate::platform::{self, CommandSource};
use crate::prefs::{self, PetPrefs};
use crate::transport::{SocketError, TransportCommand};

/// Everything that can go wrong while starting or running the pet.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The pet pack to start with could not be found or loaded.
    #[error("pet pack error: {0}")]
    Pack(PackError),
    /// The Unix socket could not be bound.
    #[error("socket error: {0}")]
    Socket(SocketError),
    /// This system has no native pet overlay.
    #[error("the native pet overlay is not supported on this platform")]
    UnsupportedPlatform,
    /// The native shell failed to start.
    #[error("platform error: {0}")]
    Platform(String),
}

/// Settings of one embedded pet, finished by one of the `run_*` methods.
#[derive(Debug, Clone)]
pub struct PuckConfig {
    /// Display name of the host app, also the default preferences namespace.
    app_name: String,
    /// Pack the pet starts with when nothing else is chosen.
    pack: Option<Pack>,
    /// Id or directory of the pack the pet must start with.
    initial_pack_id: Option<String>,
    /// Further packs the pet menu offers.
    extra_packs: Vec<Pack>,
    /// Whether the compiled-in starter packs are registered.
    embedded_packs: bool,
    /// Whether packs in the user packs directory are found.
    discover_user_packs: bool,
    /// Preferences namespace, or `None` to use the app name.
    prefs_namespace: Option<String>,
    /// Pet size of a first run that has no saved preferences.
    initial_size: PetSize,
}

impl PuckConfig {
    /// Starts a configuration for the app called `app_name`, which also names its preferences.
    pub fn new(app_name: impl Into<String>) -> Self {
        Self {
            app_name: app_name.into(),
            pack: None,
            initial_pack_id: None,
            extra_packs: Vec::new(),
            embedded_packs: false,
            discover_user_packs: false,
            prefs_namespace: None,
            initial_size: PetSize::default(),
        }
    }

    /// Sets the pack the pet starts with unless a saved choice or an initial pack id replaces it.
    pub fn pack(mut self, pack: Pack) -> Self {
        self.pack = Some(pack);
        self
    }

    /// Makes the pet start with the pack `id`, a registered id, a user pack id, or a directory.
    pub fn initial_pack_id(mut self, id: impl Into<String>) -> Self {
        self.initial_pack_id = Some(id.into());
        self
    }

    /// Adds a pack that the pet menu and `pack` messages can switch to.
    pub fn extra_pack(mut self, pack: Pack) -> Self {
        self.extra_packs.push(pack);
        self
    }

    /// Registers the starter packs compiled in through the `pack-*` features, if there are any.
    pub fn with_embedded_packs(mut self) -> Self {
        self.embedded_packs = true;
        self
    }

    /// Turns the search of `~/.config/puck/packs` on or off; it is off by default.
    pub fn discover_user_packs(mut self, enabled: bool) -> Self {
        self.discover_user_packs = enabled;
        self
    }

    /// Names the preferences after `ns` instead of the app name.
    pub fn prefs_namespace(mut self, ns: impl Into<String>) -> Self {
        self.prefs_namespace = Some(ns.into());
        self
    }

    /// Sets the pet size of a first run; saved preferences replace it on later runs.
    pub fn initial_size(mut self, size: PetSize) -> Self {
        self.initial_size = size;
        self
    }

    /// Runs the pet on the calling main thread, reading commands from stdin until it ends.
    pub fn run_stdio(self) -> Result<(), RunError> {
        platform::run(self, CommandSource::Stdio)
    }

    /// Runs the pet on the calling main thread, serving commands on a Unix socket.
    pub fn run_socket(self, socket_path: PathBuf) -> Result<(), RunError> {
        platform::run(self, CommandSource::Socket(socket_path))
    }

    /// Runs the pet on the calling main thread, taking commands from a channel the host feeds.
    pub fn run_with_receiver(self, rx: mpsc::Receiver<TransportCommand>) -> Result<(), RunError> {
        platform::run(self, CommandSource::Receiver(rx))
    }

    /// Returns the display name of the host app.
    pub fn app_name(&self) -> &str {
        &self.app_name
    }

    /// Tells whether packs in the user packs directory are found.
    pub fn discovers_user_packs(&self) -> bool {
        self.discover_user_packs
    }

    /// Returns the namespace the preferences are saved under.
    pub fn effective_prefs_namespace(&self) -> &str {
        self.prefs_namespace.as_deref().unwrap_or(&self.app_name)
    }

    /// Returns the pet size of a first run.
    pub fn initial_pet_size(&self) -> PetSize {
        self.initial_size
    }

    /// Returns where the preferences are saved, or `None` when the home directory is unknown.
    pub fn prefs_path(&self) -> Option<PathBuf> {
        prefs::default_path(self.effective_prefs_namespace())
    }

    /// Reads the saved preferences at `path`, or starts from the initial size when none are saved.
    pub fn load_prefs(&self, path: Option<&Path>) -> PetPrefs {
        match path.filter(|path| path.is_file()) {
            Some(path) => PetPrefs::load(path),
            None => PetPrefs {
                size: self.initial_size,
                ..PetPrefs::default()
            },
        }
    }

    /// Builds the registry the pet loads, lists, and switches packs through.
    pub fn pack_registry(&self) -> PackRegistry {
        let mut registry = PackRegistry::with_user_dir(self.user_packs_dir());
        if self.embedded_packs {
            packs::register_embedded(&mut registry);
        }
        for pack in &self.extra_packs {
            registry.register(pack.clone());
        }
        if let Some(pack) = &self.pack {
            registry.register(pack.clone());
        }
        registry
    }

    /// Picks the pack to start with: the initial pack id, else the saved choice, else the default.
    pub fn resolve_initial_pack(
        &self,
        registry: &PackRegistry,
        saved_pack_id: Option<&str>,
    ) -> Result<KeyedPack, PackError> {
        // A pack that was asked for by id must load, but a saved choice that is gone is skipped.
        if let Some(id) = &self.initial_pack_id {
            return registry.load_keyed(id);
        }
        if let Some(pack) = saved_pack_id.and_then(|id| load_skippable(registry, id, "saved")) {
            return Ok(pack);
        }
        self.default_pack(registry)
    }

    /// Returns the user packs directory when discovery is on.
    fn user_packs_dir(&self) -> Option<PathBuf> {
        self.discover_user_packs
            .then(PackRegistry::default_user_packs_dir)
            .flatten()
    }

    /// Returns the main pack, else the starter default, else the first pack the registry lists.
    fn default_pack(&self, registry: &PackRegistry) -> Result<KeyedPack, PackError> {
        if let Some(pack) = &self.pack {
            return Ok(KeyedPack {
                key: pack.id().to_owned(),
                pack: pack.clone(),
            });
        }
        // The starter default is loaded through the registry so that overrides of it count.
        let starter = self.embedded_packs.then(packs::default_id).flatten();
        match starter.and_then(|id| load_skippable(registry, id, "default")) {
            Some(pack) => Ok(pack),
            None => first_listed_pack(registry),
        }
    }
}

/// Loads a pack choice that may be skipped, or reports why it is.
fn load_skippable(registry: &PackRegistry, id: &str, kind: &str) -> Option<KeyedPack> {
    registry
        .load_keyed(id)
        .inspect_err(|err| eprintln!("[puck] {kind} pack `{id}` is unavailable: {err}"))
        .ok()
}

/// Loads the first pack that the registry lists.
fn first_listed_pack(registry: &PackRegistry) -> Result<KeyedPack, PackError> {
    let first = registry.list().into_iter().next().ok_or_else(no_pack)?;
    registry.load_keyed(&first.id)
}

/// Builds the error for a configuration that has no pack at all.
fn no_pack() -> PackError {
    PackError::NotFound(packs::DEFAULT_PACK_ID.to_owned())
}
