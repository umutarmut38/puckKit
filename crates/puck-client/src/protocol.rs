//! Wire protocol v1: the NDJSON messages host apps send to drive a puckKit pet.

use std::io::{self, Write};

use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Protocol version carried in the `v` field of every line.
pub const PROTOCOL_VERSION: u32 = 1;

/// Seconds an event clip plays when `hold_secs` is omitted.
const DEFAULT_HOLD_SECS: u64 = 4;

pub mod states {
    //! Standard state names; hosts may also send custom strings.

    /// Pet is asleep.
    pub const SLEEP: &str = "sleep";
    /// Pet is resting with nothing to do.
    pub const IDLE: &str = "idle";
    /// Host is busy running a task.
    pub const WORKING: &str = "working";
    /// Host is planning or waiting on a result.
    pub const THINKING: &str = "thinking";
    /// Something went well.
    pub const HAPPY: &str = "happy";
    /// Something went very well.
    pub const CELEBRATE: &str = "celebrate";
    /// Something went badly.
    pub const SAD: &str = "sad";
    /// Something needs attention now.
    pub const ANGRY: &str = "angry";
    /// A task failed.
    pub const ERROR: &str = "error";
}

/// Visual tone of a speech bubble.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    /// Neutral information.
    #[default]
    Info,
    /// Success.
    Ok,
    /// Needs a look soon.
    Warn,
    /// Failure.
    Error,
}

/// A JSON field that is either omitted, explicitly `null`, or set to a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Patch<T> {
    /// Field was omitted; keep the current value.
    Absent,
    /// Field was `null`; clear the current value.
    Null,
    /// Field carried a new value.
    Value(T),
}

impl<T> Patch<T> {
    /// Returns true when the field was omitted, so serializers can skip it.
    pub fn is_absent(&self) -> bool {
        matches!(self, Patch::Absent)
    }
}

impl<T> Default for Patch<T> {
    /// Defaults to `Absent` so a missing JSON field leaves the value untouched.
    fn default() -> Self {
        Patch::Absent
    }
}

impl<T: Serialize> Serialize for Patch<T> {
    /// Writes `Value` as itself; `Absent` is expected to be skipped by the caller.
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Patch::Value(value) => serializer.serialize_some(value),
            Patch::Absent | Patch::Null => serializer.serialize_none(),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Patch<T> {
    /// Maps `null` to `Null` and any other value to `Value`; `Absent` comes from `serde(default)`.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Option::<T>::deserialize(deserializer)?;
        Ok(value.map_or(Patch::Null, Patch::Value))
    }
}

/// Optional handshake; only the fields present on the wire patch the current context.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloMessage {
    /// Display name of the host app.
    #[serde(default, skip_serializing_if = "Patch::is_absent")]
    pub app: Patch<String>,
    /// Workspace or context label.
    #[serde(default, skip_serializing_if = "Patch::is_absent")]
    pub label: Patch<String>,
    /// Process whose window a bubble click should activate.
    #[serde(default, skip_serializing_if = "Patch::is_absent")]
    pub focus_pid: Patch<u32>,
    /// Default `http(s)` URL opened on click.
    #[serde(default, skip_serializing_if = "Patch::is_absent")]
    pub click_url: Patch<String>,
}

/// Continuous ambient status; silent when both `title` and `detail` are empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateMessage {
    /// Standard or custom state name.
    pub state: String,
    /// Bubble headline.
    #[serde(default)]
    pub title: String,
    /// Bubble body text.
    #[serde(default)]
    pub detail: String,
    /// Bubble tone.
    #[serde(default)]
    pub tone: Tone,
    /// `http(s)` URL opened when this bubble is clicked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click_url: Option<String>,
}

impl StateMessage {
    /// Creates a silent, info-toned state update.
    pub fn new(state: impl Into<String>) -> Self {
        Self {
            state: state.into(),
            title: String::new(),
            detail: String::new(),
            tone: Tone::default(),
            click_url: None,
        }
    }

    /// Sets the bubble headline.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Sets the bubble body text.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    /// Sets the bubble tone.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Sets the URL opened when this bubble is clicked.
    pub fn click_url(mut self, url: impl Into<String>) -> Self {
        self.click_url = Some(url.into());
        self
    }
}

/// Transient reaction that plays for `hold_secs` before the pet returns to its state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventMessage {
    /// Standard or custom state name to play.
    pub state: String,
    /// Bubble headline.
    #[serde(default)]
    pub title: String,
    /// Bubble body text.
    #[serde(default)]
    pub detail: String,
    /// Bubble tone.
    #[serde(default)]
    pub tone: Tone,
    /// Seconds to hold the clip; `0` holds until the next state or event.
    #[serde(default = "default_hold_secs")]
    pub hold_secs: u64,
    /// Keep the bubble visible until it is clicked or replaced.
    #[serde(default)]
    pub sticky_bubble: bool,
    /// `http(s)` URL opened when this bubble is clicked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub click_url: Option<String>,
}

impl EventMessage {
    /// Creates a silent, info-toned event held for the default 4 seconds.
    pub fn new(state: impl Into<String>) -> Self {
        Self {
            state: state.into(),
            title: String::new(),
            detail: String::new(),
            tone: Tone::default(),
            hold_secs: DEFAULT_HOLD_SECS,
            sticky_bubble: false,
            click_url: None,
        }
    }

    /// Sets the bubble headline.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Sets the bubble body text.
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = detail.into();
        self
    }

    /// Sets the bubble tone.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }

    /// Sets how many seconds the clip is held; `0` holds until replaced.
    pub fn hold_secs(mut self, secs: u64) -> Self {
        self.hold_secs = secs;
        self
    }

    /// Sets whether the bubble stays visible until clicked or replaced.
    pub fn sticky(mut self, sticky: bool) -> Self {
        self.sticky_bubble = sticky;
        self
    }

    /// Sets the URL opened when this bubble is clicked.
    pub fn click_url(mut self, url: impl Into<String>) -> Self {
        self.click_url = Some(url.into());
        self
    }
}

/// One protocol message, tagged by the `type` field on the wire.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    /// Handshake that patches the host context.
    Hello(HelloMessage),
    /// Continuous ambient status.
    State(StateMessage),
    /// Transient reaction.
    Event(EventMessage),
    /// Runtime pet pack switch.
    Pack {
        /// Built-in pack ID, user pack ID, or directory path.
        id: String,
    },
    /// Graceful shutdown.
    Quit,
}

/// Envelope that adds the protocol version next to the flattened message fields.
#[derive(Serialize, Deserialize)]
struct Frame<M> {
    /// Protocol version of the line.
    v: u32,
    /// Message fields flattened next to `v`.
    #[serde(flatten)]
    message: M,
}

/// Parses one NDJSON line; garbage, unknown types, and other protocol versions yield `None`.
pub fn parse_line(line: &str) -> Option<Message> {
    let frame: Frame<Message> = serde_json::from_str(line).ok()?;
    (frame.v == PROTOCOL_VERSION).then_some(frame.message)
}

/// Formats a message as one JSON line without the trailing newline.
pub fn to_line(msg: &Message) -> Result<String, serde_json::Error> {
    let frame = Frame {
        v: PROTOCOL_VERSION,
        message: msg,
    };
    serde_json::to_string(&frame)
}

/// Writes one message as a newline-terminated line, in a single write so lines never interleave.
pub(crate) fn write_line<W: Write>(writer: &mut W, msg: &Message) -> io::Result<()> {
    let mut line = to_line(msg)?;
    line.push('\n');
    writer.write_all(line.as_bytes())?;
    writer.flush()
}

/// Accepts only `http://` or `https://` URLs with a host and no whitespace or control characters.
pub fn is_safe_click_url(url: &str) -> bool {
    let Some(after_scheme) = strip_http_scheme(url) else {
        return false;
    };
    starts_with_host(after_scheme) && !has_whitespace_or_control(url)
}

/// Returns the text after `https://` or `http://`, or `None` for any other scheme.
fn strip_http_scheme(url: &str) -> Option<&str> {
    url.strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
}

/// Returns true when the text begins with a host character (letter, digit, or IPv6 `[`).
fn starts_with_host(after_scheme: &str) -> bool {
    after_scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '[')
}

/// Returns true when the URL contains characters that could smuggle extra arguments or lines.
fn has_whitespace_or_control(url: &str) -> bool {
    url.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// Supplies the serde default for `EventMessage::hold_secs`.
fn default_hold_secs() -> u64 {
    DEFAULT_HOLD_SECS
}
