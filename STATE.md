# Undermere QA state

- Last visual QA run: Run 14, 2026-12-17, v0.13.0 (be74146).
- Overall fidelity: 65/100 (run 1: 55, run 3: 63, runs 4-5: 63,
  runs 6-8: 64, runs 9-14: 65).
- Tests: 45/45 core pass. Render 6.1ms/frame steady at 1280x720,
  sim 0.160ms/step at 500 enemies. No visual regression:
  scenes 01-06 pixel-identical to committed docs/qa/*.png. Scene 07
  pixel-identical to docs/crafting.png. v0.13.0 was net protocol +
  design doc only.
- Open visual-qa issues: #11 trees, #12 subsurface void/strata,
  #13 sprite scale/combat feedback, #14 minimap/HUD, #15
  parallax/water.
- README screenshot/GIF/crafting.png match current build, heading
  now v0.13. Duskswarm v0.10.0; its GIF is still the v0.4.0 render
  (meta/characters/chain lightning/pause/attuned weapons not shown).
- Full history and fix specs: QA.md.
