//! Truthful audit probe: measures actual mechanics values headless.
//! Run: cargo run --release -p undermere-core --example audit_probe
use std::time::Instant;
use undermere_core::*;

fn flat_game() -> Game {
    let mut g = Game::new(7, 400, 200);
    for y in 0..200 {
        for x in 0..400 {
            g.world
                .set(x, y, if y >= 100 { Tile::Dirt } else { Tile::Air });
            g.world.set_wall(x, y, Wall::None);
            if let Some(i) = g.world.idx(x, y) {
                g.world.water[i] = 0;
            }
        }
    }
    for s in g.world.surface.iter_mut() {
        *s = 100;
    }
    g.player = Body::new(50.0, 98.2, 0.8, 1.8);
    g.enemies.clear();
    g.tick = DAY_TICKS / 2;
    g
}
fn inp() -> Input {
    Input::default()
}

fn main() {
    let dt = 1.0 / 60.0;
    // Run: time to 90% speed, top speed, stopping distance/time
    let mut g = flat_game();
    let mut t90 = 0.0;
    for i in 0..180 {
        let mut input = inp();
        input.right = true;
        g.step(input, dt);
        if t90 == 0.0 && g.player.vx >= 9.9 {
            t90 = (i + 1) as f32 * dt;
        }
    }
    println!(
        "run top vx={:.2} t90={:.3}s dist3s={:.1}",
        g.player.vx,
        t90,
        g.player.x - 50.0
    );
    let x0 = g.player.x;
    let mut stop_t = 0.0;
    for i in 0..120 {
        g.step(inp(), dt);
        if stop_t == 0.0 && g.player.vx.abs() < 0.05 {
            stop_t = (i + 1) as f32 * dt;
        }
    }
    println!("stop time={:.3}s dist={:.2}", stop_t, g.player.x - x0);
    // Reverse direction time
    let mut g = flat_game();
    for _ in 0..120 {
        let mut i = inp();
        i.right = true;
        g.step(i, dt);
    }
    let mut rev = 0.0;
    for i in 0..120 {
        let mut inp2 = inp();
        inp2.left = true;
        g.step(inp2, dt);
        if rev == 0.0 && g.player.vx <= -9.9 {
            rev = (i + 1) as f32 * dt;
        }
    }
    println!("reverse to -9.9: {:.3}s", rev);
    // Jump full / tapped, airtime, horizontal jump distance at run speed
    for hold in [60usize, 3, 1] {
        let mut g = flat_game();
        for _ in 0..10 {
            g.step(inp(), dt);
        }
        let y0 = g.player.y;
        let mut miny = y0;
        let mut air = 0usize;
        for i in 0..180 {
            let mut input = inp();
            input.jump = i < hold;
            g.step(input, dt);
            miny = miny.min(g.player.y);
            if i > 5 && g.player.on_ground {
                air = i;
                break;
            }
        }
        println!(
            "jump hold={} height={:.2} airtime={:.2}s",
            hold,
            y0 - miny,
            air as f32 * dt
        );
    }
    let mut g = flat_game();
    for _ in 0..120 {
        let mut i = inp();
        i.right = true;
        g.step(i, dt);
    }
    let x0 = g.player.x;
    for i in 0..180 {
        let mut inp2 = inp();
        inp2.right = true;
        inp2.jump = i < 60;
        g.step(inp2, dt);
        if i > 5 && g.player.on_ground {
            break;
        }
    }
    println!("running jump distance={:.1} tiles", g.player.x - x0);
    // Coyote: walk off ledge, jump after N frames
    for delay in [3usize, 5, 6, 7, 9] {
        let mut g = flat_game();
        for y in 100..200 {
            for x in 70..400 {
                g.world.set(x, y, Tile::Air);
            }
        }
        g.player = Body::new(60.0, 98.2, 0.8, 1.8);
        let mut left_ground: Option<usize> = None;
        let mut jumped = false;
        let mut minvy = 0.0f32;
        for i in 0..300 {
            let mut input = inp();
            input.right = true;
            if let Some(lg) = left_ground {
                if i - lg == delay {
                    input.jump = true;
                }
            }
            let was = g.player.on_ground;
            g.step(input, dt);
            if was && !g.player.on_ground && left_ground.is_none() && g.player.x > 68.0 {
                left_ground = Some(i);
            }
            minvy = minvy.min(g.player.vy);
            if g.player.vy < -10.0 {
                jumped = true;
            }
            if g.player.y > 130.0 {
                break;
            }
        }
        println!(
            "coyote delay={}f jumped={} minvy={:.1}",
            delay, jumped, minvy
        );
    }
    // Step-up 1 / 2 tiles, wall slide, corner
    for h in [1i32, 2, 3] {
        let mut g = flat_game();
        for dy in 0..h {
            g.world.set(70, 99 - dy, Tile::Stone);
        }
        for _ in 0..240 {
            let mut i = inp();
            i.right = true;
            g.step(i, dt);
        }
        println!(
            "step-up {} tiles: player x={:.1} y={:.1} (wall at 70)",
            h, g.player.x, g.player.y
        );
    }
    // Mining times per tile
    for tile in [
        Tile::Dirt,
        Tile::Stone,
        Tile::Wood,
        Tile::IronOre,
        Tile::Deepstone,
        Tile::Leaves,
        Tile::Torch,
    ] {
        let mut g = flat_game();
        g.world.set(52, 99, tile);
        let mut frames = 0;
        for i in 0..600 {
            let mut input = inp();
            input.dig = Some((52, 99));
            g.step(input, dt);
            if g.world.get(52, 99) == Tile::Air {
                frames = i + 1;
                break;
            }
        }
        println!("mine {:?}: {:.2}s", tile, frames as f32 * dt);
    }
    // Reach boundary
    for dx in [4i32, 5, 6] {
        let mut g = flat_game();
        g.world.set(50 + dx, 99, Tile::Dirt);
        for _ in 0..120 {
            let mut i = inp();
            i.dig = Some((50 + dx, 99));
            g.step(i, dt);
        }
        println!("dig at dx={}: tile={:?}", dx, g.world.get(50 + dx, 99));
    }
    // Place rate
    let mut g = flat_game();
    g.inventory.slots[0] = Some((Tile::Dirt, 999));
    g.inventory.selected = 0;
    let mut placed = 0;
    for i in 0..60 {
        let tx = 52 + (i % 3);
        let mut input = inp();
        input.place = Some((tx, 99));
        g.step(input, dt);
    }
    for x in 52..55 {
        if g.world.get(x, 99) == Tile::Dirt {
            placed += 1;
        }
    }
    println!(
        "place attempts 60f at 3 spots: placed={} inv_left={:?}",
        placed, g.inventory.slots[0]
    );
    // Torch at feet
    let mut g = flat_game();
    g.inventory.slots[0] = Some((Tile::Torch, 5));
    g.inventory.selected = 0;
    let (fx, fy) = (
        (g.player.x + 0.4).floor() as i32,
        (g.player.y + 1.7).floor() as i32,
    );
    let mut input = inp();
    input.place = Some((fx, fy));
    g.step(input, dt);
    println!(
        "torch at feet ({},{}): tile={:?} inv={:?}",
        fx,
        fy,
        g.world.get(fx, fy),
        g.inventory.slots[0]
    );
    // Attack far aim vs near aim
    for aim in [(80.0f32, 99.0f32), (53.0, 99.0)] {
        let mut g = flat_game();
        g.enemies.push(Enemy::new(EnemyKind::Mireling, 52.0, 99.0));
        let hp0 = g.enemies[0].hp;
        let mut input = inp();
        input.attack = Some(aim);
        g.step(input, dt);
        println!(
            "attack aim={:?}: enemy hp {} -> {}",
            aim, hp0, g.enemies[0].hp
        );
    }
    // Contact damage rate + knockback
    let mut g = flat_game();
    g.enemies
        .push(Enemy::new(EnemyKind::Brambleboar, 50.2, 99.0));
    let hp0 = g.hp;
    for _ in 0..180 {
        g.step(inp(), dt);
    }
    println!(
        "contact 3s boar on player: hp {} -> {} player x={:.1}",
        hp0, g.hp, g.player.x
    );
    // Enemy speeds: boar chase, bat chase, slime hop progress
    for kind in [
        EnemyKind::Brambleboar,
        EnemyKind::Mireling,
        EnemyKind::Cavebat,
    ] {
        let mut g = flat_game();
        g.enemies.push(Enemy::new(kind, 30.0, 98.5));
        let x0 = g.enemies[0].body.x;
        for _ in 0..300 {
            g.step(inp(), dt);
        }
        if let Some(e) = g.enemies.first() {
            println!(
                "{:?} 5s: moved {:.1} tiles vx={:.1}",
                kind,
                e.body.x - x0,
                e.body.vx
            );
        } else {
            println!("{:?} despawned/died", kind);
        }
    }
    // Water: sink rate, swim up, breath
    let mut g = flat_game();
    for y in 90..100 {
        for x in 45..60 {
            if let Some(i) = g.world.idx(x, y) {
                g.world.water[i] = 8;
            }
        }
    }
    g.player = Body::new(50.0, 91.0, 0.8, 1.8);
    for _ in 0..120 {
        g.step(inp(), dt);
    }
    println!(
        "water sink 2s: y={:.1} vy={:.1} breath={:.1}",
        g.player.y, g.player.vy, g.breath
    );
    for _ in 0..120 {
        let mut i = inp();
        i.jump = true;
        g.step(i, dt);
    }
    println!(
        "water swim-up 2s: y={:.1} vy={:.1}",
        g.player.y, g.player.vy
    );
    // Liquids: conservation + leveling time
    let mut g = flat_game();
    for y in 95..100 {
        g.world.set(60, y, Tile::Stone);
        g.world.set(80, y, Tile::Stone);
    }
    for x in 61..70 {
        if let Some(i) = g.world.idx(x, 95) {
            g.world.water[i] = 8;
        }
    }
    let total0: u32 = g.world.water.iter().map(|v| *v as u32).sum();
    for _ in 0..600 {
        g.step(inp(), dt);
    }
    let total1: u32 = g.world.water.iter().map(|v| *v as u32).sum();
    let heights: Vec<u8> = (61..80)
        .map(|x| {
            (90..100)
                .map(|y| g.world.water[g.world.idx(x, y).unwrap()])
                .sum()
        })
        .collect();
    println!(
        "water pool: total {} -> {} column sums {:?}",
        total0, total1, heights
    );
    // Sand onto torch / leaves
    let mut g = flat_game();
    g.world.set(52, 99, Tile::Torch);
    g.world.set(52, 98, Tile::Sand);
    for _ in 0..60 {
        g.step(inp(), dt);
    }
    println!(
        "sand over torch: (52,99)={:?} (52,98)={:?}",
        g.world.get(52, 99),
        g.world.get(52, 98)
    );
    // Tree trunk blocking
    let mut g = flat_game();
    for dy in 0..5 {
        g.world.set(60, 99 - dy, Tile::Wood);
    }
    for _ in 0..240 {
        let mut i = inp();
        i.right = true;
        g.step(i, dt);
    }
    println!("walk into tree trunk: x={:.1} (trunk 60)", g.player.x);
    // Day/night + sky light curve
    let mut g = flat_game();
    for frac in [0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875] {
        g.tick = (DAY_LENGTH_TICKS as f32 * frac) as u64;
        println!("tod {:.3} sky_light={}", frac, g.sky_light());
    }
    println!(
        "day length ticks={} = {:.1} min",
        DAY_LENGTH_TICKS,
        DAY_LENGTH_TICKS as f32 / 3600.0
    );
    // Perf: full-size world light recompute, step, render
    let mut g = Game::new(42, 2400, 600);
    g.tick = DAY_TICKS / 2;
    let t = Instant::now();
    g.world.recompute_light(15);
    println!(
        "recompute_light 2400x600: {:.1}ms",
        t.elapsed().as_secs_f32() * 1000.0
    );
    let t = Instant::now();
    for _ in 0..60 {
        g.step(inp(), dt);
    }
    println!(
        "game step avg: {:.2}ms",
        t.elapsed().as_secs_f32() * 1000.0 / 60.0
    );
    let (cx, cy) = g.player.center();
    let _ = render_rgb(&g, cx - 32.0, cy - 20.0, 64, 36, 20);
    let t = Instant::now();
    for i in 0..20 {
        let _ = render_rgb(&g, cx - 32.0 + i as f32 * 0.11, cy - 20.0, 64, 36, 20);
    }
    println!(
        "render 1280x720 moving cam avg: {:.2}ms",
        t.elapsed().as_secs_f32() * 1000.0 / 20.0
    );
    // Dig in full world (light recompute on break)
    let (px, py) = g.player.center();
    let tx = px as i32 + 2;
    let ty = py as i32 + 1;
    g.world.set(tx, ty, Tile::Dirt);
    let t = Instant::now();
    for _ in 0..10 {
        let mut i = inp();
        i.dig = Some((tx, ty));
        g.step(i, dt);
    }
    println!(
        "10 dig steps full world: {:.1}ms total",
        t.elapsed().as_secs_f32() * 1000.0
    );
    // Save size / roundtrip
    let bytes = g.save();
    println!(
        "save bytes={} load_ok={}",
        bytes.len(),
        Game::load(&bytes).is_some()
    );
    // Spawn safety across seeds
    let mut bad = 0;
    for seed in 0..50u64 {
        let g = Game::new(seed * 7919 + 1, 2400, 600);
        let (sx, sy) = g.world.spawn();
        let feet = g.world.get(sx as i32, (sy + 1.9) as i32);
        if !feet.solid() {
            bad += 1;
        }
    }
    println!("spawn no-ground seeds: {}/50", bad);
}
