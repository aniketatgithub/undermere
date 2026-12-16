//! Undermere core: a deterministic, headless 2D dig-and-build sandbox simulation.
//!
//! Everything here is original work. The simulation has no rendering or I/O
//! dependencies so it can be tested, benchmarked, and run on a server exactly
//! as it runs in the client. Given the same seed and the same inputs, every
//! run produces the same world.

#![allow(clippy::manual_is_multiple_of)]

use std::collections::VecDeque;

/// Tiles are addressed in tile units; entities use fractional tile units.
pub const TILE: f32 = 1.0;
pub const GRAVITY: f32 = 38.0;
pub const MAX_FALL: f32 = 22.0;
pub const DAY_LENGTH_TICKS: u64 = 60 * 60 * 8; // 8 minutes at 60 tps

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
            _ => Tile::Air,
        }
    }
    pub fn solid(self) -> bool {
        !matches!(self, Tile::Air | Tile::Torch)
    }
    pub fn hardness(self) -> f32 {
        match self {
            Tile::Air | Tile::Torch => 0.0,
            Tile::Leaves => 0.15,
            Tile::Grass | Tile::Dirt | Tile::Sand => 0.4,
            Tile::Wood | Tile::Planks => 0.8,
            Tile::Stone | Tile::CopperOre => 1.2,
            Tile::IronOre | Tile::Brick | Tile::Glass => 1.6,
            Tile::Deepstone | Tile::Glowcrystal => 2.4,
            Tile::Bedrock => f32::INFINITY,
        }
    }
    pub fn light_emission(self) -> u8 {
        match self {
            Tile::Torch => 14,
            Tile::Glowcrystal => 11,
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
    /// 0 = dry, 1..=8 water level.
    pub water: Vec<u8>,
    pub light: Vec<u8>,
    pub seed: u64,
    pub surface: Vec<i32>,
}

impl World {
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
    pub fn solid_at(&self, x: i32, y: i32) -> bool {
        self.get(x, y).solid()
    }
    pub fn spawn(&self) -> (f32, f32) {
        let x = (self.width / 2) as i32;
        (x as f32 + 0.5, self.surface[x as usize] as f32 - 2.0)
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
                    for dy in trunk - 1..=trunk + 2 {
                        for dx in -2..=2i32 {
                            if dx.abs() == 2 && dy == trunk + 2 {
                                continue;
                            }
                            let i = (sy - dy) as usize * width + (x + dx) as usize;
                            if tiles[i] == Tile::Air {
                                tiles[i] = Tile::Leaves;
                            }
                        }
                    }
                    x += 3;
                }
            }
            x += 1 + rng.below(3) as i32;
        }
        let mut w = World {
            width,
            height,
            tiles,
            water,
            light: vec![0; width * height],
            seed,
            surface,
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

    /// One cellular water step. Water flows down, then sideways, levels out.
    pub fn step_water(&mut self) {
        let (w, h) = (self.width, self.height);
        let mut next = self.water.clone();
        for y in (0..h).rev() {
            for x in 0..w {
                let i = y * w + x;
                let level = self.water[i];
                if level == 0 || self.tiles[i].solid() {
                    continue;
                }
                // Down.
                if y + 1 < h {
                    let below = (y + 1) * w + x;
                    if !self.tiles[below].solid() && next[below] < 8 {
                        let move_amt = level.min(8 - next[below]);
                        next[i] -= move_amt;
                        next[below] += move_amt;
                        continue;
                    }
                }
                // Sideways toward lower level.
                for dx in [-1i32, 1] {
                    let nx = x as i32 + dx;
                    if nx < 0 || nx as usize >= w {
                        continue;
                    }
                    let ni = y * w + nx as usize;
                    if self.tiles[ni].solid() {
                        continue;
                    }
                    if next[i] > next[ni] + 1 {
                        let amt = ((next[i] - next[ni]) / 2).max(1).min(next[i]);
                        next[i] -= amt;
                        next[ni] += amt;
                    }
                }
            }
        }
        self.water = next;
    }

    pub fn save(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32 + self.tiles.len() * 2);
        out.extend_from_slice(b"UNDM1");
        out.extend_from_slice(&self.seed.to_le_bytes());
        out.extend_from_slice(&(self.width as u32).to_le_bytes());
        out.extend_from_slice(&(self.height as u32).to_le_bytes());
        out.extend(self.tiles.iter().map(|t| *t as u8));
        out.extend_from_slice(&self.water);
        out
    }
    pub fn load(bytes: &[u8]) -> Option<World> {
        if bytes.len() < 21 || &bytes[0..5] != b"UNDM1" {
            return None;
        }
        let seed = u64::from_le_bytes(bytes[5..13].try_into().ok()?);
        let width = u32::from_le_bytes(bytes[13..17].try_into().ok()?) as usize;
        let height = u32::from_le_bytes(bytes[17..21].try_into().ok()?) as usize;
        let n = width.checked_mul(height)?;
        if bytes.len() < 21 + n * 2 {
            return None;
        }
        let tiles: Vec<Tile> = bytes[21..21 + n]
            .iter()
            .map(|b| Tile::from_u8(*b))
            .collect();
        let water = bytes[21 + n..21 + 2 * n].to_vec();
        let mut surface = vec![height as i32 - 1; width];
        for x in 0..width {
            for y in 0..height {
                if tiles[y * width + x].solid() {
                    surface[x] = y as i32;
                    break;
                }
            }
        }
        let mut w = World {
            width,
            height,
            tiles,
            water,
            light: vec![0; n],
            seed,
            surface,
        };
        w.recompute_light(15);
        Some(w)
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
    pub fn step(&mut self, world: &World, dt: f32) {
        self.vy = (self.vy + GRAVITY * dt).min(MAX_FALL);
        // X axis
        self.x += self.vx * dt;
        if self.collides(world) {
            if self.vx > 0.0 {
                self.x = (self.x + self.w).floor() - self.w - 0.001;
            } else if self.vx < 0.0 {
                self.x = self.x.floor() + 1.001;
            }
            self.vx = 0.0;
        }
        // Y axis
        self.y += self.vy * dt;
        self.on_ground = false;
        if self.collides(world) {
            if self.vy > 0.0 {
                self.y = (self.y + self.h).floor() - self.h - 0.001;
                self.on_ground = true;
            } else if self.vy < 0.0 {
                self.y = self.y.floor() + 1.001;
            }
            self.vy = 0.0;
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
}

#[derive(Clone, Debug)]
pub struct Inventory {
    pub slots: Vec<Option<(Tile, u32)>>,
    pub selected: usize,
}
impl Inventory {
    pub fn new() -> Inventory {
        let mut inv = Inventory {
            slots: vec![None; 10],
            selected: 0,
        };
        inv.add(Tile::Torch, 12);
        inv.add(Tile::Dirt, 30);
        inv.add(Tile::Planks, 20);
        inv
    }
    pub fn add(&mut self, tile: Tile, count: u32) -> u32 {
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
            if slot.is_none() {
                *slot = Some((tile, left));
                return 0;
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

#[derive(Clone, Copy, Default, Debug)]
pub struct Input {
    pub left: bool,
    pub right: bool,
    pub jump: bool,
    /// Tile coordinate to dig this tick.
    pub dig: Option<(i32, i32)>,
    /// Tile coordinate to place the selected block.
    pub place: Option<(i32, i32)>,
    /// Attack toward this world position.
    pub attack: Option<(f32, f32)>,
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
        }
    }
    /// 0.0 = midnight, 0.5 = noon.
    pub fn time_of_day(&self) -> f32 {
        (self.tick % DAY_LENGTH_TICKS) as f32 / DAY_LENGTH_TICKS as f32
    }
    pub fn sky_light(&self) -> u8 {
        let t = self.time_of_day();
        let sun = ((t - 0.25) * std::f32::consts::TAU).sin(); // peaks at noon
        (4.0 + (sun.max(0.0) * 11.0)) as u8
    }

    pub fn step(&mut self, input: Input, dt: f32) {
        self.tick += 1;
        // Player movement.
        let speed = 7.5;
        self.player.vx = if input.left {
            -speed
        } else if input.right {
            speed
        } else {
            0.0
        };
        if self.player.on_ground {
            self.coyote = 0.1;
        } else {
            self.coyote -= dt;
        }
        if input.jump && self.coyote > 0.0 {
            self.player.vy = -14.5;
            self.coyote = 0.0;
        }
        self.player.step(&self.world, dt);
        self.player.x = self.player.x.clamp(1.0, self.world.width as f32 - 2.0);

        // Digging with hardness.
        match input.dig {
            Some((tx, ty)) if self.in_reach(tx, ty) => {
                let tile = self.world.get(tx, ty);
                if tile != Tile::Air && tile.hardness().is_finite() {
                    if self.dig_target != Some((tx, ty)) {
                        self.dig_target = Some((tx, ty));
                        self.dig_progress = 0.0;
                    }
                    self.dig_progress += dt * 2.2; // pickaxe power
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
                            });
                        }
                        self.dig_progress = 0.0;
                        self.dig_target = None;
                        self.world.recompute_light(self.sky_light());
                    }
                }
            }
            _ => {
                self.dig_target = None;
                self.dig_progress = 0.0;
            }
        }
        // Placing.
        if let Some((tx, ty)) = input.place {
            if self.in_reach(tx, ty)
                && self.world.get(tx, ty) == Tile::Air
                && !self.tile_overlaps_player(tx, ty)
            {
                if let Some(tile) = self.inventory.take_selected() {
                    self.world.set(tx, ty, tile);
                    self.world.recompute_light(self.sky_light());
                }
            }
        }
        // Combat.
        self.attack_cooldown -= dt;
        if let Some((ax, ay)) = input.attack {
            if self.attack_cooldown <= 0.0 {
                self.attack_cooldown = 0.35;
                let (px, py) = self.player.center();
                if (ax - px).hypot(ay - py) < 3.2 {
                    for e in self.enemies.iter_mut() {
                        let (ex, ey) = e.body.center();
                        if (ex - ax).hypot(ey - ay) < 1.4 {
                            e.hp -= 14;
                            e.body.vx += (ex - px).signum() * 6.0;
                            e.body.vy = -5.0;
                        }
                    }
                }
            }
        }
        self.enemies.retain(|e| e.hp > 0);
        // Enemy AI.
        let (px, py) = self.player.center();
        for e in self.enemies.iter_mut() {
            e.phase += dt;
            let (ex, _ey) = e.body.center();
            let dir = (px - ex).signum();
            match e.kind {
                EnemyKind::Mireling => {
                    e.hop_timer -= dt;
                    if e.body.on_ground && e.hop_timer <= 0.0 {
                        e.body.vy = -9.0;
                        e.body.vx = dir * 3.2;
                        e.hop_timer = 0.7 + (e.phase % 0.4);
                    }
                    if e.body.on_ground {
                        e.body.vx *= 0.8;
                    }
                    e.body.step(&self.world, dt);
                }
                EnemyKind::Cavebat => {
                    e.body.vx = dir * 3.6;
                    e.body.vy =
                        ((py - e.body.y) * 2.0).clamp(-3.0, 3.0) + (e.phase * 6.0).sin() * 1.6;
                    // Fly: no gravity, manual integrate with collision revert.
                    let (ox, oy) = (e.body.x, e.body.y);
                    e.body.x += e.body.vx * dt;
                    if e.body.collides(&self.world) {
                        e.body.x = ox;
                    }
                    e.body.y += e.body.vy * dt;
                    if e.body.collides(&self.world) {
                        e.body.y = oy;
                    }
                }
                EnemyKind::Brambleboar => {
                    e.body.vx = dir * 4.6;
                    if e.body.on_ground
                        && (e.body.vx == 0.0
                            || self.world.solid_at((ex + dir) as i32, e.body.y as i32 + 1))
                    {
                        e.body.vy = -10.0;
                    }
                    e.body.step(&self.world, dt);
                }
            }
        }
        // Contact damage.
        self.hurt_cooldown -= dt;
        if self.hurt_cooldown <= 0.0 {
            for e in &self.enemies {
                let (ex, ey) = e.body.center();
                if (ex - px).abs() < 0.9 && (ey - py).abs() < 1.1 {
                    self.hp -= e.damage();
                    self.hurt_cooldown = 0.8;
                    self.player.vx = (px - ex).signum() * 7.0;
                    self.player.vy = -6.0;
                    break;
                }
            }
        }
        if self.hp <= 0 {
            let (sx, sy) = self.world.spawn();
            self.player = Body::new(sx - 0.4, sy, 0.8, 1.8);
            self.hp = self.max_hp;
        }
        // Drops: fall, then magnet to player.
        let mut picked = Vec::new();
        for (i, d) in self.drops.iter_mut().enumerate() {
            let (dx, dy) = d.body.center();
            let dist = (dx - px).hypot(dy - py);
            if dist < 2.6 {
                d.body.vx = (px - dx) * 8.0;
                d.body.vy = (py - dy) * 8.0;
                d.body.x += d.body.vx * dt;
                d.body.y += d.body.vy * dt;
            } else {
                d.body.vx *= 0.9;
                d.body.step(&self.world, dt);
            }
            if dist < 0.9 {
                picked.push(i);
            }
        }
        for i in picked.into_iter().rev() {
            let d = self.drops.remove(i);
            self.inventory.add(d.tile, 1);
        }
        // Water + spawning + light refresh on a slower cadence.
        if self.tick % 4 == 0 {
            self.world.step_water();
        }
        if self.tick % 30 == 0 {
            self.world.recompute_light(self.sky_light());
        }
        if self.tick % 180 == 0 && self.enemies.len() < 24 {
            self.try_spawn();
        }
    }

    fn in_reach(&self, tx: i32, ty: i32) -> bool {
        let (px, py) = self.player.center();
        (tx as f32 + 0.5 - px).hypot(ty as f32 + 0.5 - py) < 6.0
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
            if self.world.get(x, y) == Tile::Air && self.world.get(x, y + 1) == Tile::Air {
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

/// Software renderer used for headless demo frames and tests. The game client
/// draws the same scene with the GPU; colors and lighting match.
pub fn render_rgb(
    game: &Game,
    cam_x: f32,
    cam_y: f32,
    view_w: usize,
    view_h: usize,
    px_per_tile: usize,
) -> Vec<u8> {
    let mut buf = vec![0u8; view_w * px_per_tile * view_h * px_per_tile * 3];
    let stride = view_w * px_per_tile * 3;
    let sky = game.sky_light() as f32 / 15.0;
    for vy in 0..view_h {
        for vx in 0..view_w {
            let wx = cam_x.floor() as i32 + vx as i32;
            let wy = cam_y.floor() as i32 + vy as i32;
            let tile = game.world.get(wx, wy);
            let light = game
                .world
                .idx(wx, wy)
                .map(|i| game.world.light[i])
                .unwrap_or(15) as f32
                / 15.0;
            let water = game
                .world
                .idx(wx, wy)
                .map(|i| game.world.water[i])
                .unwrap_or(0);
            let (mut r, mut g, mut b);
            if tile == Tile::Air {
                let depth = (wy
                    - game
                        .world
                        .surface
                        .get(wx.clamp(0, game.world.width as i32 - 1) as usize)
                        .copied()
                        .unwrap_or(0))
                .max(0) as f32;
                let cave = (1.0 - (depth / 60.0)).clamp(0.08, 1.0);
                r = (110.0 * sky * cave) as u8;
                g = (175.0 * sky * cave) as u8;
                b = (235.0 * sky * cave) as u8;
                if depth > 0.0 {
                    let l = light.max(0.05);
                    r = (40.0 * l) as u8;
                    g = (34.0 * l) as u8;
                    b = (48.0 * l) as u8;
                }
            } else {
                let (cr, cg, cb) = tile.color();
                let var = 0.88 + ((hash2(game.world.seed, wx, wy) % 25) as f32) / 100.0;
                let l = (0.22 + light * 0.92) * var;
                r = (cr as f32 * l).min(255.0) as u8;
                g = (cg as f32 * l).min(255.0) as u8;
                b = (cb as f32 * l).min(255.0) as u8;
            }
            if water > 0 && tile == Tile::Air {
                let a = water as f32 / 8.0 * 0.65;
                r = (r as f32 * (1.0 - a) + 30.0 * a) as u8;
                g = (g as f32 * (1.0 - a) + 90.0 * a) as u8;
                b = (b as f32 * (1.0 - a) + 220.0 * a) as u8;
            }
            for py in 0..px_per_tile {
                for px in 0..px_per_tile {
                    let edge = px == 0 || py == 0;
                    let shade = if edge && tile.solid() { 0.82 } else { 1.0 };
                    let o = (vy * px_per_tile + py) * stride + (vx * px_per_tile + px) * 3;
                    buf[o] = (r as f32 * shade) as u8;
                    buf[o + 1] = (g as f32 * shade) as u8;
                    buf[o + 2] = (b as f32 * shade) as u8;
                }
            }
        }
    }
    // Entities as simple sprites.
    let draw_body = |buf: &mut Vec<u8>, body: &Body, color: (u8, u8, u8)| {
        let x0 = ((body.x - cam_x) * px_per_tile as f32) as i32;
        let y0 = ((body.y - cam_y) * px_per_tile as f32) as i32;
        let w = (body.w * px_per_tile as f32) as i32;
        let h = (body.h * px_per_tile as f32) as i32;
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                if x < 0
                    || y < 0
                    || x as usize >= view_w * px_per_tile
                    || y as usize >= view_h * px_per_tile
                {
                    continue;
                }
                let o = y as usize * stride + x as usize * 3;
                buf[o] = color.0;
                buf[o + 1] = color.1;
                buf[o + 2] = color.2;
            }
        }
    };
    for d in &game.drops {
        draw_body(&mut buf, &d.body, d.tile.color());
    }
    for e in &game.enemies {
        let c = match e.kind {
            EnemyKind::Mireling => (90, 210, 110),
            EnemyKind::Cavebat => (150, 110, 220),
            EnemyKind::Brambleboar => (150, 90, 60),
        };
        draw_body(&mut buf, &e.body, c);
    }
    draw_body(&mut buf, &game.player, (45, 45, 90));
    let mut torso = game.player;
    torso.y += 0.5;
    torso.h = 0.7;
    draw_body(&mut buf, &torso, (60, 110, 220));
    let mut head = game.player;
    head.h = 0.5;
    draw_body(&mut buf, &head, (240, 200, 160));
    buf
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
        assert!(w.water[59 * w.width + 60] > 0 || w.water[59 * w.width + 59] > 0);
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
        g.tick = DAY_LENGTH_TICKS / 2; // noon
        assert!(g.sky_light() >= 14);
        g.tick = 0; // midnight
        assert!(g.sky_light() <= 6);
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
}
