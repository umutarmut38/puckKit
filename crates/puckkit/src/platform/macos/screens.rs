//! Display geometry: the visible screen rectangles in the coordinates of the layout math.

use objc2::MainThreadMarker;
use objc2_app_kit::NSScreen;
use objc2_foundation::NSRect;

use crate::layout::Rect;

/// Returns the visible area of every connected display, the primary display first.
pub(super) fn visible_screens(mtm: MainThreadMarker) -> Vec<Rect> {
    let screens = NSScreen::screens(mtm);
    (0..screens.count())
        .map(|index| rect_from_nsrect(screens.objectAtIndex(index).visibleFrame()))
        .collect()
}

/// Returns the visible area of the main display, or `None` without displays.
pub(super) fn primary_screen(mtm: MainThreadMarker) -> Option<Rect> {
    let main = NSScreen::mainScreen(mtm)?;
    Some(rect_from_nsrect(main.visibleFrame()))
}

/// Converts an AppKit rectangle to the layout rectangle.
fn rect_from_nsrect(rect: NSRect) -> Rect {
    Rect::new(
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    )
}
