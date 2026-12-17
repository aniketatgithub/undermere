# Undermere QA state

- Last visual QA run: Run 5, 2026-12-16, v0.7.0 (99a1cc8).
- Overall fidelity: 63/100 (run 1: 55, run 3: 63, run 4: 63, run 5: 63).
- Tests: 31/31 core pass. Render 8.5ms/frame steady at 1280x720,
  sim 0.215ms/step at 500 enemies. No visual regression vs committed
  `docs/qa/*.png` (0 differing pixels in all six scenes; v0.7.0 was
  benchmark-only).
- Open visual-qa issues: #11 trees, #12 subsurface void/strata,
  #13 sprite scale/combat feedback, #14 minimap/HUD, #15 parallax/water.
  No new issues filed run 5 (all top gaps already open).
- README screenshot/GIF match current build; README headlines v0.7.
  Duskswarm demo.gif refreshed to its v0.4.0 build in run 5.
- Full history and fix specs: QA.md.
