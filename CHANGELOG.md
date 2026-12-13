# Changelog

All notable changes to **puckKit** are documented in this file.

## [0.1.1] - 2026-12-13

### Changed

- **`puck-client`**: `Sidecar::spawn` now always silences child `stdout` (`Stdio::null()`) so stdio
  sidecars cannot write over full-screen TUI hosts.

### Added

- **`puck-client`**: `SidecarStderr` (`Inherit`, `Null`, `LogFile(PathBuf)`) and `SpawnConfig`
  builders `.stderr(...)`, `.stderr_null()`, and `.stderr_log(path)` so full-screen TUI hosts can
  discard or redirect child `stderr` to a log file.

## [0.1.0] - 2026-12-13

Initial open-source release.

### Added

- **`puck-client`**: zero-UI Rust host SDK (`serde` + `serde_json` only) implementing NDJSON wire
  protocol v1 (`hello`, `state`, `event`, `pack`, `quit`), `Sidecar` stdin spawner with clean EOF
  shutdown, and `SocketClient` with per-user `0700` socket directory and owner checks.
- **`puckkit`**: core companion pet engine with manifest-driven `Pack` loader and registry,
  standard state fallback chain, transition-bridge `Animator`, corner-snap and inward-flip layout
  geometry, atomic per-app preferences, stdin and `poll`-based FIFO Unix socket transports, native
  macOS AppKit overlay (`NSPanel`, `CALayer`, `NSVisualEffectView`, `NSStatusItem`, context menu,
  ancestor-PID focus, and `http(s)` URL actions), and non-macOS compilation stub.
- **Starter packs**: eight original 64×64 @ 12 FPS sprite packs (`cathode`, `axo-lab`, `kitsune-9`
  flagships; `mino-09`, `ariadne`, `corvus-x`, `onibot`, `bastet-v2` lightweights), feature-gated
  behind `pack-<id>` / `packs` and generated reproducibly from `tools/packs/`.
- **`puck`**: standalone CLI binary supporting sidecar stdio mode, foreground Unix socket daemon
  (`puck serve`), client subcommands (`state`, `event`, `pack`, `stop`), and pack listing (`list`).
- **Examples**: runnable Rust examples (`sidecar_demo`, `socket_demo`, `custom_pet`) and a shell
  command wrapper (`examples/shell-hook.sh`).
