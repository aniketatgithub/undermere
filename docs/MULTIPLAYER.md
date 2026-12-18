# Multiplayer design

Status: phase 2 dumb client shipped (v0.15.0, closes #22):
`crates/client` connects (`--connect host:port [--name NAME]` or
env), generates the baseline from the welcome, applies baseline
and per-tick deltas dropping stale ticks per chunk, sends held
intent, and renders the authoritative world; the graphical client
is a thin shell over it. Phase 1 (v0.14.0, closes #21) is the
headless authoritative server in `crates/server`. Remaining
phase 2 slices: own-movement prediction and remote-player
interpolation (the server sends no other players yet). The
design below (v0.13.0, closes #3) remains the contract later
phases build against. Target: 100-player worlds on one
self-hosted server.

Undermere is an original game. It is not affiliated with any other
dig-and-build title, and nothing in this design copies another game's
protocol, assets, or names.

## Why this is tractable here

The simulation already has the shape multiplayer needs:

- `crates/core` (`undermere-core`) is a deterministic, headless sim with
  zero dependencies. `World::generate(seed, width, height)` produces the
  identical world on every machine, `Game::step(input, dt)` advances it,
  and the same code runs in the client, the tests, the bench, and (next)
  the server. There is no second implementation to keep in sync.
- The default world is 2400x600 tiles (1.44M cells, 5.76 MB of
  tiles+walls+water+light). Worldgen takes ~130 ms; a game tick with 500
  enemies alive measures ~0.16 ms on a 2-CPU VM (see README benchmarks).
  A 60 Hz server tick has a 16.7 ms budget, so the sim itself is not the
  scaling problem. Bandwidth discipline and per-player state are.
- Player intent is already a plain data struct: `Input` (left/right/jump,
  dig/place/place_wall tile coordinates, attack point, craft index). The
  client never needs to send positions or tile states, only intent. That
  is the anti-cheat boundary, and it already exists.
- Cell state is three bytes: `Tile` (u8, 17 variants), `Wall` (u8, 5
  variants), water level (0..=8). That is exactly what `World::save`
  persists in the UNDM2 format, and exactly what a delta carries. Light
  is derived state, recomputed regionally on each client
  (`World::recompute_light_region`, 220x150 around the player in
  single-player), so light is never synced.

## Model: authoritative server, dumb-but-predicting clients

One server process owns the one true `World` plus per-player state. It is
the only writer of tiles, inventories, health, enemies, and drops.
Clients send `Input` intents; the server validates and applies them;
clients render the server's world plus a local prediction of their own
movement (below).

What has to change in the core to get there: today's `Game` struct mixes
world state with exactly one player (`player: Body`, `hp`, `inventory`,
`pick`, dig/attack cooldowns, plus UI-only crafting-menu fields). The
server needs the player-scoped fields factored into a `PlayerState` so a
`Game` can hold `Vec<PlayerState>` (or the server crate holds them beside
one shared `World` and steps shared systems itself). The UI-only fields
(`craft_menu_open`, `craft_hover`, `craft_selected`) never leave the
client and are excluded from the wire form of `Input`. Enemies (`Enemy`,
`EnemyKind`) and drops (`Drop`) are already world-scoped vectors and stay
server-owned.

Single-player becomes a server with one local client and no sockets, so
there is one code path to test. That refactor is phase 2 work; this
document fixes the semantics it must preserve.

## Tick rate and time

- Simulation: fixed 60 ticks/second on the server. This is not a new
  choice: `DAY_LENGTH_TICKS` (60*60*24, a 24-minute day) already assumes
  60 tps, and movement constants (`RUN_SPEED`, `JUMP_VELOCITY`, coyote
  0.10 s, jump buffer 0.12 s) are tuned in seconds against that rate.
  `Game::step` currently takes a variable `dt` clamped to 1/20 s; the
  server calls it with exactly `1.0/60.0`, and the client prediction uses
  the same fixed step so predicted and authoritative movement agree.
- Tile deltas: batched per tick, sent immediately. A dig is a 28-byte
  packet before framing; there is no reason to add latency to it.
- Entity state (player/enemy/drop positions and health): snapshots at
  20 Hz, interpolated on clients with a ~100 ms buffer. Positions are
  `Body` f32 pairs; 100 players at 20 Hz is small next to chunk traffic.
- Client input: one `Input` per tick (60 Hz), each stamped with the
  client tick it was sampled at. The server applies at most one input per
  player per tick; extras are dropped, which caps input-rate abuse.

## Chunks and streaming

The world is divided into 32x32-tile chunks (`net::CHUNK_SIZE`). The
default world is 75x19 = 1425 chunks; the bottom row is partial (600 =
18*32 + 24), which the protocol handles by padding extracted chunks with
empty cells and rejecting writes into the padding.

A client subscribes to the chunks within a radius of the chunk it stands
in: `net::chunks_in_radius(x, y, radius, width, height)`, default radius
3 (`net::DEFAULT_VIEW_RADIUS_CHUNKS`), i.e. 7x7 chunks = 224x224 tiles
around the player. The view is 64x36 tiles, so radius 3 prefetches about
three screens in every direction; at `RUN_SPEED` 11 tiles/s a player
crosses a chunk in ~3 s, giving the server ample time to stream the next
ring. Radius is a server knob: shrink it under load or for slow clients,
clients must not assume it. As a player moves, the server diffs the old
and new subscription sets and streams only newly-entered chunks; leaving
chunks are simply dropped client-side.

Joining a chunk does not mean downloading it. Because worldgen is
deterministic, the client generates the identical baseline locally from
the seed and dimensions the server sends at join, then the server sends
one `ChunkDelta` per subscribed chunk: `net::diff_cells` between the
generated baseline and the server's current cells. An untouched chunk
diffs to an empty delta (23 bytes on the wire). A heavily built chunk is
bounded by 1024 changed cells * 5 bytes = ~5 KB. Worst case join at
radius 3 is 49 chunks; a fresh world joins for about a kilobyte of
deltas, and even a fully rebuilt neighbourhood is ~250 KB, once.

The same mechanism covers edits made while a chunk was unsubscribed: the
client keeps its last baseline per chunk (or regenerates it), and on
resubscribe the server diffs against what the client reports having,
identified by the tick stamp described below.

## Delta sync

`net::ChunkDelta` is the unit of world sync: one chunk, one server tick,
a sorted list of `CellChange { index, state }` where `state` is the full
new `CellState { tile, wall, water }`. Full state per cell (rather than
a diff against the old value) makes deltas idempotent and
order-independent per cell: re-applying one is a no-op, and a client that
misses an intermediate value still converges on the latest.

Wire format (`ChunkDelta::encode`/`decode`, versioned like the save
formats):

```
UNDP | version u8 | cx i32 LE | cy i32 LE | tick u64 LE | count u16 LE
then per change: index u16 LE | tile u8 | wall u8 | water u8   (5 bytes)
```

Decoding is strict and total: bad magic, unknown version, truncation,
trailing bytes, out-of-chunk or non-increasing indices, and unknown
tile/wall/water values are all rejected with a `net::NetError`, never a
panic. Applying (`net::apply_delta` to a cell buffer,
`net::apply_delta_to_world` to a `World`) validates every target before
writing any, so a bad delta never half-applies. The server uses the same
diff/apply pair internally to compute what each subscribed client needs:
per tick, for each chunk that changed, one delta is encoded once and
fanned out to that chunk's subscribers.

Water and sand are the chatty systems: `World::step_water_region` and
`step_sand_region` already step regionally, and the server steps them
only around subscribed chunks (plus a margin), so an empty corner of the
world costs nothing and generates no deltas. A flowing river inside a
subscribed chunk produces a delta per tick for that chunk; cells are
5 bytes, so even 100 changed water cells is ~0.5 KB per tick to that
chunk's subscribers, and flow settles to zero changes when it stops.

Every delta carries the server tick that produced it. Clients drop
deltas older than the last applied tick for that chunk, and the tick is
what lets a client reconcile prediction (below) and report its baseline
on resubscribe.

## Client prediction scope

Predicted locally, corrected by the server:

- Own movement. The client runs the same `Body::step` physics with the
  same fixed dt and constants, so prediction is exact whenever the
  server applies the same inputs to the same tiles. On each entity
  snapshot the client compares its predicted position at that tick with
  the authoritative one and replays unacknowledged inputs from there;
  small errors are smoothed, large ones snap.
- Own dig/place, optimistically: the tile changes on screen immediately,
  and the server's delta for that chunk (next tick) confirms it. If the
  server rejects the action (out of reach, tile already changed, empty
  inventory slot), the authoritative delta simply overwrites the
  optimistic cell, because deltas carry full state. No rollback log is
  needed for tiles.

Not predicted: other players (interpolated), enemies, drops, water,
sand, damage, inventory counts, crafting outcomes. Those arrive at
snapshot/delta rate and are rendered as authoritative. Crafting is a
request (`Input::craft` index) whose result the server confirms; the
menu's have/need display is client-side arithmetic over the last known
inventory, which is already how `recipe_status` works.

## Transport choice

The protocol above is transport-agnostic: `net` produces and consumes
byte strings, and framing belongs to the server crate. Recommendation,
in order:

1. Phase 1: TCP with length-prefixed frames. Tile deltas and inputs must
   arrive reliably and in order, and TCP gives that for free with the
   standard library alone, keeping the server crate dependency-light and
   the self-hosting story trivial (one port, no certificates). The known
   cost is head-of-line blocking: a lost packet stalls later deltas
   behind a retransmit. At our packet sizes and rates (small deltas,
   20 Hz snapshots) on typical connections this is a latency blip, not a
   correctness issue, and it is the right trade for a first playable
   version.
2. Later, if profiling shows head-of-line blocking hurting: QUIC, with
   reliable streams for inputs/deltas/chat and datagrams for entity
   snapshots (loss-tolerant by design, since the next snapshot supersedes
   the last). The cost is a real dependency (e.g. quinn), a TLS
   certificate story for self-hosters, and more moving parts. The
   message layer does not change; only framing does, which is why `net`
   knows nothing about sockets.
3. Not planned: raw UDP with hand-rolled reliability. Reimplementing
   congestion control and retransmission badly is worse than either
   option above.

## Anti-cheat and the trust boundary

The server trusts nothing a client sends. The boundary is `Input`:
clients express intent, the server decides outcomes, using the same core
rules single-player uses. Concretely, the server validates:

- Movement: positions are never accepted from clients. The server steps
  each player's `Body` from their inputs, so speed is capped by
  `RUN_SPEED` and jump physics by construction. Input rate is capped at
  one per tick.
- Dig/place: target within `REACH` (5.6 tiles centre-to-centre) of the
  server-side player position, dig time from `Tile::hardness` and the
  player's `PickTier` multiplier enforced server-side (a client cannot
  insta-mine deepstone), placed tile actually present in the server-side
  `Inventory`, no placing inside another player's body.
- Crafting: `can_craft` rules (ingredients, workbench proximity) checked
  server-side; the client menu is only a view.
- Combat: attack direction is intent; hit tests, damage, and cooldowns
  are server-side.
- Protocol: every byte is untrusted. `ChunkDelta::decode` shows the
  pattern: length checks before allocation, range checks on every field,
  no panics on malformed input, per-connection rate and size caps, and a
  hard cap on subscribed chunks per client so a modified client cannot
  make the server stream the whole 1425-chunk world to one socket.
- Identity: phase 1 is LAN/trusted-friends (a name and a server
  password). Real accounts and bans are phase 4; nothing in the protocol
  assumes them, and player state is keyed by an opaque player id from
  the start so accounts can be layered on without a format change.

What this does not try to stop: a client seeing only what it is
subscribed to is the main information boundary (no full-world download,
so no trivial ore-map cheat), but a determined player can still record
everything their client legitimately receives. That is accepted; the
goal is that cheating cannot change the world or other players' state.

## Save compatibility

- The world save does not change. A server world is a `World`, saved with
  `World::save` as UNDM2 (UNDM1 still loads). A single-player world file
  can be hosted as-is, and a server world can be opened in single-player.
- The game save (UNDG1) embeds one world plus one player's position,
  health, tick, inventory, and pick tier. The server save is a new
  container (working name UNDS1) that embeds one UNDM2 world plus a
  table of per-player records reusing the UNDG1 player fields, keyed by
  player id. Loading an UNDG1 save into a server imports its world and
  offers its player record to the first joiner; loading an UNDS1 save in
  single-player picks one player record (or spawns fresh).
- Protocol versioning is independent of save versioning: `DELTA_VERSION`
  and the join handshake negotiate the wire format, and a mismatch is a
  clean refusal with a message, never a best-effort parse. Tile/wall
  discriminants are append-only, as they already are for saves, so old
  deltas and old saves keep decoding.
- Autosave: the server writes UNDS1 on an interval and on shutdown,
  atomically (write temp file, rename), because a crash mid-write must
  not corrupt the only copy of a shared world.

## Phased roadmap

- Phase 0 (v0.13.0, done): this design, plus `undermere_core::net`:
  chunk coordinates and subscription coverage, versioned delta
  encode/decode, diff/apply helpers, all unit-tested in the core. No
  sockets, no new dependencies.
- Phase 1 (v0.14.0, done): headless server crate (`crates/server`): TCP
  listener, length-prefixed framing, join handshake (protocol version,
  name, seed/dimensions reply), chunk subscription with baseline deltas,
  fixed 60 Hz tick loop, per-tick delta broadcast, and a bot client in
  tests that joins, digs, and sees its own delta come back. One world,
  no persistence yet, players are bare `Body` + inventory.
- Phase 2: client net mode. The minifb client connects to a server,
  generates the baseline world locally, applies deltas, predicts own
  movement, interpolates remote players. `Game`'s player fields factor
  into `PlayerState` here; single-player runs the same path in-process.
  (v0.15.0 shipped the dumb-client slice: connect/baseline/deltas/
  held intent/authoritative render, closes #22. Prediction, remote
  players and the `PlayerState` factoring remain.)
- Phase 3: shared entities. Enemies, drops, damage, and death become
  server-simulated and snapshot-synced; spawn rules account for multiple
  players; water/sand stepping is scoped to subscribed regions.
- Phase 4: persistence and operations. UNDS1 save/load, autosave, server
  password, ban list, admin commands, and a config file (port, world
  size, seed, view radius, max players).
- Phase 5: scale proof. A 100-bot load test (bots dig, build, and roam
  on scripted inputs) with tick-time and bandwidth budgets asserted in
  CI, then a QUIC evaluation only if the numbers demand it.

Each phase keeps the core deterministic and the gates green
(`cargo test`, clippy with `-D warnings`, fmt), and each phase is
playable or testable on its own. Nothing here requires giving up the
zero-dependency core: sockets and framing live in the server and client
crates, and `net` stays pure functions over bytes and cells.
