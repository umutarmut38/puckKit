//! Pure screen layout math in AppKit coordinates, where the origin is bottom-left.

use serde::{Deserialize, Serialize};

use crate::pack::PackFacing;

/// Gap, in points, between a pet snapped to a corner and the screen edges.
pub const EDGE_INSET: f64 = 24.0;

/// Distance, in points, from a corner origin within which a dropped pet snaps to the corner.
pub const SNAP_DISTANCE: f64 = 48.0;

/// Gap, in points, between the pet and its speech bubble.
pub const BUBBLE_GAP: f64 = 10.0;

/// Corner of the primary display where a pet without a usable position starts.
const DEFAULT_CORNER: Corner = Corner::BottomRight;

/// Preset pet edge length.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PetSize {
    /// 64 points.
    Small,
    /// 96 points.
    #[default]
    Medium,
    /// 128 points.
    Large,
}

impl PetSize {
    /// Returns the edge length of the square pet window in points.
    pub fn points(self) -> f64 {
        match self {
            PetSize::Small => 64.0,
            PetSize::Medium => 96.0,
            PetSize::Large => 128.0,
        }
    }
}

/// A position in points.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Point {
    /// Distance from the left edge of the coordinate space.
    pub x: f64,
    /// Distance from the bottom edge of the coordinate space.
    pub y: f64,
}

impl Point {
    /// Creates a point from its coordinates.
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// Returns true when both coordinates are finite numbers.
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    /// Returns the straight-line distance to `other`.
    pub fn distance_to(self, other: Point) -> f64 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

/// An axis-aligned rectangle given by its bottom-left corner and its size, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Bottom edge.
    pub y: f64,
    /// Extent along x.
    pub width: f64,
    /// Extent along y.
    pub height: f64,
}

impl Rect {
    /// Creates a rectangle from its bottom-left corner and its size.
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Returns the right edge.
    pub fn max_x(&self) -> f64 {
        self.x + self.width
    }

    /// Returns the top edge.
    pub fn max_y(&self) -> f64 {
        self.y + self.height
    }

    /// Returns the x coordinate that splits the rectangle into a left and a right half.
    pub fn mid_x(&self) -> f64 {
        self.x + self.width / 2.0
    }

    /// Returns the y coordinate that splits the rectangle into a bottom and a top half.
    pub fn mid_y(&self) -> f64 {
        self.y + self.height / 2.0
    }

    /// Returns the distance from `point` to the rectangle, which is 0 inside it.
    pub fn distance_to(&self, point: Point) -> f64 {
        let dx = (self.x - point.x).max(point.x - self.max_x()).max(0.0);
        let dy = (self.y - point.y).max(point.y - self.max_y()).max(0.0);
        dx.hypot(dy)
    }
}

/// Corner of a display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Corner {
    /// Upper left.
    TopLeft,
    /// Upper right.
    TopRight,
    /// Lower left.
    BottomLeft,
    /// Lower right.
    BottomRight,
}

impl Corner {
    /// Every corner, in reading order.
    pub const ALL: [Corner; 4] = [
        Corner::TopLeft,
        Corner::TopRight,
        Corner::BottomLeft,
        Corner::BottomRight,
    ];
}

/// Direction the pet looks, which is always toward the middle of its display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Facing {
    /// Looking left, on the right half of a display.
    Left,
    /// Looking right, on the left half of a display.
    Right,
}

/// Returns the pet origin that places the pet in `corner` of `screen`, one edge inset inside.
pub fn corner_origin(screen: Rect, corner: Corner, pet_size: PetSize) -> Point {
    let size = pet_size.points();
    let left = screen.x + EDGE_INSET;
    let right = screen.max_x() - EDGE_INSET - size;
    let bottom = screen.y + EDGE_INSET;
    let top = screen.max_y() - EDGE_INSET - size;
    match corner {
        Corner::TopLeft => Point::new(left, top),
        Corner::TopRight => Point::new(right, top),
        Corner::BottomLeft => Point::new(left, bottom),
        Corner::BottomRight => Point::new(right, bottom),
    }
}

/// Keeps a dropped pet on screen and snaps it to a corner when it lands near one.
pub fn snap_or_clamp(pos: Point, pet_size: PetSize, screens: &[Rect]) -> Point {
    let clamped = clamp_to_screens(pos, pet_size, screens);
    let screen = screen_for(pet_center(clamped, pet_size), screens);
    screen
        .and_then(|screen| nearest_corner_within_reach(clamped, pet_size, screen))
        .unwrap_or(clamped)
}

/// Moves the pet fully onto the display that holds its center, and recovers a broken position.
pub fn clamp_to_screens(pos: Point, pet_size: PetSize, screens: &[Rect]) -> Point {
    if !pos.is_finite() {
        return recovered_position(pet_size, screens);
    }
    let size = pet_size.points();
    match screen_for(pet_center(pos, pet_size), screens) {
        Some(screen) => fit_within(pos, size, size, screen),
        None => pos,
    }
}

/// Returns the new origin after a resize, keeping the edges nearest to the screen edges fixed.
pub fn resize_anchor(pos: Point, old_size: PetSize, new_size: PetSize, screens: &[Rect]) -> Point {
    let center = pet_center(pos, old_size);
    let Some(screen) = screen_for(center, screens) else {
        return pos;
    };
    let growth = new_size.points() - old_size.points();
    let x = if center.x < screen.mid_x() {
        pos.x
    } else {
        pos.x - growth
    };
    let y = if center.y < screen.mid_y() {
        pos.y
    } else {
        pos.y - growth
    };
    clamp_to_screens(Point::new(x, y), new_size, screens)
}

/// Returns the direction the pet should look from where it stands.
pub fn facing_for(pos: Point, pet_size: PetSize, screens: &[Rect]) -> Facing {
    let center = pet_center(pos, pet_size);
    match screen_for(center, screens) {
        Some(screen) if center.x >= screen.mid_x() => Facing::Left,
        _ => Facing::Right,
    }
}

/// Returns true when the sprites must be mirrored so the pet looks toward the screen center.
pub fn should_mirror(
    pos: Point,
    pet_size: PetSize,
    screens: &[Rect],
    pack_facing: PackFacing,
) -> bool {
    let facing = facing_for(pos, pet_size, screens);
    match pack_facing {
        PackFacing::None => false,
        PackFacing::Right => facing == Facing::Left,
        PackFacing::Left => facing == Facing::Right,
    }
}

/// Returns the bubble origin: beside the pet toward the screen center, kept on screen.
pub fn bubble_origin(
    pet: Point,
    pet_size: PetSize,
    bubble_width: f64,
    bubble_height: f64,
    screens: &[Rect],
) -> Point {
    let center = pet_center(pet, pet_size);
    let Some(screen) = screen_for(center, screens) else {
        return pet;
    };
    let size = pet_size.points();
    let x = if center.x < screen.mid_x() {
        pet.x
    } else {
        pet.x + size - bubble_width
    };
    let y = if center.y < screen.mid_y() {
        pet.y + size + BUBBLE_GAP
    } else {
        pet.y - BUBBLE_GAP - bubble_height
    };
    fit_within(Point::new(x, y), bubble_width, bubble_height, screen)
}

/// Returns the center of the pet window.
fn pet_center(pos: Point, pet_size: PetSize) -> Point {
    let half = pet_size.points() / 2.0;
    Point::new(pos.x + half, pos.y + half)
}

/// Returns the display that holds `point`, or else the closest one.
fn screen_for(point: Point, screens: &[Rect]) -> Option<Rect> {
    let by_distance = |a: &Rect, b: &Rect| a.distance_to(point).total_cmp(&b.distance_to(point));
    screens.iter().copied().min_by(by_distance)
}

/// Moves a `width` x `height` box inside `bounds`, pinning it bottom-left when it cannot fit.
fn fit_within(origin: Point, width: f64, height: f64, bounds: Rect) -> Point {
    Point::new(
        origin.x.min(bounds.max_x() - width).max(bounds.x),
        origin.y.min(bounds.max_y() - height).max(bounds.y),
    )
}

/// Returns the origin of the closest corner of `screen` that lies within `SNAP_DISTANCE`.
fn nearest_corner_within_reach(pos: Point, pet_size: PetSize, screen: Rect) -> Option<Point> {
    Corner::ALL
        .into_iter()
        .map(|corner| corner_origin(screen, corner, pet_size))
        .map(|origin| (origin.distance_to(pos), origin))
        .filter(|(distance, _)| *distance <= SNAP_DISTANCE)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, origin)| origin)
}

/// Returns the default corner of the first display, or the origin when no display is known.
fn recovered_position(pet_size: PetSize, screens: &[Rect]) -> Point {
    match screens.first() {
        Some(primary) => corner_origin(*primary, DEFAULT_CORNER, pet_size),
        None => Point::default(),
    }
}
