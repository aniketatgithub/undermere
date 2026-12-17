# Undermere QA state

- Last visual QA run: Run 12, 2026-12-17, v0.12.0 (751eefd).
- Overall fidelity: 65/100 (run 1: 55, run 3: 63, runs 4-5: 63,
  runs 6-8: 64, runs 9-12: 65).
- Tests: 37/37 core pass. Render 6.9ms/frame steady at 1280x720,
  sim 0.171ms/step at 500 enemies. No visual regression:
  scenes 01-06 pixel-identical to committed docs/qa/*.png. Scene 07
  pixel-identical to docs/crafting.png. v0.12.0 was tests/CI only.
- Open visual-qa issues: #11 trees, #12 subsurface void/strata,
  #13 sprite scale/combat feedback, #14 minimap/HUD, #15
  parallax/water.
- README screenshot/GIF match current build, crafting.png refreshed
  for v0.11, heading still v0.11 (stale vs v0.12). Duskswarm v0.9.0; its GIF is still
  the v0.4.0 render (meta/characters/chain lightning/pause not
  shown).
- Full history and fix specs: QA.md.
