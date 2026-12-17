//! Visual QA tester: deterministic headless playtest scenes.
//! Usage: cargo run --release -p undermere-core --example qa_scenes -- <outdir>
//! Renders PPM screenshots via the same render_rgb path as the client and
//! prints regression/perf checks. Scenes: surface day/night, cave, water,
//! combat, building. Comparison is measurements/description only; all art
//! is original procedural work.
#![allow(unknown_lints)]
#![allow(clippy::chunks_exact_to_as_chunks)]
use std::io::Write;
use std::time::Instant;
use undermere_core::{
    render_rgb, Enemy, EnemyKind, Game, Input, Tile, Wall, DAY_LENGTH_TICKS, DAY_TICKS,
};

const VW: usize = 64;
const VH: usize = 36;
const PX: usize = 20;

fn emit(game: &Game, outdir: &str, name: &str) {
    let (cx, cy) = game.player.center();
    let t = Instant::now();
    let buf = render_rgb(
        game,
        cx - VW as f32 / 2.0,
        cy - VH as f32 / 2.0 - 2.0,
        VW,
        VH,
        PX,
    );
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let path = format!("{outdir}/{name}.ppm");
    let mut f = std::fs::File::create(&path).unwrap();
    write!(f, "P6\n{} {}\n255\n", VW * PX, VH * PX).unwrap();
    f.write_all(&buf).unwrap();
    // Non-blank check: distinct colors in frame.
    let mut colors = std::collections::HashSet::new();
    for c in buf.chunks_exact(3) {
        colors.insert((c[0], c[1], c[2]));
    }
    println!(
        "scene {name}: render {ms:.1}ms distinct_colors={} hp={} enemies={}",
        colors.len(),
        game.hp,
        game.enemies.len()
    );
    assert!(colors.len() > 200, "{name} frame looks blank/flat");
}

fn settle(game: &mut Game, ticks: u32, input: Input) {
    for _ in 0..ticks {
        game.step(input, 1.0 / 60.0);
    }
}

fn main() {
    let outdir = std::env::args().nth(1).unwrap_or_else(|| "qa".into());
    std::fs::create_dir_all(&outdir).unwrap();
    let seed = 20261216u64;

    // 1. Surface day: walk right with hops.
    let mut g = Game::new(seed, 1200, 400);
    g.tick = DAY_TICKS / 2; // noon
    settle(&mut g, 90, Input::default());
    for i in 0..180 {
        g.step(
            Input {
                right: true,
                jump: i % 50 == 0,
                ..Default::default()
            },
            1.0 / 60.0,
        );
    }
    emit(&g, &outdir, "01-surface-day");

    // 2. Surface night: same spot, midnight, torch placed.
    g.tick = DAY_TICKS + (DAY_LENGTH_TICKS - DAY_TICKS) / 2; // midnight
    let (px, py) = g.player.center();
    g.world.set(px as i32 + 2, py as i32, Tile::Torch);
    g.world.recompute_light(g.sky_light());
    settle(&mut g, 30, Input::default());
    emit(&g, &outdir, "02-surface-night");

    // 3. Cave: teleport deep, carve a chamber, torches + ores + glowcrystal.
    let mut g = Game::new(seed, 1200, 400);
    g.tick = DAY_TICKS / 2;
    let cx = 600i32;
    let cy = 220i32;
    for y in cy - 6..cy + 4 {
        for x in cx - 16..cx + 16 {
            g.world.set(x, y, Tile::Air);
        }
    }
    for x in cx - 16..cx + 16 {
        g.world.set(x, cy + 4, Tile::Stone);
    }
    g.world.set(cx - 10, cy + 3, Tile::Torch);
    g.world.set(cx + 9, cy + 3, Tile::Torch);
    g.world.set(cx - 14, cy - 2, Tile::Glowcrystal);
    g.world.set(cx + 13, cy + 1, Tile::IronOre);
    g.world.set(cx - 5, cy + 4, Tile::CopperOre);
    g.player.x = cx as f32;
    g.player.y = (cy + 2) as f32;
    g.world.recompute_light(g.sky_light());
    settle(&mut g, 60, Input::default());
    emit(&g, &outdir, "03-cave");

    // 4. Water: surface basin filled, player at edge, let it settle/flow.
    let mut g = Game::new(seed, 1200, 400);
    g.tick = DAY_TICKS / 2;
    settle(&mut g, 90, Input::default());
    let (px, py) = g.player.center();
    let (bx, by) = (px as i32 + 4, py as i32 + 2);
    for y in by..by + 6 {
        for x in bx..bx + 14 {
            g.world.set(x, y, Tile::Air);
            if let Some(i) = g.world.idx(x, y) {
                g.world.water[i] = 8;
            }
        }
    }
    for x in bx - 1..bx + 15 {
        g.world.set(x, by + 6, Tile::Stone);
    }
    g.world.recompute_light(g.sky_light());
    settle(&mut g, 240, Input::default());
    let wet = g.world.water.iter().filter(|&&w| w > 0).count();
    println!("water cells after settle: {wet}");
    assert!(wet > 40, "water vanished");
    emit(&g, &outdir, "04-water");

    // 5. Combat: all three enemy kinds converging, player attacking.
    let mut g = Game::new(seed, 1200, 400);
    g.tick = DAY_TICKS; // dusk
    settle(&mut g, 90, Input::default());
    let (px, py) = g.player.center();
    g.enemies
        .push(Enemy::new(EnemyKind::Mireling, px + 5.0, py - 1.0));
    g.enemies
        .push(Enemy::new(EnemyKind::Cavebat, px - 6.0, py - 4.0));
    g.enemies
        .push(Enemy::new(EnemyKind::Brambleboar, px + 9.0, py - 1.0));
    for i in 0..150 {
        let target = g.enemies.first().map(|e| e.body.center());
        g.step(
            Input {
                attack: if i % 15 == 0 { target } else { None },
                ..Default::default()
            },
            1.0 / 60.0,
        );
    }
    emit(&g, &outdir, "05-combat-dusk");

    // 6. Building: plank/brick/glass house with torches on surface, noon.
    let mut g = Game::new(seed, 1200, 400);
    g.tick = DAY_TICKS / 2;
    settle(&mut g, 90, Input::default());
    let (px, py) = g.player.center();
    let (hx, hy) = (px as i32 + 3, py as i32 + 2); // floor row
    for x in hx..hx + 12 {
        g.world.set(x, hy, Tile::Planks);
        g.world.set(x, hy - 6, Tile::Brick);
    }
    for y in hy - 5..hy {
        g.world.set(hx, y, Tile::Planks);
        g.world.set(hx + 11, y, Tile::Planks);
    }
    for y in hy - 4..hy - 2 {
        g.world.set(hx + 3, y, Tile::Glass);
        g.world.set(hx + 8, y, Tile::Glass);
    }
    // Clear any tree/terrain inside the house footprint.
    for y in hy - 5..hy {
        for x in hx + 1..hx + 11 {
            g.world.set(x, y, Tile::Air);
        }
    }
    for y in hy - 4..hy - 2 {
        g.world.set(hx + 3, y, Tile::Glass);
        g.world.set(hx + 8, y, Tile::Glass);
    }
    // Back-wall layer inside the house (issue #9): interior shows wall,
    // not parallax hills.
    for y in hy - 5..hy {
        for x in hx + 1..hx + 11 {
            g.world.set_wall(x, y, Wall::Planks);
        }
    }
    g.world.set(hx + 5, hy - 1, Tile::Torch);
    g.world.set(hx + 6, hy - 5, Tile::Torch);
    g.world.recompute_light(g.sky_light());
    settle(
        &mut g,
        30,
        Input {
            right: true,
            ..Default::default()
        },
    );
    emit(&g, &outdir, "06-building");

    // 7. Crafting menu: panel open, mixed have/need, bench in reach.
    let mut g = Game::new(seed, 2400, 600);
    g.tick = DAY_TICKS / 4;
    settle(&mut g, 30, Input::default());
    g.inventory.add(Tile::Wood, 3);
    g.inventory.add(Tile::Stone, 3);
    g.inventory.add(Tile::Sand, 1);
    let (px, py) = g.player.center();
    g.world
        .set(px.floor() as i32 + 2, py.floor() as i32, Tile::Workbench);
    g.step(
        Input {
            toggle_craft_menu: true,
            ..Default::default()
        },
        1.0 / 60.0,
    );
    assert!(g.craft_menu_open);
    // Hover the first (craftable) row so the scene captures the
    // click-to-craft highlight, not just the static panel. Put the
    // keyboard selection on a different row so the blue hover fill and
    // the gold selection outline are both visible at once.
    g.craft_hover = Some(0);
    g.craft_selected = 3;
    emit(&g, &outdir, "07-crafting-menu");

    // Perf: sim step with 500 enemies + render, release numbers.
    let mut g = Game::new(seed, 2400, 600);
    g.tick = DAY_TICKS / 2;
    settle(&mut g, 60, Input::default());
    let (px, py) = g.player.center();
    for i in 0..500 {
        let kind = [
            EnemyKind::Mireling,
            EnemyKind::Cavebat,
            EnemyKind::Brambleboar,
        ][i % 3];
        g.enemies.push(Enemy::new(
            kind,
            px + (i % 50) as f32 - 25.0,
            py - 3.0 - (i / 50) as f32,
        ));
    }
    let t = Instant::now();
    for _ in 0..600 {
        g.step(Input::default(), 1.0 / 60.0);
    }
    let step_ms = t.elapsed().as_secs_f64() * 1000.0 / 600.0;
    let t = Instant::now();
    for _ in 0..20 {
        let _ = render_rgb(&g, px - 32.0, py - 20.0, VW, VH, PX);
    }
    let render_ms = t.elapsed().as_secs_f64() * 1000.0 / 20.0;
    println!("perf: sim step 500 enemies {step_ms:.3}ms/step, render 1280x720 {render_ms:.1}ms/frame (software)");
    println!("QA scenes done -> {outdir}");
}
