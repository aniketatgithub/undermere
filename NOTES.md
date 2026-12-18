# Undermere build notes

Repo: https://github.com/aniketatgithub/undermere (public, v0.1.0 released 2026-12-16)
Local: ~/workspace/games/undermere
Name: Undermere (checked GitHub 2026-12-16: no repos with that name; original).
Clean room: original name/art/names (mireling, cavebat, brambleboar, glowcrystal,
deepstone), mechanics genre-inspired only, README disclaimer, no Terraria assets.

## Architecture
- crates/core (undermere-core): deterministic headless sim, zero deps.
  Worldgen (fbm hills, cellular-ish cave tunnels + caverns, ore veins, trees,
  lakes), tiles, AABB physics, flood-fill lighting, cellular water, enemies,
  inventory, save/load (UNDM1 binary), software renderer render_rgb.
- crates/game (undermere): minifb window client. macroquad was rejected:
  its fontdue dep does not compile on the VM's Rust 1.85 toolchain.
  Client draws via core render_rgb so game == demo == tests visually.
- Demo GIF: crates/core/examples/demo_frames.rs scripted session -> PPM ->
  PIL -> docs/demo.gif (245 frames, every 2nd used).

## Toolchain
- Rust at ~/workspace/.rustup + ~/workspace/.cargo, default 1.85.0
  (stable 1.100 cargo component is broken on this VM). Export:
  RUSTUP_HOME=~/workspace/.rustup CARGO_HOME=~/workspace/.cargo
  PATH=~/workspace/.cargo/bin:$PATH
- CI uses dtolnay stable; newer clippy lints may appear, allow or fix.

## Run
cargo run --release -p undermere [-- seed]
cargo test -p undermere-core   (11 tests)
cargo run -p undermere-core --example demo_frames -- /tmp/frames

## State at v0.1.0
World 2400x600 default. Dig/place, torches, day/night, water, 3 enemies,
combat, drops, hotbar, save/load F5/F9. CI green (fmt, clippy -D warnings,
core tests, client check). Starter issues #1 crafting, #2 benchmarks,
#3 multiplayer design.

## Next queue
1. Crafting + tool tiers (issue #1), workbench, pickaxe power in dig.
3. Multiplayer v1: authoritative server crate, chunk streaming, delta sync,
   50-bot dig GIF. Design first (issue #3).
4. Mod API: TOML data-driven tiles/items/enemies + Rhai behaviors, example mod.
5. Content: biomes (desert/snow/corruption-analog original), boss, armor,
   accessories, NPCs, weather, background walls, furniture.
6. GPU renderer (wgpu) once sim is deeper; keep software path for tests.
7. Distribution: X dev GIFs, itch.io, awesome-rust/gamedev lists, Discord.

## v0.2.0 visual fidelity pass (2026-12-16)
Renderer rewritten in crates/core render_rgb: 16 virtual px/tile, procedural
per-pixel tile textures (grass fringe, dirt clumps, stone cracks, bark,
plank boards/nails, brick mortar, glass shine, ore sparkle, glowcrystal
pulse, animated torch flame), autotile dark outlines + rounded corners +
ragged leaves, parallax sky (gradient, sun/moon, stars, 2 cloud layers,
2 hill layers with pine silhouettes), underground background walls,
bilinear smooth lighting + day/night grading + warm underground tint,
translucent water with animated surface line/bubbles, player sprite
2 tiles tall with walk cycle + pickaxe swing + dig debris, enemy sprites
(slime squash, bat wing flap, boar trot/tusk), torch embers, fireflies,
hearts + hotbar HUD (counts, slot numbers) in core renderer; client
overlay removed. View 64x36 tiles at 20px. Rounded tree canopies.
Demo GIF 640x366 5.7MB + docs/screenshot.png in README. CI green,
11 tests, clippy clean. Remaining gap vs reference: hand-authored sprite
detail (ours procedural), background wall variety/biomes, furniture/NPCs,
waterfall/lava, armor/accessory visuals, minimap.

## v0.3.0 visual QA fixes (2026-12-16, issues #4-#9)
Render perf 273ms -> ~6.3ms/frame at 1280x720 (qa perf loop): virtual-res
render + nearest upscale, persistent thread-local tile/wall atlas
(tile/mask/variant/anim bucket, FastHasher), cached parallax sky image
(quantized cam half-tile + tick/15 bucket, skipped underground), bg
skipped under opaque tiles, integer shade/wall LUTs with warm tint,
combined cloud alpha grid+image, row-span vellipse, duplicate-row
upscale. First-frame warmup 9-16ms.
Water one-body gradient/surface-line/meniscus/bubbles; underground wall
noise 24-48px, 45% cap, light floor 0.06, torch emission 18 (+4 tiles)
+ glow halos; ellipse-cluster canopies, decor scatter; sprite outlines,
boar/bat/slime silhouettes; hill gradients + pines both layers;
placeable Wall layer (Shift+RMB, auto underground, UNDM2 save, UNDM1
loads). 13 tests, clippy/fmt clean. QA.md run 2 appended, docs/qa PNGs
refreshed, demo GIF 5.2MB/82f, screenshot refreshed.
Next: canopy edge softening, HUD slot size/minimap, subsurface light
decay, particles, then crafting (#1) / benchmarks (#2).

## v0.4.0 gameplay fidelity (2026-12-16)
22 bugs fixed, see GAMEPLAY_QA.md. Run 11 t/s accel/friction, jump ~5.8
tiles variable+coyote+buffer, step-up, substep physics, swim/breath,
swing mining reach 5, aim-arc combat, fall damage, sand gravity, UNDG1
full save, smooth camera. 25 core tests, CI green, release v0.4.0.

## v0.5.0 truthful audit (2026-12-16)
Re-measured everything with examples/audit_probe.rs; prior claims had
errors (jump 5.60 not 5.8, reach failed at 5 tiles, render 6.3ms was
cached-scene, day 8min not 24, water staircase, trees solid, torch at
feet blocked, far-aim whiff, sand deleted torches, 11ms light hitch).
All fixed; regional light/water/sand; minimap; 27 tests. Visual overall
honest 63/100 (run1 55). Gaps: crafting, mana, NPCs, biomes, boss,
multiplayer, mod API, minimap explored persistence.

## v0.7.0 benchmarks (2026-12-16, closes #2)
crates/core/examples/bench.rs: warmup+median+checksums, fixed seeds.
2-CPU VM release: worldgen 2400x600 ~130ms (5 seeds), 4800x1200 ~526ms
(3 seeds), state 5.76MB, full light 11.0ms, regional 2.47ms, tick
0.10ms idle / 0.16ms 500 enemies, render 1280x720 moving cam 9.0ms
surface / 6.6ms underground. README table + v0.7 headline (was stale
v0.3). Checksums identical across 3 runs.
Next queue: multiplayer design (#3), mod API, biomes, crafting UI (#10).

## v0.6.0 crafting (2026-12-16, closes #1)
RECIPES table in core: planks/torches/workbench anywhere; stone pick
(1.8x dig), iron pick (2.8x), bricks, glass near placed Workbench tile
(16, walk-through furniture, table sprite). Input.craft, client hold
C+1-7. All-or-nothing, overflow drops, pick tier in save (trailing
byte, old saves load). 31 tests, clippy/fmt clean.
Next queue: benchmarks (#2), multiplayer design (#3), mod API, biomes.

## v0.8.0 crafting menu (2026-12-16 evening, closes #10)
Tab overlay in render_rgb: recipes with have/need (green/red),
craftable highlight, BENCH proximity, OWNED tiers greyed; number
keys craft while open, hold-C unchanged. Core: recipe_status()
(craftable == can_craft by construction), Input.toggle_craft_menu,
original 3x5 bitmap font + draw_text. QA scene 07-crafting-menu,
docs/crafting.png. 33 core tests, clippy/fmt clean, CI green,
release v0.8.0. New issue #17 click-to-craft. Open: #3 multiplayer
design, #11-15 visual-qa, #16 bench CI smoke, #17.
Next queue: multiplayer design (#3), visual-qa #11 trees, mod API.

## v0.9.0 click-to-craft (2026-12-16 night, closes #17)
Panel geometry in core constants (CRAFT_PANEL_*/CRAFT_ROW_H/
CRAFT_HEADER_H), craft_row_at/craft_panel_contains virtual-px
hit-tests shared by renderer + client (window coords x16/PX), hover
highlight (craft_hover UI state), click crafts only when craftable,
panel clicks suppress dig/attack. 34 core tests, clippy/fmt clean.
Open: #3 multiplayer design, #11-15 visual-qa, #16 bench CI, #18
crafting panel width/icons. Next: multiplayer design (#3) or
visual-qa #11 trees / #18 panel polish.

## v0.10.0 crafting panel polish (2026-12-17, closes #18)
Panel 470->352 virtual px (~34% of 1024 frame, compile-time assert
<=35%). Result icons from tile_pixel textures (pick icon for tools),
ingredient icons + have/need fixed column, bench green check / red
X, drop shadow, lighter border, hover top edge. QA scene 07
re-rendered + eyeballed, docs/crafting.png refreshed. 35 tests.
Open: #3 multiplayer design, #11-15 visual-qa, #16 bench CI,
#19 arrow-key craft navigation. Next: multiplayer design (#3)
or #19/#11.

## v0.11.0 arrow-key craft navigation (2026-12-17, closes #19)
craft_selected in core (distinct from craft_hover): Input.craft_move
(-1/+1, wraps via rem_euclid) + craft_confirm (Enter crafts selected,
same can_craft rules), ignored closed, reset+hover cleared on close.
Gold outline/left bar vs blue hover fill; header UP/DN ENTER. Client
Up/Down with key repeat, Enter no-repeat. 36 core tests.
Open: #3 multiplayer design, #11-15 visual-qa, #16 bench CI.
Next: multiplayer design (#3) or visual-qa #11 trees.

## v0.12.0 pinned checksums (2026-12-17, closes #16)
World::checksum() FNV-1a over dims/seed/tiles/walls/water/light,
shared by bench (replaces sampled formula) and CI test pinning
seed7 2400x600 generated 5971547061282866151 + relit sky9
937517181399992344 + single-cell sensitivity. 37 core tests.
Open: #3 multiplayer design, #11-15 visual-qa.
Next: multiplayer design (#3) or visual-qa #11 trees.

## v0.13.0 multiplayer design + protocol core (2026-12-17, closes #3)
docs/MULTIPLAYER.md: authoritative server, fixed 60Hz tick, 32x32 chunks
(2400x600 = 75x19), radius-3 subscription (224x224 tiles), delta sync,
prediction = own movement + optimistic dig/place only, UNDM2 world
unchanged + planned UNDS1 server container, Input-only trust boundary,
TCP-first transport (QUIC later if HoL blocking measured), phased roadmap
to 100 bots. Key trick: deterministic worldgen means join = seed +
diff vs generated baseline; untouched chunk = 23-byte empty delta.
crates/core/src/net.rs (zero dep, no sockets): ChunkCoord,
chunks_in_radius clamped, CellState/extract_chunk, ChunkDelta
diff/encode/decode/apply, UNDP v1 wire format 5B/cell, strict decode +
validate-before-write apply (NetError, no panics/partial writes), light
never synced. 45 core tests (8 new), clippy/fmt clean.
Next: phase 1 headless server crate skeleton (follow-up issue), or
visual-qa #11 trees.

## v0.14.0 headless server (2026-12-17, closes #21)
crates/server (undermere-server, std-only, core untouched): TCP
length-prefixed frames, join handshake w/ version refusal,
welcome seed/dims/spawn/radius, baseline deltas per subscribed
chunk (radius 3 default, hard cap 49), fixed 60Hz sim tick
(wall rate configurable for tests), held input applied <=1/tick,
movement from intent w/ core constants+Body, dig reach/swing/
hardness/pick validated (tile straight to inventory, drops are
phase 3), place reach/adjacency/overlap/inventory validated,
reason-coded rejects, water/sand regional around players,
per-tick chunk diff fan-out to subscribers, own-position frame
each tick. Caps: frame 64KiB, name 32, max players, bounded
reads, 4MiB slow-consumer out buffer. 3 bot socket tests
(join/dig/place, same-chunk vs distant isolation, malformed +
version refusal). CI runs server tests. Run: cargo run
--release -p undermere-server -- --port 7777 --seed 7.
Open: #11-15 visual-qa. Next: client net mode (phase 2) or
visual-qa #11 trees. NOTE: check open PRs/claims before
shipping queue items (duskswarm lesson this run).

## v0.15.0 client net mode (2026-12-17, closes #22)
crates/client (undermere-client, deps core+server protocol
helpers): ConnectOptions --connect/--name + UNDERMERE_CONNECT/
UNDERMERE_NAME env, unknown flags error; NetClient connect blocks
for welcome (error frame = clean connect error w/ server msg),
generates baseline Game from seed/dims (caps 8192 dim / 16M cells,
spawn validated), nonblocking poll applies deltas via
apply_delta_to_world dropping stale tick per chunk (equal
applies), position authoritative (velocity derived for walk
anim), relight on change + every 30 ticks, reject/error events,
held-intent send w/ bounded out buffer. ClientState socket-free
for unit tests. Game main: run_net shell (poll, hotbar local,
send move/dig/place-selected, render authoritative, reject
flash in title, error print+exit); SP path untouched except arg
dispatch. Not synced: remote players, inventory/hp (hotbar =
starting mirror), wall/attack/craft intent, prediction.
Evidence: 6 unit + 2 socket integration tests (two clients same
tiles/walls, dig propagates A->B, reject code, movement, full
server refusal); Xvfb two real windows same world + synthetic
dig in one appeared in other (docs/multiplayer-two-clients.png);
bad address exits 1 with message. CI adds client tests.
45 core + 3 server + 8 client tests, clippy/fmt clean.
Next: remote players + prediction + inventory sync (#23),
or visual-qa #11 trees.
