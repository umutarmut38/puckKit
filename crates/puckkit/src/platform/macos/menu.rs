//! Menus: the status bar item, the context menu, and the object that receives their actions.

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSControlStateValueOff, NSControlStateValueOn, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem,
    NSVariableStatusItemLength,
};
use objc2_foundation::{NSObject, NSString, NSTimer};

use crate::layout::{Corner, PetSize};
use crate::pack::PackSummary;

use super::controller::Controller;
use super::state::MenuView;
use super::with_controller;

/// Size presets in the order of the `Size` submenu, which is also the order of their tags.
const SIZES: [PetSize; 3] = [PetSize::Small, PetSize::Medium, PetSize::Large];

/// Titles of the `Snap to Corner` submenu, in the order of `Corner::ALL`.
const CORNER_TITLES: [&str; 4] = ["Top-Left", "Top-Right", "Bottom-Left", "Bottom-Right"];

/// Packs that must be offered before the `Pet` submenu is worth showing.
const MIN_PACKS_FOR_MENU: usize = 2;

/// Status line shown until the host sends a message that has text.
const NO_STATUS_TITLE: &str = "No status yet";

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and `MenuTarget` adds no `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct MenuTarget;

    impl MenuTarget {
        /// Advances the animation by one frame.
        #[unsafe(method(onTick:))]
        fn on_tick(&self, _timer: &NSTimer) {
            with_controller(Controller::on_tick);
        }

        /// Fits the pet and bubble to the displays after they changed.
        #[unsafe(method(onScreensChanged:))]
        fn on_screens_changed(&self, _notification: &AnyObject) {
            with_controller(Controller::on_screens_changed);
        }

        /// Hides or shows the pet.
        #[unsafe(method(toggleVisibility:))]
        fn toggle_visibility(&self, _sender: Option<&AnyObject>) {
            with_controller(Controller::toggle_visibility);
        }

        /// Resizes the pet to the preset in the item's tag.
        #[unsafe(method(setSize:))]
        fn set_size(&self, sender: Option<&AnyObject>) {
            let size = item_tag(sender).and_then(size_from_tag);
            if let Some(size) = size {
                with_controller(|controller| controller.set_size(size));
            }
        }

        /// Parks the pet in the corner in the item's tag.
        #[unsafe(method(snapToCorner:))]
        fn snap_to_corner(&self, sender: Option<&AnyObject>) {
            let corner = item_tag(sender).and_then(corner_from_tag);
            if let Some(corner) = corner {
                with_controller(|controller| controller.snap_to_corner(corner));
            }
        }

        /// Switches to the pack named by the item.
        #[unsafe(method(selectPack:))]
        fn select_pack(&self, sender: Option<&AnyObject>) {
            if let Some(id) = item_pack_id(sender) {
                with_controller(|controller| controller.select_pack(&id));
            }
        }

        /// Runs the click action of the host.
        #[unsafe(method(runClickAction:))]
        fn run_click_action(&self, _sender: Option<&AnyObject>) {
            with_controller(Controller::run_host_click_action);
        }

        /// Ends the pet.
        #[unsafe(method(quitPet:))]
        fn quit_pet(&self, _sender: Option<&AnyObject>) {
            with_controller(Controller::quit);
        }
    }
);

impl MenuTarget {
    /// Creates the action target.
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = mtm.alloc::<Self>().set_ivars(());
        // SAFETY: `init` is the designated initializer of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }
}

/// The menu bar item and the menu it opens.
pub(super) struct StatusBar {
    /// Proof that the bar is used on the main thread.
    mtm: MainThreadMarker,
    /// The item in the system menu bar.
    item: Retained<NSStatusItem>,
    /// The menu the item opens, whose items change while the pet runs.
    menu: PetMenu,
}

/// A built menu and the items that change while the pet runs.
struct PetMenu {
    /// The menu.
    menu: Retained<NSMenu>,
    /// Disabled line with the latest status.
    summary_item: Retained<NSMenuItem>,
    /// Item that runs the host-level click action.
    action_item: Retained<NSMenuItem>,
    /// Item that hides or shows the pet.
    toggle_item: Retained<NSMenuItem>,
    /// Items of the `Size` submenu, in the order of `SIZES`.
    size_items: Vec<Retained<NSMenuItem>>,
    /// Items of the `Pet` submenu with the registry id of their pack.
    pack_items: Vec<(String, Retained<NSMenuItem>)>,
}

/// Owns the action target and builds every menu of the pet.
pub(super) struct Menus {
    /// Object that receives the actions of every menu item and the timer.
    target: Retained<MenuTarget>,
    /// Thread marker for building menus.
    mtm: MainThreadMarker,
}

impl Menus {
    /// Creates the action target.
    pub(super) fn new(mtm: MainThreadMarker) -> Self {
        Self {
            target: MenuTarget::new(mtm),
            mtm,
        }
    }

    /// Returns the object that receives menu, timer, and notification callbacks.
    pub(super) fn target(&self) -> &AnyObject {
        self.target.as_ref()
    }

    /// Creates the menu bar item with its menu.
    pub(super) fn status_bar(&self, view: &MenuView, packs: &[PackSummary]) -> StatusBar {
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        let menu = self.build(view, packs);
        item.setMenu(Some(&menu.menu));
        let bar = StatusBar {
            mtm: self.mtm,
            item,
            menu,
        };
        bar.show_host(view);
        bar
    }

    /// Builds a fresh context menu for a right-click on the pet.
    pub(super) fn context_menu(&self, view: &MenuView, packs: &[PackSummary]) -> Retained<NSMenu> {
        self.build(view, packs).menu
    }

    /// Builds the menu: status, `Pet`, `Size`, `Snap to Corner`, the click action, hide, and quit.
    fn build(&self, view: &MenuView, packs: &[PackSummary]) -> PetMenu {
        let mtm = self.mtm;
        let menu = NSMenu::initWithTitle(mtm.alloc::<NSMenu>(), &NSString::from_str(&view.app));
        menu.setAutoenablesItems(false);

        let summary = if view.summary.is_empty() {
            NO_STATUS_TITLE
        } else {
            &view.summary
        };
        let summary_item = self.item(summary, None);
        summary_item.setEnabled(false);
        menu.addItem(&summary_item);
        menu.addItem(&NSMenuItem::separatorItem(mtm));

        let pack_items = self.pack_items(packs, &view.pack_key);
        if packs.len() >= MIN_PACKS_FOR_MENU {
            let items: Vec<_> = pack_items.iter().map(|(_, item)| item.clone()).collect();
            self.add_submenu(&menu, "Pet", &items);
        }
        let size_items = self.size_items(view.size);
        self.add_submenu(&menu, "Size", &size_items);
        let corner_items = self.corner_items();
        self.add_submenu(&menu, "Snap to Corner", &corner_items);

        let action_item = self.item(
            view.action_title.as_deref().unwrap_or(""),
            Some(sel!(runClickAction:)),
        );
        action_item.setHidden(view.action_title.is_none());
        menu.addItem(&action_item);
        let toggle_item = self.item(toggle_title(view.hidden), Some(sel!(toggleVisibility:)));
        menu.addItem(&toggle_item);
        menu.addItem(&NSMenuItem::separatorItem(mtm));
        menu.addItem(&self.item("Quit", Some(sel!(quitPet:))));

        PetMenu {
            menu,
            summary_item,
            action_item,
            toggle_item,
            size_items,
            pack_items,
        }
    }

    /// Creates one item per pack, checked when it is the pack in use.
    fn pack_items(
        &self,
        packs: &[PackSummary],
        active: &str,
    ) -> Vec<(String, Retained<NSMenuItem>)> {
        packs
            .iter()
            .map(|pack| {
                let title = if pack.name.is_empty() {
                    &pack.id
                } else {
                    &pack.name
                };
                let item = self.item(title, Some(sel!(selectPack:)));
                let id = NSString::from_str(&pack.id);
                let object: &AnyObject = id.as_ref();
                // SAFETY: the item retains the string, which carries no ownership rules of its own.
                unsafe { item.setRepresentedObject(Some(object)) };
                item.setState(check_state(pack.id == active));
                (pack.id.clone(), item)
            })
            .collect()
    }

    /// Creates the size items, checking `active`.
    fn size_items(&self, active: PetSize) -> Vec<Retained<NSMenuItem>> {
        SIZES
            .iter()
            .enumerate()
            .map(|(tag, size)| {
                let title = format!("{} ({} pt)", size_name(*size), size.points());
                let item = self.item(&title, Some(sel!(setSize:)));
                item.setTag(tag as isize);
                item.setState(check_state(*size == active));
                item
            })
            .collect()
    }

    /// Creates one item per corner.
    fn corner_items(&self) -> Vec<Retained<NSMenuItem>> {
        CORNER_TITLES
            .iter()
            .enumerate()
            .map(|(tag, title)| {
                let item = self.item(title, Some(sel!(snapToCorner:)));
                item.setTag(tag as isize);
                item
            })
            .collect()
    }

    /// Adds a parent item called `title` with a submenu that holds `items`.
    fn add_submenu(&self, menu: &NSMenu, title: &str, items: &[Retained<NSMenuItem>]) {
        let parent = self.item(title, None);
        let submenu = NSMenu::initWithTitle(self.mtm.alloc::<NSMenu>(), &NSString::from_str(title));
        submenu.setAutoenablesItems(false);
        for item in items {
            submenu.addItem(item);
        }
        menu.setSubmenu_forItem(Some(&submenu), &parent);
        menu.addItem(&parent);
    }

    /// Creates an item that sends `action` to the target, or a plain item without an action.
    fn item(&self, title: &str, action: Option<Sel>) -> Retained<NSMenuItem> {
        // SAFETY: the selectors are implemented by `MenuTarget` with the signature AppKit expects.
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                self.mtm.alloc::<NSMenuItem>(),
                &NSString::from_str(title),
                action,
                &NSString::new(),
            )
        };
        if action.is_some() {
            // SAFETY: the item does not retain its target, which the controller keeps alive.
            unsafe { item.setTarget(Some(self.target())) };
        }
        item
    }
}

impl StatusBar {
    /// Shows the app name and label of the host, and the title of the click action item.
    pub(super) fn show_host(&self, view: &MenuView) {
        if let Some(button) = self.item.button(self.mtm) {
            button.setTitle(&NSString::from_str(&format!("● {}", view.app)));
            let tooltip = view.label.as_deref().map(NSString::from_str);
            button.setToolTip(tooltip.as_deref());
        }
        let title = view.action_title.as_deref().unwrap_or("");
        self.menu.action_item.setTitle(&NSString::from_str(title));
        self.menu.action_item.setHidden(view.action_title.is_none());
    }

    /// Shows the latest status line.
    pub(super) fn set_summary(&self, summary: &str) {
        self.menu
            .summary_item
            .setTitle(&NSString::from_str(summary));
    }

    /// Takes the item out of the menu bar.
    pub(super) fn remove(&self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }

    /// Names the hide or show action after what it does next.
    pub(super) fn set_hidden(&self, hidden: bool) {
        self.menu
            .toggle_item
            .setTitle(&NSString::from_str(toggle_title(hidden)));
    }

    /// Checks the item of the size in use.
    pub(super) fn set_size(&self, active: PetSize) {
        for (size, item) in SIZES.iter().zip(&self.menu.size_items) {
            item.setState(check_state(*size == active));
        }
    }

    /// Checks the item of the pack in use.
    pub(super) fn set_pack(&self, active: &str) {
        for (id, item) in &self.menu.pack_items {
            item.setState(check_state(id == active));
        }
    }
}

/// Returns the tag of the menu item that sent an action.
fn item_tag(sender: Option<&AnyObject>) -> Option<isize> {
    let item = sender?.downcast_ref::<NSMenuItem>()?;
    Some(item.tag())
}

/// Returns the registry id of the pack that a `Pet` menu item stands for.
fn item_pack_id(sender: Option<&AnyObject>) -> Option<String> {
    let item = sender?.downcast_ref::<NSMenuItem>()?;
    let object = item.representedObject()?;
    let id = object.downcast::<NSString>().ok()?;
    Some(id.to_string())
}

/// Maps the tag of a `Size` item to its preset.
fn size_from_tag(tag: isize) -> Option<PetSize> {
    SIZES.get(usize::try_from(tag).ok()?).copied()
}

/// Maps the tag of a `Snap to Corner` item to its corner.
fn corner_from_tag(tag: isize) -> Option<Corner> {
    Corner::ALL.get(usize::try_from(tag).ok()?).copied()
}

/// Returns the name of a size preset.
fn size_name(size: PetSize) -> &'static str {
    match size {
        PetSize::Small => "Small",
        PetSize::Medium => "Medium",
        PetSize::Large => "Large",
    }
}

/// Returns the title of the item that hides or shows the pet.
fn toggle_title(hidden: bool) -> &'static str {
    if hidden { "Show Pet" } else { "Hide Pet" }
}

/// Returns the check state of an item.
fn check_state(checked: bool) -> isize {
    if checked {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    }
}
