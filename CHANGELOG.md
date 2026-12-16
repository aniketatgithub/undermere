# Changelog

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
