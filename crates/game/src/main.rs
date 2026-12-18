//! Undermere client: window + input over the deterministic core simulation.
//! Rendering uses the core software renderer, so what you see in game is
//! exactly what the headless demo and tests render.
//!
//! Single-player by default (`cargo run -p undermere -- [seed]`).
//! With `--connect host:port [--name NAME]` (or the
//! `UNDERMERE_CONNECT`/`UNDERMERE_NAME` environment) the same
//! window becomes a net client: it joins an `undermere-server`,
//! generates the baseline world locally, applies the server's
//! chunk deltas, sends held input intent, and renders the
//! authoritative world. All socket/state logic lives in
//! `undermere-client` so it is testable without a display; this
//! file only samples input and draws.

use minifb::{Key, MouseButton, MouseMode, Window, WindowOptions};
use undermere_client::{net_input_from, ConnectOptions, NetClient};
use undermere_core::{craft_panel_contains, craft_row_at, render_rgb, Game, Input};

const VIEW_W: usize = 64;
const VIEW_H: usize = 36;
const PX: usize = 20;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match ConnectOptions::from_args_and_env(&args) {
        Ok(Some(options)) => {
            run_net(options);
            return;
        }
        Ok(None) => {}
        Err(message) => {
            eprintln!("undermere: {message}");
            std::process::exit(2);
        }
    }
    let seed: u64 = args
        .first()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20261216);
    let mut game = Game::new(seed, 2400, 600);
    game.tick = undermere_core::DAY_TICKS / 4; // mid-morning (tick 0 = dawn)
    let mut window = Window::new(
        "Undermere - A/D move, Space jump, LMB dig/attack, RMB place, Shift+RMB back wall, 1-0 hotbar, Tab crafting menu (click a row, arrows + Enter, or 1-7 to craft), hold C + 1-7 craft, F5 save, F9 load",
        VIEW_W * PX,
        VIEW_H * PX,
        WindowOptions::default(),
    )
    .expect("create window");
    window.set_target_fps(60);
    let mut buffer = vec![0u32; VIEW_W * PX * VIEW_H * PX];
    let (mut cam_x, mut cam_y) = {
        let (pcx, pcy) = game.player.center();
        (pcx - VIEW_W as f32 / 2.0, pcy - VIEW_H as f32 / 2.0 - 2.5)
    };
    let mut prev_hp = game.hp;
    let mut prev_left = false;
    let mut shake = 0.0f32;
    let mut last = std::time::Instant::now();
    while window.is_open() && !window.is_key_down(Key::Escape) {
        for (i, key) in [
            Key::Key1,
            Key::Key2,
            Key::Key3,
            Key::Key4,
            Key::Key5,
            Key::Key6,
            Key::Key7,
            Key::Key8,
            Key::Key9,
            Key::Key0,
        ]
        .iter()
        .enumerate()
        {
            if window.is_key_pressed(*key, minifb::KeyRepeat::No)
                && !window.is_key_down(Key::C)
                && !game.craft_menu_open
            {
                game.inventory.selected = i;
            }
        }
        if window.is_key_pressed(Key::F5, minifb::KeyRepeat::No) {
            let _ = std::fs::write("undermere-save.bin", game.save());
        }
        if window.is_key_pressed(Key::F9, minifb::KeyRepeat::No) {
            if let Ok(bytes) = std::fs::read("undermere-save.bin") {
                if let Some(loaded) = Game::load(&bytes) {
                    game = loaded;
                } else if let Some(world) = undermere_core::World::load(&bytes) {
                    let (sx, sy) = world.spawn();
                    game.world = world;
                    game.player = undermere_core::Body::new(sx - 0.4, sy, 0.8, 1.8);
                }
                let (pcx, pcy) = game.player.center();
                cam_x = pcx - VIEW_W as f32 / 2.0;
                cam_y = pcy - VIEW_H as f32 / 2.0 - 2.5;
            }
        }
        // Real frame dt (clamped in core), not a fixed 1/60 assumption.
        let now = std::time::Instant::now();
        let dt = now
            .duration_since(last)
            .as_secs_f32()
            .clamp(1.0 / 240.0, 1.0 / 20.0);
        last = now;
        // Scroll wheel cycles the hotbar.
        if let Some((_, sy)) = window.get_scroll_wheel() {
            if sy > 0.0 {
                game.inventory.selected = (game.inventory.selected + 9) % 10;
            } else if sy < 0.0 {
                game.inventory.selected = (game.inventory.selected + 1) % 10;
            }
        }
        // Camera first, so mouse aim uses the same camera as this frame's
        // render (previously aim lagged one frame behind the camera).
        let (pcx0, pcy0) = game.player.center();
        let target_x = pcx0 + game.player.vx * 0.35 - VIEW_W as f32 / 2.0;
        let target_y = pcy0 + game.player.vy * 0.12 - VIEW_H as f32 / 2.0 - 2.5;
        cam_x += (target_x - cam_x) * 0.12;
        cam_y += (target_y - cam_y) * 0.10;
        let (mx, my) = window.get_mouse_pos(MouseMode::Clamp).unwrap_or((0.0, 0.0));
        let mouse_wx = cam_x + mx / PX as f32;
        let mouse_wy = cam_y + my / PX as f32;
        let left = window.get_mouse_down(MouseButton::Left);
        // Hold C and press 1-7 to craft RECIPES[0..7]: planks, torches,
        // workbench, stone pickaxe, iron pickaxe, bricks, glass. With
        // the crafting menu open (Tab), plain 1-7 crafts instead.
        // Crafting-menu mouse: virtual pixels are 16/tile, the window
        // is PX/tile, so window coords scale by 16/PX into panel space.
        let (vx, vy) = (mx * 16.0 / PX as f32, my * 16.0 / PX as f32);
        game.craft_hover = if game.craft_menu_open {
            craft_row_at(vx, vy)
        } else {
            None
        };
        let click_craft = if game.craft_menu_open && left && !prev_left {
            craft_row_at(vx, vy)
        } else {
            None
        };
        let click_on_panel = game.craft_menu_open && craft_panel_contains(vx, vy);
        prev_left = left;
        let craft = if click_craft.is_some() {
            click_craft
        } else if window.is_key_down(Key::C) || game.craft_menu_open {
            [
                Key::Key1,
                Key::Key2,
                Key::Key3,
                Key::Key4,
                Key::Key5,
                Key::Key6,
                Key::Key7,
            ]
            .iter()
            .position(|k| window.is_key_pressed(*k, minifb::KeyRepeat::No))
        } else {
            None
        };
        let input = Input {
            left: window.is_key_down(Key::A) || window.is_key_down(Key::Left),
            right: window.is_key_down(Key::D) || window.is_key_down(Key::Right),
            jump: window.is_key_down(Key::Space) || window.is_key_down(Key::W),
            dig: if left && !click_on_panel {
                Some((mouse_wx.floor() as i32, mouse_wy.floor() as i32))
            } else {
                None
            },
            place: if window.get_mouse_down(MouseButton::Right)
                && !window.is_key_down(Key::LeftShift)
                && !window.is_key_down(Key::RightShift)
            {
                Some((mouse_wx.floor() as i32, mouse_wy.floor() as i32))
            } else {
                None
            },
            place_wall: if window.get_mouse_down(MouseButton::Right)
                && (window.is_key_down(Key::LeftShift) || window.is_key_down(Key::RightShift))
            {
                Some((mouse_wx.floor() as i32, mouse_wy.floor() as i32))
            } else {
                None
            },
            craft,
            toggle_craft_menu: window.is_key_pressed(Key::Tab, minifb::KeyRepeat::No),
            // Arrow keys move the menu selection (hold to repeat);
            // Enter crafts it. Core ignores both while menu is closed.
            craft_move: if game.craft_menu_open
                && window.is_key_pressed(Key::Down, minifb::KeyRepeat::Yes)
            {
                1
            } else if game.craft_menu_open && window.is_key_pressed(Key::Up, minifb::KeyRepeat::Yes)
            {
                -1
            } else {
                0
            },
            craft_confirm: game.craft_menu_open
                && window.is_key_pressed(Key::Enter, minifb::KeyRepeat::No),
            attack: if left
                && !click_on_panel
                && !game
                    .world
                    .solid_at(mouse_wx.floor() as i32, mouse_wy.floor() as i32)
            {
                Some((mouse_wx, mouse_wy))
            } else {
                None
            },
        };
        game.step(input, dt);
        if game.hp < prev_hp {
            shake = 0.35;
        }
        prev_hp = game.hp;
        shake = (shake - dt).max(0.0);
        let sh_x = if shake > 0.0 {
            (game.tick as f32 * 2.7).sin() * shake * 0.4
        } else {
            0.0
        };
        let sh_y = if shake > 0.0 {
            (game.tick as f32 * 3.1).cos() * shake * 0.3
        } else {
            0.0
        };
        let rgb = render_rgb(&game, cam_x + sh_x, cam_y + sh_y, VIEW_W, VIEW_H, PX);
        for (i, px) in buffer.iter_mut().enumerate() {
            let o = i * 3;
            *px = ((rgb[o] as u32) << 16) | ((rgb[o + 1] as u32) << 8) | rgb[o + 2] as u32;
        }
        window
            .update_with_buffer(&buffer, VIEW_W * PX, VIEW_H * PX)
            .expect("draw");
    }
}

/// Net mode: join a server and render its authoritative world.
/// The loop is deliberately the single-player loop's shape (sample
/// input, advance, render) with two substitutions: polling the
/// server replaces stepping the local sim, and the sampled intent
/// is sent to the server instead of applied locally. Movement
/// prediction and remote players are later slices; what renders
/// here is exactly what the server sent.
fn run_net(options: ConnectOptions) {
    let mut client = match NetClient::connect(&options.addr, &options.name) {
        Ok(client) => client,
        Err(e) => {
            eprintln!(
                "undermere: could not join {} as {}: {e}",
                options.addr, options.name
            );
            std::process::exit(1);
        }
    };
    let base_title = format!(
        "Undermere - connected to {} as {} (player {}), A/D move, Space jump, LMB dig, RMB place selected, 1-0 hotbar, Esc quit",
        options.addr, options.name, client.state.player_id
    );
    let mut window = Window::new(
        &base_title,
        VIEW_W * PX,
        VIEW_H * PX,
        WindowOptions::default(),
    )
    .expect("create window");
    window.set_target_fps(60);
    let mut buffer = vec![0u32; VIEW_W * PX * VIEW_H * PX];
    let (mut cam_x, mut cam_y) = {
        let (pcx, pcy) = client.state.game.player.center();
        (pcx - VIEW_W as f32 / 2.0, pcy - VIEW_H as f32 / 2.0 - 2.5)
    };
    // Frames left showing a reject in the title before restoring it.
    let mut reject_flash = 0u32;
    while window.is_open() && !window.is_key_down(Key::Escape) {
        let events = client.poll();
        if let Some(error) = events.error {
            eprintln!("undermere: {error}");
            return;
        }
        if let Some(&reason) = events.rejects.last() {
            let why = match reason {
                undermere_client::reject::OUT_OF_REACH => "out of reach",
                undermere_client::reject::INVALID_TARGET => "cannot dig/place there",
                undermere_client::reject::NO_INVENTORY => "not in inventory",
                _ => "refused by server",
            };
            window.set_title(&format!("Undermere - {why}"));
            reject_flash = 90;
        } else if reject_flash > 0 {
            reject_flash -= 1;
            if reject_flash == 0 {
                window.set_title(&base_title);
            }
        }

        let game = &mut client.state.game;
        for (i, key) in [
            Key::Key1,
            Key::Key2,
            Key::Key3,
            Key::Key4,
            Key::Key5,
            Key::Key6,
            Key::Key7,
            Key::Key8,
            Key::Key9,
            Key::Key0,
        ]
        .iter()
        .enumerate()
        {
            if window.is_key_pressed(*key, minifb::KeyRepeat::No) {
                game.inventory.selected = i;
            }
        }
        if let Some((_, sy)) = window.get_scroll_wheel() {
            if sy > 0.0 {
                game.inventory.selected = (game.inventory.selected + 9) % 10;
            } else if sy < 0.0 {
                game.inventory.selected = (game.inventory.selected + 1) % 10;
            }
        }
        let (pcx0, pcy0) = game.player.center();
        let target_x = pcx0 + game.player.vx * 0.35 - VIEW_W as f32 / 2.0;
        let target_y = pcy0 + game.player.vy * 0.12 - VIEW_H as f32 / 2.0 - 2.5;
        cam_x += (target_x - cam_x) * 0.12;
        cam_y += (target_y - cam_y) * 0.10;
        let (mx, my) = window.get_mouse_pos(MouseMode::Clamp).unwrap_or((0.0, 0.0));
        let mouse_wx = cam_x + mx / PX as f32;
        let mouse_wy = cam_y + my / PX as f32;
        let input = Input {
            left: window.is_key_down(Key::A) || window.is_key_down(Key::Left),
            right: window.is_key_down(Key::D) || window.is_key_down(Key::Right),
            jump: window.is_key_down(Key::Space) || window.is_key_down(Key::W),
            dig: if window.get_mouse_down(MouseButton::Left) {
                Some((mouse_wx.floor() as i32, mouse_wy.floor() as i32))
            } else {
                None
            },
            place: if window.get_mouse_down(MouseButton::Right) {
                Some((mouse_wx.floor() as i32, mouse_wy.floor() as i32))
            } else {
                None
            },
            // Wall placement, attack and crafting have no wire
            // form in the phase 1 protocol yet.
            ..Default::default()
        };
        let selected = game.inventory.slots[game.inventory.selected].map(|(tile, _)| tile);
        client.send_input(&net_input_from(&input, selected));

        let rgb = render_rgb(&client.state.game, cam_x, cam_y, VIEW_W, VIEW_H, PX);
        for (i, px) in buffer.iter_mut().enumerate() {
            let o = i * 3;
            *px = ((rgb[o] as u32) << 16) | ((rgb[o + 1] as u32) << 8) | rgb[o + 2] as u32;
        }
        window
            .update_with_buffer(&buffer, VIEW_W * PX, VIEW_H * PX)
            .expect("draw");
    }
}
