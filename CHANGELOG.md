# Changelog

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
