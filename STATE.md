# Undermere QA state

- Last visual QA run: Run 10, 2026-12-17, v0.10.0 (f838be5).
- Overall fidelity: 65/100 (run 1: 55, run 3: 63, runs 4-5: 63,
  runs 6-8: 64, runs 9-10: 65).
- Tests: 35/35 core pass. Render 6.6ms/frame steady at 1280x720,
  sim 0.164ms/step at 500 enemies. No visual regression: scenes
  01-06 pixel-identical to committed docs/qa/*.png, scene 07
  pixel-identical to docs/crafting.png. No new game commits since
  run 9 in either repo.
- Open visual-qa issues: #11 trees, #12 subsurface void/strata,
  #13 sprite scale/combat feedback, #14 minimap/HUD, #15
  parallax/water.
- README screenshot/GIF/crafting.png match current build; heading
  still "What is in v0.9" (stale, games loop). Duskswarm v0.7.0;
  its GIF is still the v0.4.0 render (meta/characters/chain
  lightning not shown).
- Full history and fix specs: QA.md.
