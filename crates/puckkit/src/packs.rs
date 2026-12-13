//! Starter packs compiled into the binary, one Cargo feature per pack.

use crate::pack::{Pack, PackError, PackManifest, PackRegistry, PackSource, PackSummary};

/// Id of the pack a pet shows when nothing else is chosen.
pub const DEFAULT_PACK_ID: &str = "cathode";

/// A starter pack compiled into the binary.
struct EmbeddedPack {
    /// Pack id, equal to the id inside its manifest.
    id: &'static str,
    /// Text of the pack's `pack.json`, read for listings without decoding the atlas.
    manifest: &'static str,
    /// Decodes the pack from its embedded `atlas.png` and `pack.json`.
    load: fn() -> Result<Pack, PackError>,
}

/// Declares the compiled-in starter packs, each included only when its Cargo feature is on.
macro_rules! starter_packs {
    ($($feature:literal => $id:literal),* $(,)?) => {
        /// Ids of the compiled-in starter packs, flagships first.
        const IDS: &[&str] = &[$(#[cfg(feature = $feature)] $id),*];

        /// The compiled-in starter packs, in the order of `IDS`.
        static EMBEDDED: &[EmbeddedPack] = &[$(
            #[cfg(feature = $feature)]
            {
                /// PNG bytes of the pack's sprite atlas.
                const ATLAS: &[u8] = include_bytes!(concat!("../assets/packs/", $id, "/atlas.png"));
                /// Text of the pack's `pack.json` manifest.
                const MANIFEST: &str = include_str!(concat!("../assets/packs/", $id, "/pack.json"));
                EmbeddedPack {
                    id: $id,
                    manifest: MANIFEST,
                    load: || Pack::from_bytes(ATLAS, MANIFEST),
                }
            }
        ),*];
    };
}

starter_packs! {
    "pack-cathode" => "cathode",
    "pack-axo-lab" => "axo-lab",
    "pack-kitsune-9" => "kitsune-9",
    "pack-mino-09" => "mino-09",
    "pack-ariadne" => "ariadne",
    "pack-corvus-x" => "corvus-x",
    "pack-onibot" => "onibot",
    "pack-bastet-v2" => "bastet-v2",
}

/// Returns the ids of the starter packs compiled into this build, flagships first.
pub fn embedded_ids() -> &'static [&'static str] {
    IDS
}

/// Decodes the compiled-in starter pack `id`.
pub fn load_embedded(id: &str) -> Result<Pack, PackError> {
    let entry = find(id).ok_or_else(|| PackError::NotFound(id.to_owned()))?;
    (entry.load)()
}

/// Returns the id of the default starter pack: `cathode` when it is compiled in, else the first.
pub fn default_id() -> Option<&'static str> {
    default_entry().map(|entry| entry.id)
}

/// Decodes `cathode` when it is compiled in, otherwise the first compiled-in starter pack.
pub fn default_pack() -> Result<Pack, PackError> {
    let entry = default_entry().ok_or_else(|| PackError::NotFound(DEFAULT_PACK_ID.to_owned()))?;
    (entry.load)()
}

/// Registers every compiled-in starter pack so `registry` lists them and decodes them on load.
pub fn register_embedded(registry: &mut PackRegistry) {
    for entry in EMBEDDED {
        registry.register_embedded(entry.id, entry.load, entry.summary());
    }
}

/// Returns `cathode` when it is compiled in, otherwise the first compiled-in starter pack.
fn default_entry() -> Option<&'static EmbeddedPack> {
    find(DEFAULT_PACK_ID).or_else(|| EMBEDDED.first())
}

/// Returns the compiled-in starter pack `id`.
fn find(id: &str) -> Option<&'static EmbeddedPack> {
    EMBEDDED.iter().find(|entry| entry.id == id)
}

impl EmbeddedPack {
    /// Describes the pack from its manifest alone.
    fn summary(&self) -> PackSummary {
        match serde_json::from_str::<PackManifest>(self.manifest) {
            Ok(manifest) => PackSummary {
                id: self.id.to_owned(),
                name: manifest.name,
                description: manifest.description,
                clip_count: manifest.clips.len(),
                source: PackSource::Embedded,
            },
            Err(_) => self.bare_summary(),
        }
    }

    /// Lists the pack by id alone when its manifest does not parse, so loading it reports why.
    fn bare_summary(&self) -> PackSummary {
        PackSummary {
            id: self.id.to_owned(),
            name: self.id.to_owned(),
            description: String::new(),
            clip_count: 0,
            source: PackSource::Embedded,
        }
    }
}
