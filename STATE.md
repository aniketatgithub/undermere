# Undermere QA state

- Last visual QA run: Run 15, 2026-12-17, HEAD v0.13.0 (be74146);
  v0.14.0 server crate uncommitted in working tree, left untouched.
- Overall fidelity: 65/100 (run 1: 55, run 3: 63, runs 4-5: 63,
  runs 6-8: 64, runs 9-15: 65).
- Tests: 45/45 core pass. Render 9.1ms/frame steady at 1280x720
  (shared-box variance vs 6.1ms run 14, same code), sim
  0.215ms/step at 500 enemies. No visual regression: scenes 01-06
  pixel-identical to committed docs/qa/*.png, scene 07
  pixel-identical to docs/crafting.png.
- Open visual-qa issues: #11 trees, #12 subsurface void/strata,
  #13 sprite scale/combat feedback, #14 minimap/HUD, #15
  parallax/water.
- README screenshot/GIF/crafting.png match current build, heading
  v0.13. Duskswarm v0.11.0; its demo GIF was refreshed in that
  commit (stale-GIF note resolved).
- Full history and fix specs: QA.md.
