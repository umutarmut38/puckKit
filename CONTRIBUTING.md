# Contributing to puckKit

Thanks for your interest in contributing to **puckKit**!

## Development setup

- Rust 1.88+ (Edition 2024)
- Python 3.12+ (stdlib only, for regenerating starter sprite packs under `tools/packs/`)
- macOS for running the native AppKit overlay interactively (Linux builds and runs all headless tests)

## Checks before opening a pull request

Every pull request must pass all workspace checks cleanly:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p puckkit --no-default-features
cargo test -p puckkit --no-default-features
cargo test -p puckkit --no-default-features --features pack-cathode
python3 -m unittest discover -s tools/packs
```

## Code style and invariants

- Follow [docs/style-guide.md](docs/style-guide.md) for all Rust code under `crates/`.
- Keep `src/` production-only: integration tests live in `crates/<crate>/tests/<name>.rs`, and
  white-box unit tests live in `crates/<crate>/tests/unit/...`.
- **`puck-client` stays UI-free:** never add `png`, `objc2`, or embedded sprite assets to
  `crates/puck-client/Cargo.toml`. Its runtime dependencies are strictly `serde` and `serde_json`.
- **`puckkit` builds without embedded assets:** any new starter pack must be gated behind its own
  `pack-<id>` Cargo feature so `--no-default-features` compiles zero sprite bytes.
- **Headless tests:** all default tests must run offline without opening GUI windows on macOS and
  Linux.

## Contributing artwork or starter packs

- All starter packs must be **original, copyright-clean artwork** (no copyrighted or derivative
  characters from third-party franchises).
- Starter packs are generated reproducibly by stdlib-only Python scripts in `tools/packs/`. After
  editing a generator, run `python3 tools/packs/generate_all.py` and verify the Python tests pass.
- To create a custom pack for personal use without modifying puckKit, drop `atlas.png` and
  `pack.json` into `~/.config/puck/packs/<id>/` (see [README.md](README.md#custom-packs)).

## Licensing

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
puckKit shall be dual-licensed under [Apache-2.0](LICENSE-APACHE) and [MIT](LICENSE-MIT), without
any additional terms or conditions.
