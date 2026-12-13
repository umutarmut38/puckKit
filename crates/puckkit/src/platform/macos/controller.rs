//! Controller: wires the panels, menus, timer, and shell state together on the main thread.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, sel};
use objc2_app_kit::{NSApplicationDidChangeScreenParametersNotification, NSMenu};
use objc2_foundation::{NSNotificationCenter, NSRunLoop, NSRunLoopCommonModes, NSTimer};
use puck_client::{HelloMessage, Message};

use crate::config::RunError;
use crate::host::ClickAction;
use crate::layout::{Corner, PetSize, Rect};
use crate::pack::{Pack, PackRegistry, PackSummary};
use crate::transport::TransportCommand;

use super::bubble_panel::BubblePanel;
use super::focus;
use super::menu::{Menus, StatusBar};
use super::pet_panel::{FrameCache, PetInteraction, PetPanel};
use super::screens::{primary_screen, visible_screens};
use super::signals::take_stop_signal;
use super::state::{RenderUpdate, ShellState, Startup};
use super::{stop_app, with_controller};

/// Owns the native windows and routes commands, timer ticks, clicks, and menu actions to them.
pub(super) struct Controller {
    /// Proof that the controller lives on the main thread.
    mtm: MainThreadMarker,
    /// Packs the pet can switch to.
    registry: PackRegistry,
    /// The packs the menu offers, listed once at startup.
    packs: Vec<PackSummary>,
    /// Animation, preferences, placement, and host context.
    state: ShellState,
    /// The pet window.
    pet_panel: PetPanel,
    /// The speech bubble window.
    bubble_panel: BubblePanel,
    /// Builder of the menus and receiver of their actions.
    menus: Menus,
    /// The menu bar item.
    status_bar: StatusBar,
    /// Timer that ticks the animation at the frame rate of the pack.
    timer: RefCell<Retained<NSTimer>>,
    /// Frame rate the timer runs at.
    fps: Cell<u8>,
}

impl Controller {
    /// Opens the pet panel, the bubble panel, the menu bar item, and the timer.
    pub(super) fn new(mtm: MainThreadMarker, startup: Startup) -> Result<Self, RunError> {
        let Startup {
            registry,
            pack,
            prefs,
            prefs_path,
            host,
        } = startup;
        let frames = FrameCache::from_pack(&pack.pack).map_err(RunError::Platform)?;
        let fps = pack.pack.fps();
        let packs = registry.list();
        let screens = visible_screens(mtm);
        let primary = primary_screen(mtm);
        let state = ShellState::new(pack, prefs, prefs_path, host, primary, &screens);
        let first = state.current(&screens);
        let view = state.menu_view();

        let menus = Menus::new(mtm);
        let status_bar = menus.status_bar(&view, &packs);
        let pet_panel = PetPanel::new(
            mtm,
            frames,
            first.origin,
            first.size.points(),
            first.hidden,
            |event| {
                with_controller(|controller| controller.on_pet_interaction(event));
            },
            || with_controller(Controller::build_context_menu),
        );
        let bubble_panel = BubblePanel::new(mtm, || {
            with_controller(Controller::on_bubble_clicked);
        });
        let timer = make_timer(menus.target(), fps);
        watch_screens(menus.target());

        let controller = Self {
            mtm,
            registry,
            packs,
            state,
            pet_panel,
            bubble_panel,
            menus,
            status_bar,
            timer: RefCell::new(timer),
            fps: Cell::new(fps),
        };
        controller.apply_render(first, &screens);
        Ok(controller)
    }

    /// Applies one command from a transport.
    pub(super) fn handle_command(&self, command: TransportCommand) {
        match command {
            TransportCommand::Message(message) => self.handle_message(message),
            TransportCommand::Eof => self.quit(),
        }
    }

    /// Advances the animation by one frame, or ends the pet after SIGINT or SIGTERM.
    pub(super) fn on_tick(&self) {
        if take_stop_signal() {
            self.quit();
            return;
        }
        let screens = visible_screens(self.mtm);
        let update = self.state.tick(&screens);
        self.apply_render(update, &screens);
    }

    /// Applies what the pointer did to the pet: a drag, a drop, a click, or a hover.
    pub(super) fn on_pet_interaction(&self, event: PetInteraction) {
        let screens = visible_screens(self.mtm);
        let update = match event {
            PetInteraction::Dragged(origin) => self.state.drag_to(origin, &screens),
            PetInteraction::Dropped(origin) => self.state.drop_at(origin, &screens),
            PetInteraction::Poked => self.state.poke(&screens),
            PetInteraction::Hovered(hovered) => self.state.set_hovered(hovered, &screens),
        };
        self.apply_render(update, &screens);
    }

    /// Fits the pet and its bubble onto the displays after they changed.
    pub(super) fn on_screens_changed(&self) {
        let screens = visible_screens(self.mtm);
        let update = self.state.reclamp(&screens);
        self.apply_render(update, &screens);
    }

    /// Hides the pet when it shows, and shows it when it is hidden.
    pub(super) fn toggle_visibility(&self) {
        let hidden = !self.state.is_hidden();
        let screens = visible_screens(self.mtm);
        if let Some(update) = self.state.set_hidden(hidden, &screens) {
            self.status_bar.set_hidden(hidden);
            self.apply_render(update, &screens);
        }
    }

    /// Changes the pet size.
    pub(super) fn set_size(&self, size: PetSize) {
        let screens = visible_screens(self.mtm);
        if let Some(update) = self.state.set_size(size, &screens) {
            self.status_bar.set_size(size);
            self.apply_render(update, &screens);
        }
    }

    /// Parks the pet in `corner`, and shows it when it was hidden.
    pub(super) fn snap_to_corner(&self, corner: Corner) {
        let screens = visible_screens(self.mtm);
        if let Some(update) = self.state.snap_to_corner(corner, &screens) {
            self.status_bar.set_hidden(false);
            self.apply_render(update, &screens);
        }
    }

    /// Switches to the pack `id` that the user picked in the menu, and remembers the choice.
    pub(super) fn select_pack(&self, id: &str) {
        self.switch_pack(id, true);
    }

    /// Runs the click action that the host configured.
    pub(super) fn run_host_click_action(&self) {
        perform(self.state.host_click_action());
    }

    /// Ends the run loop, which returns control to the caller of `run`.
    pub(super) fn quit(&self) {
        stop_app(self.mtm);
    }

    /// Builds the context menu for a right-click on the pet.
    pub(super) fn build_context_menu(&self) -> Retained<NSMenu> {
        let view = self.state.menu_view();
        self.menus.context_menu(&view, &self.packs)
    }

    /// Dismisses the bubble and runs the click action that fits it.
    pub(super) fn on_bubble_clicked(&self) {
        let action = self.state.take_click_action();
        self.bubble_panel.hide();
        perform(action);
    }

    /// Takes everything the pet put on screen away and stops the timer and the observers.
    pub(super) fn shutdown(&self) {
        let timer = self.timer.borrow().clone();
        timer.invalidate();
        let observer: &AnyObject = self.menus.target();
        // SAFETY: `observer` was registered with this center in `watch_screens`.
        unsafe { NSNotificationCenter::defaultCenter().removeObserver(observer) };
        self.pet_panel.set_visible(false);
        self.bubble_panel.hide();
        self.status_bar.remove();
    }

    /// Routes one wire message.
    fn handle_message(&self, message: Message) {
        let screens = visible_screens(self.mtm);
        match message {
            Message::Hello(hello) => self.apply_hello(&hello, &screens),
            Message::State(state) => {
                let update = self.state.apply_state(state, &screens);
                self.apply_render(update, &screens);
            }
            Message::Event(event) => {
                let update = self.state.apply_event(event, &screens);
                self.apply_render(update, &screens);
            }
            Message::Pack { id } => self.switch_pack(&id, false),
            Message::Quit => self.quit(),
        }
    }

    /// Patches the host context and shows the new name, label, and click action.
    fn apply_hello(&self, hello: &HelloMessage, screens: &[Rect]) {
        self.state.apply_hello(hello);
        self.status_bar.show_host(&self.state.menu_view());
        // The bubble on screen may show a different footer hint now.
        let update = self.state.current(screens);
        self.apply_render(update, screens);
    }

    /// Loads the pack `id` and switches to it, or keeps the current pack and says why.
    fn switch_pack(&self, id: &str, remember: bool) {
        match self.registry.load(id) {
            Ok(pack) => self.apply_pack(pack, id, remember),
            Err(err) => eprintln!("[puck] cannot load pack `{id}`: {err}"),
        }
    }

    /// Shows `pack` instead of the current pack, keeping the current one when its frames fail.
    fn apply_pack(&self, pack: Pack, id: &str, remember: bool) {
        if let Err(err) = self.pet_panel.replace_frames(&pack) {
            eprintln!("[puck] cannot show pack `{id}`: {err}");
            return;
        }
        let fps = pack.fps();
        self.state.switch_pack(pack, id, remember);
        self.status_bar.set_pack(id);
        self.retime(fps);
        let screens = visible_screens(self.mtm);
        let update = self.state.current(&screens);
        self.apply_render(update, &screens);
    }

    /// Restarts the tick timer when the new pack runs at another frame rate.
    fn retime(&self, fps: u8) {
        if self.fps.replace(fps) == fps {
            return;
        }
        let timer = make_timer(self.menus.target(), fps);
        let old = self.timer.replace(timer);
        old.invalidate();
    }

    /// Hands what to draw to the panels and the status line.
    fn apply_render(&self, update: RenderUpdate, screens: &[Rect]) {
        let RenderUpdate {
            snapshot,
            hint,
            origin,
            size,
            mirrored,
            hidden,
            summary,
        } = update;
        self.pet_panel.place(origin, size.points());
        self.pet_panel.set_visible(!hidden);
        self.pet_panel
            .render(&snapshot.clip, snapshot.frame, mirrored);
        self.bubble_panel.sync(
            snapshot.bubble.as_ref(),
            hint.as_deref(),
            origin,
            size,
            screens,
            hidden,
        );
        if let Some(summary) = summary {
            self.status_bar.set_summary(&summary);
        }
    }
}

/// Does what a click asks for, and reports an action that could not be done.
fn perform(action: ClickAction) {
    let done = match &action {
        ClickAction::OpenUrl(url) => focus::open_http_url(url),
        ClickAction::FocusPid(pid) => focus::activate_pid(Some(*pid)),
        ClickAction::Dismiss => true,
    };
    if !done {
        eprintln!("[puck] cannot run click action {action:?}");
    }
}

/// Starts a repeating timer on the main run loop that sends `onTick:` to `target`.
fn make_timer(target: &AnyObject, fps: u8) -> Retained<NSTimer> {
    let interval = 1.0 / f64::from(fps.max(1));
    // SAFETY: `target` implements `onTick:` with the timer's callback signature.
    let timer = unsafe {
        NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(
            interval,
            target,
            sel!(onTick:),
            None,
            true,
        )
    };
    // The common modes keep the animation running while a menu is open.
    // SAFETY: the timer is valid and the mode is Foundation's own constant.
    unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
    timer
}

/// Makes `target` hear `onScreensChanged:` when displays connect, leave, or change size.
fn watch_screens(target: &AnyObject) {
    // SAFETY: `target` implements `onScreensChanged:`, and the name is AppKit's own constant.
    unsafe {
        NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
            target,
            sel!(onScreensChanged:),
            Some(NSApplicationDidChangeScreenParametersNotification),
            None,
        );
    }
}
