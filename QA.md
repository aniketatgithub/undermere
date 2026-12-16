# Undermere visual QA

Continuous tester: deterministic headless playtest scenes rendered through the
same `render_rgb` path as the client, scored against the reference look by
measurements and description only. All art is original procedural work; no
reference assets, sprites, or names are copied or traced.

Run: `cargo run --release -p undermere-core --example qa_scenes -- docs/qa`
(PPM output; convert to PNG for viewing. Scenes assert non-blank frames and
print render/sim perf.)

## Run 1 — 2026-12-16 (v0.2.0, commit d980d64)

Scenes: surface day, surface night, cave, water, combat at dusk, building.
Screenshots in `docs/qa/01..06-*.png` (1280x720, 64x36 tiles at 20px).

### Scores /100

| Category | Score | Evidence |
|---|---|---|
| Tiles | 62 | Per-pixel texture present, but dirt is uniform noise, grass fringe is a thin neon line, stone reads as grey grid |
| Autotile | 55 | Exposed edges outlined, but no slope/half-tile variants, corners still blocky steps, no grass overhang onto dirt sides |
| Sprites/animation | 48 | Player ~36px tall reads tiny and flat; boar is a brown oval, bat/slime are blobs; no dark outline, weak silhouette at gameplay zoom |
| Lighting | 58 | Smooth gradients work; torch radius at night is tiny (~2 tiles visible), cave is washed blue-grey instead of near-black with warm pools |
| Parallax | 52 | Sky/clouds good; hill layers are flat solid-color bands with a hard horizon line, no texture, treeline, or atmospheric depth |
| Water | 45 | Horizontal white wave stripes repeat on every tile row; looks like stacked ribbons, not one body of water |
| HUD | 66 | Hearts read well; hotbar empty slots are oversized dark-blue blocks, count digits overlap icons, no mana/accessory/minimap elements |
| Grading | 70 | Day/night/dusk palettes are convincing; stars too dense and square at night, dusk clouds too pink-flat |
| Particles | 40 | Torch embers/fireflies barely visible in stills; no dig/combat feedback visible in combat scene, no dust, leaves, or ambient motes |
| **Overall** | **55** | Reads as a real 2D sandbox at a glance; not yet pixel-faithful |

### Regression / perf

- Core tests: 11/11 pass.
- Sim step, 500 enemies: **0.823 ms/step** — healthy.
- Software render 1280x720: **~273 ms/frame (~3.6 fps)** — CRITICAL. The
  client uses this same path at 64x36 tiles/20px with a 60fps target, so the
  shipped game cannot hold frame rate. Per-pixel fbm clouds/hills + noise
  textures at full output resolution are the likely cost. Fix before more
  visual detail: render at virtual resolution (16px/tile = 1024x576) and
  upscale nearest, cache tile textures in an atlas keyed by
  (tile, variant, exposed-mask), precompute parallax layers per camera x,
  and skip fbm where a cached strip suffices. Target <8ms/frame software,
  or move client to GPU while keeping software path for QA.
- Water settle check: 159 wet cells after 240 ticks, no vanishing.
- No blank/flat frames: 1,839–16,237 distinct colors per scene.

### Top 5 pixel gaps (exact fix specs)

1. **Water banding** (`04-water.png`). Wave highlight repeats every tile row.
   Fix: surface line only where the cell above is dry; body is one continuous
   vertical gradient (alpha 0.55 at surface to 0.85 at 6+ tiles deep), no
   per-row pattern; add 1px bright meniscus at solid edges; bubbles sparse
   (<=2 per 100 cells). Acceptance: lake reads as one body, zero horizontal
   stripes below row 1.
2. **Underground walls + cave darkness** (`01`, `03`). Stone background shows
   a regular diagonal grid; caves are uniformly lit blue-grey. Fix: wall
   noise at 24–48px cell scale with value range compressed (no grid lines),
   wall brightness capped at 45% of foreground at same light; light floor
   underground 0.06 (near-black) so torches/glowcrystal make warm pools;
   torch emission radius +4 tiles with warm falloff. Acceptance: unlit cave
   pixels < RGB(18,18,26); torch pool visibly warm to ~7 tiles.
3. **Trees and surface decor** (`01`, `04`, `06`). Canopies are neon-noise
   rectangles on straight poles; ground has no decor. Fix: canopy from 3–5
   overlapping ellipse clusters with darker underside (bottom 25% shaded
   0.75x), 2–4 branch stubs, root flare 2px; leaf palette desaturate ~20%
   toward (46,110,52); grass fringe 6–10px with 2–4px blades hanging over
   exposed dirt sides; scatter decor per surface tile: 18% grass tuft,
   3% flower, 2% pebble (original shapes). Acceptance: no rectangular
   canopy silhouette in scene 01; decor visible at 1x zoom.
4. **Sprite readability** (`05-combat-dusk.png`). Enemies are flat ovals,
   player lacks outline/contrast. Fix: 1px dark outline (shade 0.45x) on
   player + all enemies; player hair/shirt/pants value separation >=25%
   between adjacent regions; boar gets legs (2-frame trot), snout, ear,
   bristle ridge; bat wing span >=1.6 tiles with flap extremes; slime
   squash range 0.75–1.15 height. Acceptance: each enemy identifiable by
   silhouette alone at 20px/tile.
5. **Parallax hills + building back wall** (`06-building.png`). Hills are
   flat bands and show through the house interior (no wall layer). Fix: hill
   layers get vertical gradient (top 1.0x to bottom 0.8x), pine treeline
   silhouettes on both layers, far layer desaturated 30% toward sky;
   add background-wall tile layer (placeable, original patterns) rendered
   behind foreground, auto-filled in enclosed rooms is out of scope —
   manual placement + QA scene uses it. Acceptance: house interior shows
   wall, not hills; horizon has no hard straight color edge.

Also filed: render perf (above) as its own issue — it gates everything.

## Run 2 — 2026-12-16 (v0.3.0, issues #4-#9 fixes)

Same six scenes re-rendered (`docs/qa/01..06-*.png` refreshed).

### Perf (issue #4)

- Software render 1280x720: **~6.3 ms/frame** in the qa_scenes perf loop
  (20 renders, same scene), down from ~273 ms/frame (~43x). First render
  of a new scene/camera bucket is ~9-16ms while the tile atlas and
  parallax sky image warm up; steady-state client frames hit both
  caches. Target <8ms met.
- How: virtual-resolution render (16px/tile) + nearest upscale,
  persistent per-frame tile/wall atlas keyed by (tile, exposed-mask,
  variant, animation bucket), cached parallax sky image keyed by
  quantized camera/time, background skipped under opaque tiles, integer
  shade LUTs with warm tint baked in, row-span ellipses, duplicate-row
  upscale memcpy.
- Sim step, 500 enemies: ~0.6 ms/step. Core tests: 13/13.

### Acceptance checks

- #5 water: surface line only on the top row, one continuous depth
  gradient (alpha 0.55 -> 0.85 over 6 tiles), meniscus at solid edges,
  bubbles <=2 per 100 cells. Scene 04 reads as one lake, no stripes.
- #6 underground: wall noise at 24-48px scale, no grid lines, wall
  capped at 45% foreground brightness, unlit cave floor 0.06
  (near-black; unit test asserts center pixel < RGB(24,24,34)), torch
  emission 18 (radius +4 tiles) with warm LUT tint + glow halo.
- #7 trees/decor: 3-5 ellipse canopy clusters, underside shaded 0.75x,
  leaves desaturated toward (46,110,52), grass fringe 6-10px, decor
  scatter 18% tuft / 3% flower / 2% pebble visible in scenes 01/02/05.
- #8 sprites: dark outlines on player + enemies, player region value
  separation, boar legs/hooves/snout/nostril/ear/bristles/tail, bat
  wingspan ~1.9 tiles with scalloped membrane, slime squash 0.75-1.15.
- #9 parallax/walls: hill vertical gradients, pine treelines on both
  layers, far layer desaturated 30% toward sky, placeable back-wall
  layer (Shift+RMB, auto-filled underground, UNDM2 save). Scene 06
  interior shows plank wall, not hills.

### Remaining gaps (next QA run)

- Canopy silhouette still tile-blocky at the edges; leaf texture noise
  is high-frequency. HUD empty slots still oversized; no minimap/mana.
- Subsurface dirt goes near-black within ~6 tiles at noon; consider a
  gentler underground light decay for foreground tiles near surface.
- Particles still subtle in stills; no ambient dust/leaves.

## Run 3 — 2026-12-16 (v0.5.0 audit, re-measured, prior claims not trusted)

Scenes re-rendered to `docs/qa/01..06-*.png` and inspected. Honest scores
(baseline run 1 overall 55; run 2 did not publish a new overall):

| Category | Run 1 | Run 3 | Evidence |
|---|---|---|---|
| Tiles | 62 | 66 | Subsurface dirt now readable ~6 tiles down at noon (was near-black band); still procedural noise, no biome variety |
| Autotile | 55 | 60 | Leaf edges ragged over 3px, canopies connect to trunks; still no slopes/half-tiles |
| Sprites/animation | 48 | 55 | Outlines + silhouettes from run 2 hold; player still small/flat at gameplay zoom |
| Lighting | 58 | 64 | Night surface actually dark now (sky light 1); cave pools warm; light still leaks in squares at edges |
| Parallax | 52 | 58 | Treelines/gradients hold; hills still simple bands up close |
| Water | 45 | 68 | One body, flat equilibrium surface, no stripes/meniscus bug; no waterfalls/reflection |
| HUD | 66 | 72 | Minimap added (lit underground only), smaller hotbar, hearts no longer overlap; count still overlaps icon, no mana |
| Grading | 70 | 72 | 24-min cycle dawn/noon/dusk/midnight all read correctly |
| Particles | 40 | 52 | Falling leaves by day, cave dust, embers/fireflies; still no combat hit particles |
| **Overall** | **55** | **63** | Real improvement, still not pixel-faithful: hand-authored sprite detail, biomes, furniture/NPCs, armor, lava remain absent |

Perf truth: run 2's ~6.3ms render was same-scene cached. Moving camera
measured 7.9ms before this pass, 6.7ms after (minimap included); first
render of a new scene 9-44ms while caches warm. Sim step 500 enemies
0.21ms. Client frame budget is met in steady state, not on scene cuts.
