//! Integration tests for `PuckConfig` defaults, pack registration, and initial pack selection.

use std::fs;
use std::path::Path;

use puckkit::PuckConfig;
use puckkit::layout::PetSize;
use puckkit::pack::{Pack, PackError, PackRegistry};
#[cfg(feature = "packs")]
use puckkit::packs;
use puckkit::prefs::PetPrefs;
use serde_json::json;

/// Encodes a one-tile, solid 8-bit RGBA PNG.
fn solid_png() -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 4, 4);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[9; 4 * 4 * 4]).unwrap();
    writer.finish().unwrap();
    bytes
}

/// Returns the manifest text of a one-clip pack called `id`.
fn manifest(id: &str) -> String {
    json!({
        "schema": 1,
        "id": id,
        "name": id.to_uppercase(),
        "fps": 12,
        "tile_size": 4,
        "cols": 1,
        "rows": 1,
        "default_clip": "idle",
        "clips": { "idle": { "start": 0, "count": 1, "looping": true } },
    })
    .to_string()
}

/// Builds a one-clip pack called `id`.
fn pack(id: &str) -> Pack {
    Pack::from_bytes(&solid_png(), &manifest(id)).unwrap()
}

/// Returns the ids that the config's registry lists.
fn listed_ids(config: &PuckConfig) -> Vec<String> {
    let registry = config.pack_registry();
    registry.list().into_iter().map(|pack| pack.id).collect()
}

/// Writes a pack directory `name` under `parent` whose manifest id is `manifest_id`.
fn write_pack_dir(parent: &Path, name: &str, manifest_id: &str) {
    let dir = parent.join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("pack.json"), manifest(manifest_id)).unwrap();
    fs::write(dir.join("atlas.png"), solid_png()).unwrap();
}

/// A new config keeps user packs off, names the prefs after the app, and starts at Medium.
#[test]
fn new_config_has_isolated_defaults() {
    let config = PuckConfig::new("my-tool");

    assert_eq!(config.app_name(), "my-tool");
    assert!(!config.discovers_user_packs());
    assert_eq!(config.effective_prefs_namespace(), "my-tool");
    assert_eq!(config.initial_pet_size(), PetSize::Medium);
}

/// Builder calls change only the setting they name.
#[test]
fn builder_overrides_discovery_namespace_and_size() {
    let config = PuckConfig::new("my-tool")
        .discover_user_packs(true)
        .prefs_namespace("shared")
        .initial_size(PetSize::Large);

    assert_eq!(config.app_name(), "my-tool");
    assert!(config.discovers_user_packs());
    assert_eq!(config.effective_prefs_namespace(), "shared");
    assert_eq!(config.initial_pet_size(), PetSize::Large);
}

/// A first run starts at the initial size, and saved preferences win on later runs.
#[test]
fn initial_size_applies_only_without_saved_prefs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state.json");
    let config = PuckConfig::new("app").initial_size(PetSize::Large);

    assert_eq!(config.load_prefs(Some(&path)).size, PetSize::Large);
    assert_eq!(config.load_prefs(None).size, PetSize::Large);

    let saved = PetPrefs {
        size: PetSize::Small,
        ..PetPrefs::default()
    };
    saved.save(&path).unwrap();

    assert_eq!(config.load_prefs(Some(&path)).size, PetSize::Small);
}

/// The registry lists the main pack and every extra pack but nothing else by default.
#[test]
fn registry_lists_main_and_extra_packs() {
    let config = PuckConfig::new("app")
        .pack(pack("main"))
        .extra_pack(pack("second"))
        .extra_pack(pack("third"));

    assert_eq!(listed_ids(&config), ["main", "second", "third"]);
}

/// `with_embedded_packs` lists the compiled-in starter packs and is a no-op without any.
#[test]
fn embedded_packs_follow_the_enabled_features() {
    let ids = listed_ids(&PuckConfig::new("app").with_embedded_packs());

    assert_eq!(ids.len(), puckkit::packs::embedded_ids().len());
    assert!(listed_ids(&PuckConfig::new("app")).is_empty());
}

/// Without an explicit or saved choice, the pet starts with the main pack.
#[test]
fn main_pack_is_the_default_choice() {
    let config = PuckConfig::new("app")
        .pack(pack("main"))
        .extra_pack(pack("second"));
    let registry = config.pack_registry();

    let chosen = config.resolve_initial_pack(&registry, None).unwrap();

    assert_eq!(chosen.pack.id(), "main");
    assert_eq!(chosen.key, "main");
}

/// A saved pack choice replaces the main pack when it still exists.
#[test]
fn saved_choice_replaces_the_main_pack() {
    let config = PuckConfig::new("app")
        .pack(pack("main"))
        .extra_pack(pack("second"));
    let registry = config.pack_registry();

    let chosen = config
        .resolve_initial_pack(&registry, Some("second"))
        .unwrap();

    assert_eq!(chosen.pack.id(), "second");
}

/// A saved pack that no longer exists falls back to the main pack instead of failing.
#[test]
fn missing_saved_choice_falls_back_to_the_main_pack() {
    let config = PuckConfig::new("app").pack(pack("main"));
    let registry = config.pack_registry();

    let chosen = config
        .resolve_initial_pack(&registry, Some("deleted"))
        .unwrap();

    assert_eq!(chosen.pack.id(), "main");
}

/// An explicit initial pack id beats the saved choice and finds extra packs.
#[test]
fn initial_pack_id_beats_the_saved_choice() {
    let config = PuckConfig::new("app")
        .pack(pack("main"))
        .extra_pack(pack("second"))
        .extra_pack(pack("third"))
        .initial_pack_id("second");
    let registry = config.pack_registry();

    let chosen = config
        .resolve_initial_pack(&registry, Some("third"))
        .unwrap();

    assert_eq!(chosen.pack.id(), "second");
}

/// An explicit initial pack id that cannot be loaded is an error, not a silent fallback.
#[test]
fn unknown_initial_pack_id_is_an_error() {
    let config = PuckConfig::new("app")
        .pack(pack("main"))
        .initial_pack_id("typo");
    let registry = config.pack_registry();

    let err = config.resolve_initial_pack(&registry, None).unwrap_err();

    assert!(matches!(err, PackError::NotFound(id) if id == "typo"));
}

/// An explicit directory path works as the initial pack id.
#[test]
fn initial_pack_id_accepts_a_directory_path() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("pack.json"), manifest("on-disk")).unwrap();
    fs::write(dir.path().join("atlas.png"), solid_png()).unwrap();
    let config = PuckConfig::new("app")
        .pack(pack("main"))
        .initial_pack_id(dir.path().to_str().unwrap());
    let registry = config.pack_registry();

    let chosen = config.resolve_initial_pack(&registry, None).unwrap();

    assert_eq!(chosen.pack.id(), "on-disk");
    // A path is no registry key, so the manifest id stands in for it.
    assert_eq!(chosen.key, "on-disk");
}

/// Without a main pack, the first listed pack is the default.
#[test]
fn first_listed_pack_is_the_default_without_a_main_pack() {
    let config = PuckConfig::new("app")
        .extra_pack(pack("zebra"))
        .extra_pack(pack("apple"));
    let registry = config.pack_registry();

    let chosen = config.resolve_initial_pack(&registry, None).unwrap();

    assert_eq!(chosen.pack.id(), "apple");
}

/// A config without any pack reports which pack it could not find.
#[test]
fn config_without_packs_reports_not_found() {
    let config = PuckConfig::new("app");
    let registry = config.pack_registry();

    let err = config.resolve_initial_pack(&registry, None).unwrap_err();

    assert!(matches!(err, PackError::NotFound(_)));
}

/// The embedded default pack is `cathode` when every starter pack is compiled in.
#[cfg(feature = "packs")]
#[test]
fn embedded_default_is_cathode() {
    let config = PuckConfig::new("app").with_embedded_packs();
    let registry = config.pack_registry();

    let chosen = config.resolve_initial_pack(&registry, None).unwrap();

    assert_eq!(chosen.pack.id(), "cathode");
}

/// Starter packs and saved choices combine: a saved starter pack wins over the default.
#[cfg(feature = "packs")]
#[test]
fn saved_starter_pack_is_restored() {
    let config = PuckConfig::new("app").with_embedded_packs();
    let registry = config.pack_registry();

    let chosen = config
        .resolve_initial_pack(&registry, Some("axo-lab"))
        .unwrap();

    assert_eq!(chosen.pack.id(), "axo-lab");
}

/// A user directory named differently from its manifest id is found, and keyed, by its directory
/// name, whether the pack is asked for by id or restored from the saved choice.
#[test]
fn user_pack_key_is_the_directory_name_not_the_manifest_id() {
    let dir = tempfile::tempdir().unwrap();
    write_pack_dir(dir.path(), "fancy", "original");
    let registry = PackRegistry::with_user_dir(Some(dir.path().to_path_buf()));
    let asked = PuckConfig::new("app").initial_pack_id("fancy");
    let saved = PuckConfig::new("app");

    let by_id = asked.resolve_initial_pack(&registry, None).unwrap();
    let restored = saved
        .resolve_initial_pack(&registry, Some("fancy"))
        .unwrap();

    for chosen in [by_id, restored] {
        assert_eq!(chosen.key, "fancy");
        assert_eq!(chosen.pack.id(), "original");
    }
}

/// The first listed pack is keyed by its listed id, which is the directory name for a user pack.
#[test]
fn first_listed_user_pack_is_keyed_by_its_directory() {
    let dir = tempfile::tempdir().unwrap();
    write_pack_dir(dir.path(), "fancy", "original");
    let registry = PackRegistry::with_user_dir(Some(dir.path().to_path_buf()));

    let chosen = PuckConfig::new("app")
        .resolve_initial_pack(&registry, None)
        .unwrap();

    assert_eq!(chosen.key, "fancy");
    assert_eq!(chosen.pack.id(), "original");
}

/// A user pack in a directory called `cathode` replaces the starter default at startup.
#[cfg(feature = "packs")]
#[test]
fn user_directory_overrides_the_embedded_default() {
    let dir = tempfile::tempdir().unwrap();
    write_pack_dir(dir.path(), packs::DEFAULT_PACK_ID, "my-cathode");
    let mut registry = PackRegistry::with_user_dir(Some(dir.path().to_path_buf()));
    packs::register_embedded(&mut registry);
    let config = PuckConfig::new("app").with_embedded_packs();

    let chosen = config.resolve_initial_pack(&registry, None).unwrap();

    assert_eq!(chosen.key, packs::DEFAULT_PACK_ID);
    assert_eq!(chosen.pack.id(), "my-cathode");
}

/// An extra pack called `cathode` replaces the starter default at startup.
#[cfg(feature = "packs")]
#[test]
fn extra_pack_overrides_the_embedded_default() {
    let config = PuckConfig::new("app")
        .with_embedded_packs()
        .extra_pack(pack(packs::DEFAULT_PACK_ID));
    let registry = config.pack_registry();

    let chosen = config.resolve_initial_pack(&registry, None).unwrap();

    // The starter cathode has many clips, and the extra one has a single clip.
    assert_eq!(chosen.key, packs::DEFAULT_PACK_ID);
    assert_eq!(chosen.pack.clip_names().count(), 1);
}

/// A user override of the starter default that cannot be loaded is skipped, not fatal.
#[cfg(feature = "packs")]
#[test]
fn broken_default_override_falls_back_to_the_first_listed_pack() {
    let dir = tempfile::tempdir().unwrap();
    let broken = dir.path().join(packs::DEFAULT_PACK_ID);
    fs::create_dir_all(&broken).unwrap();
    fs::write(broken.join("pack.json"), "{ not json").unwrap();
    let mut registry = PackRegistry::with_user_dir(Some(dir.path().to_path_buf()));
    packs::register_embedded(&mut registry);
    let config = PuckConfig::new("app").with_embedded_packs();

    let chosen = config.resolve_initial_pack(&registry, None).unwrap();

    let first_listed = packs::embedded_ids().iter().min().unwrap();
    assert_eq!(chosen.key, *first_listed);
}

/// Launching the overlay off macOS reports the unsupported platform instead of hanging.
#[cfg(not(target_os = "macos"))]
#[test]
fn running_the_overlay_off_macos_is_unsupported() {
    let (_tx, rx) = std::sync::mpsc::channel();

    let err = PuckConfig::new("app").run_with_receiver(rx).unwrap_err();

    assert!(matches!(err, puckkit::RunError::UnsupportedPlatform));
}
