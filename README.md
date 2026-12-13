# puckKit

A lightweight companion pet framework for your desktop, with no WebView. Host apps send small NDJSON
signals; puckKit draws a native floating pet that animates from a sprite pack, speaks in
auto-fading bubbles, can be dragged and snapped to screen corners, and reacts to clicks.

![puckKit demo](docs/demo.gif)

- **Signals, not UI code.** Send `state`, `event`, `pack`, and `quit` messages over stdin or a Unix
  socket, from a shell or from Rust.
- **Native and small.** The macOS shell is plain AppKit through `objc2`; there is no embedded
  browser and no Accessibility or Screen Recording permission prompt.
- **Manifest-driven packs.** A pack is one `atlas.png` and one `pack.json`; clips, aliases, and
  transitions live in the manifest.
- **Eight original starter packs** are compiled in, and the `puckkit` crate builds cleanly without
  them (`default-features = false`).

The native overlay runs on macOS. Other systems build and test the library, the protocol, and the
`puck` client commands, but `puck serve` and `puck --stdio` report that the overlay is unsupported.
The Unix socket transport, `puck serve`, `SocketClient`, and the `puck` client subcommands use Unix
domain sockets, so v1 supports Unix systems only.

## Crates

| Crate | Purpose |
|---|---|
| `puck-client` | Host SDK: wire protocol v1, `Sidecar`, and `SocketClient`. Depends only on `serde` and `serde_json`. |
| `puckkit` | Engine: pack loader, animator, layout, preferences, transports, starter packs, and the native shell. |
| `puck` | Command line tool: sidecar, foreground daemon, and client subcommands. |

## Installation

From a checkout of this repository:

```sh
cargo install --path crates/puck
```

This installs the `puck` binary with the eight starter packs included.

## Quick start

Start the pet as a foreground daemon in one terminal:

```sh
# Terminal 1
puck serve
```

Once it is listening, drive it from a second terminal:

```sh
# Terminal 2
puck state working "Running tests" --detail "14/20 passing"
puck event celebrate "All checks green" --tone ok --hold 6 --sticky
puck state idle
puck pack axo-lab
puck stop
```

`puck serve` runs until it receives `puck stop`, the menu bar item's Quit, `SIGINT`, or `SIGTERM`.
It removes its socket on the way out, so it fits `launchd` and a terminal tab. The client commands
fail with a connection error until the daemon is listening, so a script that starts `puck serve`
must wait for it before it sends signals.

### Subcommands

| Command | Effect |
|---|---|
| `puck serve [--name <name>] [--socket <path>] [--pet <id\|path>] [--app <name>] [--size small\|medium\|large]` | Run the pet as a foreground daemon on a Unix socket. |
| `puck state <state> [title] [--detail <text>] [--tone info\|ok\|warn\|error] [--url <url>]` | Set the continuous status. |
| `puck event <state> [title] [--detail <text>] [--tone <tone>] [--hold <secs>] [--sticky] [--url <url>]` | Play a transient reaction. |
| `puck pack <id\|path>` | Switch the pack at runtime. A directory path is resolved by the daemon. |
| `puck stop` | Ask the daemon to shut down. |
| `puck list` | List the built-in and user packs. |
| `puck [--stdio] [--pet <id\|path>] [--app <name>] [--size <size>]` | Run as a sidecar that reads NDJSON from stdin until it closes. |

The client subcommands (`state`, `event`, `pack`, `stop`) take `--name <name>` or `--socket <path>`
to pick the daemon. Without either, they use the socket named `default`, which is
`$XDG_RUNTIME_DIR/puck/default.sock` or, when that variable is unset, `$TMPDIR/puck-<uid>/default.sock`,
where `<uid>` is the numeric effective user ID of the process.
Socket directories that puckKit creates have mode `0700`, and a socket directory that group or
others can access is refused. A named client connects only when the socket directory is a real
directory of the current user and the socket is a socket of the current user; a symlink, a plain
file, or something owned by another user is refused. A path given with `--socket` is used as given.

A daemon keeps a lock on `<socket>.lock` beside its socket for as long as it runs. A second daemon on
the same path is refused, a socket that a crashed daemon left behind is replaced, and the lock file
stays in place. Commands from separate client invocations reach the pet in the order they were sent.
The whole socket path must fit the limit of the system, 104 bytes on macOS, which leaves about
40 characters for `--name` under the usual `$TMPDIR`.

`--url` accepts only `http://` and `https://` links; anything else is rejected before a message
is sent. Running `puck` with no subcommand on a terminal prints a short usage instead of waiting
on stdin.

`--app` titles the menu bar item and names the saved preferences, which hold the pet's corner, size,
visibility, and pack. They are stored at `~/Library/Application Support/puck/<app>/state.json` on macOS.
`--pet` picks the pack the pet starts with, and without it the saved pack is used. `--size` picks the
size of a first run, and a saved size wins on later runs.

### Sidecar mode

A host can also own the pet's lifetime by piping signals into `puck` through stdin:

```sh
{
  printf '{"v":1,"type":"state","state":"working","title":"Building"}\n'
  sleep 3
  printf '{"v":1,"type":"event","state":"celebrate","title":"Done","tone":"ok"}\n'
  sleep 5
} | puck --stdio --app my-tool --pet cathode
```

The pet exits when stdin closes.

## Wire protocol v1

One JSON object per line, UTF-8, each with `"v": 1`. Unknown fields and unknown `type` values are
ignored, and lines that are not UTF-8 or not JSON are logged to stderr and skipped.

```json
{"v":1,"type":"hello","app":"my-tool","label":"workspace/repo","focus_pid":12345,"click_url":"https://example.com/builds/42"}
{"v":1,"type":"state","state":"working","title":"Running tests","detail":"14/20 passing","tone":"info"}
{"v":1,"type":"event","state":"celebrate","title":"All checks green","tone":"ok","hold_secs":6,"sticky_bubble":true}
{"v":1,"type":"pack","id":"axo-lab"}
{"v":1,"type":"quit"}
```

- `hello` is an optional handshake. A later `hello` changes only the fields it carries, and an
  explicit `null` clears a field.
- `state` is a continuous status. With an empty `title` and `detail` it changes the animation
  without opening a bubble.
- `event` is a reaction held for `hold_secs` seconds (default `4`, `0` until the next change).
  `sticky_bubble` keeps its bubble until it is clicked or replaced.
- `pack` switches to a built-in pack, a user pack, or a directory.
- `quit` shuts the pet down.

Standard state names are `sleep`, `idle`, `working`, `thinking`, `happy`, `celebrate`, `sad`,
`angry`, and `error`; any other string is accepted and falls back to the pack's default clip.
`tone` is `info`, `ok`, `warn`, or `error`.

A click on a bubble opens its `click_url`, otherwise activates the window of `hello.focus_pid`,
otherwise opens `hello.click_url`, otherwise only dismisses the bubble.

## Driving a pet from Rust

Add `puck-client` to the host app:

```toml
[dependencies]
puck-client = { path = "path/to/puckKit/crates/puck-client" }
```

`Sidecar` starts a `puck` process, sends it signals over its stdin, and shuts it down when dropped:

```rust
use puck_client::{EventMessage, Sidecar, SpawnConfig, StateMessage, Tone, states};

fn main() -> std::io::Result<()> {
    // `puck` is found next to this executable or on `PATH`.
    let config = SpawnConfig::new("puck")
        .app("my-tool")
        .pet("cathode")
        .focus_current_pid();
    let mut pet = Sidecar::spawn(config)?;

    pet.state(StateMessage::new(states::WORKING).title("Running tests"))?;
    pet.event(
        EventMessage::new(states::CELEBRATE)
            .title("All checks green")
            .tone(Tone::Ok)
            .hold_secs(6)
            .sticky(true),
    )?;
    Ok(())
}
```

`focus_current_pid` lets a click on the bubble bring the host's window forward. `Sidecar::spawn`
silences the child's stdout automatically; full-screen TUI hosts can also call `.stderr_null()` or
`.stderr_log(path)` so stray diagnostics never draw over the alternate screen.

`SocketClient` sends the same messages to a daemon that was started with `puck serve`:

```rust
use puck_client::{SocketClient, StateMessage, states};

fn main() -> std::io::Result<()> {
    let mut pet = SocketClient::connect_named("default")?;
    pet.state(StateMessage::new(states::THINKING).title("Planning"))?;
    pet.set_pack("axo-lab")?;
    pet.quit()
}
```

## Embedding the pet in your own binary

`puckkit` runs the pet inside a branded binary, with its own pack and without the `puck` CLI.
Embedded apps see only the packs they register, unless they call `.discover_user_packs(true)`.

```rust
use puckkit::layout::PetSize;
use puckkit::pack::Pack;
use puckkit::{PuckConfig, RunError};

const ATLAS: &[u8] = include_bytes!("../pet/atlas.png");
const MANIFEST: &str = include_str!("../pet/pack.json");

fn main() -> Result<(), RunError> {
    let pack = Pack::from_bytes(ATLAS, MANIFEST).map_err(RunError::Pack)?;

    // Blocks the main thread, reading NDJSON signals from stdin until it closes.
    PuckConfig::new("my-tool")
        .pack(pack)
        .initial_size(PetSize::Small)
        .run_stdio()
}
```

Other entry points are `run_socket(path)`, which serves a Unix socket, and
`run_with_receiver(rx)`, which takes `TransportCommand` values from a channel that the host feeds.
`extra_pack` adds packs to the pet menu, `with_embedded_packs` registers the starter packs, and
`prefs_namespace` names the saved preferences separately from the app name.

Build with `default-features = false` to leave the starter pack artwork out of the binary:

```toml
[dependencies]
puckkit = { path = "path/to/puckKit/crates/puckkit", default-features = false }
```

## Custom packs

A pack is a directory with two files:

```text
blobby/
  atlas.png    8-bit RGBA sprite sheet, (cols x tile_size) by (rows x tile_size) pixels
  pack.json    manifest
```

Tiles are numbered row by row from the top left of the atlas, and a clip is a run of consecutive
tiles. A minimal manifest:

```json
{
  "schema": 1,
  "id": "blobby",
  "name": "Blobby",
  "description": "A very small blob",
  "author": "you",
  "license": "MIT",
  "fps": 8,
  "tile_size": 32,
  "cols": 4,
  "rows": 1,
  "facing": "right",
  "default_clip": "idle",
  "clips": {
    "idle": { "start": 0, "count": 2, "looping": true },
    "working": { "start": 2, "count": 2, "looping": true }
  }
}
```

Put the directory in `~/.config/puck/packs/blobby/` and `puck serve --pet blobby` finds it by id,
or pass the directory path to `--pet` or `puck pack`. A user pack with the id of a starter pack
replaces the starter pack.

| Field | Meaning |
|---|---|
| `schema` | Manifest version; must be `1`. |
| `fps`, `tile_size`, `cols`, `rows` | Positive integers that describe the atlas. |
| `facing` | `right` (default), `left`, or `none`: the side the sprites face, which decides when they are mirrored so the pet faces inward. |
| `default_clip` | Clip for any state nothing else resolves. Required in `clips`. |
| `clips` | Animations by name, each with `start`, `count`, and `looping`. |
| `aliases` | Extra state names that point at a clip, such as `"building": "working"`. |
| `transitions` | Bridge clips as `{ "from", "to", "clip" }` rules, where `*` matches any state; the first match wins. |
| `idle_sleep_secs` | Idle seconds before the `sleep` clip plays; `0` disables sleeping. |
| `quirk_clip`, `quirk_after_loops` | One-shot clip played after that many idle loops. |
| `petted_clip` | One-shot clip played when the pet is clicked. |

A state resolves to a clip by exact name, then by alias, then through a built-in fallback chain, so
a small pack still covers every standard state: `thinking` falls back to `working`, `celebrate` to
`happy`, and `sad` and `angry` to `error`, each ending at `default_clip`.

Loading a pack checks that the atlas is 8-bit RGBA with the exact size, that every clip fits in the
atlas and has at least one frame, and that every clip that the manifest names exists.

## Starter packs

> **Note:** The eight bundled starter packs are procedurally generated art created with AI
> assistance — I'm not an artist, so treat them as ready-to-run examples and bring your own
> sprites via [Custom packs](#custom-packs) (or compile them out with `default-features = false`).

All eight are 64×64 pixels at 12 FPS, generated reproducibly by the scripts in `tools/packs/`.
`cathode` is the default.

| Id | Name | Look | Clips |
|---|---|---|---|
| `cathode` | CATHODE | CRT glitch buddy with a phosphor face screen and a plug tail | 16 |
| `axo-lab` | AXO-LAB | Bioluminescent axolotl in an anti-gravity glass hover pod | 16 |
| `kitsune-9` | KITSUNE-9 | Armored cyber-fox drone with three luminous holographic tails | 16 |
| `mino-09` | MINO-09 | Cyber-minotaur mech with neon horns and a brass nose ring | 6 |
| `ariadne` | ARIADNE | Golden thread-weaver bot hovering on glowing threads | 6 |
| `corvus-x` | CORVUS-X | Synth-raven with a red cyber-eye and circuit-lit wings | 6 |
| `onibot` | ONIBOT | Neon oni daemon mask circled by orbiting wisps | 6 |
| `bastet-v2` | BASTET-V2 | Chrome cyber-sphinx cat with a floating crystal | 6 |

The first three define all nine standard states plus a quirk, a petted reaction, and transition
bridges. The other five define the five core states and a petted reaction, and rely on the fallback
chain for the rest. Each pack is behind a Cargo feature, `pack-<id>`, and the `packs` feature of
`puckkit` turns them all on.

## Examples

Four runnable examples are included in this repository:

| Example | How to run | What it shows |
|---|---|---|
| [examples/shell-hook.sh](examples/shell-hook.sh) | `./examples/shell-hook.sh cargo test --workspace` | Wraps any shell command and reports `working` → `celebrate` / `error` to a running `puck serve` daemon. |
| [sidecar_demo.rs](crates/puck-client/examples/sidecar_demo.rs) | `cargo run -p puck-client --example sidecar_demo` | Spawns `puck` as a child sidecar from Rust (`Sidecar::spawn`), streams states/events, and exits cleanly on drop. |
| [socket_demo.rs](crates/puck-client/examples/socket_demo.rs) | `cargo run -p puck-client --example socket_demo` | Connects to a running `puck serve` daemon via `SocketClient::connect_named("default")` and swaps packs live. |
| [custom_pet.rs](crates/puckkit/examples/custom_pet.rs) | `cargo run -p puckkit --example custom_pet` | Embeds `puckkit` directly into a standalone branded stdio binary (~30 lines of Rust; accepts an optional pack dir arg). |

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p puckkit --no-default-features
cargo test -p puckkit --no-default-features
cargo test -p puckkit --no-default-features --features pack-cathode
python3 -m unittest discover -s tools/packs
python3 tools/packs/generate_all.py
node tools/packs/render_demo.mjs
```

Tests run offline and open no windows. See [CONTRIBUTING.md](CONTRIBUTING.md),
[docs/style-guide.md](docs/style-guide.md), and [CHANGELOG.md](CHANGELOG.md).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT)
at your option.
