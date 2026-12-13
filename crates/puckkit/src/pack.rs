//! Pet packs: the manifest-driven sprite sheet format, its validator, and the pack registry.

use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::fs;
use std::io::{self, Cursor};
use std::iter;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use puck_client::sanitize_segment;
use serde::Deserialize;

/// Manifest schema version this loader accepts.
pub const PACK_SCHEMA_VERSION: u32 = 1;

/// Manifest file name inside a pack directory.
const MANIFEST_FILE: &str = "pack.json";

/// Sprite sheet file name inside a pack directory.
const ATLAS_FILE: &str = "atlas.png";

/// User packs directory below the home directory.
const USER_PACKS_SUBDIR: &str = ".config/puck/packs";

/// Rule state that matches any state.
const ANY_STATE: &str = "*";

/// Bytes in one RGBA pixel.
const RGBA_BYTES: usize = 4;

/// Largest atlas a manifest may declare, which is 64 MiB of RGBA and bounds the decode buffer.
const MAX_ATLAS_PIXELS: u64 = 16 * 1024 * 1024;

/// Idle seconds before the pet falls asleep when the manifest does not say.
const DEFAULT_IDLE_SLEEP_SECS: u64 = 30;

/// Completed idle loops before the quirk clip plays when the manifest does not say.
const DEFAULT_QUIRK_AFTER_LOOPS: u32 = 2;

/// Clip played for states that no clip, alias, or standard fallback covers.
const DEFAULT_CLIP_NAME: &str = "idle";

/// Side of the pet the sprites face, which decides when the layout mirrors them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackFacing {
    /// Sprites face right and are mirrored on the right half of the display.
    #[default]
    Right,
    /// Sprites face left and are mirrored on the left half of the display.
    Left,
    /// Sprites are symmetric and never mirrored.
    None,
}

/// A run of consecutive atlas tiles that forms one animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ClipMeta {
    /// Index of the first tile, counting row by row from the top left of the atlas.
    pub start: usize,
    /// Number of frames in the clip.
    pub count: usize,
    /// Whether the clip repeats instead of stopping on its last frame.
    pub looping: bool,
}

/// A bridge clip that plays when the state changes from `from` to `to`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct TransitionRule {
    /// State or clip the pet leaves, or `*` for any.
    pub from: String,
    /// State or clip the pet enters, or `*` for any.
    pub to: String,
    /// Name of the clip to play in between.
    pub clip: String,
}

/// The parsed `pack.json` of a pet pack.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct PackManifest {
    /// Manifest schema version.
    pub schema: u32,
    /// Stable pack id used to select the pack.
    pub id: String,
    /// Display name.
    pub name: String,
    /// One-line description of the pack.
    #[serde(default)]
    pub description: String,
    /// Author of the artwork.
    #[serde(default)]
    pub author: String,
    /// License of the artwork.
    #[serde(default)]
    pub license: String,
    /// Animation frames per second.
    pub fps: u8,
    /// Edge length of one square atlas tile in pixels.
    pub tile_size: u32,
    /// Number of tile columns in the atlas.
    pub cols: u32,
    /// Number of tile rows in the atlas.
    pub rows: u32,
    /// Side the sprites face.
    #[serde(default)]
    pub facing: PackFacing,
    /// Idle seconds before the pet falls asleep, where 0 disables sleeping.
    #[serde(default = "default_idle_sleep_secs")]
    pub idle_sleep_secs: u64,
    /// One-shot clip played now and then while idle.
    #[serde(default)]
    pub quirk_clip: Option<String>,
    /// Completed idle loops between two quirks.
    #[serde(default = "default_quirk_after_loops")]
    pub quirk_after_loops: u32,
    /// One-shot clip played when the pet is clicked.
    #[serde(default)]
    pub petted_clip: Option<String>,
    /// Clip used for states that nothing else resolves.
    #[serde(default = "default_clip_name")]
    pub default_clip: String,
    /// Animations by name.
    pub clips: BTreeMap<String, ClipMeta>,
    /// Extra state names that point at a clip name.
    #[serde(default)]
    pub aliases: BTreeMap<String, String>,
    /// Bridge clips in priority order.
    #[serde(default)]
    pub transitions: Vec<TransitionRule>,
}

/// Where a listed pack comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackSource {
    /// Registered by the host application.
    Registered,
    /// Compiled into the binary as a starter pack.
    Embedded,
    /// Found in the user packs directory.
    UserDir(PathBuf),
    /// Loaded from an explicit directory path.
    Path(PathBuf),
}

/// What `puck list` and the pet menu show about a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackSummary {
    /// Id that `PackRegistry::load` accepts.
    pub id: String,
    /// Display name.
    pub name: String,
    /// One-line description.
    pub description: String,
    /// Number of clips in the pack.
    pub clip_count: usize,
    /// Where the pack comes from.
    pub source: PackSource,
}

/// A loaded pack together with the key the registry finds it by.
#[derive(Debug, Clone)]
pub struct KeyedPack {
    /// Id in `PackRegistry::list`, which differs from the manifest id when a user directory is
    /// named otherwise; the pet menu checks this one.
    pub key: String,
    /// The decoded pack.
    pub pack: Pack,
}

/// Everything that can go wrong while loading, validating, or finding a pack.
#[derive(Debug, thiserror::Error)]
pub enum PackError {
    /// A pack file could not be read.
    #[error("cannot read {}: {source}", path.display())]
    Io {
        /// File that failed to read.
        path: PathBuf,
        /// Underlying I/O error.
        source: io::Error,
    },
    /// `pack.json` is not a valid manifest.
    #[error("invalid pack.json: {0}")]
    Manifest(serde_json::Error),
    /// The atlas is not a decodable PNG.
    #[error("invalid atlas.png: {0}")]
    Png(png::DecodingError),
    /// The manifest asks for a schema this loader does not know.
    #[error("unsupported pack schema {0}, expected {expected}", expected = PACK_SCHEMA_VERSION)]
    UnsupportedSchema(u32),
    /// The atlas is not an 8-bit RGBA PNG.
    #[error("atlas must be 8-bit RGBA but is {color:?} at {depth:?}")]
    UnsupportedFormat {
        /// Color type of the atlas.
        color: png::ColorType,
        /// Bit depth of the atlas.
        depth: png::BitDepth,
    },
    /// The atlas size differs from `cols * tile_size` by `rows * tile_size`.
    #[error(
        "atlas is {}x{} pixels but the manifest needs {}x{}",
        .actual.0, .actual.1, .expected.0, .expected.1
    )]
    DimensionMismatch {
        /// Width and height the manifest requires.
        expected: (u32, u32),
        /// Width and height of the atlas.
        actual: (u32, u32),
    },
    /// A clip is empty or reaches past the last atlas tile.
    #[error(
        "clip `{clip}` (start {start}, count {count}) must have a frame and fit in {tiles} tiles"
    )]
    ClipOutOfBounds {
        /// Name of the clip.
        clip: String,
        /// First tile of the clip.
        start: usize,
        /// Number of frames of the clip.
        count: usize,
        /// Number of tiles in the atlas.
        tiles: usize,
    },
    /// A manifest field makes the atlas layout impossible.
    #[error("invalid atlas layout: {0}")]
    InvalidLayout(&'static str),
    /// The manifest points at a clip that it does not define.
    #[error("clip `{0}` is not defined in the manifest")]
    MissingClip(String),
    /// No pack has the requested id.
    #[error("no pack named `{0}`")]
    NotFound(String),
}

/// A validated pet pack: its manifest and the RGBA pixels of every atlas tile.
#[derive(Clone)]
pub struct Pack {
    /// Manifest that passed validation.
    manifest: PackManifest,
    /// RGBA pixels of all tiles, one tile after another in atlas order.
    tiles: Arc<[u8]>,
}

impl Pack {
    /// Loads the pack in `dir` from its `pack.json` and `atlas.png`.
    pub fn from_dir(dir: &Path) -> Result<Pack, PackError> {
        let manifest_path = dir.join(MANIFEST_FILE);
        let manifest_json = fs::read_to_string(&manifest_path).map_err(io_error(&manifest_path))?;
        let atlas_path = dir.join(ATLAS_FILE);
        let png_bytes = fs::read(&atlas_path).map_err(io_error(&atlas_path))?;
        Pack::from_bytes(&png_bytes, &manifest_json)
    }

    /// Builds a pack from the bytes of an atlas PNG and the text of its manifest.
    pub fn from_bytes(png_bytes: &[u8], manifest_json: &str) -> Result<Pack, PackError> {
        let manifest: PackManifest =
            serde_json::from_str(manifest_json).map_err(PackError::Manifest)?;
        let atlas_size = validate_manifest(&manifest)?;
        let atlas = decode_atlas(png_bytes, atlas_size)?;
        let tiles = slice_tiles(&atlas, &manifest);
        Ok(Pack {
            manifest,
            tiles: tiles.into(),
        })
    }

    /// Returns the validated manifest.
    pub fn manifest(&self) -> &PackManifest {
        &self.manifest
    }

    /// Returns the pack id.
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    /// Returns the animation frames per second.
    pub fn fps(&self) -> u8 {
        self.manifest.fps
    }

    /// Returns the edge length of one frame in pixels.
    pub fn tile_size(&self) -> u32 {
        self.manifest.tile_size
    }

    /// Returns the side the sprites face.
    pub fn facing(&self) -> PackFacing {
        self.manifest.facing
    }

    /// Returns the clip called `name`.
    pub fn clip(&self, name: &str) -> Option<&ClipMeta> {
        self.manifest.clips.get(name)
    }

    /// Returns the names of all clips.
    pub fn clip_names(&self) -> impl Iterator<Item = &str> {
        self.manifest.clips.keys().map(String::as_str)
    }

    /// Returns the RGBA pixels of frame `index` of `clip`, or `None` when either does not exist.
    pub fn frame_rgba(&self, clip: &str, index: usize) -> Option<&[u8]> {
        let meta = self.clip(clip)?;
        if index >= meta.count {
            return None;
        }
        let frame_bytes = self.frame_bytes();
        let first_byte = (meta.start + index) * frame_bytes;
        self.tiles.get(first_byte..first_byte + frame_bytes)
    }

    /// Tells whether `state` has a clip of its own that is not the default clip.
    pub fn has_distinct_clip(&self, state: &str) -> bool {
        self.resolve_clip(state) == state && state != self.manifest.default_clip
    }

    /// Picks the clip for `state`: exact clip, alias, standard fallback, then the default clip.
    pub fn resolve_clip(&self, state: &str) -> &str {
        let aliased = self.manifest.aliases.get(state).map(String::as_str);
        let candidates = [
            Some(state),
            aliased,
            standard_fallback(state),
            aliased.and_then(standard_fallback),
        ];
        candidates
            .into_iter()
            .flatten()
            .find_map(|name| self.defined_clip(name))
            .unwrap_or(&self.manifest.default_clip)
    }

    /// Picks the bridge clip for a state change, or `None` when the clip stays the same.
    pub fn transition_for(&self, from_state: &str, to_state: &str) -> Option<&str> {
        let from_clip = self.resolve_clip(from_state);
        let to_clip = self.resolve_clip(to_state);
        if from_clip == to_clip {
            return None;
        }
        self.first_rule_clip(from_state, to_state)
            .or_else(|| self.first_rule_clip(from_clip, to_clip))
    }

    /// Describes the pack for listings, tagged with where it came from.
    pub fn summary(&self, source: PackSource) -> PackSummary {
        PackSummary {
            id: self.manifest.id.clone(),
            name: self.manifest.name.clone(),
            description: self.manifest.description.clone(),
            clip_count: self.manifest.clips.len(),
            source,
        }
    }

    /// Returns the byte length of one frame.
    fn frame_bytes(&self) -> usize {
        let edge = self.manifest.tile_size as usize;
        edge * edge * RGBA_BYTES
    }

    /// Returns the manifest's own spelling of the clip `name`, if it defines that clip.
    fn defined_clip(&self, name: &str) -> Option<&str> {
        let (clip_name, _) = self.manifest.clips.get_key_value(name)?;
        Some(clip_name)
    }

    /// Returns the clip of the first transition rule that matches `from` and `to`.
    fn first_rule_clip(&self, from: &str, to: &str) -> Option<&str> {
        let rule = self
            .manifest
            .transitions
            .iter()
            .find(|rule| rule.matches(from, to))?;
        Some(&rule.clip)
    }
}

impl fmt::Debug for Pack {
    /// Prints the id and sizes instead of every pixel.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pack")
            .field("id", &self.manifest.id)
            .field("clips", &self.manifest.clips.len())
            .field("pixel_bytes", &self.tiles.len())
            .finish()
    }
}

impl TransitionRule {
    /// Tells whether the rule applies to a change from `from` to `to`.
    fn matches(&self, from: &str, to: &str) -> bool {
        (self.from == from || self.from == ANY_STATE) && (self.to == to || self.to == ANY_STATE)
    }
}

/// Finds packs by id or path: explicit paths, then the user directory, then registered packs.
#[derive(Debug, Default)]
pub struct PackRegistry {
    /// Directory with one `<id>/` folder per user pack, or `None` when user packs are off.
    user_dir: Option<PathBuf>,
    /// Registered and embedded packs by id.
    registered: BTreeMap<String, Registered>,
}

/// A pack the host registered, either decoded already or decoded on demand.
#[derive(Debug)]
enum Registered {
    /// A pack that is decoded already.
    Loaded(Pack),
    /// A pack that its loader decodes on every load.
    Embedded {
        /// Function that decodes the pack.
        loader: fn() -> Result<Pack, PackError>,
        /// Listing entry, available without decoding.
        summary: PackSummary,
    },
}

/// A pack directory of the user directory.
enum UserPack {
    /// The directory loads, and its summary replaces a registered pack of the same id.
    Valid(PackSummary),
    /// The directory does not load, so its id is not listed, and `load` fails on it.
    Invalid(String),
}

impl PackRegistry {
    /// Creates a registry that ignores user packs.
    pub fn new() -> Self {
        Self::with_user_dir(None)
    }

    /// Creates a registry that looks for `<id>/` packs in `user_dir` before registered packs.
    pub fn with_user_dir(user_dir: Option<PathBuf>) -> Self {
        Self {
            user_dir,
            registered: BTreeMap::new(),
        }
    }

    /// Returns `~/.config/puck/packs`, or `None` when the home directory is unknown.
    pub fn default_user_packs_dir() -> Option<PathBuf> {
        Some(home_dir()?.join(USER_PACKS_SUBDIR))
    }

    /// Registers a decoded pack under its own id, replacing any earlier pack with that id.
    pub fn register(&mut self, pack: Pack) {
        self.registered
            .insert(pack.id().to_owned(), Registered::Loaded(pack));
    }

    /// Registers a pack that `loader` decodes on demand, replacing any earlier pack with that id.
    pub fn register_embedded(
        &mut self,
        id: &'static str,
        loader: fn() -> Result<Pack, PackError>,
        summary: PackSummary,
    ) {
        self.registered
            .insert(id.to_owned(), Registered::Embedded { loader, summary });
    }

    /// Loads a pack from an explicit directory path, the user directory, or the registered packs.
    pub fn load(&self, id_or_path: &str) -> Result<Pack, PackError> {
        if is_explicit_path(id_or_path) {
            let dir = expand_home(id_or_path, home_dir().as_deref());
            return Pack::from_dir(&dir);
        }
        if let Some(dir) = self.user_pack_dir(id_or_path) {
            return Pack::from_dir(&dir);
        }
        self.load_registered(id_or_path)
    }

    /// Loads a pack like `load` and keeps the key it was found by.
    ///
    /// An explicit directory path is no registry key, so the manifest id stands in for it.
    pub fn load_keyed(&self, id_or_path: &str) -> Result<KeyedPack, PackError> {
        let pack = self.load(id_or_path)?;
        let key = if is_explicit_path(id_or_path) {
            pack.id().to_owned()
        } else {
            id_or_path.to_owned()
        };
        Ok(KeyedPack { key, pack })
    }

    /// Lists the packs that `load` can find by id, where a user pack replaces a registered one.
    pub fn list(&self) -> Vec<PackSummary> {
        let mut by_id: BTreeMap<String, PackSummary> = self
            .registered
            .iter()
            .map(|(id, entry)| (id.clone(), entry.summary()))
            .collect();
        for user_pack in self.user_packs() {
            user_pack.apply_to(&mut by_id);
        }
        by_id.into_values().collect()
    }

    /// Returns the directory of the user pack `id` when user packs are on and the pack exists.
    fn user_pack_dir(&self, id: &str) -> Option<PathBuf> {
        let user_dir = self.user_dir.as_ref()?;
        if !is_safe_pack_id(id) {
            return None;
        }
        Some(user_dir.join(id)).filter(|dir| dir.is_dir())
    }

    /// Loads the registered or embedded pack `id`.
    fn load_registered(&self, id: &str) -> Result<Pack, PackError> {
        let entry = self
            .registered
            .get(id)
            .ok_or_else(|| PackError::NotFound(id.to_owned()))?;
        entry.load()
    }

    /// Reads every pack directory of the user directory, whether it loads or not.
    fn user_packs(&self) -> Vec<UserPack> {
        let Some(user_dir) = &self.user_dir else {
            return Vec::new();
        };
        let Ok(entries) = fs::read_dir(user_dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter_map(|entry| read_user_pack(&entry.path()))
            .collect()
    }
}

impl UserPack {
    /// Lets this directory decide what the listing shows for its id, as `load` does.
    fn apply_to(self, by_id: &mut BTreeMap<String, PackSummary>) {
        match self {
            UserPack::Valid(summary) => {
                by_id.insert(summary.id.clone(), summary);
            }
            // `load` fails on this directory, so the registered pack it shadows is not offered.
            UserPack::Invalid(id) => {
                by_id.remove(&id);
            }
        }
    }
}

impl Registered {
    /// Returns the pack, decoding it first when it is embedded.
    fn load(&self) -> Result<Pack, PackError> {
        match self {
            Registered::Loaded(pack) => Ok(pack.clone()),
            Registered::Embedded { loader, .. } => loader(),
        }
    }

    /// Returns the listing entry of the pack.
    fn summary(&self) -> PackSummary {
        match self {
            Registered::Loaded(pack) => pack.summary(PackSource::Registered),
            Registered::Embedded { summary, .. } => summary.clone(),
        }
    }
}

/// Returns the default for `idle_sleep_secs`.
fn default_idle_sleep_secs() -> u64 {
    DEFAULT_IDLE_SLEEP_SECS
}

/// Returns the default for `quirk_after_loops`.
fn default_quirk_after_loops() -> u32 {
    DEFAULT_QUIRK_AFTER_LOOPS
}

/// Returns the default for `default_clip`.
fn default_clip_name() -> String {
    DEFAULT_CLIP_NAME.to_owned()
}

/// Checks everything the manifest alone decides and returns the atlas size it requires.
fn validate_manifest(manifest: &PackManifest) -> Result<(u32, u32), PackError> {
    if manifest.schema != PACK_SCHEMA_VERSION {
        return Err(PackError::UnsupportedSchema(manifest.schema));
    }
    let atlas_size = required_atlas_size(manifest)?;
    check_clip_bounds(manifest)?;
    check_clip_references(manifest)?;
    Ok(atlas_size)
}

/// Returns the atlas width and height in pixels, rejecting zero, overflowing, or huge layouts.
fn required_atlas_size(manifest: &PackManifest) -> Result<(u32, u32), PackError> {
    let must_be_positive = [
        (u32::from(manifest.fps), "fps must be positive"),
        (manifest.tile_size, "tile_size must be positive"),
        (manifest.cols, "cols must be positive"),
        (manifest.rows, "rows must be positive"),
    ];
    if let Some((_, reason)) = must_be_positive.iter().find(|(value, _)| *value == 0) {
        return Err(PackError::InvalidLayout(reason));
    }
    let width = manifest
        .cols
        .checked_mul(manifest.tile_size)
        .ok_or(PackError::InvalidLayout("atlas width overflows"))?;
    let height = manifest
        .rows
        .checked_mul(manifest.tile_size)
        .ok_or(PackError::InvalidLayout("atlas height overflows"))?;
    if u64::from(width) * u64::from(height) > MAX_ATLAS_PIXELS {
        return Err(PackError::InvalidLayout("atlas has more than 16 Mi pixels"));
    }
    Ok((width, height))
}

/// Checks that every clip has a frame and stays inside the atlas.
fn check_clip_bounds(manifest: &PackManifest) -> Result<(), PackError> {
    let tiles = manifest.cols as usize * manifest.rows as usize;
    for (name, clip) in &manifest.clips {
        let fits = clip
            .start
            .checked_add(clip.count)
            .is_some_and(|end| end <= tiles);
        if clip.count == 0 || !fits {
            return Err(PackError::ClipOutOfBounds {
                clip: name.clone(),
                start: clip.start,
                count: clip.count,
                tiles,
            });
        }
    }
    Ok(())
}

/// Checks that the default, quirk, petted, and transition clips are all defined.
fn check_clip_references(manifest: &PackManifest) -> Result<(), PackError> {
    let mut referenced = iter::once(&manifest.default_clip)
        .chain(&manifest.quirk_clip)
        .chain(&manifest.petted_clip)
        .chain(manifest.transitions.iter().map(|rule| &rule.clip));
    match referenced.find(|name| !manifest.clips.contains_key(*name)) {
        Some(missing) => Err(PackError::MissingClip(missing.clone())),
        None => Ok(()),
    }
}

/// Decodes an 8-bit RGBA PNG of exactly `expected` size into one pixel buffer.
fn decode_atlas(png_bytes: &[u8], expected: (u32, u32)) -> Result<Vec<u8>, PackError> {
    let mut reader = png::Decoder::new(Cursor::new(png_bytes))
        .read_info()
        .map_err(PackError::Png)?;
    let (color, depth) = reader.output_color_type();
    if (color, depth) != (png::ColorType::Rgba, png::BitDepth::Eight) {
        return Err(PackError::UnsupportedFormat { color, depth });
    }
    let actual = (reader.info().width, reader.info().height);
    if actual != expected {
        return Err(PackError::DimensionMismatch { expected, actual });
    }
    let buffer_size = reader
        .output_buffer_size()
        .ok_or(PackError::InvalidLayout("atlas is too large to decode"))?;
    let mut rgba = vec![0; buffer_size];
    reader.next_frame(&mut rgba).map_err(PackError::Png)?;
    Ok(rgba)
}

/// Copies every tile out of the atlas so that each frame is one contiguous block of pixels.
fn slice_tiles(atlas: &[u8], manifest: &PackManifest) -> Vec<u8> {
    let tile_size = manifest.tile_size as usize;
    let tile_row_bytes = tile_size * RGBA_BYTES;
    let atlas_row_bytes = manifest.cols as usize * tile_row_bytes;
    let mut tiles = Vec::with_capacity(atlas.len());
    for tile_row in 0..manifest.rows as usize {
        for tile_col in 0..manifest.cols as usize {
            for pixel_row in 0..tile_size {
                let y = tile_row * tile_size + pixel_row;
                let start = y * atlas_row_bytes + tile_col * tile_row_bytes;
                tiles.extend_from_slice(&atlas[start..start + tile_row_bytes]);
            }
        }
    }
    tiles
}

/// Returns the standard clip that stands in for `state` in compact packs.
fn standard_fallback(state: &str) -> Option<&'static str> {
    match state {
        "thinking" => Some("working"),
        "celebrate" => Some("happy"),
        "sad" | "angry" => Some("error"),
        _ => None,
    }
}

/// Returns a converter that attaches `path` to an I/O error.
fn io_error(path: &Path) -> impl FnOnce(io::Error) -> PackError + '_ {
    move |source| PackError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Reads the user pack in `dir`, or returns `None` when `dir` can never be loaded by id.
fn read_user_pack(dir: &Path) -> Option<UserPack> {
    let id = dir.file_name()?.to_str()?;
    if !is_safe_pack_id(id) || !dir.is_dir() {
        return None;
    }
    match Pack::from_dir(dir) {
        Ok(pack) => Some(UserPack::Valid(PackSummary {
            id: id.to_owned(),
            ..pack.summary(PackSource::UserDir(dir.to_owned()))
        })),
        Err(err) => {
            eprintln!("[puck] ignoring invalid user pack {id:?}: {err}");
            Some(UserPack::Invalid(id.to_owned()))
        }
    }
}

/// Tells whether `id_or_path` names a directory instead of a pack id.
fn is_explicit_path(id_or_path: &str) -> bool {
    id_or_path.contains('/') || id_or_path.starts_with(['.', '~'])
}

/// Tells whether `id` can name a user pack directory without leaving the user directory.
fn is_safe_pack_id(id: &str) -> bool {
    !id.is_empty() && sanitize_segment(id, "") == id
}

/// Replaces a leading `~` with `home`, and leaves the path alone when there is no home.
fn expand_home(path: &str, home: Option<&Path>) -> PathBuf {
    match (path.strip_prefix('~'), home) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => {
            home.join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(path),
    }
}

/// Returns the absolute home directory from `$HOME`.
fn home_dir() -> Option<PathBuf> {
    env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
}

/// Unit tests for path detection, home expansion, and pack id safety.
#[cfg(test)]
#[path = "../tests/unit/pack.rs"]
mod tests;
