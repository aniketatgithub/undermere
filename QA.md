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
