//! Unit tests for preference directory selection.

use super::*;

/// On macOS the preferences live under `Application Support` in the home directory.
#[test]
fn macos_uses_application_support_in_home() {
    let base = config_base_from(Some(OsStr::new("/Users/ada")), None, true);

    assert_eq!(
        base.unwrap(),
        Path::new("/Users/ada/Library/Application Support")
    );
}

/// Other Unix systems prefer an absolute `$XDG_CONFIG_HOME` over `~/.config`.
#[test]
fn other_unix_prefers_absolute_xdg_config_home() {
    let home = Some(OsStr::new("/home/ada"));

    let xdg = config_base_from(home, Some(OsStr::new("/etc/xdg-ada")), false);
    let relative = config_base_from(home, Some(OsStr::new("relative")), false);
    let unset = config_base_from(home, None, false);

    assert_eq!(xdg.unwrap(), Path::new("/etc/xdg-ada"));
    assert_eq!(relative.unwrap(), Path::new("/home/ada/.config"));
    assert_eq!(unset.unwrap(), Path::new("/home/ada/.config"));
}

/// Without a usable home directory only an absolute `$XDG_CONFIG_HOME` still resolves.
#[test]
fn missing_home_resolves_only_through_xdg_config_home() {
    let relative_home = Some(OsStr::new("home"));

    assert_eq!(config_base_from(None, None, true), None);
    assert_eq!(config_base_from(relative_home, None, false), None);
    assert!(config_base_from(None, Some(OsStr::new("/cfg")), false).is_some());
}
