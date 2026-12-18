# Changelog

## 0.15.0 - 2026-12-17
- Multiplayer phase 2: client net mode (closes #22). New
  `crates/client` (`undermere-client`) owns the testable half:
  `--connect host:port [--name NAME]` flags with
  `UNDERMERE_CONNECT`/`UNDERMERE_NAME` env fallbacks (unknown
  flags are an error, never silent single-player), the TCP join
  handshake reusing the server crate's protocol helpers, baseline
  world generation from the welcome seed/dimensions (absurd
  dimensions/spawn refused instead of generating unbounded
  worlds), baseline and per-tick ChunkDelta application via
  `net::apply_delta_to_world` with stale ticks dropped per chunk
  (equal ticks apply, so resubscribe baselines are safe),
  authoritative own-position tracking (velocity derived from
  consecutive positions for the walk cycle; display state only),
  regional relight on tile change and as the server tick
  advances, and reject/error frames surfaced as events instead
  of panics. A refused join returns the server's message as the
  connect error.
- The graphical client gains a net mode shell over that crate:
  poll each frame, send held move/dig/place intent (place uses
  the selected hotbar tile), render the authoritative world with
  the existing core renderer, flash reject reasons in the window
  title, print server errors and exit cleanly. Single-player is
  unchanged; the core stays deterministic and zero-dependency.
  Not yet: remote-player sprites (server sends no other players
  yet), own-movement prediction, inventory/health sync (hotbar
  is the local starting mirror), wall/attack/craft intents (no
  wire form yet).
- Evidence: 6 new client unit tests (flag/env parsing, intent
  conversion, baseline + stale dropping, position/reject/error
  handling, absurd welcome + invalid delta refusal, frame
  draining) and 2 socket integration tests (two clients end up
  with identical tiles/walls after baseline, a held dig by one
  clears the cell in the other, out-of-reach dig is rejected
  with its reason code, held movement moves the authoritative
  position, a full server refuses the second join cleanly).
  Also verified with two real graphical windows on one server
  under a virtual display: both rendered the same world and a
  dig in one appeared in the other
  (docs/multiplayer-two-clients.png). CI now runs the client
  tests too. 45 core + 3 server tests unchanged and green.

## 0.14.0 - 2026-12-17
- Multiplayer phase 1: headless server crate (closes #21).
  `crates/server` (`undermere-server`) owns the one true world plus
  per-player Body + inventory and speaks TCP with length-prefixed
  frames, standard library only; the core stays zero-dependency.
  Join handshake checks protocol version (clean refusal with a
  message on mismatch) and replies with seed, dimensions, spawn and
  view radius so clients generate the baseline world locally, then
  streams one baseline ChunkDelta per subscribed chunk diffed
  against that baseline (empty, 23 bytes, for untouched chunks).
  Subscription follows the server-side player position via
  net::chunks_in_radius, default radius 3, hard-capped at 49 chunks
  whatever the config asks; newly entered chunks stream as the
  player moves.
- Fixed 60 Hz simulation tick (wall-clock rate configurable for
  tests, simulated step never changes). Clients send input intent
  only; the latest input is held intent applied at most once per
  tick. Movement uses the single-player constants and Body physics.
  Digging enforces reach, swing timing, tile hardness and pick
  tier server-side and pays the tile into the digger's inventory
  (drop entities are phase 3); placing enforces reach, adjacency,
  no-overlap and server-side inventory. Refused intents get a
  reason-coded reject frame. Water and sand step regionally around
  players. Per tick, changed chunks are diffed once and the delta
  fanned out to that chunk's subscribers; each client also gets
  its authoritative position every tick.
- Trust boundary: frame size cap, name length cap, max players,
  bounded reads per tick, slow-consumer output cap. Malformed
  frames drop the connection without changing the world.
- Run it: cargo run --release -p undermere-server -- --port 7777
  --seed 7 (also --width/--height/--radius/--max-players).
- 3 bot integration tests over real sockets (join + baseline
  deltas + out-of-reach refusal + dig delta + inventory-validated
  place; same-chunk vs two-chunks-away delta isolation;
  malformed frames and version mismatch refused, server unharmed)
  plus the 45 core tests. CI now runs the server tests too.

## 0.13.0 - 2026-12-17
- Multiplayer design and protocol core (closes #3): new
  `docs/MULTIPLAYER.md` designs the authoritative-server model grounded
  in the actual core: fixed 60 Hz tick (the rate DAY_LENGTH_TICKS
  already assumes), 32x32-tile chunks (default world is 75x19), radius-3
  subscription covering 224x224 tiles, delta sync, client prediction
  limited to own movement and optimistic dig/place, UNDM2/UNDG1 save
  compatibility with a planned UNDS1 server container, an anti-cheat
  boundary where clients send only Input intent, TCP-first transport
  rationale with QUIC as the measured-later option, and a phased roadmap
  to 100-player worlds. Joining clients generate the baseline world from
  the seed locally (worldgen is deterministic) and receive only deltas,
  so an untouched chunk costs 23 bytes on the wire.
- New `undermere_core::net` module, zero dependencies, no sockets:
  ChunkCoord mapping, chunks_in_radius subscription coverage clamped to
  the world grid, CellState/extract_chunk snapshots, and ChunkDelta
  diff/encode/decode/apply with a versioned UNDP wire format (5 bytes
  per changed cell; a one-tile dig is 28 bytes before framing).
  Decoding and applying validate everything before writing, so malformed
  or out-of-bounds deltas are rejected whole, never panics or partial
  writes. Light is not synced; clients relight regionally as in
  single-player.
- 45 core tests (8 new: wire roundtrip, empty delta, malformed-byte
  rejection, chunk coordinate mapping, radius coverage at centre, edges
  and corners, diff-then-apply reproducing the target buffer,
  out-of-bounds apply rejection without partial writes, world apply
  with edge-padding rejection).

## 0.12.0 - 2026-12-17
- Pinned bench checksums in CI (closes #16): `World::checksum()` in
  the core is now the single checksum definition (FNV-1a over
  dimensions, seed, tiles, walls, water and light in cell order),
  replacing the bench example's sampled solid-count-plus-light
  formula, which could miss changes between sampled cells. The
  bench prints the same value CI checks.
- New core test pins exact checksums for the default 2400x600 world
  on seed 7 as generated (5,971,547,061,282,866,151) and after a
  full relight at sky 9 (937,517,181,399,992,344), plus a
  single-cell sensitivity check. A silent worldgen or lighting
  change now fails CI; an intentional one updates the pinned
  numbers in the same change, which is the review signal. No
  gameplay, worldgen or lighting behaviour changed.
- 37 core tests (1 new).

## 0.11.0 - 2026-12-17
- Arrow-key crafting navigation (closes #19): Up/Down move a
  keyboard selection through the crafting menu, wrapping at both
  ends, and Enter crafts the selected row under the same
  craftability rules as clicks and number keys (uncraftable rows do
  nothing). Selection state (craft_selected) lives in the core next
  to craft_hover but is distinct from it: the mouse hover is a blue
  fill, the keyboard selection is a gold outline with a left bar, so
  both can be visible at once without confusion. Closing the menu
  resets selection and hover, so reopening starts at the top row.
  Input gains craft_move/craft_confirm; navigation and Enter are
  ignored while the menu is closed. Header hint now reads UP/DN
  ENTER. Number keys, hold-C and click-to-craft are unchanged.
- 36 core tests (1 new: closed-menu no-op, wrap both ends,
  Enter-craft respecting craftability, selection independent of
  hover and visible in the rendered frame, reset on close).

## 0.10.0 - 2026-12-17
- Crafting panel polish (closes #18): panel shrinks from 470 to 352
  virtual pixels, about 34% of the 1024px virtual frame width (was
  46%), enforced by a compile-time assertion. Rows now lead with a
  16x16 result icon drawn from the same procedural tile texture the
  world uses (pickaxe icon for tool recipes), ingredients are icons
  with have/need counts in a fixed column instead of tile names, and
  workbench state is a green check or red X next to BENCH so it reads
  at a glance. Drop shadow, lighter border, hover row gets a top
  edge highlight. Hit-tests share the same geometry constants, so
  click-to-craft is unchanged.
- QA scene 07-crafting-menu re-rendered and inspected; docs/crafting.png
  refreshed. 35 core tests (1 new: icon texture variety in the result
  column, red X without a workbench, green check with one).

## 0.9.0 - 2026-12-16
- Click-to-craft (closes #17): crafting-menu rows are mouse targets.
  Hover highlights the row under the cursor, a click crafts it only
  when craftable (same can_craft rules as number keys), and clicks on
  the panel no longer dig or attack through it.
- Panel geometry (origin, width, row height, header height) moved to
  core constants (CRAFT_PANEL_X/Y/W, CRAFT_ROW_H, CRAFT_HEADER_H) with
  craft_row_at/craft_panel_contains hit-tests in virtual pixels; the
  renderer and the client share them, so they cannot drift apart.
  Hover is UI-only state, never saved.
- 34 core tests (1 new: every row hit-maps to its recipe, header/
  footer/outside miss, click-craft respects craftability, hover
  changes the rendered frame).

## 0.8.0 - 2026-12-16
- Crafting menu UI (closes #10): Tab toggles an overlay listing every
  recipe with live have/need ingredient counts (green covered, red
  missing), craftable rows highlighted, workbench proximity shown as
  BENCH in green/red, owned pickaxe tiers greyed as OWNED. Number keys
  craft while the menu is open; hold-C + number still works any time.
- Core support: Game::recipe_status(index) exposes ingredients,
  missing-workbench and tool-owned state, with craftable guaranteed to
  agree with can_craft; Input.toggle_craft_menu drives visibility;
  menu state is UI-only and never saved.
- Renderer gains a tiny original 3x5 bitmap font (A-Z + punctuation,
  digits reuse the existing glyphs) so HUD panels can label things;
  the panel draws through render_rgb, so game, demo and tests agree.
- QA scene 07-crafting-menu added; docs/crafting.png in the README.
- 33 core tests (2 new: recipe status have/need/blockers/owned and
  can_craft agreement, menu toggle + panel render + glyph coverage).

## 0.7.0 - 2026-12-16
- Benchmark harness (closes #2): `crates/core/examples/bench.rs` prints
  reproducible medians (warmup + repeats, fixed seeds, checksums so the
  work cannot be optimized away and setup regressions show up).
  Measured on a 2-CPU Linux VM, release, single thread: worldgen
  2400x600 ~130ms (5 seeds), worldgen 4800x1200 ~526ms (3 seeds, 4x the
  tiles), world state 5.76MB, full recompute_light 11.0ms, regional
  relight 2.47ms, game tick 0.10ms idle and 0.16ms with 500 enemies
  alive, render_rgb 1280x720 with a moving camera 9.0ms surface /
  6.6ms underground. Numbers published in the README.
- README refreshed: stale v0.3 headline replaced with v0.7 contents and
  the benchmark table.

## 0.6.0 - 2026-12-16
- Crafting v1 (closes #1): recipes as data in the core (RECIPES table),
  Input.craft action, all-or-nothing ingredient consumption, overflow
  drops at the player's feet instead of vanishing.
- New workbench tile (placeable furniture, procedural table sprite);
  stone/iron/brick/glass recipes require standing near one.
- Pickaxe tiers: starter, stone (1.8x dig power), iron (2.8x), crafted
  at the workbench, never downgraded, persisted in saves (old saves
  without the tier byte still load).
- Client: hold C + 1-7 crafts. 31 core tests (4 new crafting tests,
  including measured swings-to-break per tier).

## 0.5.0 - 2026-12-16
- Truthful audit pass (see GAMEPLAY_QA.md / QA.md run 3, measured with the
  new `audit_probe` example, prior claims re-measured not trusted).
- Movement: jump measured 5.60 tiles (claimed ~5.8), now 5.95. Reach now
  actually covers a straight-line 5 tiles. Trees are walk-through, not
  walls. Swim shore-exit leap + step-up while swimming.
- Bugs: swing timer no longer resets on target change (dirt broke in
  1 frame), wall removal rate-limited, far-aim attacks swing, torch
  places at feet, sand no longer deletes torches, walls cannot be placed
  inside solid tiles, placing displaces water, contact knockback at zero
  offset, drop magnet samples the whole path, enemy spawns need ground.
- Water levels flat (was a permanent staircase), day cycle is 24 min
  (15 day + 9 night, was 8), night surface sky light 1 (was 4),
  inventory 50 slots (was 10, old saves still load).
- Perf: regional lighting/water/sand around the player. Full-world light
  recompute was an 11ms hitch on every dig; game step 1.26 -> 0.57ms,
  10 dig steps 14.3 -> 1.4ms, render ~6.7ms moving camera at 1280x720.
- Visuals: minimap (lit underground only), ambient falling leaves and
  cave dust, smaller hotbar, non-overlapping hearts, gentler subsurface
  darkening, ragged canopy silhouettes connected to trunks.
- Client: real frame dt, camera-before-aim (no 1-frame aim lag), scroll
  wheel hotbar.
## 0.4.0 - 2026-12-16
- Gameplay fidelity pass (see GAMEPLAY_QA.md): 22 bugs fixed. Run 11
  tiles/s with acceleration/friction, ~5.8-tile variable jump with coyote
  + input buffer, 1-tile auto step-up, substepped physics (no tunneling),
  swimming + breath/drowning, swing-synced mining at reach 5, rate-limited
  placing that needs an adjacent tile, aim-arc combat with persistent
  knockback, AABB contact damage with i-frames, fall damage past 25 tiles,
  sand gravity, safe respawn, enemy despawn/caps, inventory 999-cap split
  and no item deletion on full inventory, full-game UNDG1 save (player,
  inventory, hp, tick), smooth camera with lookahead and hurt shake.

## 0.3.0 - 2026-12-16
- Visual QA fixes (issues #4-#9): render perf 273ms -> ~6.3ms/frame at
  1280x720 (virtual-resolution render + nearest upscale, persistent tile
  atlas cache, cached parallax sky image, integer shade LUTs).
- Water reads as one body: surface line only on the top row, continuous
  depth gradient, meniscus, sparse bubbles.
- Underground: large-scale wall noise with no grid, near-black unlit
  caves, torch radius +4 tiles with warm falloff and glow halos.
- Trees: ellipse-cluster canopies with shaded undersides, desaturated
  leaves, surface decor scatter (tufts, flowers, pebbles).
- Sprites: dark outlines, boar legs/hooves/snout/ear/tail, bat wingspan
  over 1.6 tiles, slime squash 0.75-1.15.
- Placeable background-wall layer (Shift + right mouse), auto-filled
  underground, saved in UNDM2 world format (UNDM1 still loads).
- Parallax hills: vertical gradients, pine treelines on both layers,
  far layer desaturated toward sky.

## 0.2.0 - 2026-12-16
- Visual fidelity pass: procedural 16x16 tile textures with autotile edges,
  parallax background (sky gradient, sun/moon, stars, clouds, hills),
  underground background walls, smooth bilinear lighting with day/night
  grading, translucent animated water, animated player/enemy sprites with
  walk and swing cycles, torch embers, dig debris, fireflies, hearts and
  hotbar HUD in the core renderer. Rounded tree canopies.

## 0.1.0 - 2026-12-16
- First playable vertical slice: procedural worldgen (hills, forests, lakes,
  caves, ores, glowcrystal), dig/place, flood-fill lighting, day/night cycle,
  cellular water, three enemies with combat, inventory hotbar, save/load.
- Deterministic headless sim core (`undermere-core`) with unit tests and a
  software renderer used for the demo GIF.
- Desktop client (`undermere`) with keyboard/mouse controls and HUD.
