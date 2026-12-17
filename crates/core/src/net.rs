//! Multiplayer protocol primitives: chunk coordinates, chunk subscription
//! coverage, and compact tile-delta encoding.
//!
//! This module is the transport-agnostic half of the design in
//! `docs/MULTIPLAYER.md`. It has no sockets and no dependencies: a future
//! server crate owns connections and framing, and calls into here to decide
//! which chunks a client needs and to encode or apply the cell changes
//! inside one chunk. Everything is deterministic: the same inputs produce
//! the same bytes, in the same order, on client and server.
//!
//! A delta describes changed cells within a single [`CHUNK_SIZE`] x
//! [`CHUNK_SIZE`] chunk. Each change carries the full new cell state
//! (foreground [`Tile`], background [`Wall`], water level), so applying a
//! delta never needs the old value and re-applying the same delta is a
//! no-op. Light is deliberately not synced: it is derived state that each
//! client recomputes regionally, exactly as single-player does.

use crate::{Tile, Wall, World};

/// Chunk edge length in tiles. 32 keeps a full-chunk worst case small
/// (1024 cells) while a radius-3 subscription (7x7 chunks, 224x224 tiles)
/// comfortably covers the 64x36-tile view plus prefetch margin.
pub const CHUNK_SIZE: i32 = 32;

/// Cells per chunk: the valid range for [`CellChange::index`].
pub const CHUNK_CELLS: usize = (CHUNK_SIZE * CHUNK_SIZE) as usize;

/// Default subscription radius in chunks around the chunk a client stands
/// in. Servers may shrink it under load; clients must not assume it.
pub const DEFAULT_VIEW_RADIUS_CHUNKS: i32 = 3;

/// Wire magic for an encoded [`ChunkDelta`], followed by a version byte.
/// Mirrors the save-format convention (`UNDM2` world, `UNDG1` game).
pub const DELTA_MAGIC: &[u8; 4] = b"UNDP";

/// Current delta wire version. Decoders reject any other version rather
/// than guessing, so a version bump is an explicit protocol change.
pub const DELTA_VERSION: u8 = 1;

/// Highest valid tile discriminant on the wire (`Tile::Workbench`).
const MAX_TILE_BYTE: u8 = Tile::Workbench as u8;
/// Highest valid wall discriminant on the wire (`Wall::Brick`).
const MAX_WALL_BYTE: u8 = Wall::Brick as u8;
/// Water levels are 0 (dry) through 8 (full), as in `World::water`.
const MAX_WATER: u8 = 8;
/// Fixed header size: magic, version, chunk x/y, tick, change count.
const HEADER_LEN: usize = 4 + 1 + 4 + 4 + 8 + 2;
/// Bytes per encoded change: index, tile, wall, water.
const CHANGE_LEN: usize = 2 + 1 + 1 + 1;

/// Address of one chunk in chunk space. Chunk (0, 0) covers tiles
/// x in 0..32, y in 0..32; coordinates grow right and down, like tiles.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ChunkCoord {
    pub cx: i32,
    pub cy: i32,
}

impl ChunkCoord {
    pub const fn new(cx: i32, cy: i32) -> ChunkCoord {
        ChunkCoord { cx, cy }
    }

    /// The chunk containing tile `(x, y)`. Uses Euclidean division so
    /// negative tile coordinates (outside the world, but possible from an
    /// untrusted client) still map to the chunk that would contain them.
    pub const fn of_tile(x: i32, y: i32) -> ChunkCoord {
        ChunkCoord {
            cx: x.div_euclid(CHUNK_SIZE),
            cy: y.div_euclid(CHUNK_SIZE),
        }
    }

    /// Tile coordinate of this chunk's top-left cell.
    pub const fn origin(self) -> (i32, i32) {
        (self.cx * CHUNK_SIZE, self.cy * CHUNK_SIZE)
    }

    /// Whether tile `(x, y)` lies inside this chunk.
    pub const fn contains(self, x: i32, y: i32) -> bool {
        let (ox, oy) = self.origin();
        x >= ox && x < ox + CHUNK_SIZE && y >= oy && y < oy + CHUNK_SIZE
    }

    /// Row-major cell index of tile `(x, y)` within this chunk, or `None`
    /// if the tile is outside it. This is the index space deltas use.
    pub const fn cell_index(self, x: i32, y: i32) -> Option<u16> {
        if !self.contains(x, y) {
            return None;
        }
        let (ox, oy) = self.origin();
        Some(((y - oy) * CHUNK_SIZE + (x - ox)) as u16)
    }

    /// Tile coordinate of cell `index` within this chunk, or `None` if
    /// `index` is out of range.
    pub const fn cell_tile(self, index: u16) -> Option<(i32, i32)> {
        if index as usize >= CHUNK_CELLS {
            return None;
        }
        let (ox, oy) = self.origin();
        let index = index as i32;
        Some((ox + index % CHUNK_SIZE, oy + index / CHUNK_SIZE))
    }
}

/// Chunk grid dimensions for a world of `width` x `height` tiles. Edge
/// chunks are partial when the world size is not a multiple of
/// [`CHUNK_SIZE`] (the default 2400x600 world is 75x19 chunks).
pub fn chunk_grid_dims(width: usize, height: usize) -> (i32, i32) {
    let cols = (width as i32 + CHUNK_SIZE - 1) / CHUNK_SIZE;
    let rows = (height as i32 + CHUNK_SIZE - 1) / CHUNK_SIZE;
    (cols.max(0), rows.max(0))
}

/// The chunks a client standing at tile `(x, y)` needs subscribed: every
/// chunk within `radius` chunks (Chebyshev distance) of the client's own
/// chunk, clamped to the world's chunk grid. Returned in row-major order
/// (top row first, left to right) so server and client iterate identically.
///
/// Positions outside the world are clamped to the nearest edge chunk
/// rather than producing an empty set: a client briefly reporting an
/// out-of-bounds position still gets the edge of the world streamed, and
/// the server's movement validation deals with the position itself.
/// A negative radius is treated as 0 (just the client's chunk).
pub fn chunks_in_radius(
    x: i32,
    y: i32,
    radius: i32,
    world_width: usize,
    world_height: usize,
) -> Vec<ChunkCoord> {
    let (cols, rows) = chunk_grid_dims(world_width, world_height);
    if cols == 0 || rows == 0 {
        return Vec::new();
    }
    let center = ChunkCoord::of_tile(x, y);
    let cx = center.cx.clamp(0, cols - 1);
    let cy = center.cy.clamp(0, rows - 1);
    let radius = radius.max(0);
    let x0 = (cx - radius).max(0);
    let x1 = (cx + radius).min(cols - 1);
    let y0 = (cy - radius).max(0);
    let y1 = (cy + radius).min(rows - 1);
    let mut out = Vec::with_capacity(((x1 - x0 + 1) * (y1 - y0 + 1)) as usize);
    for cy in y0..=y1 {
        for cx in x0..=x1 {
            out.push(ChunkCoord::new(cx, cy));
        }
    }
    out
}

/// The synced state of one cell: foreground tile, background wall, water
/// level. This is exactly the per-cell state `World::save` persists
/// (UNDM2), minus light, which is derived.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CellState {
    pub tile: Tile,
    pub wall: Wall,
    pub water: u8,
}

impl CellState {
    /// The empty cell: air, no wall, dry. Also the state reported for
    /// cells outside the world when extracting an edge chunk.
    pub const EMPTY: CellState = CellState {
        tile: Tile::Air,
        wall: Wall::None,
        water: 0,
    };

    /// Read the cell at tile `(x, y)` from a world. Out-of-bounds reads
    /// as [`CellState::EMPTY`], matching how edge chunks are padded.
    pub fn from_world(world: &World, x: i32, y: i32) -> CellState {
        match world.idx(x, y) {
            Some(i) => CellState {
                tile: world.tiles[i],
                wall: world.walls[i],
                water: world.water[i],
            },
            None => CellState::EMPTY,
        }
    }
}

/// Snapshot all [`CHUNK_CELLS`] cells of `chunk` from `world`, row-major.
/// Cells past the world edge (partial edge chunks) read as
/// [`CellState::EMPTY`], so the result is always full-size and can be
/// diffed or stored as a client's baseline for the chunk.
pub fn extract_chunk(world: &World, chunk: ChunkCoord) -> Vec<CellState> {
    let (ox, oy) = chunk.origin();
    let mut out = Vec::with_capacity(CHUNK_CELLS);
    for dy in 0..CHUNK_SIZE {
        for dx in 0..CHUNK_SIZE {
            out.push(CellState::from_world(world, ox + dx, oy + dy));
        }
    }
    out
}

/// One changed cell inside a chunk: its row-major index and full new
/// state. Carrying the full state (not a diff against the old value)
/// makes deltas idempotent and order-independent per cell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CellChange {
    pub index: u16,
    pub state: CellState,
}

/// All cell changes in one chunk produced by one server tick (or, for a
/// joining client, the accumulated difference from its baseline).
/// `changes` is kept sorted by strictly increasing index; [`diff_cells`]
/// produces that order and [`ChunkDelta::decode`] requires it, so equal
/// deltas always encode to equal bytes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ChunkDelta {
    pub chunk: ChunkCoord,
    /// Server tick that produced these changes. Clients use it to drop
    /// stale deltas and to order corrections against their predictions.
    pub tick: u64,
    pub changes: Vec<CellChange>,
}

/// Why a delta was rejected. Decoding and applying treat every byte and
/// index as untrusted: a malformed delta is an error, never a panic and
/// never a partial apply.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NetError {
    /// Magic bytes do not match [`DELTA_MAGIC`].
    BadMagic,
    /// Version byte is not [`DELTA_VERSION`].
    UnsupportedVersion(u8),
    /// Buffer ends before the header or the declared changes do.
    Truncated,
    /// Extra bytes after the declared changes.
    TrailingBytes,
    /// A change index is outside the chunk, or a target buffer is too
    /// small to hold it.
    IndexOutOfBounds(u16),
    /// Change indices are not strictly increasing (duplicate or unsorted).
    IndicesNotIncreasing,
    /// Tile byte is not a known `Tile` discriminant.
    UnknownTile(u8),
    /// Wall byte is not a known `Wall` discriminant.
    UnknownWall(u8),
    /// Water level above 8.
    WaterOutOfRange(u8),
    /// A change targets a tile outside the world (partial edge chunk
    /// padding must never be written back).
    TileOutOfWorld(i32, i32),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::BadMagic => write!(f, "bad delta magic"),
            NetError::UnsupportedVersion(v) => write!(f, "unsupported delta version {v}"),
            NetError::Truncated => write!(f, "truncated delta"),
            NetError::TrailingBytes => write!(f, "trailing bytes after delta"),
            NetError::IndexOutOfBounds(i) => write!(f, "cell index {i} out of bounds"),
            NetError::IndicesNotIncreasing => write!(f, "cell indices not increasing"),
            NetError::UnknownTile(b) => write!(f, "unknown tile byte {b}"),
            NetError::UnknownWall(b) => write!(f, "unknown wall byte {b}"),
            NetError::WaterOutOfRange(w) => write!(f, "water level {w} out of range"),
            NetError::TileOutOfWorld(x, y) => write!(f, "tile ({x}, {y}) outside world"),
        }
    }
}

impl std::error::Error for NetError {}

impl ChunkDelta {
    /// An empty delta for `chunk` at `tick`: valid on the wire, applies
    /// as a no-op. Useful as a per-tick heartbeat for a subscribed chunk.
    pub fn empty(chunk: ChunkCoord, tick: u64) -> ChunkDelta {
        ChunkDelta {
            chunk,
            tick,
            changes: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Encode to the versioned binary wire format:
    /// `UNDP`, version, chunk cx/cy (i32 LE), tick (u64 LE), change count
    /// (u16 LE), then per change: index (u16 LE), tile, wall, water.
    /// Five bytes per changed cell; a one-tile dig is a 28-byte packet
    /// before transport framing.
    ///
    /// Panics if there are more than `u16::MAX` changes, which cannot
    /// happen for a real chunk (at most [`CHUNK_CELLS`]).
    pub fn encode(&self) -> Vec<u8> {
        assert!(
            self.changes.len() <= u16::MAX as usize,
            "chunk delta has too many changes to encode"
        );
        let mut out = Vec::with_capacity(HEADER_LEN + self.changes.len() * CHANGE_LEN);
        out.extend_from_slice(DELTA_MAGIC);
        out.push(DELTA_VERSION);
        out.extend_from_slice(&self.chunk.cx.to_le_bytes());
        out.extend_from_slice(&self.chunk.cy.to_le_bytes());
        out.extend_from_slice(&self.tick.to_le_bytes());
        out.extend_from_slice(&(self.changes.len() as u16).to_le_bytes());
        for change in &self.changes {
            out.extend_from_slice(&change.index.to_le_bytes());
            out.push(change.state.tile as u8);
            out.push(change.state.wall as u8);
            out.push(change.state.water);
        }
        out
    }

    /// Decode and fully validate a wire delta. Rejects bad magic, unknown
    /// versions, truncation, trailing bytes, out-of-chunk or
    /// non-increasing indices, and unknown tile/wall/water values, so a
    /// decoded delta is always safe to apply.
    pub fn decode(bytes: &[u8]) -> Result<ChunkDelta, NetError> {
        if bytes.len() < HEADER_LEN {
            return Err(NetError::Truncated);
        }
        if &bytes[0..4] != DELTA_MAGIC {
            return Err(NetError::BadMagic);
        }
        let version = bytes[4];
        if version != DELTA_VERSION {
            return Err(NetError::UnsupportedVersion(version));
        }
        let cx = i32::from_le_bytes(bytes[5..9].try_into().unwrap());
        let cy = i32::from_le_bytes(bytes[9..13].try_into().unwrap());
        let tick = u64::from_le_bytes(bytes[13..21].try_into().unwrap());
        let count = u16::from_le_bytes(bytes[21..23].try_into().unwrap()) as usize;
        let expected = HEADER_LEN + count * CHANGE_LEN;
        if bytes.len() < expected {
            return Err(NetError::Truncated);
        }
        if bytes.len() > expected {
            return Err(NetError::TrailingBytes);
        }
        let mut changes = Vec::with_capacity(count);
        let mut prev: Option<u16> = None;
        for i in 0..count {
            let o = HEADER_LEN + i * CHANGE_LEN;
            let index = u16::from_le_bytes(bytes[o..o + 2].try_into().unwrap());
            if index as usize >= CHUNK_CELLS {
                return Err(NetError::IndexOutOfBounds(index));
            }
            if prev.is_some_and(|p| index <= p) {
                return Err(NetError::IndicesNotIncreasing);
            }
            prev = Some(index);
            let tile_byte = bytes[o + 2];
            if tile_byte > MAX_TILE_BYTE {
                return Err(NetError::UnknownTile(tile_byte));
            }
            let wall_byte = bytes[o + 3];
            if wall_byte > MAX_WALL_BYTE {
                return Err(NetError::UnknownWall(wall_byte));
            }
            let water = bytes[o + 4];
            if water > MAX_WATER {
                return Err(NetError::WaterOutOfRange(water));
            }
            changes.push(CellChange {
                index,
                state: CellState {
                    tile: Tile::from_u8(tile_byte),
                    wall: Wall::from_u8(wall_byte),
                    water,
                },
            });
        }
        Ok(ChunkDelta {
            chunk: ChunkCoord::new(cx, cy),
            tick,
            changes,
        })
    }
}

/// Diff two cell buffers for `chunk` (typically two [`extract_chunk`]
/// snapshots, or a client's baseline against the server's current chunk)
/// into the delta that turns `before` into `after`. Only the overlapping
/// prefix is compared if the buffers differ in length; full-size chunk
/// buffers are the expected input. Changes come out in increasing index
/// order, ready to encode.
pub fn diff_cells(
    chunk: ChunkCoord,
    tick: u64,
    before: &[CellState],
    after: &[CellState],
) -> ChunkDelta {
    let mut changes = Vec::new();
    for (i, (b, a)) in before.iter().zip(after.iter()).enumerate() {
        if b != a {
            changes.push(CellChange {
                index: i as u16,
                state: *a,
            });
        }
    }
    ChunkDelta {
        chunk,
        tick,
        changes,
    }
}

/// Apply `delta` to a chunk cell buffer (a client's stored baseline for
/// that chunk). Validates every index before writing anything, so a bad
/// delta leaves the buffer untouched. Returns how many cells changed
/// value; re-applying an already-applied delta returns 0.
pub fn apply_delta(cells: &mut [CellState], delta: &ChunkDelta) -> Result<usize, NetError> {
    for change in &delta.changes {
        if change.index as usize >= cells.len() || change.index as usize >= CHUNK_CELLS {
            return Err(NetError::IndexOutOfBounds(change.index));
        }
    }
    let mut changed = 0;
    for change in &delta.changes {
        let cell = &mut cells[change.index as usize];
        if *cell != change.state {
            *cell = change.state;
            changed += 1;
        }
    }
    Ok(changed)
}

/// Apply `delta` directly to a [`World`]'s tile/wall/water arrays. Every
/// targeted tile must lie inside the world: a delta for a partial edge
/// chunk that tries to write its out-of-world padding is rejected whole,
/// before any cell is written. Returns how many cells changed value.
///
/// Light is not touched; the caller relights the affected region, the
/// same regional relight single-player runs after a dig.
pub fn apply_delta_to_world(world: &mut World, delta: &ChunkDelta) -> Result<usize, NetError> {
    let mut targets = Vec::with_capacity(delta.changes.len());
    for change in &delta.changes {
        let (x, y) = delta
            .chunk
            .cell_tile(change.index)
            .ok_or(NetError::IndexOutOfBounds(change.index))?;
        let i = world.idx(x, y).ok_or(NetError::TileOutOfWorld(x, y))?;
        targets.push(i);
    }
    let mut changed = 0;
    for (change, i) in delta.changes.iter().zip(targets) {
        let current = CellState {
            tile: world.tiles[i],
            wall: world.walls[i],
            water: world.water[i],
        };
        if current != change.state {
            world.tiles[i] = change.state.tile;
            world.walls[i] = change.state.wall;
            world.water[i] = change.state.water;
            changed += 1;
        }
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_delta() -> ChunkDelta {
        ChunkDelta {
            chunk: ChunkCoord::new(12, 3),
            tick: 123_456,
            changes: vec![
                CellChange {
                    index: 0,
                    state: CellState {
                        tile: Tile::Air,
                        wall: Wall::Dirt,
                        water: 0,
                    },
                },
                CellChange {
                    index: 517,
                    state: CellState {
                        tile: Tile::Torch,
                        wall: Wall::None,
                        water: 0,
                    },
                },
                CellChange {
                    index: (CHUNK_CELLS - 1) as u16,
                    state: CellState {
                        tile: Tile::Glass,
                        wall: Wall::Brick,
                        water: 8,
                    },
                },
            ],
        }
    }

    #[test]
    fn delta_roundtrips_through_wire_format() {
        let delta = sample_delta();
        let bytes = delta.encode();
        assert_eq!(bytes.len(), HEADER_LEN + 3 * CHANGE_LEN);
        assert_eq!(&bytes[0..4], DELTA_MAGIC);
        assert_eq!(bytes[4], DELTA_VERSION);
        assert_eq!(ChunkDelta::decode(&bytes), Ok(delta));
    }

    #[test]
    fn empty_delta_roundtrips_and_applies_as_noop() {
        let delta = ChunkDelta::empty(ChunkCoord::new(0, 0), 7);
        assert!(delta.is_empty());
        let decoded = ChunkDelta::decode(&delta.encode()).unwrap();
        assert_eq!(decoded, delta);
        let mut cells = vec![CellState::EMPTY; CHUNK_CELLS];
        assert_eq!(apply_delta(&mut cells, &decoded), Ok(0));
        assert!(cells.iter().all(|c| *c == CellState::EMPTY));
    }

    #[test]
    fn decode_rejects_malformed_bytes() {
        let good = sample_delta().encode();

        let mut bad_magic = good.clone();
        bad_magic[0] = b'X';
        assert_eq!(ChunkDelta::decode(&bad_magic), Err(NetError::BadMagic));

        let mut bad_version = good.clone();
        bad_version[4] = DELTA_VERSION + 1;
        assert_eq!(
            ChunkDelta::decode(&bad_version),
            Err(NetError::UnsupportedVersion(DELTA_VERSION + 1))
        );

        assert_eq!(
            ChunkDelta::decode(&good[..good.len() - 1]),
            Err(NetError::Truncated)
        );
        assert_eq!(ChunkDelta::decode(&[]), Err(NetError::Truncated));

        let mut trailing = good.clone();
        trailing.push(0);
        assert_eq!(ChunkDelta::decode(&trailing), Err(NetError::TrailingBytes));

        // First change index pushed out of the chunk.
        let mut oob = good.clone();
        oob[HEADER_LEN..HEADER_LEN + 2].copy_from_slice(&(CHUNK_CELLS as u16).to_le_bytes());
        assert_eq!(
            ChunkDelta::decode(&oob),
            Err(NetError::IndexOutOfBounds(CHUNK_CELLS as u16))
        );

        // Second change index lowered to duplicate the first.
        let mut dup = good.clone();
        dup[HEADER_LEN + CHANGE_LEN..HEADER_LEN + CHANGE_LEN + 2]
            .copy_from_slice(&0u16.to_le_bytes());
        assert_eq!(
            ChunkDelta::decode(&dup),
            Err(NetError::IndicesNotIncreasing)
        );

        let mut bad_tile = good.clone();
        bad_tile[HEADER_LEN + 2] = MAX_TILE_BYTE + 1;
        assert_eq!(
            ChunkDelta::decode(&bad_tile),
            Err(NetError::UnknownTile(MAX_TILE_BYTE + 1))
        );

        let mut bad_wall = good.clone();
        bad_wall[HEADER_LEN + 3] = MAX_WALL_BYTE + 1;
        assert_eq!(
            ChunkDelta::decode(&bad_wall),
            Err(NetError::UnknownWall(MAX_WALL_BYTE + 1))
        );

        let mut bad_water = good.clone();
        bad_water[HEADER_LEN + 4] = MAX_WATER + 1;
        assert_eq!(
            ChunkDelta::decode(&bad_water),
            Err(NetError::WaterOutOfRange(MAX_WATER + 1))
        );
    }

    #[test]
    fn chunk_coords_map_tiles_and_cells() {
        assert_eq!(ChunkCoord::of_tile(0, 0), ChunkCoord::new(0, 0));
        assert_eq!(ChunkCoord::of_tile(31, 63), ChunkCoord::new(0, 1));
        assert_eq!(ChunkCoord::of_tile(32, 64), ChunkCoord::new(1, 2));
        assert_eq!(ChunkCoord::of_tile(-1, -33), ChunkCoord::new(-1, -2));
        let chunk = ChunkCoord::new(2, 3);
        assert_eq!(chunk.origin(), (64, 96));
        assert!(chunk.contains(64, 96));
        assert!(chunk.contains(95, 127));
        assert!(!chunk.contains(96, 127));
        assert_eq!(chunk.cell_index(64, 96), Some(0));
        assert_eq!(chunk.cell_index(95, 127), Some((CHUNK_CELLS - 1) as u16));
        assert_eq!(chunk.cell_index(63, 96), None);
        assert_eq!(chunk.cell_tile(0), Some((64, 96)));
        assert_eq!(chunk.cell_tile((CHUNK_CELLS - 1) as u16), Some((95, 127)));
        assert_eq!(chunk.cell_tile(CHUNK_CELLS as u16), None);
        // Default world: 2400x600 tiles is 75x19 chunks, last row partial.
        assert_eq!(chunk_grid_dims(2400, 600), (75, 19));
        assert_eq!(chunk_grid_dims(64, 64), (2, 2));
        assert_eq!(chunk_grid_dims(0, 600), (0, 19));
    }

    #[test]
    fn chunks_in_radius_covers_centre_edges_and_corners() {
        // Interior: full (2r+1)^2 square, row-major.
        let mid = chunks_in_radius(1200, 300, 3, 2400, 600);
        assert_eq!(mid.len(), 49);
        assert_eq!(mid.first(), Some(&ChunkCoord::new(34, 6)));
        assert_eq!(mid.last(), Some(&ChunkCoord::new(40, 12)));
        assert!(mid.contains(&ChunkCoord::of_tile(1200, 300)));

        // Top-left corner clamps to the world edge.
        let corner = chunks_in_radius(0, 0, 3, 2400, 600);
        assert_eq!(corner.len(), 16);
        assert_eq!(corner.first(), Some(&ChunkCoord::new(0, 0)));
        assert_eq!(corner.last(), Some(&ChunkCoord::new(3, 3)));

        // Bottom-right corner: last chunk row is partial (600 = 18*32+24)
        // but still subscribed.
        let far = chunks_in_radius(2399, 599, 3, 2400, 600);
        assert_eq!(far.len(), 16);
        assert_eq!(far.first(), Some(&ChunkCoord::new(71, 15)));
        assert_eq!(far.last(), Some(&ChunkCoord::new(74, 18)));

        // Radius 0 is just the client's chunk; negative acts as 0.
        assert_eq!(
            chunks_in_radius(100, 100, 0, 2400, 600),
            vec![ChunkCoord::new(3, 3)]
        );
        assert_eq!(
            chunks_in_radius(100, 100, -5, 2400, 600),
            vec![ChunkCoord::new(3, 3)]
        );

        // Out-of-world positions clamp to the nearest edge chunk.
        let outside = chunks_in_radius(-500, 10_000, 1, 2400, 600);
        assert_eq!(outside.len(), 4);
        assert_eq!(outside.first(), Some(&ChunkCoord::new(0, 17)));
        assert_eq!(outside.last(), Some(&ChunkCoord::new(1, 18)));

        // Every returned chunk is inside the grid, whatever the input.
        for (x, y) in [(0, 0), (2399, 0), (0, 599), (2399, 599), (-1, -1)] {
            for c in chunks_in_radius(x, y, DEFAULT_VIEW_RADIUS_CHUNKS, 2400, 600) {
                assert!((0..75).contains(&c.cx) && (0..19).contains(&c.cy));
            }
        }
        assert!(chunks_in_radius(0, 0, 3, 0, 0).is_empty());
    }

    #[test]
    fn diff_then_apply_reproduces_target_buffer() {
        let world = World::generate(7, 240, 120);
        let chunk = ChunkCoord::new(3, 2);
        let before = extract_chunk(&world, chunk);
        let mut after = before.clone();
        // Simulate a dig, a placed torch with wall, and water flowing in.
        after[10] = CellState::EMPTY;
        after[100] = CellState {
            tile: Tile::Torch,
            wall: Wall::Stone,
            water: 0,
        };
        after[CHUNK_CELLS - 1] = CellState {
            tile: Tile::Air,
            wall: Wall::None,
            water: 5,
        };
        if after[10] == before[10] {
            after[10].tile = Tile::Brick;
        }

        let delta = diff_cells(chunk, 42, &before, &after);
        assert_eq!(delta.tick, 42);
        assert_eq!(delta.changes.len(), 3);
        assert!(delta.changes.windows(2).all(|w| w[0].index < w[1].index));

        // Wire roundtrip, then apply to a copy of the baseline.
        let decoded = ChunkDelta::decode(&delta.encode()).unwrap();
        let mut cells = before.clone();
        assert_eq!(apply_delta(&mut cells, &decoded), Ok(3));
        assert_eq!(cells, after);
        // Idempotent: applying again changes nothing.
        assert_eq!(apply_delta(&mut cells, &decoded), Ok(0));
        assert_eq!(cells, after);

        // Identical buffers diff to an empty delta.
        assert!(diff_cells(chunk, 43, &after, &after).is_empty());
    }

    #[test]
    fn apply_rejects_out_of_bounds_without_partial_write() {
        let mut cells = vec![CellState::EMPTY; CHUNK_CELLS];
        let bad = ChunkDelta {
            chunk: ChunkCoord::new(0, 0),
            tick: 1,
            changes: vec![
                CellChange {
                    index: 0,
                    state: CellState {
                        tile: Tile::Brick,
                        wall: Wall::None,
                        water: 0,
                    },
                },
                CellChange {
                    index: CHUNK_CELLS as u16,
                    state: CellState::EMPTY,
                },
            ],
        };
        assert_eq!(
            apply_delta(&mut cells, &bad),
            Err(NetError::IndexOutOfBounds(CHUNK_CELLS as u16))
        );
        // The valid first change was not written either.
        assert_eq!(cells[0], CellState::EMPTY);

        // A short target buffer rejects indices past its end.
        let mut short = vec![CellState::EMPTY; 4];
        let delta = ChunkDelta {
            chunk: ChunkCoord::new(0, 0),
            tick: 1,
            changes: vec![CellChange {
                index: 4,
                state: CellState::EMPTY,
            }],
        };
        assert_eq!(
            apply_delta(&mut short, &delta),
            Err(NetError::IndexOutOfBounds(4))
        );
    }

    #[test]
    fn apply_to_world_writes_cells_and_rejects_edge_padding() {
        let mut world = World::generate(7, 240, 120);
        let chunk = ChunkCoord::new(1, 1);
        let before = extract_chunk(&world, chunk);
        let mut after = before.clone();
        after[0] = CellState {
            tile: Tile::Planks,
            wall: Wall::Planks,
            water: 0,
        };
        after[CHUNK_CELLS - 1] = CellState {
            tile: Tile::Air,
            wall: Wall::None,
            water: 3,
        };
        let delta = diff_cells(chunk, 9, &before, &after);
        let expected = delta.changes.len();
        assert_eq!(apply_delta_to_world(&mut world, &delta), Ok(expected));
        assert_eq!(extract_chunk(&world, chunk), after);
        assert_eq!(apply_delta_to_world(&mut world, &delta), Ok(0));

        // World is 240x120, so chunk (7, 3) spans x 224..256, y 96..128:
        // cells past x=239 or y=119 are padding and must not be written.
        let edge = ChunkCoord::new(7, 3);
        let padding = ChunkDelta {
            chunk: edge,
            tick: 10,
            changes: vec![CellChange {
                index: edge.cell_index(240, 100).unwrap(),
                state: CellState {
                    tile: Tile::Brick,
                    wall: Wall::None,
                    water: 0,
                },
            }],
        };
        assert_eq!(
            apply_delta_to_world(&mut world, &padding),
            Err(NetError::TileOutOfWorld(240, 100))
        );
        // Extracting that edge chunk pads with EMPTY instead of panicking.
        let cells = extract_chunk(&world, edge);
        assert_eq!(cells.len(), CHUNK_CELLS);
        assert_eq!(
            cells[edge.cell_index(240, 100).unwrap() as usize],
            CellState::EMPTY
        );
    }
}
