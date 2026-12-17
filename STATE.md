# Undermere QA state

- Last visual QA run: Run 11, 2026-12-17, v0.11.0 (d74aaa7).
- Overall fidelity: 65/100 (run 1: 55, run 3: 63, runs 4-5: 63,
  runs 6-8: 64, runs 9-11: 65).
- Tests: 36/36 core pass. Render 6.2ms/frame steady at 1280x720,
  sim 0.167-0.281ms/step at 500 enemies. No visual regression:
  scenes 01-06 pixel-identical to committed docs/qa/*.png. Scene 07
  now hovers row 0 and keyboard-selects row 3 so both highlights
  show; docs/crafting.png refreshed (closes #20).
- Open visual-qa issues: #11 trees, #12 subsurface void/strata,
  #13 sprite scale/combat feedback, #14 minimap/HUD, #15
  parallax/water.
- README screenshot/GIF match current build, crafting.png refreshed
  for v0.11, heading now v0.11. Duskswarm v0.8.0; its GIF is still
  the v0.4.0 render (meta/characters/chain lightning/pause not
  shown).
- Full history and fix specs: QA.md.
