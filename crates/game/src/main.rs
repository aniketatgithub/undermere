//! Undermere client: window + input over the deterministic core simulation.
//! Rendering uses the core software renderer, so what you see in game is
//! exactly what the headless demo and tests render.

use minifb::{Key, MouseButton, MouseMode, Window, WindowOptions};
use undermere_core::{render_rgb, Game, Input};

const VIEW_W: usize = 64;
const VIEW_H: usize = 36;
const PX: usize = 20;

fn main() {
    let seed: u64 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(20261216);
    let mut game = Game::new(seed, 2400, 600);
    game.tick = undermere_core::DAY_LENGTH_TICKS * 3 / 8; // morning
    let mut window = Window::new(
        "Undermere - A/D move, Space jump, LMB dig/attack, RMB place, Shift+RMB back wall, 1-0 hotbar, F5 save, F9 load",
        VIEW_W * PX,
        VIEW_H * PX,
        WindowOptions::default(),
    )
    .expect("create window");
    window.set_target_fps(60);
    let mut buffer = vec![0u32; VIEW_W * PX * VIEW_H * PX];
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
            if window.is_key_pressed(*key, minifb::KeyRepeat::No) {
                game.inventory.selected = i;
            }
        }
        if window.is_key_pressed(Key::F5, minifb::KeyRepeat::No) {
            let _ = std::fs::write("undermere-save.bin", game.world.save());
        }
        if window.is_key_pressed(Key::F9, minifb::KeyRepeat::No) {
            if let Ok(bytes) = std::fs::read("undermere-save.bin") {
                if let Some(world) = undermere_core::World::load(&bytes) {
                    let (sx, sy) = world.spawn();
                    game.world = world;
                    game.player = undermere_core::Body::new(sx - 0.4, sy, 0.8, 1.8);
                }
            }
        }
        let (pcx, pcy) = game.player.center();
        let cam_x = pcx - VIEW_W as f32 / 2.0;
        let cam_y = pcy - VIEW_H as f32 / 2.0 - 2.5;
        let (mx, my) = window.get_mouse_pos(MouseMode::Clamp).unwrap_or((0.0, 0.0));
        let mouse_wx = cam_x + mx / PX as f32;
        let mouse_wy = cam_y + my / PX as f32;
        let left = window.get_mouse_down(MouseButton::Left);
        let input = Input {
            left: window.is_key_down(Key::A) || window.is_key_down(Key::Left),
            right: window.is_key_down(Key::D) || window.is_key_down(Key::Right),
            jump: window.is_key_down(Key::Space) || window.is_key_down(Key::W),
            dig: if left {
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
            attack: if left
                && !game
                    .world
                    .solid_at(mouse_wx.floor() as i32, mouse_wy.floor() as i32)
            {
                Some((mouse_wx, mouse_wy))
            } else {
                None
            },
        };
        game.step(input, 1.0 / 60.0);
        let (pcx, pcy) = game.player.center();
        let rgb = render_rgb(
            &game,
            pcx - VIEW_W as f32 / 2.0,
            pcy - VIEW_H as f32 / 2.0 - 2.5,
            VIEW_W,
            VIEW_H,
            PX,
        );
        for (i, px) in buffer.iter_mut().enumerate() {
            let o = i * 3;
            *px = ((rgb[o] as u32) << 16) | ((rgb[o + 1] as u32) << 8) | rgb[o + 2] as u32;
        }
        window
            .update_with_buffer(&buffer, VIEW_W * PX, VIEW_H * PX)
            .expect("draw");
    }
}
