//! Bot clients over real sockets: join, dig, chunk subscription
//! isolation, and malformed-input rejection (multiplayer phase 1
//! acceptance criteria from issue #21).

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use undermere_core::net::{chunks_in_radius, ChunkCoord};
use undermere_core::{Tile, World, REACH};
use undermere_server::{
    encode_input, encode_join, parse_server_message, reject, serve_ticks, NetInput, ServerConfig,
    ServerMessage, PROTOCOL_VERSION,
};

const SEED: u64 = 7;
const WIDTH: usize = 256;
const HEIGHT: usize = 128;

fn start_server(view_radius: i32) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let config = ServerConfig {
        seed: SEED,
        width: WIDTH,
        height: HEIGHT,
        view_radius,
        // Faster than real time so digs and walks finish quickly;
        // the simulated step stays 1/60s.
        tick_duration: Duration::from_micros(500),
        max_players: 8,
    };
    std::thread::spawn(move || {
        let _ = serve_ticks(listener, config, Some(2_000_000));
    });
    port
}

struct Bot {
    stream: TcpStream,
    buf: Vec<u8>,
}

impl Bot {
    fn connect(port: u16) -> Bot {
        let stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_millis(200)))
            .unwrap();
        Bot {
            stream,
            buf: Vec::new(),
        }
    }

    fn send(&mut self, bytes: &[u8]) {
        self.stream.write_all(bytes).unwrap();
    }

    /// Next server message, or None if none arrives within `wait`.
    fn next_message(&mut self, wait: Duration) -> Option<ServerMessage> {
        let deadline = Instant::now() + wait;
        loop {
            if self.buf.len() >= 4 {
                let len = u32::from_le_bytes(self.buf[0..4].try_into().unwrap()) as usize;
                if self.buf.len() >= 4 + len {
                    let payload: Vec<u8> = self.buf.drain(..4 + len).skip(4).collect();
                    return parse_server_message(&payload);
                }
            }
            if Instant::now() >= deadline {
                return None;
            }
            let mut chunk = [0u8; 8192];
            match self.stream.read(&mut chunk) {
                Ok(0) => return None,
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(_) => {
                    if Instant::now() >= deadline {
                        return None;
                    }
                }
            }
        }
    }

    /// Join and drain the welcome plus the initial baseline deltas.
    /// Returns (spawn_x, spawn_y, initial delta count).
    fn join(&mut self, name: &str) -> (f32, f32, usize) {
        self.send(&encode_join(PROTOCOL_VERSION, name));
        let mut spawn = None;
        let mut deltas = 0;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            match self.next_message(Duration::from_millis(500)) {
                Some(ServerMessage::Welcome {
                    seed,
                    width,
                    height,
                    spawn_x,
                    spawn_y,
                    ..
                }) => {
                    assert_eq!(seed, SEED);
                    assert_eq!((width as usize, height as usize), (WIDTH, HEIGHT));
                    spawn = Some((spawn_x, spawn_y));
                }
                Some(ServerMessage::Delta(delta)) => {
                    assert!(delta.is_empty(), "fresh world baseline delta must be empty");
                    deltas += 1;
                }
                Some(ServerMessage::Position { .. }) => {
                    if spawn.is_some() && deltas > 0 {
                        break;
                    }
                }
                other => panic!("unexpected join message: {other:?}"),
            }
        }
        let (sx, sy) = spawn.expect("no welcome");
        (sx, sy, deltas)
    }

    /// Wait until a delta for `chunk` containing a change to `tile`
    /// at tile (tx, ty) arrives; panics on timeout.
    fn wait_for_cell_delta(&mut self, tx: i32, ty: i32, tile: Tile) -> u64 {
        let chunk = ChunkCoord::of_tile(tx, ty);
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if let Some(ServerMessage::Delta(delta)) = self.next_message(Duration::from_millis(500))
            {
                if delta.chunk != chunk {
                    continue;
                }
                for change in &delta.changes {
                    if delta.chunk.cell_tile(change.index) == Some((tx, ty))
                        && change.state.tile == tile
                    {
                        return delta.tick;
                    }
                }
            }
        }
        panic!("no delta for cell ({tx}, {ty}) -> {tile:?}");
    }
}

/// A diggable tile within reach of spawn, from the locally generated
/// baseline world (the same world the client generates at join).
fn diggable_near_spawn(sx: f32, sy: f32) -> (i32, i32) {
    let world = World::generate(SEED, WIDTH, HEIGHT);
    let (cx, cy) = (sx, sy + 0.9);
    let mut best: Option<(i32, i32, f32)> = None;
    for ty in 0..HEIGHT as i32 {
        for tx in 0..WIDTH as i32 {
            let tile = world.get(tx, ty);
            if tile == Tile::Air || !tile.hardness().is_finite() {
                continue;
            }
            // Not inside the player body, so the test can place a
            // block back into the dug cell.
            let overlaps_body = (tx as f32) < sx + 0.4
                && (tx as f32 + 1.0) > sx - 0.4
                && (ty as f32) < sy + 1.8
                && (ty as f32 + 1.0) > sy;
            if overlaps_body {
                continue;
            }
            let dist = (tx as f32 + 0.5 - cx).hypot(ty as f32 + 0.5 - cy);
            if dist <= REACH - 1.0 && best.map(|(_, _, d)| dist < d).unwrap_or(true) {
                best = Some((tx, ty, dist));
            }
        }
    }
    let (tx, ty, _) = best.expect("no diggable tile near spawn");
    (tx, ty)
}

/// An air cell near spawn where placing is legal: adjacent to a
/// non-air tile other than the dug one, within reach, not inside
/// the player body. Closest to the player centre wins.
fn placeable_near_spawn(sx: f32, sy: f32, dug: (i32, i32)) -> (i32, i32) {
    let world = World::generate(SEED, WIDTH, HEIGHT);
    let (cx, cy) = (sx, sy + 0.9);
    let mut best: Option<(i32, i32, f32)> = None;
    for ty in 0..HEIGHT as i32 {
        for tx in 0..WIDTH as i32 {
            if world.get(tx, ty) != Tile::Air || (tx, ty) == dug {
                continue;
            }
            let adjacent = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                (tx + dx, ty + dy) != dug && world.get(tx + dx, ty + dy) != Tile::Air
            });
            let overlaps_body = (tx as f32) < sx + 0.4
                && (tx as f32 + 1.0) > sx - 0.4
                && (ty as f32) < sy + 2.8
                && (ty as f32 + 1.0) > sy;
            let dist = (tx as f32 + 0.5 - cx).hypot(ty as f32 + 0.5 - cy);
            if adjacent
                && !overlaps_body
                && dist <= REACH - 1.5
                && best.map(|(_, _, d)| dist < d).unwrap_or(true)
            {
                best = Some((tx, ty, dist));
            }
        }
    }
    let (tx, ty, _) = best.expect("no placeable cell near spawn");
    (tx, ty)
}

#[test]
fn bot_joins_digs_and_sees_its_delta() {
    let port = start_server(1);
    let mut bot = Bot::connect(port);
    let (sx, sy, deltas) = bot.join("digger");
    let expected = chunks_in_radius(
        sx.floor() as i32,
        (sy + 0.9).floor() as i32,
        1,
        WIDTH,
        HEIGHT,
    )
    .len();
    assert_eq!(deltas, expected, "one baseline delta per subscribed chunk");

    // Out-of-reach dig is refused and changes nothing.
    bot.send(&encode_input(&NetInput {
        dig: Some((2, 2)),
        ..Default::default()
    }));
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut rejected = false;
    while Instant::now() < deadline && !rejected {
        match bot.next_message(Duration::from_millis(500)) {
            Some(ServerMessage::Reject(reason)) => {
                assert_eq!(reason, reject::OUT_OF_REACH);
                rejected = true;
            }
            Some(ServerMessage::Delta(delta)) => {
                assert!(delta.is_empty(), "out-of-reach dig changed the world");
            }
            _ => {}
        }
    }
    assert!(rejected, "out-of-reach dig was not rejected");

    // Dig a real tile: the delta comes back with the cell cleared.
    let (tx, ty) = diggable_near_spawn(sx, sy);
    bot.send(&encode_input(&NetInput {
        dig: Some((tx, ty)),
        ..Default::default()
    }));
    let tick = bot.wait_for_cell_delta(tx, ty, Tile::Air);
    assert!(tick > 0);

    // Placing a tile the inventory holds (30 dirt at spawn) works;
    // placing one it does not hold is refused.
    let (px, py) = placeable_near_spawn(sx, sy, (tx, ty));
    bot.send(&encode_input(&NetInput {
        place: Some((px, py, Tile::Brick)),
        ..Default::default()
    }));
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut rejected = false;
    while Instant::now() < deadline && !rejected {
        if let Some(ServerMessage::Reject(reason)) = bot.next_message(Duration::from_millis(500)) {
            assert_eq!(reason, reject::NO_INVENTORY);
            rejected = true;
        }
    }
    assert!(rejected, "placing an unheld tile was not rejected");

    bot.send(&encode_input(&NetInput {
        place: Some((px, py, Tile::Dirt)),
        ..Default::default()
    }));
    bot.wait_for_cell_delta(px, py, Tile::Dirt);
}

#[test]
fn dig_delta_reaches_same_chunk_bot_not_distant_bot() {
    // Radius 0: each bot subscribes only to the chunk it stands in.
    let port = start_server(0);
    let mut digger = Bot::connect(port);
    let (sx, sy, _) = digger.join("digger");
    let mut neighbor = Bot::connect(port);
    neighbor.join("neighbor");
    let mut wanderer = Bot::connect(port);
    let (wx, _, _) = wanderer.join("wanderer");

    // The wanderer holds right until its authoritative position is
    // at least two chunks from spawn, then stops.
    wanderer.send(&encode_input(&NetInput {
        right: true,
        ..Default::default()
    }));
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut far = false;
    while Instant::now() < deadline && !far {
        if let Some(ServerMessage::Position { x, .. }) =
            wanderer.next_message(Duration::from_millis(500))
        {
            if (x - wx).abs() > 70.0 {
                far = true;
            }
        }
    }
    assert!(far, "wanderer never got two chunks from spawn");
    wanderer.send(&encode_input(&NetInput::default()));
    // Drain whatever streamed while walking. Position messages
    // arrive every tick, so drain for a bounded time, not to empty.
    let drain_until = Instant::now() + Duration::from_millis(500);
    while Instant::now() < drain_until {
        let _ = wanderer.next_message(Duration::from_millis(100));
    }

    let (tx, ty) = diggable_near_spawn(sx, sy);
    digger.send(&encode_input(&NetInput {
        dig: Some((tx, ty)),
        ..Default::default()
    }));
    digger.wait_for_cell_delta(tx, ty, Tile::Air);
    neighbor.wait_for_cell_delta(tx, ty, Tile::Air);

    // The distant bot must not receive that chunk's delta.
    let chunk = ChunkCoord::of_tile(tx, ty);
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if let Some(ServerMessage::Delta(delta)) = wanderer.next_message(Duration::from_millis(300))
        {
            assert_ne!(delta.chunk, chunk, "distant bot got the dig chunk delta");
        }
    }
}

#[test]
fn malformed_frames_and_version_mismatch_are_refused() {
    let port = start_server(1);

    // Oversized frame header: connection dropped, server unharmed.
    let mut bad = Bot::connect(port);
    bad.send(&u32::MAX.to_le_bytes());
    let mut byte = [0u8; 1];
    bad.stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    match bad.stream.read(&mut byte) {
        Ok(0) => {}
        Ok(n) => panic!("malformed client got {n} bytes back"),
        Err(e) => panic!("malformed client not dropped cleanly: {e}"),
    }

    // Garbage payload after a valid length: also dropped.
    let mut garbage = Bot::connect(port);
    garbage.send(&undermere_server::frame(&[0xff, 1, 2, 3]));
    garbage
        .stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    match garbage.stream.read(&mut byte) {
        Ok(0) => {}
        Ok(n) => panic!("garbage client got {n} bytes back"),
        Err(e) => panic!("garbage client not dropped cleanly: {e}"),
    }

    // Wrong protocol version: clean error message, then close.
    let mut old = Bot::connect(port);
    old.send(&encode_join(PROTOCOL_VERSION + 1, "oldtimer"));
    match old.next_message(Duration::from_secs(2)) {
        Some(ServerMessage::Error { message, .. }) => {
            assert!(message.contains("protocol version"), "{message}");
        }
        other => panic!("expected version error, got {other:?}"),
    }

    // And a well-behaved bot still joins and digs afterwards: the
    // malformed traffic changed nothing.
    let mut bot = Bot::connect(port);
    let (sx, sy, _) = bot.join("survivor");
    let (tx, ty) = diggable_near_spawn(sx, sy);
    bot.send(&encode_input(&NetInput {
        dig: Some((tx, ty)),
        ..Default::default()
    }));
    bot.wait_for_cell_delta(tx, ty, Tile::Air);
}
