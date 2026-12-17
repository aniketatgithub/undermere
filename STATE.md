# Undermere QA state

- Last visual QA run: Run 16, 2026-12-17, HEAD v0.14.0 (038cf79,
  headless multiplayer server; renderer untouched).
- Overall fidelity: 65/100 (run 1: 55, run 3: 63, runs 4-5: 63,
  runs 6-8: 64, runs 9-16: 65).
- Tests: 45/45 core pass. Render 6.2ms/frame steady at 1280x720,
  sim 0.158ms/step at 500 enemies. No visual regression: scenes
  01-06 pixel-identical to committed docs/qa/*.png, scene 07
  pixel-identical to docs/crafting.png.
- Open visual-qa issues: #11 trees, #12 subsurface void/strata,
  #13 sprite scale/combat feedback, #14 minimap/HUD, #15
  parallax/water.
- README screenshot/GIF/crafting.png match current build, heading
  v0.14. Duskswarm v0.11.0, demo GIF current.
- Full history and fix specs: QA.md.
