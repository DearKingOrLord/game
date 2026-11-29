//! Chunked voxel world, terrain generation and saving.

use crate::blocks::Block;
use crate::items::{smelt_result, Slot, Stack};
use crate::noise::{hash3, Perlin};
use std::collections::{HashMap, HashSet};
#[cfg(test)]
use std::io::Write;

pub const CS: i32 = 16; // chunk size (x, z)
pub const CH: i32 = 128; // chunk height
pub const SECTIONS: i32 = CH / CS;
pub const SEA: i32 = 34;
/// Underworld ceiling and lava sea level.
pub const UW_TOP: i32 = 80;
pub const UW_LAVA: i32 = 26;

pub struct Chunk {
    pub blocks: Vec<u8>,
    /// Highest y of a light-blocking block per column (-1 if none).
    pub height: Vec<i16>,
    pub dirty: [bool; SECTIONS as usize],
    /// Light-emitting blocks in this chunk: world position and level.
    pub emitters: Vec<(i32, i32, i32, u8)>,
}

#[inline]
fn idx(x: i32, y: i32, z: i32) -> usize {
    ((y * CS + z) * CS + x) as usize
}

fn blocks_light(b: Block) -> bool {
    b.is_solid() && b != Block::Leaves && b != Block::Glass
}

impl Chunk {
    pub fn get(&self, x: i32, y: i32, z: i32) -> Block {
        Block::from_u8(self.blocks[idx(x, y, z)])
    }
    fn set_raw(&mut self, x: i32, y: i32, z: i32, b: Block) {
        self.blocks[idx(x, y, z)] = b as u8;
    }
    /// Rebuilds the light source list. Lava only counts where it touches air (lava seas are huge).
    fn rebuild_emitters(&mut self, cx: i32, cz: i32) {
        self.emitters.clear();
        for y in 0..CH {
            for z in 0..CS {
                for x in 0..CS {
                    let b = self.get(x, y, z);
                    let l = b.light();
                    if l == 0 {
                        continue;
                    }
                    if b == Block::Lava {
                        let open = |dx: i32, dy: i32, dz: i32| {
                            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                            !(0..CS).contains(&nx) || !(0..CS).contains(&nz) || !(0..CH).contains(&ny)
                                || self.get(nx, ny, nz) == Block::Air
                        };
                        if !(open(0, 1, 0) || open(1, 0, 0) || open(-1, 0, 0) || open(0, 0, 1) || open(0, 0, -1)) {
                            continue;
                        }
                    }
                    self.emitters.push((cx * CS + x, y, cz * CS + z, l));
                }
            }
        }
    }

    fn recompute_height(&mut self, x: i32, z: i32) {
        let mut h = -1;
        for y in (0..CH).rev() {
            if blocks_light(self.get(x, y, z)) {
                h = y;
                break;
            }
        }
        self.height[(z * CS + x) as usize] = h as i16;
    }
}

pub struct Generator {
    seed: u64,
    /// 0 = overworld, 1 = underworld
    pub dim: u8,
    continents: Perlin,
    hills: Perlin,
    mountains: Perlin,
    temperature: Perlin,
    forest: Perlin,
    cave_a: Perlin,
    cave_b: Perlin,
}

#[derive(Clone, Copy, PartialEq)]
enum Biome {
    Plains,
    Forest,
    Desert,
    Snowy,
}

impl Generator {
    pub fn new(seed: u64, dim: u8) -> Generator {
        Generator {
            seed,
            dim,
            continents: Perlin::new(seed),
            hills: Perlin::new(seed ^ 0xA1),
            mountains: Perlin::new(seed ^ 0xB2),
            temperature: Perlin::new(seed ^ 0xC3),
            forest: Perlin::new(seed ^ 0xD4),
            cave_a: Perlin::new(seed ^ 0xE5),
            cave_b: Perlin::new(seed ^ 0xF6),
        }
    }

    pub fn height(&self, x: i32, z: i32) -> i32 {
        let (fx, fz) = (x as f32, z as f32);
        let c = self.continents.fbm2(fx / 320.0, fz / 320.0, 4);
        let h = self.hills.fbm2(fx / 70.0, fz / 70.0, 4);
        let m = self.mountains.fbm2(fx / 180.0, fz / 180.0, 5);
        let ridge = (1.0 - m.abs()).powi(3);
        let mountain = ((c + 0.1).max(0.0) * 1.6).min(1.0) * ridge * 55.0;
        let base = SEA as f32 + 2.0 + c * 16.0 + h * 6.0 + mountain;
        (base as i32).clamp(4, CH - 10)
    }

    fn biome(&self, x: i32, z: i32, h: i32) -> Biome {
        let t = self.temperature.fbm2(x as f32 / 400.0, z as f32 / 400.0, 3);
        if t < -0.35 || h > SEA + 48 {
            Biome::Snowy
        } else if t > 0.38 {
            Biome::Desert
        } else if self.forest.fbm2(x as f32 / 120.0, z as f32 / 120.0, 2) > 0.05 {
            Biome::Forest
        } else {
            Biome::Plains
        }
    }

    fn is_cave(&self, x: i32, y: i32, z: i32, surface: i32) -> bool {
        if y < 2 || y > surface - 1 {
            return false;
        }
        // keep the sea floor sealed so oceans don't look drained
        if surface <= SEA + 1 && y > surface - 5 {
            return false;
        }
        let (fx, fy, fz) = (x as f32 / 32.0, y as f32 / 20.0, z as f32 / 32.0);
        let a = self.cave_a.noise3(fx, fy, fz);
        let b = self.cave_b.noise3(fx, fy, fz);
        let tunnel = a * a + b * b < 0.006;
        let cavern = y < 30 && self.cave_a.noise3(fx * 0.6, fy * 1.2, fz * 0.6) > 0.42;
        tunnel || cavern
    }

    pub fn generate(&self, cx: i32, cz: i32) -> Chunk {
        let mut ch = if self.dim == 1 { self.generate_underworld(cx, cz) } else { self.generate_overworld(cx, cz) };
        ch.rebuild_emitters(cx, cz);
        ch
    }

    /// The underworld: a cavern between a lava sea and a rock ceiling.
    fn generate_underworld(&self, cx: i32, cz: i32) -> Chunk {
        let mut ch = Chunk {
            blocks: vec![0; (CS * CS * CH) as usize],
            height: vec![-1; (CS * CS) as usize],
            dirty: [true; SECTIONS as usize],
            emitters: Vec::new(),
        };
        let s = self.seed ^ 0x4E7;
        for z in 0..CS {
            for x in 0..CS {
                let wx = cx * CS + x;
                let wz = cz * CS + z;
                for y in 0..=UW_TOP + 3 {
                    let b = if y == 0 || y >= UW_TOP || (y <= 2 && hash3(s, wx, y, wz) < 0.5) {
                        Block::Bedrock
                    } else {
                        let (fx, fy, fz) = (wx as f32, y as f32, wz as f32);
                        let n = self.cave_a.noise3(fx / 36.0, fy / 22.0, fz / 36.0)
                            + 0.4 * self.cave_b.noise3(fx / 14.0, fy / 10.0, fz / 14.0);
                        let floor = ((30.0 - fy) / 12.0).max(0.0);
                        let ceil = ((fy - 64.0) / 9.0).max(0.0);
                        if n + floor + ceil > 0.3 {
                            let r = hash3(s ^ 1, wx, y, wz);
                            if y > 50 && hash3(s ^ 2, wx / 3, y / 3, wz / 3) > 0.94 && r > 0.3 {
                                Block::Glowstone
                            } else if r < 0.01 {
                                Block::GoldOre
                            } else if r > 0.9985 && y < 40 {
                                Block::Crystal
                            } else {
                                Block::Hellstone
                            }
                        } else if y <= UW_LAVA {
                            Block::Lava
                        } else {
                            Block::Air
                        }
                    };
                    if b != Block::Air {
                        ch.set_raw(x, y, z, b);
                    }
                }
                // ash on exposed floors
                for y in (UW_LAVA + 1..50).rev() {
                    if ch.get(x, y, z) == Block::Hellstone && ch.get(x, y + 1, z) == Block::Air {
                        if hash3(s ^ 3, wx / 4, 0, wz / 4) < 0.4 {
                            ch.set_raw(x, y, z, Block::Ash);
                        }
                        break;
                    }
                }
                ch.recompute_height(x, z);
            }
        }
        ch
    }

    fn generate_overworld(&self, cx: i32, cz: i32) -> Chunk {
        let mut ch = Chunk {
            blocks: vec![0; (CS * CS * CH) as usize],
            height: vec![-1; (CS * CS) as usize],
            dirty: [true; SECTIONS as usize],
            emitters: Vec::new(),
        };
        let s = self.seed;
        for z in 0..CS {
            for x in 0..CS {
                let wx = cx * CS + x;
                let wz = cz * CS + z;
                let h = self.height(wx, wz);
                let biome = self.biome(wx, wz, h);
                let beach = h <= SEA + 1 && h >= SEA - 2;
                for y in 0..CH {
                    let b = if y == 0 || (y <= 2 && hash3(s, wx, y, wz) < 0.5) {
                        Block::Bedrock
                    } else if y > h {
                        if y <= SEA {
                            if y == SEA && biome == Biome::Snowy {
                                Block::Ice
                            } else {
                                Block::Water
                            }
                        } else {
                            Block::Air
                        }
                    } else if self.is_cave(wx, y, wz, h) {
                        // the deepest caves hold lava lakes with an obsidian crust
                        if y <= 4 {
                            Block::Lava
                        } else if y == 5 && hash3(s ^ 0x0B5, wx, y, wz) < 0.3 {
                            Block::Obsidian
                        } else {
                            Block::Air
                        }
                    } else if y == h {
                        if h < SEA - 2 {
                            if hash3(s ^ 3, wx, 0, wz) < 0.3 { Block::Clay } else { Block::Gravel }
                        } else if beach || biome == Biome::Desert {
                            Block::Sand
                        } else if biome == Biome::Snowy {
                            Block::SnowGrass
                        } else {
                            Block::Grass
                        }
                    } else if y > h - 4 {
                        if biome == Biome::Desert || beach {
                            if y > h - 3 { Block::Sand } else { Block::Sandstone }
                        } else if h < SEA - 2 {
                            Block::Gravel
                        } else {
                            Block::Dirt
                        }
                    } else {
                        let r = hash3(s ^ 0x0BE5, wx, y, wz);
                        let cluster = hash3(s ^ 0x77, wx / 2, y / 2, wz / 2);
                        if cluster > 0.93 && r > 0.3 && y < 80 {
                            Block::CoalOre
                        } else if cluster < 0.035 && r > 0.4 && y < 50 {
                            Block::IronOre
                        } else if r < 0.0025 && y < 28 {
                            Block::GoldOre
                        } else if r > 0.9985 && y < 16 {
                            Block::Crystal
                        } else {
                            Block::Stone
                        }
                    };
                    if b != Block::Air {
                        ch.set_raw(x, y, z, b);
                    }
                }
                // ground decoration
                let top = ch.get(x, h, z);
                if h + 1 < CH && top == Block::Grass {
                    let r = hash3(s ^ 0x99, wx, 0, wz);
                    let deco = if r < 0.12 {
                        Block::TallGrass
                    } else if r < 0.135 {
                        Block::RedFlower
                    } else if r < 0.15 {
                        Block::YellowFlower
                    } else {
                        Block::Air
                    };
                    if deco != Block::Air {
                        ch.set_raw(x, h + 1, z, deco);
                    }
                }
            }
        }
        self.place_features(&mut ch, cx, cz);
        for z in 0..CS {
            for x in 0..CS {
                ch.recompute_height(x, z);
            }
        }
        ch
    }

    /// Trees and cacti. Features from neighbouring columns can reach into this chunk.
    fn place_features(&self, ch: &mut Chunk, cx: i32, cz: i32) {
        let s = self.seed;
        let r = 3;
        for wz in cz * CS - r..cz * CS + CS + r {
            for wx in cx * CS - r..cx * CS + CS + r {
                let h = self.height(wx, wz);
                if h <= SEA + 1 || h > CH - 12 {
                    continue;
                }
                let biome = self.biome(wx, wz, h);
                let chance = match biome {
                    Biome::Forest => 0.035,
                    Biome::Plains => 0.004,
                    Biome::Snowy => 0.008,
                    Biome::Desert => 0.004,
                };
                if hash3(s ^ 0x7ee, wx, 0, wz) >= chance {
                    continue;
                }
                // don't let trees grow inside caves that cut the surface
                if self.is_cave(wx, h, wz, h) {
                    continue;
                }
                let mut put = |x: i32, y: i32, z: i32, b: Block, replace: bool| {
                    let lx = x - cx * CS;
                    let lz = z - cz * CS;
                    if (0..CS).contains(&lx) && (0..CS).contains(&lz) && (0..CH).contains(&y) {
                        let cur = ch.get(lx, y, lz);
                        if replace || cur == Block::Air || cur.shape() == crate::blocks::Shape::Cross {
                            ch.set_raw(lx, y, lz, b);
                        }
                    }
                };
                if biome == Biome::Desert {
                    let tall = 2 + (hash3(s ^ 0xca, wx, 1, wz) * 3.0) as i32;
                    for y in 1..=tall {
                        put(wx, h + y, wz, Block::Cactus, true);
                    }
                    continue;
                }
                let trunk = 4 + (hash3(s ^ 0x7e, wx, 1, wz) * 3.0) as i32;
                let top = h + trunk;
                for dy in -2..=1 {
                    let rad: i32 = if dy >= 0 { 1 } else { 2 };
                    for dz in -rad..=rad {
                        for dx in -rad..=rad {
                            let corner = dx.abs() == rad && dz.abs() == rad;
                            if corner && (dy == 1 || hash3(s ^ 0x1ea, wx + dx, top + dy, wz + dz) < 0.5) {
                                continue;
                            }
                            put(wx + dx, top + dy, wz + dz, Block::Leaves, false);
                        }
                    }
                }
                if biome == Biome::Snowy {
                    put(wx, top + 2, wz, Block::Leaves, false);
                }
                for y in 1..=trunk {
                    put(wx, h + y, wz, Block::Log, true);
                }
                put(wx, h, wz, Block::Dirt, true);
            }
        }
    }
}

pub struct World {
    pub chunks: HashMap<(i32, i32), Chunk>,
    pub generator: Generator,
    pub seed: u64,
    /// Player modifications, re-applied when chunks are regenerated.
    pub edits: HashMap<(i32, i32, i32), u8>,
    pub edits_by_chunk: HashMap<(i32, i32), HashSet<(i32, i32, i32)>>,
    /// Chests and furnaces.
    pub block_entities: HashMap<(i32, i32, i32), BlockEntity>,
}

#[derive(Clone)]
pub enum BlockEntity {
    Chest(Vec<Slot>),
    Furnace(Furnace),
}

pub const SMELT_TIME: f32 = 5.0;

#[derive(Clone, Default)]
pub struct Furnace {
    pub input: Slot,
    pub fuel: Slot,
    pub output: Slot,
    pub burn: f32,
    pub burn_max: f32,
    pub progress: f32,
}

impl Furnace {
    fn can_smelt(&self) -> bool {
        let Some(inp) = self.input else { return false };
        let Some(res) = smelt_result(inp.item) else { return false };
        match self.output {
            None => true,
            Some(o) => o.item == res && o.count < o.item.max_stack(),
        }
    }

    pub fn tick(&mut self, dt: f32) {
        let can = self.can_smelt();
        if self.burn <= 0.0 && can {
            if let Some(f) = self.fuel {
                let bt = f.item.burn_time();
                if bt > 0.0 {
                    self.burn = bt;
                    self.burn_max = bt;
                    let mut f = f;
                    f.count -= 1;
                    self.fuel = if f.count == 0 { None } else { Some(f) };
                }
            }
        }
        if self.burn > 0.0 {
            self.burn -= dt;
            if can {
                self.progress += dt;
                if self.progress >= SMELT_TIME {
                    self.progress = 0.0;
                    let mut inp = self.input.unwrap();
                    let res = smelt_result(inp.item).unwrap();
                    inp.count -= 1;
                    self.input = if inp.count == 0 { None } else { Some(inp) };
                    match &mut self.output {
                        Some(o) => o.count += 1,
                        None => self.output = Some(Stack::one(res)),
                    }
                }
            } else {
                self.progress = 0.0;
            }
        } else {
            self.progress = (self.progress - dt * 2.0).max(0.0);
        }
    }
}

pub fn chunk_of(x: i32, z: i32) -> (i32, i32) {
    (x.div_euclid(CS), z.div_euclid(CS))
}

impl World {
    pub fn new(seed: u64) -> World {
        World::new_dim(seed, 0)
    }

    pub fn new_dim(seed: u64, dim: u8) -> World {
        World {
            chunks: HashMap::new(),
            generator: Generator::new(seed, dim),
            seed,
            edits: HashMap::new(),
            edits_by_chunk: HashMap::new(),
            block_entities: HashMap::new(),
        }
    }

    pub fn get(&self, x: i32, y: i32, z: i32) -> Block {
        if !(0..CH).contains(&y) {
            return Block::Air;
        }
        let (cx, cz) = chunk_of(x, z);
        match self.chunks.get(&(cx, cz)) {
            Some(c) => c.get(x - cx * CS, y, z - cz * CS),
            None => Block::Air,
        }
    }

    /// For collision: unloaded chunks act solid so the player can't fall through.
    pub fn is_solid_at(&self, x: i32, y: i32, z: i32) -> bool {
        if y < 0 {
            return true;
        }
        if y >= CH {
            return false;
        }
        let (cx, cz) = chunk_of(x, z);
        match self.chunks.get(&(cx, cz)) {
            Some(c) => c.get(x - cx * CS, y, z - cz * CS).is_solid(),
            None => true,
        }
    }

    pub fn column_height(&self, x: i32, z: i32) -> i32 {
        let (cx, cz) = chunk_of(x, z);
        match self.chunks.get(&(cx, cz)) {
            Some(c) => c.height[((z - cz * CS) * CS + (x - cx * CS)) as usize] as i32,
            None => CH,
        }
    }

    pub fn is_loaded(&self, cx: i32, cz: i32) -> bool {
        self.chunks.contains_key(&(cx, cz))
    }

    pub fn load_chunk(&mut self, cx: i32, cz: i32) {
        let mut ch = self.generator.generate(cx, cz);
        if let Some(set) = self.edits_by_chunk.get(&(cx, cz)) {
            for &(x, y, z) in set {
                let b = Block::from_u8(self.edits[&(x, y, z)]);
                ch.set_raw(x - cx * CS, y, z - cz * CS, b);
            }
            for z in 0..CS {
                for x in 0..CS {
                    ch.recompute_height(x, z);
                }
            }
            ch.rebuild_emitters(cx, cz);
        }
        self.chunks.insert((cx, cz), ch);
        // neighbours may now show/hide border faces
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            if let Some(n) = self.chunks.get_mut(&(cx + dx, cz + dz)) {
                n.dirty = [true; SECTIONS as usize];
            }
        }
    }

    pub fn set(&mut self, x: i32, y: i32, z: i32, b: Block) {
        if !(0..CH).contains(&y) {
            return;
        }
        let (cx, cz) = chunk_of(x, z);
        let (lx, lz) = (x - cx * CS, z - cz * CS);
        let lit_nearby = self.light_sources_near(x, y, z, 16);
        let Some(c) = self.chunks.get_mut(&(cx, cz)) else { return };
        let old = c.get(lx, y, lz);
        c.set_raw(lx, y, lz, b);
        c.recompute_height(lx, lz);
        if old.light() > 0 || b.light() > 0 {
            c.emitters.retain(|e| (e.0, e.1, e.2) != (x, y, z));
            if b.light() > 0 {
                c.emitters.push((x, y, z, b.light()));
            }
        }
        self.edits.insert((x, y, z), b as u8);
        self.edits_by_chunk.entry((cx, cz)).or_default().insert((x, y, z));
        // Remesh this section and any neighbours touching the edited block.
        // Light uses column heights, so remesh everything below in this column's chunk too.
        let sec = (y / CS) as usize;
        for s in 0..=sec.min(SECTIONS as usize - 1) {
            c.dirty[s] = true;
        }
        if sec + 1 < SECTIONS as usize {
            c.dirty[sec + 1] = true;
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (nx, nz) = chunk_of(x + dx, z + dz);
            if (nx, nz) != (cx, cz) {
                if let Some(n) = self.chunks.get_mut(&(nx, nz)) {
                    for s in 0..=sec.min(SECTIONS as usize - 1) {
                        n.dirty[s] = true;
                    }
                }
            }
        }
        // block light can spread up to 15 blocks: refresh the area around light changes
        if lit_nearby || old.light() > 0 || b.light() > 0 {
            let lo = sec.saturating_sub(1);
            let hi = (sec + 1).min(SECTIONS as usize - 1);
            for dz in -1..=1 {
                for dx in -1..=1 {
                    if let Some(n) = self.chunks.get_mut(&(cx + dx, cz + dz)) {
                        for s in lo..=hi {
                            n.dirty[s] = true;
                        }
                    }
                }
            }
        }
    }

    /// Light sources in the 3x3 chunks around a position.
    pub fn emitters_around(&self, x: i32, z: i32) -> impl Iterator<Item = &(i32, i32, i32, u8)> {
        let (cx, cz) = chunk_of(x, z);
        (-1..=1)
            .flat_map(move |dz| (-1..=1).map(move |dx| (cx + dx, cz + dz)))
            .filter_map(|k| self.chunks.get(&k))
            .flat_map(|c| c.emitters.iter())
    }

    fn light_sources_near(&self, x: i32, y: i32, z: i32, r: i32) -> bool {
        self.emitters_around(x, z).any(|e| (e.0 - x).abs() + (e.1 - y).abs() + (e.2 - z).abs() <= r)
    }

    /// Approximate block light (0..=15) at a point, ignoring walls. Used for mobs and spawning.
    pub fn block_light_near(&self, x: i32, y: i32, z: i32) -> u8 {
        self.emitters_around(x, z)
            .map(|e| (e.3 as i32 - ((e.0 - x).abs() + (e.1 - y).abs() + (e.2 - z).abs())).max(0) as u8)
            .max()
            .unwrap_or(0)
    }

    #[cfg(test)]
    pub fn to_bytes(&self, player: [f32; 5], time: f32) -> Vec<u8> {
        let mut f = Vec::with_capacity(64 + self.edits.len() * 11);
        self.write_save(&mut f, player, time).expect("writing to a Vec cannot fail");
        f
    }

    #[cfg(test)]
    fn write_save(&self, f: &mut Vec<u8>, player: [f32; 5], time: f32) -> std::io::Result<()> {
        f.write_all(b"KUBO1")?;
        f.write_all(&self.seed.to_le_bytes())?;
        for v in player {
            f.write_all(&v.to_le_bytes())?;
        }
        f.write_all(&time.to_le_bytes())?;
        f.write_all(&(self.edits.len() as u32).to_le_bytes())?;
        for (&(x, y, z), &b) in &self.edits {
            f.write_all(&x.to_le_bytes())?;
            f.write_all(&(y as i16).to_le_bytes())?;
            f.write_all(&z.to_le_bytes())?;
            f.write_all(&[b])?;
        }
        Ok(())
    }

    /// Returns (world, player [x, y, z, yaw, pitch], time of day)
    pub fn from_bytes(data: &[u8]) -> std::io::Result<(World, [f32; 5], f32)> {
        let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "bad save file");
        if data.len() < 5 + 8 + 20 + 4 + 4 || &data[0..5] != b"KUBO1" {
            return Err(bad());
        }
        let mut p = 5;
        let mut take = |n: usize| {
            let s = data.get(p..p + n).map(|s| s.to_vec());
            p += n;
            s
        };
        let seed = u64::from_le_bytes(take(8).ok_or_else(bad)?.try_into().unwrap());
        let mut player = [0f32; 5];
        for v in player.iter_mut() {
            *v = f32::from_le_bytes(take(4).ok_or_else(bad)?.try_into().unwrap());
        }
        let time = f32::from_le_bytes(take(4).ok_or_else(bad)?.try_into().unwrap());
        let n = u32::from_le_bytes(take(4).ok_or_else(bad)?.try_into().unwrap());
        let mut world = World::new(seed);
        for _ in 0..n {
            let x = i32::from_le_bytes(take(4).ok_or_else(bad)?.try_into().unwrap());
            let y = i16::from_le_bytes(take(2).ok_or_else(bad)?.try_into().unwrap()) as i32;
            let z = i32::from_le_bytes(take(4).ok_or_else(bad)?.try_into().unwrap());
            let b = take(1).ok_or_else(bad)?[0];
            world.edits.insert((x, y, z), b);
            world.edits_by_chunk.entry(chunk_of(x, z)).or_default().insert((x, y, z));
        }
        Ok((world, player, time))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generation_is_deterministic() {
        let a = Generator::new(7, 0).generate(3, -2);
        let b = Generator::new(7, 0).generate(3, -2);
        assert_eq!(a.blocks, b.blocks);
    }

    #[test]
    fn edits_survive_save_and_reload() {
        let mut w = World::new(1234);
        w.load_chunk(0, 0);
        w.set(5, 60, 5, Block::Brick);
        w.set(1, 1, 1, Block::Air);
        let bytes = w.to_bytes([1.0, 2.0, 3.0, 0.5, -0.2], 0.3);
        let (mut w2, p, t) = World::from_bytes(&bytes).unwrap();
        assert_eq!(w2.seed, 1234);
        assert_eq!(p, [1.0, 2.0, 3.0, 0.5, -0.2]);
        assert!((t - 0.3).abs() < 1e-6);
        w2.load_chunk(0, 0);
        assert_eq!(w2.get(5, 60, 5), Block::Brick);
        assert_eq!(w2.get(1, 1, 1), Block::Air);
    }
}

#[cfg(test)]
mod underworld_tests {
    use super::*;

    #[test]
    fn underworld_has_lava_sea_and_ceiling() {
        let c = Generator::new(5, 1).generate(0, 0);
        let lava = c.blocks.iter().filter(|&&b| b == Block::Lava as u8).count();
        assert!(lava > 0, "expected a lava sea");
        assert_eq!(c.get(3, UW_TOP, 3), Block::Bedrock);
        assert!(c.get(3, UW_TOP + 10, 3) == Block::Air);
        assert!(!c.emitters.is_empty());
    }
}
