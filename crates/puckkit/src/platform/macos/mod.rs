//! macOS shell: the AppKit accessory app that shows the pet, its speech bubble, and its menus.

/// The floating speech bubble card.
mod bubble_panel;
/// Delivery of transport commands to the main thread.
mod commands;
/// The main-thread controller that ties panels, menus, timer, and state together.
mod controller;
/// Click actions: focus an app window or open a web link.
mod focus;
/// The status bar item and the context menu.
mod menu;
/// The floating pet sprite panel.
mod pet_panel;
/// Visible screen rectangles in layout coordinates.
mod screens;
/// SIGINT and SIGTERM handling.
mod signals;
/// The pure-Rust shell state.
mod state;
/// The stdin reader that a finished run can stop.
mod stdin_reader;

use std::cell::RefCell;
use std::rc::Rc;

use objc2::MainThreadMarker;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSEvent, NSEventModifierFlags, NSEventType,
};
use objc2_foundation::NSPoint;

use crate::config::{PuckConfig, RunError};

use self::commands::Transport;
use self::controller::Controller;
use self::signals::StopSignals;
use self::state::Startup;
use super::CommandSource;

thread_local! {
    /// The running controller, which callbacks from AppKit and from other threads find here.
    static CONTROLLER: RefCell<Option<Rc<Controller>>> = const { RefCell::new(None) };
}

/// Shows the pet and blocks the main thread until it is told to quit.
pub(crate) fn run(config: PuckConfig, source: CommandSource) -> Result<(), RunError> {
    let mtm = MainThreadMarker::new().ok_or_else(not_on_main_thread)?;
    // The handlers come first, so a stop signal during startup waits for the normal teardown
    // instead of killing the process while its socket is bound.
    let signals = StopSignals::install();
    let startup = Startup::resolve(&config)?;
    let transport = Transport::prepare(source)?;

    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    // A socket that is already served is dropped, and so unlinked, if the controller fails.
    let delivery = transport.start();
    let controller = Controller::new(mtm, startup)?;
    install(controller);

    app.run();

    uninstall();
    // The transport goes before the signals, so the socket is gone before the old handlers return.
    drop(delivery);
    drop(signals);
    Ok(())
}

/// Runs `f` on the controller, or returns `None` when no pet is running.
fn with_controller<R>(f: impl FnOnce(&Controller) -> R) -> Option<R> {
    // The controller is cloned out so that `f` can start another callback without a borrow held.
    let controller = CONTROLLER.with(|slot| slot.borrow().clone());
    controller.map(|controller| f(&controller))
}

/// Makes `controller` the one that callbacks reach.
fn install(controller: Controller) {
    CONTROLLER.with(|slot| *slot.borrow_mut() = Some(Rc::new(controller)));
}

/// Removes the controller and takes the pet off screen.
fn uninstall() {
    let controller = CONTROLLER.with(|slot| slot.borrow_mut().take());
    if let Some(controller) = controller {
        controller.shutdown();
    }
}

/// Makes `run` return, after the pending event is handled.
fn stop_app(mtm: MainThreadMarker) {
    let app = NSApplication::sharedApplication(mtm);
    app.stop(None);
    // `stop:` only takes effect when the loop handles another event, so it gets an empty one.
    let wake_up = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
        NSEventType::ApplicationDefined,
        NSPoint::ZERO,
        NSEventModifierFlags::empty(),
        0.0,
        0,
        None,
        0,
        0,
        0,
    );
    if let Some(event) = wake_up {
        app.postEvent_atStart(&event, true);
    }
}

/// Builds the error for a caller that is not on the main thread.
fn not_on_main_thread() -> RunError {
    RunError::Platform("the pet must run on the main thread".to_owned())
}
