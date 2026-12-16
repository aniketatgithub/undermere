//! Headless demo: scripted play session rendered to PPM frames.
//! Usage: cargo run -p undermere-core --example demo_frames -- <outdir>
use std::io::Write;
use undermere_core::{render_rgb, Enemy, EnemyKind, Game, Input, Tile};

fn main() {
    let outdir = std::env::args().nth(1).unwrap_or_else(|| "frames".into());
    std::fs::create_dir_all(&outdir).unwrap();
    let mut game = Game::new(20261216, 1200, 400);
    // Start at dawn.
    game.tick = undermere_core::DAY_LENGTH_TICKS * 3 / 8;
    let (vw, vh, px) = (56usize, 32usize, 17usize);
    let mut frame = 0usize;
    let mut emit = |game: &Game| {
        let (cx, cy) = game.player.center();
        let buf = render_rgb(
            game,
            cx - vw as f32 / 2.0,
            cy - vh as f32 / 2.0 - 2.5,
            vw,
            vh,
            px,
        );
        let path = format!("{outdir}/frame_{frame:04}.ppm");
        let mut f = std::fs::File::create(&path).unwrap();
        write!(f, "P6\n{} {}\n255\n", vw * px, vh * px).unwrap();
        f.write_all(&buf).unwrap();
        frame += 1;
    };
    // Settle on the surface.
    for _ in 0..90 {
        game.step(Input::default(), 1.0 / 60.0);
    }
    // Walk right, hopping over terrain.
    for i in 0..240 {
        let jump = i % 55 == 0;
        game.step(
            Input {
                right: true,
                jump,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        if i % 4 == 0 {
            emit(&game);
        }
    }
    // Dig a staircase down, placing torches as we go.
    game.inventory.selected = 0; // torches
    for i in 0..900 {
        let (px, py) = game.player.center();
        let tx = px as i32 + 1;
        let ty = py as i32 + 2;
        let mut input = Input {
            right: true,
            jump: i % 90 == 0,
            ..Default::default()
        };
        if game.world.solid_at(tx, ty) {
            input.dig = Some((tx, ty));
        } else if game.world.solid_at(tx, ty + 1) {
            input.dig = Some((tx, ty + 1));
        }
        if i % 130 == 60 {
            input.place = Some((px as i32 - 1, py as i32));
        }
        if i == 300 {
            game.enemies
                .push(Enemy::new(EnemyKind::Mireling, px + 7.0, py - 1.0));
            game.enemies
                .push(Enemy::new(EnemyKind::Cavebat, px + 9.0, py - 4.0));
        }
        if i > 300 && i % 20 == 0 {
            if let Some(e) = game.enemies.first() {
                input.attack = Some(e.body.center());
            }
        }
        game.step(input, 1.0 / 60.0);
        if i % 5 == 0 {
            emit(&game);
        }
    }
    // Build a little shelter wall from planks.
    game.inventory.selected = 2;
    let (px, py) = game.player.center();
    for dy in 0..4 {
        game.step(
            Input {
                place: Some((px as i32 + 3, py as i32 + 1 - dy)),
                ..Default::default()
            },
            1.0 / 60.0,
        );
        emit(&game);
    }
    for _ in 0..40 {
        game.step(Input::default(), 1.0 / 60.0);
    }
    emit(&game);
    println!(
        "wrote {frame} frames to {outdir}; hp={} torches={} dirt={}",
        game.hp,
        game.inventory.count(Tile::Torch),
        game.inventory.count(Tile::Dirt)
    );
}
