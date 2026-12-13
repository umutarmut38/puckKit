//! Integration tests for the manifest-driven animator state machine.

use puck_client::Tone;
use puckkit::animator::{Animator, RenderSnapshot};
use puckkit::pack::Pack;
use serde_json::{Map, Value, json};

/// Tile edge length, in pixels, of every test atlas.
const TILE: u32 = 4;

/// Tile columns of every test atlas.
const COLS: usize = 8;

/// Animation frames per second of the default test packs, so one second is ten ticks.
const FPS: u8 = 10;

/// Ticks a non-sticky bubble stays visible at `FPS`.
const FADE_TICKS: usize = 5 * FPS as usize;

/// Encodes a solid 8-bit RGBA PNG.
fn solid_png(width: u32, height: u32) -> Vec<u8> {
    let data = [10, 20, 30, 255].repeat((width * height) as usize);
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&data).unwrap();
    writer.finish().unwrap();
    bytes
}

/// Builds a pack at `fps` from `(name, frames, looping)` clips laid out one after another.
fn build_pack(fps: u8, clips: &[(&str, usize, bool)], extras: Value) -> Pack {
    let mut start = 0;
    let mut clip_map = Map::new();
    for (name, count, looping) in clips {
        let meta = json!({ "start": start, "count": count, "looping": looping });
        clip_map.insert((*name).to_owned(), meta);
        start += count;
    }
    let rows = start.div_ceil(COLS);
    let mut manifest = json!({
        "schema": 1,
        "id": "test",
        "name": "TEST",
        "fps": fps,
        "tile_size": TILE,
        "cols": COLS,
        "rows": rows,
        "default_clip": "idle",
        "clips": clip_map,
    });
    let overrides = extras.as_object().unwrap().clone();
    manifest.as_object_mut().unwrap().extend(overrides);
    let atlas = solid_png(COLS as u32 * TILE, rows as u32 * TILE);
    Pack::from_bytes(&atlas, &manifest.to_string()).unwrap()
}

/// Builds the flagship-style pack with bridges, a quirk, a petted clip, and a `judging` clip.
fn rich_pack(extras: Value) -> Pack {
    let clips = [
        ("sleep", 2, true),
        ("idle", 3, true),
        ("working", 4, true),
        ("happy", 3, true),
        ("celebrate", 3, true),
        ("error", 2, true),
        ("judging", 3, true),
        ("wake_up", 5, false),
        ("fall_asleep", 4, false),
        ("quirk", 2, false),
        ("petted", 2, false),
    ];
    let mut base = json!({
        "idle_sleep_secs": 30,
        "quirk_clip": "quirk",
        "quirk_after_loops": 2,
        "petted_clip": "petted",
        "transitions": [
            { "from": "sleep", "to": "*", "clip": "wake_up" },
            { "from": "*", "to": "sleep", "clip": "fall_asleep" },
        ],
    });
    base.as_object_mut()
        .unwrap()
        .extend(extras.as_object().unwrap().clone());
    build_pack(FPS, &clips, base)
}

/// Builds the five-clip lightweight pack with no transitions, quirk, or petted clip.
fn minimal_pack(fps: u8) -> Pack {
    let clips = [
        ("sleep", 2, true),
        ("idle", 3, true),
        ("working", 4, true),
        ("happy", 3, true),
        ("error", 2, true),
    ];
    build_pack(fps, &clips, json!({}))
}

/// Applies a state with no bubble text.
fn silent_state(animator: &mut Animator, state: &str) {
    animator.apply_state(
        state.to_owned(),
        String::new(),
        String::new(),
        Tone::Info,
        None,
    );
}

/// Applies a state with bubble text.
fn loud_state(animator: &mut Animator, state: &str, title: &str, detail: &str) {
    animator.apply_state(
        state.to_owned(),
        title.to_owned(),
        detail.to_owned(),
        Tone::Info,
        None,
    );
}

/// Applies an event with bubble text and no click URL.
fn event(animator: &mut Animator, state: &str, hold_secs: u64, sticky: bool) {
    animator.apply_event(
        state.to_owned(),
        "Event".to_owned(),
        "Details".to_owned(),
        Tone::Ok,
        hold_secs,
        sticky,
        None,
    );
}

/// Returns the clip and frame of a snapshot.
fn shown(snapshot: &RenderSnapshot) -> (&str, usize) {
    (&snapshot.clip, snapshot.frame)
}

/// Ticks `count` times and returns the owned clip and frame of every snapshot.
fn tick_frames(animator: &mut Animator, count: usize) -> Vec<(String, usize)> {
    (0..count)
        .map(|_| {
            let snapshot = animator.tick();
            (snapshot.clip, snapshot.frame)
        })
        .collect()
}

/// Ticks `count` times and discards the snapshots.
fn tick_by(animator: &mut Animator, count: usize) {
    for _ in 0..count {
        animator.tick();
    }
}

/// A state change plays the matching bridge clip frame by frame, then loops the target clip.
#[test]
fn plays_transition_bridge_then_enters_target_loop() {
    let mut animator = Animator::new(rich_pack(json!({})));
    assert_eq!(shown(&animator.current()), ("sleep", 0));

    silent_state(&mut animator, "working");
    assert_eq!(shown(&animator.current()), ("wake_up", 0));

    let frames = tick_frames(&mut animator, 7);
    let expected: Vec<(String, usize)> = [
        ("wake_up", 0),
        ("wake_up", 1),
        ("wake_up", 2),
        ("wake_up", 3),
        ("wake_up", 4),
        ("working", 0),
        ("working", 1),
    ]
    .map(|(clip, frame)| (clip.to_owned(), frame))
    .to_vec();
    assert_eq!(frames, expected);
}

/// Packs without transitions switch straight to the resolved clip, using the standard fallbacks.
#[test]
fn minimal_pack_switches_directly_via_fallback_without_transitions() {
    let mut animator = Animator::new(minimal_pack(FPS));
    assert_eq!(shown(&animator.current()), ("sleep", 0));

    silent_state(&mut animator, "thinking");
    assert_eq!(shown(&animator.current()), ("working", 0));

    tick_by(&mut animator, 2);
    silent_state(&mut animator, "celebrate");
    assert_eq!(shown(&animator.current()), ("happy", 0));

    silent_state(&mut animator, "unheard-of");
    assert_eq!(shown(&animator.current()), ("idle", 0));
}

/// A timed event outlives same-state and calm updates, and a new active state preempts it.
#[test]
fn timed_event_survives_same_state_and_idle_but_preempts_on_new_active_state() {
    let mut animator = Animator::new(rich_pack(json!({})));
    silent_state(&mut animator, "working");
    animator.apply_event(
        "celebrate".to_owned(),
        "All checks green".to_owned(),
        "Finished in 42s".to_owned(),
        Tone::Ok,
        4,
        true,
        None,
    );
    assert_eq!(shown(&animator.current()), ("celebrate", 0));

    silent_state(&mut animator, "working");
    tick_by(&mut animator, 5);
    silent_state(&mut animator, "idle");
    let during = animator.tick();
    assert_eq!(during.clip, "celebrate");
    let bubble = during.bubble.expect("sticky bubble stays visible");
    assert!(bubble.sticky);
    assert_eq!(bubble.title, "All checks green");

    tick_by(&mut animator, 20);
    assert_eq!(animator.current().clip, "celebrate");

    silent_state(&mut animator, "working");
    let after = animator.current();
    assert_eq!(shown(&after), ("working", 0));
    assert_eq!(after.bubble, None);
}

/// A timed event returns to the base state once its hold seconds have passed.
#[test]
fn timed_event_returns_to_base_state_after_hold() {
    let mut animator = Animator::new(rich_pack(json!({})));
    silent_state(&mut animator, "idle");
    tick_by(&mut animator, 1);
    event(&mut animator, "happy", 2, false);

    tick_by(&mut animator, 2 * FPS as usize - 1);
    assert_eq!(animator.current().clip, "happy");
    tick_by(&mut animator, 1);
    assert_eq!(shown(&animator.current()), ("idle", 0));
}

/// An indefinite event ignores same-state updates and ends only when the base state changes.
#[test]
fn indefinite_event_holds_until_state_change() {
    let mut animator = Animator::new(rich_pack(json!({})));
    silent_state(&mut animator, "working");
    event(&mut animator, "happy", 0, false);

    tick_by(&mut animator, 600);
    assert_eq!(animator.current().clip, "happy");
    silent_state(&mut animator, "working");
    assert_eq!(animator.current().clip, "happy");

    silent_state(&mut animator, "idle");
    assert_eq!(shown(&animator.current()), ("idle", 0));
}

/// A state without text keeps the last bubble text for hover and poke recall.
#[test]
fn silent_state_preserves_last_non_empty_bubble_for_hover_and_poke() {
    let mut animator = Animator::new(minimal_pack(FPS));
    animator.apply_state(
        "working".to_owned(),
        "Running tests".to_owned(),
        "14/20 passing".to_owned(),
        Tone::Warn,
        Some("https://example.com/run".to_owned()),
    );
    let shown_bubble = animator.current().bubble.expect("bubble pops up");
    assert_eq!(shown_bubble.tone, Tone::Warn);
    assert_eq!(animator.active_click_url(), Some("https://example.com/run"));

    tick_by(&mut animator, FADE_TICKS);
    assert_eq!(animator.current().bubble, None);
    assert_eq!(animator.active_click_url(), None);

    silent_state(&mut animator, "thinking");
    assert_eq!(animator.current().bubble, None);
    assert_eq!(animator.summary(), ("Running tests", "14/20 passing"));

    animator.set_hovered(true);
    let recalled = animator.current().bubble.expect("hover reveals the bubble");
    assert_eq!(recalled.title, "Running tests");
    animator.set_hovered(false);
    assert_eq!(animator.current().bubble, None);

    animator.poke();
    tick_by(&mut animator, FADE_TICKS - 1);
    assert!(animator.current().bubble.is_some());
    tick_by(&mut animator, 1);
    assert_eq!(animator.current().bubble, None);
}

/// A poke wakes the pet, turns a sticky bubble into a fade, and plays the petted clip if present.
#[test]
fn poke_wakes_sleep_converts_sticky_to_five_second_fade_and_plays_petted_when_present() {
    let mut animator = Animator::new(rich_pack(json!({ "transitions": [] })));
    event(&mut animator, "happy", 1, true);
    tick_by(&mut animator, FPS as usize);
    assert_eq!(animator.current().clip, "sleep");
    assert!(
        animator
            .current()
            .bubble
            .is_some_and(|bubble| bubble.sticky)
    );

    animator.poke();
    let poked = animator.current();
    assert_eq!(shown(&poked), ("petted", 0));
    assert!(poked.bubble.is_some_and(|bubble| !bubble.sticky));
    tick_by(&mut animator, 3);
    assert_eq!(shown(&animator.current()), ("idle", 0));
    tick_by(&mut animator, FADE_TICKS - 4);
    assert!(animator.current().bubble.is_some());
    tick_by(&mut animator, 1);
    assert_eq!(animator.current().bubble, None);

    let mut bare = Animator::new(minimal_pack(FPS));
    event(&mut bare, "happy", 1, true);
    tick_by(&mut bare, FPS as usize);
    bare.poke();
    assert_eq!(shown(&bare.current()), ("idle", 0));
    assert!(bare.current().bubble.is_some_and(|bubble| !bubble.sticky));
}

/// Clicking a bubble hides it at once, even while the pointer is still over the pet.
#[test]
fn dismiss_hides_sticky_bubble_until_the_pointer_returns() {
    let mut animator = Animator::new(minimal_pack(FPS));
    event(&mut animator, "happy", 0, true);
    animator.set_hovered(true);
    assert!(animator.current().bubble.is_some());

    animator.dismiss_bubble();
    assert_eq!(animator.current().bubble, None);
    tick_by(&mut animator, 3);
    assert_eq!(animator.current().bubble, None);

    animator.set_hovered(true);
    assert!(animator.current().bubble.is_some());
}

/// A state with text cannot replace a sticky event bubble, but it still reaches the summary.
#[test]
fn sticky_event_bubble_survives_calm_state_text() {
    let mut animator = Animator::new(minimal_pack(FPS));
    event(&mut animator, "happy", 4, true);
    loud_state(&mut animator, "idle", "Idle", "Nothing to do");

    let bubble = animator.current().bubble.expect("sticky bubble stays");
    assert_eq!(bubble.title, "Event");
    assert_eq!(animator.summary(), ("Idle", "Nothing to do"));
}

/// An idle event keeps the pet awake past `idle_sleep_secs`, and the idle count restarts after it.
#[test]
fn idle_event_blocks_auto_sleep_until_it_ends() {
    let extras = json!({ "idle_sleep_secs": 3, "quirk_clip": null });
    let mut indefinite = Animator::new(rich_pack(extras.clone()));
    silent_state(&mut indefinite, "idle");
    event(&mut indefinite, "idle", 0, false);
    tick_by(&mut indefinite, 10 * FPS as usize);
    assert_eq!(indefinite.current().clip, "idle");

    let mut timed = Animator::new(rich_pack(extras));
    silent_state(&mut timed, "idle");
    event(&mut timed, "idle", 5, false);
    tick_by(&mut timed, 5 * FPS as usize + 3 * FPS as usize - 2);
    assert_eq!(timed.current().clip, "idle");
    tick_by(&mut timed, 1);
    assert_eq!(timed.current().clip, "fall_asleep");
}

/// A non-sticky event does not block a later state with text once the event bubble has faded.
#[test]
fn state_text_shows_a_bubble_during_a_non_sticky_event() {
    let mut animator = Animator::new(minimal_pack(FPS));
    silent_state(&mut animator, "working");
    event(&mut animator, "happy", 10, false);
    tick_by(&mut animator, FADE_TICKS);
    assert_eq!(animator.current().bubble, None);

    loud_state(&mut animator, "working", "Tests", "14/20 passing");
    assert_eq!(animator.current().clip, "happy");
    let bubble = animator.current().bubble.expect("state bubble shows");
    assert_eq!(bubble.title, "Tests");
    assert!(!bubble.sticky);

    tick_by(&mut animator, FADE_TICKS);
    assert_eq!(animator.current().bubble, None);
    animator.set_hovered(true);
    let recalled = animator
        .current()
        .bubble
        .expect("hover recalls the state text");
    assert_eq!(recalled.title, "Tests");
}

/// The idle loop plays the quirk after the configured loops and the pet sleeps after idle seconds.
#[test]
fn idle_plays_quirk_after_configured_loops_and_falls_asleep_after_idle_sleep_secs() {
    let extras = json!({
        "idle_sleep_secs": 3,
        "quirk_after_loops": 2,
        "transitions": [{ "from": "*", "to": "sleep", "clip": "fall_asleep" }],
    });
    let mut animator = Animator::new(rich_pack(extras));
    silent_state(&mut animator, "idle");
    assert_eq!(shown(&animator.current()), ("idle", 0));

    let frames = tick_frames(&mut animator, 9);
    let expected: Vec<(String, usize)> = [
        ("idle", 0),
        ("idle", 1),
        ("idle", 2),
        ("idle", 0),
        ("idle", 1),
        ("idle", 2),
        ("quirk", 0),
        ("quirk", 1),
        ("idle", 0),
    ]
    .map(|(clip, frame)| (clip.to_owned(), frame))
    .to_vec();
    assert_eq!(frames, expected);

    for _ in 9..3 * FPS as usize - 1 {
        assert_ne!(animator.tick().clip, "fall_asleep");
    }
    assert_eq!(shown(&animator.tick()), ("fall_asleep", 0));
    tick_by(&mut animator, 4);
    assert_eq!(shown(&animator.current()), ("sleep", 0));
}

/// A pack with `idle_sleep_secs` of zero never falls asleep.
#[test]
fn zero_idle_sleep_secs_never_falls_asleep() {
    let mut animator = Animator::new(rich_pack(json!({ "idle_sleep_secs": 0 })));
    silent_state(&mut animator, "idle");
    for _ in 0..1000 {
        assert_ne!(animator.tick().clip, "sleep");
    }
}

/// Switching to a smaller pack mid-animation lands on a clip of the new pack at frame zero.
#[test]
fn set_pack_mid_animation_re_resolves_to_valid_clip_at_frame_zero() {
    let mut animator = Animator::new(rich_pack(json!({})));
    silent_state(&mut animator, "judging");
    tick_by(&mut animator, 3);
    assert_eq!(animator.current().clip, "wake_up");
    assert_eq!(animator.current().frame, 2);

    let lightweight = minimal_pack(FPS);
    animator.set_pack(lightweight.clone());
    let current = animator.current();
    assert!(lightweight.clip(&current.clip).is_some());
    assert_eq!(current.frame, 0);
    let first_tick = animator.tick();
    assert_eq!(first_tick.frame, 0);

    for _ in 0..200 {
        let snapshot = animator.tick();
        let rgba = animator.pack().frame_rgba(&snapshot.clip, snapshot.frame);
        assert!(rgba.is_some(), "{} frame {}", snapshot.clip, snapshot.frame);
    }
}

/// Switching to a pack with another frame rate keeps the remaining event hold in seconds.
#[test]
fn set_pack_rescales_event_hold_to_the_new_frame_rate() {
    let mut animator = Animator::new(minimal_pack(10));
    silent_state(&mut animator, "idle");
    event(&mut animator, "happy", 2, false);
    tick_by(&mut animator, 10);

    animator.set_pack(minimal_pack(20));
    assert_eq!(animator.current().clip, "happy");
    tick_by(&mut animator, 19);
    assert_eq!(animator.current().clip, "happy");
    tick_by(&mut animator, 1);
    assert_eq!(animator.current().clip, "idle");
}

/// Leaving a pack with a sleep clip for one without it wakes the pet so idle quirks still play.
#[test]
fn set_pack_without_sleep_clip_wakes_the_pet() {
    let clips = [("idle", 3, true), ("quirk", 2, false)];
    let extras = json!({ "quirk_clip": "quirk", "quirk_after_loops": 1 });
    let mut animator = Animator::new(minimal_pack(FPS));
    assert_eq!(animator.current().clip, "sleep");

    animator.set_pack(build_pack(FPS, &clips, extras));
    assert_eq!(shown(&animator.current()), ("idle", 0));
    let frames = tick_frames(&mut animator, 8);
    assert!(frames.iter().any(|(clip, _)| clip == "quirk"));
}
