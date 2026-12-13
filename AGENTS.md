# AGENTS.md

Instructions for AI coding agents working in **puckKit**.

## Project

**puckKit** is a lightweight, zero-WebView Rust companion pet framework. Host apps send versioned
NDJSON signals (`hello`, `state`, `event`, `pack`, `quit`) over stdin or a Unix socket, while
puckKit handles native floating desktop rendering, manifest-driven animations and transitions,
auto-fading speech bubbles, drag/corner-snap/inward-flip layout, and click actions.

## Repository map

| Path | Content |
|---|---|
| `crates/puck-client/` | Zero-UI host SDK (`serde` + `serde_json` only): wire protocol v1, `Sidecar`, `SocketClient` |
| `crates/puckkit/` | Core engine, pack loader, manifest-driven `Animator`, layout, prefs, transports, optional starter packs, and `platform/` (macOS native `objc2` AppKit shell + non-macOS stub) |
| `crates/puck/` | Standalone `puck` CLI and foreground Unix socket daemon binary |
| `tools/packs/` | Stdlib-only Python 3 sprite pack generators producing `crates/puckkit/assets/packs/<id>/` |
| `docs/style-guide.md` | Rust coding style guide (mandatory for all code under `crates/`) |

## Commands

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p puckkit --no-default-features
python3 tools/packs/generate_all.py
python3 -m unittest discover -s tools/packs
```

## Key invariants

- **Strict host isolation:** `puck-client` depends only on `serde` and `serde_json` — never add
  `png`, `objc2`, or embedded assets to `puck-client`.
- **Zero-asset opt-out:** `puckkit` must compile cleanly with `--no-default-features` (no starter
  PNGs embedded).
- **Headless tests:** All default tests under `cargo test --workspace` run offline and without
  opening GUI windows on both macOS and Linux.
- **Security:** Unix socket directories use mode `0700` and belong to the current user, and named
  clients connect only to a socket of the current user; `click_url` accepts only `http://` and
  `https://` schemes; `--app`, `--name`, and prefs namespaces are sanitized against path traversal.
- **Artwork:** Ship only original, copyright-clean starter packs generated reproducibly by
  `tools/packs/`.

## Conventions

- Language: English for code, docs, and commits.
- Rust: Edition 2024, Cargo resolver 3, MIT OR Apache-2.0. Follow [docs/style-guide.md](docs/style-guide.md).
- Keep `src/` production-only: integration tests live in `crates/<crate>/tests/<name>.rs`; white-box
  unit tests live in `crates/<crate>/tests/unit/...` linked via `#[cfg(test)] #[path = "..."]`.
- Never add `Co-authored-by:` trailers or AI attribution to commit messages, PR descriptions, or docs.
- Commit messages and docs describe only what the change itself does.
