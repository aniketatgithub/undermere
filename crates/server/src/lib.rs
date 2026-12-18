//! Headless authoritative server for Undermere: multiplayer phase 1
//! of `docs/MULTIPLAYER.md`.
//!
//! One process owns the one true [`World`] plus per-player state
//! (a [`Body`] and an [`Inventory`] for now). Clients send input
//! intent only, never positions or tile states; the server validates
//! reach, dig time and inventory with the same core rules
//! single-player uses, steps a fixed 60 Hz simulation, and streams
//! [`ChunkDelta`]s to each chunk's subscribers. Joining clients
//! generate the baseline world locally from the seed and dimensions
//! in the welcome message, so the server only sends differences: an
//! untouched subscribed chunk costs one empty 23-byte delta.
//!
//! Transport is TCP with length-prefixed frames (u32 little-endian
//! length, then payload), standard library only. Sockets and framing
//! live here; `undermere-core` stays deterministic and
//! dependency-free. Every byte from a client is untrusted: frame
//! sizes, name length, protocol version, input rate (one input
//! applied per player per tick) and subscribed-chunk count are all
//! capped, and malformed frames drop the connection without touching
//! the world.
//!
//! Wire messages, client to server:
//! - `0x01` join: protocol version (u16 LE), name length (u8), name
//! - `0x02` input: move flags (u8: left/right/jump), dig flag (u8)
//!   plus tile x/y (i32 LE) when set, place flag (u8) plus tile x/y
//!   and tile byte when set. The latest input is the player's held
//!   intent until replaced; it is applied at most once per tick.
//!
//! Server to client:
//! - `0x81` welcome: player id (u32), seed (u64), width/height
//!   (u32), spawn x/y (f32), server tick (u64), view radius (i32)
//! - `0x82` chunk delta: an encoded `ChunkDelta` (UNDP wire format)
//! - `0x83` reject: reason byte for a refused dig/place intent
//! - `0x84` position: server tick (u64), own body x/y (f32), sent
//!   every tick so clients (and bot tests) can see authoritative
//!   movement; entity snapshots for other players are a later
//!   slice (the v0.15 client renders own position only)
//! - `0x7f` error: code byte plus message, then the server closes
//!
//! Not yet (later phases): remote-player/enemies/drops sync,
//! persistence, passwords. (Graphical client net mode shipped in
//! v0.15, `crates/client`.) Digging gives the tile straight to
//! the digger's inventory instead of spawning a drop entity, and
//! leaves always drop; both simplify until drops are synced.

use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

use undermere_core::net::{
    chunks_in_radius, diff_cells, extract_chunk, CellState, ChunkCoord, ChunkDelta,
    DEFAULT_VIEW_RADIUS_CHUNKS,
};
use undermere_core::{
    approach, Body, Inventory, PickTier, Tile, Wall, World, AIR_ACCEL, GROUND_ACCEL,
    GROUND_FRICTION, JUMP_VELOCITY, PLACE_TIME, REACH, RUN_SPEED, SWING_TIME,
};

/// Wire protocol version negotiated in the join handshake. A mismatch
/// is a clean refusal, never a best-effort parse.
pub const PROTOCOL_VERSION: u16 = 1;
/// Largest accepted frame payload. Inputs are tens of bytes; anything
/// bigger is a broken or hostile client.
pub const MAX_FRAME_LEN: usize = 64 * 1024;
/// Hard cap on subscribed chunks per client, whatever radius the
/// operator configures: radius 3 is 49 chunks.
pub const MAX_SUBSCRIBED_CHUNKS: usize = 49;
/// Slow-consumer cap: a client whose unsent output grows past this is
/// dropped instead of buffering a whole world for one socket.
const MAX_OUT_BUFFER: usize = 4 * 1024 * 1024;
/// Fixed simulation step. The wall-clock tick duration is configurable
/// (tests run faster), the simulated step never changes.
const SIM_DT: f32 = 1.0 / 60.0;

const MSG_JOIN: u8 = 0x01;
const MSG_INPUT: u8 = 0x02;
const MSG_ERROR: u8 = 0x7f;
const MSG_WELCOME: u8 = 0x81;
const MSG_DELTA: u8 = 0x82;
const MSG_REJECT: u8 = 0x83;
const MSG_POSITION: u8 = 0x84;

/// Why a dig/place intent was refused.
pub mod reject {
    /// Target tile is beyond `REACH` of the server-side player.
    pub const OUT_OF_REACH: u8 = 1;
    /// Tile cannot be dug (air, bedrock) or placed there (occupied,
    /// no adjacent tile, inside a player).
    pub const INVALID_TARGET: u8 = 2;
    /// Placed tile is not in the server-side inventory.
    pub const NO_INVENTORY: u8 = 3;
}

/// Server configuration. Defaults: seed 7, the default 2400x600 world,
/// view radius 3 chunks, 60 Hz wall-clock ticks, 100 players.
#[derive(Clone, Debug)]
pub struct ServerConfig {
    pub seed: u64,
    pub width: usize,
    pub height: usize,
    pub view_radius: i32,
    pub tick_duration: Duration,
    pub max_players: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        ServerConfig {
            seed: 7,
            width: 2400,
            height: 600,
            view_radius: DEFAULT_VIEW_RADIUS_CHUNKS,
            tick_duration: Duration::from_micros(16_667),
            max_players: 100,
        }
    }
}

/// One tick of player intent, the wire form of the core `Input`
/// fields phase 1 supports. Clients never send positions.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NetInput {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    pub dig: Option<(i32, i32)>,
    /// Tile coordinate and tile to place from the player's inventory.
    pub place: Option<(i32, i32, Tile)>,
}

/// A decoded server-to-client message. Bot clients and the future
/// graphical client share this parser.
#[derive(Clone, Debug, PartialEq)]
pub enum ServerMessage {
    Welcome {
        player_id: u32,
        seed: u64,
        width: u32,
        height: u32,
        spawn_x: f32,
        spawn_y: f32,
        tick: u64,
        view_radius: i32,
    },
    Delta(ChunkDelta),
    Reject(u8),
    Position {
        tick: u64,
        x: f32,
        y: f32,
    },
    Error {
        code: u8,
        message: String,
    },
}

/// Wrap a payload in a length-prefixed frame.
pub fn frame(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + payload.len());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(payload);
    out
}

/// Build a framed join message.
pub fn encode_join(version: u16, name: &str) -> Vec<u8> {
    let name = &name.as_bytes()[..name.len().min(32)];
    let mut payload = vec![MSG_JOIN];
    payload.extend_from_slice(&version.to_le_bytes());
    payload.push(name.len() as u8);
    payload.extend_from_slice(name);
    frame(&payload)
}

/// Build a framed input message.
pub fn encode_input(input: &NetInput) -> Vec<u8> {
    let mut payload = vec![
        MSG_INPUT,
        (input.left as u8) | ((input.right as u8) << 1) | ((input.jump as u8) << 2),
    ];
    match input.dig {
        Some((x, y)) => {
            payload.push(1);
            payload.extend_from_slice(&x.to_le_bytes());
            payload.extend_from_slice(&y.to_le_bytes());
        }
        None => payload.push(0),
    }
    match input.place {
        Some((x, y, tile)) => {
            payload.push(1);
            payload.extend_from_slice(&x.to_le_bytes());
            payload.extend_from_slice(&y.to_le_bytes());
            payload.push(tile as u8);
        }
        None => payload.push(0),
    }
    frame(&payload)
}

/// Parse one server-to-client payload (without the length prefix).
/// Returns `None` on any malformed byte; never panics.
pub fn parse_server_message(payload: &[u8]) -> Option<ServerMessage> {
    let (&tag, rest) = payload.split_first()?;
    match tag {
        MSG_WELCOME => {
            if rest.len() != 4 + 8 + 4 + 4 + 4 + 4 + 8 + 4 {
                return None;
            }
            let u32_at = |i: usize| u32::from_le_bytes(rest[i..i + 4].try_into().unwrap());
            let f32_at = |i: usize| f32::from_le_bytes(rest[i..i + 4].try_into().unwrap());
            Some(ServerMessage::Welcome {
                player_id: u32_at(0),
                seed: u64::from_le_bytes(rest[4..12].try_into().unwrap()),
                width: u32_at(12),
                height: u32_at(16),
                spawn_x: f32_at(20),
                spawn_y: f32_at(24),
                tick: u64::from_le_bytes(rest[28..36].try_into().unwrap()),
                view_radius: u32_at(36) as i32,
            })
        }
        MSG_DELTA => ChunkDelta::decode(rest).ok().map(ServerMessage::Delta),
        MSG_REJECT => (rest.len() == 1).then_some(ServerMessage::Reject(rest[0])),
        MSG_POSITION => {
            if rest.len() != 16 {
                return None;
            }
            Some(ServerMessage::Position {
                tick: u64::from_le_bytes(rest[0..8].try_into().unwrap()),
                x: f32::from_le_bytes(rest[8..12].try_into().unwrap()),
                y: f32::from_le_bytes(rest[12..16].try_into().unwrap()),
            })
        }
        MSG_ERROR => {
            let (&code, msg) = rest.split_first()?;
            Some(ServerMessage::Error {
                code,
                message: String::from_utf8_lossy(msg).into_owned(),
            })
        }
        _ => None,
    }
}

struct Client {
    stream: TcpStream,
    buf: Vec<u8>,
    out: Vec<u8>,
    joined: bool,
    id: u32,
    #[allow(dead_code)]
    name: String,
    body: Body,
    inventory: Inventory,
    pick: PickTier,
    subscribed: HashSet<ChunkCoord>,
    /// Latest held intent; applied at most once per tick, so a client
    /// flooding inputs cannot act faster than the tick rate.
    input: NetInput,
    dig_target: Option<(i32, i32)>,
    dig_progress: f32,
    swing_timer: f32,
    place_timer: f32,
    dead: bool,
}

impl Client {
    fn send(&mut self, payload: &[u8]) {
        if self.out.len() + payload.len() + 4 > MAX_OUT_BUFFER {
            self.dead = true;
            return;
        }
        self.out.extend_from_slice(&frame(payload));
    }

    fn send_error(&mut self, code: u8, message: &str) {
        let mut payload = vec![MSG_ERROR, code];
        payload.extend_from_slice(message.as_bytes());
        self.send(&payload);
        self.dead = true;
    }
}

struct Server {
    config: ServerConfig,
    world: World,
    /// The generated baseline every client reproduces locally; join
    /// and resubscribe deltas diff against it.
    baseline: World,
    clients: Vec<Client>,
    tick: u64,
    next_id: u32,
}

/// Run the server on an already-bound listener until the process is
/// stopped. The listener is switched to nonblocking.
pub fn serve(listener: TcpListener, config: ServerConfig) -> io::Result<()> {
    serve_ticks(listener, config, None)
}

/// Like [`serve`], but stops after `max_ticks` simulation ticks when
/// set. Tests use a short tick duration and a bounded tick count.
pub fn serve_ticks(
    listener: TcpListener,
    config: ServerConfig,
    max_ticks: Option<u64>,
) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let baseline = World::generate(config.seed, config.width, config.height);
    let world = baseline.clone();
    let mut server = Server {
        config,
        world,
        baseline,
        clients: Vec::new(),
        tick: 0,
        next_id: 1,
    };
    loop {
        let started = Instant::now();
        server.accept_pending(&listener);
        server.read_clients();
        server.step_tick();
        server.flush_clients();
        server.clients.retain(|c| !c.dead);
        if let Some(max) = max_ticks {
            if server.tick >= max {
                return Ok(());
            }
        }
        let elapsed = started.elapsed();
        if elapsed < server.config.tick_duration {
            std::thread::sleep(server.config.tick_duration - elapsed);
        }
    }
}

impl Server {
    fn view_radius(&self) -> i32 {
        // Cap the subscription whatever the operator asked for: a
        // modified client must not be able to stream the whole world,
        // and neither must a typo in the config.
        let mut radius = self.config.view_radius.max(0);
        while radius > 0 && ((2 * radius + 1) * (2 * radius + 1)) as usize > MAX_SUBSCRIBED_CHUNKS {
            radius -= 1;
        }
        radius
    }

    fn accept_pending(&mut self, listener: &TcpListener) {
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    let _ = stream.set_nonblocking(true);
                    let _ = stream.set_nodelay(true);
                    let (sx, sy) = self.world.spawn();
                    self.clients.push(Client {
                        stream,
                        buf: Vec::new(),
                        out: Vec::new(),
                        joined: false,
                        id: 0,
                        name: String::new(),
                        body: Body::new(sx - 0.4, sy, 0.8, 1.8),
                        inventory: Inventory::new(),
                        pick: PickTier::Starter,
                        subscribed: HashSet::new(),
                        input: NetInput::default(),
                        dig_target: None,
                        dig_progress: 0.0,
                        swing_timer: 0.0,
                        place_timer: 0.0,
                        dead: false,
                    });
                }
                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => break,
            }
        }
    }

    fn read_clients(&mut self) {
        let mut messages: Vec<(usize, Vec<u8>)> = Vec::new();
        for (index, client) in self.clients.iter_mut().enumerate() {
            let mut chunk = [0u8; 8192];
            // Bounded read per tick: one flooding socket cannot starve
            // the tick loop.
            for _ in 0..8 {
                match client.stream.read(&mut chunk) {
                    Ok(0) => {
                        client.dead = true;
                        break;
                    }
                    Ok(n) => client.buf.extend_from_slice(&chunk[..n]),
                    Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        client.dead = true;
                        break;
                    }
                }
            }
            // Split complete frames out of the buffer.
            loop {
                if client.buf.len() < 4 {
                    break;
                }
                let len = u32::from_le_bytes(client.buf[0..4].try_into().unwrap()) as usize;
                if len == 0 || len > MAX_FRAME_LEN {
                    client.dead = true;
                    break;
                }
                if client.buf.len() < 4 + len {
                    break;
                }
                let payload: Vec<u8> = client.buf.drain(..4 + len).skip(4).collect();
                messages.push((index, payload));
            }
            if client.buf.len() > MAX_FRAME_LEN + 4 {
                client.dead = true;
            }
        }
        for (index, payload) in messages {
            if index < self.clients.len() && !self.clients[index].dead {
                self.handle_message(index, &payload);
            }
        }
    }

    fn handle_message(&mut self, index: usize, payload: &[u8]) {
        let Some((&tag, rest)) = payload.split_first() else {
            self.clients[index].dead = true;
            return;
        };
        match tag {
            MSG_JOIN if !self.clients[index].joined => self.handle_join(index, rest),
            MSG_INPUT if self.clients[index].joined => match parse_input(rest) {
                Some(input) => self.clients[index].input = input,
                None => self.clients[index].dead = true,
            },
            _ => self.clients[index].dead = true,
        }
    }

    fn handle_join(&mut self, index: usize, rest: &[u8]) {
        if rest.len() < 3 {
            self.clients[index].dead = true;
            return;
        }
        let version = u16::from_le_bytes(rest[0..2].try_into().unwrap());
        let name_len = rest[2] as usize;
        if name_len == 0 || name_len > 32 || rest.len() != 3 + name_len {
            self.clients[index].dead = true;
            return;
        }
        let Ok(name) = std::str::from_utf8(&rest[3..]) else {
            self.clients[index].dead = true;
            return;
        };
        if version != PROTOCOL_VERSION {
            self.clients[index].send_error(
                1,
                &format!(
                    "protocol version {version} not supported, server speaks {PROTOCOL_VERSION}"
                ),
            );
            return;
        }
        if self.clients.iter().filter(|c| c.joined).count() >= self.config.max_players {
            self.clients[index].send_error(2, "server is full");
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        let (sx, sy) = self.world.spawn();
        let radius = self.view_radius();
        let mut payload = vec![MSG_WELCOME];
        payload.extend_from_slice(&id.to_le_bytes());
        payload.extend_from_slice(&self.config.seed.to_le_bytes());
        payload.extend_from_slice(&(self.config.width as u32).to_le_bytes());
        payload.extend_from_slice(&(self.config.height as u32).to_le_bytes());
        payload.extend_from_slice(&sx.to_le_bytes());
        payload.extend_from_slice(&sy.to_le_bytes());
        payload.extend_from_slice(&self.tick.to_le_bytes());
        payload.extend_from_slice(&radius.to_le_bytes());
        let client = &mut self.clients[index];
        client.joined = true;
        client.id = id;
        client.name = name.to_string();
        client.send(&payload);
        self.refresh_subscription(index);
    }

    /// Recompute a client's subscribed chunks from its server-side
    /// position and stream baseline deltas for newly entered chunks.
    /// Returns the newly entered set so the per-tick broadcast can
    /// skip chunks whose baseline delta already carries this tick.
    fn refresh_subscription(&mut self, index: usize) -> HashSet<ChunkCoord> {
        let (cx, cy) = self.clients[index].body.center();
        let wanted: HashSet<ChunkCoord> = chunks_in_radius(
            cx.floor() as i32,
            cy.floor() as i32,
            self.view_radius(),
            self.config.width,
            self.config.height,
        )
        .into_iter()
        .collect();
        let newly: HashSet<ChunkCoord> = wanted
            .difference(&self.clients[index].subscribed)
            .copied()
            .collect();
        let mut deltas = Vec::with_capacity(newly.len());
        for chunk in &newly {
            let before = extract_chunk(&self.baseline, *chunk);
            let after = extract_chunk(&self.world, *chunk);
            deltas.push(diff_cells(*chunk, self.tick, &before, &after));
        }
        let client = &mut self.clients[index];
        client.subscribed = wanted;
        for delta in deltas {
            let mut payload = vec![MSG_DELTA];
            payload.extend_from_slice(&delta.encode());
            client.send(&payload);
        }
        newly
    }

    fn step_tick(&mut self) {
        // Snapshot every subscribed chunk before anything moves, so
        // the tick's changes can be diffed and fanned out per chunk.
        let mut watched: HashSet<ChunkCoord> = HashSet::new();
        for client in &self.clients {
            if client.joined {
                watched.extend(client.subscribed.iter().copied());
            }
        }
        let before: HashMap<ChunkCoord, Vec<CellState>> = watched
            .iter()
            .map(|chunk| (*chunk, extract_chunk(&self.world, *chunk)))
            .collect();

        self.tick += 1;

        let player_bodies: Vec<Body> = self
            .clients
            .iter()
            .filter(|c| c.joined)
            .map(|c| c.body)
            .collect();
        for index in 0..self.clients.len() {
            if self.clients[index].joined && !self.clients[index].dead {
                self.step_player(index, &player_bodies);
            }
        }
        // Water and sand step regionally around players, like the
        // design doc scopes them; empty corners cost nothing.
        let centers: Vec<(i32, i32)> = self
            .clients
            .iter()
            .filter(|c| c.joined)
            .map(|c| {
                let (x, y) = c.body.center();
                (x as i32, y as i32)
            })
            .collect();
        for (x, y) in centers {
            self.world.step_water_region(x - 64, y - 40, x + 64, y + 40);
            self.world.step_sand_region(x - 64, y - 40, x + 64, y + 40);
        }

        // Stream newly entered chunks, then broadcast this tick's
        // changes to each changed chunk's subscribers.
        let mut newly_by_client: Vec<HashSet<ChunkCoord>> =
            vec![HashSet::new(); self.clients.len()];
        for (index, newly) in newly_by_client.iter_mut().enumerate() {
            if self.clients[index].joined && !self.clients[index].dead {
                *newly = self.refresh_subscription(index);
            }
        }
        for (chunk, cells_before) in &before {
            let cells_after = extract_chunk(&self.world, *chunk);
            let delta = diff_cells(*chunk, self.tick, cells_before, &cells_after);
            if delta.is_empty() {
                continue;
            }
            let mut payload = vec![MSG_DELTA];
            payload.extend_from_slice(&delta.encode());
            for (index, client) in self.clients.iter_mut().enumerate() {
                if client.joined
                    && client.subscribed.contains(chunk)
                    && !newly_by_client[index].contains(chunk)
                {
                    client.send(&payload);
                }
            }
        }

        // Authoritative own-position every tick.
        for client in &mut self.clients {
            if client.joined {
                let mut payload = vec![MSG_POSITION];
                payload.extend_from_slice(&self.tick.to_le_bytes());
                payload.extend_from_slice(&client.body.x.to_le_bytes());
                payload.extend_from_slice(&client.body.y.to_le_bytes());
                client.send(&payload);
            }
        }
    }

    fn step_player(&mut self, index: usize, player_bodies: &[Body]) {
        let input = self.clients[index].input;
        // Movement: same constants and body physics as single-player,
        // stepped from intent only. Positions are never accepted.
        {
            let client = &mut self.clients[index];
            let dir = (input.right as i32 - input.left as i32) as f32;
            if dir != 0.0 {
                let accel = if client.body.on_ground {
                    GROUND_ACCEL
                } else {
                    AIR_ACCEL
                };
                client.body.vx = approach(client.body.vx, dir * RUN_SPEED, accel * SIM_DT);
            } else if client.body.on_ground {
                client.body.vx = approach(client.body.vx, 0.0, GROUND_FRICTION * SIM_DT);
            } else {
                client.body.vx = approach(client.body.vx, 0.0, 6.0 * SIM_DT);
            }
            if input.jump && client.body.on_ground {
                client.body.vy = -JUMP_VELOCITY;
                client.body.on_ground = false;
            }
            client.swing_timer = (client.swing_timer - SIM_DT).max(0.0);
            client.place_timer = (client.place_timer - SIM_DT).max(0.0);
        }
        // Split borrows: body steps against the world.
        let mut body = self.clients[index].body;
        body.step(&self.world, SIM_DT);
        body.x = body.x.clamp(1.0, self.config.width as f32 - 2.0);
        body.y = body.y.min(self.config.height as f32 - 3.0);
        self.clients[index].body = body;

        if let Some((tx, ty)) = input.dig {
            self.apply_dig(index, tx, ty);
        } else {
            self.clients[index].dig_target = None;
            self.clients[index].dig_progress = 0.0;
        }
        if let Some((tx, ty, tile)) = input.place {
            self.apply_place(index, tx, ty, tile, player_bodies);
        }
    }

    fn in_reach(&self, index: usize, tx: i32, ty: i32) -> bool {
        let (px, py) = self.clients[index].body.center();
        (tx as f32 + 0.5 - px).hypot(ty as f32 + 0.5 - py) <= REACH
    }

    fn reject(&mut self, index: usize, reason: u8) {
        self.clients[index].send(&[MSG_REJECT, reason]);
    }

    /// Dig with single-player timing: one swing per `SWING_TIME`,
    /// progress from tile hardness and pick tier, so a client cannot
    /// insta-mine deepstone. The dug tile goes to the digger's
    /// inventory (drop entities arrive with phase 3).
    fn apply_dig(&mut self, index: usize, tx: i32, ty: i32) {
        if !self.in_reach(index, tx, ty) {
            self.reject(index, reject::OUT_OF_REACH);
            return;
        }
        let tile = self.world.get(tx, ty);
        if tile == Tile::Air {
            // Digging empty space knocks out the back wall, as in
            // single-player.
            let wall = self.world.get_wall(tx, ty);
            if wall == Wall::None {
                // Swinging at empty air: a no-op, as in
                // single-player, not a rejection.
                return;
            }
            if self.clients[index].swing_timer > 0.0 {
                return;
            }
            self.clients[index].swing_timer = SWING_TIME;
            self.world.set_wall(tx, ty, Wall::None);
            if let Some(drop) = wall.tile() {
                self.clients[index].inventory.add(drop, 1);
            }
            return;
        }
        if !tile.hardness().is_finite() {
            self.reject(index, reject::INVALID_TARGET);
            return;
        }
        let client = &mut self.clients[index];
        if client.dig_target != Some((tx, ty)) {
            client.dig_target = Some((tx, ty));
            client.dig_progress = 0.0;
        }
        if client.swing_timer > 0.0 {
            return;
        }
        client.swing_timer = SWING_TIME;
        client.dig_progress += SWING_TIME * 2.2 * client.pick.dig_multiplier();
        if client.dig_progress >= tile.hardness() {
            client.dig_progress = 0.0;
            client.dig_target = None;
            self.world.set(tx, ty, Tile::Air);
            let drop = if tile == Tile::Grass {
                Tile::Dirt
            } else {
                tile
            };
            self.clients[index].inventory.add(drop, 1);
        }
    }

    fn apply_place(&mut self, index: usize, tx: i32, ty: i32, tile: Tile, player_bodies: &[Body]) {
        if !self.in_reach(index, tx, ty) {
            self.reject(index, reject::OUT_OF_REACH);
            return;
        }
        if self.clients[index].place_timer > 0.0 {
            return;
        }
        let adjacent = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .any(|(dx, dy)| self.world.get(tx + dx, ty + dy) != Tile::Air);
        let overlaps_player = tile.solid()
            && player_bodies.iter().any(|b| {
                (tx as f32) < b.x + b.w
                    && (tx as f32 + 1.0) > b.x
                    && (ty as f32) < b.y + b.h
                    && (ty as f32 + 1.0) > b.y
            });
        if tile == Tile::Air
            || tile == Tile::Bedrock
            || self.world.get(tx, ty) != Tile::Air
            || !adjacent
            || overlaps_player
        {
            self.reject(index, reject::INVALID_TARGET);
            return;
        }
        if self.clients[index].inventory.count(tile) == 0 {
            self.reject(index, reject::NO_INVENTORY);
            return;
        }
        self.clients[index].inventory.remove(tile, 1);
        self.clients[index].place_timer = PLACE_TIME;
        self.world.set(tx, ty, tile);
        if let Some(i) = self.world.idx(tx, ty) {
            self.world.water[i] = 0;
        }
    }

    fn flush_clients(&mut self) {
        for client in &mut self.clients {
            while !client.out.is_empty() {
                match client.stream.write(&client.out) {
                    Ok(0) => {
                        client.dead = true;
                        break;
                    }
                    Ok(n) => {
                        client.out.drain(..n);
                    }
                    Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        client.dead = true;
                        break;
                    }
                }
            }
            // Error frames must reach the client before the close:
            // keep a dead client one extra flush if bytes remain and
            // the socket still accepts them. The retain in the main
            // loop runs after this, so a refused join still gets its
            // message on loopback-sized frames.
            if client.dead && !client.out.is_empty() {
                let _ = client.stream.set_nonblocking(false);
                let _ = client.stream.write_all(&client.out);
                client.out.clear();
            }
        }
    }
}

fn parse_input(rest: &[u8]) -> Option<NetInput> {
    let (&flags, rest) = rest.split_first()?;
    if flags & !0b111 != 0 {
        return None;
    }
    let mut input = NetInput {
        left: flags & 1 != 0,
        right: flags & 2 != 0,
        jump: flags & 4 != 0,
        dig: None,
        place: None,
    };
    let (&dig_flag, rest) = rest.split_first()?;
    let rest = match dig_flag {
        0 => rest,
        1 => {
            if rest.len() < 8 {
                return None;
            }
            input.dig = Some((
                i32::from_le_bytes(rest[0..4].try_into().unwrap()),
                i32::from_le_bytes(rest[4..8].try_into().unwrap()),
            ));
            &rest[8..]
        }
        _ => return None,
    };
    let (&place_flag, rest) = rest.split_first()?;
    let rest = match place_flag {
        0 => rest,
        1 => {
            if rest.len() < 9 {
                return None;
            }
            let tile_byte = rest[8];
            // Tile::from_u8 maps unknown bytes to Air; reject them
            // here instead of silently placing nothing.
            if tile_byte == 0 || tile_byte > Tile::Workbench as u8 {
                return None;
            }
            input.place = Some((
                i32::from_le_bytes(rest[0..4].try_into().unwrap()),
                i32::from_le_bytes(rest[4..8].try_into().unwrap()),
                Tile::from_u8(tile_byte),
            ));
            &rest[9..]
        }
        _ => return None,
    };
    rest.is_empty().then_some(input)
}
