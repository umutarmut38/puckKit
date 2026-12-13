//! Integration tests for the pack loader, validator, and registry.

use std::fs;
use std::path::Path;

use puckkit::pack::{ClipMeta, Pack, PackError, PackFacing, PackRegistry, PackSource, PackSummary};
use serde_json::{Value, json};

/// Tile edge length, in pixels, of every test atlas.
const TILE: u32 = 4;

/// Encodes raw samples as a PNG with the given color type and bit depth.
fn encode_png(w: u32, h: u32, color: png::ColorType, depth: png::BitDepth, data: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, w, h);
    encoder.set_color(color);
    encoder.set_depth(depth);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(data).unwrap();
    writer.finish().unwrap();
    bytes
}

/// Encodes a solid-color 8-bit RGBA PNG.
fn make_rgba_png(w: u32, h: u32, fill: [u8; 4]) -> Vec<u8> {
    let data = fill.repeat((w * h) as usize);
    encode_png(w, h, png::ColorType::Rgba, png::BitDepth::Eight, &data)
}

/// Encodes an atlas in which pixel (x, y) of tile `t` is `[t, x, y, 255]`.
fn make_tiled_png(cols: u32, rows: u32) -> Vec<u8> {
    let mut data = Vec::new();
    for y in 0..rows * TILE {
        for x in 0..cols * TILE {
            let tile = (y / TILE) * cols + x / TILE;
            data.extend([tile as u8, (x % TILE) as u8, (y % TILE) as u8, 255]);
        }
    }
    encode_png(
        cols * TILE,
        rows * TILE,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &data,
    )
}

/// Returns the RGBA bytes that `make_tiled_png` puts in tile `t`.
fn expected_tile(t: u8) -> Vec<u8> {
    let mut data = Vec::new();
    for y in 0..TILE as u8 {
        for x in 0..TILE as u8 {
            data.extend([t, x, y, 255]);
        }
    }
    data
}

/// Builds a minimal manifest for a `cols` x `rows` atlas of `TILE`-sized tiles.
fn manifest(id: &str, cols: u32, rows: u32, clips: Value) -> Value {
    json!({
        "schema": 1,
        "id": id,
        "name": id.to_uppercase(),
        "description": "test pack",
        "author": "tests",
        "license": "MIT",
        "fps": 12,
        "tile_size": TILE,
        "cols": cols,
        "rows": rows,
        "default_clip": "idle",
        "clips": clips,
    })
}

/// Builds clips that each own one tile, in the order given.
fn one_frame_clips(names: &[&str]) -> Value {
    let clips = names.iter().enumerate().map(|(start, name)| {
        (
            name.to_string(),
            json!({ "start": start, "count": 1, "looping": true }),
        )
    });
    Value::Object(clips.collect())
}

/// Builds a pack with one-frame clips named `names`, where the first name is the default clip.
fn pack_with_clips(names: &[&str], extra: Value) -> Pack {
    let mut value = manifest("demo", names.len() as u32, 1, one_frame_clips(names));
    value["default_clip"] = json!(names[0]);
    for (key, extra_value) in extra.as_object().unwrap() {
        value[key] = extra_value.clone();
    }
    let png = make_rgba_png(names.len() as u32 * TILE, TILE, [9, 9, 9, 255]);
    Pack::from_bytes(&png, &value.to_string()).unwrap()
}

/// Writes `pack.json` and `atlas.png` for a one-clip pack named `name` into `dir`.
fn write_pack_dir(dir: &Path, id: &str, name: &str) {
    fs::create_dir_all(dir).unwrap();
    let mut value = manifest(id, 1, 1, one_frame_clips(&["idle"]));
    value["name"] = json!(name);
    fs::write(dir.join("pack.json"), value.to_string()).unwrap();
    fs::write(
        dir.join("atlas.png"),
        make_rgba_png(TILE, TILE, [1, 2, 3, 255]),
    )
    .unwrap();
}

/// Loader for the embedded-pack registry test.
fn embedded_pack() -> Result<Pack, PackError> {
    let value = manifest("embedded-demo", 1, 1, one_frame_clips(&["idle"]));
    Pack::from_bytes(
        &make_rgba_png(TILE, TILE, [4, 5, 6, 255]),
        &value.to_string(),
    )
}

/// A valid pack decodes, exposes its manifest defaults, and slices atlas tiles into frames.
#[test]
fn decodes_valid_pack_and_slices_frames() {
    let clips = json!({
        "idle": { "start": 0, "count": 2, "looping": true },
        "working": { "start": 2, "count": 3, "looping": true },
        "happy": { "start": 5, "count": 1, "looping": false },
    });
    let json = manifest("demo", 3, 2, clips).to_string();
    let pack = Pack::from_bytes(&make_tiled_png(3, 2), &json).unwrap();

    assert_eq!(pack.id(), "demo");
    assert_eq!(pack.fps(), 12);
    assert_eq!(pack.tile_size(), TILE);
    assert_eq!(pack.facing(), PackFacing::Right);
    let manifest = pack.manifest();
    assert_eq!(manifest.idle_sleep_secs, 30);
    assert_eq!(manifest.quirk_after_loops, 2);
    assert_eq!(manifest.default_clip, "idle");
    assert!(manifest.quirk_clip.is_none() && manifest.petted_clip.is_none());
    assert!(manifest.aliases.is_empty() && manifest.transitions.is_empty());

    let working = ClipMeta {
        start: 2,
        count: 3,
        looping: true,
    };
    assert_eq!(pack.clip("working"), Some(&working));
    assert_eq!(pack.clip("missing"), None);
    let mut names: Vec<&str> = pack.clip_names().collect();
    names.sort_unstable();
    assert_eq!(names, ["happy", "idle", "working"]);

    assert_eq!(pack.frame_rgba("idle", 0).unwrap(), expected_tile(0));
    assert_eq!(pack.frame_rgba("working", 1).unwrap(), expected_tile(3));
    assert_eq!(pack.frame_rgba("happy", 0).unwrap(), expected_tile(5));
    assert_eq!(pack.frame_rgba("working", 3), None);
    assert_eq!(pack.frame_rgba("missing", 0), None);

    let summary = pack.summary(PackSource::Embedded);
    let expected = PackSummary {
        id: "demo".into(),
        name: "DEMO".into(),
        description: "test pack".into(),
        clip_count: 3,
        source: PackSource::Embedded,
    };
    assert_eq!(summary, expected);
}

/// Invalid manifests and mismatched atlases are rejected with the matching error.
#[test]
fn rejects_bad_schema_zero_fps_wrong_dimensions_out_of_bounds_and_missing_referenced_clips() {
    let names = ["idle", "sleep", "working", "happy", "error"];
    let png = make_rgba_png(5 * TILE, TILE, [1, 2, 3, 255]);
    let base = || manifest("bad", 5, 1, one_frame_clips(&names));
    let load = |value: &Value| Pack::from_bytes(&png, &value.to_string());

    let mut value = base();
    value["schema"] = json!(2);
    assert!(matches!(load(&value), Err(PackError::UnsupportedSchema(2))));

    for field in ["fps", "tile_size", "cols", "rows"] {
        let mut value = base();
        value[field] = json!(0);
        let result = load(&value);
        assert!(
            matches!(result, Err(PackError::InvalidLayout(_))),
            "{field}: {result:?}"
        );
    }

    let mut value = base();
    value["cols"] = json!(u32::MAX);
    assert!(matches!(load(&value), Err(PackError::InvalidLayout(_))));
    value["cols"] = json!(100_000);
    value["rows"] = json!(100_000);
    assert!(matches!(load(&value), Err(PackError::InvalidLayout(_))));

    let wrong_size = make_rgba_png(4 * TILE, 2 * TILE, [1, 2, 3, 255]);
    let result = Pack::from_bytes(&wrong_size, &base().to_string());
    assert!(matches!(
        result,
        Err(PackError::DimensionMismatch {
            expected: (20, 4),
            actual: (16, 8)
        })
    ));

    for (start, count) in [(4, 2), (5, 1), (0, 0), (u64::MAX, 1)] {
        let mut value = base();
        value["clips"]["happy"] = json!({ "start": start, "count": count, "looping": false });
        let result = load(&value);
        assert!(
            matches!(result, Err(PackError::ClipOutOfBounds { .. })),
            "{start}+{count}"
        );
    }

    let mut value = base();
    value["default_clip"] = json!("nope");
    assert!(matches!(load(&value), Err(PackError::MissingClip(name)) if name == "nope"));
    for field in ["quirk_clip", "petted_clip"] {
        let mut value = base();
        value[field] = json!("nope");
        let result = load(&value);
        assert!(matches!(result, Err(PackError::MissingClip(name)) if name == "nope"));
    }
    let mut value = base();
    value["transitions"] = json!([{ "from": "*", "to": "error", "clip": "nope" }]);
    assert!(matches!(load(&value), Err(PackError::MissingClip(name)) if name == "nope"));
}

/// Atlases that are not 8-bit RGBA, are not PNGs, or come with broken JSON are rejected.
#[test]
fn rejects_non_rgba_atlas_and_undecodable_input() {
    let json = manifest("demo", 1, 1, one_frame_clips(&["idle"])).to_string();
    let pixels = (TILE * TILE) as usize;
    let rgb = encode_png(
        TILE,
        TILE,
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        &vec![7; pixels * 3],
    );
    let rgba16 = encode_png(
        TILE,
        TILE,
        png::ColorType::Rgba,
        png::BitDepth::Sixteen,
        &vec![7; pixels * 8],
    );

    for atlas in [rgb, rgba16] {
        let result = Pack::from_bytes(&atlas, &json);
        assert!(
            matches!(result, Err(PackError::UnsupportedFormat { .. })),
            "{result:?}"
        );
    }
    assert!(matches!(
        Pack::from_bytes(b"not a png", &json),
        Err(PackError::Png(_))
    ));
    let png = make_rgba_png(TILE, TILE, [1, 2, 3, 255]);
    assert!(matches!(
        Pack::from_bytes(&png, "{"),
        Err(PackError::Manifest(_))
    ));
}

/// States resolve exactly, then through aliases, then the standard fallbacks, then the default.
#[test]
fn resolves_exact_alias_standard_fallbacks_and_default_clip() {
    let aliases =
        json!({ "aliases": { "building": "working", "judging": "thinking", "ghost": "nowhere" } });
    let pack = pack_with_clips(&["idle", "sleep", "working", "happy", "error"], aliases);

    for exact in ["idle", "sleep", "working", "happy", "error"] {
        assert_eq!(pack.resolve_clip(exact), exact);
    }
    assert_eq!(pack.resolve_clip("building"), "working");
    assert_eq!(pack.resolve_clip("thinking"), "working");
    assert_eq!(pack.resolve_clip("judging"), "working");
    assert_eq!(pack.resolve_clip("celebrate"), "happy");
    assert_eq!(pack.resolve_clip("sad"), "error");
    assert_eq!(pack.resolve_clip("angry"), "error");
    assert_eq!(pack.resolve_clip("ghost"), "idle");
    assert_eq!(pack.resolve_clip("unknown"), "idle");

    assert!(pack.has_distinct_clip("sleep"));
    assert!(pack.has_distinct_clip("happy"));
    assert!(!pack.has_distinct_clip("idle"));
    assert!(!pack.has_distinct_clip("thinking"));
    assert!(!pack.has_distinct_clip("unknown"));
}

/// Aliases do not chain, and an exact clip wins over an alias of the same name.
#[test]
fn aliases_are_single_hop_and_exact_clips_win_over_aliases() {
    let aliases = json!({ "aliases": { "a": "b", "b": "working", "happy": "working" } });
    let pack = pack_with_clips(&["idle", "working", "happy"], aliases);

    assert_eq!(pack.resolve_clip("a"), "idle");
    assert_eq!(pack.resolve_clip("b"), "working");
    assert_eq!(pack.resolve_clip("happy"), "happy");
}

/// Transitions match state names first in rule order, then clip names, and never for one clip.
#[test]
fn selects_transitions_in_rule_order_and_suppresses_same_clip() {
    let names = [
        "idle",
        "sleep",
        "working",
        "happy",
        "error",
        "wake_up",
        "fall_asleep",
        "into_happy",
        "into_error",
        "recover",
        "bridge",
    ];
    let transitions = json!({
        "transitions": [
            { "from": "working", "to": "happy", "clip": "bridge" },
            { "from": "working", "to": "error", "clip": "into_error" },
            { "from": "sleep", "to": "*", "clip": "wake_up" },
            { "from": "*", "to": "sleep", "clip": "fall_asleep" },
            { "from": "*", "to": "celebrate", "clip": "into_happy" },
            { "from": "*", "to": "error", "clip": "recover" },
        ]
    });
    let pack = pack_with_clips(&names, transitions);

    assert_eq!(pack.transition_for("working", "error"), Some("into_error"));
    assert_eq!(pack.transition_for("idle", "error"), Some("recover"));
    assert_eq!(pack.transition_for("sleep", "working"), Some("wake_up"));
    assert_eq!(pack.transition_for("sleep", "error"), Some("wake_up"));
    assert_eq!(pack.transition_for("working", "sleep"), Some("fall_asleep"));
    assert_eq!(
        pack.transition_for("working", "celebrate"),
        Some("into_happy")
    );
    assert_eq!(pack.transition_for("working", "happy"), Some("bridge"));
    assert_eq!(pack.transition_for("thinking", "happy"), Some("bridge"));
    assert_eq!(pack.transition_for("idle", "happy"), None);

    assert_eq!(pack.transition_for("idle", "idle"), None);
    assert_eq!(pack.transition_for("sleep", "sleep"), None);
    assert_eq!(pack.transition_for("idle", "unknown"), None);
    assert_eq!(pack.transition_for("sad", "angry"), None);
}

/// A pack directory loads from `pack.json` and `atlas.png`, and missing files report an I/O error.
#[test]
fn from_dir_loads_pack_files_and_reports_missing_ones() {
    let dir = tempfile::tempdir().unwrap();
    write_pack_dir(&dir.path().join("demo"), "demo", "From Disk");

    let pack = Pack::from_dir(&dir.path().join("demo")).unwrap();
    assert_eq!(pack.manifest().name, "From Disk");

    let result = Pack::from_dir(&dir.path().join("absent"));
    assert!(matches!(result, Err(PackError::Io { .. })), "{result:?}");
}

/// A user directory overrides registered packs only when enabled, and unsafe or unknown ids are not found.
#[test]
fn registry_respects_user_override_when_enabled_and_ignores_when_disabled() {
    let user_dir = tempfile::tempdir().unwrap();
    write_pack_dir(&user_dir.path().join("cathode"), "cathode", "User Cathode");
    write_pack_dir(&user_dir.path().join("extra"), "extra", "User Extra");
    fs::create_dir_all(user_dir.path().join("broken")).unwrap();
    fs::write(user_dir.path().join("broken").join("pack.json"), "{").unwrap();
    write_pack_dir(&user_dir.path().join("my pack"), "my pack", "Spaced");

    let mut enabled = PackRegistry::with_user_dir(Some(user_dir.path().to_path_buf()));
    let mut disabled = PackRegistry::with_user_dir(None);
    for registry in [&mut enabled, &mut disabled] {
        registry.register(pack_with_clips(
            &["idle"],
            json!({ "id": "cathode", "name": "Built-in" }),
        ));
    }

    assert_eq!(
        enabled.load("cathode").unwrap().manifest().name,
        "User Cathode"
    );
    assert_eq!(enabled.load("extra").unwrap().manifest().name, "User Extra");
    assert_eq!(
        disabled.load("cathode").unwrap().manifest().name,
        "Built-in"
    );
    assert!(matches!(disabled.load("extra"), Err(PackError::NotFound(id)) if id == "extra"));
    assert!(matches!(enabled.load("missing"), Err(PackError::NotFound(id)) if id == "missing"));
    assert!(matches!(
        enabled.load("my pack"),
        Err(PackError::NotFound(_))
    ));
    assert!(matches!(
        enabled.load("broken"),
        Err(PackError::Io { .. } | PackError::Manifest(_))
    ));

    let listed: Vec<(String, PackSource)> = enabled
        .list()
        .into_iter()
        .map(|s| (s.id, s.source))
        .collect();
    let cathode_dir = user_dir.path().join("cathode");
    let extra_dir = user_dir.path().join("extra");
    assert_eq!(
        listed,
        [
            ("cathode".to_owned(), PackSource::UserDir(cathode_dir)),
            ("extra".to_owned(), PackSource::UserDir(extra_dir)),
        ]
    );
    let listed: Vec<(String, PackSource)> = disabled
        .list()
        .into_iter()
        .map(|s| (s.id, s.source))
        .collect();
    assert_eq!(listed, [("cathode".to_owned(), PackSource::Registered)]);
}

/// A corrupt user directory hides the pack it shadows, so `list` never offers an id `load` fails.
#[test]
fn registry_list_omits_registered_ids_shadowed_by_a_corrupt_user_override() {
    let user_dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(user_dir.path().join("cathode")).unwrap();
    fs::write(user_dir.path().join("cathode").join("pack.json"), "{").unwrap();
    fs::create_dir_all(user_dir.path().join("embedded-demo")).unwrap();
    write_pack_dir(&user_dir.path().join("extra"), "extra", "User Extra");
    let mut registry = PackRegistry::with_user_dir(Some(user_dir.path().to_path_buf()));
    registry.register(pack_with_clips(&["idle"], json!({ "id": "cathode" })));
    registry.register(pack_with_clips(&["idle"], json!({ "id": "steady" })));
    let summary = embedded_pack().unwrap().summary(PackSource::Embedded);
    registry.register_embedded("embedded-demo", embedded_pack, summary);

    let listed: Vec<String> = registry.list().into_iter().map(|s| s.id).collect();

    assert_eq!(listed, ["extra", "steady"]);
    assert!(registry.load("cathode").is_err());
    assert!(registry.load("embedded-demo").is_err());
    assert_eq!(registry.load("steady").unwrap().id(), "steady");
    assert_eq!(registry.load("extra").unwrap().id(), "extra");
}

/// Embedded loaders run on demand, and explicit paths load straight from their directory.
#[test]
fn registry_loads_embedded_packs_and_explicit_paths() {
    let mut registry = PackRegistry::new();
    let summary = embedded_pack().unwrap().summary(PackSource::Embedded);
    registry.register_embedded("embedded-demo", embedded_pack, summary.clone());

    assert_eq!(
        registry.load("embedded-demo").unwrap().id(),
        "embedded-demo"
    );
    assert_eq!(registry.list(), [summary]);

    let dir = tempfile::tempdir().unwrap();
    write_pack_dir(&dir.path().join("elsewhere"), "elsewhere", "By Path");
    let path = dir.path().join("elsewhere");
    assert_eq!(
        registry
            .load(path.to_str().unwrap())
            .unwrap()
            .manifest()
            .name,
        "By Path"
    );
    assert!(matches!(
        registry.load("./no/such/pack"),
        Err(PackError::Io { .. })
    ));
}
