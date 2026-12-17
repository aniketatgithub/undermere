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

## Run 4 — 2026-12-16 (v0.6.0, 6dcc51e; HEAD moved v0.5.0 -> v0.6.0 mid-run)

Method: `cargo test --release -p undermere-core` (31/31 pass) +
`qa_scenes` re-rendered twice (at cc36c99 and 6dcc51e). All six scenes
are **pixel-identical** to the committed `docs/qa/*.png` (0.0% pixels
changed, mean abs diff 0.0) — v0.6.0 crafting added no visual change to
these scenes, and there is no visual regression. Scenes inspected
visually; palette/luminance sampled from our own renders only.

Perf: render 1280x720 steady 7.7ms/frame (first scene 34.7ms cold,
others 8.8-13.6ms), sim step 500 enemies 0.195ms/step. Distinct colors
3,555 (combat dusk) to 13,443 (building). Water settle: 141 cells.

### Scores /100 (unchanged build => unchanged scores, re-verified)

| Category | Run 3 | Run 4 | Evidence |
|---|---|---|---|
| Tiles | 66 | 66 | Dirt/stone readable; hard horizontal strata, diagonal stone grid remains |
| Autotile | 60 | 58 | Correction: run 3 claimed canopies connect to trunks — scene 01 shows bare poles ending below floating canopies |
| Sprites/animation | 55 | 55 | Player ~1.5 tiles, flat blue; enemies <1 tile blobs at dusk (scene 05) |
| Lighting | 64 | 64 | Cave near-black (69% px lum<18), warm pools; noon surface still 18.5% near-black void |
| Parallax | 58 | 58 | Flat green band, identical pine triangles, hard horizon |
| Water | 68 | 66 | One body, no stripes; but lake is a rectangular tank with vertical walls (scene 04) |
| HUD | 72 | 68 | Minimap is a mostly-empty dark slab ~18% frame width; counts overlap icons |
| Grading | 72 | 72 | Noon/dusk/midnight/cave palettes all read correctly |
| Particles | 52 | 52 | Ambient leaves/dust/embers; no combat hit feedback in stills |
| UI text | — | 50 | Slot/count digits tiny, counts over icons, no shadow |
| **Overall** | **63** | **63** | No jump, no regression; fidelity bottleneck is sprite/tree/HUD art, not systems |

### Top 5 pixel gaps (filed, label visual-qa)

1. #11 Tree trunks end below floating rectangular canopies — taper +
   branches into canopy, ellipse-cluster silhouette, 3-5px leaf clusters.
2. #12 Noon frame 18.5% near-black, hard strata bands, stone diagonal
   grid — gentler subsurface decay, dithered strata, grid-free walls.
3. #13 Player/enemies too small/flat, no combat feedback — 2.2-tile
   player, silhouette-first enemies >=1.2 tiles, hit flash/particles/numbers.
4. #14 Minimap empty dark slab + hotbar counts overlap icons — <=12%
   width, alpha 0.55, counts bottom-right with shadow.
5. #15 Flat parallax band/identical pines; water rectangular tank —
   varied treeline, broken horizon, shore blend, animated surface.

### README assets

`docs/screenshot.png` is byte-identical to current scene 01 render;
`docs/demo.gif` (560x315, 62 frames) committed at v0.5.0 and scenes are
unchanged at v0.6.0, so both match the current build — no refresh
needed. README text still headlines "What is in v0.3" (stale vs v0.6.0;
games-loop to update).

### Duskswarm (secondary)

Visual score ~58/100 per its QA.md (v0.2.0). Its `docs/demo.gif` is
from v0.2.0 (20:36Z) while HEAD is v0.3.0 boss waves/chests — GIF is
stale and does not show boss/chest visuals; refresh on next duskswarm
pass. No legal-risk issues in either repo: all art original procedural,
comparison by measurement/description only.

## Run 5 — 2026-12-16 (v0.7.0, 99a1cc8)

Method: `cargo test --release -p undermere-core` (31/31 pass) +
`qa_scenes` re-rendered to /tmp and pixel-diffed against committed
`docs/qa/*.png`. v0.7.0 was a benchmark harness + README numbers only
(no renderer change), and the measurement confirms it: all six scenes
(surface day/night, cave, water, combat dusk, building) are
**pixel-identical** to the committed renders — 0 differing pixels,
mean abs diff 0.0 in every scene. No visual regression, no visual gain.

Perf: render 1280x720 steady 8.5ms/frame (first scene 22.2ms cold,
others 9.6-16.6ms while caches warm), sim step 500 enemies
0.215ms/step. Distinct colors 3,555 (combat dusk) to 13,443
(building). Water settle: 141 cells, unchanged. Palette sampling of
our own renders: noon surface still 18.5% near-black pixels
(luminance <18; top colors RGB(3,2,1), RGB(7,7,8)), cave 72.5%
near-black (correct), night surface 37.8%.

### Scores /100 (unchanged build => unchanged scores, re-verified)

Overall **63/100**, same per-category scores as run 4 (Tiles 66,
Autotile 58, Sprites 55, Lighting 64, Parallax 58, Water 66, HUD 68,
Grading 72, Particles 52, UI text 50). Scenes 01 and 05 inspected
visually: floating rectangular canopies on bare poles, tiny flat
player, sub-tile enemy blobs at dusk, empty minimap slab, and
hotbar counts over icons all still present exactly as run 4 filed.

### Top 5 pixel gaps

Unchanged from run 4; all five already filed and still open, so no
new issues (no duplicates): #11 trees, #12 subsurface void/strata,
#13 sprite scale/combat feedback, #14 minimap/HUD, #15
parallax/water. These remain the games-loop queue; fidelity will not
move until at least #11/#13 land.

### README assets

`docs/screenshot.png` is byte-identical to the current scene 01
render (md5 cedcd04d...); `docs/demo.gif` (560x315, 62 frames)
matches because the renderer is pixel-unchanged since v0.5.0. No
refresh needed. README now headlines v0.7 (run 4's stale-text note
is resolved).

### Duskswarm (secondary)

HEAD is v0.4.0 (weapon evolutions); its `docs/demo.gif` was still
the v0.2.0 render. Refreshed this run from the current build
(150 frames, 640x360; final frame 2,379 enemies / 437 kills /
level 11, frame inspected visually). Lib tests 21/21 pass (needs
the stable rustc 1.100; default 1.85 cannot build fontdue 0.9.5).
Visual score unchanged ~58/100: readable silhouettes/feedback,
still shape-art. No legal-risk issues in either repo: all art
original procedural, comparison by measurement/description only.

## Run 6 — 2026-12-16 (v0.8.0, 886ae58; crafting menu UI)

Method: `cargo test --release -p undermere-core` (33/33 pass, +2 for
crafting) + `qa_scenes` re-rendered to /tmp and pixel-diffed against
committed renders. Scenes 01-06 are **pixel-identical** to committed
`docs/qa/*.png` (0 differing pixels each) — no visual regression.
New scene 07-crafting-menu renders and is pixel-identical to the
committed `docs/crafting.png`; inspected visually.

Perf: render 1280x720 steady 7.7ms/frame (first scene 23.5ms cold,
others 8.8-19.7ms while caches warm), sim step 500 enemies
0.172ms/step. Distinct colors 3,555 (combat dusk) to 13,443
(building); crafting scene 6,038. Water settle: 141 cells. Palette
sampling of our own renders: noon surface still 18.5% near-black
pixels, cave 69.3% near-black (correct).

### Crafting panel (new in v0.8.0, scene 07)

Legible 3x5 bitmap text, have/need counts green/red coded correctly
(wood 3/1 green, leaves 0/2 red, sand 1/2 red), alternating row
tints, number keys shown. Gaps: panel spans ~47% of frame width
(~600/1280px) but row text fills only the left ~55% — right half of
every row is empty; no item/ingredient icons; "BENCH" is a plain
word with no met/unmet glyph; no selected-row highlight. Filed as
#18 with fix spec (shrink to <=35% width or add icon/description
column, 16x16 original icons, bench check/X).

### Scores /100

Overall **64/100** (+1 vs run 5): UI text 50 -> 56 and HUD 68 -> 70
for the working crafting panel; all other categories unchanged
(Tiles 66, Autotile 58, Sprites 55, Lighting 64, Parallax 58,
Water 66, Grading 72, Particles 52) since scenes 01-06 are
pixel-identical. Fidelity bottleneck remains sprite/tree art
(#11/#13), not UI.

### Top 5 pixel gaps

Unchanged, all open: #11 trees, #12 subsurface void/strata,
#13 sprite scale/combat feedback, #14 minimap/HUD, #15
parallax/water. New lower-priority #18 crafting panel polish.
No duplicates filed.

### README assets

`docs/screenshot.png` byte-identical to scene 01 (md5 cedcd04d...);
`docs/crafting.png` matches current build exactly (0 diff px);
`docs/demo.gif` still matches the unchanged renderer. README
headlines v0.8. No refresh needed.

### Duskswarm (secondary)

HEAD v0.5.0 (ember meta-progression, between-runs); `docs/demo.gif`
is the v0.4.0 gameplay render refreshed in run 5. Gameplay render
path unchanged by v0.5.0 (meta screen is not in the GIF), so no
churn refresh; the GIF does not show the new meta screen — noted
for that loop. No legal-risk issues in either repo: all art
original procedural, comparison by measurement/description only.

## Run 7 — 2026-12-16 evening (v0.8.0, 25cb685; no new commits since run 6)

Method: `cargo test --release -p undermere-core` (33/33 pass) +
`qa_scenes` re-rendered to /tmp and pixel-diffed against committed
renders. All 7 scenes (01-07) are **pixel-identical** to committed
`docs/qa/*.png` / `docs/crafting.png` (0 differing pixels each) —
no visual regression, no renderer change since run 6.

Perf: render 1280x720 steady 7.0ms/frame (cold first scene 23.0ms),
sim step 500 enemies 0.173ms/step. Distinct colors 3,555 (combat
dusk) to 13,443 (building); water settle 141 cells — all matching
run 6 exactly.

### Scores /100

Overall **64/100**, unchanged from run 6 (Tiles 66, Autotile 58,
Sprites 55, Lighting 64, Parallax 58, Water 66, HUD 70, Grading 72,
Particles 52, UI text 56). Fidelity will not move until the open
visual-qa issues land.

### Top 5 pixel gaps

Unchanged, all open and verified on GitHub this run (no duplicates
filed): #11 trees, #12 subsurface void/strata, #13 sprite
scale/combat feedback, #14 minimap/HUD, #15 parallax/water; plus
#18 crafting panel polish. Fix specs live in those issues.

### README assets

`docs/screenshot.png` byte-identical to scene 01 (md5 cedcd04d...);
`docs/demo.gif` and `docs/crafting.png` match the unchanged
renderer. README headlines v0.8. No refresh needed.

### Duskswarm (secondary)

HEAD still v0.5.0 (27a471a), unchanged since run 6; gameplay GIF
still the v0.4.0 render, meta screen not shown — already noted for
that loop, no churn refresh. No legal-risk issues in either repo:
all art original procedural, comparison by measurement/description
only.

## Run 8 — 2026-12-16 night (v0.9.0, 148fc6c; click-to-craft)

Method: `cargo test --release -p undermere-core` (34/34 pass, +1 for
click-to-craft) + `qa_scenes` re-rendered to /tmp and pixel-diffed
against committed renders. Scenes 01-06 are **pixel-identical** to
committed `docs/qa/*.png` (0 differing pixels each) — no visual
regression in world rendering. Scene 07 differed by 1,044px (0.113%):
exactly the header text change ("TAB CLOSE, NUMBER CRAFTS" ->
"CLICK OR NUMBER CRAFTS"), so `docs/crafting.png` was stale.

Perf: render 1280x720 steady 6.0-6.2ms/frame (cold first scene
17.7ms), sim step 500 enemies 0.160ms/step. Distinct colors 3,555
(combat dusk) to 13,443 (building); water settle 141 cells; noon
surface still 18.5% near-black, cave 72.5% near-black — all matching
run 7.

### Hover highlight (new in v0.9.0)

The QA scene never set `craft_hover`, so the new highlight was
invisible to QA. Scene 07 now hovers row 0 (craftable). Measured:
hover changes 20,902px; row-band mean RGB (33.2,54.1,54.8) ->
(43.2,64.1,68.1), i.e. +10/+10/+13 — the blue-grey hover blend is
drawn under the craftable green blend, so a hovered craftable row
reads muted teal vs the plain green of other craftable rows.
Visible in the render, but there is no border/cursor affordance;
spec added to #18 (2px light border on hovered row, drawn after the
craftable tint). `docs/crafting.png` refreshed from the hover scene.

### Scores /100

Overall **64/100**, unchanged from runs 6-7 (Tiles 66, Autotile 58,
Sprites 55, Lighting 64, Parallax 58, Water 66, HUD 70, Grading 72,
Particles 52, UI text 56). Click-to-craft is an interaction gain, not
a fidelity gain; the bottleneck remains sprite/tree art (#11/#13).

### Top 5 pixel gaps

Unchanged, all open and re-verified on GitHub this run (no duplicates
filed): #11 trees, #12 subsurface void/strata, #13 sprite
scale/combat feedback, #14 minimap/HUD, #15 parallax/water; plus
#18 crafting panel polish (hover-border spec added this run).

### README assets

`docs/screenshot.png` byte-identical to scene 01 (md5 cedcd04d...);
`docs/demo.gif` matches the unchanged world renderer;
`docs/crafting.png` was stale (pre-v0.9 header, no hover) and is
refreshed this run. README headlines v0.9.

### Duskswarm (secondary)

HEAD v0.6.0 (2e0a3e7, selectable characters); lib tests 27/27 pass.
`docs/demo.gif` is still the v0.4.0 gameplay render — it shows
neither the v0.5.0 meta screen nor the v0.6.0 character-select
screen. Gameplay render itself unchanged; GIF refresh noted for that
loop. No legal-risk issues in either repo: all art original
procedural, comparison by measurement/description only.

## Run 9 — 2026-12-17 (v0.10.0, f838be5; compact crafting panel)

Method: `cargo test --release -p undermere-core` (35/35 pass, +1) +
`qa_scenes` re-rendered to /tmp and pixel-diffed against committed
renders. Scenes 01-06 are **pixel-identical** to committed
`docs/qa/*.png` (0 differing pixels each) and scene 07 is
pixel-identical to the refreshed `docs/crafting.png` — no visual
regression in world rendering.

Perf: render 1280x720 steady 6.1ms/frame (cold scenes 8.6-19.7ms
while caches warm), sim step 500 enemies 0.163ms/step. Distinct
colors 3,555 (combat dusk) to 13,443 (building); crafting scene
7,174 (was 6,038 pre-icons). Water settle: 141 cells. Noon surface
still 18.5% near-black, cave 69.3% near-black (correct).

### Crafting panel (v0.10.0, closes #18 — verified)

Inspected scene 07: panel ~440/1280px = ~34% of frame width (was
~47%), 16x16 result icons per row (planks/torch/workbench/pickaxe/
brick/glass, original procedural textures), ingredient icons with
have/need counts in a fixed column (green/red correct), green
check + BENCH glyph, drop shadow, gold hover top-edge on row 0.
#18 acceptance met and the issue is closed on GitHub. Residual:
right ~25% of short rows (1/3/6/7) is still empty, icons read
small at 20px/tile, no selected-row state beyond hover.

### Scores /100

Overall **65/100** (+1 vs run 8): UI text 56 -> 62 and HUD 70 -> 71
for the compact icon panel; all other categories unchanged
(Tiles 66, Autotile 58, Sprites 55, Lighting 64, Parallax 58,
Water 66, Grading 72, Particles 52) since scenes 01-06 are
pixel-identical. Bottleneck remains sprite/tree art (#11/#13).

### Top 5 pixel gaps

Unchanged, all open and re-verified on GitHub this run (no
duplicates filed): #11 trees, #12 subsurface void/strata,
#13 sprite scale/combat feedback, #14 minimap/HUD, #15
parallax/water. #18 is closed.

### README assets

`docs/screenshot.png` pixel-identical to scene 01 (md5 cedcd04d...);
`docs/crafting.png` pixel-identical to scene 07; `docs/demo.gif`
(560x315, 62 frames) matches the unchanged world renderer. No
refresh needed. README crafting text describes v0.10 icons/check,
but the section heading still reads "What is in v0.9" — stale
heading for the games loop to bump.

### Duskswarm (secondary)

HEAD v0.7.0 (1034bec, Grave Arc chain lightning / Stormreap).
`docs/demo.gif` is still the v0.4.0 gameplay render — it shows
neither meta (v0.5), character select (v0.6), nor chain lightning
(v0.7); refresh noted for that loop. Lib tests could not run this
pass: default rustc 1.85 cannot build fontdue 0.9.5 and the stable
toolchain's cargo component is broken on this VM (known, not a
v0.7 regression). No legal-risk issues in either repo: all art
original procedural, comparison by measurement/description only.

## Run 10 — 2026-12-17 (v0.10.0, f838be5; no new game commits since run 9)

Method: `cargo test --release -p undermere-core` (35/35 pass) +
`qa_scenes` re-rendered to /tmp and pixel-diffed against committed
renders. Scenes 01-06 are **pixel-identical** to committed
`docs/qa/*.png` (0 differing pixels each) and scene 07 is
pixel-identical to `docs/crafting.png` — no visual regression, and
no renderer change to re-score.

Perf: render 1280x720 steady 6.6ms/frame (cold scenes 10.5-20.3ms
while caches warm), sim step 500 enemies 0.164ms/step. Distinct
colors 3,555 (combat dusk) to 13,443 (building); crafting scene
7,174. Water settle: 141 cells. All matching run 9.

### Scores /100

Overall **65/100**, unchanged from run 9 (Tiles 66, Autotile 58,
Sprites 55, Lighting 64, Parallax 58, Water 66, HUD 71, Grading 72,
Particles 52, UI text 62). Bottleneck remains sprite/tree art
(#11/#13).

### Top 5 pixel gaps

Unchanged, all open and re-verified on GitHub this run (no
duplicates filed): #11 trees, #12 subsurface void/strata,
#13 sprite scale/combat feedback, #14 minimap/HUD, #15
parallax/water.

### README assets

`docs/screenshot.png` byte-identical to scene 01 (md5 cedcd04d...);
`docs/crafting.png` pixel-identical to scene 07; `docs/demo.gif`
matches the unchanged world renderer. No refresh needed. README
heading still reads "What is in v0.9" — stale, for the games loop.

### Duskswarm (secondary)

HEAD unchanged at v0.7.0 (1034bec). `docs/demo.gif` is still the
v0.4.0 gameplay render (no meta/character-select/chain-lightning);
refresh noted for that loop. No legal-risk issues in either repo:
all art original procedural, comparison by measurement/description
only.

## Run 11 — 2026-12-17 (v0.11.0, d74aaa7; arrow-key crafting navigation)

Method: `cargo test --release -p undermere-core` (36/36 pass, +1) +
`qa_scenes` re-rendered to /tmp and pixel-diffed against committed
renders. Scenes 01-06 are **pixel-identical** to committed
`docs/qa/*.png` (0 differing pixels each) — no visual regression in
world rendering. Scene 07 differed by 2,839px (0.308%, bbox
x22-448 y85-156): the new gold keyboard-selection outline
(RGB 255,214,80) on the default row 0 plus the header hint change
to "UP/DN ENTER", so `docs/crafting.png` was stale.

Perf: render 1280x720 steady 6.2ms/frame (cold scenes 8.7-22.9ms
while caches warm), sim step 500 enemies 0.167-0.281ms/step across
two runs. Distinct colors 3,555 (combat dusk) to 13,443
(building); crafting scene 7,173. Water settle: 141 cells. Noon
surface still 18.5% near-black, cave 69.3% near-black (correct).

### Keyboard selection (new in v0.11.0, closes #20 — verified)

Scene 07 set `craft_hover` to row 0 but never set `craft_selected`,
so selection only ever overlapped hover. Scene now selects row 3
(stone pickaxe) while hovering row 0, and `docs/crafting.png` is
refreshed from that render. Inspected visually: blue-grey hover
fill on row 1 and the gold outline on row 4 read as clearly
different states; the gold outline stays legible over the green
craftable tint. Residual: selection is outline-only (no fill), so
at a glance the hovered row still looks more "active" than the
Enter target — acceptable, no new issue.

### Scores /100

Overall **65/100**, unchanged from runs 9-10 (Tiles 66, Autotile 58,
Sprites 55, Lighting 64, Parallax 58, Water 66, HUD 71, Grading 72,
Particles 52, UI text 62). Keyboard navigation is an interaction
gain, not a fidelity gain; scenes 01-06 are pixel-identical.
Bottleneck remains sprite/tree art (#11/#13).

### Top 5 pixel gaps

Unchanged, all open and re-verified on GitHub this run (no
duplicates filed): #11 trees, #12 subsurface void/strata,
#13 sprite scale/combat feedback, #14 minimap/HUD, #15
parallax/water. #20 (crafting.png refresh) is closed by this run.

### README assets

`docs/screenshot.png` byte-identical to scene 01 (md5 cedcd04d...);
`docs/demo.gif` (560x315, 62 frames) matches the unchanged world
renderer; `docs/crafting.png` was stale (v0.10 render) and is
refreshed this run. README now headlines v0.11 (run 9-10 stale
heading resolved).

### Duskswarm (secondary)

HEAD v0.8.0 (d22cbd8, Esc/P pause menu and run summary).
`docs/demo.gif` is still the v0.4.0 gameplay render (640x360, 150
frames) — it shows none of meta (v0.5), character select (v0.6),
chain lightning (v0.7), or pause/summary (v0.8); refresh noted for
that loop. No legal-risk issues in either repo: all art original
procedural, comparison by measurement/description only.

## Run 12 — 2026-12-17 (v0.12.0, 751eefd; pinned checksums in CI)

Method: `cargo test --release -p undermere-core` (37/37 pass, +1
pinned worldgen/lighting checksum test) + `qa_scenes` re-rendered
to /tmp and pixel-diffed against committed renders. Scenes 01-06
are **pixel-identical** to committed `docs/qa/*.png` (0 differing
pixels each) and scene 07 is pixel-identical to
`docs/crafting.png` — v0.12.0 touched tests/CI only, no visual
regression and no renderer change to re-score.

Perf: render 1280x720 steady 6.9ms/frame (cold scenes 9.6-23.8ms
while caches warm), sim step 500 enemies 0.171ms/step. Distinct
colors 3,555 (combat dusk) to 13,443 (building); crafting scene
7,173. Water settle: 141 cells. Noon surface still 18.5%
near-black, cave 69.3% near-black (correct). All matching run 11.

### Scores /100

Overall **65/100**, unchanged from runs 9-11 (Tiles 66, Autotile
58, Sprites 55, Lighting 64, Parallax 58, Water 66, HUD 71,
Grading 72, Particles 52, UI text 62). Bottleneck remains
sprite/tree art (#11/#13).

### Top 5 pixel gaps

Unchanged, all open and re-verified on GitHub this run (no
duplicates filed): #11 trees, #12 subsurface void/strata,
#13 sprite scale/combat feedback, #14 minimap/HUD, #15
parallax/water.

### README assets

`docs/screenshot.png` byte-identical to scene 01 (md5 cedcd04d...);
`docs/crafting.png` pixel-identical to scene 07; `docs/demo.gif`
(560x315, 62 frames) matches the unchanged world renderer. No
refresh needed. README heading still reads "What is in v0.11"
while HEAD is v0.12.0 — stale heading for the games loop to bump.

### Duskswarm (secondary)

HEAD v0.9.0 (3488d34, per-character balance audit — no visual
change). `docs/demo.gif` is still the v0.4.0 gameplay render; it
shows none of meta (v0.5), character select (v0.6), chain
lightning (v0.7), pause/summary (v0.8), or the balance pass
(v0.9); refresh noted for that loop. No legal-risk issues in
either repo: all art original procedural, comparison by
measurement/description only.

## Run 13 — 2026-12-17 (v0.12.0, 27db5ae; no new game commits since run 12)

Method: `cargo test --release -p undermere-core` (37/37 pass) +
`qa_scenes` re-rendered to /tmp and pixel-diffed against committed
renders. Scenes 01-06 are **pixel-identical** to committed
`docs/qa/*.png` (0 differing pixels each) and scene 07 is
pixel-identical to `docs/crafting.png` — no visual regression, and
no renderer change to re-score. Scene 01 inspected visually:
floating rectangular canopies on bare trunks, tiny flat player,
empty minimap slab, and hotbar counts over icons all still present
exactly as filed in #11/#13/#14.

Perf: render 1280x720 steady 6.2ms/frame (cold scenes 8.8-17.3ms
while caches warm), sim step 500 enemies 0.159ms/step. Distinct
colors 3,555 (combat dusk) to 13,443 (building); crafting scene
7,173. Water settle: 141 cells. Noon surface still 18.5%
near-black, cave 69.3% near-black (correct). All matching run 12.

### Scores /100

Overall **65/100**, unchanged from runs 9-12 (Tiles 66, Autotile
58, Sprites 55, Lighting 64, Parallax 58, Water 66, HUD 71,
Grading 72, Particles 52, UI text 62). Bottleneck remains
sprite/tree art (#11/#13).

### Top 5 pixel gaps

Unchanged, all open and re-verified on GitHub this run (no
duplicates filed): #11 trees, #12 subsurface void/strata,
#13 sprite scale/combat feedback, #14 minimap/HUD, #15
parallax/water.

### README assets

`docs/screenshot.png` byte-identical to scene 01 (md5 cedcd04d...);
`docs/crafting.png` pixel-identical to scene 07; `docs/demo.gif`
(560x315, 62 frames) matches the unchanged world renderer. No
refresh needed. README heading still reads "What is in v0.11"
while HEAD is v0.12.0 — stale heading for the games loop to bump.

### Duskswarm (secondary)

HEAD unchanged at v0.9.0 (3488d34). `docs/demo.gif` is still the
v0.4.0 gameplay render; it shows none of meta (v0.5), character
select (v0.6), chain lightning (v0.7), pause/summary (v0.8), or
the balance pass (v0.9); refresh noted for that loop. No
legal-risk issues in either repo: all art original procedural,
comparison by measurement/description only.

## Run 14 — 2026-12-17 (v0.13.0, be74146; multiplayer design/protocol core)

Method: `cargo test --release -p undermere-core` (45/45 pass, +8 net
protocol tests) + `qa_scenes` re-rendered to /tmp and pixel-diffed
against committed renders. Scenes 01-06 are **pixel-identical** to
committed `docs/qa/*.png` (0 differing pixels each) and scene 07 is
pixel-identical to `docs/crafting.png` — v0.13.0 touched the net
module, design doc, and README only, so no visual regression and no
renderer change to re-score. Scenes 01 and 05 inspected visually:
floating rectangular canopies on bare trunks, tiny flat player,
sub-tile enemy blobs at dusk, empty minimap slab, and hotbar counts
over icons all still present exactly as filed in #11/#13/#14.

Perf: render 1280x720 steady 6.1ms/frame (cold scenes 8.6-17.4ms
while caches warm), sim step 500 enemies 0.160ms/step. Distinct
colors 3,555 (combat dusk) to 13,443 (building); crafting scene
7,173. Water settle: 141 cells. Palette sampling of our own renders:
noon surface 18.5% near-black pixels (lum<18), night 37.8%, cave
72.5% (correct), water 11.5%, dusk 16.1%, building 12.0%. All
matching prior runs.

### Scores /100

Overall **65/100**, unchanged from runs 9-13 (Tiles 66, Autotile
58, Sprites 55, Lighting 64, Parallax 58, Water 66, HUD 71, Grading
72, Particles 52, UI text 62). Multiplayer protocol is a systems
gain, not a fidelity gain. Bottleneck remains sprite/tree art
(#11/#13).

### Top 5 pixel gaps

Unchanged, all open and re-verified on GitHub this run (no
duplicates filed): #11 trees (trunks end below floating rectangular
canopies; taper + branches into canopy, ellipse-cluster silhouette,
3-5px leaf clusters), #12 subsurface void/strata (gentler decay,
dithered strata, grid-free walls), #13 sprite scale/combat feedback
(2.2-tile player, silhouette-first enemies >=1.2 tiles, hit
flash/particles/numbers), #14 minimap/HUD (<=12% width, alpha 0.55,
counts bottom-right with shadow), #15 parallax/water (varied
treeline, broken horizon, shore blend, animated surface).

### README assets

`docs/screenshot.png` byte-identical to scene 01 (md5 cedcd04d...);
`docs/crafting.png` pixel-identical to scene 07; `docs/demo.gif`
(560x315, 62 frames) matches the unchanged world renderer. No
refresh needed. README heading now reads "What is in v0.13" — the
run 12-13 stale-heading note is resolved.

### Duskswarm (secondary)

HEAD v0.10.0 (c7f3155, attuned starting weapons — balance only).
`docs/demo.gif` is still the v0.4.0 gameplay render (640x360, 150
frames); it shows none of meta (v0.5), character select (v0.6),
chain lightning (v0.7), pause/summary (v0.8), balance (v0.9), or
attuned weapons (v0.10); refresh noted for that loop. No legal-risk
issues in either repo: all art original procedural, comparison by
measurement/description only.

## Run 15 — 2026-12-17 (HEAD v0.13.0 be74146; v0.14.0 server crate in working tree, uncommitted)

Method: `cargo test --release -p undermere-core` (45/45 pass) +
`qa_scenes` re-rendered to /tmp and pixel-diffed against committed
renders. Scenes 01-06 are **pixel-identical** to committed
`docs/qa/*.png` (0 differing pixels each, mean abs diff 0.0) and
scene 07 is pixel-identical to `docs/crafting.png` — no visual
regression. The uncommitted v0.14.0 work (workspace member
`crates/server/`, version bumps) was left untouched; it does not
touch the core renderer. Scenes 01 and 05 inspected visually:
floating rectangular canopies on bare trunks, tiny flat player
(~1.5 tiles), sub-tile enemy blobs at dusk, empty minimap slab,
and hotbar counts over icons all still present exactly as filed
in #11/#13/#14.

Perf: render 1280x720 steady 9.1ms/frame in the qa_scenes loop
(cold scenes 8.7-48.5ms while caches warm; run 14 measured
6.1ms — same code, shared-box variance, still inside the 16.7ms
frame budget), sim step 500 enemies 0.215ms/step. Distinct colors
3,555 (combat dusk) to 13,443 (building); crafting scene 7,173.
Water settle: 141 cells. Palette sampling of our own renders
(mean-RGB luminance <18): noon surface 18.5% near-black, night
23.3%, cave 69.3% (correct), water 11.5%, dusk 18.6%, building
12.0%.

### Scores /100

Overall **65/100**, unchanged from runs 9-14 (Tiles 66, Autotile
58, Sprites 55, Lighting 64, Parallax 58, Water 66, HUD 71,
Grading 72, Particles 52, UI text 62). No renderer change since
v0.11, so no fidelity movement; bottleneck remains sprite/tree
art (#11/#13).

### Top 5 pixel gaps

Unchanged, all open and re-verified on GitHub this run (no
duplicates filed): #11 trees (trunks end below floating
rectangular canopies; taper + branches into canopy, ellipse-
cluster silhouette, 3-5px leaf clusters), #12 subsurface
void/strata (gentler decay, dithered strata, grid-free walls),
#13 sprite scale/combat feedback (2.2-tile player, silhouette-
first enemies >=1.2 tiles, hit flash/particles/numbers), #14
minimap/HUD (<=12% width, alpha 0.55, counts bottom-right with
shadow), #15 parallax/water (varied treeline, broken horizon,
shore blend, animated surface).

### README assets

`docs/screenshot.png` byte-identical to scene 01 (md5
cedcd04d...); `docs/crafting.png` pixel-identical to scene 07;
`docs/demo.gif` (560x315, 62 frames) matches the unchanged world
renderer. No refresh needed. README heading reads "What is in
v0.13", matching HEAD; bump when v0.14.0 lands.

### Duskswarm (secondary)

HEAD v0.11.0 (5a78568, truthful nova ring and Grave Arc in demo
GIF). `docs/demo.gif` (640x360, 150 frames) was refreshed in that
commit, so the long-standing stale-GIF note (v0.4.0 render) is
resolved. No legal-risk issues in either repo: all art original
procedural, comparison by measurement/description only.

## Run 16 — 2026-12-17 (v0.14.0, 038cf79; headless multiplayer server)

Method: `cargo test --release -p undermere-core` (45/45 pass) +
`qa_scenes` re-rendered to /tmp and pixel-diffed against committed
renders. Scenes 01-06 are **pixel-identical** to committed
`docs/qa/*.png` (0 differing pixels each, mean abs diff 0.0) and
scene 07 is pixel-identical to `docs/crafting.png` — v0.14.0 added
`crates/server` only and did not touch the core renderer, so no
visual regression and no renderer change to re-score. Scenes 01
and 05 inspected visually: floating rectangular canopies on bare
trunks, tiny flat player (~1.5 tiles), sub-tile enemy blobs at
dusk, empty minimap slab, and hotbar counts over icons all still
present exactly as filed in #11/#13/#14.

Perf: render 1280x720 steady 6.2ms/frame in the qa_scenes loop
(cold scenes 9.0-19.2ms while caches warm; run 15 measured 9.1ms
— same renderer, shared-box variance, inside the 16.7ms frame
budget), sim step 500 enemies 0.158ms/step. Distinct colors
3,555 (combat dusk) to 13,443 (building); crafting scene 7,173.
Water settle: 141 cells. Palette sampling of our own renders
(mean-RGB luminance <18): noon surface 18.5% near-black, night
23.3%, cave 69.3% (correct), water 11.5%, dusk 18.6%, building
12.0%. All matching run 15.

### Scores /100

Overall **65/100**, unchanged from runs 9-15 (Tiles 66, Autotile
58, Sprites 55, Lighting 64, Parallax 58, Water 66, HUD 71,
Grading 72, Particles 52, UI text 62). No renderer change since
v0.11, so no fidelity movement; bottleneck remains sprite/tree
art (#11/#13).

### Top 5 pixel gaps

Unchanged, all open and re-verified on GitHub this run (label
visual-qa, no duplicates filed): #11 trees (trunks end below
floating rectangular canopies; taper + branches into canopy,
ellipse-cluster silhouette, 3-5px leaf clusters), #12 subsurface
void/strata (gentler decay, dithered strata, grid-free walls),
#13 sprite scale/combat feedback (2.2-tile player, silhouette-
first enemies >=1.2 tiles, hit flash/particles/numbers), #14
minimap/HUD (<=12% width, alpha 0.55, counts bottom-right with
shadow), #15 parallax/water (varied treeline, broken horizon,
shore blend, animated surface).

### README assets

`docs/screenshot.png` byte-identical to scene 01 (md5
cedcd04d...); `docs/crafting.png` pixel-identical to scene 07;
`docs/demo.gif` (560x315, 62 frames) matches the unchanged world
renderer. No refresh needed. README heading now reads "What is in
v0.14", matching HEAD.

### Duskswarm (secondary)

HEAD unchanged at v0.11.0 (5a78568). `docs/demo.gif` (640x360,
150 frames) was refreshed in that commit and still matches.
Visual score unchanged ~58/100. No legal-risk issues in either
repo: all art original procedural, comparison by
measurement/description only.
