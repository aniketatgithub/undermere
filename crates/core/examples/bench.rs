//! Reproducible benchmark harness for the deterministic core.
//!
//! Run: cargo run --release -p undermere-core --example bench
//!
//! Every number is a median over repeated runs after a warmup, on a
//! fixed seed, single-threaded. The setup is deterministic, so the
//! only thing that varies between machines is the machine. Reference
//! numbers in the README were measured on a 2-CPU Linux VM, release
//! build; expect a normal desktop to be faster.
//!
//! What is measured:
//! - worldgen at the default 2400x600 (5 seeds) and at 4800x1200
//!   (4x the tiles), including the initial full light recompute that
//!   World::generate performs
//! - full-world recompute_light, and the regional relight the game
//!   actually runs (110x75 half-extents around the player)
//! - one game tick (1/60s) with 0 and with 500 live enemies
//! - render_rgb at 1280x720 (64x36 tiles, 20px/tile) with a moving
//!   camera, on the surface and underground

use std::hint::black_box;
use std::time::Instant;
use undermere_core::{render_rgb, Enemy, EnemyKind, Game, Input, World};

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
    xs[xs.len() / 2]
}

/// Time `f` after `warmup` untimed calls; return the median ms of
/// `repeats` timed calls. `f` returns a checksum so the work cannot
/// be optimized away and so runs can be sanity-checked.
fn bench_ms(warmup: usize, repeats: usize, mut f: impl FnMut() -> u64) -> (f64, u64) {
    let mut checksum = 0u64;
    for _ in 0..warmup {
        checksum = checksum.wrapping_add(black_box(f()));
    }
    let mut times = Vec::with_capacity(repeats);
    for _ in 0..repeats {
        let start = Instant::now();
        checksum = checksum.wrapping_add(black_box(f()));
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    (median(times), checksum)
}

fn world_checksum(w: &World) -> u64 {
    // Non-air tile count plus a light sample: cheap, and it changes if
    // worldgen or lighting regresses.
    let solid = w.tiles.iter().filter(|t| t.solid()).count() as u64;
    let light: u64 = w.light.iter().step_by(997).map(|&l| l as u64).sum();
    solid.wrapping_mul(31).wrapping_add(light)
}

fn worldgen(width: usize, height: usize, seeds: &[u64]) -> (f64, Vec<f64>, u64) {
    // Warm up allocator and code paths on a small world first.
    black_box(world_checksum(&World::generate(1, 300, 150)));
    let mut times = Vec::new();
    let mut checksum = 0u64;
    for &seed in seeds {
        let start = Instant::now();
        let world = World::generate(seed, width, height);
        times.push(start.elapsed().as_secs_f64() * 1000.0);
        checksum = checksum.wrapping_add(black_box(world_checksum(&world)));
    }
    (median(times.clone()), times, checksum)
}

fn main() {
    println!("Undermere core benchmark (single thread, release build)");
    println!("medians after warmup; fixed seeds; see README for reference machine\n");
    println!("{:<46} {:>10}  notes", "benchmark", "median ms");

    // --- Worldgen -------------------------------------------------
    let (ms, per_seed, sum) = worldgen(2400, 600, &[1, 7, 42, 1234, 2026]);
    println!(
        "{:<46} {:>10.2}  per-seed {:?} checksum {sum}",
        "worldgen 2400x600 (1.44M tiles, 5 seeds)",
        ms,
        per_seed
            .iter()
            .map(|t| format!("{t:.1}"))
            .collect::<Vec<_>>()
    );
    let (ms_big, per_seed_big, sum_big) = worldgen(4800, 1200, &[7, 42, 2026]);
    println!(
        "{:<46} {:>10.2}  per-seed {:?} checksum {sum_big}",
        "worldgen 4800x1200 (5.76M tiles, 3 seeds)",
        ms_big,
        per_seed_big
            .iter()
            .map(|t| format!("{t:.1}"))
            .collect::<Vec<_>>()
    );
    let world = World::generate(7, 2400, 600);
    let bytes = world.tiles.len() + world.walls.len() + world.water.len() + world.light.len();
    println!(
        "{:<46} {:>10.2}  tiles+walls+water+light, 1 byte each",
        "world state 2400x600 (MB)",
        bytes as f64 / 1_000_000.0
    );

    // --- Lighting -------------------------------------------------
    let mut world = world;
    let (ms, sum) = bench_ms(2, 9, || {
        world.recompute_light(15);
        world_checksum(&world)
    });
    println!(
        "{:<46} {:>10.3}  full world, sky=15, checksum {sum}",
        "recompute_light 2400x600", ms
    );
    let (sx, sy) = world.spawn();
    let (ms, sum) = bench_ms(3, 15, || {
        world.recompute_light_region(15, sx as i32, sy as i32, 110, 75);
        world_checksum(&world)
    });
    println!(
        "{:<46} {:>10.3}  220x150 around player, as in game, checksum {sum}",
        "recompute_light_region", ms
    );

    // --- Game tick ------------------------------------------------
    for enemy_count in [0usize, 500] {
        let mut game = Game::new(7, 2400, 600);
        // Keep the player alive for the whole measurement: death would
        // respawn and clear nearby enemies mid-bench.
        game.hp = 1_000_000;
        game.max_hp = 1_000_000;
        let (px, py) = game.player.center();
        let kinds = [
            EnemyKind::Mireling,
            EnemyKind::Cavebat,
            EnemyKind::Brambleboar,
        ];
        for i in 0..enemy_count {
            // Deterministic spread inside the 95x70 despawn radius,
            // standing on the surface near the player.
            let dx = ((i * 37) % 181) as f32 - 90.0;
            let x = (px + dx).clamp(2.0, game.world.width as f32 - 3.0);
            let ground = game.world.surface[x as usize] as f32;
            let y = if kinds[i % 3] == EnemyKind::Cavebat {
                py - 6.0 - (i % 7) as f32
            } else {
                ground - 1.0
            };
            let mut enemy = Enemy::new(kinds[i % 3], x, y);
            enemy.phase = (i % 17) as f32 * 0.37;
            game.enemies.push(enemy);
        }
        // Warm up 60 ticks (enemies settle, caches fill), then time
        // batches of 120 ticks and report per-tick ms.
        for _ in 0..60 {
            game.step(Input::default(), 1.0 / 60.0);
        }
        let alive_after_warmup = game.enemies.len();
        let (batch_ms, sum) = bench_ms(0, 5, || {
            for _ in 0..120 {
                game.step(Input::default(), 1.0 / 60.0);
            }
            game.tick.wrapping_add(game.enemies.len() as u64)
        });
        println!(
            "{:<46} {:>10.3}  {} enemies alive after warmup, {} at end, checksum {sum}",
            format!("game tick, {enemy_count} enemies spawned"),
            batch_ms / 120.0,
            alive_after_warmup,
            game.enemies.len()
        );
    }

    // --- Render ---------------------------------------------------
    let mut game = Game::new(7, 2400, 600);
    for _ in 0..30 {
        game.step(Input::default(), 1.0 / 60.0);
    }
    let (px, py) = game.player.center();
    for (label, cam_y) in [
        ("render_rgb 1280x720 surface", py - 20.0),
        ("render_rgb 1280x720 underground", py + 100.0),
    ] {
        let mut frame = 0u32;
        let (ms, sum) = bench_ms(3, 15, || {
            frame += 1;
            // Moving camera, like real play: defeats sky/atlas caching
            // that a frozen frame would flatter.
            let cam_x = px - 32.0 + frame as f32 * 0.37;
            let buf = render_rgb(&game, cam_x, cam_y, 64, 36, 20);
            buf.iter().step_by(4099).map(|&b| b as u64).sum()
        });
        println!(
            "{:<46} {:>10.3}  64x36 tiles at 20px, moving camera, checksum {sum}",
            label, ms
        );
    }

    println!("\n60fps budget is 16.7ms per frame for sim + render combined.");
}
