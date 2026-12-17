# Undermere QA state

- Last visual QA run: Run 8, 2026-12-16 night, v0.9.0 (148fc6c).
- Overall fidelity: 64/100 (run 1: 55, run 3: 63, run 4: 63,
  run 5: 63, run 6: 64, run 7: 64, run 8: 64 unchanged).
- Tests: 34/34 core pass. Render 6.0-6.2ms/frame steady at
  1280x720, sim 0.160ms/step at 500 enemies. No visual regression:
  scenes 01-06 pixel-identical to committed docs/qa/*.png; scene 07
  now hovers row 0 so click-to-craft highlight is QA-visible
  (hover +10/+10/+13 mean RGB on a craftable row, muted teal).
- Open visual-qa issues: #11 trees, #12 subsurface void/strata,
  #13 sprite scale/combat feedback, #14 minimap/HUD, #15
  parallax/water, #18 crafting panel polish (hover-border spec
  added run 8).
- README screenshot/GIF match current build; docs/crafting.png was
  stale (pre-v0.9 header) and refreshed run 8. README headlines
  v0.9. Duskswarm v0.6.0 (27/27 tests); its GIF is still the v0.4.0
  gameplay render, meta + character-select screens not shown.
- Full history and fix specs: QA.md.
