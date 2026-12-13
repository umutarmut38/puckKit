//! Unit tests for the registry key that the shell state keeps for the pack in use.

use std::path::PathBuf;

use serde_json::json;

use super::*;

/// Builds a one-clip pack whose manifest id is `id`.
fn pack(id: &str) -> Pack {
    let mut png_bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut png_bytes, 4, 4);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[9; 4 * 4 * 4]).unwrap();
    writer.finish().unwrap();
    let manifest = json!({
        "schema": 1,
        "id": id,
        "name": id,
        "fps": 12,
        "tile_size": 4,
        "cols": 1,
        "rows": 1,
        "default_clip": "idle",
        "clips": { "idle": { "start": 0, "count": 1, "looping": true } },
    });
    Pack::from_bytes(&png_bytes, &manifest.to_string()).unwrap()
}

/// Starts a shell state with `pack` found in the registry as `key`.
fn state_for(key: &str, pack: Pack) -> ShellState {
    let keyed = KeyedPack {
        key: key.to_owned(),
        pack,
    };
    ShellState::new(
        keyed,
        PetPrefs::default(),
        None::<PathBuf>,
        HostContext::new("app"),
        None,
        &[],
    )
}

/// The menu checks the pack by its registry key, not by the id inside its manifest, so a user
/// directory named differently from its manifest id is still checked at startup.
#[test]
fn startup_pack_key_is_the_registry_key_not_the_manifest_id() {
    let state = state_for("my-directory", pack("manifest-id"));

    assert_eq!(state.menu_view().pack_key, "my-directory");
}

/// Switching packs replaces the key the menu checks.
#[test]
fn switching_packs_replaces_the_key() {
    let state = state_for("my-directory", pack("manifest-id"));

    state.switch_pack(pack("other-id"), "other-directory", false);

    assert_eq!(state.menu_view().pack_key, "other-directory");
}
