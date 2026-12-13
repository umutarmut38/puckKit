//! Click actions on macOS: activate the app that owns a process, or open a validated web link.

use std::collections::HashSet;
use std::mem;

use objc2_app_kit::{
    NSApplicationActivationOptions, NSApplicationActivationPolicy, NSRunningApplication,
    NSWorkspace,
};
use objc2_foundation::{NSString, NSURL};
use puck_client::is_safe_click_url;

/// Most processes the ancestor walk looks at before it gives up.
const MAX_WALK_DEPTH: usize = 32;

/// Activates the regular GUI application that owns `pid`, or the nearest ancestor that does.
pub(super) fn activate_pid(pid: Option<u32>) -> bool {
    let Some(start_pid) = pid else {
        return false;
    };
    let Some(app_pid) = find_ancestor_pid(start_pid, parent_pid, is_regular_app) else {
        return false;
    };
    let Some(app) = running_application(app_pid) else {
        return false;
    };
    // Plain activation does not bring a window of another app forward on recent macOS versions.
    #[allow(deprecated)]
    let options = NSApplicationActivationOptions::ActivateAllWindows
        | NSApplicationActivationOptions::ActivateIgnoringOtherApps;
    app.activateWithOptions(options)
}

/// Opens `url` with the system handler, but only when it is a safe `http(s)` URL.
pub(super) fn open_http_url(url: &str) -> bool {
    if !is_safe_click_url(url) {
        return false;
    }
    let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) else {
        return false;
    };
    NSWorkspace::sharedWorkspace().openURL(&url)
}

/// Walks parent processes from `start_pid` until `is_match` accepts one or the chain ends.
pub(super) fn find_ancestor_pid<F, P>(
    start_pid: u32,
    mut parent_of: F,
    mut is_match: P,
) -> Option<u32>
where
    F: FnMut(u32) -> Option<u32>,
    P: FnMut(u32) -> bool,
{
    let mut visited = HashSet::new();
    let mut current = start_pid;
    for _ in 0..MAX_WALK_DEPTH {
        // Process 1 and below are the system's own, never an application window.
        if current <= 1 || !visited.insert(current) {
            return None;
        }
        if is_match(current) {
            return Some(current);
        }
        current = parent_of(current)?;
    }
    None
}

/// Asks `libproc` for the parent of `pid`, or `None` when the process is gone.
fn parent_pid(pid: u32) -> Option<u32> {
    let raw_pid = libc::c_int::try_from(pid).ok()?;
    let size = libc::c_int::try_from(mem::size_of::<libc::proc_bsdinfo>()).ok()?;
    // SAFETY: `proc_bsdinfo` is plain data for which all-zero bytes are a valid value.
    let mut info: libc::proc_bsdinfo = unsafe { mem::zeroed() };
    // SAFETY: `info` is a writable buffer of exactly `size` bytes for this flavor.
    let written = unsafe {
        libc::proc_pidinfo(
            raw_pid,
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast::<libc::c_void>(),
            size,
        )
    };
    (written == size).then_some(info.pbi_ppid)
}

/// Tells whether `pid` belongs to a running application that shows up in the Dock.
fn is_regular_app(pid: u32) -> bool {
    running_application(pid)
        .is_some_and(|app| app.activationPolicy() == NSApplicationActivationPolicy::Regular)
}

/// Returns the running application with process id `pid`.
fn running_application(pid: u32) -> Option<objc2::rc::Retained<NSRunningApplication>> {
    let raw_pid = libc::pid_t::try_from(pid).ok()?;
    NSRunningApplication::runningApplicationWithProcessIdentifier(raw_pid)
}

/// Unit tests for the ancestor walk.
#[cfg(test)]
#[path = "../../../tests/unit/platform/macos/focus.rs"]
mod tests;
