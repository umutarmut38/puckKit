//! Shell state: the pure-Rust half of the controller, with every `RefCell` borrow kept inside.

use std::cell::RefCell;
use std::path::PathBuf;

use puck_client::{EventMessage, HelloMessage, StateMessage};

use crate::animator::{Animator, RenderSnapshot};
use crate::config::{PuckConfig, RunError};
use crate::host::{ClickAction, HostContext};
use crate::layout::{self, Corner, PetSize, Point, Rect};
use crate::pack::{KeyedPack, Pack, PackRegistry};
use crate::prefs::PetPrefs;

/// Longest status line, in characters, before it is cut with an ellipsis.
const MAX_SUMMARY_CHARS: usize = 64;

/// Where the pet starts when there is no display to place it on.
const FALLBACK_ORIGIN: Point = Point::new(layout::EDGE_INSET, layout::EDGE_INSET);

/// Everything the shell needs before it opens a window.
pub(super) struct Startup {
    /// Packs the pet can load.
    pub(super) registry: PackRegistry,
    /// Pack the pet starts with, and the registry key it was found by.
    pub(super) pack: KeyedPack,
    /// Saved or initial preferences.
    pub(super) prefs: PetPrefs,
    /// Where the preferences are saved, or `None` without a home directory.
    pub(super) prefs_path: Option<PathBuf>,
    /// Host context before any `hello`.
    pub(super) host: HostContext,
}

/// What the panels draw for one frame.
pub(super) struct RenderUpdate {
    /// Clip, frame, and bubble.
    pub(super) snapshot: RenderSnapshot,
    /// Footer hint of the bubble, or `None` when a click only dismisses it.
    pub(super) hint: Option<String>,
    /// Bottom-left origin of the pet panel.
    pub(super) origin: Point,
    /// Size preset of the pet panel.
    pub(super) size: PetSize,
    /// Whether the sprite is mirrored to face the middle of the display.
    pub(super) mirrored: bool,
    /// Whether the pet is hidden.
    pub(super) hidden: bool,
    /// The status line when it changed since the last update.
    pub(super) summary: Option<String>,
}

/// What the menus show.
pub(super) struct MenuView {
    /// Display name of the host app.
    pub(super) app: String,
    /// Workspace or context label.
    pub(super) label: Option<String>,
    /// Title of the menu item for the host-level click action, or `None` when there is none.
    pub(super) action_title: Option<String>,
    /// Status line.
    pub(super) summary: String,
    /// Size preset in use.
    pub(super) size: PetSize,
    /// Whether the pet is hidden.
    pub(super) hidden: bool,
    /// Registry id of the pack in use.
    pub(super) pack_key: String,
}

/// The mutable state of the shell, changed only through the methods of this type.
pub(super) struct ShellState {
    /// The state; borrowed for the length of one method and never across a platform call.
    inner: RefCell<Inner>,
}

/// The fields behind `ShellState`.
struct Inner {
    /// Clip, frame, and bubble engine.
    animator: Animator,
    /// Preferences as saved.
    prefs: PetPrefs,
    /// Where the preferences are saved.
    prefs_path: Option<PathBuf>,
    /// What `hello` messages said about the host.
    host: HostContext,
    /// Bottom-left origin of the pet panel.
    origin: Point,
    /// Registry id of the pack in use, which the pet menu checks.
    pack_key: String,
    /// The status line on show.
    last_summary: String,
}

impl Startup {
    /// Resolves the packs, preferences, and host context that `config` describes.
    pub(super) fn resolve(config: &PuckConfig) -> Result<Self, RunError> {
        let registry = config.pack_registry();
        let prefs_path = config.prefs_path();
        let prefs = config.load_prefs(prefs_path.as_deref());
        let saved_pack = prefs.pack_id.as_deref();
        let pack = config
            .resolve_initial_pack(&registry, saved_pack)
            .map_err(RunError::Pack)?;
        let host = HostContext::new(config.app_name());
        Ok(Self {
            registry,
            pack,
            prefs,
            prefs_path,
            host,
        })
    }
}

impl ShellState {
    /// Creates the state for a pet that starts with `pack` on the given displays.
    pub(super) fn new(
        pack: KeyedPack,
        prefs: PetPrefs,
        prefs_path: Option<PathBuf>,
        host: HostContext,
        primary: Option<Rect>,
        screens: &[Rect],
    ) -> Self {
        let origin = initial_origin(&prefs, primary, screens);
        let KeyedPack {
            key: pack_key,
            pack,
        } = pack;
        let animator = Animator::new(pack);
        let last_summary = format_summary(animator.summary());
        let inner = Inner {
            animator,
            prefs,
            prefs_path,
            host,
            origin,
            pack_key,
            last_summary,
        };
        Self {
            inner: RefCell::new(inner),
        }
    }

    /// Returns what to draw now, without advancing the animation.
    pub(super) fn current(&self, screens: &[Rect]) -> RenderUpdate {
        self.with(|inner| {
            let snapshot = inner.animator.current();
            inner.render(snapshot, screens)
        })
    }

    /// Advances the animation by one frame and returns what to draw.
    pub(super) fn tick(&self, screens: &[Rect]) -> RenderUpdate {
        self.with(|inner| {
            let snapshot = inner.animator.tick();
            inner.render(snapshot, screens)
        })
    }

    /// Applies a `state` message.
    pub(super) fn apply_state(&self, msg: StateMessage, screens: &[Rect]) -> RenderUpdate {
        self.with(|inner| {
            let StateMessage {
                state,
                title,
                detail,
                tone,
                click_url,
            } = msg;
            inner
                .animator
                .apply_state(state, title, detail, tone, click_url);
            inner.render_current(screens)
        })
    }

    /// Applies an `event` message.
    pub(super) fn apply_event(&self, msg: EventMessage, screens: &[Rect]) -> RenderUpdate {
        self.with(|inner| {
            let EventMessage {
                state,
                title,
                detail,
                tone,
                hold_secs,
                sticky_bubble,
                click_url,
            } = msg;
            inner.animator.apply_event(
                state,
                title,
                detail,
                tone,
                hold_secs,
                sticky_bubble,
                click_url,
            );
            inner.render_current(screens)
        })
    }

    /// Applies a `hello` message to the host context.
    pub(super) fn apply_hello(&self, hello: &HelloMessage) {
        self.with(|inner| inner.host.apply_hello(hello));
    }

    /// Reacts to a click on the pet.
    pub(super) fn poke(&self, screens: &[Rect]) -> RenderUpdate {
        self.with(|inner| {
            inner.animator.poke();
            inner.render_current(screens)
        })
    }

    /// Records whether the pointer is over the pet.
    pub(super) fn set_hovered(&self, hovered: bool, screens: &[Rect]) -> RenderUpdate {
        self.with(|inner| {
            inner.animator.set_hovered(hovered);
            inner.render_current(screens)
        })
    }

    /// Moves the pet to `origin` while it is being dragged.
    pub(super) fn drag_to(&self, origin: Point, screens: &[Rect]) -> RenderUpdate {
        self.with(|inner| {
            inner.origin = origin;
            inner.render_current(screens)
        })
    }

    /// Drops the pet at `origin`, snapped to a corner or clamped onto a display, and saves it.
    pub(super) fn drop_at(&self, origin: Point, screens: &[Rect]) -> RenderUpdate {
        let update = self.with(|inner| {
            let size = inner.prefs.size;
            inner.origin = layout::snap_or_clamp(origin, size, screens);
            inner.prefs.position = Some(inner.origin);
            inner.render_current(screens)
        });
        self.save_prefs();
        update
    }

    /// Moves the pet back onto the displays after they changed.
    pub(super) fn reclamp(&self, screens: &[Rect]) -> RenderUpdate {
        self.with(|inner| {
            inner.origin = layout::clamp_to_screens(inner.origin, inner.prefs.size, screens);
            inner.render_current(screens)
        })
    }

    /// Changes the pet size, anchored to the nearest screen edges, and saves it.
    pub(super) fn set_size(&self, size: PetSize, screens: &[Rect]) -> Option<RenderUpdate> {
        let update = self.with(|inner| {
            let old_size = inner.prefs.size;
            if old_size == size {
                return None;
            }
            inner.origin = layout::resize_anchor(inner.origin, old_size, size, screens);
            inner.prefs.size = size;
            if inner.prefs.position.is_some() {
                inner.prefs.position = Some(inner.origin);
            }
            Some(inner.render_current(screens))
        });
        self.save_if_changed(&update);
        update
    }

    /// Parks the pet in `corner` of the display it is on, shows it, and saves the position.
    pub(super) fn snap_to_corner(&self, corner: Corner, screens: &[Rect]) -> Option<RenderUpdate> {
        let update = self.with(|inner| {
            let size = inner.prefs.size;
            let screen = screen_holding(inner.origin, size, screens)?;
            inner.origin = layout::corner_origin(screen, corner, size);
            inner.prefs.position = Some(inner.origin);
            inner.prefs.hidden = false;
            inner.animator.set_hovered(false);
            Some(inner.render_current(screens))
        });
        self.save_if_changed(&update);
        update
    }

    /// Hides or shows the pet and saves the choice, or returns `None` when nothing changes.
    pub(super) fn set_hidden(&self, hidden: bool, screens: &[Rect]) -> Option<RenderUpdate> {
        let update = self.with(|inner| {
            if inner.prefs.hidden == hidden {
                return None;
            }
            inner.prefs.hidden = hidden;
            if hidden {
                inner.animator.set_hovered(false);
            }
            Some(inner.render_current(screens))
        });
        self.save_if_changed(&update);
        update
    }

    /// Tells whether the pet is hidden.
    pub(super) fn is_hidden(&self) -> bool {
        self.with(|inner| inner.prefs.hidden)
    }

    /// Switches to `pack`, found in the registry as `key`, and saves the choice when `remember`.
    pub(super) fn switch_pack(&self, pack: Pack, key: &str, remember: bool) {
        self.with(|inner| {
            inner.animator.set_pack(pack);
            inner.pack_key = key.to_owned();
            if remember {
                inner.prefs.pack_id = Some(key.to_owned());
            }
        });
        if remember {
            self.save_prefs();
        }
    }

    /// Dismisses the bubble and returns what its click should do.
    pub(super) fn take_click_action(&self) -> ClickAction {
        self.with(|inner| {
            let action = inner.click_action();
            inner.animator.dismiss_bubble();
            action
        })
    }

    /// Returns the host-level click action, which the menu item runs.
    pub(super) fn host_click_action(&self) -> ClickAction {
        self.with(|inner| inner.host.click_action(None))
    }

    /// Returns what the menus show.
    pub(super) fn menu_view(&self) -> MenuView {
        self.with(|inner| MenuView {
            app: inner.host.app().to_owned(),
            label: inner.host.label().map(str::to_owned),
            action_title: inner.host.menu_action_title(),
            summary: inner.last_summary.clone(),
            size: inner.prefs.size,
            hidden: inner.prefs.hidden,
            pack_key: inner.pack_key.clone(),
        })
    }

    /// Runs `f` on the state; this is the only place that borrows it.
    fn with<R>(&self, f: impl FnOnce(&mut Inner) -> R) -> R {
        f(&mut self.inner.borrow_mut())
    }

    /// Saves the preferences when `update` says that something changed.
    fn save_if_changed(&self, update: &Option<RenderUpdate>) {
        if update.is_some() {
            self.save_prefs();
        }
    }

    /// Saves the preferences, which happens after the borrow ended.
    fn save_prefs(&self) {
        let (prefs, path) = self.with(|inner| (inner.prefs.clone(), inner.prefs_path.clone()));
        let Some(path) = path else {
            return;
        };
        if let Err(err) = prefs.save(&path) {
            eprintln!("[puck] cannot save preferences: {err}");
        }
    }
}

impl Inner {
    /// Builds what to draw for the animator's current frame.
    fn render_current(&mut self, screens: &[Rect]) -> RenderUpdate {
        let snapshot = self.animator.current();
        self.render(snapshot, screens)
    }

    /// Builds what to draw for `snapshot` and notes a changed status line.
    fn render(&mut self, snapshot: RenderSnapshot, screens: &[Rect]) -> RenderUpdate {
        let summary = format_summary(self.animator.summary());
        let summary_changed = summary != self.last_summary;
        if summary_changed {
            self.last_summary.clone_from(&summary);
        }
        let size = self.prefs.size;
        let facing = self.animator.pack().facing();
        let click_url = snapshot
            .bubble
            .as_ref()
            .and_then(|bubble| bubble.click_url.as_deref());
        RenderUpdate {
            hint: self.host.click_hint(click_url),
            origin: self.origin,
            size,
            mirrored: layout::should_mirror(self.origin, size, screens, facing),
            hidden: self.prefs.hidden,
            summary: summary_changed.then_some(summary),
            snapshot,
        }
    }

    /// Returns what a click on the bubble on screen does.
    fn click_action(&self) -> ClickAction {
        self.host.click_action(self.animator.active_click_url())
    }
}

/// Picks the starting origin: the saved position kept on a display, else the main display's corner.
fn initial_origin(prefs: &PetPrefs, primary: Option<Rect>, screens: &[Rect]) -> Point {
    if let Some(saved) = prefs.position {
        return layout::clamp_to_screens(saved, prefs.size, screens);
    }
    let display = primary.or_else(|| screens.first().copied());
    match display {
        Some(display) => layout::corner_origin(display, Corner::BottomRight, prefs.size),
        None => FALLBACK_ORIGIN,
    }
}

/// Returns the display that holds the center of the pet, else the first display.
fn screen_holding(origin: Point, size: PetSize, screens: &[Rect]) -> Option<Rect> {
    let half = size.points() / 2.0;
    let (cx, cy) = (origin.x + half, origin.y + half);
    let holds = |screen: &&Rect| {
        cx >= screen.x && cx < screen.max_x() && cy >= screen.y && cy < screen.max_y()
    };
    screens
        .iter()
        .find(holds)
        .or_else(|| screens.first())
        .copied()
}

/// Joins title and detail into one status line of at most `MAX_SUMMARY_CHARS` characters.
fn format_summary((title, detail): (&str, &str)) -> String {
    let line = if detail.trim().is_empty() {
        title.to_owned()
    } else {
        format!("{title} — {detail}")
    };
    if line.chars().count() <= MAX_SUMMARY_CHARS {
        return line;
    }
    let mut cut: String = line.chars().take(MAX_SUMMARY_CHARS - 1).collect();
    cut.push('…');
    cut
}

/// Unit tests for the startup pack key.
#[cfg(test)]
#[path = "../../../tests/unit/platform/macos/state.rs"]
mod tests;
