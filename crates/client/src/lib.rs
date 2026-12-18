//! Network client logic for Undermere multiplayer: phase 2 of
//! `docs/MULTIPLAYER.md` (issue #22).
//!
//! The graphical client (`crates/game`) owns the window; this crate
//! owns everything testable without one: parsing the connect
//! flag/env, the TCP connection and length-prefixed framing, the
//! join handshake, generating the baseline world locally from the
//! welcome seed/dimensions, applying baseline and per-tick
//! [`ChunkDelta`]s to that world (dropping stale ticks per chunk),
//! tracking the authoritative own position, and surfacing reject
//! and error frames cleanly. Input is sent as held intent only
//! ([`NetInput`]); positions and tile states are never sent, which
//! is the anti-cheat boundary the design fixes.
//!
//! Deliberately not here yet (later slices of phase 2/3): own
//! movement prediction, remote-player interpolation (the server
//! does not send other players yet), and inventory/health sync
//! (the HUD inventory is the local starting mirror and will drift
//! as the server-side inventory changes). The client renders the
//! authoritative world and own position exactly as received: a
//! "dumb" client first, prediction after it works.
//!
//! The state machine ([`ClientState`]) is separate from the socket
//! ([`NetClient`]) so delta/stale/reject/error handling is unit
//! tested without a network, and the socket path is proven by the
//! two-client integration test in `tests/two_clients.rs`.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

use undermere_core::net::{apply_delta_to_world, ChunkCoord};
use undermere_core::{Game, Input, Tile};
use undermere_server::{
    encode_input, encode_join, parse_server_message, NetInput, ServerMessage, MAX_FRAME_LEN,
    PROTOCOL_VERSION,
};

/// Reject reason codes, re-exported so the graphical client can
/// label them without depending on the server crate directly.
pub use undermere_server::reject;

/// Environment variable naming the server to connect to
/// (`host:port`), the env alternative to `--connect`.
pub const CONNECT_ENV: &str = "UNDERMERE_CONNECT";
/// Environment variable naming the player, the env alternative to
/// `--name`.
pub const NAME_ENV: &str = "UNDERMERE_NAME";
/// Player name used when connecting without `--name`/`UNDERMERE_NAME`.
pub const DEFAULT_NAME: &str = "player";

/// Largest world dimension accepted from a welcome message. The
/// default world is 2400x600; this cap (with the cell cap below)
/// keeps a broken or hostile server from making the client try to
/// generate an unbounded world.
const MAX_WORLD_DIM: u32 = 8192;
/// Largest accepted world area in cells (default world: 1.44M).
const MAX_WORLD_CELLS: u64 = 16 * 1024 * 1024;
/// How long [`NetClient::connect`] waits for the welcome message.
const WELCOME_TIMEOUT: Duration = Duration::from_secs(15);
/// Relight at least this often (in server ticks) so day/night
/// grading tracks the authoritative tick even when no tile
/// changes; tile changes relight immediately.
const RELIGHT_INTERVAL_TICKS: u64 = 30;

/// Where to connect and as whom, from `--connect`/`--name` flags
/// or the `UNDERMERE_CONNECT`/`UNDERMERE_NAME` environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectOptions {
    /// Server address as `host:port`.
    pub addr: String,
    /// Player name sent in the join handshake (1..=32 bytes).
    pub name: String,
}

impl ConnectOptions {
    /// Parse connect options from command-line arguments (without
    /// the program name) plus optional environment fallbacks.
    /// Returns `Ok(None)` when no connect target is given, which
    /// is the single-player path. Positional arguments (the
    /// single-player seed) are ignored here; unknown `--flags`
    /// are an error so a typo does not silently start
    /// single-player. Flags win over the environment.
    pub fn parse(
        args: &[String],
        env_addr: Option<String>,
        env_name: Option<String>,
    ) -> Result<Option<ConnectOptions>, String> {
        let mut addr = env_addr.filter(|s| !s.trim().is_empty());
        let mut name = env_name.filter(|s| !s.trim().is_empty());
        let mut i = 0;
        while i < args.len() {
            let arg = &args[i];
            let (flag, inline) = match arg.split_once('=') {
                Some((flag, value)) if flag.starts_with("--") => (flag, Some(value.to_string())),
                _ => (arg.as_str(), None),
            };
            match flag {
                "--connect" | "--name" => {
                    let value = match inline {
                        Some(value) => value,
                        None => {
                            i += 1;
                            args.get(i)
                                .cloned()
                                .ok_or_else(|| format!("{flag} needs a value"))?
                        }
                    };
                    if flag == "--connect" {
                        addr = Some(value);
                    } else {
                        name = Some(value);
                    }
                }
                _ if flag.starts_with("--") => {
                    return Err(format!(
                        "unknown flag {flag} (expected --connect host:port [--name NAME], \
                         or a numeric seed for single-player)"
                    ));
                }
                _ => {} // positional: the single-player seed
            }
            i += 1;
        }
        let Some(addr) = addr else {
            return Ok(None);
        };
        let addr = addr.trim().to_string();
        if addr.is_empty() || !addr.contains(':') {
            return Err(format!("connect address must be host:port, got {addr:?}"));
        }
        let name = name.unwrap_or_else(|| DEFAULT_NAME.to_string());
        let name = name.trim().to_string();
        if name.is_empty() || name.len() > 32 {
            return Err("player name must be 1..=32 bytes".to_string());
        }
        Ok(Some(ConnectOptions { addr, name }))
    }

    /// [`ConnectOptions::parse`] reading the real environment.
    pub fn from_args_and_env(args: &[String]) -> Result<Option<ConnectOptions>, String> {
        ConnectOptions::parse(
            args,
            std::env::var(CONNECT_ENV).ok(),
            std::env::var(NAME_ENV).ok(),
        )
    }
}

/// Convert one tick of local input intent to the wire form.
/// `selected` is the hotbar tile a place intent would put down;
/// without one the place intent is dropped rather than guessed.
/// Wall placement, attack and crafting have no wire form in the
/// phase 1 protocol and are ignored in net mode for now.
pub fn net_input_from(input: &Input, selected: Option<Tile>) -> NetInput {
    NetInput {
        left: input.left,
        right: input.right,
        jump: input.jump,
        dig: input.dig,
        place: match (input.place, selected) {
            (Some((x, y)), Some(tile)) if tile != Tile::Air => Some((x, y, tile)),
            _ => None,
        },
    }
}

/// What one applied server message (or one poll) changed. The
/// graphical client uses this to flash rejects and to exit
/// cleanly on errors; tests assert on it directly.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClientEvents {
    /// Chunk deltas applied to the world.
    pub deltas_applied: usize,
    /// Cells whose value actually changed across those deltas.
    pub cells_changed: usize,
    /// Deltas dropped because a newer tick for that chunk was
    /// already applied.
    pub stale_dropped: usize,
    /// Authoritative own-position updates applied.
    pub position_updates: usize,
    /// Reject reason codes received (see `undermere_server::reject`).
    pub rejects: Vec<u8>,
    /// Terminal error: an error frame from the server, a malformed
    /// frame, or a closed connection. The client should show it
    /// and exit; the state is not usable afterwards.
    pub error: Option<String>,
}

impl ClientEvents {
    fn merge(&mut self, other: ClientEvents) {
        self.deltas_applied += other.deltas_applied;
        self.cells_changed += other.cells_changed;
        self.stale_dropped += other.stale_dropped;
        self.position_updates += other.position_updates;
        self.rejects.extend(other.rejects);
        if self.error.is_none() {
            self.error = other.error;
        }
    }
}

/// The client's view of the authoritative world: a [`Game`] whose
/// world and player are driven entirely by server messages, never
/// stepped locally. Rendering reads it exactly like single-player,
/// which is what makes the dumb client honest: what is on screen
/// is what the server sent.
pub struct ClientState {
    /// Authoritative world + own player, for rendering. `tick`
    /// tracks the server tick; `inventory` is only the local
    /// starting mirror (not synced yet, see crate docs).
    pub game: Game,
    /// Player id assigned by the server.
    pub player_id: u32,
    /// Subscription radius in chunks the server announced.
    pub view_radius: i32,
    /// Most recent reject reason, for display.
    pub last_reject: Option<u8>,
    /// Total rejects received this session.
    pub reject_count: u64,
    /// Total chunk deltas applied this session (baseline included).
    pub deltas_applied: u64,
    /// Terminal error once set; further messages are ignored.
    pub error: Option<String>,
    /// Newest applied delta tick per chunk, for stale dropping.
    last_delta_tick: HashMap<ChunkCoord, u64>,
    /// Server tick at the last relight.
    last_relight_tick: u64,
}

impl ClientState {
    /// Build the state from a welcome message: generate the
    /// baseline world locally from the seed/dimensions (worldgen
    /// is deterministic, so this is the same world the server
    /// diffs against) and put the player at the announced spawn.
    /// Baseline deltas then bring it to the server's current
    /// state. Absurd dimensions or spawn values are refused
    /// instead of generating an unbounded world.
    pub fn from_welcome(message: &ServerMessage) -> Result<ClientState, String> {
        let ServerMessage::Welcome {
            player_id,
            seed,
            width,
            height,
            spawn_x,
            spawn_y,
            tick,
            view_radius,
        } = *message
        else {
            return Err("first server message was not a welcome".to_string());
        };
        if width == 0
            || height == 0
            || width > MAX_WORLD_DIM
            || height > MAX_WORLD_DIM
            || u64::from(width) * u64::from(height) > MAX_WORLD_CELLS
        {
            return Err(format!(
                "server announced an unsupported world size {width}x{height}"
            ));
        }
        if !spawn_x.is_finite()
            || !spawn_y.is_finite()
            || spawn_x < 0.0
            || spawn_y < 0.0
            || spawn_x > width as f32
            || spawn_y > height as f32
        {
            return Err(format!(
                "server announced an out-of-world spawn ({spawn_x}, {spawn_y})"
            ));
        }
        let mut game = Game::new(seed, width as usize, height as usize);
        // The server's body for this player: same size and offset
        // from spawn as single-player and the server both use.
        game.player = undermere_core::Body::new(spawn_x - 0.4, spawn_y, 0.8, 1.8);
        game.tick = tick;
        let mut state = ClientState {
            game,
            player_id,
            view_radius,
            last_reject: None,
            reject_count: 0,
            deltas_applied: 0,
            error: None,
            last_delta_tick: HashMap::new(),
            last_relight_tick: tick,
        };
        state.relight();
        Ok(state)
    }

    /// Apply one server message to the authoritative view.
    /// Deltas older than the last applied tick for their chunk
    /// are dropped (equal ticks apply: a resubscribe baseline can
    /// carry the same tick as the last per-tick delta, and full
    /// cell state makes re-applying idempotent). A malformed
    /// delta or a second welcome is a terminal protocol error,
    /// never a partial apply: `apply_delta_to_world` validates
    /// every cell before writing any.
    pub fn apply_message(&mut self, message: ServerMessage) -> ClientEvents {
        let mut events = ClientEvents::default();
        if self.error.is_some() {
            events.error = self.error.clone();
            return events;
        }
        match message {
            ServerMessage::Welcome { .. } => {
                self.fail(&mut events, "server sent a second welcome".to_string());
            }
            ServerMessage::Delta(delta) => {
                if let Some(&last) = self.last_delta_tick.get(&delta.chunk) {
                    if delta.tick < last {
                        events.stale_dropped += 1;
                        return events;
                    }
                }
                match apply_delta_to_world(&mut self.game.world, &delta) {
                    Ok(changed) => {
                        self.last_delta_tick.insert(delta.chunk, delta.tick);
                        self.deltas_applied += 1;
                        events.deltas_applied += 1;
                        events.cells_changed += changed;
                        if changed > 0 {
                            self.relight();
                        }
                    }
                    Err(e) => {
                        self.fail(
                            &mut events,
                            format!("server sent an invalid chunk delta: {e}"),
                        );
                    }
                }
            }
            ServerMessage::Reject(reason) => {
                self.last_reject = Some(reason);
                self.reject_count += 1;
                events.rejects.push(reason);
            }
            ServerMessage::Position { tick, x, y } => {
                // TCP is ordered, but never let an older position
                // move the player backwards in time.
                if tick < self.game.tick {
                    return events;
                }
                if !x.is_finite() || !y.is_finite() {
                    self.fail(
                        &mut events,
                        "server sent a non-finite player position".to_string(),
                    );
                    return events;
                }
                // Velocity is not on the wire; derive it from
                // consecutive authoritative positions so the
                // renderer's walk cycle and facing work. This is
                // display state only, never fed back into intent.
                let dticks = tick - self.game.tick;
                if dticks > 0 && dticks <= 600 {
                    let dt = dticks as f32 / 60.0;
                    self.game.player.vx = (x - self.game.player.x) / dt;
                    self.game.player.vy = (y - self.game.player.y) / dt;
                    self.game.player.on_ground = self.game.player.vy.abs() < 1.0;
                }
                self.game.player.x = x;
                self.game.player.y = y;
                self.game.tick = tick;
                events.position_updates += 1;
                if tick.saturating_sub(self.last_relight_tick) >= RELIGHT_INTERVAL_TICKS {
                    self.relight();
                }
            }
            ServerMessage::Error { code, message } => {
                self.fail(&mut events, format!("server error {code}: {message}"));
            }
        }
        events
    }

    fn fail(&mut self, events: &mut ClientEvents, message: String) {
        self.error = Some(message.clone());
        events.error = Some(message);
    }

    /// Regional relight around the player at the authoritative
    /// tick's sky level. Light is derived state and never synced;
    /// this is the same regional relight single-player runs.
    fn relight(&mut self) {
        let (px, py) = self.game.player.center();
        let sky = self.game.sky_light();
        self.game
            .world
            .recompute_light_region(sky, px as i32, py as i32, 110, 75);
        self.last_relight_tick = self.game.tick;
    }
}

/// A connected net client: socket plus [`ClientState`]. Connect
/// blocks until the welcome arrives (or the server refuses with
/// an error frame, which is returned as the error message);
/// afterwards [`NetClient::poll`] is nonblocking and meant to be
/// called once per rendered frame, and
/// [`NetClient::send_input`] sends the held intent for that frame.
pub struct NetClient {
    stream: TcpStream,
    buf: Vec<u8>,
    out: Vec<u8>,
    /// The authoritative view; render `state.game`.
    pub state: ClientState,
    /// Set once the connection is closed or a terminal error was
    /// reported, so poll keeps reporting it instead of spinning.
    closed: bool,
}

impl NetClient {
    /// Connect to `addr` (`host:port`), join as `name`, generate
    /// the baseline world from the welcome, and return ready to
    /// poll for baseline deltas. A server refusal (protocol
    /// version, full server) comes back as an `io::Error` carrying
    /// the server's message, so the caller can show it and exit
    /// cleanly instead of panicking.
    pub fn connect(addr: &str, name: &str) -> io::Result<NetClient> {
        let socket_addr = addr.to_socket_addrs()?.next().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "address did not resolve")
        })?;
        let mut stream = TcpStream::connect_timeout(&socket_addr, WELCOME_TIMEOUT)?;
        let _ = stream.set_nodelay(true);
        stream.set_read_timeout(Some(WELCOME_TIMEOUT))?;
        stream.write_all(&encode_join(PROTOCOL_VERSION, name))?;

        // Read frames until the welcome (or an error refusal).
        // Baseline deltas follow the welcome and stay buffered for
        // the first poll.
        let mut buf: Vec<u8> = Vec::new();
        let state = loop {
            let payloads = drain_frames(&mut buf).map_err(invalid_data)?;
            let mut welcomed = None;
            // Frames that arrived in the same read after the
            // welcome (baseline deltas, positions) are re-queued
            // in order for the first poll.
            let mut leftover: Vec<u8> = Vec::new();
            for payload in payloads {
                match parse_server_message(&payload) {
                    Some(message @ ServerMessage::Welcome { .. }) if welcomed.is_none() => {
                        welcomed = Some(ClientState::from_welcome(&message).map_err(invalid_data)?);
                    }
                    Some(ServerMessage::Error { code, message }) if welcomed.is_none() => {
                        return Err(invalid_data(format!("server error {code}: {message}")));
                    }
                    Some(_) if welcomed.is_none() => {
                        return Err(invalid_data(
                            "server sent data before the welcome".to_string(),
                        ));
                    }
                    Some(_) => leftover.extend_from_slice(&undermere_server::frame(&payload)),
                    None => {
                        return Err(invalid_data("server sent a malformed frame".to_string()));
                    }
                }
            }
            if let Some(state) = welcomed {
                leftover.extend_from_slice(&buf);
                buf = leftover;
                break state;
            }
            let mut chunk = [0u8; 8192];
            match stream.read(&mut chunk) {
                Ok(0) => {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "server closed the connection during join",
                    ));
                }
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(e) => return Err(e),
            }
        };
        stream.set_read_timeout(None)?;
        stream.set_nonblocking(true)?;
        Ok(NetClient {
            stream,
            buf,
            out: Vec::new(),
            state,
            closed: false,
        })
    }

    /// Send the held input intent for this frame. The server
    /// applies at most one input per player per tick and keeps
    /// the latest as held intent, so sending every rendered frame
    /// is the intended rate; a cleared intent (mouse released)
    /// stops a held dig. Write backpressure is buffered and
    /// flushed on the next poll/send; a dead connection surfaces
    /// as the poll error, not a panic here.
    pub fn send_input(&mut self, input: &NetInput) {
        if input.left && !input.right {
            self.state.game.facing = -1.0;
        } else if input.right && !input.left {
            self.state.game.facing = 1.0;
        }
        self.out.extend_from_slice(&encode_input(input));
        self.flush_out();
    }

    /// Read and apply every server message currently available,
    /// without blocking. Call once per frame before rendering.
    /// Terminal conditions (error frame, malformed frame, closed
    /// connection) are reported in the returned events and stick:
    /// later polls keep returning the same error.
    pub fn poll(&mut self) -> ClientEvents {
        let mut events = ClientEvents::default();
        if let Some(error) = &self.state.error {
            events.error = Some(error.clone());
            return events;
        }
        if self.closed {
            events.error = Some("connection closed".to_string());
            return events;
        }
        self.flush_out();
        // Bounded reads per poll, mirroring the server: one frame
        // of rendering never waits on an unbounded stream.
        let mut chunk = [0u8; 8192];
        for _ in 0..64 {
            match self.stream.read(&mut chunk) {
                Ok(0) => {
                    self.closed = true;
                    break;
                }
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) => {
                    self.closed = true;
                    events.error = Some(format!("connection lost: {e}"));
                    break;
                }
            }
        }
        match drain_frames(&mut self.buf) {
            Ok(payloads) => {
                for payload in payloads {
                    match parse_server_message(&payload) {
                        Some(message) => events.merge(self.state.apply_message(message)),
                        None => {
                            self.closed = true;
                            events.error = Some("server sent a malformed frame".to_string());
                            break;
                        }
                    }
                    if events.error.is_some() {
                        self.closed = true;
                        break;
                    }
                }
            }
            Err(message) => {
                self.closed = true;
                events.error = Some(message);
            }
        }
        if events.error.is_none() && self.closed {
            events.error = Some("server closed the connection".to_string());
        }
        if let Some(error) = &events.error {
            if self.state.error.is_none() {
                self.state.error = Some(error.clone());
            }
        }
        events
    }

    fn flush_out(&mut self) {
        while !self.out.is_empty() {
            match self.stream.write(&self.out) {
                Ok(0) => break,
                Ok(n) => {
                    self.out.drain(..n);
                }
                Err(_) => break,
            }
        }
        // Held intent is replaceable: if the socket is backed up
        // past a second of inputs, drop the stale ones instead of
        // growing without bound. The next frame re-sends current
        // intent.
        if self.out.len() > 64 * 1024 {
            self.out.clear();
        }
    }
}

fn invalid_data(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Split complete length-prefixed frames out of `buf`, leaving a
/// partial tail in place. Oversized or empty frames are a
/// protocol error: server frames are tens of bytes to ~5 KB (a
/// full-chunk delta), far under the shared frame cap.
fn drain_frames(buf: &mut Vec<u8>) -> Result<Vec<Vec<u8>>, String> {
    let mut payloads = Vec::new();
    loop {
        if buf.len() < 4 {
            break;
        }
        let len = u32::from_le_bytes(buf[0..4].try_into().unwrap()) as usize;
        if len == 0 || len > MAX_FRAME_LEN {
            return Err(format!("server sent an invalid frame length {len}"));
        }
        if buf.len() < 4 + len {
            break;
        }
        let payload: Vec<u8> = buf.drain(..4 + len).skip(4).collect();
        payloads.push(payload);
    }
    Ok(payloads)
}

#[cfg(test)]
mod tests {
    use super::*;
    use undermere_core::net::{CellChange, CellState, ChunkDelta};
    use undermere_core::Wall;

    fn welcome(seed: u64, width: u32, height: u32, tick: u64) -> ServerMessage {
        // Spawn at the generated world's real spawn so the state
        // matches what a server would announce.
        let world = undermere_core::World::generate(seed, width as usize, height as usize);
        let (spawn_x, spawn_y) = world.spawn();
        ServerMessage::Welcome {
            player_id: 3,
            seed,
            width,
            height,
            spawn_x,
            spawn_y,
            tick,
            view_radius: 3,
        }
    }

    fn delta(chunk: ChunkCoord, tick: u64, tx: i32, ty: i32, tile: Tile) -> ServerMessage {
        let index = chunk.cell_index(tx, ty).unwrap();
        ServerMessage::Delta(ChunkDelta {
            chunk,
            tick,
            changes: vec![CellChange {
                index,
                state: CellState {
                    tile,
                    wall: Wall::None,
                    water: 0,
                },
            }],
        })
    }

    #[test]
    fn connect_options_parse_flags_env_and_single_player() {
        // No target anywhere: single-player.
        assert_eq!(ConnectOptions::parse(&[], None, None), Ok(None));
        assert_eq!(
            ConnectOptions::parse(&["12345".to_string()], None, None),
            Ok(None),
            "a positional seed stays single-player"
        );
        // Flags, both spellings, default name.
        let parsed = ConnectOptions::parse(
            &["--connect".to_string(), "127.0.0.1:7777".to_string()],
            None,
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(parsed.addr, "127.0.0.1:7777");
        assert_eq!(parsed.name, DEFAULT_NAME);
        let parsed = ConnectOptions::parse(
            &[
                "--connect=example.test:7777".to_string(),
                "--name".to_string(),
                "ada".to_string(),
            ],
            None,
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(parsed.name, "ada");
        // Environment fallback, flags win over it.
        let parsed = ConnectOptions::parse(
            &[],
            Some("env.test:1".to_string()),
            Some("envname".to_string()),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            (parsed.addr.as_str(), parsed.name.as_str()),
            ("env.test:1", "envname")
        );
        let parsed = ConnectOptions::parse(
            &["--connect".to_string(), "flag.test:2".to_string()],
            Some("env.test:1".to_string()),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(parsed.addr, "flag.test:2");
        // Typos and bad values are errors, not silent single-player.
        assert!(ConnectOptions::parse(&["--connet".to_string()], None, None).is_err());
        assert!(ConnectOptions::parse(&["--connect".to_string()], None, None).is_err());
        assert!(ConnectOptions::parse(
            &["--connect".to_string(), "noport".to_string()],
            None,
            None
        )
        .is_err());
        assert!(ConnectOptions::parse(
            &[
                "--connect".to_string(),
                "h:1".to_string(),
                "--name".to_string(),
                "x".repeat(33),
            ],
            None,
            None
        )
        .is_err());
    }

    #[test]
    fn net_input_carries_move_dig_and_selected_place_only() {
        let input = Input {
            left: true,
            jump: true,
            dig: Some((10, 20)),
            place: Some((11, 20)),
            place_wall: Some((12, 20)),
            attack: Some((1.0, 2.0)),
            craft: Some(0),
            ..Default::default()
        };
        let net = net_input_from(&input, Some(Tile::Dirt));
        assert!(net.left && net.jump && !net.right);
        assert_eq!(net.dig, Some((10, 20)));
        assert_eq!(net.place, Some((11, 20, Tile::Dirt)));
        // No selected tile (or air selected): place is dropped,
        // never guessed.
        assert_eq!(net_input_from(&input, None).place, None);
        assert_eq!(net_input_from(&input, Some(Tile::Air)).place, None);
    }

    #[test]
    fn welcome_generates_baseline_and_deltas_apply_with_stale_dropping() {
        let mut state = ClientState::from_welcome(&welcome(7, 256, 128, 100)).unwrap();
        assert_eq!(state.player_id, 3);
        assert_eq!(state.view_radius, 3);
        assert_eq!(state.game.tick, 100);
        assert_eq!(
            state.game.world.tiles,
            undermere_core::World::generate(7, 256, 128).tiles,
            "baseline is the locally generated world"
        );

        // Baseline-style delta at the welcome tick applies.
        let chunk = ChunkCoord::of_tile(128, 40);
        let events = state.apply_message(delta(chunk, 100, 128, 40, Tile::Brick));
        assert_eq!(events.deltas_applied, 1);
        assert_eq!(state.game.world.get(128, 40), Tile::Brick);

        // A newer tick applies; an older tick for the same chunk
        // is dropped and cannot resurrect the old cell.
        let events = state.apply_message(delta(chunk, 105, 128, 40, Tile::Glass));
        assert_eq!(events.deltas_applied, 1);
        let events = state.apply_message(delta(chunk, 102, 128, 40, Tile::Brick));
        assert_eq!(events.stale_dropped, 1);
        assert_eq!(events.deltas_applied, 0);
        assert_eq!(state.game.world.get(128, 40), Tile::Glass);

        // Equal tick applies (resubscribe baseline) and is
        // idempotent for already-current cells.
        let events = state.apply_message(delta(chunk, 105, 128, 40, Tile::Glass));
        assert_eq!(events.deltas_applied, 1);
        assert_eq!(events.cells_changed, 0);

        // Staleness is per chunk: another chunk at an older tick
        // than 105 still applies.
        let other = ChunkCoord::of_tile(64, 40);
        let events = state.apply_message(delta(other, 101, 64, 40, Tile::Brick));
        assert_eq!(events.deltas_applied, 1);
        assert_eq!(state.deltas_applied, 4);
    }

    #[test]
    fn position_reject_and_error_frames_are_handled_cleanly() {
        let mut state = ClientState::from_welcome(&welcome(7, 256, 128, 10)).unwrap();
        let events = state.apply_message(ServerMessage::Position {
            tick: 11,
            x: 50.0,
            y: 30.0,
        });
        assert_eq!(events.position_updates, 1);
        assert_eq!((state.game.player.x, state.game.player.y), (50.0, 30.0));
        assert_eq!(state.game.tick, 11);
        // Stale position never moves the player backwards.
        let events = state.apply_message(ServerMessage::Position {
            tick: 9,
            x: 0.0,
            y: 0.0,
        });
        assert_eq!(events.position_updates, 0);
        assert_eq!(state.game.player.x, 50.0);

        let events = state.apply_message(ServerMessage::Reject(1));
        assert_eq!(events.rejects, vec![1]);
        assert_eq!(state.last_reject, Some(1));
        assert_eq!(state.reject_count, 1);
        assert!(state.error.is_none(), "a reject is not terminal");

        let events = state.apply_message(ServerMessage::Error {
            code: 2,
            message: "server is full".to_string(),
        });
        assert_eq!(
            events.error.as_deref(),
            Some("server error 2: server is full")
        );
        // Terminal: later messages change nothing and keep
        // reporting the same error.
        let events = state.apply_message(delta(
            ChunkCoord::of_tile(128, 40),
            999,
            128,
            40,
            Tile::Brick,
        ));
        assert!(events.error.is_some());
        assert_eq!(events.deltas_applied, 0);
    }

    #[test]
    fn absurd_welcome_and_invalid_delta_are_refused() {
        let huge = ServerMessage::Welcome {
            player_id: 1,
            seed: 7,
            width: 100_000,
            height: 100_000,
            spawn_x: 0.0,
            spawn_y: 0.0,
            tick: 0,
            view_radius: 3,
        };
        assert!(ClientState::from_welcome(&huge).is_err());
        assert!(ClientState::from_welcome(&ServerMessage::Reject(1)).is_err());

        // A delta writing outside the world is a terminal
        // protocol error and applies nothing.
        let mut state = ClientState::from_welcome(&welcome(7, 256, 128, 0)).unwrap();
        let before = state.game.world.tiles.clone();
        let chunk = ChunkCoord::new(100, 100);
        let events = state.apply_message(ServerMessage::Delta(ChunkDelta {
            chunk,
            tick: 1,
            changes: vec![CellChange {
                index: 0,
                state: CellState {
                    tile: Tile::Brick,
                    wall: Wall::None,
                    water: 0,
                },
            }],
        }));
        assert!(events.error.is_some());
        assert_eq!(state.game.world.tiles, before);
    }

    #[test]
    fn frame_draining_handles_partials_and_rejects_oversized() {
        let mut buf = undermere_server::frame(&[1, 2, 3]);
        buf.extend_from_slice(&undermere_server::frame(&[4, 5])[..3]);
        let payloads = drain_frames(&mut buf).unwrap();
        assert_eq!(payloads, vec![vec![1, 2, 3]]);
        assert_eq!(buf.len(), 3, "partial tail stays buffered");
        buf.extend_from_slice(&undermere_server::frame(&[4, 5])[3..]);
        assert_eq!(drain_frames(&mut buf).unwrap(), vec![vec![4, 5]]);

        let mut bad = u32::MAX.to_le_bytes().to_vec();
        assert!(drain_frames(&mut bad).is_err());
        let mut empty = 0u32.to_le_bytes().to_vec();
        assert!(drain_frames(&mut empty).is_err());
    }
}
