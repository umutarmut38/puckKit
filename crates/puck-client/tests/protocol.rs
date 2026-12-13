//! Integration tests for the puck-client wire protocol.

use puck_client::{
    EventMessage, HelloMessage, Message, PROTOCOL_VERSION, Patch, StateMessage, Tone,
    is_safe_click_url, parse_line, states, to_line,
};

/// A state line with only required fields gets empty text and the info tone.
#[test]
fn parses_minimal_state_with_defaults() {
    let msg = parse_line(r#"{"v":1,"type":"state","state":"working"}"#).unwrap();
    assert_eq!(
        msg,
        Message::State(StateMessage {
            state: states::WORKING.into(),
            title: String::new(),
            detail: String::new(),
            tone: Tone::Info,
            click_url: None,
        })
    );
}

/// An event line with only required fields holds for 4 seconds and is not sticky.
#[test]
fn parses_minimal_event_with_default_hold_and_non_sticky() {
    let msg = parse_line(r#"{"v":1,"type":"event","state":"celebrate"}"#).unwrap();
    assert_eq!(
        msg,
        Message::Event(EventMessage {
            state: states::CELEBRATE.into(),
            title: String::new(),
            detail: String::new(),
            tone: Tone::Info,
            hold_secs: 4,
            sticky_bubble: false,
            click_url: None,
        })
    );
}

/// A hello line tells an omitted field, an explicit `null`, and a value apart.
#[test]
fn hello_patch_distinguishes_absent_null_and_value() {
    let msg = parse_line(
        r#"{"v":1,"type":"hello","app":"my-tool","focus_pid":null,"click_url":"https://example.com"}"#,
    )
    .unwrap();
    assert_eq!(
        msg,
        Message::Hello(HelloMessage {
            app: Patch::Value("my-tool".into()),
            label: Patch::Absent,
            focus_pid: Patch::Null,
            click_url: Patch::Value("https://example.com".into()),
        })
    );
}

/// Every message variant survives `to_line` then `parse_line` as a single line.
#[test]
fn round_trips_all_five_message_variants() {
    let samples = [
        Message::Hello(HelloMessage {
            app: Patch::Value("demo".into()),
            label: Patch::Absent,
            focus_pid: Patch::Value(42),
            click_url: Patch::Null,
        }),
        Message::State(
            StateMessage::new(states::THINKING)
                .title("Planning")
                .tone(Tone::Warn),
        ),
        Message::Event(
            EventMessage::new(states::HAPPY)
                .title("Done")
                .detail("0 errors")
                .tone(Tone::Ok)
                .hold_secs(6)
                .sticky(true),
        ),
        Message::Pack {
            id: "axo-lab".into(),
        },
        Message::Quit,
    ];
    for sample in samples {
        let line = to_line(&sample).unwrap();
        assert!(!line.contains('\n'));
        assert_eq!(parse_line(&line), Some(sample));
    }
}

/// Forward-compatible fields are ignored; unknown types, other versions, and garbage yield `None`.
#[test]
fn ignores_unknown_fields_unknown_types_wrong_version_and_garbage() {
    assert_eq!(PROTOCOL_VERSION, 1);
    assert!(parse_line(r#"{"v":1,"type":"state","state":"idle","future_field":123}"#).is_some());
    assert_eq!(
        parse_line(r#"{"v":1,"type":"future_event","foo":true}"#),
        None
    );
    assert_eq!(parse_line(r#"{"v":2,"type":"quit"}"#), None);
    assert_eq!(parse_line("not json"), None);
    assert_eq!(parse_line("   "), None);
}

/// Only well-formed `http://` and `https://` URLs are accepted for clicks.
#[test]
fn click_url_allows_only_http_and_https() {
    assert!(is_safe_click_url("https://example.com/runs/42?ok=1#top"));
    assert!(is_safe_click_url("http://localhost:8080/status"));
    assert!(!is_safe_click_url("file:///etc/passwd"));
    assert!(!is_safe_click_url("javascript:alert(1)"));
    assert!(!is_safe_click_url(" https://example.com"));
    assert!(!is_safe_click_url("https://example.com/a b"));
    assert!(!is_safe_click_url("https://example.com/\x07"));
    assert!(!is_safe_click_url("https://"));
    assert!(!is_safe_click_url(""));
}
