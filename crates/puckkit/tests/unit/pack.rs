//! Unit tests for path detection, home expansion, and pack id safety.

use super::*;

/// Slashes, a leading dot, and a leading tilde mark a path, and plain ids do not.
#[test]
fn slash_dot_and_tilde_mark_explicit_paths() {
    for path in [
        "a/b",
        "./pack",
        "../pack",
        ".hidden",
        "~",
        "~/packs/x",
        "/abs/pack",
    ] {
        assert!(is_explicit_path(path), "{path}");
    }
    for id in ["cathode", "axo-lab", "mino-09", "pack.v2"] {
        assert!(!is_explicit_path(id), "{id}");
    }
}

/// Only a bare `~` or `~/...` expands, and only when a home directory is known.
#[test]
fn expands_leading_tilde_only_with_a_home_directory() {
    let home = Some(Path::new("/home/ada"));
    assert_eq!(expand_home("~", home), Path::new("/home/ada"));
    assert_eq!(
        expand_home("~/packs/x", home),
        Path::new("/home/ada/packs/x")
    );
    assert_eq!(expand_home("~other/x", home), Path::new("~other/x"));
    assert_eq!(expand_home("rel/x", home), Path::new("rel/x"));
    assert_eq!(expand_home("~/x", None), Path::new("~/x"));
}

/// Ids that sanitizing would change cannot name a user pack directory.
#[test]
fn only_sanitized_ids_are_safe_user_pack_names() {
    for id in ["cathode", "axo-lab", "mino-09", "Pack_2"] {
        assert!(is_safe_pack_id(id), "{id}");
    }
    for id in ["", "..", "a/b", "a b", ".hidden", "_x", "x."] {
        assert!(!is_safe_pack_id(id), "{id}");
    }
}
