//! Integration tests for the pure screen layout math in AppKit bottom-left coordinates.

use puckkit::layout::{
    Corner, Facing, PetSize, Point, Rect, bubble_origin, clamp_to_screens, corner_origin,
    facing_for, resize_anchor, should_mirror, snap_or_clamp,
};
use puckkit::pack::PackFacing;

/// Display used by most tests, with its origin at the coordinate origin.
const MAIN: Rect = Rect::new(0.0, 0.0, 1000.0, 800.0);

/// Display placed to the right of `MAIN`.
const RIGHT: Rect = Rect::new(1000.0, 0.0, 2000.0, 1200.0);

/// Returns the point `dx`, `dy` away from `origin`.
fn offset(origin: Point, dx: f64, dy: f64) -> Point {
    Point::new(origin.x + dx, origin.y + dy)
}

/// Each corner origin sits one edge inset inside the display, whatever its offset.
#[test]
fn corner_origins_sit_one_edge_inset_inside_the_screen() {
    let screen = Rect::new(100.0, 50.0, 1000.0, 800.0);
    let size = PetSize::Medium;

    assert_eq!(
        corner_origin(screen, Corner::BottomLeft, size),
        Point::new(124.0, 74.0)
    );
    assert_eq!(
        corner_origin(screen, Corner::BottomRight, size),
        Point::new(980.0, 74.0)
    );
    assert_eq!(
        corner_origin(screen, Corner::TopLeft, size),
        Point::new(124.0, 730.0)
    );
    assert_eq!(
        corner_origin(screen, Corner::TopRight, size),
        Point::new(980.0, 730.0)
    );
}

/// A pet dropped within the snap distance of a corner jumps to that corner origin.
#[test]
fn snaps_to_a_corner_within_the_snap_distance() {
    let corner = corner_origin(MAIN, Corner::BottomLeft, PetSize::Medium);

    let near = snap_or_clamp(offset(corner, 30.0, 30.0), PetSize::Medium, &[MAIN]);
    let on_the_limit = snap_or_clamp(offset(corner, 0.0, 48.0), PetSize::Medium, &[MAIN]);

    assert_eq!(near, corner);
    assert_eq!(on_the_limit, corner);
}

/// A pet dropped beyond the snap distance of every corner stays where it was dropped.
#[test]
fn keeps_free_positions_beyond_the_snap_distance() {
    let corner = corner_origin(MAIN, Corner::BottomLeft, PetSize::Medium);

    let just_outside = snap_or_clamp(offset(corner, 0.0, 49.0), PetSize::Medium, &[MAIN]);
    let middle = snap_or_clamp(Point::new(500.0, 400.0), PetSize::Medium, &[MAIN]);

    assert_eq!(just_outside, offset(corner, 0.0, 49.0));
    assert_eq!(middle, Point::new(500.0, 400.0));
}

/// A pet dragged past an edge is pulled back so it stays fully visible.
#[test]
fn clamps_positions_outside_the_screen_back_inside() {
    let left_edge = snap_or_clamp(Point::new(-500.0, 400.0), PetSize::Medium, &[MAIN]);
    let top_right = clamp_to_screens(Point::new(5000.0, 5000.0), PetSize::Medium, &[MAIN]);

    assert_eq!(left_edge, Point::new(0.0, 400.0));
    assert_eq!(top_right, Point::new(904.0, 704.0));
}

/// The display that holds the pet center decides where the pet is clamped.
#[test]
fn picks_the_screen_that_holds_the_pet_center() {
    let screens = [MAIN, RIGHT];

    let center_on_main = clamp_to_screens(Point::new(930.0, 100.0), PetSize::Medium, &screens);
    let center_on_right = clamp_to_screens(Point::new(960.0, 100.0), PetSize::Medium, &screens);
    let far_beyond = clamp_to_screens(Point::new(9000.0, 100.0), PetSize::Medium, &screens);

    assert_eq!(center_on_main, Point::new(904.0, 100.0));
    assert_eq!(center_on_right, Point::new(1000.0, 100.0));
    assert_eq!(far_beyond, Point::new(2904.0, 100.0));
}

/// Non-finite coordinates recover at the bottom-right corner of the first screen.
#[test]
fn recovers_non_finite_coordinates_at_the_default_corner() {
    let recovered = corner_origin(MAIN, Corner::BottomRight, PetSize::Medium);

    let not_a_number = clamp_to_screens(Point::new(f64::NAN, 10.0), PetSize::Medium, &[MAIN]);
    let infinite = snap_or_clamp(Point::new(10.0, f64::INFINITY), PetSize::Medium, &[MAIN]);

    assert_eq!(not_a_number, recovered);
    assert_eq!(infinite, recovered);
}

/// Without any screen a finite position passes through and a broken one falls back to zero.
#[test]
fn passes_positions_through_when_no_screen_is_known() {
    let kept = clamp_to_screens(Point::new(12.0, 34.0), PetSize::Small, &[]);
    let recovered = clamp_to_screens(Point::new(f64::NAN, 0.0), PetSize::Small, &[]);

    assert_eq!(kept, Point::new(12.0, 34.0));
    assert_eq!(recovered, Point::new(0.0, 0.0));
}

/// Resizing keeps the edges nearest to the screen edges fixed so the pet grows inward.
#[test]
fn resize_anchors_inward_from_the_nearest_screen_edges() {
    let screens = [MAIN];
    let (from, to) = (PetSize::Small, PetSize::Large);

    let bottom_left = resize_anchor(Point::new(24.0, 24.0), from, to, &screens);
    let bottom_right = resize_anchor(Point::new(912.0, 24.0), from, to, &screens);
    let top_left = resize_anchor(Point::new(24.0, 712.0), from, to, &screens);
    let top_right = resize_anchor(Point::new(912.0, 712.0), from, to, &screens);
    let shrunk = resize_anchor(Point::new(848.0, 648.0), to, from, &screens);

    assert_eq!(bottom_left, Point::new(24.0, 24.0));
    assert_eq!(bottom_right, Point::new(848.0, 24.0));
    assert_eq!(top_left, Point::new(24.0, 648.0));
    assert_eq!(top_right, Point::new(848.0, 648.0));
    assert_eq!(shrunk, Point::new(912.0, 712.0));
}

/// A resize that leaves part of the pet off the display ends clamped onto it.
#[test]
fn resize_clamps_a_pet_that_sticks_out_of_the_screen() {
    let sticking_out = Point::new(-20.0, 0.0);

    let resized = resize_anchor(sticking_out, PetSize::Small, PetSize::Large, &[MAIN]);

    assert_eq!(resized, Point::new(0.0, 0.0));
}

/// The pet faces inward: right on the left half of its display, left on the right half.
#[test]
fn faces_inward_from_each_screen_half() {
    let screens = [MAIN, RIGHT];
    let size = PetSize::Medium;

    assert_eq!(
        facing_for(Point::new(100.0, 0.0), size, &screens),
        Facing::Right
    );
    assert_eq!(
        facing_for(Point::new(800.0, 0.0), size, &screens),
        Facing::Left
    );
    assert_eq!(
        facing_for(Point::new(1100.0, 0.0), size, &screens),
        Facing::Right
    );
    assert_eq!(
        facing_for(Point::new(2800.0, 0.0), size, &screens),
        Facing::Left
    );
}

/// Mirroring follows the pack facing: right-facing packs flip on the right half and so on.
#[test]
fn mirrors_according_to_the_pack_facing() {
    let screens = [MAIN];
    let size = PetSize::Medium;
    let left_half = Point::new(100.0, 0.0);
    let right_half = Point::new(800.0, 0.0);

    assert!(!should_mirror(left_half, size, &screens, PackFacing::Right));
    assert!(should_mirror(right_half, size, &screens, PackFacing::Right));
    assert!(should_mirror(left_half, size, &screens, PackFacing::Left));
    assert!(!should_mirror(right_half, size, &screens, PackFacing::Left));
    assert!(!should_mirror(left_half, size, &screens, PackFacing::None));
    assert!(!should_mirror(right_half, size, &screens, PackFacing::None));
}

/// The bubble opens toward the screen center from the pet in every quadrant.
#[test]
fn bubble_opens_inward_in_every_quadrant() {
    let screens = [MAIN];
    let size = PetSize::Medium;
    let (width, height) = (200.0, 60.0);

    let bottom_left = bubble_origin(Point::new(24.0, 24.0), size, width, height, &screens);
    let bottom_right = bubble_origin(Point::new(880.0, 24.0), size, width, height, &screens);
    let top_left = bubble_origin(Point::new(24.0, 680.0), size, width, height, &screens);
    let top_right = bubble_origin(Point::new(880.0, 680.0), size, width, height, &screens);

    assert_eq!(bottom_left, Point::new(24.0, 130.0));
    assert_eq!(bottom_right, Point::new(776.0, 130.0));
    assert_eq!(top_left, Point::new(24.0, 610.0));
    assert_eq!(top_right, Point::new(776.0, 610.0));
}

/// A bubble that would cross a screen edge is shifted back onto the screen.
#[test]
fn bubble_never_crosses_a_screen_edge() {
    let screens = [MAIN];

    let too_tall = bubble_origin(
        Point::new(24.0, 300.0),
        PetSize::Medium,
        200.0,
        500.0,
        &screens,
    );
    let too_wide = bubble_origin(
        Point::new(400.0, 24.0),
        PetSize::Medium,
        700.0,
        60.0,
        &screens,
    );

    assert_eq!(too_tall, Point::new(24.0, 300.0));
    assert_eq!(too_wide, Point::new(300.0, 130.0));
}
