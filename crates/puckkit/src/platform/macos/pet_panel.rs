//! Pet panel: a floating non-activating `NSPanel` that plays pack frames with nearest-neighbor scaling.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ptr;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
    NSBackingStoreType, NSColor, NSEvent, NSEventModifierFlags, NSMenu, NSPanel, NSResponder,
    NSStatusWindowLevel, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindowCollectionBehavior,
    NSWindowStyleMask,
};
use objc2_core_foundation::{CFData, CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize};
use objc2_quartz_core::{
    CALayer, CATransaction, CATransform3D, CATransform3DIdentity, kCAFilterNearest,
    kCAGravityResizeAspect,
};

use crate::layout::Point;
use crate::pack::Pack;

/// Squared pointer travel, in points, below which a press and release counts as a click.
const CLICK_THRESHOLD_SQ: f64 = 5.0 * 5.0;

/// Bytes of one RGBA pixel.
const RGBA_BYTES: usize = 4;

/// What the pointer did to the pet panel.
pub(super) enum PetInteraction {
    /// The pointer dragged the panel to a new bottom-left origin.
    Dragged(Point),
    /// The drag ended with the panel at this bottom-left origin.
    Dropped(Point),
    /// The pointer clicked the panel without dragging it.
    Poked,
    /// The pointer entered (`true`) or left (`false`) the panel.
    Hovered(bool),
}

/// The frames of every clip of a pack, converted once so a frame swap allocates nothing.
pub(super) struct FrameCache {
    /// Images of each clip, in frame order.
    clips: HashMap<String, Vec<CFRetained<CGImage>>>,
}

impl FrameCache {
    /// Converts every frame of every clip of `pack` to a `CGImage`.
    pub(super) fn from_pack(pack: &Pack) -> Result<Self, String> {
        let space = CGColorSpace::new_device_rgb()
            .ok_or_else(|| "cannot create the device RGB color space".to_owned())?;
        let tile = pack.tile_size() as usize;
        let mut clips = HashMap::new();
        for name in pack.clip_names() {
            let images = clip_images(pack, name, tile, &space)?;
            clips.insert(name.to_owned(), images);
        }
        Ok(Self { clips })
    }

    /// Returns the image of frame `frame` of `clip`.
    fn get(&self, clip: &str, frame: usize) -> Option<CFRetained<CGImage>> {
        self.clips.get(clip)?.get(frame).cloned()
    }
}

/// The floating pet window and the sprite it shows.
pub(super) struct PetPanel {
    /// The borderless panel.
    panel: Retained<NSPanel>,
    /// The view that receives the pointer events.
    view: Retained<PetView>,
    /// Layer that hosts the sprite layer.
    root_layer: Retained<CALayer>,
    /// Layer that shows the frame and mirrors it.
    sprite_layer: Retained<CALayer>,
    /// Frames of the pack on screen.
    frames: RefCell<FrameCache>,
    /// Clip and frame on screen, or `None` before the first draw.
    shown: RefCell<Option<(String, usize)>>,
    /// Whether the sprite is mirrored, or `None` before the first draw.
    mirrored: Cell<Option<bool>>,
    /// Bottom-left origin of the panel.
    origin: Cell<Point>,
    /// Edge length of the panel in points.
    points: Cell<f64>,
    /// Whether the panel is on screen.
    visible: Cell<bool>,
}

impl PetPanel {
    /// Creates the panel at `origin` with an edge of `points`, on screen unless `hidden`.
    pub(super) fn new(
        mtm: MainThreadMarker,
        frames: FrameCache,
        origin: Point,
        points: f64,
        hidden: bool,
        on_event: impl Fn(PetInteraction) + 'static,
        build_menu: impl Fn() -> Option<Retained<NSMenu>> + 'static,
    ) -> Self {
        let panel_rect = NSRect::new(
            NSPoint::new(origin.x, origin.y),
            NSSize::new(points, points),
        );
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
            mtm.alloc::<NSPanel>(),
            panel_rect,
            style,
            NSBackingStoreType::Buffered,
            false,
        );
        configure_panel(&panel);

        let bounds = NSRect::new(NSPoint::ZERO, NSSize::new(points, points));
        let view = PetView::new(mtm, bounds, on_event, build_menu);
        let root_layer = CALayer::new();
        root_layer.setFrame(CGRect::new(CGPoint::ZERO, CGSize::new(points, points)));
        let sprite_layer = build_sprite_layer(points);
        root_layer.addSublayer(&sprite_layer);
        // Setting the layer before `wantsLayer` makes the view host it instead of replacing it.
        view.setLayer(Some(&root_layer));
        view.setWantsLayer(true);
        panel.setContentView(Some(&view));
        if !hidden {
            panel.orderFrontRegardless();
        }

        Self {
            panel,
            view,
            root_layer,
            sprite_layer,
            frames: RefCell::new(frames),
            shown: RefCell::new(None),
            mirrored: Cell::new(None),
            origin: Cell::new(origin),
            points: Cell::new(points),
            visible: Cell::new(!hidden),
        }
    }

    /// Shows `frame` of `clip`, mirrored or not, without any implicit animation.
    pub(super) fn render(&self, clip: &str, frame: usize, mirrored: bool) {
        let frame_changed = self.is_new_frame(clip, frame);
        let mirror_changed = self.mirrored.get() != Some(mirrored);
        if !frame_changed && !mirror_changed {
            return;
        }
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        if frame_changed {
            self.show_frame(clip, frame);
        }
        if mirror_changed {
            self.sprite_layer.setTransform(transform_for(mirrored));
            self.mirrored.set(Some(mirrored));
        }
        CATransaction::commit();
    }

    /// Moves the panel to `origin` and resizes it to `points`, doing nothing when both are known.
    pub(super) fn place(&self, origin: Point, points: f64) {
        if self.points.get() != points {
            self.resize(origin, points);
        } else if self.origin.get() != origin {
            self.panel.setFrameOrigin(NSPoint::new(origin.x, origin.y));
        }
        self.origin.set(origin);
        self.points.set(points);
    }

    /// Shows or hides the panel without activating the app.
    pub(super) fn set_visible(&self, visible: bool) {
        if self.visible.replace(visible) == visible {
            return;
        }
        if visible {
            self.panel.orderFrontRegardless();
        } else {
            self.panel.orderOut(None);
        }
    }

    /// Replaces the frames with those of `pack`, keeping the old ones when the new ones fail.
    pub(super) fn replace_frames(&self, pack: &Pack) -> Result<(), String> {
        let frames = FrameCache::from_pack(pack)?;
        self.frames.replace(frames);
        self.shown.replace(None);
        Ok(())
    }

    /// Tells whether `clip` and `frame` differ from what is on screen.
    fn is_new_frame(&self, clip: &str, frame: usize) -> bool {
        match &*self.shown.borrow() {
            Some((shown_clip, shown_frame)) => shown_clip != clip || *shown_frame != frame,
            None => true,
        }
    }

    /// Puts the image of `frame` of `clip` on the sprite layer, if the pack has it.
    fn show_frame(&self, clip: &str, frame: usize) {
        let image = self.frames.borrow().get(clip, frame);
        let Some(image) = image else {
            return;
        };
        // SAFETY: a `CGImage` is a toll-free bridged object, which `CALayer` accepts as contents.
        unsafe {
            let object: &AnyObject = &*CFRetained::as_ptr(&image).as_ptr().cast();
            self.sprite_layer.setContents(Some(object));
        }
        *self.shown.borrow_mut() = Some((clip.to_owned(), frame));
    }

    /// Resizes the panel and its layers to `points` at `origin`, without implicit animation.
    fn resize(&self, origin: Point, points: f64) {
        let panel_frame = NSRect::new(
            NSPoint::new(origin.x, origin.y),
            NSSize::new(points, points),
        );
        let bounds = NSRect::new(NSPoint::ZERO, NSSize::new(points, points));
        let layer_rect = CGRect::new(CGPoint::ZERO, CGSize::new(points, points));
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.panel.setFrame_display(panel_frame, false);
        self.view.setFrame(bounds);
        self.root_layer.setFrame(layer_rect);
        self.sprite_layer.setBounds(layer_rect);
        self.sprite_layer
            .setPosition(CGPoint::new(points / 2.0, points / 2.0));
        CATransaction::commit();
        self.panel.displayIfNeeded();
    }
}

/// Instance variables of the pet view.
struct PetViewIvars {
    /// The drag in progress, if the primary button is down.
    drag: Cell<Option<DragState>>,
    /// Receives what the pointer does.
    on_event: Box<dyn Fn(PetInteraction)>,
    /// Builds the context menu.
    build_menu: Box<dyn Fn() -> Option<Retained<NSMenu>>>,
}

/// Where a drag started and how far the pointer has gone since.
#[derive(Clone, Copy)]
struct DragState {
    /// Pointer position when the button went down.
    start_mouse: NSPoint,
    /// Panel origin when the button went down.
    start_origin: NSPoint,
    /// Largest squared distance the pointer has been from `start_mouse`.
    max_dist_sq: f64,
}

define_class!(
    // SAFETY: NSView is main-thread-only, and `PetView` adds no `Drop` and no overridden `dealloc`.
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = PetViewIvars]
    struct PetView;

    impl PetView {
        /// Accepts the click that activates the window, because the panel never activates.
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        /// Opens the context menu on Control-click and otherwise starts a click or drag.
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if event.modifierFlags().contains(NSEventModifierFlags::Control) {
                self.ivars().drag.set(None);
                self.show_context_menu(event);
                return;
            }
            let Some(window) = self.window() else {
                return;
            };
            self.ivars().drag.set(Some(DragState {
                start_mouse: NSEvent::mouseLocation(),
                start_origin: window.frame().origin,
                max_dist_sq: 0.0,
            }));
        }

        /// Opens the context menu on right-click.
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.ivars().drag.set(None);
            self.show_context_menu(event);
        }

        /// Returns a fresh context menu when AppKit asks for one.
        #[unsafe(method_id(menuForEvent:))]
        fn menu_for_event(&self, _event: &NSEvent) -> Option<Retained<NSMenu>> {
            (self.ivars().build_menu)()
        }

        /// Moves the panel once the pointer has travelled as far as a drag needs.
        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, _event: &NSEvent) {
            let Some(mut drag) = self.ivars().drag.get() else {
                return;
            };
            let (dx, dy) = drag.travel();
            drag.max_dist_sq = drag.max_dist_sq.max(dx * dx + dy * dy);
            self.ivars().drag.set(Some(drag));
            if drag.max_dist_sq >= CLICK_THRESHOLD_SQ {
                (self.ivars().on_event)(PetInteraction::Dragged(drag.origin_after(dx, dy)));
            }
        }

        /// Ends the gesture as a click or as a drop.
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _event: &NSEvent) {
            let Some(drag) = self.ivars().drag.take() else {
                return;
            };
            let (dx, dy) = drag.travel();
            let farthest = drag.max_dist_sq.max(dx * dx + dy * dy);
            let interaction = if farthest < CLICK_THRESHOLD_SQ {
                PetInteraction::Poked
            } else {
                PetInteraction::Dropped(drag.origin_after(dx, dy))
            };
            (self.ivars().on_event)(interaction);
        }

        /// Reports that the pointer entered the pet.
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, _event: &NSEvent) {
            (self.ivars().on_event)(PetInteraction::Hovered(true));
        }

        /// Reports that the pointer left the pet.
        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            (self.ivars().on_event)(PetInteraction::Hovered(false));
        }
    }
);

impl DragState {
    /// Returns how far the pointer has moved since the button went down.
    fn travel(&self) -> (f64, f64) {
        let cursor = NSEvent::mouseLocation();
        (cursor.x - self.start_mouse.x, cursor.y - self.start_mouse.y)
    }

    /// Returns the panel origin after the pointer moved by `dx` and `dy`.
    fn origin_after(&self, dx: f64, dy: f64) -> Point {
        Point::new(self.start_origin.x + dx, self.start_origin.y + dy)
    }
}

impl PetView {
    /// Creates a view that fills `frame` and tracks the pointer entering and leaving it.
    fn new(
        mtm: MainThreadMarker,
        frame: NSRect,
        on_event: impl Fn(PetInteraction) + 'static,
        build_menu: impl Fn() -> Option<Retained<NSMenu>> + 'static,
    ) -> Retained<Self> {
        let ivars = PetViewIvars {
            drag: Cell::new(None),
            on_event: Box::new(on_event),
            build_menu: Box::new(build_menu),
        };
        let this = mtm.alloc::<Self>().set_ivars(ivars);
        // SAFETY: `initWithFrame:` is the designated initializer of `NSView`.
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.addTrackingArea(&tracking_area(&view));
        view
    }

    /// Pops up the context menu at `event`, then tells the shell whether the pointer is still over it.
    fn show_context_menu(&self, event: &NSEvent) {
        let Some(menu) = (self.ivars().build_menu)() else {
            return;
        };
        NSMenu::popUpContextMenu_withEvent_forView(&menu, event, self);
        (self.ivars().on_event)(PetInteraction::Hovered(self.pointer_is_over()));
    }

    /// Tells whether the pointer is over the visible panel.
    fn pointer_is_over(&self) -> bool {
        let Some(window) = self.window().filter(|window| window.isVisible()) else {
            return false;
        };
        let cursor = NSEvent::mouseLocation();
        let frame = window.frame();
        cursor.x >= frame.origin.x
            && cursor.x < frame.origin.x + frame.size.width
            && cursor.y >= frame.origin.y
            && cursor.y < frame.origin.y + frame.size.height
    }
}

/// Builds the tracking area that reports the pointer entering and leaving `view`.
fn tracking_area(view: &PetView) -> Retained<NSTrackingArea> {
    let options = NSTrackingAreaOptions::MouseEnteredAndExited
        | NSTrackingAreaOptions::ActiveAlways
        | NSTrackingAreaOptions::InVisibleRect;
    let owner: &AnyObject = view.as_ref();
    // SAFETY: the owner is the view, which handles `mouseEntered:` and `mouseExited:`.
    unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            NSRect::ZERO,
            options,
            Some(owner),
            None,
        )
    }
}

/// Makes `panel` a floating, non-activating window that stays on every Space.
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
    panel.setHasShadow(false);
    panel.setOpaque(false);
    panel.setBackgroundColor(Some(&NSColor::clearColor()));
    panel.setBecomesKeyOnlyIfNeeded(true);
    panel.setIgnoresMouseEvents(false);
    // SAFETY: the panel is owned by Rust, so AppKit must not release it on close.
    unsafe { panel.setReleasedWhenClosed(false) };
}

/// Builds the centered sprite layer, so that a horizontal flip turns around the panel's middle.
fn build_sprite_layer(points: f64) -> Retained<CALayer> {
    let layer = CALayer::new();
    layer.setAnchorPoint(CGPoint::new(0.5, 0.5));
    layer.setBounds(CGRect::new(CGPoint::ZERO, CGSize::new(points, points)));
    layer.setPosition(CGPoint::new(points / 2.0, points / 2.0));
    // SAFETY: the filter and gravity constants are valid CoreAnimation names.
    unsafe {
        layer.setMagnificationFilter(kCAFilterNearest);
        layer.setMinificationFilter(kCAFilterNearest);
        layer.setContentsGravity(kCAGravityResizeAspect);
    }
    layer
}

/// Returns the sprite transform: the identity, or a horizontal mirror.
fn transform_for(mirrored: bool) -> CATransform3D {
    if mirrored {
        CATransform3D::new_scale(-1.0, 1.0, 1.0)
    } else {
        // SAFETY: reading this constant has no preconditions.
        unsafe { CATransform3DIdentity }
    }
}

/// Converts every frame of the clip `name` to a `CGImage`.
fn clip_images(
    pack: &Pack,
    name: &str,
    tile: usize,
    space: &CGColorSpace,
) -> Result<Vec<CFRetained<CGImage>>, String> {
    let count = pack.clip(name).map_or(0, |meta| meta.count);
    (0..count)
        .map(|index| {
            let rgba = pack
                .frame_rgba(name, index)
                .ok_or_else(|| format!("missing frame {name}[{index}]"))?;
            rgba_to_cgimage(rgba, tile, space)
                .ok_or_else(|| format!("cannot build an image for {name}[{index}]"))
        })
        .collect()
}

/// Converts straight RGBA pixels of one square tile to a premultiplied `CGImage`.
fn rgba_to_cgimage(
    straight_rgba: &[u8],
    tile: usize,
    space: &CGColorSpace,
) -> Option<CFRetained<CGImage>> {
    let premultiplied = premultiply_rgba(straight_rgba);
    let data = CFData::from_bytes(&premultiplied);
    let provider = CGDataProvider::with_cf_data(Some(&data))?;
    let bitmap_info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0);
    // SAFETY: `provider` holds `tile * tile * 4` bytes, which matches the size passed here.
    unsafe {
        CGImage::new(
            tile,
            tile,
            8,
            8 * RGBA_BYTES,
            tile * RGBA_BYTES,
            Some(space),
            bitmap_info,
            Some(&provider),
            ptr::null(),
            false,
            CGColorRenderingIntent::RenderingIntentDefault,
        )
    }
}

/// Premultiplies the color channels by alpha, which is what CoreAnimation composites.
fn premultiply_rgba(straight: &[u8]) -> Vec<u8> {
    let mut premultiplied = Vec::with_capacity(straight.len());
    for pixel in straight.as_chunks::<RGBA_BYTES>().0 {
        let alpha = u16::from(pixel[3]);
        let scale = |channel: u8| ((u16::from(channel) * alpha + 127) / 255) as u8;
        premultiplied.extend_from_slice(&[
            scale(pixel[0]),
            scale(pixel[1]),
            scale(pixel[2]),
            pixel[3],
        ]);
    }
    premultiplied
}
