> **Archived 2026-12-17.** This project is no longer maintained. Focus has moved to agent safety tooling: [txguard](https://github.com/aniketatgithub/txguard) and [IDORacle](https://github.com/aniketatgithub/idoracle). The code remains available read-only under its license.

# Undermere

**Dig deep. Build anything. A 2D sandbox world that is yours to reshape, written in Rust.**

![Undermere demo](docs/demo.gif)

Undermere is an open-source 2D dig-and-build sandbox: procedurally generated
worlds with rolling hills, forests, lakes, cave systems, ore veins and glowing
crystal caverns. Dig down, place torches, fight what lives in the dark, and
build whatever you want on the surface.

The whole simulation is a deterministic, headless Rust core: same seed, same
world, every time. That means worlds can be tested, benchmarked, and (soon)
shared with a hundred friends on one server.

## Play

```sh
cargo run --release -p undermere            # default world
cargo run --release -p undermere -- 12345   # your own seed
```

### Multiplayer

Host a world, then join it from one or more clients:

```sh
cargo run --release -p undermere-server -- --port 7777 --seed 7
cargo run --release -p undermere -- --connect 127.0.0.1:7777 --name ada
cargo run --release -p undermere -- --connect 127.0.0.1:7777 --name bea
# or: UNDERMERE_CONNECT=127.0.0.1:7777 UNDERMERE_NAME=ada cargo run --release -p undermere
```

The server is authoritative: clients generate the baseline world
locally from the seed it announces, apply its chunk deltas, send
held input intent (move/dig/place) each frame, and render the
server's world and their authoritative position. A dig by one
client appears in the others within a tick or two. Refused
intents (out of reach, nothing to place) flash in the window
title; a refused join (wrong protocol version, full server)
prints the server's message and exits. Not synced yet: other
players' sprites, enemies/drops, and inventory counts (the
hotbar shows your starting mirror); movement prediction is a
later slice, so your own movement is exactly as the server
reports it. Design and roadmap: `docs/MULTIPLAYER.md`.

![Two clients on one server](docs/multiplayer-two-clients.png)

| Input | Action |
|---|---|
| A / D or arrows | Move |
| Space / W | Jump |
| Left mouse | Dig block / attack |
| Right mouse | Place selected block |
| Shift + right mouse | Place background wall |
| 1-0 | Hotbar slot |
| Tab | Crafting menu (recipes, have/need, blockers) |
| Hold C + 1-7, or click a row / 1-7 / Up-Down + Enter with menu open | Craft (see below) |
| F5 / F9 | Save / load world |


## Crafting

Press **Tab** for the crafting menu: every recipe with its result icon,
ingredient icons with live have/need counts (green when covered, red
when missing), a check or X for workbench proximity, and owned tool
tiers greyed out. Click a recipe row to craft it (hover
highlights the row in blue; uncraftable rows do nothing), use a plain
number key while the menu is open, move the gold-outlined selection
with **Up/Down** (wraps at both ends) and press **Enter** to craft it,
or hold **C** and press a number any time. Recipes are
data in the core (`RECIPES`), crafting is all-or-nothing, and better
pickaxes dig measurably faster (stone 1.8x, iron 2.8x the starter pick).

![Crafting menu](docs/crafting.png)

| Key | Recipe | Needs |
|---|---|---|
| C+1 | 1 wood -> 4 planks | anywhere |
| C+2 | 1 wood + 2 leaves -> 4 torches | anywhere |
| C+3 | 4 planks -> workbench | anywhere |
| C+4 | 3 stone + 2 planks -> stone pickaxe | near a placed workbench |
| C+5 | 3 iron ore + 2 planks -> iron pickaxe | near a placed workbench |
| C+6 | 2 stone -> 2 bricks | near a placed workbench |
| C+7 | 2 sand -> 2 glass | near a placed workbench |

Place the workbench from your hotbar like any block; it is furniture you
can walk past. Your pickaxe tier is saved with the game.

## What is in v0.15

- Multiplayer phase 2 (closes #22): client net mode. New
  `crates/client` (`undermere-client`) holds everything testable
  without a display: `--connect host:port [--name NAME]` flag/env
  parsing, the TCP join handshake, baseline world generation from
  the welcome seed/dimensions, baseline + per-tick `ChunkDelta`
  application with stale-tick dropping per chunk, authoritative
  own-position tracking, and clean reject/error handling. The
  graphical client is a thin shell over it (poll, send held
  intent, render the authoritative world); single-player is
  unchanged and the core stays deterministic and dependency-free.
  Proven three ways: 6 unit tests (parsing, stale dropping,
  reject/error, absurd-welcome refusal), a two-client socket
  integration test (same world after baseline, dig propagation,
  out-of-reach reject, held movement, full-server refusal), and
  two real windows on one server under a virtual display, where
  a dig in one window appeared in the other. Next slices:
  remote-player sprites, own-movement prediction, inventory
  sync.
- v0.14 added the headless authoritative server; v0.13 the
  multiplayer design and protocol core.

## What is in v0.14

- Multiplayer phase 1 (closes #21): `crates/server` is a headless
  authoritative server. TCP with length-prefixed frames, join
  handshake with protocol-version refusal, chunk subscription
  (radius 3 by default, hard-capped at 49 chunks) streaming baseline
  deltas diffed against the world each client generates locally from
  the seed, a fixed 60 Hz tick stepping every player's body from
  input intent only, server-validated dig (reach, hardness timing,
  pick tier) and place (reach, adjacency, inventory), and per-tick
  `ChunkDelta` broadcast to each changed chunk's subscribers.
  Malformed frames and version mismatches are refused without
  touching the world; input is capped at one applied input per
  player per tick. Bot clients in `crates/server/tests/bot.rs` join,
  dig, place, walk two chunks away and verify delta isolation over
  real sockets. (Graphical client net mode landed in v0.15;
  persistence is phase 4 in docs/MULTIPLAYER.md.)
- v0.13 added the multiplayer design and protocol core; v0.12 pinned
  worldgen/lighting checksums in CI.

## What is in v0.13

- Multiplayer design and protocol core (closes #3): `docs/MULTIPLAYER.md`
  lays out the authoritative-server model (fixed 60 Hz tick, 32x32-tile
  chunk streaming, delta sync, client prediction scope, save
  compatibility, anti-cheat boundary, transport rationale, phased
  roadmap to 100-player worlds), and `undermere_core::net` ships the
  deterministic, zero-dependency half of it: chunk coordinates and
  subscription coverage, versioned binary tile-delta encode/decode, and
  diff/apply helpers the server crate now builds on.
  joining clients will generate the baseline world from the seed locally
  and receive only the differences, so a fresh world joins for about a
  kilobyte of deltas.
- v0.12 pinned worldgen/lighting checksums in CI; v0.11 added arrow-key
  crafting navigation; v0.10 compacted the crafting panel; v0.9
  click-to-craft; v0.8 the crafting menu; v0.7 the benchmark harness;
  v0.6 crafting and pickaxe tiers; v0.4/v0.5 gameplay-fidelity and
  truthful-audit passes.


## Benchmarks

Measured 2026-12-16 on a 2-CPU Linux VM, release build, single thread.
Medians after warmup, fixed seeds, deterministic setup (checksums match
across runs). A normal desktop should be faster.

| Benchmark | Median |
|---|---|
| Worldgen 2400x600 (1.44M tiles, 5 seeds) | ~130 ms |
| Worldgen 4800x1200 (5.76M tiles, 3 seeds) | ~526 ms |
| World state 2400x600 (tiles+walls+water+light) | 5.76 MB |
| Full-world `recompute_light` 2400x600 | 11.0 ms |
| Regional relight 220x150 (what the game runs) | 2.47 ms |
| Game tick, no enemies | 0.10 ms |
| Game tick, 500 enemies alive | 0.16 ms |
| `render_rgb` 1280x720, surface, moving camera | 9.0 ms |
| `render_rgb` 1280x720, underground, moving camera | 6.6 ms |

Reproduce: `cargo run --release -p undermere-core --example bench`

Two honest notes: the full-world light recompute (11.0 ms) is why the
game relights only a region around the player, and the moving-camera
render number is higher than a frozen frame because it defeats sky and
atlas caching, like real play does.

## What was in v0.3

- Visual QA pass: software render at 1280x720 went from ~273ms to ~6ms
  per frame (virtual-resolution rendering, tile atlas cache, cached
  parallax sky), so the client holds 60fps on CPU alone
- Water as one body with a depth gradient, near-black unlit caves with
  warm torch pools, ellipse-cluster tree canopies, surface decor
  (grass tufts, flowers, pebbles), outlined enemy sprites with real
  silhouettes, gradient parallax hills with pine treelines
- Placeable background walls (Shift + right mouse) so house interiors
  show wall, not hills; walls auto-fill underground and save with the
  world

## What was in v0.2

- Full visual fidelity pass: 16x16 virtual-pixel tiles with procedural
  per-pixel textures (grass fringe, dirt clumps, stone cracks, bark grain,
  ore sparkle), autotile edge outlines and rounded corners, parallax sky
  with sun/moon, clouds and hill layers, smooth bilinear lighting,
  translucent animated water, animated character/enemy sprites, particles,
  hearts + hotbar HUD. All art is original and generated in code.

![Undermere screenshot](docs/screenshot.png)

## What was in v0.1

- Procedural worldgen: hills, trees, lakes, cave tunnels and caverns, copper
  and iron veins, glowcrystal clusters deep underground, deepstone layer
- Dig and place any block, hardness-based mining, item drops that magnet to you
- Flood-fill lighting with torches, glowcrystal, and a full day/night cycle
- Cellular water that flows, pools, and levels out
- Three original enemies (mireling, cavebat, brambleboar) with distinct AI,
  contact damage, knockback, and respawn
- Inventory hotbar, health, world save/load
- Deterministic sim core with zero rendering dependencies, fully unit tested
- Headless demo renderer: the GIF above is real gameplay frames rendered by
  the core, no GPU involved

## Architecture

```
crates/core   deterministic simulation: worldgen, tiles, physics, liquids,
              lighting, enemies, inventory, save/load, software renderer,
              multiplayer protocol primitives (net: chunks + tile deltas)
crates/game   window + input client over the core (single-player
              and net mode shell)
crates/client net client logic: connect, baseline, apply deltas
              (phase 2), testable without a display
crates/server headless authoritative multiplayer server (phase 1)
```

The core has no I/O and no rendering dependencies, so AI contributors and CI
can verify every system headlessly. Run the tests:

```sh
cargo test -p undermere-core
cargo test -p undermere-server   # bot clients over real sockets
cargo test -p undermere-client   # two net clients, dig propagation
cargo run --release -p undermere-server -- --port 7777 --seed 7
cargo run --release -p undermere -- --connect 127.0.0.1:7777 --name ada
cargo run --release -p undermere-core --example bench
cargo run -p undermere-core --example demo_frames -- frames
```

## Roadmap

- Multiplayer: design + protocol core v0.13, headless server v0.14,
  client net mode v0.15 (docs/MULTIPLAYER.md); next is remote
  players + prediction + inventory sync, then 100-player worlds
- Mod API: data-driven tiles/items/enemies plus scripting
- Crafting tiers, tools and armor, bosses, biomes, weather
- Larger world sizes (4800x1200 already generates in ~0.53s; see Benchmarks)
- GPU renderer with dynamic lighting

## Contributing

Issues and PRs welcome. Good first issues are labeled. Please keep the sim
core deterministic and add a test for any new system.

## License

MIT OR Apache-2.0, at your option. All code, art, names, and content in this
repository are original work created for Undermere.

Undermere is an original game inspired by the 2D sandbox genre. It is not
affiliated with, endorsed by, or associated with Re-Logic or Terraria, and it
contains no assets, code, or content from any other game.
