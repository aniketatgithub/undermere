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

| Input | Action |
|---|---|
| A / D or arrows | Move |
| Space / W | Jump |
| Left mouse | Dig block / attack |
| Right mouse | Place selected block |
| Shift + right mouse | Place background wall |
| 1-0 | Hotbar slot |
| F5 / F9 | Save / load world |

## What is in v0.3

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
              lighting, enemies, inventory, save/load, software renderer
crates/game   window + input client over the core
```

The core has no I/O and no rendering dependencies, so AI contributors and CI
can verify every system headlessly. Run the tests:

```sh
cargo test -p undermere-core
cargo run -p undermere-core --example demo_frames -- frames
```

## Roadmap

- Multiplayer: authoritative server, chunk streaming, 100-player worlds
- Mod API: data-driven tiles/items/enemies plus scripting
- Crafting tiers, tools and armor, bosses, biomes, weather
- 10x world sizes with published benchmarks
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
