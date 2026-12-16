//! Undermere core: a deterministic, headless 2D dig-and-build sandbox simulation.
//!
//! Everything here is original work. The simulation has no rendering or I/O
//! dependencies so it can be tested, benchmarked, and run on a server exactly
//! as it runs in the client. Given the same seed and the same inputs, every
//! run produces the same world.

#![allow(unknown_lints)]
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
                            // Rounded canopy silhouette.
                            let ex = dx as f32 / 2.4;
                            let ey = (dy - trunk) as f32 / 2.2;
                            if ex * ex + ey * ey > 1.15 {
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
fn tint(c: Rgb, r: f32, g: f32, b: f32) -> Rgb {
    (
        (c.0 as f32 * r).min(255.0) as u8,
        (c.1 as f32 * g).min(255.0) as u8,
        (c.2 as f32 * b).min(255.0) as u8,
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
    fn put(&mut self, x: i32, y: i32, c: Rgb) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h {
            return;
        }
        let o = (y * self.w + x) as usize * 3;
        self.buf[o] = c.0;
        self.buf[o + 1] = c.1;
        self.buf[o + 2] = c.2;
    }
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
        for y in y0..y1.max(y0 + 1) {
            for x in x0..x1.max(x0 + 1) {
                self.put(x, y, c);
            }
        }
    }
    fn vblend(&mut self, vx: f32, vy: f32, vw: f32, vh: f32, c: Rgb, a: f32) {
        let x0 = (vx * self.s).round() as i32;
        let y0 = (vy * self.s).round() as i32;
        let x1 = ((vx + vw) * self.s).round() as i32;
        let y1 = ((vy + vh) * self.s).round() as i32;
        for y in y0..y1.max(y0 + 1) {
            for x in x0..x1.max(x0 + 1) {
                self.blend(x, y, c, a);
            }
        }
    }
    /// Filled ellipse in virtual pixels, with optional dark outline.
    fn vellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgb, outline: Option<Rgb>) {
        let x0 = ((cx - rx - 1.0) * self.s).floor() as i32;
        let x1 = ((cx + rx + 1.0) * self.s).ceil() as i32;
        let y0 = ((cy - ry - 1.0) * self.s).floor() as i32;
        let y1 = ((cy + ry + 1.0) * self.s).ceil() as i32;
        for y in y0..y1 {
            for x in x0..x1 {
                let vx = x as f32 / self.s;
                let vy = y as f32 / self.s;
                let d = ((vx - cx) / rx).powi(2) + ((vy - cy) / ry).powi(2);
                if d <= 1.0 {
                    if d > 0.82 {
                        if let Some(o) = outline {
                            self.put(x, y, o);
                            continue;
                        }
                    }
                    self.put(x, y, c);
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
            let blade = 5.0 + pnoise(seed ^ 0x6A55, gx, wy) * 4.0;
            let side_blade = (exposed[2] && u < 2) || (exposed[3] && u > 13);
            if exposed[0] && (v as f32) < blade || side_blade && v < 9 {
                let g = mix((66, 168, 56), (128, 224, 88), n);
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
            let ragged = (exposed[0] && v == 0)
                || (exposed[1] && v == 15)
                || (exposed[2] && u == 0)
                || (exposed[3] && u == 15);
            if n < 0.10 || (ragged && n < 0.45) {
                ((0, 0, 0), 0.0) // holes show sky/wall behind
            } else {
                let cluster = pnoise(seed ^ 0x1EAF, gx / 4, gy / 4);
                let mut c = mix((34, 104, 40), (86, 176, 66), cluster);
                c = shade(c, 0.8 + n * 0.45);
                if n > 0.94 {
                    c = (140, 220, 100);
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

/// Bilinear light sample at fractional tile coordinates, 0..1.
fn sample_light(game: &Game, fx: f32, fy: f32) -> f32 {
    let x = fx - 0.5;
    let y = fy - 0.5;
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let at = |xx: i32, yy: i32| -> f32 {
        game.world
            .idx(xx, yy)
            .map(|i| game.world.light[i] as f32 / 15.0)
            .unwrap_or(1.0)
    };
    let top = at(x0, y0) + (at(x0 + 1, y0) - at(x0, y0)) * tx;
    let bot = at(x0, y0 + 1) + (at(x0 + 1, y0 + 1) - at(x0, y0 + 1)) * tx;
    top + (bot - top) * ty
}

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

const HEART: [&str; 6] = [
    ".XX.XX.", "XXXXXXX", "XXXXXXX", ".XXXXX.", "..XXX..", "...X...",
];

/// Software renderer used for the game client, headless demo frames and tests.
pub fn render_rgb(
    game: &Game,
    cam_x: f32,
    cam_y: f32,
    view_w: usize,
    view_h: usize,
    px_per_tile: usize,
) -> Vec<u8> {
    let out_w = (view_w * px_per_tile) as i32;
    let out_h = (view_h * px_per_tile) as i32;
    let mut cv = Canvas {
        buf: vec![0u8; (out_w * out_h * 3) as usize],
        w: out_w,
        h: out_h,
        s: px_per_tile as f32 / 16.0,
    };
    let tod = game.time_of_day(); // 0 midnight, 0.5 noon
    let sun_h = ((tod - 0.25) * std::f32::consts::TAU).sin(); // -1..1
    let day = sun_h.clamp(0.0, 1.0);
    let dusk = (1.0 - sun_h.abs()).powf(3.0) * if sun_h > -0.25 { 1.0 } else { 0.0 };
    // Sky palettes: night, day, dusk tint.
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
    let sun_x = (tod - 0.25).rem_euclid(1.0) * (view_w as f32 * 16.0 + 160.0) - 80.0;
    let sun_y = horizon - 40.0 - sun_h.max(-0.2) * (view_h as f32 * 9.0);
    let moon_x = ((tod + 0.25).rem_euclid(1.0)) * (view_w as f32 * 16.0 + 160.0) - 80.0;
    let moon_y = horizon - 40.0 + sun_h.min(0.2) * (view_h as f32 * 9.0);

    for oy in 0..out_h {
        for ox in 0..out_w {
            // Virtual pixel coordinates (16 per tile).
            let vx = ox as f32 / cv.s;
            let vy = oy as f32 / cv.s;
            let wxf = cam_x + vx / 16.0;
            let wyf = cam_y + vy / 16.0;
            let wx = wxf.floor() as i32;
            let wy = wyf.floor() as i32;
            let u = ((wxf - wx as f32) * 16.0).floor() as i32;
            let v = ((wyf - wy as f32) * 16.0).floor() as i32;
            let tile = game.world.get(wx, wy);
            let surf = game
                .world
                .surface
                .get(wx.clamp(0, game.world.width as i32 - 1) as usize)
                .copied()
                .unwrap_or(0);
            let depth = wy - surf;
            // --- Background layer ---
            let mut bg: Rgb;
            if depth > 2 {
                // Underground background wall: darker, desaturated masonry
                // of dirt near surface, stone deeper down.
                let gx = wx * 16 + u;
                let gy = wy * 16 + v;
                let n = pnoise(game.world.seed ^ 0xAA11, gx, gy);
                let cell = pnoise(game.world.seed ^ 0xAA22, gx / 6, gy / 6);
                bg = if depth < 26 {
                    shade(mix((104, 82, 62), (128, 102, 76), cell), 0.85 + n * 0.25)
                } else {
                    shade(mix((66, 66, 86), (88, 88, 112), cell), 0.85 + n * 0.25)
                };
                if v == 15 {
                    bg = shade(bg, 0.9);
                }
            } else {
                // Sky gradient + stars + sun/moon + clouds + parallax hills.
                let t = (vy / (view_h as f32 * 16.0)).clamp(0.0, 1.0);
                bg = mix(sky_top, sky_bot, t);
                if day < 0.25 {
                    let star = pnoise(
                        0x57A2,
                        (vx + cam_x * 2.0) as i32 / 3,
                        (vy + cam_y) as i32 / 3,
                    );
                    if star > 0.997 {
                        bg = mix(bg, (240, 244, 255), (0.25 - day) * 3.0);
                    }
                }
                let d_sun = (vx - sun_x).hypot(vy - sun_y);
                if sun_h > -0.12 && d_sun < 90.0 {
                    let glow = (1.0 - d_sun / 90.0).powf(2.0) * 0.55;
                    bg = mix(bg, (255, 236, 170), glow);
                    if d_sun < 22.0 {
                        bg = mix((255, 214, 110), (255, 244, 200), 1.0 - d_sun / 22.0);
                    }
                }
                let d_moon = (vx - moon_x).hypot(vy - moon_y);
                if sun_h < 0.12 && d_moon < 16.0 {
                    let bite = (vx - moon_x - 7.0).hypot(vy - moon_y + 3.0);
                    bg = if bite < 13.0 {
                        mix(bg, (200, 210, 230), 0.25)
                    } else {
                        (226, 232, 244)
                    };
                }
                // Clouds: two parallax layers of fbm blobs.
                for (par, thresh, alpha, drift) in [
                    (0.15f32, 0.62f32, 0.5f32, 0.004f32),
                    (0.3, 0.66, 0.75, 0.008),
                ] {
                    let cxp = (cam_x * 16.0 * par + vx) / 90.0 + game.tick as f32 * drift;
                    let cyp = (cam_y * 16.0 * par * 0.4 + vy) / 34.0;
                    let cl = fbm(game.world.seed ^ 0xC10D, cxp, cyp, 3);
                    if cl > thresh && vy < horizon - 30.0 {
                        let a = ((cl - thresh) * 4.0).clamp(0.0, 1.0) * alpha;
                        let cloud_c = mix(
                            mix((40, 48, 84), (255, 255, 255), day),
                            (255, 190, 150),
                            dusk * 0.6,
                        );
                        bg = mix(bg, cloud_c, a);
                    }
                }
                // Parallax hill + treeline silhouettes.
                for (par, amp, base_off, col_day, col_night) in [
                    (0.35f32, 90.0f32, 6.0f32, (96, 150, 120), (18, 30, 44)),
                    (0.55, 60.0, 2.0, (62, 128, 74), (12, 24, 34)),
                ] {
                    let hx = cam_x * par + vx / 16.0;
                    let hill = fbm(game.world.seed ^ 0x4111, hx * 0.045, par * 10.0, 3);
                    let top = horizon - base_off - hill * amp;
                    if vy > top {
                        let mut c = mix(col_night, col_day, day);
                        c = mix(c, (190, 110, 90), dusk * 0.35);
                        // Treeline bumps on the near layer.
                        if par > 0.5 {
                            // Pine silhouettes along the near ridge.
                            let col = (hx * 16.0) as i32;
                            let tree = pnoise(0x72EE, col / 26, 3);
                            if tree > 0.45 {
                                let local = (col.rem_euclid(26) - 13).abs() as f32;
                                let pine_top = top - 26.0 + local * 1.7;
                                if vy > pine_top && vy < top + 4.0 {
                                    c = shade(c, 0.78);
                                }
                            }
                        }
                        bg = c;
                    }
                }
            }
            // --- Foreground tile ---
            let light = sample_light(game, wxf, wyf);
            let shade_f = 0.42 + 0.58 * light.powf(0.75);
            let mut px = bg;
            if tile != Tile::Air {
                let exposed = [
                    !game.world.get(wx, wy - 1).solid(),
                    !game.world.get(wx, wy + 1).solid(),
                    !game.world.get(wx - 1, wy).solid(),
                    !game.world.get(wx + 1, wy).solid(),
                ];
                let (tc, ta) = tile_pixel(tile, u, v, wx, wy, game.world.seed, game.tick, exposed);
                if ta > 0.0 {
                    // Warm underground tint, cool moonlight at night surface.
                    let lit = if depth > 2 {
                        tint(shade(tc, shade_f), 1.04, 0.98, 0.9)
                    } else {
                        shade(tc, shade_f.max(day * 0.92 + 0.18))
                    };
                    px = mix(bg, lit, ta);
                } else if depth <= 2 {
                    px = bg;
                } else {
                    px = shade(bg, shade_f);
                }
            } else if depth > 2 {
                px = shade(bg, shade_f);
            }
            // Torch / crystal glow halo.
            if tile.light_emission() > 0 {
                px = mix(px, (255, 200, 110), 0.25);
            }
            // --- Water ---
            let water = game
                .world
                .idx(wx, wy)
                .map(|i| game.world.water[i])
                .unwrap_or(0);
            if water > 0 && !tile.solid() {
                let level_px = water as f32 * 2.0;
                let wave = ((vx * 0.35) + game.tick as f32 * 0.12).sin() * 1.2;
                let top = 16.0 - level_px + wave;
                if v as f32 >= top {
                    let deep = ((v as f32 - top) / 16.0).clamp(0.0, 1.0);
                    let wc = mix((70, 160, 235), (24, 84, 180), deep);
                    let a = 0.5 + deep * 0.25;
                    px = mix(px, shade(wc, shade_f.max(0.35)), a);
                    if v as f32 - top < 1.5 {
                        px = mix(px, (210, 240, 255), 0.75); // surface line
                    } else if pnoise(0xB0BB, wx * 16 + u, wy * 16 + v - (game.tick / 9) as i32)
                        > 0.995
                    {
                        px = mix(px, (230, 250, 255), 0.6); // bubble
                    }
                }
            }
            cv.put(ox, oy, px);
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
                let squash = if e.body.on_ground {
                    1.0 + (e.phase * 9.0).sin() * 0.12
                } else {
                    0.88
                };
                let rx = 8.0 * squash;
                let ry = 6.5 / squash;
                let base_y = to_vy(e.body.y + e.body.h);
                cv.vellipse(cx, base_y - ry, rx, ry, (86, 205, 110), Some((30, 110, 55)));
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
                    for i in 0..9 {
                        let wxp = cx + s * (3.0 + i as f32);
                        let wyp = cy - 1.0 + (wing_y - cy) * (i as f32 / 9.0);
                        cv.vrect(wxp, wyp, 1.6, 4.5 - i as f32 * 0.32, (122, 92, 178));
                    }
                }
                cv.vellipse(cx, cy, 5.0, 4.2, (150, 116, 214), Some((70, 50, 110)));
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
                }
                cv.vellipse(cx, cy - 1.0, 11.0, 6.5, (146, 92, 60), Some((84, 50, 32)));
                // Bristle ridge.
                for i in 0..10 {
                    let bx = cx - 9.0 + i as f32 * 1.9;
                    let by = cy - 7.2 + (i as f32 - 4.5).abs() * 0.35;
                    cv.vrect(bx, by - 2.4, 1.4, 3.0, (70, 96, 48));
                }
                // Head, snout, tusk, eye.
                let hx = cx + dir * 10.0;
                cv.vellipse(hx, cy, 5.0, 4.6, (158, 102, 68), Some((84, 50, 32)));
                cv.vellipse(hx + dir * 4.0, cy + 1.4, 2.6, 2.2, (196, 140, 120), None);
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
        let shirt = (52, 116, 208);
        let pants = (54, 62, 96);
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

    // --- HUD: hotbar top-left, hearts top-right ---
    {
        let slot = 40.0f32;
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
                for vv in 0..16 {
                    for uu in 0..16 {
                        let (tc, ta) = tile_pixel(
                            tile,
                            uu,
                            vv,
                            i as i32 * 3,
                            7,
                            game.world.seed,
                            game.tick,
                            [true, true, true, true],
                        );
                        if ta > 0.0 {
                            cv.vblend(
                                x + 8.0 + uu as f32 * 1.5,
                                y + 6.0 + vv as f32 * 1.5,
                                1.6,
                                1.6,
                                tc,
                                ta,
                            );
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
            let hx = view_w as f32 * 16.0 - 16.0 - (hearts - i) as f32 * 24.0;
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
    cv.buf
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
