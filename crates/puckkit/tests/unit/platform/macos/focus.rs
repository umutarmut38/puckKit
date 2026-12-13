//! Unit tests for the ancestor walk that finds the GUI application owning a process.

use std::cell::Cell;
use std::collections::HashMap;

use super::*;

/// Builds a parent lookup from `(child, parent)` pairs.
fn parent_table(pairs: &[(u32, u32)]) -> impl Fn(u32) -> Option<u32> {
    let table: HashMap<u32, u32> = pairs.iter().copied().collect();
    move |pid| table.get(&pid).copied()
}

/// The start process is returned without any parent lookup when it already matches.
#[test]
fn start_pid_that_matches_is_returned_directly() {
    let found = find_ancestor_pid(500, |_| panic!("no lookup needed"), |pid| pid == 500);

    assert_eq!(found, Some(500));
}

/// The walk climbs through several parents to the first match.
#[test]
fn walk_climbs_to_the_first_matching_ancestor() {
    let parents = parent_table(&[(500, 400), (400, 300), (300, 200), (200, 100)]);

    let found = find_ancestor_pid(500, parents, |pid| pid == 300 || pid == 200);

    assert_eq!(found, Some(300));
}

/// A parent chain that loops back on itself ends instead of walking forever.
#[test]
fn cycle_ends_the_walk() {
    let parents = parent_table(&[(10, 20), (20, 30), (30, 10)]);
    let checks = Cell::new(0);

    let found = find_ancestor_pid(10, parents, |_| {
        checks.set(checks.get() + 1);
        false
    });

    assert_eq!(found, None);
    assert_eq!(checks.get(), 3);
}

/// A process that is its own parent ends the walk.
#[test]
fn self_parent_ends_the_walk() {
    let found = find_ancestor_pid(77, Some, |_| false);

    assert_eq!(found, None);
}

/// The walk stops at process 1 even when that process would match.
#[test]
fn pid_one_stops_the_walk() {
    let parents = parent_table(&[(50, 1)]);

    let found = find_ancestor_pid(50, parents, |pid| pid == 1);

    assert_eq!(found, None);
}

/// Processes 0 and 1 are never accepted as the start.
#[test]
fn start_at_kernel_pids_finds_nothing() {
    assert_eq!(find_ancestor_pid(0, |_| Some(5), |_| true), None);
    assert_eq!(find_ancestor_pid(1, |_| Some(5), |_| true), None);
}

/// A process whose parent is unknown ends the walk.
#[test]
fn unknown_parent_ends_the_walk() {
    let parents = parent_table(&[(90, 80)]);

    let found = find_ancestor_pid(90, parents, |pid| pid == 70);

    assert_eq!(found, None);
}

/// The walk looks at 32 processes and no more.
#[test]
fn walk_is_capped_at_32_hops() {
    let start = 1000;
    let parent_of = |pid: u32| Some(pid - 1);

    let last_reachable = find_ancestor_pid(start, parent_of, |pid| pid == start - 31);
    let first_unreachable = find_ancestor_pid(start, parent_of, |pid| pid == start - 32);

    assert_eq!(last_reachable, Some(start - 31));
    assert_eq!(first_unreachable, None);
}

/// Addresses that are not plain web links are refused before the system is asked to open them.
#[test]
fn unsafe_links_are_not_opened() {
    for url in [
        "file:///etc/passwd",
        "javascript:alert(1)",
        "ftp://example.com",
        "https://",
        "https://exa mple.com",
    ] {
        assert!(!open_http_url(url), "{url} must be refused");
    }
}

/// Without a usable process id there is no application to activate.
#[test]
fn activating_without_a_usable_pid_does_nothing() {
    assert!(!activate_pid(None));
    assert!(!activate_pid(Some(0)));
    assert!(!activate_pid(Some(1)));
}
