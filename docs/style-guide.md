# Rust style guide

Applies to all Rust code in this repository (`crates/`). Goal: a reader who is still learning Rust
can follow the code from `main.rs` or `lib.rs` into any area without getting lost. `cargo fmt` and
`cargo clippy --workspace --all-targets -- -D warnings` stay mandatory.

## 1. The main path reads like the story

Every function shows its steps top to bottom, one step per line. A reader should see "first this,
then that" without decoding control flow.

```rust
// good
let pack = registry.load(&id)?;            // resolve path, user dir, or embedded pack
let animator = Animator::new(pack);        // manifest-driven clip and bubble engine
let prefs = PetPrefs::load(&prefs_path);   // saved corner, size, visibility, pack choice
run_overlay(config, animator, prefs)       // start native window loop and transport
```

Functions called by the main path come after it in the file, in the order they are called.

## 2. Errors: `?` with a named error kind

Use `?` to leave on an error. If the caller needs to know what kind of error it was, convert it
with a small named function, so the line says what happens:

```rust
// avoid
let manifest = match serde_json::from_str::<PackManifest>(json) {
    Ok(m) => m,
    Err(err) => return Err(PackError::Manifest(err)),
};

// prefer
let manifest: PackManifest = serde_json::from_str(json).map_err(PackError::Manifest)?;
```

Use `match` only where the code really decides between several outcomes (for example mapping a
message variant or platform event).

## 3. Edge cases at the edge

Rare paths (stale socket recovery, corrupt preferences fallback, invalid URL rejection, platform
teardown) live in their own functions at the end of the file, or in their own file. The main path
calls them in one line and does not branch around them.

## 4. No machinery without need

Do not add concurrency, signal handling, panic hooks, background task tracking, or similar
infrastructure unless a concrete requirement needs it. When in doubt, choose the simpler behaviour
and document its limits.

## 5. Shared state through named methods

When several parts share mutable state, wrap it in one type whose named methods are the only way to
change it. Keep locking or `RefCell` borrows inside that type and release borrows before calling
into platform APIs or external callbacks; never spread `lock().unwrap()` over the code.

## 6. Layout: one folder per area, one file per piece

- Each multi-file area is a folder with its `mod.rs` inside (`src/platform/mod.rs`,
  `src/platform/macos/mod.rs`, …); no `x.rs` next to a folder `x/`.
- One file per piece (one panel per file, one transport per file).
- Split a file when it gets long or does two things.
- An area uses only what another area's `mod.rs` exposes, never its internal files.
- `main.rs` stays thin: parse the arguments, call the command, return its exit code.

## 7. Tests outside `src/`

`src/` holds production code only. White-box unit tests live in `tests/unit/<area>/<file>.rs`,
mirroring `src/`, and are included from the source file:

```rust
#[cfg(test)]
#[path = "../../tests/unit/platform/macos/focus.rs"]
mod tests;
```

Integration tests live in `tests/<name>.rs`. Tests that require a live desktop session are
`#[ignore]` and state what they need and how to run them.

## 8. Small things

- One-line `///` doc comment on every item; a `//!` line at the top of each module naming the area.
- Comments explain why, not what.
- Diagnostic output goes to stderr (`eprintln!("[puck] …")`); structured/user output goes to
  stdout.
- Typed errors (`thiserror`) at public library boundaries (`puck-client`, `puckkit`).
- No trait with a single implementation.
