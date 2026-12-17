//! Undermere core: a deterministic, headless 2D dig-and-build sandbox simulation.
//!
//! Everything here is original work. The simulation has no rendering or I/O
//! dependencies so it can be tested, benchmarked, and run on a server exactly
//! as it runs in the client. Given the same seed and the same inputs, every
//! run produces the same world.

#![allow(unknown_lints)]
#![allow(clippy::manual_is_multiple_of)]
#![allow(clippy::chunks_exact_to_as_chunks)]

pub mod net;

use std::collections::VecDeque;

/// Tiles are addressed in tile units; entities use fractional tile units.
pub const TILE: f32 = 1.0;
pub const GRAVITY: f32 = 34.0;
pub const MAX_FALL: f32 = 30.0;
/// Genre-standard feel constants (public documented measurements, original code).
/// Tiles are ~2 ft, so 11 tiles/s is about 15 mph.
pub const RUN_SPEED: f32 = 11.0;
pub const GROUND_ACCEL: f32 = 90.0;
pub const AIR_ACCEL: f32 = 55.0;
pub const GROUND_FRICTION: f32 = 85.0;
pub const JUMP_VELOCITY: f32 = 20.4; // measured ~5.95 tile jump at GRAVITY (audit probe)
pub const REACH: f32 = 5.6; // centre-to-centre; straight-line 5 tiles must work
pub const SWING_TIME: f32 = 0.22;
pub const PLACE_TIME: f32 = 0.12;
pub const BREATH_SECONDS: f32 = 20.0;
pub const DAY_LENGTH_TICKS: u64 = 60 * 60 * 24; // 24 min cycle: 15 day + 9 night (genre standard)
pub const DAY_TICKS: u64 = 60 * 60 * 15;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum Tile {
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
    Deepstone = 4,
    Sand = 5,
    Wood = 6,
    Leaves = 7,
    Planks = 8,
    Torch = 9,
    CopperOre = 10,
    IronOre = 11,
    Glowcrystal = 12,
    Bedrock = 13,
    Glass = 14,
    Brick = 15,
    Workbench = 16,
}

impl Tile {
    pub fn from_u8(v: u8) -> Tile {
        match v {
            1 => Tile::Grass,
            2 => Tile::Dirt,
            3 => Tile::Stone,
            4 => Tile::Deepstone,
            5 => Tile::Sand,
            6 => Tile::Wood,
            7 => Tile::Leaves,
            8 => Tile::Planks,
            9 => Tile::Torch,
            10 => Tile::CopperOre,
            11 => Tile::IronOre,
            12 => Tile::Glowcrystal,
            13 => Tile::Bedrock,
            14 => Tile::Glass,
            15 => Tile::Brick,
            16 => Tile::Workbench,
            _ => Tile::Air,
        }
    }
    pub fn solid(self) -> bool {
        // Tree trunks/canopies and torches are walk-through (genre standard:
        // trees are background objects you chop, not walls). Planks/brick
        // are the solid building materials.
        !matches!(
            self,
            Tile::Air | Tile::Torch | Tile::Wood | Tile::Leaves | Tile::Workbench
        )
    }
    pub fn hardness(self) -> f32 {
        match self {
            Tile::Air | Tile::Torch => 0.0,
            Tile::Leaves => 0.15,
            Tile::Grass | Tile::Dirt | Tile::Sand => 0.4,
            Tile::Wood | Tile::Planks | Tile::Workbench => 0.8,
            Tile::Stone | Tile::CopperOre => 1.2,
            Tile::IronOre | Tile::Brick | Tile::Glass => 1.6,
            Tile::Deepstone | Tile::Glowcrystal => 2.4,
            Tile::Bedrock => f32::INFINITY,
        }
    }
    pub fn light_emission(self) -> u8 {
        // Sky light caps at 15; emitters go above it so their pool reaches
        // ~4 tiles farther than a plain 15 would (visual QA issue #6).
        match self {
            Tile::Torch => 18,
            Tile::Glowcrystal => 15,
            _ => 0,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Tile::Air => "air",
            Tile::Grass => "grass",
            Tile::Dirt => "dirt",
            Tile::Stone => "stone",
            Tile::Deepstone => "deepstone",
            Tile::Sand => "sand",
            Tile::Wood => "wood",
            Tile::Leaves => "leaves",
            Tile::Planks => "planks",
            Tile::Torch => "torch",
            Tile::CopperOre => "copper ore",
            Tile::IronOre => "iron ore",
            Tile::Glowcrystal => "glowcrystal",
            Tile::Bedrock => "bedrock",
            Tile::Glass => "glass",
            Tile::Brick => "brick",
            Tile::Workbench => "workbench",
        }
    }
    /// Base RGB color; the renderer shades it by light level and adds
    /// deterministic per-tile variation.
    pub fn color(self) -> (u8, u8, u8) {
        match self {
            Tile::Air => (0, 0, 0),
            Tile::Grass => (74, 160, 62),
            Tile::Dirt => (134, 96, 67),
            Tile::Stone => (128, 128, 138),
            Tile::Deepstone => (72, 70, 92),
            Tile::Sand => (220, 205, 150),
            Tile::Wood => (110, 82, 52),
            Tile::Leaves => (52, 128, 58),
            Tile::Planks => (176, 138, 90),
            Tile::Torch => (255, 190, 80),
            Tile::CopperOre => (150, 105, 80),
            Tile::IronOre => (160, 150, 145),
            Tile::Glowcrystal => (120, 230, 255),
            Tile::Bedrock => (45, 45, 52),
            Tile::Glass => (190, 225, 235),
            Tile::Brick => (165, 80, 70),
            Tile::Workbench => (150, 104, 58),
        }
    }
}

/// Background wall layer, rendered behind foreground tiles. Placeable
/// (shift + place in the client); auto-filled underground by worldgen so
/// caves read as enclosed space instead of open sky.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(u8)]
pub enum Wall {
    None = 0,
    Dirt = 1,
    Stone = 2,
    Planks = 3,
    Brick = 4,
}
impl Wall {
    pub fn from_u8(v: u8) -> Wall {
        match v {
            1 => Wall::Dirt,
            2 => Wall::Stone,
            3 => Wall::Planks,
            4 => Wall::Brick,
            _ => Wall::None,
        }
    }
    /// The inventory tile that places / drops this wall, if any.
    pub fn tile(self) -> Option<Tile> {
        match self {
            Wall::None => None,
            Wall::Dirt => Some(Tile::Dirt),
            Wall::Stone => Some(Tile::Stone),
            Wall::Planks => Some(Tile::Planks),
            Wall::Brick => Some(Tile::Brick),
        }
    }
    pub fn from_tile(t: Tile) -> Option<Wall> {
        match t {
            Tile::Dirt | Tile::Grass => Some(Wall::Dirt),
            Tile::Stone => Some(Wall::Stone),
            Tile::Planks | Tile::Wood => Some(Wall::Planks),
            Tile::Brick => Some(Wall::Brick),
            _ => None,
        }
    }
}

/// Small deterministic RNG (xoshiro-style splitmix). No external deps.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut z = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        self.0 = z;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub fn below(&mut self, n: u32) -> u32 {
        (self.next_u64() % n as u64) as u32
    }
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }
}

fn hash2(seed: u64, x: i32, y: i32) -> u64 {
    let mut h = seed ^ (x as i64 as u64).wrapping_mul(0xA24B_AED4_963E_E407);
    h ^= (y as i64 as u64).wrapping_mul(0x9FB2_1C65_1E98_DF25);
    h ^= h >> 29;
    h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^ (h >> 32)
}
fn value_noise(seed: u64, x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (xf, yf) = (x - xi as f32, y - yi as f32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let v = |dx: i32, dy: i32| (hash2(seed, xi + dx, yi + dy) >> 40) as f32 / (1u64 << 24) as f32;
    let top = v(0, 0) + (v(1, 0) - v(0, 0)) * s(xf);
    let bot = v(0, 1) + (v(1, 1) - v(0, 1)) * s(xf);
    top + (bot - top) * s(yf)
}
fn fbm(seed: u64, x: f32, y: f32, octaves: u32) -> f32 {
    let (mut amp, mut freq, mut sum, mut norm) = (0.5f32, 1.0f32, 0.0f32, 0.0f32);
    for o in 0..octaves {
        sum += amp * value_noise(seed + o as u64 * 101, x * freq, y * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / norm
}

#[derive(Clone, Debug)]
pub struct World {
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<Tile>,
    /// Background wall per cell.
    pub walls: Vec<Wall>,
    /// 0 = dry, 1..=8 water level.
    pub water: Vec<u8>,
    pub light: Vec<u8>,
    pub seed: u64,
    pub surface: Vec<i32>,
    /// Alternates each water step so 1-level differences can flatten
    /// without oscillating back and forth.
    pub water_phase: bool,
}

impl World {
    /// Deterministic FNV-1a checksum over dimensions, seed, tiles,
    /// walls, water and light, in cell order. This is the single
    /// definition shared by the bench example and the pinned CI test:
    /// any silent change to worldgen or lighting output changes this
    /// value, and an intentional change must update the pinned
    /// expectation in the same change (that diff is the review signal).
    pub fn checksum(&self) -> u64 {
        fn mix(hash: u64, byte: u8) -> u64 {
            (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3)
        }
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for v in [self.width as u64, self.height as u64, self.seed] {
            for byte in v.to_le_bytes() {
                hash = mix(hash, byte);
            }
        }
        for tile in &self.tiles {
            hash = mix(hash, *tile as u8);
        }
        for wall in &self.walls {
            hash = mix(hash, *wall as u8);
        }
        for &level in &self.water {
            hash = mix(hash, level);
        }
        for &level in &self.light {
            hash = mix(hash, level);
        }
        hash
    }
    pub fn idx(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            None
        } else {
            Some(y as usize * self.width + x as usize)
        }
    }
    pub fn get(&self, x: i32, y: i32) -> Tile {
        self.idx(x, y)
            .map(|i| self.tiles[i])
            .unwrap_or(Tile::Bedrock)
    }
    pub fn set(&mut self, x: i32, y: i32, t: Tile) {
        if let Some(i) = self.idx(x, y) {
            self.tiles[i] = t;
        }
    }
    pub fn get_wall(&self, x: i32, y: i32) -> Wall {
        self.idx(x, y).map(|i| self.walls[i]).unwrap_or(Wall::None)
    }
    pub fn set_wall(&mut self, x: i32, y: i32, w: Wall) {
        if let Some(i) = self.idx(x, y) {
            self.walls[i] = w;
        }
    }
    pub fn solid_at(&self, x: i32, y: i32) -> bool {
        self.get(x, y).solid()
    }
    pub fn spawn(&self) -> (f32, f32) {
        // Nearest column to centre with real ground (not canopy/water) and
        // two clear tiles above it, so respawn never drops the player
        // through a tree or into a lake.
        let cx = (self.width / 2) as i32;
        for d in 0..self.width as i32 {
            for x in [cx + d, cx - d] {
                if x < 1 || x as usize + 1 >= self.width {
                    continue;
                }
                let gy = self.surface[x as usize];
                let ground = self.get(x, gy);
                if matches!(ground, Tile::Grass | Tile::Dirt | Tile::Stone | Tile::Sand)
                    && self.get(x, gy - 1) == Tile::Air
                    && self.get(x, gy - 2) == Tile::Air
                    && self
                        .water
                        .get(((gy - 1) as usize) * self.width + x as usize)
                        .copied()
                        .unwrap_or(0)
                        == 0
                {
                    return (x as f32 + 0.5, gy as f32 - 1.8);
                }
            }
        }
        (cx as f32 + 0.5, self.surface[cx as usize] as f32 - 1.8)
    }

    /// Generate a world. Deterministic for a given seed and size.
    pub fn generate(seed: u64, width: usize, height: usize) -> World {
        let mut rng = Rng::new(seed);
        let mut tiles = vec![Tile::Air; width * height];
        let mut surface = vec![0i32; width];
        let base = (height as f32 * 0.32) as i32;
        for (x, s) in surface.iter_mut().enumerate() {
            let hills = fbm(seed, x as f32 * 0.012, 0.0, 4);
            let detail = fbm(seed ^ 7, x as f32 * 0.06, 3.0, 3);
            let sy = base + ((hills - 0.5) * 46.0) as i32 + ((detail - 0.5) * 8.0) as i32;
            *s = sy.clamp(12, height as i32 - 40);
        }
        for x in 0..width {
            let sy = surface[x];
            for y in 0..height {
                let yi = y as i32;
                let depth = yi - sy;
                let t = if yi >= height as i32 - 2 {
                    Tile::Bedrock
                } else if depth < 0 {
                    Tile::Air
                } else if depth == 0 {
                    Tile::Grass
                } else if depth <= 4 {
                    Tile::Dirt
                } else {
                    // Caves: two noise fields, tunnels where both are near mid.
                    let n1 = fbm(seed ^ 0xCA7E, x as f32 * 0.045, y as f32 * 0.06, 3);
                    let n2 = fbm(seed ^ 0xBEEF, x as f32 * 0.02, y as f32 * 0.028, 3);
                    let cave = (n1 - 0.5).abs() < 0.045 && depth > 6;
                    let cavern = n2 > 0.68 && depth > 30;
                    if cave || cavern {
                        Tile::Air
                    } else if depth > (height as i32) / 3 {
                        Tile::Deepstone
                    } else {
                        Tile::Stone
                    }
                };
                tiles[y * width + x] = t;
            }
        }
        // Ore veins + glowcrystal clusters.
        let veins = (width * height) / 900;
        for _ in 0..veins {
            let x = rng.below(width as u32) as i32;
            let y = (base + 10) + rng.below((height as i32 - base - 16).max(1) as u32) as i32;
            let depth = y - surface[x as usize];
            let ore = if depth > height as i32 / 3 && rng.chance(0.35) {
                Tile::Glowcrystal
            } else if depth > 45 && rng.chance(0.5) {
                Tile::IronOre
            } else {
                Tile::CopperOre
            };
            let size = 3 + rng.below(6);
            let (mut cx, mut cy) = (x, y);
            for _ in 0..size {
                if matches!(
                    tiles.get(cy as usize * width + cx as usize),
                    Some(Tile::Stone) | Some(Tile::Deepstone)
                ) {
                    tiles[cy as usize * width + cx as usize] = ore;
                }
                cx += rng.below(3) as i32 - 1;
                cy += rng.below(3) as i32 - 1;
                cx = cx.clamp(1, width as i32 - 2);
                cy = cy.clamp(1, height as i32 - 3);
            }
        }
        // Lakes in surface dips + underground pools.
        let mut water = vec![0u8; width * height];
        for x in 2..width - 2 {
            let sy = surface[x];
            if surface[x - 2] < sy && surface[x + 2] < sy && rng.chance(0.10) {
                for dx in -2..=2i32 {
                    let xx = x as i32 + dx;
                    let yy = surface[xx as usize];
                    tiles[yy as usize * width + xx as usize] = Tile::Sand;
                    water[(yy - 1) as usize * width + xx as usize] = 8;
                }
            }
        }
        // Trees.
        let mut x = 4i32;
        while x < width as i32 - 4 {
            if rng.chance(0.30) {
                let sy = surface[x as usize];
                if tiles[sy as usize * width + x as usize] == Tile::Grass {
                    let trunk = 4 + rng.below(3) as i32;
                    for dy in 1..=trunk {
                        tiles[(sy - dy) as usize * width + x as usize] = Tile::Wood;
                    }
                    // Canopy: 3-5 overlapping ellipse clusters, never a
                    // rectangle silhouette (visual QA issue #7).
                    let clusters = 3 + rng.below(3);
                    for ci in 0..clusters {
                        // First cluster centred on the trunk top so the
                        // canopy always connects to the trunk.
                        let ccx = if ci == 0 { 0 } else { rng.below(3) as i32 - 1 };
                        let ccy = trunk + if ci == 0 { 0 } else { rng.below(3) as i32 };
                        let rx = 1.7 + rng.f32() * 1.3;
                        let ry = 1.8 + rng.f32() * 1.0;
                        for dy in ccy - 3..=ccy + 3 {
                            for dx in ccx - 3..=ccx + 3 {
                                let ex = (dx - ccx) as f32 / rx;
                                let ey = (dy - ccy) as f32 / ry;
                                if ex * ex + ey * ey > 1.0 {
                                    continue;
                                }
                                let tx = x + dx;
                                let ty = sy - dy;
                                if tx < 1 || ty < 1 || tx as usize >= width - 1 {
                                    continue;
                                }
                                let i = ty as usize * width + tx as usize;
                                if tiles[i] == Tile::Air {
                                    tiles[i] = Tile::Leaves;
                                }
                            }
                        }
                    }
                    x += 3;
                }
            }
            x += 1 + rng.below(3) as i32;
        }
        // Background walls underground: dirt near the surface, stone deep.
        let mut walls = vec![Wall::None; width * height];
        for x in 0..width {
            for y in 0..height {
                let depth = y as i32 - surface[x];
                if depth > 2 {
                    walls[y * width + x] = if depth < 26 { Wall::Dirt } else { Wall::Stone };
                }
            }
        }
        let mut w = World {
            width,
            height,
            tiles,
            walls,
            water,
            light: vec![0; width * height],
            seed,
            surface,
            water_phase: false,
        };
        w.recompute_light(15);
        w
    }

    /// Flood-fill lighting. `sky` is daylight level 0..=15.
    pub fn recompute_light(&mut self, sky: u8) {
        for l in self.light.iter_mut() {
            *l = 0;
        }
        let mut queue: VecDeque<(i32, i32)> = VecDeque::new();
        for x in 0..self.width as i32 {
            // Sky light falls until it hits solid ground.
            let mut y = 0;
            while y < self.height as i32 && !self.solid_at(x, y) {
                let i = y as usize * self.width + x as usize;
                if sky > self.light[i] {
                    self.light[i] = sky;
                    queue.push_back((x, y));
                }
                y += 1;
            }
        }
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                let e = self.get(x, y).light_emission();
                if e > 0 {
                    let i = y as usize * self.width + x as usize;
                    if e > self.light[i] {
                        self.light[i] = e;
                        queue.push_back((x, y));
                    }
                }
            }
        }
        while let Some((x, y)) = queue.pop_front() {
            let cur = self.light[y as usize * self.width + x as usize];
            if cur <= 1 {
                continue;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if let Some(i) = self.idx(nx, ny) {
                    let cost = if self.tiles[i].solid() { 2 } else { 1 };
                    let next = cur.saturating_sub(cost);
                    if next > self.light[i] {
                        self.light[i] = next;
                        queue.push_back((nx, ny));
                    }
                }
            }
        }
    }

    /// Regional lighting around a centre (the full-world recompute is
    /// ~11ms on a 2400x600 world: a visible hitch on every dig/place and
    /// every 30 ticks). Only the region is rewritten; sky seeding scans
    /// each column from the top so caves under a roof stay dark, and
    /// emitters just outside the region still bleed in.
    pub fn recompute_light_region(&mut self, sky: u8, cx: i32, cy: i32, hw: i32, hh: i32) {
        let x0 = (cx - hw).max(0);
        let x1 = (cx + hw).min(self.width as i32 - 1);
        let y0 = (cy - hh).max(0);
        let y1 = (cy + hh).min(self.height as i32 - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let i = y as usize * self.width + x as usize;
                self.light[i] = 0;
            }
        }
        let mut queue: VecDeque<(i32, i32)> = VecDeque::new();
        for x in x0..=x1 {
            let mut open = true;
            let mut y = 0;
            while y < y0 {
                if self.solid_at(x, y) {
                    open = false;
                    break;
                }
                y += 1;
            }
            if !open {
                continue;
            }
            let mut y = y0;
            while y <= y1 && !self.solid_at(x, y) {
                let i = y as usize * self.width + x as usize;
                if sky > self.light[i] {
                    self.light[i] = sky;
                    queue.push_back((x, y));
                }
                y += 1;
            }
        }
        for y in (y0 - 8).max(0)..=(y1 + 8).min(self.height as i32 - 1) {
            for x in (x0 - 8).max(0)..=(x1 + 8).min(self.width as i32 - 1) {
                let e = self.get(x, y).light_emission();
                if e > 0 {
                    // Seed emitters inside the region directly; outside
                    // ones seed their nearest region-edge cell attenuated.
                    let sx = x.clamp(x0, x1);
                    let sy = y.clamp(y0, y1);
                    let dist = (x - sx).abs() + (y - sy).abs();
                    let v = e.saturating_sub(dist as u8);
                    let i = sy as usize * self.width + sx as usize;
                    if v > self.light[i] {
                        self.light[i] = v;
                        queue.push_back((sx, sy));
                    }
                }
            }
        }
        while let Some((x, y)) = queue.pop_front() {
            let cur = self.light[y as usize * self.width + x as usize];
            if cur <= 1 {
                continue;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if nx < x0 || nx > x1 || ny < y0 || ny > y1 {
                    continue;
                }
                let i = ny as usize * self.width + nx as usize;
                let cost = if self.tiles[i].solid() { 2 } else { 1 };
                let next = cur.saturating_sub(cost);
                if next > self.light[i] {
                    self.light[i] = next;
                    queue.push_back((nx, ny));
                }
            }
        }
    }

    /// One cellular water step over the whole world (tests/tools).
    pub fn step_water(&mut self) {
        let (w, h) = (self.width as i32, self.height as i32);
        self.step_water_region(0, 0, w - 1, h - 1);
    }
    /// Water step over a region only: the full-world scan + 1.4MB clone
    /// every other tick was the dominant sim cost on a 2400x600 world.
    pub fn step_water_region(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let w = self.width;
        let x0 = x0.max(0) as usize;
        let y0 = y0.max(0) as usize;
        let x1 = (x1.min(self.width as i32 - 1)).max(0) as usize;
        let y1 = (y1.min(self.height as i32 - 1)).max(0) as usize;
        self.water_phase = !self.water_phase;
        let phase = self.water_phase;
        let mut next = self.water.clone();
        for y in (y0..=y1).rev() {
            for x in x0..=x1 {
                let i = y * w + x;
                let level = self.water[i];
                if level == 0 || self.tiles[i].solid() {
                    continue;
                }
                // Down.
                if y + 1 < self.height {
                    let below = (y + 1) * w + x;
                    if !self.tiles[below].solid() && next[below] < 8 {
                        let move_amt = level.min(8 - next[below]);
                        next[i] -= move_amt;
                        next[below] += move_amt;
                        continue;
                    }
                }
                // Sideways toward lower level. A 1-level difference also
                // flattens, but only on alternating phases/columns so it
                // cannot ping-pong: equilibrium is flat, not a staircase.
                for dx in [-1i32, 1] {
                    let nx = x as i32 + dx;
                    if nx < 0 || nx as usize >= w {
                        continue;
                    }
                    let ni = y * w + nx as usize;
                    if self.tiles[ni].solid() {
                        continue;
                    }
                    let diff = next[i] as i32 - next[ni] as i32;
                    let amt = if diff > 1 {
                        ((diff / 2).max(1) as u8).min(next[i])
                    } else if diff == 1 && ((x % 2 == 0) == phase) {
                        1.min(next[i])
                    } else {
                        0
                    };
                    if amt > 0 {
                        next[i] -= amt;
                        next[ni] += amt;
                    }
                }
            }
        }
        self.water = next;
    }

    /// Sand falls when unsupported (whole world; tests/tools).
    pub fn step_sand(&mut self) {
        let (w, h) = (self.width as i32, self.height as i32);
        self.step_sand_region(0, 0, w - 1, h - 1);
    }
    pub fn step_sand_region(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let x0 = x0.max(0) as usize;
        let y0 = y0.max(0) as usize;
        let x1 = (x1.min(self.width as i32 - 1)).max(0) as usize;
        let y1 = (y1.min(self.height as i32 - 2)).max(0) as usize;
        for y in (y0..=y1).rev() {
            for x in x0..=x1 {
                let i = y * self.width + x;
                if self.tiles[i] == Tile::Sand {
                    let below = i + self.width;
                    // Only fall into open air (swapping with water). Falling
                    // onto a torch/leaves/wood must not delete them.
                    if self.tiles[below] == Tile::Air {
                        self.tiles[below] = Tile::Sand;
                        self.tiles[i] = Tile::Air;
                        self.water.swap(i, below);
                    }
                }
            }
        }
    }

    pub fn save(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32 + self.tiles.len() * 3);
        out.extend_from_slice(b"UNDM2");
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(&(self.width as u32).to_le_bytes());
        out.extend_from_slice(&(self.height as u32).to_le_bytes());
        out.extend(self.tiles.iter().map(|t| *t as u8));
        out.extend_from_slice(&self.water);
        out.extend(self.walls.iter().map(|w| *w as u8));
        out
    }
    pub fn load(bytes: &[u8]) -> Option<World> {
        if bytes.len() < 21 || (&bytes[0..5] != b"UNDM1" && &bytes[0..5] != b"UNDM2") {
            return None;
        }
        let v2 = &bytes[0..5] == b"UNDM2";
        let seed = u64::from_le_bytes(bytes[5..13].try_into().ok()?);
        let width = u32::from_le_bytes(bytes[13..17].try_into().ok()?) as usize;
        let height = u32::from_le_bytes(bytes[17..21].try_into().ok()?) as usize;
        if width == 0 || height == 0 || width > 20_000 || height > 5_000 {
            return None;
        }
        let n = width.checked_mul(height)?;
        if n > 40_000_000 || bytes.len() < 21 + n * if v2 { 3 } else { 2 } {
            return None;
        }
        let tiles: Vec<Tile> = bytes[21..21 + n]
            .iter()
            .map(|b| Tile::from_u8(*b))
            .collect();
        let water: Vec<u8> = bytes[21 + n..21 + 2 * n]
            .iter()
            .map(|v| (*v).min(8))
            .collect();
        let walls: Vec<Wall> = if v2 {
            bytes[21 + 2 * n..21 + 3 * n]
                .iter()
                .map(|b| Wall::from_u8(*b))
                .collect()
        } else {
            vec![Wall::None; n]
        };
        let mut surface = vec![height as i32 - 1; width];
        for x in 0..width {
            for y in 0..height {
                if tiles[y * width + x].solid()
                    && !matches!(tiles[y * width + x], Tile::Leaves | Tile::Wood)
                {
                    surface[x] = y as i32;
                    break;
                }
            }
        }
        let mut w = World {
            width,
            height,
            tiles,
            walls,
            water,
            light: vec![0; n],
            seed,
            surface,
            water_phase: false,
        };
        w.recompute_light(15);
        Some(w)
    }
}

pub fn approach(v: f32, target: f32, max_delta: f32) -> f32 {
    if v < target {
        (v + max_delta).min(target)
    } else {
        (v - max_delta).max(target)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub w: f32,
    pub h: f32,
    pub on_ground: bool,
}
impl Body {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Body {
        Body {
            x,
            y,
            vx: 0.0,
            vy: 0.0,
            w,
            h,
            on_ground: false,
        }
    }
    fn collides(&self, world: &World) -> bool {
        let x0 = self.x.floor() as i32;
        let x1 = (self.x + self.w - 0.001).floor() as i32;
        let y0 = self.y.floor() as i32;
        let y1 = (self.y + self.h - 0.001).floor() as i32;
        for ty in y0..=y1 {
            for tx in x0..=x1 {
                if world.solid_at(tx, ty) {
                    return true;
                }
            }
        }
        false
    }
    /// Axis-separated AABB movement against the tile grid.
    /// Substepped so no body can tunnel through a 1-tile wall at speed,
    /// with 1-tile auto step-up (genre standard: hills are walkable).
    pub fn step(&mut self, world: &World, dt: f32) {
        self.step_env(world, dt, GRAVITY, MAX_FALL, false);
    }
    pub fn step_env(&mut self, world: &World, dt: f32, gravity: f32, max_fall: f32, swim: bool) {
        if dt <= 0.0 {
            return;
        }
        self.vy = (self.vy + gravity * dt).min(max_fall);
        let dist = (self.vx.abs() * dt).max(self.vy.abs() * dt);
        let steps = ((dist / 0.25).ceil() as i32).clamp(1, 64);
        let sdt = dt / steps as f32;
        let was_ground = self.on_ground;
        self.on_ground = false;
        for _ in 0..steps {
            // X axis, with step-up over a single tile when grounded-ish.
            let ox = self.x;
            self.x += self.vx * sdt;
            if self.collides(world) {
                let mut stepped = false;
                if self.vx != 0.0 && (was_ground || self.on_ground || self.vy >= 0.0 || swim) {
                    let oy = self.y;
                    self.y = (self.y + self.h).floor() - self.h - 1.001;
                    if !self.collides(world) {
                        stepped = true;
                    } else {
                        self.y = oy;
                    }
                }
                if !stepped {
                    self.x = ox;
                    // Advance to contact in small increments (no snap teleport).
                    let dir = self.vx.signum();
                    for _ in 0..16 {
                        self.x += dir * 0.02;
                        if self.collides(world) {
                            self.x -= dir * 0.02;
                            break;
                        }
                    }
                    self.vx = 0.0;
                }
            }
            // Y axis.
            let oy = self.y;
            self.y += self.vy * sdt;
            if self.collides(world) {
                self.y = oy;
                let dir = self.vy.signum();
                for _ in 0..16 {
                    self.y += dir * 0.02;
                    if self.collides(world) {
                        self.y -= dir * 0.02;
                        break;
                    }
                }
                if self.vy > 0.0 {
                    self.on_ground = true;
                }
                self.vy = 0.0;
            }
        }
        // Standing check: gravity may be zero in water; probe below.
        if !self.on_ground {
            let oy = self.y;
            self.y += 0.03;
            if self.collides(world) {
                self.on_ground = true;
            }
            self.y = oy;
        }
    }
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnemyKind {
    Mireling,    // hops toward the player
    Cavebat,     // flies, sine swoop
    Brambleboar, // charges on the ground
}
#[derive(Clone, Debug)]
pub struct Enemy {
    pub kind: EnemyKind,
    pub body: Body,
    pub hp: i32,
    pub hop_timer: f32,
    pub phase: f32,
    pub knockback: f32,
}
impl Enemy {
    pub fn new(kind: EnemyKind, x: f32, y: f32) -> Enemy {
        let (w, h, hp) = match kind {
            EnemyKind::Mireling => (0.9, 0.7, 20),
            EnemyKind::Cavebat => (0.8, 0.5, 12),
            EnemyKind::Brambleboar => (1.3, 0.9, 45),
        };
        Enemy {
            kind,
            body: Body::new(x, y, w, h),
            hp,
            hop_timer: 0.0,
            phase: 0.0,
            knockback: 0.0,
        }
    }
    pub fn damage(&self) -> i32 {
        match self.kind {
            EnemyKind::Mireling => 6,
            EnemyKind::Cavebat => 5,
            EnemyKind::Brambleboar => 12,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Drop {
    pub tile: Tile,
    pub body: Body,
    pub count: u32,
}

#[derive(Clone, Debug)]
pub struct Inventory {
    pub slots: Vec<Option<(Tile, u32)>>,
    pub selected: usize,
}
impl Inventory {
    pub fn new() -> Inventory {
        let mut inv = Inventory {
            slots: vec![None; 50], // 10 hotbar + 40 backpack (genre standard)
            selected: 0,
        };
        inv.add(Tile::Torch, 12);
        inv.add(Tile::Dirt, 30);
        inv.add(Tile::Planks, 20);
        inv
    }
    pub fn add(&mut self, tile: Tile, count: u32) -> u32 {
        if tile == Tile::Air {
            return count;
        }
        let mut left = count;
        for (t, c) in self.slots.iter_mut().flatten() {
            if *t == tile && *c < 999 {
                let take = left.min(999 - *c);
                *c += take;
                left -= take;
                if left == 0 {
                    return 0;
                }
            }
        }
        for slot in self.slots.iter_mut() {
            if slot.is_none() && left > 0 {
                let take = left.min(999);
                *slot = Some((tile, take));
                left -= take;
                if left == 0 {
                    return 0;
                }
            }
        }
        left
    }
    pub fn take_selected(&mut self) -> Option<Tile> {
        if let Some((t, c)) = &mut self.slots[self.selected] {
            let tile = *t;
            *c -= 1;
            if *c == 0 {
                self.slots[self.selected] = None;
            }
            Some(tile)
        } else {
            None
        }
    }
    /// Remove up to `count` of `tile` across slots. Returns how many were
    /// actually removed; callers that need all-or-nothing check `count`
    /// first (crafting does).
    pub fn remove(&mut self, tile: Tile, mut count: u32) -> u32 {
        let mut removed = 0;
        for slot in self.slots.iter_mut() {
            if count == 0 {
                break;
            }
            if let Some((t, c)) = slot {
                if *t == tile {
                    let take = (*c).min(count);
                    *c -= take;
                    count -= take;
                    removed += take;
                    if *c == 0 {
                        *slot = None;
                    }
                }
            }
        }
        removed
    }
    pub fn count(&self, tile: Tile) -> u32 {
        self.slots
            .iter()
            .flatten()
            .filter(|(t, _)| *t == tile)
            .map(|(_, c)| *c)
            .sum()
    }
}
impl Default for Inventory {
    fn default() -> Self {
        Self::new()
    }
}

/// Pickaxe tier: multiplies dig power. Crafted at a workbench; the
/// starting tool is tier 0 so early digging matches the pre-crafting game.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum PickTier {
    #[default]
    Starter = 0,
    Stone = 1,
    Iron = 2,
}
impl PickTier {
    pub fn dig_multiplier(self) -> f32 {
        match self {
            PickTier::Starter => 1.0,
            PickTier::Stone => 1.8,
            PickTier::Iron => 2.8,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            PickTier::Starter => "starter pick",
            PickTier::Stone => "stone pickaxe",
            PickTier::Iron => "iron pickaxe",
        }
    }
    fn from_u8(v: u8) -> PickTier {
        match v {
            1 => PickTier::Stone,
            2 => PickTier::Iron,
            _ => PickTier::Starter,
        }
    }
}

/// Everything the crafting menu shows for one recipe: what you have,
/// what is missing, and whether the only blocker is the workbench.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeStatus {
    pub craftable: bool,
    /// (ingredient, have, need) per input, in recipe order.
    pub ingredients: Vec<(Tile, u32, u32)>,
    /// Recipe needs a workbench and none is within reach.
    pub missing_workbench: bool,
    /// Tool recipe whose tier you already own or beat.
    pub tool_owned: bool,
}

/// One crafting recipe as data. Exactly one of `output` / `tool` is set.
#[derive(Clone, Copy, Debug)]
pub struct Recipe {
    pub name: &'static str,
    pub inputs: &'static [(Tile, u32)],
    pub output: Option<(Tile, u32)>,
    pub tool: Option<PickTier>,
    pub needs_workbench: bool,
}

/// All recipes, in the order the client lists them (keys C then 1-7 in
/// the client, or Input.craft with an index into this table).
pub const RECIPES: &[Recipe] = &[
    Recipe {
        name: "planks",
        inputs: &[(Tile::Wood, 1)],
        output: Some((Tile::Planks, 4)),
        tool: None,
        needs_workbench: false,
    },
    Recipe {
        name: "torches",
        inputs: &[(Tile::Wood, 1), (Tile::Leaves, 2)],
        output: Some((Tile::Torch, 4)),
        tool: None,
        needs_workbench: false,
    },
    Recipe {
        name: "workbench",
        inputs: &[(Tile::Planks, 4)],
        output: Some((Tile::Workbench, 1)),
        tool: None,
        needs_workbench: false,
    },
    Recipe {
        name: "stone pickaxe",
        inputs: &[(Tile::Stone, 3), (Tile::Planks, 2)],
        output: None,
        tool: Some(PickTier::Stone),
        needs_workbench: true,
    },
    Recipe {
        name: "iron pickaxe",
        inputs: &[(Tile::IronOre, 3), (Tile::Planks, 2)],
        output: None,
        tool: Some(PickTier::Iron),
        needs_workbench: true,
    },
    Recipe {
        name: "bricks",
        inputs: &[(Tile::Stone, 2)],
        output: Some((Tile::Brick, 2)),
        tool: None,
        needs_workbench: true,
    },
    Recipe {
        name: "glass",
        inputs: &[(Tile::Sand, 2)],
        output: Some((Tile::Glass, 2)),
        tool: None,
        needs_workbench: true,
    },
];

/// Crafting-menu panel geometry in virtual pixels (the renderer's
/// 16px-per-tile space). Renderer and client hit-test share these so
/// a clicked row is always the row drawn under the cursor.
pub const CRAFT_PANEL_X: f32 = 12.0;
pub const CRAFT_PANEL_Y: f32 = 56.0;
/// Panel width in virtual pixels: 352 of the 1024-wide virtual frame
/// (64 tiles x 16px), so the menu covers ~34% of the frame width
/// instead of the old 46% (visual QA issue #18). Rows fit because
/// ingredient icons replace ingredient names.
pub const CRAFT_PANEL_W: f32 = 352.0;
// Issue #18 acceptance, checked at compile time: panel <= 35% of the
// 1024px virtual frame width.
const _: () = assert!(CRAFT_PANEL_W <= 0.35 * 64.0 * 16.0);
pub const CRAFT_ROW_H: f32 = 34.0;
pub const CRAFT_HEADER_H: f32 = 44.0;

/// Panel height for the current recipe count, virtual pixels.
pub fn craft_panel_h() -> f32 {
    CRAFT_HEADER_H + RECIPES.len() as f32 * CRAFT_ROW_H + 10.0
}

/// True when a virtual-pixel point is inside the crafting panel.
pub fn craft_panel_contains(x: f32, y: f32) -> bool {
    (CRAFT_PANEL_X..CRAFT_PANEL_X + CRAFT_PANEL_W).contains(&x)
        && (CRAFT_PANEL_Y..CRAFT_PANEL_Y + craft_panel_h()).contains(&y)
}

/// Recipe index whose row contains a virtual-pixel point, if any.
/// Header and footer clicks return None (panel, but no row).
pub fn craft_row_at(x: f32, y: f32) -> Option<usize> {
    if !(CRAFT_PANEL_X..CRAFT_PANEL_X + CRAFT_PANEL_W).contains(&x) {
        return None;
    }
    let rel = y - (CRAFT_PANEL_Y + CRAFT_HEADER_H) + 5.0;
    if rel < 0.0 {
        return None;
    }
    let row = (rel / CRAFT_ROW_H) as usize;
    (row < RECIPES.len()).then_some(row)
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    /// Tile coordinate to dig this tick.
    pub dig: Option<(i32, i32)>,
    /// Tile coordinate to place the selected block.
    pub place: Option<(i32, i32)>,
    /// Tile coordinate to place a background wall from the selected block.
    pub place_wall: Option<(i32, i32)>,
    /// Attack toward this world position.
    pub attack: Option<(f32, f32)>,
    /// Craft RECIPES[index] this tick, if ingredients (and workbench
    /// proximity, when the recipe needs it) allow.
    pub craft: Option<usize>,
    /// Toggle the crafting menu overlay this tick (Tab in the client).
    pub toggle_craft_menu: bool,
    /// Move the crafting-menu keyboard selection this tick: -1 up,
    /// +1 down, 0 none (arrow keys in the client). Menu must be open.
    pub craft_move: i32,
    /// Craft the keyboard-selected recipe this tick (Enter in the
    /// client). Same craftability rules as number keys and clicks.
    pub craft_confirm: bool,
}

pub struct Game {
    pub world: World,
    pub player: Body,
    pub hp: i32,
    pub max_hp: i32,
    pub inventory: Inventory,
    pub enemies: Vec<Enemy>,
    pub drops: Vec<Drop>,
    pub tick: u64,
    pub rng: Rng,
    dig_progress: f32,
    dig_target: Option<(i32, i32)>,
    attack_cooldown: f32,
    hurt_cooldown: f32,
    coyote: f32,
    pub facing: f32,
    pub breath: f32,
    pub swing_count: u64,
    pub pick: PickTier,
    pub crafts_made: u64,
    /// Crafting menu overlay visibility. UI state only: never saved,
    /// never read by the sim, drawn by render_rgb.
    pub craft_menu_open: bool,
    /// Recipe row under the mouse while the menu is open (client-set
    /// via craft_row_at). UI state only, like craft_menu_open.
    pub craft_hover: Option<usize>,
    /// Keyboard-selected recipe row (arrow keys). UI state only, like
    /// craft_hover, but distinct from it: hover is the mouse row, this
    /// is the Enter target. Resets to the first row when the menu
    /// closes, so reopening always starts at the top.
    pub craft_selected: usize,
    jump_buffer: f32,
    prev_jump: bool,
    jump_cut_done: bool,
    hurt_timer: f32,
    swing_timer: f32,
    place_timer: f32,
    fall_distance: f32,
    drown_timer: f32,
}

impl Game {
    pub fn new(seed: u64, width: usize, height: usize) -> Game {
        let world = World::generate(seed, width, height);
        let (sx, sy) = world.spawn();
        Game {
            world,
            player: Body::new(sx - 0.4, sy, 0.8, 1.8),
            hp: 100,
            max_hp: 100,
            inventory: Inventory::new(),
            enemies: Vec::new(),
            drops: Vec::new(),
            tick: 0,
            rng: Rng::new(seed ^ 0x5EED),
            dig_progress: 0.0,
            dig_target: None,
            attack_cooldown: 0.0,
            hurt_cooldown: 0.0,
            coyote: 0.0,
            facing: 1.0,
            breath: BREATH_SECONDS,
            swing_count: 0,
            pick: PickTier::Starter,
            crafts_made: 0,
            craft_menu_open: false,
            craft_hover: None,
            craft_selected: 0,
            jump_buffer: 0.0,
            prev_jump: false,
            jump_cut_done: false,
            hurt_timer: 0.0,
            swing_timer: 0.0,
            place_timer: 0.0,
            fall_distance: 0.0,
            drown_timer: 0.0,
        }
    }
    /// Phase: 0.25 = dawn, 0.5 = noon, 0.75 = dusk, 0.0 = midnight.
    /// Tick 0 is dawn; day lasts 15 min, night 9 min (genre standard).
    pub fn time_of_day(&self) -> f32 {
        let t = self.tick % DAY_LENGTH_TICKS;
        if t < DAY_TICKS {
            0.25 + 0.5 * (t as f32 / DAY_TICKS as f32)
        } else {
            (0.75 + 0.5 * ((t - DAY_TICKS) as f32 / (DAY_LENGTH_TICKS - DAY_TICKS) as f32)) % 1.0
        }
    }
    pub fn sky_light(&self) -> u8 {
        let t = self.time_of_day();
        let sun = ((t - 0.25) * std::f32::consts::TAU).sin(); // peaks at noon
        (1.0 + (sun.max(0.0) * 14.0)) as u8 // night surface is dark: 1, noon 15
    }
    fn relight(&mut self) {
        let (px, py) = self.player.center();
        let sky = self.sky_light();
        self.world
            .recompute_light_region(sky, px as i32, py as i32, 110, 75);
    }

    pub fn in_water(&self) -> bool {
        let (cx, cy) = self.player.center();
        let feet = self.player.y + self.player.h - 0.2;
        [(cx, cy), (cx, feet)].iter().any(|(x, y)| {
            self.world
                .idx(x.floor() as i32, y.floor() as i32)
                .map(|i| self.world.water[i] > 0)
                .unwrap_or(false)
        })
    }
    fn head_underwater(&self) -> bool {
        let (cx, _) = self.player.center();
        self.world
            .idx(cx.floor() as i32, (self.player.y + 0.2).floor() as i32)
            .map(|i| self.world.water[i] >= 4)
            .unwrap_or(false)
    }

    /// A workbench tile within 4 tiles of the player center.
    pub fn near_workbench(&self) -> bool {
        let (px, py) = self.player.center();
        let (cx, cy) = (px.floor() as i32, py.floor() as i32);
        (-4..=4).any(|dy| (-4..=4).any(|dx| self.world.get(cx + dx, cy + dy) == Tile::Workbench))
    }
    pub fn can_craft(&self, recipe: &Recipe) -> bool {
        if recipe.needs_workbench && !self.near_workbench() {
            return false;
        }
        if let Some(tier) = recipe.tool {
            if tier <= self.pick {
                return false; // never downgrade or re-buy the same tool
            }
        }
        recipe
            .inputs
            .iter()
            .all(|(t, c)| self.inventory.count(*t) >= *c)
    }
    /// Menu-facing status for RECIPES[index]; None out of range.
    /// craftable always agrees with can_craft (same rules, one place).
    pub fn recipe_status(&self, index: usize) -> Option<RecipeStatus> {
        let recipe = RECIPES.get(index)?;
        Some(RecipeStatus {
            craftable: self.can_craft(recipe),
            ingredients: recipe
                .inputs
                .iter()
                .map(|(t, need)| (*t, self.inventory.count(*t), *need))
                .collect(),
            missing_workbench: recipe.needs_workbench && !self.near_workbench(),
            tool_owned: recipe.tool.is_some_and(|tier| tier <= self.pick),
        })
    }
    /// Craft RECIPES[index]. All-or-nothing: on failure nothing is
    /// consumed. Returns true when the craft happened.
    pub fn craft(&mut self, index: usize) -> bool {
        let Some(recipe) = RECIPES.get(index) else {
            return false;
        };
        if !self.can_craft(recipe) {
            return false;
        }
        for (t, c) in recipe.inputs {
            self.inventory.remove(*t, *c);
        }
        if let Some((tile, count)) = recipe.output {
            let left = self.inventory.add(tile, count);
            if left > 0 {
                // Full inventory: drop the overflow at the player's feet
                // rather than deleting crafted items.
                let (px, py) = self.player.center();
                self.drops.push(Drop {
                    tile,
                    body: Body::new(px - 0.25, py - 0.25, 0.5, 0.5),
                    count: left,
                });
            }
        }
        if let Some(tier) = recipe.tool {
            self.pick = tier;
        }
        self.crafts_made += 1;
        true
    }

    pub fn step(&mut self, input: Input, dt: f32) {
        if dt <= 0.0 {
            return;
        }
        let dt = dt.min(1.0 / 20.0); // clamp hitches; physics substeps inside
        self.tick += 1;
        if input.toggle_craft_menu {
            self.craft_menu_open = !self.craft_menu_open;
            if !self.craft_menu_open {
                self.craft_selected = 0;
                self.craft_hover = None;
            }
        }
        if self.craft_menu_open {
            if input.craft_move != 0 {
                let len = RECIPES.len() as i32;
                self.craft_selected =
                    (self.craft_selected as i32 + input.craft_move).rem_euclid(len) as usize;
            }
            if input.craft_confirm {
                let index = self.craft_selected;
                self.craft(index);
            }
        }
        if let Some(index) = input.craft {
            self.craft(index);
        }
        let was_ground = self.player.on_ground;
        let in_water = self.in_water();
        // --- Player movement: acceleration + friction, never velocity snaps,
        // so knockback and momentum survive input. ---
        let dir = (input.right as i32 - input.left as i32) as f32;
        if dir != 0.0 {
            self.facing = dir;
        }
        self.hurt_timer = (self.hurt_timer - dt).max(0.0);
        let max_speed = if in_water { 6.0 } else { RUN_SPEED };
        if self.hurt_timer <= 0.0 {
            if dir != 0.0 {
                let accel = if was_ground { GROUND_ACCEL } else { AIR_ACCEL };
                self.player.vx = approach(self.player.vx, dir * max_speed, accel * dt);
            } else if was_ground {
                self.player.vx = approach(self.player.vx, 0.0, GROUND_FRICTION * dt);
            } else {
                self.player.vx = approach(self.player.vx, 0.0, 6.0 * dt); // air drag
            }
        }
        // Jump: coyote + input buffer + variable height (release = cut).
        if was_ground {
            self.coyote = 0.10;
        } else {
            self.coyote -= dt;
        }
        if input.jump && !self.prev_jump {
            self.jump_buffer = 0.12;
        } else {
            self.jump_buffer = (self.jump_buffer - dt).max(0.0);
        }
        if in_water {
            // Swim: hold jump to rise, gentle sink otherwise. A fresh jump
            // press with head above water leaps out (shore exit).
            if input.jump && !self.prev_jump && !self.head_underwater() {
                self.player.vy = -13.5;
            } else if input.jump {
                self.player.vy = approach(self.player.vy, -6.5, 40.0 * dt);
            }
            self.jump_cut_done = false;
        } else if self.jump_buffer > 0.0 && self.coyote > 0.0 {
            self.player.vy = -JUMP_VELOCITY;
            self.coyote = 0.0;
            self.jump_buffer = 0.0;
            self.jump_cut_done = false;
            self.player.on_ground = false;
        }
        if !input.jump
            && self.prev_jump
            && !self.jump_cut_done
            && self.player.vy < -6.0
            && !in_water
        {
            self.player.vy *= 0.45;
            self.jump_cut_done = true;
        }
        self.prev_jump = input.jump;
        // Breath / drowning.
        if self.head_underwater() {
            self.breath -= dt;
            if self.breath <= 0.0 {
                self.breath = 0.0;
                self.drown_timer += dt;
                if self.drown_timer >= 1.0 {
                    self.drown_timer = 0.0;
                    self.hp -= 5;
                }
            }
        } else {
            self.breath = (self.breath + dt * 4.0).min(BREATH_SECONDS);
            self.drown_timer = 0.0;
        }
        // Fall tracking for landing damage (safe up to ~25 tiles).
        let pre_vy = self.player.vy;
        if !was_ground && self.player.vy > 0.0 && !in_water {
            self.fall_distance += self.player.vy * dt;
        }
        if in_water {
            self.player.step_env(&self.world, dt, 8.0, 4.5, true);
            self.fall_distance = 0.0;
        } else {
            self.player.step(&self.world, dt);
        }
        if self.player.on_ground && !was_ground {
            if self.fall_distance > 25.0 && pre_vy > 18.0 {
                self.hp -= (((self.fall_distance - 25.0) * 4.0) as i32).clamp(1, 80);
            }
            self.fall_distance = 0.0;
        }
        if self.player.on_ground {
            self.fall_distance = 0.0;
        }
        self.player.x = self.player.x.clamp(1.0, self.world.width as f32 - 2.0);
        self.player.y = self.player.y.min(self.world.height as f32 - 3.0);

        // --- Digging: swing-synced. Each swing (SWING_TIME) applies pick
        // power; progress resets when the target changes. ---
        self.swing_timer = (self.swing_timer - dt).max(0.0);
        match input.dig {
            Some((tx, ty)) if self.in_reach(tx, ty) => {
                let tile = self.world.get(tx, ty);
                if tile == Tile::Air && self.world.get_wall(tx, ty) != Wall::None {
                    if self.swing_timer > 0.0 {
                        // Wall removal is swing-rate-limited like mining.
                    } else {
                        self.swing_timer = SWING_TIME;
                        self.swing_count += 1;
                        // Digging empty space knocks out the back wall.
                        let wall = self.world.get_wall(tx, ty);
                        self.world.set_wall(tx, ty, Wall::None);
                        if let Some(drop_tile) = wall.tile() {
                            self.drops.push(Drop {
                                tile: drop_tile,
                                body: Body::new(tx as f32 + 0.25, ty as f32 + 0.25, 0.5, 0.5),
                                count: 1,
                            });
                        }
                        self.relight();
                    }
                } else if tile != Tile::Air && tile.hardness().is_finite() {
                    if self.dig_target != Some((tx, ty)) {
                        self.dig_target = Some((tx, ty));
                        self.dig_progress = 0.0;
                        // Swing timer is NOT reset on target change: that
                        // made every fresh dirt/leaves/torch break in 1 frame.
                    }
                    if self.swing_timer <= 0.0 {
                        self.swing_timer = SWING_TIME;
                        self.swing_count += 1;
                        self.dig_progress += SWING_TIME * 2.2 * self.pick.dig_multiplier();
                        if self.dig_progress >= tile.hardness() {
                            self.world.set(tx, ty, Tile::Air);
                            let drop_tile = if tile == Tile::Grass {
                                Tile::Dirt
                            } else {
                                tile
                            };
                            if drop_tile != Tile::Leaves || self.rng.chance(0.3) {
                                self.drops.push(Drop {
                                    tile: drop_tile,
                                    body: Body::new(tx as f32 + 0.25, ty as f32 + 0.25, 0.5, 0.5),
                                    count: 1,
                                });
                            }
                            self.dig_progress = 0.0;
                            self.dig_target = None;
                            self.relight();
                        }
                    }
                } else {
                    self.dig_target = None;
                    self.dig_progress = 0.0;
                }
            }
            _ => {
                self.dig_target = None;
                self.dig_progress = 0.0;
            }
        }
        // --- Placing: rate-limited, needs an adjacent tile (no floating
        // blocks in mid-air), never inside the player or an enemy. ---
        self.place_timer = (self.place_timer - dt).max(0.0);
        if let Some((tx, ty)) = input.place {
            let adjacent = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|(dx, dy)| self.world.get(tx + dx, ty + dy) != Tile::Air);
            let enemy_there = self.enemies.iter().any(|e| {
                (tx as f32) < e.body.x + e.body.w
                    && (tx as f32 + 1.0) > e.body.x
                    && (ty as f32) < e.body.y + e.body.h
                    && (ty as f32 + 1.0) > e.body.y
            });
            let selected_tile = self.inventory.slots[self.inventory.selected].map(|(t, _)| t);
            if self.place_timer <= 0.0
                && self.in_reach(tx, ty)
                && adjacent
                && !enemy_there
                && self.world.get(tx, ty) == Tile::Air
                && (selected_tile.map(|t| !t.solid()).unwrap_or(false)
                    || !self.tile_overlaps_player(tx, ty))
            {
                if let Some(tile) = self.inventory.take_selected() {
                    self.world.set(tx, ty, tile);
                    if let Some(i) = self.world.idx(tx, ty) {
                        self.world.water[i] = 0; // placing displaces water
                    }
                    self.place_timer = PLACE_TIME;
                    self.relight();
                }
            }
        }
        // Placing a background wall (selected block must map to a wall).
        if let Some((tx, ty)) = input.place_wall {
            let wall_adjacent = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                self.world.get(tx + dx, ty + dy) != Tile::Air
                    || self.world.get_wall(tx + dx, ty + dy) != Wall::None
            });
            if self.place_timer <= 0.0
                && self.in_reach(tx, ty)
                && wall_adjacent
                && self.world.get(tx, ty) == Tile::Air
                && self.world.get_wall(tx, ty) == Wall::None
            {
                if let Some((tile, _)) = self.inventory.slots[self.inventory.selected] {
                    if let Some(wall) = Wall::from_tile(tile) {
                        if self.inventory.take_selected().is_some() {
                            self.world.set_wall(tx, ty, wall);
                            self.place_timer = PLACE_TIME;
                        }
                    }
                }
            }
        }
        // --- Combat: swing arc toward aim, knockback persists via timer. ---
        self.attack_cooldown -= dt;
        if let Some((ax, ay)) = input.attack {
            if self.attack_cooldown <= 0.0 {
                self.attack_cooldown = 0.35;
                self.swing_count += 1;
                let (px, py) = self.player.center();
                let aim = (ax - px, ay - py);
                let aim_len = aim.0.hypot(aim.1).max(0.001);
                {
                    // Aim is a direction: clicking far away still swings.
                    for e in self.enemies.iter_mut() {
                        let (ex, ey) = e.body.center();
                        let to = (ex - px, ey - py);
                        let dist = to.0.hypot(to.1);
                        let dot = (to.0 * aim.0 + to.1 * aim.1) / (dist.max(0.001) * aim_len);
                        if dist < 3.2 && dot > 0.1 {
                            e.hp -= 14;
                            e.body.vx = (ex - px).signum() * 8.0;
                            if e.kind != EnemyKind::Cavebat {
                                e.body.vy = -5.5;
                            }
                            e.knockback = 0.28;
                        }
                    }
                }
            }
        }
        self.enemies.retain(|e| e.hp > 0);
        // --- Enemy AI (knockback overrides steering briefly). ---
        let (px, py) = self.player.center();
        for e in self.enemies.iter_mut() {
            e.phase += dt;
            e.knockback = (e.knockback - dt).max(0.0);
            let (ex, _ey) = e.body.center();
            let dir = (px - ex).signum();
            match e.kind {
                EnemyKind::Mireling => {
                    e.hop_timer -= dt;
                    if e.knockback <= 0.0 && e.body.on_ground && e.hop_timer <= 0.0 {
                        e.body.vy = -10.5;
                        e.body.vx = dir * 4.2;
                        e.hop_timer = 0.7 + (e.phase % 0.4);
                    }
                    if e.body.on_ground && e.knockback <= 0.0 {
                        e.body.vx = approach(e.body.vx, 0.0, 30.0 * dt);
                    }
                    e.body.step(&self.world, dt);
                }
                EnemyKind::Cavebat => {
                    if e.knockback <= 0.0 {
                        e.body.vx = approach(e.body.vx, dir * 4.4, 18.0 * dt);
                        e.body.vy = approach(
                            e.body.vy,
                            ((py - e.body.y) * 2.0).clamp(-3.4, 3.4) + (e.phase * 6.0).sin() * 1.6,
                            20.0 * dt,
                        );
                    }
                    let (ox, oy) = (e.body.x, e.body.y);
                    e.body.x += e.body.vx * dt;
                    if e.body.collides(&self.world) {
                        e.body.x = ox;
                        e.body.vx = 0.0;
                        e.body.vy = -3.0;
                    }
                    e.body.y += e.body.vy * dt;
                    if e.body.collides(&self.world) {
                        e.body.y = oy;
                        e.body.vy = 0.0;
                    }
                }
                EnemyKind::Brambleboar => {
                    if e.knockback <= 0.0 {
                        e.body.vx = approach(e.body.vx, dir * 5.6, 26.0 * dt);
                        let ahead_x = (e.body.x + if dir > 0.0 { e.body.w + 0.2 } else { -0.2 })
                            .floor() as i32;
                        let feet_y = (e.body.y + e.body.h - 0.5).floor() as i32;
                        if e.body.on_ground
                            && self.world.solid_at(ahead_x, feet_y)
                            && !self.world.solid_at(ahead_x, feet_y - 1)
                        {
                            // 1-tile step is handled by physics; jump 2+.
                            if self.world.solid_at(ahead_x, feet_y - 2) {
                                e.body.vy = -12.0;
                            }
                        }
                    }
                    e.body.step(&self.world, dt);
                }
            }
        }
        // Despawn far enemies instead of accumulating them forever.
        self.enemies.retain(|e| {
            let (ex, ey) = e.body.center();
            (ex - px).abs() < 95.0 && (ey - py).abs() < 70.0
        });
        // --- Contact damage: true AABB overlap + i-frames. ---
        self.hurt_cooldown -= dt;
        if self.hurt_cooldown <= 0.0 {
            for e in &self.enemies {
                let p = &self.player;
                if p.x < e.body.x + e.body.w
                    && p.x + p.w > e.body.x
                    && p.y < e.body.y + e.body.h
                    && p.y + p.h > e.body.y
                {
                    self.hp -= e.damage();
                    self.hurt_cooldown = 0.8;
                    self.hurt_timer = 0.28;
                    let (ex, _) = e.body.center();
                    self.player.vx = if (px - ex).abs() < 0.05 {
                        -self.facing * 8.5
                    } else {
                        (px - ex).signum() * 8.5
                    };
                    self.player.vy = -6.5;
                    break;
                }
            }
        }
        if self.hp <= 0 {
            let (sx, sy) = self.world.spawn();
            self.player = Body::new(sx - 0.4, sy, 0.8, 1.8);
            self.hp = self.max_hp;
            self.breath = BREATH_SECONDS;
            self.fall_distance = 0.0;
            self.enemies.retain(|e| {
                let (ex, ey) = e.body.center();
                (ex - sx).abs() > 18.0 || (ey - sy).abs() > 12.0
            });
        }
        // --- Drops: fall, magnet (not through walls), pickup only if it
        // fits; a full inventory never deletes items. Same-tile drops merge. ---
        let (px, py) = self.player.center();
        let mut i = 0;
        while i < self.drops.len() {
            let (dx, dy) = self.drops[i].body.center();
            let dist = (dx - px).hypot(dy - py);
            let mid_solid = [0.25f32, 0.5, 0.75].iter().any(|t| {
                self.world.solid_at(
                    (dx + (px - dx) * t).floor() as i32,
                    (dy + (py - dy) * t).floor() as i32,
                )
            });
            if dist < 2.8 && !mid_solid {
                self.drops[i].body.vx = (px - dx) * 9.0;
                self.drops[i].body.vy = (py - dy) * 9.0;
                self.drops[i].body.x += self.drops[i].body.vx * dt;
                self.drops[i].body.y += self.drops[i].body.vy * dt;
            } else {
                self.drops[i].body.vx = approach(self.drops[i].body.vx, 0.0, 20.0 * dt);
                let body = &mut self.drops[i].body;
                body.step(&self.world, dt);
            }
            let (dx, dy) = self.drops[i].body.center();
            if (dx - px).hypot(dy - py) < 0.95 {
                let d = self.drops.remove(i);
                let left = self.inventory.add(d.tile, d.count);
                if left > 0 {
                    self.drops.insert(i, Drop { count: left, ..d });
                    i += 1;
                }
            } else {
                i += 1;
            }
        }
        // Merge nearby same-tile drops.
        let mut i = 0;
        while i < self.drops.len() {
            let mut j = i + 1;
            while j < self.drops.len() {
                let (ax, ay) = self.drops[i].body.center();
                let (bx, by) = self.drops[j].body.center();
                if self.drops[i].tile == self.drops[j].tile
                    && (ax - bx).abs() < 0.8
                    && (ay - by).abs() < 0.8
                    && self.drops[i].count + self.drops[j].count <= 999
                {
                    self.drops[i].count += self.drops[j].count;
                    self.drops.remove(j);
                } else {
                    j += 1;
                }
            }
            i += 1;
        }
        // Water + sand gravity + spawning + light on slower cadence.
        if self.tick % 2 == 0 {
            let (px, py) = self.player.center();
            self.world.step_water_region(
                px as i32 - 140,
                py as i32 - 90,
                px as i32 + 140,
                py as i32 + 90,
            );
            self.world.step_sand_region(
                px as i32 - 140,
                py as i32 - 90,
                px as i32 + 140,
                py as i32 + 90,
            );
        }
        if self.tick % 30 == 0 {
            self.relight();
        }
        if self.tick % 240 == 0 {
            let cap = if self.sky_light() < 8 { 14 } else { 7 };
            if self.enemies.len() < cap {
                self.try_spawn();
            }
        }
    }

    /// Full game save: world + player + inventory + hp + tick (UNDG1 wraps
    /// the UNDM1 world blob). Loading an old world-only save still works
    /// via World::load in the client.
    pub fn save(&self) -> Vec<u8> {
        let world = self.world.save();
        let mut out = Vec::new();
        out.extend_from_slice(b"UNDG1");
        out.extend_from_slice(&(world.len() as u32).to_le_bytes());
        out.extend_from_slice(&world);
        for v in [self.player.x, self.player.y] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&self.hp.to_le_bytes());
        out.extend_from_slice(&self.max_hp.to_le_bytes());
        out.extend_from_slice(&self.tick.to_le_bytes());
        out.push(self.inventory.selected.min(9) as u8);
        for slot in &self.inventory.slots {
            match slot {
                Some((t, c)) => {
                    out.push(*t as u8);
                    out.extend_from_slice(&c.to_le_bytes());
                }
                None => {
                    out.push(0);
                    out.extend_from_slice(&0u32.to_le_bytes());
                }
            }
        }
        out.push(self.pick as u8);
        out
    }
    pub fn load(bytes: &[u8]) -> Option<Game> {
        if bytes.len() < 9 || &bytes[0..5] != b"UNDG1" {
            return None;
        }
        let wlen = u32::from_le_bytes(bytes[5..9].try_into().ok()?) as usize;
        let world = World::load(bytes.get(9..9 + wlen)?)?;
        let mut o = 9 + wlen;
        let f32at = |o: usize| -> Option<f32> {
            Some(f32::from_le_bytes(bytes.get(o..o + 4)?.try_into().ok()?))
        };
        let (px, py) = (f32at(o)?, f32at(o + 4)?);
        o += 8;
        let hp = i32::from_le_bytes(bytes.get(o..o + 4)?.try_into().ok()?);
        o += 4;
        let max_hp = i32::from_le_bytes(bytes.get(o..o + 4)?.try_into().ok()?);
        o += 4;
        let tick = u64::from_le_bytes(bytes.get(o..o + 8)?.try_into().ok()?);
        o += 8;
        let selected = *bytes.get(o)? as usize;
        o += 1;
        let mut inventory = Inventory {
            slots: vec![None; 50],
            selected: selected.min(9),
        };
        // Old saves carry 10 slots, new carry 50: read what is present.
        for slot in inventory.slots.iter_mut() {
            let Some(&tb) = bytes.get(o) else { break };
            let t = Tile::from_u8(tb);
            o += 1;
            let Some(cb) = bytes.get(o..o + 4) else { break };
            let c = u32::from_le_bytes(cb.try_into().ok()?);
            o += 4;
            if t != Tile::Air && c > 0 {
                *slot = Some((t, c.min(999)));
            }
        }
        let seed = world.seed;
        let mut g = Game::new(seed, 64, 64);
        g.world = world;
        g.player = Body::new(
            px.clamp(1.0, g.world.width as f32 - 2.0),
            py.clamp(1.0, g.world.height as f32 - 3.0),
            0.8,
            1.8,
        );
        g.max_hp = max_hp.clamp(1, 1000);
        g.hp = hp.clamp(1, g.max_hp);
        g.tick = tick;
        g.inventory = inventory;
        // Trailing pick-tier byte (absent in pre-crafting saves).
        if let Some(&b) = bytes.get(o) {
            g.pick = PickTier::from_u8(b);
        }
        g.enemies.clear();
        g.drops.clear();
        Some(g)
    }
    fn in_reach(&self, tx: i32, ty: i32) -> bool {
        let (px, py) = self.player.center();
        (tx as f32 + 0.5 - px).hypot(ty as f32 + 0.5 - py) <= REACH
    }
    fn tile_overlaps_player(&self, tx: i32, ty: i32) -> bool {
        let p = &self.player;
        (tx as f32) < p.x + p.w
            && (tx as f32 + 1.0) > p.x
            && (ty as f32) < p.y + p.h
            && (ty as f32 + 1.0) > p.y
    }
    fn try_spawn(&mut self) {
        let night = self.sky_light() < 8;
        let (px, py) = self.player.center();
        for _ in 0..12 {
            let dx = (self.rng.below(50) as i32 - 25).clamp(-25, 25);
            if dx.abs() < 10 {
                continue;
            }
            let x = px as i32 + dx;
            if x < 2 || x as usize >= self.world.width - 2 {
                continue;
            }
            let underground = py > self.world.surface[x as usize] as f32 + 8.0;
            let y = if underground {
                py as i32 + self.rng.below(16) as i32 - 8
            } else {
                self.world.surface[x as usize] - 2
            };
            if y < 2 || y as usize >= self.world.height - 2 {
                continue;
            }
            let wet = self
                .world
                .idx(x, y)
                .map(|i| self.world.water[i] > 0)
                .unwrap_or(true);
            let ground_ok = underground
                || (self.world.get(x, self.world.surface[x as usize]).solid()
                    && self
                        .world
                        .idx(x, self.world.surface[x as usize] - 1)
                        .map(|i| self.world.water[i] == 0)
                        .unwrap_or(false));
            if !wet
                && ground_ok
                && self.world.get(x, y) == Tile::Air
                && self.world.get(x, y + 1) == Tile::Air
                && self.world.get(x + 1, y) == Tile::Air
            {
                let kind = if underground {
                    if self.rng.chance(0.5) {
                        EnemyKind::Cavebat
                    } else {
                        EnemyKind::Mireling
                    }
                } else if night && self.rng.chance(0.35) {
                    EnemyKind::Brambleboar
                } else {
                    EnemyKind::Mireling
                };
                self.enemies.push(Enemy::new(kind, x as f32, y as f32));
                return;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Software renderer.
//
// Visual language (all art original, generated procedurally in code):
// 16x16 virtual pixels per tile, character two tiles tall, dark outlines on
// exposed tile edges, autotile-style edge treatment from neighbours, rich
// per-pixel texture detail inside every tile, parallax sky/hills, smooth
// bilinear lighting, translucent water, animated sprites and particles,
// hearts + hotbar HUD. The game client, demo GIF and tests all draw through
// this one path, so what you see headlessly is what you play.
// ---------------------------------------------------------------------------

type Rgb = (u8, u8, u8);

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let t = t.clamp(0.0, 1.0);
    (
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t) as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t) as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t) as u8,
    )
}
fn shade(c: Rgb, f: f32) -> Rgb {
    (
        (c.0 as f32 * f).min(255.0) as u8,
        (c.1 as f32 * f).min(255.0) as u8,
        (c.2 as f32 * f).min(255.0) as u8,
    )
}

struct Canvas {
    buf: Vec<u8>,
    w: i32,
    h: i32,
    /// Output pixels per virtual (16-per-tile) pixel.
    s: f32,
}
impl Canvas {
    #[inline]
    fn put(&mut self, x: i32, y: i32, c: Rgb) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let o = (y * self.w + x) as usize * 3;
        self.buf[o] = c.0;
        self.buf[o + 1] = c.1;
        self.buf[o + 2] = c.2;
    }
    #[inline]
    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let o = (y * self.w + x) as usize * 3;
        let cur = (self.buf[o], self.buf[o + 1], self.buf[o + 2]);
        let m = mix(cur, c, a);
        self.buf[o] = m.0;
        self.buf[o + 1] = m.1;
        self.buf[o + 2] = m.2;
    }
    /// Fill a rectangle given in virtual pixels.
    fn vrect(&mut self, vx: f32, vy: f32, vw: f32, vh: f32, c: Rgb) {
        let x0 = (vx * self.s).round() as i32;
        let y0 = (vy * self.s).round() as i32;
        let x1 = ((vx + vw) * self.s).round() as i32;
        let y1 = ((vy + vh) * self.s).round() as i32;
        let (x0, x1) = (x0.clamp(0, self.w), x1.max(x0 + 1).clamp(0, self.w));
        for y in y0.clamp(0, self.h)..y1.max(y0 + 1).clamp(0, self.h) {
            let row = (y * self.w) as usize * 3;
            for px in self.buf[row + x0 as usize * 3..row + x1 as usize * 3].chunks_exact_mut(3) {
                px[0] = c.0;
                px[1] = c.1;
                px[2] = c.2;
            }
        }
    }
    fn vblend(&mut self, vx: f32, vy: f32, vw: f32, vh: f32, c: Rgb, a: f32) {
        let x0 = (vx * self.s).round() as i32;
        let y0 = (vy * self.s).round() as i32;
        let x1 = ((vx + vw) * self.s).round() as i32;
        let y1 = ((vy + vh) * self.s).round() as i32;
        let (x0, x1) = (x0.clamp(0, self.w), x1.max(x0 + 1).clamp(0, self.w));
        let ai = (a.clamp(0.0, 1.0) * 255.0) as i32;
        for y in y0.clamp(0, self.h)..y1.max(y0 + 1).clamp(0, self.h) {
            let row = (y * self.w) as usize * 3;
            for px in self.buf[row + x0 as usize * 3..row + x1 as usize * 3].chunks_exact_mut(3) {
                px[0] = (px[0] as i32 + (c.0 as i32 - px[0] as i32) * ai / 255) as u8;
                px[1] = (px[1] as i32 + (c.1 as i32 - px[1] as i32) * ai / 255) as u8;
                px[2] = (px[2] as i32 + (c.2 as i32 - px[2] as i32) * ai / 255) as u8;
            }
        }
    }
    /// Filled ellipse in virtual pixels, with optional dark outline.
    /// Row-span fill: one sqrt per row instead of per-pixel ellipse math.
    fn vellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgb, outline: Option<Rgb>) {
        let y0 = (cy - ry).floor() as i32;
        let y1 = (cy + ry).ceil() as i32;
        for y in y0..y1 {
            let dy = (y as f32 + 0.5 - cy) / ry;
            if dy.abs() >= 1.0 {
                continue;
            }
            let dx = rx * (1.0 - dy * dy).sqrt();
            let x0 = (cx - dx).round();
            let width = (dx * 2.0).round().max(1.0);
            match outline {
                None => self.vrect(x0, y as f32, width, 1.0, c),
                Some(o) => {
                    // Outline where normalized distance > 0.82.
                    let inner = if dy * dy < 0.82 {
                        rx * (0.82 - dy * dy).sqrt()
                    } else {
                        0.0
                    };
                    let ix0 = (cx - inner).round();
                    let iwidth = (inner * 2.0).round();
                    self.vrect(x0, y as f32, width, 1.0, o);
                    if iwidth >= 1.0 {
                        self.vrect(ix0, y as f32, iwidth, 1.0, c);
                    }
                }
            }
        }
    }
    /// Thick line in virtual pixels.
    fn vline(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, thick: f32, c: Rgb) {
        let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0).ceil() as i32;
        for i in 0..=steps.max(1) {
            let t = i as f32 / steps.max(1) as f32;
            self.vrect(
                x0 + (x1 - x0) * t - thick / 2.0,
                y0 + (y1 - y0) * t - thick / 2.0,
                thick,
                thick,
                c,
            );
        }
    }
}

/// Deterministic per-virtual-pixel hash noise, 0..1.
fn pnoise(seed: u64, x: i32, y: i32) -> f32 {
    (hash2(seed, x, y) >> 40) as f32 / (1u64 << 24) as f32
}

/// One virtual pixel of a tile texture. Returns (color, alpha); alpha 0 means
/// transparent (torch surround, leaf holes, rounded corners).
#[allow(clippy::too_many_arguments)]
fn tile_pixel(
    tile: Tile,
    u: i32,
    v: i32,
    wx: i32,
    wy: i32,
    seed: u64,
    tick: u64,
    exposed: [bool; 4], // up, down, left, right
) -> (Rgb, f32) {
    let gx = wx * 16 + u;
    let gy = wy * 16 + v;
    let n = pnoise(seed ^ 0x71E5, gx, gy);
    let clump = pnoise(seed ^ 0xC10B, gx / 4, gy / 4);
    let cell = pnoise(seed ^ 0xCE11, gx / 5, gy / 5);
    // Rounded corners where two sides are exposed.
    let corner_cut = (exposed[0] && exposed[2] && u + v < 2)
        || (exposed[0] && exposed[3] && (15 - u) + v < 2)
        || (exposed[1] && exposed[2] && u + (15 - v) < 2)
        || (exposed[1] && exposed[3] && (15 - u) + (15 - v) < 2);
    if corner_cut && tile.solid() {
        return ((0, 0, 0), 0.0);
    }
    let dirt = |n: f32, clump: f32| -> Rgb {
        let base = mix((122, 84, 55), (150, 108, 72), clump);
        let mut c = shade(base, 0.88 + n * 0.26);
        if n > 0.93 {
            c = (168, 138, 104); // pebble
        } else if n < 0.06 {
            c = (92, 62, 40); // dark clod
        }
        c
    };
    let stone = |base_a: Rgb, base_b: Rgb, n: f32, cell: f32, gx: i32, gy: i32| -> Rgb {
        let mut c = shade(mix(base_a, base_b, cell), 0.9 + n * 0.2);
        // Cracks: thin dark polylines wandering through the tile.
        if (gx + gy / 3).rem_euclid(23) == 0 || (gy - gx / 4).rem_euclid(29) == 0 {
            c = shade(c, 0.68);
        }
        if n > 0.96 {
            c = shade(c, 1.18);
        }
        c
    };
    let (mut c, a): (Rgb, f32) = match tile {
        Tile::Air => ((0, 0, 0), 0.0),
        Tile::Dirt => (dirt(n, clump), 1.0),
        Tile::Grass => {
            // Grass cap with hanging blades over a dirt body.
            let blade = 6.0 + pnoise(seed ^ 0x6A55, gx, wy) * 4.0;
            let side_blade = (exposed[2] && u < 2) || (exposed[3] && u > 13);
            if exposed[0] && (v as f32) < blade || side_blade && v < 9 {
                let g = mix((58, 146, 58), (104, 196, 78), n);
                let g = if v == 0 { shade(g, 1.15) } else { g };
                (shade(g, 0.85 + clump * 0.3), 1.0)
            } else if !exposed[0] && v < 3 {
                (shade(dirt(n, clump), 0.92), 1.0)
            } else {
                (dirt(n, clump), 1.0)
            }
        }
        Tile::Stone => (
            stone((112, 112, 124), (142, 142, 156), n, cell, gx, gy),
            1.0,
        ),
        Tile::Deepstone => (stone((58, 56, 80), (84, 80, 110), n, cell, gx, gy), 1.0),
        Tile::Bedrock => {
            let blob = pnoise(seed ^ 0xBED, gx / 6, gy / 6);
            (
                shade(mix((38, 38, 46), (78, 78, 90), blob), 0.85 + n * 0.3),
                1.0,
            )
        }
        Tile::Sand => {
            let ripple = ((gx + (gy as f32 * 0.6) as i32).rem_euclid(9)) as f32 / 9.0;
            let mut c = mix((214, 196, 140), (238, 222, 172), ripple);
            c = shade(c, 0.92 + n * 0.16);
            if n > 0.95 {
                c = (196, 172, 116);
            }
            (c, 1.0)
        }
        Tile::Wood => {
            // Bark: vertical grain streaks + occasional knot.
            let grain = pnoise(seed ^ 0xBAA4, gx / 2, wy);
            let mut c = shade(mix((96, 68, 42), (128, 94, 58), grain), 0.88 + n * 0.24);
            if (gx.rem_euclid(5)) == 0 {
                c = shade(c, 0.72);
            }
            let knot = pnoise(seed ^ 0xC407, wx, wy);
            if knot > 0.72 {
                let d = ((u - 8) as f32).hypot((v - 8) as f32);
                if d < 3.0 {
                    c = shade(c, 0.75 + d * 0.08);
                }
            }
            (c, 1.0)
        }
        Tile::Leaves => {
            // Ragged canopy silhouette: holes deepen toward exposed edges
            // over 4px so canopies read round, not rectangular.
            let edge_dist = [
                if exposed[0] { v } else { 99 },
                if exposed[1] { 15 - v } else { 99 },
                if exposed[2] { u } else { 99 },
                if exposed[3] { 15 - u } else { 99 },
            ]
            .into_iter()
            .min()
            .unwrap_or(99);
            let ragged = edge_dist < 3 && n < 0.58 - edge_dist as f32 * 0.20;
            if n < 0.10 || ragged {
                ((0, 0, 0), 0.0) // holes show sky/wall behind
            } else {
                let cluster = pnoise(seed ^ 0x1EAF, gx / 4, gy / 4);
                let mut c = mix((36, 96, 44), (74, 148, 62), cluster);
                c = mix(c, (46, 110, 52), 0.2); // desaturate ~20%
                c = shade(c, 0.8 + n * 0.45);
                if exposed[1] && v >= 12 {
                    c = shade(c, 0.75); // shaded canopy underside
                }
                if n > 0.94 {
                    c = (118, 196, 92);
                }
                (c, 1.0)
            }
        }
        Tile::Planks => {
            let board = v / 4;
            let tone = pnoise(seed ^ 0x91A4, wx, wy * 4 + board);
            let mut c = shade(mix((164, 126, 80), (192, 152, 98), tone), 0.9 + n * 0.2);
            if v % 4 == 3 {
                c = shade(c, 0.62); // board seam
            }
            if (u == 2 || u == 13) && v % 4 == 1 {
                c = (90, 78, 66); // nail
            }
            if (gy.rem_euclid(7)) == 0 && v % 4 != 3 {
                c = shade(c, 0.88); // grain line
            }
            (c, 1.0)
        }
        Tile::Brick => {
            let row = v / 4;
            let offset = if row % 2 == 0 { 0 } else { 8 };
            let mortar = v % 4 == 3 || (u + offset).rem_euclid(8) == 7;
            if mortar {
                (shade((178, 168, 154), 0.9 + n * 0.15), 1.0)
            } else {
                (
                    shade(mix((150, 72, 60), (182, 96, 78), clump), 0.88 + n * 0.24),
                    1.0,
                )
            }
        }
        Tile::Glass => {
            let frame = u == 0 || v == 0 || u == 15 || v == 15;
            if frame {
                ((150, 180, 190), 1.0)
            } else if (u + v).rem_euclid(11) < 2 {
                ((235, 250, 255), 0.55) // diagonal shine
            } else {
                ((190, 225, 240), 0.22)
            }
        }
        Tile::CopperOre | Tile::IronOre => {
            let mut c = stone((112, 112, 124), (140, 140, 152), n, cell, gx, gy);
            let nug = pnoise(seed ^ 0x09E5, gx / 3, gy / 3);
            if nug > 0.78 {
                c = if tile == Tile::CopperOre {
                    mix((196, 110, 62), (232, 150, 92), n)
                } else {
                    mix((196, 178, 164), (230, 216, 200), n)
                };
                if n > 0.9 && (tick / 20 + gx as u64).rem_euclid(7) == 0 {
                    c = (255, 255, 240); // sparkle
                }
            }
            (c, 1.0)
        }
        Tile::Glowcrystal => {
            let mut c = stone((52, 58, 84), (76, 84, 116), n, cell, gx, gy);
            let shard = pnoise(seed ^ 0x6107, gx / 3, gy / 2);
            if shard > 0.72 {
                let pulse = 0.85 + 0.15 * ((tick as f32 * 0.08) + gx as f32).sin();
                c = shade(mix((70, 200, 240), (170, 245, 255), n), pulse);
            }
            (c, 1.0)
        }
        Tile::Torch => {
            // Stick + animated flame, transparent surround.
            let flick = pnoise(seed ^ 0xF1A9, wx * 7 + (tick / 4) as i32, wy);
            let flame_h = 5.0 + flick * 3.0;
            let dx = (u - 8) as f32;
            let dy = (v as f32) - (11.0 - flame_h);
            if v >= 10 && (u == 7 || u == 8) {
                (shade((110, 76, 44), 0.9 + n * 0.2), 1.0)
            } else if dy >= 0.0 && dy < flame_h && dx.abs() < 3.2 - dy * 0.32 {
                let core = 1.0 - (dx.abs() / 3.2);
                let c = mix((240, 110, 30), (255, 220, 120), core);
                (c, 0.95)
            } else {
                ((0, 0, 0), 0.0)
            }
        }
        Tile::Workbench => {
            // Table: thick top with tool marks, two legs, transparent
            // surround so it reads as furniture, not a solid block.
            if (6..=8).contains(&v) {
                let mark = if (u == 4 || u == 11) && v == 7 {
                    0.72
                } else {
                    0.95 + n * 0.18
                };
                (shade((166, 118, 66), mark), 1.0)
            } else if v > 8 && (u == 2 || u == 3 || u == 12 || u == 13) {
                (shade((122, 84, 46), 0.9 + n * 0.2), 1.0)
            } else if v == 12 && (4..=11).contains(&u) {
                (shade((140, 98, 54), 0.9 + n * 0.2), 1.0)
            } else {
                ((0, 0, 0), 0.0)
            }
        }
    };
    // Autotile edge treatment: dark outline on exposed sides, top highlight.
    if tile.solid() && a > 0.5 {
        let outline = (exposed[0] && v == 0)
            || (exposed[1] && v == 15)
            || (exposed[2] && u == 0)
            || (exposed[3] && u == 15);
        if outline {
            c = shade(c, 0.58);
        } else if exposed[0] && v == 1 && tile != Tile::Grass {
            c = shade(c, 1.12);
        } else if exposed[1] && v == 14 {
            c = shade(c, 0.8);
        }
    }
    (c, a)
}

/// Bilinear light sample at fractional tile coordinates, 0..~1.2.
fn sample_light(game: &Game, fx: f32, fy: f32) -> f32 {
    let x = fx - 0.5;
    let y = fy - 0.5;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let w = game.world.width as i32;
    let h = game.world.height as i32;
    let at = |xx: i32, yy: i32| -> f32 {
        if xx < 0 || yy < 0 || xx >= w || yy >= h {
            1.0
        } else {
            game.world.light[(yy * w + xx) as usize] as f32 / 15.0
        }
    };
    let top = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * tx;
    let bot = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * tx;
    top + (bot - top) * ty
}

/// Tiny FxHash-style hasher for the atlas cache (keys are small tuples;
/// SipHash per tile per frame is measurable at 60fps).
#[derive(Default)]
struct FastHasher(u64);
impl std::hash::Hasher for FastHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0.rotate_left(5) ^ *b as u64).wrapping_mul(0x517C_C1B7_2722_0A95);
        }
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.0
    }
}
type AtlasMap =
    std::collections::HashMap<(u8, u8, u8, u64), usize, std::hash::BuildHasherDefault<FastHasher>>;

const DIGITS: [&str; 10] = [
    "111101101101111",
    "010110010010111",
    "111001111100111",
    "111001111001111",
    "101101111001001",
    "111100111001111",
    "111100111101111",
    "111001010010010",
    "111101111101111",
    "111101111001111",
];

fn draw_number(cv: &mut Canvas, mut x: f32, y: f32, mut value: u32, scale: f32, c: Rgb) {
    let mut digits = Vec::new();
    if value == 0 {
        digits.push(0);
    }
    while value > 0 {
        digits.push((value % 10) as usize);
        value /= 10;
    }
    for d in digits.iter().rev() {
        for (i, ch) in DIGITS[*d].chars().enumerate() {
            if ch == '1' {
                cv.vrect(
                    x + (i % 3) as f32 * scale,
                    y + (i / 3) as f32 * scale,
                    scale,
                    scale,
                    c,
                );
            }
        }
        x += 4.0 * scale;
    }
}

/// Tiny original 3x5 bitmap font (A-Z, punctuation) so HUD panels can
/// label things; digits reuse DIGITS. Uppercase only by design.
fn glyph(ch: char) -> Option<&'static str> {
    Some(match ch {
        'A' => "010101111101101",
        'B' => "110101110101110",
        'C' => "011100100100011",
        'D' => "110101101101110",
        'E' => "111100110100111",
        'F' => "111100110100100",
        'G' => "011100101101011",
        'H' => "101101111101101",
        'I' => "111010010010111",
        'J' => "001001001101010",
        'K' => "101101110101101",
        'L' => "100100100100111",
        'M' => "101111101101101",
        'N' => "101111111101101",
        'O' => "010101101101010",
        'P' => "110101110100100",
        'Q' => "010101101110011",
        'R' => "110101110101101",
        'S' => "011100010001110",
        'T' => "111010010010010",
        'U' => "101101101101111",
        'V' => "101101101101010",
        'W' => "101101101111101",
        'X' => "101101010101101",
        'Y' => "101101010010010",
        'Z' => "111001010100111",
        '+' => "000010111010000",
        '/' => "001001010100100",
        ':' => "000010000010000",
        '-' => "000000111000000",
        '(' => "001010010010001",
        ')' => "100010010010100",
        '.' => "000000000000010",
        ' ' => "000000000000000",
        _ => return None,
    })
}

/// Draw uppercase text at virtual-pixel coords; returns the x just past
/// the last glyph so callers can chain colored segments on one line.
fn draw_text(cv: &mut Canvas, mut x: f32, y: f32, text: &str, scale: f32, c: Rgb) -> f32 {
    for ch in text.chars() {
        let up = ch.to_ascii_uppercase();
        let pat = if up.is_ascii_digit() {
            Some(DIGITS[(up as u8 - b'0') as usize])
        } else {
            glyph(up)
        };
        if let Some(pat) = pat {
            for (i, bit) in pat.chars().enumerate() {
                if bit == '1' {
                    cv.vrect(
                        x + (i % 3) as f32 * scale,
                        y + (i / 3) as f32 * scale,
                        scale,
                        scale,
                        c,
                    );
                }
            }
        }
        x += 4.0 * scale;
    }
    x
}

const HEART: [&str; 6] = [
    ".XX.XX.", "XXXXXXX", "XXXXXXX", ".XXXXX.", "..XXX..", "...X...",
];

/// One virtual pixel of a background-wall texture. Large-scale (24-48px)
/// value noise with a compressed range: no grid lines, no diagonal pattern
/// (visual QA issue #6). Original procedural patterns only.
fn wall_pixel(wall: Wall, u: i32, v: i32, variant_x: i32, variant_y: i32, seed: u64) -> Rgb {
    let gx = variant_x * 16 + u;
    let gy = variant_y * 16 + v;
    let big = fbm(seed ^ 0xAA11, gx as f32 / 36.0, gy as f32 / 36.0, 2);
    let mid = fbm(seed ^ 0xAA22, gx as f32 / 13.0, gy as f32 / 13.0, 2);
    let n = pnoise(seed ^ 0xAA33, gx, gy);
    match wall {
        Wall::None => (0, 0, 0),
        Wall::Dirt => {
            let c = mix((118, 92, 66), (146, 116, 84), big);
            shade(c, 0.92 + mid * 0.14 + n * 0.04)
        }
        Wall::Stone => {
            let c = mix((92, 92, 110), (122, 122, 142), big);
            shade(c, 0.92 + mid * 0.14 + n * 0.04)
        }
        Wall::Planks => {
            // Vertical boards with seams, darker than foreground planks.
            let board = pnoise(seed ^ 0xAA44, variant_x * 2 + u / 8, variant_y);
            let mut c = shade(
                mix((150, 112, 70), (178, 138, 90), board),
                0.92 + mid * 0.14,
            );
            if u % 8 == 7 {
                c = shade(c, 0.68);
            }
            c
        }
        Wall::Brick => {
            let row = v / 4;
            let offset = if row % 2 == 0 { 0 } else { 8 };
            if v % 4 == 3 || (u + offset).rem_euclid(8) == 7 {
                shade((160, 150, 136), 0.92 + mid * 0.12)
            } else {
                shade(mix((138, 68, 58), (166, 88, 72), big), 0.92 + mid * 0.14)
            }
        }
    }
}

type AtlasTile = [(Rgb, f32); 256];

/// 16x16 crafting-menu icon for a tile, drawn with the same procedural
/// tile_pixel texture the world uses, on a dark slot backdrop with a
/// 1px border. Original art, like every other texture here.
fn draw_tile_icon(cv: &mut Canvas, x: f32, y: f32, tile: Tile, seed: u64, tick: u64) {
    cv.vrect(x - 1.0, y - 1.0, 18.0, 18.0, (110, 130, 165));
    cv.vrect(x, y, 16.0, 16.0, (24, 30, 48));
    for v in 0..16 {
        for u in 0..16 {
            let (c, alpha) = tile_pixel(tile, u, v, 7, 7, seed, tick, [true; 4]);
            if alpha > 0.05 {
                cv.vrect(x + u as f32, y + v as f32, 1.0, 1.0, c);
            }
        }
    }
}

/// Pickaxe icon for tool recipes (they have no output tile): diagonal
/// handle, head in the tier metal color. Original pixel layout.
fn draw_pick_icon(cv: &mut Canvas, x: f32, y: f32, tier: PickTier) {
    cv.vrect(x - 1.0, y - 1.0, 18.0, 18.0, (110, 130, 165));
    cv.vrect(x, y, 16.0, 16.0, (24, 30, 48));
    let head = match tier {
        PickTier::Iron => (205, 200, 195),
        _ => (150, 150, 160),
    };
    let handle = (140, 100, 60);
    // Head: arc across the top.
    for (u, v) in [
        (2, 4),
        (3, 3),
        (5, 2),
        (7, 2),
        (9, 2),
        (11, 3),
        (13, 4),
        (3, 5),
        (12, 5),
        (7, 3),
        (8, 3),
    ] {
        cv.vrect(x + u as f32, y + v as f32, 2.0, 2.0, head);
    }
    // Handle: diagonal from head center to bottom-left.
    for i in 0..9 {
        cv.vrect(
            x + 8.0 - i as f32 * 0.75,
            y + 4.0 + i as f32 * 1.25,
            2.0,
            2.0,
            handle,
        );
    }
}

/// Bench state symbol: green check when a workbench is in reach, red
/// X when it is missing, so the state reads at a glance (issue #18).
fn draw_bench_mark(cv: &mut Canvas, x: f32, y: f32, ok: bool) {
    if ok {
        for (u, v) in [(0, 5), (2, 7), (4, 9), (6, 6), (8, 3), (10, 0)] {
            cv.vrect(x + u as f32, y + v as f32, 2.4, 2.4, (120, 230, 150));
        }
    } else {
        for i in 0..5 {
            cv.vrect(
                x + i as f32 * 2.4,
                y + i as f32 * 2.4,
                2.4,
                2.4,
                (244, 110, 110),
            );
            cv.vrect(
                x + 9.6 - i as f32 * 2.4,
                y + i as f32 * 2.4,
                2.4,
                2.4,
                (244, 110, 110),
            );
        }
    }
}

/// Software renderer used for the game client, headless demo frames and tests.
///
/// Perf design (visual QA issue #4): renders at virtual resolution
/// (16px/tile) and nearest-upscales to the output size; tile/wall textures
/// come from a per-frame atlas keyed by (tile, exposed-mask, variant,
/// animation bucket) so procedural texture noise runs once per distinct
/// tile instead of once per output pixel; parallax hill tops, pine
/// silhouettes, sky rows and a low-res cloud grid are precomputed strips
/// per frame, never fbm per pixel.
pub fn render_rgb(
    game: &Game,
    cam_x: f32,
    cam_y: f32,
    view_w: usize,
    view_h: usize,
    px_per_tile: usize,
) -> Vec<u8> {
    let vw = (view_w * 16) as i32;
    let vh = (view_h * 16) as i32;
    let mut cv = Canvas {
        buf: vec![0u8; (vw * vh * 3) as usize],
        w: vw,
        h: vh,
        s: 1.0,
    };
    let tod = game.time_of_day(); // 0 midnight, 0.5 noon
    let sun_h = ((tod - 0.25) * std::f32::consts::TAU).sin(); // -1..1
    let day = sun_h.clamp(0.0, 1.0);
    let dusk = (1.0 - sun_h.abs()).powf(3.0) * if sun_h > -0.25 { 1.0 } else { 0.0 };
    let sky_top = mix(
        mix((8, 12, 38), (52, 130, 225), day),
        (70, 60, 130),
        dusk * 0.55,
    );
    let sky_bot = mix(
        mix((22, 30, 66), (168, 216, 248), day),
        (250, 150, 80),
        dusk * 0.75,
    );
    let horizon = {
        let cx = (cam_x + view_w as f32 / 2.0).clamp(0.0, game.world.width as f32 - 1.0);
        (game.world.surface[cx as usize] as f32 - cam_y) * 16.0
    };
    let sun_x = (tod - 0.25).rem_euclid(1.0) * (vw as f32 + 160.0) - 80.0;
    let sun_y = horizon - 40.0 - sun_h.max(-0.2) * (view_h as f32 * 9.0);
    let moon_x = ((tod + 0.25).rem_euclid(1.0)) * (vw as f32 + 160.0) - 80.0;
    let moon_y = horizon - 40.0 + sun_h.min(0.2) * (view_h as f32 * 9.0);

    // Per-channel integer multipliers (x256) with warm emitter tint baked
    // in, so pixel loops are integer math, no powf/float shade per px.
    let mut shade_lut_under = [[0u16; 3]; 256];
    let mut shade_lut_surf = [[0u16; 3]; 256];
    let mut wall_lut_under = [[0u16; 3]; 256];
    let mut wall_lut_surf = [[0u16; 3]; 256];
    for i in 0..256 {
        let raw = i as f32 / 255.0 * 1.2;
        let l = raw.clamp(0.0, 1.0);
        let warm = (raw - day).clamp(0.0, 1.0);
        let fu = 0.06 + 0.94 * l.powf(1.25);
        let fs = 0.20 + 0.80 * l.powf(0.8);
        let m = |f: f32| (f * 256.0).min(511.0) as u16;
        shade_lut_under[i] = [
            m(fu * (1.0 + warm * 0.16)),
            m(fu * (1.0 + warm * 0.02)),
            m(fu * (1.0 - warm * 0.14)),
        ];
        shade_lut_surf[i] = [m(fs), m(fs), m(fs)];
        wall_lut_under[i] = [
            m(fu * 0.45 * (1.0 + warm * 0.22)),
            m(fu * 0.45 * (1.0 + warm * 0.05)),
            m(fu * 0.45 * (1.0 - warm * 0.18)),
        ];
        wall_lut_surf[i] = [
            m(fs * 0.45 * (1.0 + warm * 0.22)),
            m(fs * 0.45 * (1.0 + warm * 0.05)),
            m(fs * 0.45 * (1.0 - warm * 0.18)),
        ];
    }
    let apply_lut = |c: Rgb, lut: [u16; 3]| -> Rgb {
        (
            ((c.0 as u32 * lut[0] as u32) >> 8).min(255) as u8,
            ((c.1 as u32 * lut[1] as u32) >> 8).min(255) as u8,
            ((c.2 as u32 * lut[2] as u32) >> 8).min(255) as u8,
        )
    };
    let lut_idx = |light: f32| ((light * 212.5) as i32).clamp(0, 255) as usize;

    // --- Visible tile grid + atlas ---
    let start_tx = cam_x.floor() as i32;
    let start_ty = cam_y.floor() as i32;
    let off_x = ((cam_x - start_tx as f32) * 16.0).floor() as i32;
    let off_y = ((cam_y - start_ty as f32) * 16.0).floor() as i32;
    let cols = view_w + 1;
    let rows = view_h + 1;
    struct Cell {
        tile: Tile,
        opaque: bool,
        depth: i32,
        water: u8,
        water_surface: bool,
        water_depth: f32, // tiles of water above this cell, capped 6
        atlas: usize,     // usize::MAX = none
        wall_atlas: usize,
        light: [f32; 4], // corners tl, tr, bl, br
        exposed: [bool; 4],
        solid_side: [bool; 2], // left, right neighbour solid (water meniscus)
        bubble: Option<(i32, i32)>,
        wx: i32,
        wy: i32,
    }
    // Persistent atlas cache across frames (thread-local): procedural
    // textures are generated once per (seed, tile, mask, variant, anim
    // bucket), then every frame is table lookups. Bounded; cleared when
    // the world seed changes.
    thread_local! {
        static ATLAS: std::cell::RefCell<(
            u64,
            Vec<AtlasTile>,
            AtlasMap,
        )> = std::cell::RefCell::new((0, Vec::new(), AtlasMap::default()));
    }
    // render_rgb is not reentrant on a thread (entities/HUD use tile_pixel
    // directly), so holding this borrow for the frame is sound.
    let atlas_guard = ATLAS.with(|a| unsafe { &mut *a.as_ptr() });
    if atlas_guard.0 != game.world.seed || atlas_guard.1.len() > 8192 {
        atlas_guard.0 = game.world.seed;
        atlas_guard.1.clear();
        atlas_guard.2.clear();
    }
    let (atlas, atlas_keys) = (&mut atlas_guard.1, &mut atlas_guard.2);
    let mut cells: Vec<Cell> = Vec::with_capacity(cols * rows);
    let mut glows: Vec<(f32, f32, Rgb, f32)> = Vec::new();
    for row in 0..rows {
        for col in 0..cols {
            let wx = start_tx + col as i32;
            let wy = start_ty + row as i32;
            let tile = game.world.get(wx, wy);
            let wall = game.world.get_wall(wx, wy);
            let surf = game
                .world
                .surface
                .get(wx.clamp(0, game.world.width as i32 - 1) as usize)
                .copied()
                .unwrap_or(0);
            let exposed = [
                !game.world.get(wx, wy - 1).solid() && game.world.get(wx, wy - 1) != tile,
                !game.world.get(wx, wy + 1).solid() && game.world.get(wx, wy + 1) != tile,
                !game.world.get(wx - 1, wy).solid() && game.world.get(wx - 1, wy) != tile,
                !game.world.get(wx + 1, wy).solid() && game.world.get(wx + 1, wy) != tile,
            ];
            let mask = exposed
                .iter()
                .enumerate()
                .fold(0u8, |m, (i, e)| if *e { m | (1 << i) } else { m });
            let variant = (hash2(game.world.seed ^ 0xA71A, wx, wy) % 16) as u8;
            let (var_x, var_y) = ((variant % 4) as i32, (variant / 4) as i32);
            let tick_bucket = match tile {
                Tile::Torch => (game.tick / 4) % 16,
                Tile::Glowcrystal => (game.tick / 8) % 10,
                Tile::CopperOre | Tile::IronOre => (game.tick / 20) % 7,
                _ => 0,
            };
            let atlas_idx = if tile == Tile::Air {
                usize::MAX
            } else {
                let key = (tile as u8, mask, variant, tick_bucket);
                if let Some(i) = atlas_keys.get(&key) {
                    *i
                } else {
                    let mut tex: AtlasTile = [((0, 0, 0), 0.0); 256];
                    for v in 0..16 {
                        for u in 0..16 {
                            tex[(v * 16 + u) as usize] = tile_pixel(
                                tile,
                                u,
                                v,
                                var_x,
                                var_y,
                                game.world.seed,
                                game.tick,
                                exposed,
                            );
                        }
                    }
                    atlas.push(tex);
                    let i = atlas.len() - 1;
                    atlas_keys.insert(key, i);
                    i
                }
            };
            let wall_atlas = if wall == Wall::None
                || (tile.solid() && tile != Tile::Leaves && tile != Tile::Glass)
            {
                usize::MAX
            } else {
                let key = (100 + wall as u8, 0, variant, 0);
                if let Some(i) = atlas_keys.get(&key) {
                    *i
                } else {
                    let mut tex: AtlasTile = [((0, 0, 0), 0.0); 256];
                    for v in 0..16 {
                        for u in 0..16 {
                            tex[(v * 16 + u) as usize] =
                                (wall_pixel(wall, u, v, var_x, var_y, game.world.seed), 1.0);
                        }
                    }
                    atlas.push(tex);
                    let i = atlas.len() - 1;
                    atlas_keys.insert(key, i);
                    i
                }
            };
            let water = game
                .world
                .idx(wx, wy)
                .map(|i| game.world.water[i])
                .unwrap_or(0);
            let water_above = game
                .world
                .idx(wx, wy - 1)
                .map(|i| game.world.water[i])
                .unwrap_or(0);
            let mut water_depth = 0.0f32;
            if water > 0 {
                let mut d = 1;
                while d <= 6 {
                    let w = game
                        .world
                        .idx(wx, wy - d)
                        .map(|i| game.world.water[i])
                        .unwrap_or(0);
                    if w == 0 {
                        break;
                    }
                    water_depth += 1.0;
                    d += 1;
                }
            }
            if tile.light_emission() > 0 {
                let sx = (col as i32 * 16 - off_x + 8) as f32;
                let sy = (row as i32 * 16 - off_y + 8) as f32;
                if tile == Tile::Torch {
                    glows.push((sx, sy, (255, 190, 100), 112.0));
                } else {
                    glows.push((sx, sy, (120, 220, 255), 72.0));
                }
            }
            cells.push(Cell {
                tile,
                opaque: tile.solid() && tile != Tile::Leaves && tile != Tile::Glass,
                depth: wy - surf,
                water,
                water_surface: water > 0 && water_above == 0,
                water_depth,
                atlas: atlas_idx,
                wall_atlas,
                light: [
                    sample_light(game, wx as f32, wy as f32),
                    sample_light(game, wx as f32 + 1.0, wy as f32),
                    sample_light(game, wx as f32, wy as f32 + 1.0),
                    sample_light(game, wx as f32 + 1.0, wy as f32 + 1.0),
                ],
                exposed,
                solid_side: [
                    game.world.get(wx - 1, wy).solid(),
                    game.world.get(wx + 1, wy).solid(),
                ],
                bubble: {
                    let bh = hash2(0xB0BB, wx, wy);
                    if water > 0 && bh % 100 < 2 {
                        Some((
                            (bh / 100 % 13) as i32 + 1,
                            ((bh / 1300) as i32 - (game.tick / 7) as i32).rem_euclid(16),
                        ))
                    } else {
                        None
                    }
                },
                wx,
                wy,
            });
        }
    }
    // Parallax sky image cache (issue #4: precompute parallax strips per
    // camera x). Keyed by quantized camera (half-tile), horizon, and a
    // 15-tick time bucket; background pass copies segments from it.
    type SkyKey = (u64, i32, i32, i32, i32, i32, u64);
    thread_local! {
        static SKY: std::cell::RefCell<(SkyKey, Vec<u8>)> =
            const { std::cell::RefCell::new(((0, 0, 0, 0, 0, 0, 0), Vec::new())) };
    }
    let sky_key: SkyKey = (
        game.world.seed,
        vw,
        vh,
        (cam_x * 2.0) as i32,
        (cam_y * 2.0) as i32,
        horizon as i32,
        game.tick / 15,
    );
    let sky_guard = SKY.with(|a| unsafe { &mut *a.as_ptr() });
    let sky_needed = cells.iter().any(|c| c.depth <= 2);
    let sky_img: &[u8] = if !sky_needed {
        &[]
    } else if sky_guard.0 == sky_key && !sky_guard.1.is_empty() {
        &sky_guard.1
    } else {
        // --- Precomputed strips: sky rows, hill tops, pines, cloud grid ---
        let sky_rows: Vec<Rgb> = (0..vh)
            .map(|vy| mix(sky_top, sky_bot, (vy as f32 / vh as f32).clamp(0.0, 1.0)))
            .collect();
        // Hill layers: (parallax, amplitude, base offset, day color, night color)
        let hill_defs = [
            (0.35f32, 90.0f32, 6.0f32, (96, 150, 120), (18, 30, 44)),
            (0.55, 60.0, 2.0, (62, 128, 74), (12, 24, 34)),
        ];
        let mut hill_top: [Vec<f32>; 2] = [vec![0.0; vw as usize], vec![0.0; vw as usize]];
        let mut pine_top: [Vec<f32>; 2] = [
            vec![f32::INFINITY; vw as usize],
            vec![f32::INFINITY; vw as usize],
        ];
        let mut hill_col: [Rgb; 2] = [(0, 0, 0); 2];
        for (layer, (par, amp, base_off, col_day, col_night)) in hill_defs.iter().enumerate() {
            let mut c = mix(*col_night, *col_day, day);
            c = mix(c, (190, 110, 90), dusk * 0.35);
            if layer == 0 {
                c = mix(c, sky_bot, 0.3); // far layer desaturated toward sky
            }
            hill_col[layer] = c;
            let pine_h = if layer == 0 { 17.0 } else { 26.0 };
            let pine_w = if layer == 0 { 19 } else { 26 };
            // Strips at 2px resolution: silhouette steps are invisible at
            // pixel-art scale and halve the fbm cost.
            let mut vx = 0;
            while vx < vw {
                let hx = cam_x * par + vx as f32 / 16.0;
                let hill = fbm(game.world.seed ^ 0x4111, hx * 0.045, par * 10.0, 3);
                let top = horizon - base_off - hill * amp;
                let col = (hx * 16.0) as i32;
                let tree = pnoise(0x72EE + layer as u64 * 7, col / pine_w, 3);
                let pine = if tree > 0.42 {
                    let local = (col.rem_euclid(pine_w) - pine_w / 2).abs() as f32;
                    top - pine_h + local * (pine_h / (pine_w as f32 / 2.0))
                } else {
                    f32::INFINITY
                };
                for dx in 0..2 {
                    if vx + dx < vw {
                        hill_top[layer][(vx + dx) as usize] = top;
                        pine_top[layer][(vx + dx) as usize] = pine;
                    }
                }
                vx += 2;
            }
        }
        // Cloud alpha grid, one sample per 8 virtual px, bilinear at draw time.
        let cloud_step = 16i32;
        let cloud_gw = (vw / cloud_step + 2) as usize;
        let cloud_gh = ((horizon.max(0.0) as i32) / cloud_step + 2).max(2) as usize;
        // Both cloud layers share one color, so combine alpha into one grid.
        let mut cloud_grid: Vec<f32> = vec![0.0; cloud_gw * cloud_gh];
        for (par, thresh, alpha, drift) in [
            (0.15f32, 0.62f32, 0.5f32, 0.004f32),
            (0.3, 0.66, 0.75, 0.008),
        ]
        .iter()
        {
            for gy in 0..cloud_gh {
                for gx in 0..cloud_gw {
                    let vx = (gx as i32 * cloud_step) as f32;
                    let vy = (gy as i32 * cloud_step) as f32;
                    let cxp = (cam_x * 16.0 * par + vx) / 90.0 + game.tick as f32 * drift;
                    let cyp = (cam_y * 16.0 * par * 0.4 + vy) / 34.0;
                    let cl = fbm(game.world.seed ^ 0xC10D, cxp, cyp, 3);
                    let a = ((cl - thresh) * 4.0).clamp(0.0, 1.0) * alpha;
                    let cell = &mut cloud_grid[gy * cloud_gw + gx];
                    *cell = 1.0 - (1.0 - *cell) * (1.0 - a);
                }
            }
        }
        let cloud_col = mix(
            mix((40, 48, 84), (255, 255, 255), day),
            (255, 190, 150),
            dusk * 0.6,
        );
        // Cloud alpha image at 1/4 resolution (bilinear from the grid once),
        // sampled nearest in the background pass: clouds are soft, 4px steps
        // are invisible, and this avoids bilinear math per sky pixel.
        let cloud_aw = (vw / 4 + 1) as usize;
        let cloud_ah = (vh / 4 + 1) as usize;
        let mut cloud_alpha = vec![0u8; cloud_aw * cloud_ah];
        for ay in 0..cloud_ah {
            let vy = (ay * 4) as f32;
            if vy >= horizon - 30.0 {
                break;
            }
            let gyf = (vy / cloud_step as f32).min((cloud_gh - 2) as f32);
            let (gy, fy) = (gyf.floor() as usize, gyf - gyf.floor());
            for ax in 0..cloud_aw {
                let vx = (ax * 4) as f32;
                let gxf = vx / cloud_step as f32;
                let (gx, fx) = (gxf.floor() as usize, gxf - gxf.floor());
                let a00 = cloud_grid[gy * cloud_gw + gx];
                let a10 = cloud_grid[gy * cloud_gw + gx + 1];
                let a01 = cloud_grid[(gy + 1) * cloud_gw + gx];
                let a11 = cloud_grid[(gy + 1) * cloud_gw + gx + 1];
                let a = (a00 + (a10 - a00) * fx)
                    + ((a01 + (a11 - a01) * fx) - (a00 + (a10 - a00) * fx)) * fy;
                cloud_alpha[ay * cloud_aw + ax] = (a * 255.0) as u8;
            }
        }
        // Hill gradient colors precomputed in 16 steps + pine colors.
        let mut hill_shades = [[(0u8, 0u8, 0u8); 16]; 2];
        let mut pine_col = [(0u8, 0u8, 0u8); 2];
        for layer in 0..2 {
            for (i, slot) in hill_shades[layer].iter_mut().enumerate() {
                *slot = shade(hill_col[layer], 1.0 - (i as f32 / 15.0) * 0.2);
            }
            pine_col[layer] = shade(hill_col[layer], if layer == 0 { 0.78 } else { 0.72 });
        }

        // Shade LUTs indexed by light 0..1.2. Underground floor is 0.06
        // (near-black unlit cave, issue #6); surface keeps a moonlight floor.
        // Generate the sky/parallax image once for this cache key.
        let mut img = vec![0u8; (vw * vh * 3) as usize];
        for vy in 0..vh {
            let vyf = vy as f32;
            let sky = sky_rows[vy as usize];
            let cloud_row = (vy as usize / 4) * cloud_aw;
            let sun_dy = vyf - sun_y;
            let moon_dy = vyf - moon_y;
            let sun_row = sun_h > -0.12 && sun_dy.abs() < 90.0;
            let moon_row = sun_h < 0.12 && moon_dy.abs() < 16.0;
            for vx in 0..vw {
                let mut c = sky;
                if sun_row {
                    let dx = vx as f32 - sun_x;
                    if dx.abs() < 90.0 {
                        let d2 = dx * dx + sun_dy * sun_dy;
                        if d2 < 8100.0 {
                            let d = d2.sqrt();
                            let glow = (1.0 - d / 90.0).powf(2.0) * 0.55;
                            c = mix(c, (255, 236, 170), glow);
                            if d < 22.0 {
                                c = mix((255, 214, 110), (255, 244, 200), 1.0 - d / 22.0);
                            }
                        }
                    }
                }
                if moon_row {
                    let dx = vx as f32 - moon_x;
                    if dx.abs() < 16.0 && dx * dx + moon_dy * moon_dy < 256.0 {
                        let bx = dx - 7.0;
                        let by = moon_dy + 3.0;
                        c = if bx * bx + by * by < 169.0 {
                            mix(c, (200, 210, 230), 0.25)
                        } else {
                            (226, 232, 244)
                        };
                    }
                }
                let ca = cloud_alpha[cloud_row + vx as usize / 4];
                if ca > 2 {
                    let a = ca as i32;
                    c = (
                        (c.0 as i32 + (cloud_col.0 as i32 - c.0 as i32) * a / 255) as u8,
                        (c.1 as i32 + (cloud_col.1 as i32 - c.1 as i32) * a / 255) as u8,
                        (c.2 as i32 + (cloud_col.2 as i32 - c.2 as i32) * a / 255) as u8,
                    );
                }
                let near_top = hill_top[1][vx as usize];
                if vyf > pine_top[1][vx as usize] && vyf < near_top + 4.0 {
                    c = pine_col[1];
                } else if vyf > near_top {
                    let idx = (((vyf - near_top) / 8.0) as usize).min(15);
                    c = hill_shades[1][idx];
                } else {
                    let far_top = hill_top[0][vx as usize];
                    if vyf > pine_top[0][vx as usize] && vyf < far_top + 4.0 {
                        c = pine_col[0];
                    } else if vyf > far_top {
                        let idx = (((vyf - far_top) / 8.0) as usize).min(15);
                        c = hill_shades[0][idx];
                    }
                }
                let o = (vy * vw + vx) as usize * 3;
                img[o] = c.0;
                img[o + 1] = c.1;
                img[o + 2] = c.2;
            }
        }
        sky_guard.0 = sky_key;
        sky_guard.1 = img;
        &sky_guard.1
    };
    // --- Background pass (skipped under opaque foreground) ---
    for row in 0..rows {
        for col in 0..cols {
            let cell = &cells[row * cols + col];
            if cell.opaque {
                continue;
            }
            let base_x = col as i32 * 16 - off_x;
            let base_y = row as i32 * 16 - off_y;
            if cell.wall_atlas != usize::MAX {
                // Back wall: capped at ~45% of foreground brightness at the
                // same light, warm tint from emitter light (in the LUT).
                let lut = if cell.depth > 10 {
                    &wall_lut_under
                } else {
                    &wall_lut_surf
                };
                let tex = &atlas[cell.wall_atlas];
                for v in 0..16 {
                    let vy = base_y + v;
                    if vy < 0 || vy >= vh {
                        continue;
                    }
                    let tv = (v as f32 + 0.5) / 16.0;
                    let l_left = cell.light[0] + (cell.light[2] - cell.light[0]) * tv;
                    let l_right = cell.light[1] + (cell.light[3] - cell.light[1]) * tv;
                    let l_step = (l_right - l_left) / 16.0;
                    let mut light = l_left + l_step * 0.5;
                    for u in 0..16 {
                        let vx = base_x + u;
                        if vx >= 0 && vx < vw {
                            let c = apply_lut(tex[(v * 16 + u) as usize].0, lut[lut_idx(light)]);
                            let o = (vy * vw + vx) as usize * 3;
                            cv.buf[o] = c.0;
                            cv.buf[o + 1] = c.1;
                            cv.buf[o + 2] = c.2;
                        }
                        light += l_step;
                    }
                }
            } else if cell.depth > 2 {
                // Unlit cave void, near-black: solid fill.
                for v in 0..16 {
                    let vy = base_y + v;
                    if vy < 0 || vy >= vh {
                        continue;
                    }
                    let x0 = base_x.max(0);
                    let x1 = (base_x + 16).min(vw);
                    if x0 >= x1 {
                        continue;
                    }
                    let row_o = (vy * vw) as usize * 3;
                    for px in
                        cv.buf[row_o + x0 as usize * 3..row_o + x1 as usize * 3].chunks_exact_mut(3)
                    {
                        px[0] = 7;
                        px[1] = 8;
                        px[2] = 14;
                    }
                }
            } else {
                // Sky/parallax from the cached sky image: segment copies.
                for v in 0..16 {
                    let vy = base_y + v;
                    if vy < 0 || vy >= vh {
                        continue;
                    }
                    let x0 = base_x.max(0);
                    let x1 = (base_x + 16).min(vw);
                    if x0 >= x1 {
                        continue;
                    }
                    let o = (vy * vw + x0) as usize * 3;
                    let len = (x1 - x0) as usize * 3;
                    cv.buf[o..o + len].copy_from_slice(&sky_img[o..o + len]);
                }
            }
        }
    }
    // Stars (night): sparse deterministic points with parallax wrap.
    if day < 0.25 {
        let alpha = ((0.25 - day) * 3.0).clamp(0.0, 0.85);
        for i in 0..260 {
            let bx = pnoise(0x57A2, i, 1) * (vw as f32 + 256.0);
            let sx = (bx - cam_x * 3.0).rem_euclid(vw as f32 + 256.0) - 128.0;
            let sy = pnoise(0x57A2, i, 2) * (horizon.max(60.0) * 0.85);
            if sx >= 0.0 && sx < vw as f32 && sy >= 0.0 && sy < vh as f32 {
                let tw = 0.6 + 0.4 * (game.tick as f32 * 0.05 + i as f32).sin();
                cv.blend(sx as i32, sy as i32, (240, 244, 255), alpha * tw);
            }
        }
    }

    // --- Foreground tiles + water pass ---
    for row in 0..rows {
        for col in 0..cols {
            let cell = &cells[row * cols + col];
            if cell.atlas == usize::MAX && cell.water == 0 {
                continue;
            }
            let base_x = col as i32 * 16 - off_x;
            let base_y = row as i32 * 16 - off_y;
            let under = cell.depth > 10;
            for v in 0..16 {
                let vy = base_y + v;
                if vy < 0 || vy >= vh {
                    continue;
                }
                let tv = (v as f32 + 0.5) / 16.0;
                let l_left = cell.light[0] + (cell.light[2] - cell.light[0]) * tv;
                let l_right = cell.light[1] + (cell.light[3] - cell.light[1]) * tv;
                let l_step = (l_right - l_left) / 16.0;
                let mut light = l_left + l_step * 0.5;
                for u in 0..16 {
                    let vx = base_x + u;
                    if vx < 0 || vx >= vw {
                        light += l_step;
                        continue;
                    }
                    let lut = if under {
                        &shade_lut_under
                    } else {
                        &shade_lut_surf
                    };
                    let lut_entry = lut[lut_idx(light)];
                    let shade_f = (lut_entry[1] as f32 / 256.0).max(0.3);
                    if cell.atlas != usize::MAX {
                        let (tc, ta) = atlas[cell.atlas][(v * 16 + u) as usize];
                        if ta > 0.0 {
                            let lit = apply_lut(tc, lut_entry);
                            if ta >= 0.99 {
                                let o = (vy * vw + vx) as usize * 3;
                                cv.buf[o] = lit.0;
                                cv.buf[o + 1] = lit.1;
                                cv.buf[o + 2] = lit.2;
                            } else {
                                cv.blend(vx, vy, lit, ta);
                            }
                        } else if cell.opaque {
                            // Rounded-corner cutout: background was skipped,
                            // fill with wall/void/sky approximation.
                            let bg = if cell.wall_atlas != usize::MAX {
                                apply_lut(
                                    atlas[cell.wall_atlas][(v * 16 + u) as usize].0,
                                    if under {
                                        wall_lut_under[lut_idx(light)]
                                    } else {
                                        wall_lut_surf[lut_idx(light)]
                                    },
                                )
                            } else if under {
                                (7, 8, 14)
                            } else {
                                let o = (vy * vw + vx) as usize * 3;
                                (sky_img[o], sky_img[o + 1], sky_img[o + 2])
                            };
                            cv.put(vx, vy, bg);
                        }
                    }
                    // Water: one body, surface line only on the top row,
                    // continuous depth gradient (visual QA issue #5).
                    if cell.water > 0 && !cell.tile.solid() {
                        let top = if cell.water_surface {
                            let wave = ((vx as f32 * 0.35) + game.tick as f32 * 0.12).sin() * 1.2;
                            16.0 - cell.water as f32 * 2.0 + wave
                        } else {
                            0.0
                        };
                        if v as f32 >= top {
                            let depth_t = ((cell.water_depth + (v as f32 - top.max(0.0)) / 16.0)
                                / 6.0)
                                .clamp(0.0, 1.0);
                            let wc = mix((70, 160, 235), (20, 70, 165), depth_t);
                            let a = 0.55 + depth_t * 0.30;
                            cv.blend(vx, vy, shade(wc, shade_f), a);
                            if cell.water_surface && v as f32 - top < 1.5 {
                                cv.blend(vx, vy, (210, 240, 255), 0.75);
                            } else if (u == 0 && cell.solid_side[0])
                                || (u == 15 && cell.solid_side[1])
                            {
                                cv.blend(vx, vy, (200, 235, 255), 0.28); // meniscus
                            } else if cell.bubble == Some((u, v)) {
                                // Sparse bubbles: <=2 per 100 cells.
                                cv.blend(vx, vy, (230, 250, 255), 0.65);
                            }
                        }
                    }
                    light += l_step;
                }
            }
        }
    }

    // --- Surface decor scatter (issue #7): tufts, flowers, pebbles ---
    for row in 0..rows {
        for col in 0..cols {
            let cell = &cells[row * cols + col];
            if cell.tile != Tile::Grass || !cell.exposed[0] {
                continue;
            }
            let r = pnoise(game.world.seed ^ 0xDEC0, cell.wx, cell.wy);
            let base_x = (col as i32 * 16 - off_x) as f32;
            let base_y = (row as i32 * 16 - off_y) as f32;
            if r < 0.18 {
                // Grass tuft: 5 blades of varying height.
                for i in 0..5 {
                    let bx = base_x
                        + 2.0
                        + i as f32 * 3.0
                        + pnoise(0xDEC1, cell.wx * 5 + i, cell.wy) * 2.0;
                    let h = 5.0 + pnoise(0xDEC2, cell.wx * 5 + i, cell.wy) * 5.0;
                    let lean = (pnoise(0xDEC3, cell.wx * 5 + i, cell.wy) - 0.5) * 3.0;
                    cv.vline(
                        bx,
                        base_y + 1.0,
                        bx + lean,
                        base_y + 1.0 - h,
                        1.4,
                        mix((52, 140, 58), (96, 190, 78), i as f32 / 4.0),
                    );
                }
            } else if r < 0.21 {
                // Flower: stem + original petal cross.
                let fx = base_x + 4.0 + pnoise(0xDEC4, cell.wx, cell.wy) * 8.0;
                let petal = [
                    (240, 120, 160),
                    (250, 210, 90),
                    (170, 140, 250),
                    (250, 250, 250),
                ][(hash2(0xDEC5, cell.wx, cell.wy) % 4) as usize];
                cv.vline(fx, base_y + 1.0, fx, base_y - 7.0, 1.4, (52, 140, 58));
                for (dx, dy) in [(-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0)] {
                    cv.vrect(fx + dx - 1.2, base_y - 8.0 + dy - 1.2, 2.4, 2.4, petal);
                }
                cv.vrect(fx - 1.0, base_y - 9.0, 2.0, 2.0, (255, 230, 120));
            } else if r < 0.23 {
                cv.vellipse(
                    base_x + 8.0,
                    base_y - 1.0,
                    4.5,
                    2.4,
                    (150, 150, 158),
                    Some((96, 96, 106)),
                );
            }
        }
    }

    // --- Warm/cool glow halos around emitters (cap for perf) ---
    glows.sort_by(|a, b| {
        let da = (a.0 - vw as f32 / 2.0).powi(2) + (a.1 - vh as f32 / 2.0).powi(2);
        let db = (b.0 - vw as f32 / 2.0).powi(2) + (b.1 - vh as f32 / 2.0).powi(2);
        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
    });
    for (gx, gy, color, radius) in glows.iter().take(24) {
        let r = *radius as i32;
        let mut dy = -r;
        while dy <= r {
            let mut dx = -r;
            while dx <= r {
                let d = ((dx * dx + dy * dy) as f32).sqrt() / radius;
                if d < 1.0 {
                    let a = (1.0 - d).powf(2.0) * 0.16;
                    if a > 0.01 {
                        cv.vblend(gx + dx as f32, gy + dy as f32, 3.0, 3.0, *color, a);
                    }
                }
                dx += 3;
            }
            dy += 3;
        }
    }

    // --- Entities (virtual-pixel sprites, 16px per tile) ---
    let to_vx = |wx: f32| (wx - cam_x) * 16.0;
    let to_vy = |wy: f32| (wy - cam_y) * 16.0;
    let outline = (28, 24, 34);

    // Drops: mini tile icon, bobbing, outlined.
    for d in &game.drops {
        let bob = (game.tick as f32 * 0.1 + d.body.x * 3.0).sin() * 1.5;
        let x = to_vx(d.body.x) + 2.0;
        let y = to_vy(d.body.y) + 2.0 + bob;
        cv.vrect(x - 1.0, y - 1.0, 10.0, 10.0, outline);
        for vv in 0..8 {
            for uu in 0..8 {
                let (tc, ta) = tile_pixel(
                    d.tile,
                    uu * 2,
                    vv * 2,
                    d.body.x as i32,
                    d.body.y as i32,
                    game.world.seed,
                    game.tick,
                    [true, true, true, true],
                );
                if ta > 0.0 {
                    cv.vrect(x + uu as f32, y + vv as f32, 1.0, 1.0, tc);
                }
            }
        }
    }

    // Enemies.
    for e in &game.enemies {
        let cx = to_vx(e.body.x + e.body.w / 2.0);
        let cy = to_vy(e.body.y + e.body.h / 2.0);
        let dir = if game.player.x >= e.body.x { 1.0 } else { -1.0 };
        match e.kind {
            EnemyKind::Mireling => {
                // Slime dome with squash-and-stretch hop.
                // Squash range 0.75-1.15 of resting height.
                let height_scale = if e.body.on_ground {
                    0.95 + (e.phase * 9.0).sin() * 0.2
                } else {
                    1.12
                }
                .clamp(0.75, 1.15);
                let rx = 8.0 / height_scale.sqrt();
                let ry = 6.5 * height_scale;
                let base_y = to_vy(e.body.y + e.body.h);
                cv.vellipse(cx, base_y - ry, rx, ry, (86, 205, 110), Some((24, 72, 38)));
                cv.vellipse(cx - 3.0, base_y - ry - 2.0, 3.0, 2.0, (170, 245, 185), None);
                for s in [-1.0f32, 1.0] {
                    cv.vrect(
                        cx + dir * 2.0 + s * 3.0 - 1.0,
                        base_y - ry - 1.0,
                        2.0,
                        3.0,
                        (20, 40, 26),
                    );
                    cv.vrect(
                        cx + dir * 2.0 + s * 3.0,
                        base_y - ry - 1.0,
                        1.0,
                        1.0,
                        (255, 255, 255),
                    );
                }
            }
            EnemyKind::Cavebat => {
                let flap = (e.phase * 14.0).sin();
                let wing_y = cy - 2.0 - flap * 5.0;
                for s in [-1.0f32, 1.0] {
                    // Wing: stepped membrane.
                    for i in 0..13 {
                        let wxp = cx + s * (3.0 + i as f32);
                        let wyp = cy - 1.0 + (wing_y - cy) * (i as f32 / 13.0);
                        // Scalloped membrane with dark leading edge.
                        let scallop = if i % 4 == 3 { 1.6 } else { 0.0 };
                        cv.vrect(wxp, wyp, 1.6, 1.4, (62, 44, 96));
                        cv.vrect(
                            wxp,
                            wyp + 1.2,
                            1.6,
                            (5.5 - i as f32 * 0.3 - scallop).max(1.2),
                            (122, 92, 178),
                        );
                    }
                }
                cv.vellipse(cx, cy, 5.0, 4.2, (150, 116, 214), Some((52, 36, 82)));
                for s in [-1.0f32, 1.0] {
                    cv.vrect(cx + s * 3.0 - 0.8, cy - 7.0, 1.8, 3.4, (150, 116, 214)); // ears
                    cv.vrect(
                        cx + dir * 1.5 + s * 2.2 - 0.8,
                        cy - 1.6,
                        1.8,
                        1.8,
                        (255, 80, 80),
                    );
                }
                cv.vrect(cx + dir * 2.0 - 1.0, cy + 1.8, 2.0, 1.6, (245, 245, 255));
                // fangs
            }
            EnemyKind::Brambleboar => {
                let trot = if e.body.on_ground {
                    (e.phase * 11.0).sin() * 2.0
                } else {
                    0.0
                };
                let base_y = to_vy(e.body.y + e.body.h);
                for (i, lx) in [-7.0f32, -3.0, 4.0, 8.0].iter().enumerate() {
                    let lift = if i % 2 == 0 {
                        trot.abs()
                    } else {
                        (-trot).abs()
                    };
                    cv.vrect(cx + lx, base_y - 5.0 - lift, 2.6, 5.0, (104, 66, 44));
                    cv.vrect(cx + lx - 0.3, base_y - 1.6 - lift, 3.2, 1.6, (52, 36, 30));
                    // hoof
                }
                // Curled tail.
                cv.vline(
                    cx - dir * 11.0,
                    cy - 3.0,
                    cx - dir * 14.0,
                    cy - 6.5,
                    1.6,
                    (104, 66, 44),
                );
                cv.vellipse(cx, cy - 1.0, 11.0, 6.5, (146, 92, 60), Some((62, 38, 24)));
                // Bristle ridge.
                for i in 0..10 {
                    let bx = cx - 9.0 + i as f32 * 1.9;
                    let by = cy - 7.2 + (i as f32 - 4.5).abs() * 0.35;
                    cv.vrect(bx, by - 2.4, 1.4, 3.0, (70, 96, 48));
                }
                // Head, snout, tusk, eye.
                let hx = cx + dir * 10.0;
                cv.vellipse(hx, cy, 5.0, 4.6, (158, 102, 68), Some((62, 38, 24)));
                // Ear.
                cv.vrect(hx - dir * 2.0 - 1.2, cy - 7.6, 2.6, 3.6, (120, 74, 48));
                cv.vrect(hx - dir * 2.0 - 0.6, cy - 7.0, 1.4, 2.4, (196, 140, 120));
                cv.vellipse(
                    hx + dir * 4.0,
                    cy + 1.4,
                    2.6,
                    2.2,
                    (196, 140, 120),
                    Some((120, 80, 66)),
                );
                cv.vrect(hx + dir * 5.2 - 0.7, cy + 0.8, 1.4, 1.4, (90, 56, 48)); // nostril
                cv.vline(
                    hx + dir * 3.0,
                    cy + 3.4,
                    hx + dir * 6.4,
                    cy - 0.6,
                    1.6,
                    (245, 240, 220),
                );
                cv.vrect(hx + dir * 1.0 - 1.0, cy - 2.6, 2.0, 2.0, (24, 18, 16));
            }
        }
    }

    // Player: two tiles tall, walk cycle, swing animation.
    {
        let p = &game.player;
        let cx = to_vx(p.x + p.w / 2.0);
        let feet = to_vy(p.y + p.h);
        let moving = p.vx.abs() > 0.4 && p.on_ground;
        let facing = if let Some((tx, _)) = game.dig_target {
            if (tx as f32) >= p.x {
                1.0
            } else {
                -1.0
            }
        } else if p.vx < -0.1 {
            -1.0
        } else {
            1.0
        };
        let walk = if moving {
            (game.tick as f32 * 0.32).sin()
        } else {
            0.0
        };
        let bob = if moving { walk.abs() * -1.2 } else { 0.0 };
        let skin = (242, 196, 156);
        let hair = (74, 48, 30);
        let shirt = (64, 140, 235);
        let pants = (38, 44, 78);
        let shoes = (70, 48, 34);
        // Legs (walk cycle) + shoes.
        for s in [-1.0f32, 1.0] {
            let swing = walk * s * 3.4;
            let lift = if moving && walk * s > 0.0 {
                walk.abs() * 2.0
            } else {
                0.0
            };
            cv.vrect(
                cx + s * 2.6 - 2.4 + swing * 0.5,
                feet - 11.6,
                4.8,
                10.0 - lift,
                outline,
            );
            cv.vrect(
                cx + s * 2.6 - 1.8 + swing * 0.5,
                feet - 11.0,
                3.6,
                9.0 - lift,
                pants,
            );
            cv.vrect(
                cx + s * 2.6 - 2.0 + swing * 0.5 + facing * 0.8,
                feet - 2.6 - lift,
                4.4,
                2.6,
                shoes,
            );
        }
        // Torso.
        cv.vrect(cx - 4.6, feet - 21.0 + bob, 9.2, 10.5, outline);
        cv.vrect(cx - 4.0, feet - 20.4 + bob, 8.0, 9.4, shirt);
        cv.vrect(cx - 4.0, feet - 13.0 + bob, 8.0, 1.8, shade(shirt, 0.7)); // belt line
                                                                            // Back arm.
        let arm_swing = -walk * 2.6;
        cv.vrect(
            cx - facing * 5.6 - 1.4,
            feet - 20.0 + bob + arm_swing * 0.4,
            3.0,
            8.0,
            shade(shirt, 0.8),
        );
        cv.vrect(
            cx - facing * 5.6 - 1.4,
            feet - 12.6 + bob + arm_swing * 0.4,
            3.0,
            2.6,
            skin,
        );
        // Head: hair, face, eye.
        let hy = feet - 30.0 + bob;
        cv.vrect(cx - 4.6, hy - 0.6, 9.2, 9.6, outline);
        cv.vrect(cx - 4.0, hy, 8.0, 8.4, skin);
        cv.vrect(cx - 4.0, hy, 8.0, 3.2, hair);
        cv.vrect(
            cx - facing * 4.0 - if facing > 0.0 { 0.0 } else { 2.4 },
            hy,
            2.4,
            6.0,
            hair,
        );
        cv.vrect(cx + facing * 2.2 - 0.8, hy + 4.2, 1.7, 2.2, (30, 26, 30)); // eye
        cv.vrect(cx + facing * 2.2 - 0.8, hy + 4.2, 0.8, 0.8, (255, 255, 255));
        // Front arm + tool swing when digging/attacking.
        let swinging = game.dig_target.is_some() || game.attack_cooldown > 0.12;
        let swing_phase = if swinging {
            (game.tick as f32 * 0.55).sin()
        } else {
            0.0
        };
        let hand_x = cx + facing * (5.4 + swing_phase * 2.4);
        let hand_y = feet - 13.5 + bob - swing_phase.max(0.0) * 4.0;
        cv.vline(
            cx + facing * 3.6,
            feet - 19.5 + bob,
            hand_x,
            hand_y,
            3.0,
            shirt,
        );
        cv.vrect(hand_x - 1.4, hand_y - 1.4, 2.8, 2.8, skin);
        if swinging {
            // Pickaxe: handle + curved head, rotated by swing phase.
            let ang = -0.9 + swing_phase * 1.1;
            let tip_x = hand_x + facing * ang.cos() * 11.0;
            let tip_y = hand_y + ang.sin() * 11.0 - 3.0;
            cv.vline(hand_x, hand_y, tip_x, tip_y, 2.0, (128, 90, 54));
            cv.vline(
                tip_x - facing * 4.6,
                tip_y - 2.6,
                tip_x + facing * 4.6,
                tip_y + 2.2,
                2.4,
                (176, 182, 194),
            );
            // Dig debris particles at the target tile.
            if let Some((tx, ty)) = game.dig_target {
                let tile = game.world.get(tx, ty);
                let (dc, _) = tile_pixel(tile, 8, 8, tx, ty, game.world.seed, game.tick, [true; 4]);
                for i in 0..7 {
                    let seed = game.tick / 3 * 17 + i * 31;
                    let a = pnoise(seed, tx, ty) * std::f32::consts::TAU;
                    let r = pnoise(seed ^ 9, tx, ty) * 9.0;
                    cv.vrect(
                        to_vx(tx as f32 + 0.5) + a.cos() * r - 1.0,
                        to_vy(ty as f32 + 0.5) + a.sin() * r - 1.0,
                        2.0,
                        2.0,
                        dc,
                    );
                }
            }
        }
    }

    // Torch embers + night fireflies (deterministic from tick).
    {
        let x0 = cam_x.floor() as i32;
        let y0 = cam_y.floor() as i32;
        for ty in y0..y0 + view_h as i32 {
            for tx in x0..x0 + view_w as i32 {
                if game.world.get(tx, ty) == Tile::Torch {
                    for i in 0..3 {
                        let ph = (game.tick as f32 * 0.05
                            + i as f32 * 0.37
                            + pnoise(0xE9BE, tx, ty) * 6.0)
                            .rem_euclid(1.0);
                        let ex = to_vx(tx as f32 + 0.5) + ((ph * 9.0 + i as f32 * 2.1).sin() * 3.0);
                        let ey = to_vy(ty as f32 + 0.35) - ph * 13.0;
                        cv.vblend(ex, ey, 1.6, 1.6, (255, 190, 90), 0.85 * (1.0 - ph));
                    }
                }
            }
        }
        if day < 0.3 {
            for i in 0..26 {
                let fx = pnoise(0xF17E, i, 1) * view_w as f32 * 16.0
                    + (game.tick as f32 * 0.11 + i as f32).sin() * 12.0;
                let fy = horizon - 10.0 - pnoise(0xF17E, i, 2) * 90.0
                    + (game.tick as f32 * 0.07 + i as f32 * 1.7).cos() * 8.0;
                let tw = 0.5 + 0.5 * (game.tick as f32 * 0.09 + i as f32 * 2.3).sin();
                if fy > 0.0 {
                    cv.vblend(fx, fy, 2.0, 2.0, (255, 240, 150), tw * 0.8);
                }
            }
        }
    }

    // Ambient particles: falling leaves near the surface by day, drifting
    // dust motes underground. Deterministic from tick, original shapes.
    {
        let (pcx, pcy) = game.player.center();
        let surf = game
            .world
            .surface
            .get((pcx as i32).clamp(0, game.world.width as i32 - 1) as usize)
            .copied()
            .unwrap_or(0) as f32;
        if pcy < surf + 6.0 && day > 0.25 {
            for i in 0..22 {
                let ph = (game.tick as f32 * 0.004 + pnoise(0x1EAF, i, 3)).rem_euclid(1.0);
                let lx = pnoise(0x1EAF, i, 1) * view_w as f32 * 16.0
                    + (game.tick as f32 * 0.03 + i as f32 * 2.0).sin() * 14.0;
                let ly = horizon - 130.0 + ph * 150.0;
                if ly > 0.0 && ly < vh as f32 {
                    cv.vblend(lx, ly, 2.4, 1.8, (96, 168, 74), 0.75);
                }
            }
        } else if pcy > surf + 10.0 {
            for i in 0..30 {
                let mx = pnoise(0xD057, i, 1) * view_w as f32 * 16.0
                    + (game.tick as f32 * 0.02 + i as f32).sin() * 8.0;
                let my = pnoise(0xD057, i, 2) * view_h as f32 * 16.0
                    + (game.tick as f32 * 0.015 + i as f32 * 1.3).cos() * 6.0;
                cv.vblend(mx, my, 1.6, 1.6, (200, 190, 170), 0.28);
            }
        }
    }

    // --- HUD: hotbar top-left, hearts top-right ---
    {
        let slot = 34.0f32;
        for i in 0..10 {
            let x = 12.0 + i as f32 * (slot + 5.0);
            let y = 12.0;
            cv.vblend(x, y, slot, slot, (24, 34, 58), 0.72);
            let border = if i == game.inventory.selected {
                (255, 214, 80)
            } else {
                (110, 130, 165)
            };
            cv.vrect(x, y, slot, 2.4, border);
            cv.vrect(x, y + slot - 2.4, slot, 2.4, border);
            cv.vrect(x, y, 2.4, slot, border);
            cv.vrect(x + slot - 2.4, y, 2.4, slot, border);
            if let Some((tile, count)) = game.inventory.slots[i] {
                // Icon from the tile atlas (generated once, then lookups).
                let bucket = match tile {
                    Tile::Torch => (game.tick / 4) % 16,
                    Tile::Glowcrystal => (game.tick / 8) % 10,
                    Tile::CopperOre | Tile::IronOre => (game.tick / 20) % 7,
                    _ => 0,
                };
                let key = (tile as u8, 15u8, (i % 16) as u8, bucket);
                let tex_idx = if let Some(idx) = atlas_keys.get(&key) {
                    *idx
                } else {
                    let mut tex: AtlasTile = [((0, 0, 0), 0.0); 256];
                    for vv in 0..16 {
                        for uu in 0..16 {
                            tex[(vv * 16 + uu) as usize] = tile_pixel(
                                tile,
                                uu,
                                vv,
                                (i % 4) as i32,
                                (i / 4) as i32,
                                game.world.seed,
                                game.tick,
                                [true, true, true, true],
                            );
                        }
                    }
                    atlas.push(tex);
                    let idx = atlas.len() - 1;
                    atlas_keys.insert(key, idx);
                    idx
                };
                for dy in 0..24 {
                    for dx in 0..24 {
                        let (tc, ta) =
                            atlas[tex_idx][((dy * 16 / 24) * 16 + dx * 16 / 24) as usize];
                        if ta > 0.0 {
                            let px = (x + 8.0) as i32 + dx;
                            let py = (y + 6.0) as i32 + dy;
                            if ta >= 0.99 {
                                cv.put(px, py, tc);
                            } else {
                                cv.blend(px, py, tc, ta);
                            }
                        }
                    }
                }
                // Count with dark shadow, bottom-right of slot.
                let digits = format!("{count}").len() as f32;
                let nx = x + slot - 4.0 - digits * 8.0;
                draw_number(
                    &mut cv,
                    nx + 1.2,
                    y + slot - 12.0 + 1.2,
                    count,
                    2.0,
                    (10, 10, 16),
                );
                draw_number(&mut cv, nx, y + slot - 12.0, count, 2.0, (255, 255, 255));
            }
            // Slot number, top-left tiny.
            draw_number(
                &mut cv,
                x + 4.0,
                y + 4.0,
                ((i + 1) % 10) as u32,
                1.4,
                (190, 205, 230),
            );
        }
        // Hearts: 10 hearts, 20 hp each at 200 max scale.
        let hearts = 10;
        let per = game.max_hp as f32 / hearts as f32;
        for i in 0..hearts {
            let fill = ((game.hp as f32 - i as f32 * per) / per).clamp(0.0, 1.0);
            let hx = view_w as f32 * 16.0 - 16.0 - (hearts - i) as f32 * 28.0;
            let hy = 14.0;
            for (row, line) in HEART.iter().enumerate() {
                for (col, ch) in line.chars().enumerate() {
                    if ch != 'X' {
                        continue;
                    }
                    let frac = col as f32 / 7.0;
                    let c = if fill > frac + 0.08 {
                        if row < 2 && col < 3 {
                            (255, 130, 140)
                        } else {
                            (232, 48, 64)
                        }
                    } else {
                        (74, 44, 58)
                    };
                    cv.vrect(
                        hx + col as f32 * 3.0 - 1.0,
                        hy + row as f32 * 3.0 - 1.0,
                        4.0,
                        4.0,
                        (30, 16, 24),
                    );
                    cv.vrect(hx + col as f32 * 3.0, hy + row as f32 * 3.0, 3.0, 3.0, c);
                }
            }
        }
    }

    // --- Crafting menu overlay (Tab): recipes, have/need, blockers ---
    // Compact layout (issue #18): result icon + name, ingredient icons
    // with have/need counts, bench check/X. Panel is ~34% of frame
    // width; columns are fixed so rows line up.
    if game.craft_menu_open {
        let px = CRAFT_PANEL_X;
        let py = CRAFT_PANEL_Y;
        let pw = CRAFT_PANEL_W;
        let row_h = CRAFT_ROW_H;
        let ph = craft_panel_h();
        // Drop shadow, then panel, then border (gold top edge).
        cv.vblend(px + 6.0, py + 6.0, pw, ph, (0, 0, 0), 0.45);
        cv.vblend(px, py, pw, ph, (16, 22, 38), 0.92);
        cv.vrect(px, py, pw, 2.4, (255, 214, 80));
        cv.vrect(px, py + ph - 2.4, pw, 2.4, (140, 160, 195));
        cv.vrect(px, py, 2.4, ph, (140, 160, 195));
        cv.vrect(px + pw - 2.4, py, 2.4, ph, (140, 160, 195));
        draw_text(
            &mut cv,
            px + 12.0,
            py + 12.0,
            "CRAFTING",
            2.0,
            (255, 214, 80),
        );
        draw_text(
            &mut cv,
            px + pw - 12.0 - 11.0 * 8.0,
            py + 12.0,
            "UP/DN ENTER",
            2.0,
            (160, 170, 195),
        );
        for (i, recipe) in RECIPES.iter().enumerate() {
            let Some(status) = game.recipe_status(i) else {
                continue;
            };
            let y = py + CRAFT_HEADER_H + i as f32 * row_h;
            if game.craft_hover == Some(i) {
                cv.vblend(
                    px + 5.0,
                    y - 6.0,
                    pw - 10.0,
                    row_h - 3.0,
                    (84, 100, 140),
                    0.65,
                );
                cv.vrect(px + 5.0, y - 6.0, pw - 10.0, 1.6, (200, 214, 240));
            } else if status.craftable {
                cv.vblend(
                    px + 5.0,
                    y - 6.0,
                    pw - 10.0,
                    row_h - 3.0,
                    (34, 64, 44),
                    0.55,
                );
            }
            // Keyboard selection: gold outline + left bar, drawn over
            // hover/craftable fills so it reads as a different state
            // from the blue mouse hover.
            if game.craft_selected == i {
                let gold = (255, 214, 80);
                cv.vrect(px + 5.0, y - 6.0, pw - 10.0, 2.0, gold);
                cv.vrect(px + 5.0, y + row_h - 11.0, pw - 10.0, 2.0, gold);
                cv.vrect(px + 5.0, y - 6.0, 4.0, row_h - 3.0, gold);
                cv.vrect(px + pw - 7.0, y - 6.0, 2.0, row_h - 3.0, gold);
            }
            let name_color = if status.tool_owned {
                (120, 128, 150)
            } else if status.craftable {
                (255, 255, 255)
            } else {
                (190, 198, 214)
            };
            draw_text(
                &mut cv,
                px + 12.0,
                y,
                &format!("{}", i + 1),
                2.0,
                (255, 214, 80),
            );
            // Result icon: output tile texture, or pickaxe for tools.
            match (recipe.output, recipe.tool) {
                (Some((tile, _)), _) => draw_tile_icon(
                    &mut cv,
                    px + 28.0,
                    y - 4.0,
                    tile,
                    game.world.seed,
                    game.tick,
                ),
                (None, Some(tier)) => draw_pick_icon(&mut cv, px + 28.0, y - 4.0, tier),
                (None, None) => {}
            }
            let out = match recipe.output {
                Some((_, n)) if n > 1 => format!("{} X{}", recipe.name, n),
                _ => recipe.name.to_string(),
            };
            draw_text(&mut cv, px + 52.0, y, &out, 2.0, name_color);
            // Ingredient icons + have/need, fixed column.
            let mut x = px + 168.0;
            for (tile, have, need) in &status.ingredients {
                draw_tile_icon(&mut cv, x, y - 4.0, *tile, game.world.seed, game.tick);
                let ok = have >= need;
                draw_text(
                    &mut cv,
                    x + 20.0,
                    y,
                    &format!("{have}/{need}"),
                    2.0,
                    if ok { (120, 230, 150) } else { (244, 110, 110) },
                );
                x += 50.0;
            }
            if status.tool_owned {
                draw_text(&mut cv, px + 282.0, y, "OWNED", 2.0, (120, 128, 150));
            } else if recipe.needs_workbench {
                draw_bench_mark(&mut cv, px + 282.0, y - 1.0, !status.missing_workbench);
                draw_text(
                    &mut cv,
                    px + 298.0,
                    y,
                    "BENCH",
                    2.0,
                    if status.missing_workbench {
                        (244, 110, 110)
                    } else {
                        (120, 230, 150)
                    },
                );
            }
        }
    }

    // --- Minimap: 160x96 tiles around the player, 1px per tile ---
    {
        let (pcx, pcy) = game.player.center();
        let mw = 160i32;
        let mh = 96i32;
        let mx0 = view_w as i32 * 16 - mw - 12;
        let my0 = 44;
        cv.vblend(
            mx0 as f32 - 3.0,
            my0 as f32 - 3.0,
            (mw + 6) as f32,
            (mh + 6) as f32,
            (16, 22, 38),
            0.78,
        );
        for dy in 0..mh {
            for dx in 0..mw {
                let wx = pcx as i32 - mw / 2 + dx;
                let wy = pcy as i32 - mh / 2 + dy;
                if wx < 0
                    || wy < 0
                    || wx as usize >= game.world.width
                    || wy as usize >= game.world.height
                {
                    continue;
                }
                let wi = wy as usize * game.world.width + wx as usize;
                if game.world.light[wi] <= 2 && wy > game.world.surface[wx as usize] {
                    continue; // underground minimap shows lit area only
                }
                let tile = game.world.tiles[wi];
                let c = if tile == Tile::Air {
                    if game.world.water[wi] > 0 {
                        (52, 120, 205)
                    } else if game.world.walls[wi] != Wall::None {
                        (58, 50, 46)
                    } else {
                        continue;
                    }
                } else {
                    tile.color()
                };
                cv.put(mx0 + dx, my0 + dy, shade(c, 0.85));
            }
        }
        for e in &game.enemies {
            let (ex, ey) = e.body.center();
            let dx = (ex - pcx) as i32 + mw / 2;
            let dy = (ey - pcy) as i32 + mh / 2;
            if dx >= 0 && dx < mw && dy >= 0 && dy < mh {
                cv.vrect(
                    (mx0 + dx) as f32 - 1.0,
                    (my0 + dy) as f32 - 1.0,
                    3.0,
                    3.0,
                    (240, 70, 70),
                );
            }
        }
        cv.vrect(
            (mx0 + mw / 2) as f32 - 1.5,
            (my0 + mh / 2) as f32 - 1.5,
            4.0,
            4.0,
            (255, 255, 255),
        );
    }

    // --- Nearest upscale from virtual resolution to output size ---
    if px_per_tile == 16 {
        return cv.buf;
    }
    let out_w = view_w * px_per_tile;
    let out_h = view_h * px_per_tile;
    let mut out = vec![0u8; out_w * out_h * 3];
    let mut prev_vy = usize::MAX;
    for oy in 0..out_h {
        let vy = oy * vh as usize / out_h;
        let dst_row = oy * out_w * 3;
        if vy == prev_vy {
            // Duplicate output row: memcpy the previous one.
            let (done, rest) = out.split_at_mut(dst_row);
            rest[..out_w * 3].copy_from_slice(&done[dst_row - out_w * 3..]);
            continue;
        }
        prev_vy = vy;
        let src = &cv.buf[vy * vw as usize * 3..(vy + 1) * vw as usize * 3];
        let dst = &mut out[dst_row..dst_row + out_w * 3];
        if out_w * 4 == vw as usize * 5 {
            // 16px -> 20px per tile: each 4 virtual px become 5 output px
            // with the first duplicated (nearest mapping).
            for (s4, d5) in src.chunks_exact(12).zip(dst.chunks_exact_mut(15)) {
                d5[0..3].copy_from_slice(&s4[0..3]);
                d5[3..6].copy_from_slice(&s4[0..3]);
                d5[6..9].copy_from_slice(&s4[3..6]);
                d5[9..12].copy_from_slice(&s4[6..9]);
                d5[12..15].copy_from_slice(&s4[9..12]);
            }
        } else {
            for (ox, d) in dst.chunks_exact_mut(3).enumerate() {
                let vx = ox * vw as usize / out_w;
                d.copy_from_slice(&src[vx * 3..vx * 3 + 3]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worldgen_is_deterministic() {
        let a = World::generate(42, 400, 200);
        let b = World::generate(42, 400, 200);
        assert_eq!(a.tiles, b.tiles);
        let c = World::generate(43, 400, 200);
        assert_ne!(a.tiles, c.tiles);
    }
    #[test]
    fn pinned_worldgen_and_lighting_checksum() {
        // Pinned exact values (closes #16): worldgen + initial light
        // for the default-size world on a fixed seed, plus the same
        // world after a full relight at a different sky level, so a
        // lighting-only change is caught too. If a change here is
        // intentional, update these numbers in the same change and
        // say why in the changelog; do not just make CI green.
        let mut w = World::generate(7, 2400, 600);
        assert_eq!(
            w.checksum(),
            5_971_547_061_282_866_151,
            "generated checksum"
        );
        w.recompute_light(9);
        assert_eq!(w.checksum(), 937_517_181_399_992_344, "relit checksum");
        // A single-cell change must move the checksum (guards against
        // a future checksum that samples instead of covering).
        let before = w.checksum();
        let (sx, sy) = w.spawn();
        w.set(sx as i32, sy as i32 - 1, Tile::Torch);
        assert_ne!(w.checksum(), before);
    }
    #[test]
    fn world_has_surface_caves_and_ores() {
        let w = World::generate(7, 800, 300);
        let count = |t: Tile| w.tiles.iter().filter(|x| **x == t).count();
        assert!(count(Tile::Grass) > 200);
        assert!(count(Tile::Stone) > 5000);
        assert!(count(Tile::CopperOre) > 20);
        assert!(count(Tile::IronOre) > 5);
        assert!(count(Tile::Wood) > 20);
        // Underground air (caves) exists well below the surface.
        let cave_air = (0..w.width)
            .map(|x| {
                let sy = w.surface[x] as usize;
                (sy + 20..w.height)
                    .filter(|y| w.tiles[y * w.width + x] == Tile::Air)
                    .count()
            })
            .sum::<usize>();
        assert!(cave_air > 500, "cave air {cave_air}");
    }
    #[test]
    fn save_load_roundtrip() {
        let w = World::generate(99, 300, 160);
        let bytes = w.save();
        let loaded = World::load(&bytes).expect("load");
        assert_eq!(loaded.tiles, w.tiles);
        assert_eq!(loaded.water, w.water);
        assert_eq!(loaded.seed, 99);
    }
    #[test]
    fn lighting_floods_from_torch_and_sky() {
        let mut w = World::generate(5, 200, 120);
        // Carve a sealed room deep underground, put a torch in it.
        for y in 80..90 {
            for x in 90..110 {
                w.set(x, y, Tile::Air);
            }
        }
        w.set(100, 85, Tile::Torch);
        w.recompute_light(15);
        let at = |x: i32, y: i32| w.light[y as usize * w.width + x as usize];
        assert!(at(100, 85) >= 14);
        assert!(at(104, 85) >= 9, "light should spill, got {}", at(104, 85));
        assert!(at(100, 5) >= 14, "sky light at top");
    }
    #[test]
    fn water_flows_down_and_levels() {
        let mut w = World::generate(5, 120, 80);
        for y in 40..60 {
            for x in 40..80 {
                w.set(x, y, Tile::Air);
                w.water[y as usize * w.width + x as usize] = 0;
            }
        }
        for x in 40..80 {
            w.set(x, 60, Tile::Stone);
        }
        w.water[41 * w.width + 60] = 8;
        for _ in 0..200 {
            w.step_water();
        }
        let total: u32 = w.water.iter().map(|v| *v as u32).sum();
        assert_eq!(total, 8, "water conserved");
        let bottom: u32 = (40..80).map(|x| w.water[59 * w.width + x] as u32).sum();
        assert_eq!(bottom, 8, "all water settled on the floor, spread level");
    }
    #[test]
    fn player_falls_and_lands() {
        let mut g = Game::new(11, 400, 200);
        for _ in 0..240 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        assert!(g.player.on_ground, "player should land");
        assert!(g.hp > 0);
    }
    #[test]
    fn dig_and_place_roundtrip() {
        let mut g = Game::new(11, 400, 200);
        for _ in 0..120 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        let (px, py) = g.player.center();
        // Find a diggable tile below the player.
        let tx = px as i32;
        let mut ty = py as i32 + 1;
        while !g.world.solid_at(tx, ty) {
            ty += 1;
        }
        let before = g.inventory.count(Tile::Dirt);
        for _ in 0..120 {
            g.step(
                Input {
                    dig: Some((tx, ty)),
                    ..Default::default()
                },
                1.0 / 60.0,
            );
            if g.world.get(tx, ty) == Tile::Air {
                break;
            }
        }
        assert_eq!(g.world.get(tx, ty), Tile::Air, "tile dug");
        for _ in 0..60 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        assert!(
            g.inventory.count(Tile::Dirt) >= before,
            "drop collected or pending"
        );
        // Place a torch from slot 0.
        g.inventory.selected = 0;
        let torches = g.inventory.count(Tile::Torch);
        let (px2, py2) = g.player.center();
        let (tx, ty) = (px2 as i32 + 2, py2 as i32);
        g.world.set(tx, ty, Tile::Air);
        g.step(
            Input {
                place: Some((tx, ty)),
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(g.world.get(tx, ty), Tile::Torch);
        assert_eq!(g.inventory.count(Tile::Torch), torches - 1);
    }
    #[test]
    fn combat_kills_enemy() {
        let mut g = Game::new(11, 400, 200);
        for _ in 0..120 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        let (px, py) = g.player.center();
        g.enemies
            .push(Enemy::new(EnemyKind::Mireling, px + 1.5, py - 0.5));
        for _ in 0..300 {
            let target = g.enemies.first().map(|e| e.body.center());
            g.step(
                Input {
                    attack: target,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
            if g.enemies.is_empty() {
                break;
            }
        }
        assert!(g.enemies.is_empty(), "enemy should die to repeated attacks");
    }
    #[test]
    fn day_cycle_sky_light_varies() {
        let mut g = Game::new(3, 200, 120);
        g.tick = DAY_TICKS / 2; // noon
        assert!(g.sky_light() >= 14);
        g.tick = DAY_TICKS + (DAY_LENGTH_TICKS - DAY_TICKS) / 2; // midnight
        assert!(g.sky_light() <= 2);
        g.tick = 0; // dawn
        assert!(g.sky_light() <= 3);
    }
    #[test]
    fn render_produces_frame() {
        let g = Game::new(21, 400, 200);
        let (px, py) = g.player.center();
        let buf = render_rgb(&g, px - 30.0, py - 18.0, 60, 36, 8);
        assert_eq!(buf.len(), 60 * 8 * 36 * 8 * 3);
        assert!(buf.iter().any(|b| *b > 0));
    }

    #[test]
    fn back_wall_place_dig_and_save_roundtrip() {
        let mut g = Game::new(11, 400, 200);
        for _ in 0..120 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        // Underground is auto-walled by worldgen.
        let (px, py) = g.player.center();
        let deep_y = g.world.surface[px as usize] + 30;
        assert_ne!(g.world.get_wall(px as i32, deep_y), Wall::None);
        // Place a plank wall from the hotbar (slot 2 = planks).
        g.inventory.selected = 2;
        let planks = g.inventory.count(Tile::Planks);
        let (tx, ty) = (px as i32 + 2, py as i32);
        g.world.set(tx, ty, Tile::Air);
        g.world.set_wall(tx, ty, Wall::None);
        g.step(
            Input {
                place_wall: Some((tx, ty)),
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(g.world.get_wall(tx, ty), Wall::Planks);
        assert_eq!(g.inventory.count(Tile::Planks), planks - 1);
        // Save/load preserves walls (UNDM2).
        let loaded = World::load(&g.world.save()).expect("load v2");
        assert_eq!(loaded.walls, g.world.walls);
        // Digging empty space knocks the wall out and drops it.
        g.step(
            Input {
                dig: Some((tx, ty)),
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(g.world.get_wall(tx, ty), Wall::None);
    }
    #[test]
    fn unlit_cave_renders_near_black() {
        let mut g = Game::new(21, 400, 200);
        g.tick = DAY_TICKS / 2;
        // Sealed unlit chamber deep underground, no torches.
        for y in 130..142 {
            for x in 190..212 {
                g.world.set(x, y, Tile::Air);
            }
        }
        g.player.x = 200.0;
        g.player.y = 138.0;
        g.world.recompute_light(g.sky_light());
        let buf = render_rgb(&g, 200.0 - 32.0, 138.0 - 18.0, 64, 36, 16);
        // Center pixel is chamber wall/void far from any light source.
        let o = ((18 * 64 * 16) + 32 * 16) * 3;
        assert!(
            buf[o] < 24 && buf[o + 1] < 24 && buf[o + 2] < 34,
            "unlit cave pixel too bright: {:?}",
            &buf[o..o + 3]
        );
    }
    #[test]
    fn inventory_stacks_and_takes() {
        let mut inv = Inventory::new();
        let before = inv.count(Tile::Stone);
        inv.add(Tile::Stone, 50);
        assert_eq!(inv.count(Tile::Stone), before + 50);
        inv.selected = inv
            .slots
            .iter()
            .position(|s| matches!(s, Some((Tile::Stone, _))))
            .unwrap();
        assert_eq!(inv.take_selected(), Some(Tile::Stone));
        assert_eq!(inv.count(Tile::Stone), before + 49);
    }
    fn flat_game() -> Game {
        let mut g = Game::new(11, 300, 160);
        for y in 0..160usize {
            for x in 0..300usize {
                g.world.set(
                    x as i32,
                    y as i32,
                    if y >= 100 { Tile::Dirt } else { Tile::Air },
                );
                let i = y * 300 + x;
                g.world.water[i] = 0;
            }
        }
        g.player = Body::new(50.0, 98.2, 0.8, 1.8);
        g.enemies.clear();
        g.drops.clear();
        for _ in 0..30 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        g
    }
    #[test]
    fn jump_reaches_about_six_tiles_and_run_speed() {
        let mut g = flat_game();
        let start_y = g.player.y;
        let mut min_y = start_y;
        for i in 0..90 {
            g.step(
                Input {
                    jump: i < 40,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
            min_y = min_y.min(g.player.y);
        }
        let height = start_y - min_y;
        assert!(height > 5.0 && height < 6.6, "jump height {height}");
        // Run: accelerates to ~11 tiles/s, friction stops without snap.
        let mut g = flat_game();
        for _ in 0..60 {
            g.step(
                Input {
                    right: true,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        assert!(g.player.vx > 10.0, "run vx {}", g.player.vx);
        let vx_before = g.player.vx;
        g.step(Input::default(), 1.0 / 60.0);
        assert!(
            g.player.vx < vx_before && g.player.vx > 5.0,
            "friction, not snap: {}",
            g.player.vx
        );
        for _ in 0..60 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        assert!(g.player.vx.abs() < 0.1);
    }
    #[test]
    fn variable_jump_and_buffer() {
        let mut g = flat_game();
        let start_y = g.player.y;
        let mut min_y = start_y;
        for i in 0..90 {
            g.step(
                Input {
                    jump: i == 0,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
            min_y = min_y.min(g.player.y);
        }
        assert!(
            start_y - min_y < 3.5,
            "tap jump should be short: {}",
            start_y - min_y
        );
    }
    #[test]
    fn auto_step_up_one_tile_but_not_two() {
        let mut g = flat_game();
        g.world.set(60, 99, Tile::Stone);
        for _ in 0..180 {
            g.step(
                Input {
                    right: true,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        assert!(g.player.x > 61.0, "stepped over 1 tile, x={}", g.player.x);
        let mut g = flat_game();
        g.world.set(60, 99, Tile::Stone);
        g.world.set(60, 98, Tile::Stone);
        for _ in 0..180 {
            g.step(
                Input {
                    right: true,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        assert!(g.player.x < 60.0, "2-tile wall blocks, x={}", g.player.x);
    }
    #[test]
    fn no_tunneling_at_speed() {
        let mut g = flat_game();
        for y in 90..100 {
            g.world.set(70, y, Tile::Stone);
        }
        g.player.x = 65.0;
        g.player.vx = 60.0;
        g.player.step(&g.world, 1.0 / 20.0);
        assert!(g.player.x + g.player.w <= 70.01, "tunneled: {}", g.player.x);
    }
    #[test]
    fn knockback_survives_input() {
        let mut g = flat_game();
        g.enemies.push(Enemy::new(
            EnemyKind::Brambleboar,
            g.player.x + 0.5,
            g.player.y + 0.5,
        ));
        g.step(
            Input {
                right: true,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert!(g.hp < 100, "contact damage");
        assert!(
            g.player.vx < -3.0,
            "knockback not overwritten: {}",
            g.player.vx
        );
        let hp = g.hp;
        for _ in 0..20 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        assert_eq!(g.hp, hp, "i-frames prevent instant re-hit");
    }
    #[test]
    fn swim_and_breath() {
        let mut g = flat_game();
        for y in 90..100usize {
            for x in 45..60usize {
                let i = y * 300 + x;
                g.world.water[i] = 8;
            }
        }
        g.player.y = 95.0;
        g.player.vy = 0.0;
        for _ in 0..60 {
            g.step(
                Input {
                    jump: true,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        assert!(g.player.y < 93.0, "swims up: {}", g.player.y);
        assert!(g.breath < BREATH_SECONDS, "breath drains underwater");
    }
    #[test]
    fn mining_reach_and_swing_rate() {
        let mut g = flat_game();
        // 7 tiles away: out of reach, never dug.
        g.world.set(57, 99, Tile::Dirt);
        for _ in 0..180 {
            g.step(
                Input {
                    dig: Some((57, 99)),
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        assert_eq!(g.world.get(57, 99), Tile::Dirt);
        // Adjacent dirt: dug within ~0.5s, swing count sane.
        let swings = g.swing_count;
        for _ in 0..60 {
            g.step(
                Input {
                    dig: Some((51, 100)),
                    ..Default::default()
                },
                1.0 / 60.0,
            );
            if g.world.get(51, 100) == Tile::Air {
                break;
            }
        }
        assert_eq!(g.world.get(51, 100), Tile::Air);
        assert!(g.swing_count - swings <= 4);
    }
    #[test]
    fn placing_needs_adjacency_and_rate_limit() {
        let mut g = flat_game();
        g.inventory.selected = 1; // dirt
        let before = g.inventory.count(Tile::Dirt);
        g.step(
            Input {
                place: Some((53, 95)),
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(g.world.get(53, 95), Tile::Air, "no floating blocks");
        for _ in 0..10 {
            g.step(
                Input {
                    place: Some((52, 99)),
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        assert_eq!(g.world.get(52, 99), Tile::Dirt);
        assert!(
            before - g.inventory.count(Tile::Dirt) <= 2,
            "place rate limited"
        );
    }
    #[test]
    fn inventory_overflow_and_full_pickup() {
        let mut inv = Inventory {
            slots: vec![None; 10],
            selected: 0,
        };
        assert_eq!(inv.add(Tile::Stone, 2500), 0);
        assert!(inv.slots.iter().flatten().all(|(_, c)| *c <= 999));
        assert_eq!(inv.count(Tile::Stone), 2500);
        // Full inventory: drop stays in world, not deleted.
        let mut g = flat_game();
        for slot in g.inventory.slots.iter_mut() {
            *slot = Some((Tile::Stone, 999));
        }
        let (px, py) = g.player.center();
        g.drops.push(Drop {
            tile: Tile::Dirt,
            body: Body::new(px - 0.25, py - 0.25, 0.5, 0.5),
            count: 3,
        });
        for _ in 0..30 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        assert_eq!(g.drops.iter().map(|d| d.count).sum::<u32>(), 3);
    }
    #[test]
    fn full_game_save_roundtrip() {
        let mut g = flat_game();
        g.hp = 37;
        g.tick = 12345;
        g.inventory.add(Tile::IronOre, 42);
        let bytes = g.save();
        let loaded = Game::load(&bytes).expect("load game");
        assert_eq!(loaded.hp, 37);
        assert_eq!(loaded.tick, 12345);
        assert_eq!(loaded.inventory.count(Tile::IronOre), 42);
        assert!((loaded.player.x - g.player.x).abs() < 0.01);
        assert!(Game::load(b"garbage").is_none());
        assert!(World::load(&[0u8; 100]).is_none());
    }
    #[test]
    fn fall_damage_only_long_falls() {
        let mut g = flat_game();
        g.player.y = 90.0;
        g.player.vy = 0.0; // 8 tile fall: safe
        for _ in 0..180 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        assert_eq!(g.hp, 100);
        g.player.y = 55.0;
        g.player.vy = 0.0; // 43 tile fall: hurts
        for _ in 0..300 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        assert!(g.hp < 100, "long fall hurts: {}", g.hp);
    }
    #[test]
    fn sand_falls_when_unsupported() {
        let mut g = flat_game();
        g.world.set(55, 95, Tile::Sand);
        for _ in 0..120 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        assert_eq!(g.world.get(55, 99), Tile::Sand);
        assert_eq!(g.world.get(55, 95), Tile::Air);
    }

    #[test]
    fn audit_regressions() {
        // Reach: straight-line 5 tiles works, 6 does not.
        let mut g = flat_game();
        g.world.set(55, 99, Tile::Dirt);
        for _ in 0..60 {
            g.step(
                Input {
                    dig: Some((55, 99)),
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        assert_eq!(g.world.get(55, 99), Tile::Air, "5-tile reach");
        // Swing rate: switching targets does not reset the swing timer,
        // so dirt cannot break faster than one per SWING_TIME.
        let mut g = flat_game();
        let mut broken = 0;
        for i in 0..60 {
            let tx = 52 + (i % 3);
            if g.world.get(tx, 99) == Tile::Air {
                g.world.set(tx, 99, Tile::Dirt);
            }
            g.step(
                Input {
                    dig: Some((tx, 99)),
                    ..Default::default()
                },
                1.0 / 60.0,
            );
            if g.world.get(tx, 99) == Tile::Air {
                broken += 1;
            }
        }
        assert!(broken <= 6, "dirt broken in 1s: {broken}");
        // Torch places at the player's feet (non-solid overlap allowed).
        let mut g = flat_game();
        g.inventory.slots[0] = Some((Tile::Torch, 5));
        g.inventory.selected = 0;
        g.step(
            Input {
                place: Some((50, 99)),
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(g.world.get(50, 99), Tile::Torch);
        // Attack aim is a direction: far click still swings.
        let mut g = flat_game();
        g.enemies.push(Enemy::new(EnemyKind::Mireling, 52.0, 99.0));
        let hp0 = g.enemies[0].hp;
        g.step(
            Input {
                attack: Some((90.0, 99.0)),
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert!(g.enemies[0].hp < hp0, "far-aim attack hits");
        // Sand resting on a torch does not delete it.
        let mut g = flat_game();
        g.world.set(55, 99, Tile::Torch);
        g.world.set(55, 98, Tile::Sand);
        for _ in 0..60 {
            g.step(Input::default(), 1.0 / 60.0);
        }
        assert_eq!(g.world.get(55, 99), Tile::Torch);
        assert_eq!(g.world.get(55, 98), Tile::Sand);
        // Trees are walk-through, not walls.
        let mut g = flat_game();
        for dy in 0..5 {
            g.world.set(60, 99 - dy, Tile::Wood);
        }
        for _ in 0..240 {
            g.step(
                Input {
                    right: true,
                    ..Default::default()
                },
                1.0 / 60.0,
            );
        }
        assert!(g.player.x > 62.0, "walked through trunk: {}", g.player.x);
        // Wall cannot be placed inside a solid tile.
        let mut g = flat_game();
        g.inventory.slots[0] = Some((Tile::Planks, 5));
        g.inventory.selected = 0;
        g.world.set_wall(52, 100, Wall::None);
        g.step(
            Input {
                place_wall: Some((52, 100)),
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert_eq!(g.world.get_wall(52, 100), Wall::None);
        // Inventory is 50 slots.
        assert_eq!(Inventory::new().slots.len(), 50);
    }
    #[test]
    fn regional_light_matches_full_near_player() {
        let mut g = Game::new(42, 1200, 400);
        g.tick = DAY_TICKS / 2;
        g.world.recompute_light(g.sky_light());
        let full = g.world.light.clone();
        let (px, py) = g.player.center();
        g.world
            .recompute_light_region(g.sky_light(), px as i32, py as i32, 110, 75);
        let mut diff = 0;
        for dy in -30..30 {
            for dx in -50..50 {
                let i = g.world.idx(px as i32 + dx, py as i32 + dy).unwrap();
                if (full[i] as i32 - g.world.light[i] as i32).abs() > 1 {
                    diff += 1;
                }
            }
        }
        assert!(diff < 50, "regional vs full light diffs: {diff}");
    }

    #[test]
    fn crafting_planks_torches_and_workbench() {
        let mut g = Game::new(7, 200, 120);
        g.inventory = Inventory {
            slots: vec![None; 50],
            selected: 0,
        };
        g.inventory.add(Tile::Wood, 3);
        g.inventory.add(Tile::Leaves, 2);
        assert!(g.craft(0), "planks");
        assert_eq!(g.inventory.count(Tile::Wood), 2);
        assert_eq!(g.inventory.count(Tile::Planks), 4);
        assert!(g.craft(1), "torches");
        assert_eq!(g.inventory.count(Tile::Torch), 4);
        assert!(g.craft(2), "workbench");
        assert_eq!(g.inventory.count(Tile::Workbench), 1);
        assert_eq!(g.crafts_made, 3);
    }
    #[test]
    fn crafting_is_all_or_nothing_and_needs_workbench() {
        let mut g = Game::new(7, 200, 120);
        g.inventory = Inventory {
            slots: vec![None; 50],
            selected: 0,
        };
        g.inventory.add(Tile::Stone, 3);
        g.inventory.add(Tile::Planks, 2);
        // No workbench nearby: stone pickaxe refused, nothing consumed.
        assert!(!g.craft(3));
        assert_eq!(g.inventory.count(Tile::Stone), 3);
        assert_eq!(g.pick, PickTier::Starter);
        // Place a workbench next to the player: now it crafts.
        let (px, py) = g.player.center();
        g.world
            .set(px.floor() as i32 + 1, py.floor() as i32, Tile::Workbench);
        assert!(g.near_workbench());
        assert!(g.craft(3));
        assert_eq!(g.pick, PickTier::Stone);
        assert_eq!(g.inventory.count(Tile::Stone), 0);
        // Re-crafting the same tier is refused even with ingredients.
        g.inventory.add(Tile::Stone, 3);
        g.inventory.add(Tile::Planks, 2);
        assert!(!g.craft(3));
        assert_eq!(g.inventory.count(Tile::Stone), 3);
        // Bad index is a no-op.
        assert!(!g.craft(999));
    }
    #[test]
    fn better_pick_digs_faster() {
        // Same stone block, same swings: iron pick breaks it in fewer
        // swings than the starter pick.
        let swings_to_break = |tier: PickTier| {
            let mut g = Game::new(7, 200, 120);
            g.pick = tier;
            let (px, py) = g.player.center();
            let (tx, ty) = (px.floor() as i32 + 2, py.floor() as i32);
            g.world.set(tx, ty, Tile::Stone);
            let mut swings = 0;
            for _ in 0..600 {
                if g.world.get(tx, ty) == Tile::Air {
                    break;
                }
                let before = g.swing_count;
                g.step(
                    Input {
                        dig: Some((tx, ty)),
                        ..Default::default()
                    },
                    1.0 / 60.0,
                );
                if g.swing_count > before {
                    swings += 1;
                }
            }
            assert_eq!(g.world.get(tx, ty), Tile::Air, "never broke");
            swings
        };
        let starter = swings_to_break(PickTier::Starter);
        let stone = swings_to_break(PickTier::Stone);
        let iron = swings_to_break(PickTier::Iron);
        assert!(stone < starter, "stone {stone} !< starter {starter}");
        assert!(iron < stone, "iron {iron} !< stone {stone}");
    }
    #[test]
    fn pick_tier_survives_save_load() {
        let mut g = Game::new(7, 200, 120);
        g.pick = PickTier::Iron;
        let loaded = Game::load(&g.save()).expect("load");
        assert_eq!(loaded.pick, PickTier::Iron);
    }

    #[test]
    fn recipe_status_reports_have_need_and_blockers() {
        let mut g = Game::new(7, 200, 120);
        g.inventory = Inventory {
            slots: vec![None; 50],
            selected: 0,
        };
        g.inventory.add(Tile::Wood, 1);
        // Planks: craftable, ingredient line exact.
        let st = g.recipe_status(0).expect("planks status");
        assert!(st.craftable);
        assert_eq!(st.ingredients, vec![(Tile::Wood, 1, 1)]);
        assert!(!st.missing_workbench && !st.tool_owned);
        // Torches: leaves missing shows have 0 / need 2.
        let st = g.recipe_status(1).expect("torches status");
        assert!(!st.craftable);
        assert_eq!(
            st.ingredients,
            vec![(Tile::Wood, 1, 1), (Tile::Leaves, 0, 2)]
        );
        // Stone pickaxe with ingredients but no bench: bench is the blocker.
        g.inventory.add(Tile::Stone, 3);
        g.inventory.add(Tile::Planks, 2);
        let st = g.recipe_status(3).expect("pick status");
        assert!(!st.craftable && st.missing_workbench && !st.tool_owned);
        let (px, py) = g.player.center();
        g.world
            .set(px.floor() as i32 + 1, py.floor() as i32, Tile::Workbench);
        let st = g.recipe_status(3).expect("pick status at bench");
        assert!(st.craftable && !st.missing_workbench);
        // Owned tier reports tool_owned and stops being craftable.
        g.pick = PickTier::Stone;
        let st = g.recipe_status(3).expect("owned pick status");
        assert!(!st.craftable && st.tool_owned);
        assert!(g.recipe_status(999).is_none());
        // Status never disagrees with can_craft, any recipe, any state.
        for (i, recipe) in RECIPES.iter().enumerate() {
            assert_eq!(g.recipe_status(i).unwrap().craftable, g.can_craft(recipe));
        }
    }
    #[test]
    fn craft_menu_toggles_and_renders_panel() {
        let mut g = Game::new(7, 240, 140);
        g.tick = DAY_TICKS / 4;
        assert!(!g.craft_menu_open);
        g.step(
            Input {
                toggle_craft_menu: true,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert!(g.craft_menu_open);
        let (pcx, pcy) = g.player.center();
        let open = render_rgb(&g, pcx - 32.0, pcy - 20.0, 64, 36, 20);
        g.step(
            Input {
                toggle_craft_menu: true,
                ..Default::default()
            },
            1.0 / 60.0,
        );
        assert!(!g.craft_menu_open);
        let closed = render_rgb(&g, pcx - 32.0, pcy - 20.0, 64, 36, 20);
        assert_ne!(open, closed, "menu panel must change the frame");
        // Panel header gold border at virtual (100, 56) -> output scale
        // 20/16: x=125, y=70. Closed frame must not have it there.
        let idx = (70 * 1280 + 125) * 3;
        assert_eq!(&open[idx..idx + 3], &[255, 214, 80]);
        assert_ne!(&closed[idx..idx + 3], &[255, 214, 80]);
        // Every character the menu can print has a glyph.
        for recipe in RECIPES {
            for ch in recipe.name.chars() {
                assert!(glyph(ch.to_ascii_uppercase()).is_some(), "{ch}");
            }
            for (tile, _) in recipe.inputs {
                for ch in tile.name().chars() {
                    assert!(glyph(ch.to_ascii_uppercase()).is_some(), "{ch}");
                }
            }
        }
    }

    #[test]
    fn craft_row_hit_test_maps_rows_and_click_crafts_only_when_craftable() {
        // Row centers map to their recipe; header/footer/outside miss.
        for i in 0..RECIPES.len() {
            let y = CRAFT_PANEL_Y + CRAFT_HEADER_H + i as f32 * CRAFT_ROW_H + 10.0;
            assert_eq!(craft_row_at(CRAFT_PANEL_X + 40.0, y), Some(i));
            assert!(craft_panel_contains(CRAFT_PANEL_X + 40.0, y));
        }
        assert_eq!(
            craft_row_at(CRAFT_PANEL_X + 40.0, CRAFT_PANEL_Y + 10.0),
            None
        );
        assert_eq!(
            craft_row_at(CRAFT_PANEL_X + 40.0, CRAFT_PANEL_Y + craft_panel_h() - 2.0),
            None
        );
        assert_eq!(
            craft_row_at(CRAFT_PANEL_X - 1.0, CRAFT_PANEL_Y + 60.0),
            None
        );
        assert!(!craft_panel_contains(
            CRAFT_PANEL_X - 1.0,
            CRAFT_PANEL_Y + 60.0
        ));
        // Clicking (craft via the hit row) respects craftability:
        // planks need wood, so an empty inventory crafts nothing.
        let mut g = Game::new(7, 240, 140);
        let row =
            craft_row_at(CRAFT_PANEL_X + 40.0, CRAFT_PANEL_Y + CRAFT_HEADER_H + 10.0).unwrap();
        assert_eq!(row, 0);
        assert!(!g.craft(row));
        assert_eq!(g.crafts_made, 0);
        let planks_before = g.inventory.count(Tile::Planks);
        g.inventory.add(Tile::Wood, 1);
        assert!(g.craft(row));
        assert_eq!(g.crafts_made, 1);
        assert_eq!(g.inventory.count(Tile::Planks), planks_before + 4);
        // Hover state changes the rendered panel.
        g.craft_menu_open = true;
        g.tick = DAY_TICKS / 4;
        let (pcx, pcy) = g.player.center();
        let plain = render_rgb(&g, pcx - 32.0, pcy - 20.0, 64, 36, 20);
        g.craft_hover = Some(1);
        let hovered = render_rgb(&g, pcx - 32.0, pcy - 20.0, 64, 36, 20);
        assert_ne!(plain, hovered, "hover highlight must change the frame");
    }
    #[test]
    fn craft_arrow_selection_wraps_and_enter_crafts_only_when_craftable() {
        let mut g = Game::new(7, 240, 140);
        let dt = 1.0 / 60.0;
        // Navigation and Enter do nothing while the menu is closed.
        g.step(
            Input {
                craft_move: 1,
                craft_confirm: true,
                ..Default::default()
            },
            dt,
        );
        assert_eq!(g.craft_selected, 0);
        assert_eq!(g.crafts_made, 0);
        // Open: selection starts at the top row.
        g.step(
            Input {
                toggle_craft_menu: true,
                ..Default::default()
            },
            dt,
        );
        assert!(g.craft_menu_open);
        assert_eq!(g.craft_selected, 0);
        // Up wraps to the last recipe, down wraps back to the first.
        g.step(
            Input {
                craft_move: -1,
                ..Default::default()
            },
            dt,
        );
        assert_eq!(g.craft_selected, RECIPES.len() - 1);
        g.step(
            Input {
                craft_move: 1,
                ..Default::default()
            },
            dt,
        );
        assert_eq!(g.craft_selected, 0);
        // Enter on planks with no wood crafts nothing.
        g.step(
            Input {
                craft_confirm: true,
                ..Default::default()
            },
            dt,
        );
        assert_eq!(g.crafts_made, 0);
        // With wood, Enter crafts the selected row (planks x4).
        let planks_before = g.inventory.count(Tile::Planks);
        g.inventory.add(Tile::Wood, 1);
        g.step(
            Input {
                craft_confirm: true,
                ..Default::default()
            },
            dt,
        );
        assert_eq!(g.crafts_made, 1);
        assert_eq!(g.inventory.count(Tile::Planks), planks_before + 4);
        // Selection is independent of mouse hover, and the gold
        // selection outline changes the rendered frame.
        g.tick = DAY_TICKS / 4;
        let (pcx, pcy) = g.player.center();
        let at_top = render_rgb(&g, pcx - 32.0, pcy - 20.0, 64, 36, 20);
        g.step(
            Input {
                craft_move: 2,
                ..Default::default()
            },
            dt,
        );
        assert_eq!(g.craft_selected, 2);
        assert_eq!(g.craft_hover, None);
        let moved = render_rgb(&g, pcx - 32.0, pcy - 20.0, 64, 36, 20);
        assert_ne!(at_top, moved, "selection outline must move with the row");
        // Closing resets selection and hover; reopening starts at top.
        g.craft_hover = Some(3);
        g.step(
            Input {
                toggle_craft_menu: true,
                ..Default::default()
            },
            dt,
        );
        assert!(!g.craft_menu_open);
        assert_eq!(g.craft_selected, 0);
        assert_eq!(g.craft_hover, None);
    }
    #[test]
    fn craft_panel_is_compact_with_icons_and_bench_mark() {
        // Issue #18 acceptance: panel <= 35% of the 1024px virtual
        // frame width (64 tiles x 16px), every row has an icon, bench
        // state is a check or an X, not just a colored word.
        let mut g = Game::new(7, 240, 140);
        g.tick = DAY_TICKS / 4;
        g.craft_menu_open = true;
        let (pcx, pcy) = g.player.center();
        let frame = render_rgb(&g, pcx - 32.0, pcy - 20.0, 64, 36, 20);
        // Output scale 20/16 = 1.25 virtual px. Result-icon column for
        // row 0 sits at virtual x 40..56, y header+row-4..+12; it must
        // contain several distinct colors (planks texture), not flat
        // panel fill.
        let mut colors = std::collections::HashSet::new();
        for vy in 96..112 {
            for vx in 42..54 {
                let ox = (vx as f32 * 1.25) as usize;
                let oy = (vy as f32 * 1.25) as usize;
                let idx = (oy * 1280 + ox) * 3;
                colors.insert((frame[idx], frame[idx + 1], frame[idx + 2]));
            }
        }
        assert!(colors.len() >= 4, "result icon looks flat: {colors:?}");
        // Bench mark: no workbench nearby, so a bench recipe row (row
        // 3, stone pickaxe) shows red X pixels at virtual x ~294..306.
        let row3_y = CRAFT_PANEL_Y + CRAFT_HEADER_H + 3.0 * CRAFT_ROW_H;
        let mut red = 0;
        for vy in (row3_y as i32 - 2)..(row3_y as i32 + 12) {
            for vx in 292..308 {
                let ox = (vx as f32 * 1.25) as usize;
                let oy = (vy as f32 * 1.25) as usize;
                let idx = (oy * 1280 + ox) * 3;
                if frame[idx] > 200 && frame[idx + 1] < 140 {
                    red += 1;
                }
            }
        }
        assert!(red > 0, "missing-workbench X not drawn");
        // Place a workbench next to the player: the mark turns green.
        let (px, py) = g.player.center();
        g.world
            .set(px.floor() as i32 + 1, py.floor() as i32, Tile::Workbench);
        let frame = render_rgb(&g, pcx - 32.0, pcy - 20.0, 64, 36, 20);
        let mut green = 0;
        for vy in (row3_y as i32 - 2)..(row3_y as i32 + 12) {
            for vx in 292..308 {
                let ox = (vx as f32 * 1.25) as usize;
                let oy = (vy as f32 * 1.25) as usize;
                let idx = (oy * 1280 + ox) * 3;
                if frame[idx + 1] > 200 && frame[idx] < 170 {
                    green += 1;
                }
            }
        }
        assert!(green > 0, "workbench-in-reach check not drawn");
    }
}
