//! Bubble panel: a floating non-activating HUD card that shows the pet's speech bubble.

use std::cell::{Cell, RefCell};

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSFont, NSLineBreakMode, NSPanel, NSResponder,
    NSStatusWindowLevel, NSTextField, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize, NSString};
use puck_client::Tone;

use crate::animator::Bubble;
use crate::layout::{self, PetSize, Point, Rect};

/// Narrowest card width in points.
const MIN_WIDTH: f64 = 180.0;

/// Widest card width in points.
const MAX_WIDTH: f64 = 270.0;

/// Horizontal padding between the card edge and its text, in points.
const PAD_X: f64 = 12.0;

/// Vertical padding between the card edge and its text, in points.
const PAD_Y: f64 = 10.0;

/// Gap between the title and the detail, in points.
const GAP_DETAIL: f64 = 3.0;

/// Gap between the text and the footer hint, in points.
const GAP_HINT: f64 = 6.0;

/// Corner radius of the card in points.
const CORNER_RADIUS: f64 = 11.0;

/// Width of the tone-tinted border in points.
const BORDER_WIDTH: f64 = 1.0;

/// Height the card has before its first bubble, in points.
const INITIAL_HEIGHT: f64 = 68.0;

/// What the panel shows: the bubble and the click hint under it.
#[derive(Clone, PartialEq)]
struct Content {
    /// The bubble.
    bubble: Bubble,
    /// Footer hint naming the click action, or `None` when a click only dismisses the bubble.
    hint: Option<String>,
}

/// The speech bubble window next to the pet.
pub(super) struct BubblePanel {
    /// The borderless panel.
    panel: Retained<NSPanel>,
    /// HUD backdrop that is the panel's content view.
    effect_view: Retained<NSVisualEffectView>,
    /// Transparent view over the card that catches clicks.
    click_view: Retained<BubbleClickView>,
    /// Bold headline.
    title_label: Retained<NSTextField>,
    /// Secondary line.
    detail_label: Retained<NSTextField>,
    /// Footer line naming the click action.
    hint_label: Retained<NSTextField>,
    /// What is laid out now, or `None` while hidden.
    content: RefCell<Option<Content>>,
    /// Bottom-left origin of the panel when last placed.
    origin: Cell<Option<Point>>,
    /// Width and height of the card in points.
    size: Cell<(f64, f64)>,
    /// Whether the panel is on screen.
    visible: Cell<bool>,
}

impl BubblePanel {
    /// Creates a hidden bubble panel that calls `on_click` when the card is clicked.
    pub(super) fn new(mtm: MainThreadMarker, on_click: impl Fn() + 'static) -> Self {
        let initial = NSRect::new(NSPoint::ZERO, NSSize::new(MIN_WIDTH, INITIAL_HEIGHT));
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            mtm.alloc::<NSPanel>(),
            initial,
            style,
            NSBackingStoreType::Buffered,
            false,
        );
        configure_panel(&panel);

        let bounds = NSRect::new(NSPoint::ZERO, initial.size);
        let effect_view = build_effect_view(mtm, bounds);
        let title_label = build_label(
            mtm,
            NSFont::boldSystemFontOfSize(12.5),
            NSColor::labelColor(),
            2,
        );
        let detail_label = build_label(
            mtm,
            NSFont::systemFontOfSize(11.5),
            NSColor::secondaryLabelColor(),
            2,
        );
        let hint_label = build_label(
            mtm,
            NSFont::systemFontOfSize(10.5),
            NSColor::tertiaryLabelColor(),
            1,
        );
        let click_view = BubbleClickView::new(mtm, bounds, on_click);
        effect_view.addSubview(&title_label);
        effect_view.addSubview(&detail_label);
        effect_view.addSubview(&hint_label);
        effect_view.addSubview(&click_view);
        panel.setContentView(Some(&effect_view));
        style_card(&effect_view, Tone::Info);

        Self {
            panel,
            effect_view,
            click_view,
            title_label,
            detail_label,
            hint_label,
            content: RefCell::new(None),
            origin: Cell::new(None),
            size: Cell::new((MIN_WIDTH, INITIAL_HEIGHT)),
            visible: Cell::new(false),
        }
    }

    /// Shows, updates, or hides the card to match `bubble`, placed beside the pet inward.
    pub(super) fn sync(
        &self,
        bubble: Option<&Bubble>,
        hint: Option<&str>,
        pet_origin: Point,
        pet_size: PetSize,
        screens: &[Rect],
        pet_hidden: bool,
    ) {
        let Some(bubble) = bubble.filter(|_| !pet_hidden) else {
            self.hide();
            return;
        };
        let content = Content {
            bubble: bubble.clone(),
            hint: hint.map(str::to_owned),
        };
        let needs_layout = self.content.borrow().as_ref() != Some(&content);
        if needs_layout {
            self.size.set(self.layout_card(&content));
            *self.content.borrow_mut() = Some(content);
        }
        let (width, height) = self.size.get();
        let origin = layout::bubble_origin(pet_origin, pet_size, width, height, screens);
        if needs_layout || self.origin.get() != Some(origin) {
            let frame = NSRect::new(NSPoint::new(origin.x, origin.y), NSSize::new(width, height));
            self.panel.setFrame_display(frame, true);
            self.origin.set(Some(origin));
        }
        if !self.visible.replace(true) {
            self.panel.orderFrontRegardless();
        }
    }

    /// Hides the card and forgets what it showed.
    pub(super) fn hide(&self) {
        *self.content.borrow_mut() = None;
        self.origin.set(None);
        if self.visible.replace(false) {
            self.panel.orderOut(None);
        }
    }

    /// Writes the text, border, and frames of the card, and returns its width and height.
    fn layout_card(&self, content: &Content) -> (f64, f64) {
        let bubble = &content.bubble;
        self.title_label
            .setStringValue(&NSString::from_str(&bubble.title));
        self.detail_label
            .setStringValue(&NSString::from_str(&bubble.detail));
        self.hint_label
            .setStringValue(&NSString::from_str(content.hint.as_deref().unwrap_or("")));
        let has_detail = !bubble.detail.trim().is_empty();
        let has_hint = content.hint.is_some();
        self.detail_label.setHidden(!has_detail);
        self.hint_label.setHidden(!has_hint);

        let content_width = self.content_width(has_detail, has_hint);
        let probe = NSSize::new(content_width, 1000.0);
        let title_h = self.title_label.sizeThatFits(probe).height.ceil().max(15.0);
        let detail_h = if has_detail {
            self.detail_label
                .sizeThatFits(probe)
                .height
                .ceil()
                .max(14.0)
        } else {
            0.0
        };
        let hint_h = if has_hint {
            self.hint_label.sizeThatFits(probe).height.ceil().max(13.0)
        } else {
            0.0
        };

        let detail_block = if has_detail {
            detail_h + GAP_DETAIL
        } else {
            0.0
        };
        let hint_block = if has_hint { hint_h + GAP_HINT } else { 0.0 };
        let total_w = (content_width + 2.0 * PAD_X).clamp(MIN_WIDTH, MAX_WIDTH);
        let total_h = PAD_Y + hint_block + detail_block + title_h + PAD_Y;

        let card = NSRect::new(NSPoint::ZERO, NSSize::new(total_w, total_h));
        self.effect_view.setFrame(card);
        self.click_view.setFrame(card);
        self.hint_label.setFrame(NSRect::new(
            NSPoint::new(PAD_X, PAD_Y),
            NSSize::new(content_width, hint_h),
        ));
        self.detail_label.setFrame(NSRect::new(
            NSPoint::new(PAD_X, PAD_Y + hint_block),
            NSSize::new(content_width, detail_h),
        ));
        self.title_label.setFrame(NSRect::new(
            NSPoint::new(PAD_X, total_h - PAD_Y - title_h),
            NSSize::new(content_width, title_h),
        ));
        style_card(&self.effect_view, bubble.tone);
        (total_w, total_h)
    }

    /// Measures the widest line and returns the text width of the card.
    fn content_width(&self, has_detail: bool, has_hint: bool) -> f64 {
        let max_width = MAX_WIDTH - 2.0 * PAD_X;
        let min_width = MIN_WIDTH - 2.0 * PAD_X;
        let probe = NSSize::new(max_width, 1000.0);
        let mut widest = self.title_label.sizeThatFits(probe).width;
        if has_detail {
            widest = widest.max(self.detail_label.sizeThatFits(probe).width);
        }
        if has_hint {
            widest = widest.max(self.hint_label.sizeThatFits(probe).width);
        }
        let width = widest.ceil().clamp(min_width, max_width);
        for label in [&self.title_label, &self.detail_label, &self.hint_label] {
            label.setPreferredMaxLayoutWidth(width);
        }
        width
    }
}

/// Instance variables of the click-catching view.
struct BubbleClickIvars {
    /// Called when the card is clicked.
    on_click: Box<dyn Fn()>,
}

define_class!(
    // SAFETY: NSView is main-thread-only, and `BubbleClickView` adds no `Drop` and no `dealloc`.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = BubbleClickIvars]
    struct BubbleClickView;

    impl BubbleClickView {
        /// Accepts the click that activates the window, because the panel never activates.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        /// Runs the click action when the card is pressed.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, _event: &NSEvent) {
            (self.ivars().on_click)();
        }
    }
);

impl BubbleClickView {
    /// Creates a view that fills `frame` and calls `on_click` on every press.
    fn new(mtm: MainThreadMarker, frame: NSRect, on_click: impl Fn() + 'static) -> Retained<Self> {
        let ivars = BubbleClickIvars {
            on_click: Box::new(on_click),
        };
        let this = mtm.alloc::<Self>().set_ivars(ivars);
        // SAFETY: `initWithFrame:` is the designated initializer of `NSView`.
        unsafe { msg_send![super(this), initWithFrame: frame] }
    }
}

/// Makes `panel` a floating, non-activating window with a soft shadow that stays on every Space.
fn configure_panel(panel: &NSPanel) {
    // `setFloatingPanel(true)` resets the window level, so the level must be set after it.
    panel.setFloatingPanel(true);
    panel.setLevel(NSStatusWindowLevel);
    panel.setCollectionBehavior(
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary,
    );
    panel.setHidesOnDeactivate(false);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setHasShadow(true);
    panel.setBecomesKeyOnlyIfNeeded(true);
    panel.setIgnoresMouseEvents(false);
    // SAFETY: the panel is owned by Rust, so AppKit must not release it on close.
    unsafe { panel.setReleasedWhenClosed(false) };
}

/// Creates the HUD-material backdrop of the card.
fn build_effect_view(mtm: MainThreadMarker, frame: NSRect) -> Retained<NSVisualEffectView> {
    let view = NSVisualEffectView::initWithFrame(mtm.alloc::<NSVisualEffectView>(), frame);
    view.setMaterial(NSVisualEffectMaterial::HUDWindow);
    view.setState(NSVisualEffectState::Active);
    view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    view.setWantsLayer(true);
    view
}

/// Rounds the card and tints its border by `tone`.
fn style_card(view: &NSVisualEffectView, tone: Tone) {
    let Some(layer) = view.layer() else {
        return;
    };
    layer.setCornerRadius(CORNER_RADIUS);
    layer.setMasksToBounds(true);
    layer.setBorderWidth(BORDER_WIDTH);
    layer.setBorderColor(Some(&tone_border_color(tone).CGColor()));
}

/// Creates a wrapping, read-only text label for the card.
fn build_label(
    mtm: MainThreadMarker,
    font: Retained<NSFont>,
    color: Retained<NSColor>,
    max_lines: isize,
) -> Retained<NSTextField> {
    let label = NSTextField::wrappingLabelWithString(&NSString::new(), mtm);
    label.setEditable(false);
    label.setSelectable(false);
    label.setDrawsBackground(false);
    label.setBezeled(false);
    label.setBordered(false);
    label.setFont(Some(&font));
    label.setTextColor(Some(&color));
    label.setMaximumNumberOfLines(max_lines);
    label.setLineBreakMode(NSLineBreakMode::ByWordWrapping);
    label
}

/// Returns the border color of `tone`.
fn tone_border_color(tone: Tone) -> Retained<NSColor> {
    match tone {
        Tone::Info => NSColor::colorWithSRGBRed_green_blue_alpha(0.55, 0.72, 0.96, 0.45),
        Tone::Ok => NSColor::colorWithSRGBRed_green_blue_alpha(0.28, 0.85, 0.48, 0.65),
        Tone::Warn => NSColor::colorWithSRGBRed_green_blue_alpha(0.96, 0.72, 0.22, 0.70),
        Tone::Error => NSColor::colorWithSRGBRed_green_blue_alpha(0.95, 0.34, 0.34, 0.75),
    }
}
