# Undermere QA state

- Last visual QA run: Run 4, 2026-12-16, v0.6.0 (6dcc51e).
- Overall fidelity: 63/100 (run 1: 55, run 3: 63, run 4: 63).
- Tests: 31/31 core pass. Render 7.7ms/frame steady at 1280x720,
  sim 0.195ms/step at 500 enemies. No visual regression vs committed
  `docs/qa/*.png` (0.0% pixels changed).
- Open visual-qa issues: #11 trees, #12 subsurface void/strata,
  #13 sprite scale/combat feedback, #14 minimap/HUD, #15 parallax/water.
- README screenshot/GIF match current build; README version text stale
  (headlines v0.3). Duskswarm GIF stale vs its v0.3.0.
- Full history and fix specs: QA.md.
