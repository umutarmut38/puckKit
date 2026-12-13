//! Host context: what `hello` messages say about the host app and the click action they imply.

use puck_client::{HelloMessage, Patch, is_safe_click_url};

/// App name shown when neither the startup configuration nor a `hello` provides a usable one.
const FALLBACK_APP: &str = "puck";

/// What a click on a speech bubble or on the menu action does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickAction {
    /// Opens this `http(s)` URL with the system handler.
    OpenUrl(String),
    /// Activates the window of the application that owns this process.
    FocusPid(u32),
    /// Only dismisses the bubble.
    Dismiss,
}

/// The host app as far as `hello` messages describe it, on top of the startup app name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostContext {
    /// App name from the startup configuration, shown when `hello` sets none.
    startup_app: String,
    /// Display name that `hello` set, if any.
    app: Option<String>,
    /// Workspace or context label.
    label: Option<String>,
    /// Process whose window a click activates.
    focus_pid: Option<u32>,
    /// Default URL a click opens.
    click_url: Option<String>,
}

impl HostContext {
    /// Creates a context that shows `startup_app`, or `puck` when that name is blank.
    pub fn new(startup_app: &str) -> Self {
        Self {
            startup_app: non_blank(startup_app).unwrap_or(FALLBACK_APP).to_owned(),
            app: None,
            label: None,
            focus_pid: None,
            click_url: None,
        }
    }

    /// Patches the context: a present field is set, `null` clears it, and an omitted one stays.
    pub fn apply_hello(&mut self, hello: &HelloMessage) {
        patch_field(&mut self.app, &hello.app);
        patch_field(&mut self.label, &hello.label);
        patch_field(&mut self.focus_pid, &hello.focus_pid);
        patch_field(&mut self.click_url, &hello.click_url);
        // A blank name would leave the menu bar title empty, so it counts as cleared.
        self.app.take_if(|app| app.trim().is_empty());
    }

    /// Returns the display name of the host app.
    pub fn app(&self) -> &str {
        self.app.as_deref().unwrap_or(&self.startup_app)
    }

    /// Returns the workspace or context label.
    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    /// Picks what a click does: the bubble's URL, else the focus pid, else the default URL.
    pub fn click_action(&self, bubble_click_url: Option<&str>) -> ClickAction {
        let bubble_url = bubble_click_url.filter(|url| is_safe_click_url(url));
        if let Some(url) = bubble_url {
            return ClickAction::OpenUrl(url.to_owned());
        }
        if let Some(pid) = self.focus_pid {
            return ClickAction::FocusPid(pid);
        }
        match self
            .click_url
            .as_deref()
            .filter(|url| is_safe_click_url(url))
        {
            Some(url) => ClickAction::OpenUrl(url.to_owned()),
            None => ClickAction::Dismiss,
        }
    }

    /// Returns the footer hint of a bubble, or `None` when a click only dismisses it.
    pub fn click_hint(&self, bubble_click_url: Option<&str>) -> Option<String> {
        match self.click_action(bubble_click_url) {
            ClickAction::OpenUrl(_) => Some("Click to open link →".to_owned()),
            ClickAction::FocusPid(_) => Some(format!("Click to jump to {} →", self.app())),
            ClickAction::Dismiss => None,
        }
    }

    /// Returns the title of the menu item for the host-level action, or `None` when none applies.
    pub fn menu_action_title(&self) -> Option<String> {
        match self.click_action(None) {
            ClickAction::OpenUrl(_) => Some("Open Link".to_owned()),
            ClickAction::FocusPid(_) => Some(format!("Focus {}", self.app())),
            ClickAction::Dismiss => None,
        }
    }
}

/// Applies one `hello` field to `current`.
fn patch_field<T: Clone>(current: &mut Option<T>, patch: &Patch<T>) {
    match patch {
        Patch::Absent => {}
        Patch::Null => *current = None,
        Patch::Value(value) => *current = Some(value.clone()),
    }
}

/// Returns `text` unless it is empty or only whitespace.
fn non_blank(text: &str) -> Option<&str> {
    Some(text).filter(|text| !text.trim().is_empty())
}
