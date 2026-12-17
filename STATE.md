# Undermere QA state

- Last visual QA run: Run 7, 2026-12-16 evening, v0.8.0 (25cb685); no new commits since run 6.
- Overall fidelity: 64/100 (run 1: 55, run 3: 63, run 4: 63,
  run 5: 63, run 6: 64, run 7: 64 unchanged).
- Tests: 33/33 core pass. Render 7.0ms/frame steady at 1280x720,
  sim 0.172ms/step at 500 enemies. No visual regression: scenes
  01-06 pixel-identical to committed docs/qa/*.png; new scene 07
  crafting menu matches docs/crafting.png exactly.
- Open visual-qa issues: #11 trees, #12 subsurface void/strata,
  #13 sprite scale/combat feedback, #14 minimap/HUD, #15
  parallax/water, #18 crafting panel polish (new run 6).
- README screenshot/crafting/GIF match current build; README
  headlines v0.8. Duskswarm v0.5.0 meta screen not in its
  v0.4.0 gameplay GIF; gameplay render unchanged, no refresh.
- Full history and fix specs: QA.md.
