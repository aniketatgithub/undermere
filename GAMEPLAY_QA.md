# Undermere gameplay QA

Clean-room note: mechanics behaviour is replicated from public documented
measurements and genre feel specs only (tile size, speeds in tiles/sec,
jump height, reach, swing timing are facts/measurements). All code, art,
and names are original; no reference source, decompiled code, assets, or
names were used.

## Bug hunt (2026-12-16, v0.3.0 baseline) — all fixed in v0.4.0

| # | Bug (repro) | Fix |
|---|---|---|
| 1 | Jump only ~2.8 tiles (vy 14.5, gravity 38): 3-tile ledges unclimbable | vy 19.8, gravity 34 → ~5.8 tiles |
| 2 | No auto step-up: stuck on every 1-tile hill block | 1-tile step-up in physics, 2-tile still blocks |
| 3 | Run speed 7.5 tiles/s, instant velocity snap, no friction | 11 tiles/s (~15 mph), ground/air accel, friction |
| 4 | Knockback overwritten next tick by input velocity snap (player + enemies) | Accel-based movement + hurt/knockback timers |
| 5 | Held jump auto-bhops; no input buffer; no variable jump height | Edge buffer 0.12s, coyote 0.10s, release cuts vy |
| 6 | Tunneling: fast body passes 1-tile walls in one step | Physics substeps (max 0.25 tile/substep), contact advance instead of snap-teleport |
| 7 | No swimming: player sinks like a stone, no breath/drowning | Swim up on jump, slow sink, 20s breath, drowning |
| 8 | Mining reach 6 tiles, continuous progress, no swing sync | Reach 5, swing every 0.22s applies pick power |
| 9 | Placing 60 blocks/sec, floating blocks mid-air, place inside enemies | 0.12s place rate, needs adjacent tile, enemy overlap blocked |
| 10 | Attack hits every enemy in radius regardless of aim direction | Aim-arc check (dot > 0.1), range 3.2 |
| 11 | Contact damage by centre distance, not body overlap | True AABB overlap + 0.8s i-frames |
| 12 | Inventory stack overflow: new slot could hold >999 | Splits across slots at 999 cap |
| 13 | Full inventory silently deletes picked-up drops | Drop stays in world with remainder count |
| 14 | Drops magnet through walls; pickup checked before moving | Wall-blocked magnet, pickup after move, same-tile merge |
| 15 | Save/load lost player, inventory, hp, tick | UNDG1 full-game save; old world saves still load |
| 16 | Load accepted absurd dimensions / water levels >8 | Dimension caps, water clamped |
| 17 | Respawn could land in tree canopy or lake | Safe-ground spawn search |
| 18 | Sand floats forever when dug under | Sand gravity step |
| 19 | Enemies accumulate forever, spawn in water, daytime cap same as night | Despawn >95 tiles, dry spawns, day cap 7 / night 14, 4s cadence |
| 20 | Boar jump condition dead code (vx set before check); bat sticks to walls | Ahead-tile probe; bat wall bounce + climb |
| 21 | No fall damage; camera hard-snapped, mouse/render camera mismatch | Fall damage >25 tiles; smooth camera + lookahead + hurt shake, one camera for aim+render |
| 22 | Death respawn keeps enemies camping spawn | Clears enemies near spawn, breath reset |

## Feel constants before → after

| Constant | Before | After |
|---|---|---|
| Run speed | 7.5 t/s snap | 11 t/s, accel 90 ground / 55 air |
| Friction | none | 85 t/s² ground |
| Gravity / max fall | 38 / 22 | 34 / 30 |
| Jump | 14.5 → 2.8 tiles | 19.8 → ~5.8 tiles, variable |
| Coyote / buffer | 0.10s / none | 0.10s / 0.12s |
| Reach | 6 | 5 |
| Swing | continuous | 0.22s per swing |
| Place rate | 60/s | ~8/s |
| Swim | none | rise 6.5 t/s, sink cap 4.5, breath 20s |
| Fall damage | none | >25 tiles |
| Contact i-frames | 0.8s | 0.8s (AABB now) |

## Test coverage

23 core tests (11 before): jump height + run/friction, variable jump,
step-up 1 vs 2 tiles, no tunneling at 60 t/s, knockback + i-frames,
swim + breath, mining reach/swing, placing adjacency/rate, inventory
overflow + full-inventory pickup, full save roundtrip, fall damage,
sand gravity. Run: `cargo test -p undermere-core`.
