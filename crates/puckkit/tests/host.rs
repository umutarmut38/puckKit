//! Integration tests for the host context that `hello` patches and the click action it implies.

use puck_client::{HelloMessage, Patch};
use puckkit::host::{ClickAction, HostContext};

/// Builds a hello that sets every field.
fn full_hello() -> HelloMessage {
    HelloMessage {
        app: Patch::Value("builder".to_owned()),
        label: Patch::Value("repo/main".to_owned()),
        focus_pid: Patch::Value(4242),
        click_url: Patch::Value("https://example.com/builds/1".to_owned()),
    }
}

/// A new context shows the startup app name and has no click action.
#[test]
fn new_context_shows_the_startup_name_and_does_nothing_on_click() {
    let host = HostContext::new("my-tool");

    assert_eq!(host.app(), "my-tool");
    assert_eq!(host.label(), None);
    assert_eq!(host.click_action(None), ClickAction::Dismiss);
}

/// A blank startup name falls back to `puck`.
#[test]
fn blank_startup_name_falls_back_to_puck() {
    assert_eq!(HostContext::new("  ").app(), "puck");
}

/// Present fields set the context and omitted fields keep their values.
#[test]
fn hello_sets_present_fields_and_keeps_absent_ones() {
    let mut host = HostContext::new("my-tool");
    host.apply_hello(&full_hello());

    host.apply_hello(&HelloMessage {
        label: Patch::Value("repo/dev".to_owned()),
        ..HelloMessage::default()
    });

    assert_eq!(host.app(), "builder");
    assert_eq!(host.label(), Some("repo/dev"));
    assert_eq!(host.click_action(None), ClickAction::FocusPid(4242));
}

/// An empty hello changes nothing.
#[test]
fn empty_hello_changes_nothing() {
    let mut host = HostContext::new("my-tool");
    host.apply_hello(&full_hello());

    host.apply_hello(&HelloMessage::default());

    assert_eq!(host.app(), "builder");
    assert_eq!(host.label(), Some("repo/main"));
    assert_eq!(host.click_action(None), ClickAction::FocusPid(4242));
}

/// Explicit nulls clear every field, and a cleared app name returns to the startup name.
#[test]
fn hello_nulls_clear_fields_and_restore_the_startup_name() {
    let mut host = HostContext::new("my-tool");
    host.apply_hello(&full_hello());

    host.apply_hello(&HelloMessage {
        app: Patch::Null,
        label: Patch::Null,
        focus_pid: Patch::Null,
        click_url: Patch::Null,
    });

    assert_eq!(host.app(), "my-tool");
    assert_eq!(host.label(), None);
    assert_eq!(host.click_action(None), ClickAction::Dismiss);
}

/// A blank app name in a hello is treated like a cleared one.
#[test]
fn blank_hello_app_restores_the_startup_name() {
    let mut host = HostContext::new("my-tool");
    host.apply_hello(&full_hello());

    host.apply_hello(&HelloMessage {
        app: Patch::Value("   ".to_owned()),
        ..HelloMessage::default()
    });

    assert_eq!(host.app(), "my-tool");
}

/// A safe bubble URL beats the focus pid and the default URL.
#[test]
fn bubble_url_beats_focus_pid_and_default_url() {
    let mut host = HostContext::new("app");
    host.apply_hello(&full_hello());

    let action = host.click_action(Some("https://example.com/job/7"));

    assert_eq!(
        action,
        ClickAction::OpenUrl("https://example.com/job/7".to_owned())
    );
}

/// The focus pid beats the default URL when the bubble has no safe URL.
#[test]
fn focus_pid_beats_the_default_url() {
    let mut host = HostContext::new("app");
    host.apply_hello(&full_hello());

    assert_eq!(host.click_action(None), ClickAction::FocusPid(4242));
}

/// The default URL applies when there is no bubble URL and no focus pid.
#[test]
fn default_url_applies_without_a_focus_pid() {
    let mut host = HostContext::new("app");
    host.apply_hello(&HelloMessage {
        click_url: Patch::Value("http://localhost:8080/".to_owned()),
        ..HelloMessage::default()
    });

    assert_eq!(
        host.click_action(None),
        ClickAction::OpenUrl("http://localhost:8080/".to_owned())
    );
}

/// An unsafe bubble URL is skipped, so the next action in the order applies.
#[test]
fn unsafe_bubble_url_is_skipped() {
    let mut host = HostContext::new("app");
    host.apply_hello(&full_hello());

    for bad in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "https://",
        "https://exa mple.com",
        "ftp://example.com",
    ] {
        assert_eq!(host.click_action(Some(bad)), ClickAction::FocusPid(4242));
    }
}

/// An unsafe default URL never becomes an action.
#[test]
fn unsafe_default_url_is_rejected() {
    let mut host = HostContext::new("app");
    host.apply_hello(&HelloMessage {
        click_url: Patch::Value("file:///etc/passwd".to_owned()),
        ..HelloMessage::default()
    });

    assert_eq!(
        host.click_action(Some("javascript:alert(1)")),
        ClickAction::Dismiss
    );
    assert_eq!(host.click_hint(None), None);
    assert_eq!(host.menu_action_title(), None);
}

/// The bubble footer hint follows the action that a click would run.
#[test]
fn click_hint_names_the_action() {
    let mut host = HostContext::new("app");
    assert_eq!(host.click_hint(None), None);

    host.apply_hello(&HelloMessage {
        app: Patch::Value("builder".to_owned()),
        click_url: Patch::Value("https://example.com".to_owned()),
        ..HelloMessage::default()
    });
    assert_eq!(
        host.click_hint(None).as_deref(),
        Some("Click to open link →")
    );

    host.apply_hello(&HelloMessage {
        focus_pid: Patch::Value(7),
        ..HelloMessage::default()
    });
    assert_eq!(
        host.click_hint(None).as_deref(),
        Some("Click to jump to builder →")
    );
    assert_eq!(
        host.click_hint(Some("https://example.com/x")).as_deref(),
        Some("Click to open link →")
    );
}

/// The menu item names the host-level action and is absent when nothing is configured.
#[test]
fn menu_action_title_names_the_host_level_action() {
    let mut host = HostContext::new("app");
    assert_eq!(host.menu_action_title(), None);

    host.apply_hello(&HelloMessage {
        click_url: Patch::Value("https://example.com".to_owned()),
        ..HelloMessage::default()
    });
    assert_eq!(host.menu_action_title().as_deref(), Some("Open Link"));

    host.apply_hello(&HelloMessage {
        app: Patch::Value("builder".to_owned()),
        focus_pid: Patch::Value(7),
        ..HelloMessage::default()
    });
    assert_eq!(host.menu_action_title().as_deref(), Some("Focus builder"));
}
