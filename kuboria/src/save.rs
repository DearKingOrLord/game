//! Save file format (version 2): world edits, chests/furnaces, player and inventory.

use crate::items::{Inventory, Item, Slot, Stack};
use crate::world::{chunk_of, BlockEntity, Furnace, World};
use macroquad::prelude::{vec3, Vec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GameMode {
    Survival = 0,
    Creative = 1,
    Adventure = 2,
    Hardcore = 3,
}

impl GameMode {
    pub fn from_u8(v: u8) -> GameMode {
        match v {
            1 => GameMode::Creative,
            2 => GameMode::Adventure,
            3 => GameMode::Hardcore,
            _ => GameMode::Survival,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            GameMode::Survival => "Выживание",
            GameMode::Creative => "Творческий",
            GameMode::Adventure => "Приключение",
            GameMode::Hardcore => "Хардкор",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            GameMode::Survival => "Добывай ресурсы, крафти, следи за здоровьем и голодом",
            GameMode::Creative => "Все блоки бесконечны, полёт, бессмертие",
            GameMode::Adventure => "Нельзя ломать и ставить блоки, только исследовать и сражаться",
            GameMode::Hardcore => "Как выживание, но только одна жизнь и всегда сложно",
        }
    }
    pub fn creative(self) -> bool {
        self == GameMode::Creative
    }
    pub fn can_build(self) -> bool {
        self != GameMode::Adventure
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Difficulty {
    Peaceful = 0,
    Easy = 1,
    Normal = 2,
    Hard = 3,
}

impl Difficulty {
    pub fn from_u8(v: u8) -> Difficulty {
        match v {
            0 => Difficulty::Peaceful,
            1 => Difficulty::Easy,
            3 => Difficulty::Hard,
            _ => Difficulty::Normal,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Difficulty::Peaceful => "Мирная",
            Difficulty::Easy => "Лёгкая",
            Difficulty::Normal => "Нормальная",
            Difficulty::Hard => "Сложная",
        }
    }
    pub fn next(self) -> Difficulty {
        Difficulty::from_u8((self as u8 + 1) % 4)
    }
    pub fn damage_scale(self) -> f32 {
        match self {
            Difficulty::Peaceful => 0.0,
            Difficulty::Easy => 0.5,
            Difficulty::Normal => 1.0,
            Difficulty::Hard => 1.5,
        }
    }
}

pub struct PlayerSave {
    pub pos: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub health: f32,
    pub hunger: f32,
    pub spawn: Vec3,
    pub mode: GameMode,
    pub difficulty: Difficulty,
    pub selected: u8,
    pub inventory: Inventory,
    pub time: f32,
    /// dimension the player is in (0 overworld, 1 underworld)
    pub dim: u8,
    /// the dimension the player is not in
    pub other: Option<World>,
    pub name: String,
}

struct W(Vec<u8>);
impl W {
    fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn vec3(&mut self, v: Vec3) {
        self.f32(v.x);
        self.f32(v.y);
        self.f32(v.z);
    }
    fn slot(&mut self, s: &Slot) {
        match s {
            Some(st) => {
                self.u16(st.item.0);
                self.u8(st.count);
                self.u16(st.damage);
            }
            None => {
                self.u16(0);
                self.u8(0);
                self.u16(0);
            }
        }
    }
}

struct R<'a> {
    d: &'a [u8],
    p: usize,
}
type Res<T> = Result<T, String>;
impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let s = self.d.get(self.p..self.p + n).ok_or("save file is truncated")?;
        self.p += n;
        Ok(s)
    }
    fn u8(&mut self) -> Res<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Res<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Res<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Res<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn i32(&mut self) -> Res<i32> {
        Ok(i32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Res<f32> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn vec3(&mut self) -> Res<Vec3> {
        Ok(vec3(self.f32()?, self.f32()?, self.f32()?))
    }
    fn slot(&mut self) -> Res<Slot> {
        let id = self.u16()?;
        let count = self.u8()?;
        let damage = self.u16()?;
        let item = Item(id);
        Ok(if count == 0 || !item.is_valid() { None } else { Some(Stack { item, count, damage }) })
    }
}

pub fn save(world: &World, p: &PlayerSave, other: Option<&World>) -> Vec<u8> {
    let mut w = W(Vec::with_capacity(4096 + world.edits.len() * 11));
    w.0.extend_from_slice(b"KUBO4");
    let name = p.name.as_bytes();
    let n = name.len().min(60);
    w.u8(n as u8);
    w.0.extend_from_slice(&name[..n]);
    w.0.extend_from_slice(&world.seed.to_le_bytes());
    w.f32(p.time);
    w.vec3(p.pos);
    w.f32(p.yaw);
    w.f32(p.pitch);
    w.f32(p.health);
    w.f32(p.hunger);
    w.vec3(p.spawn);
    w.u8(p.mode as u8);
    w.u8(p.difficulty as u8);
    w.u8(p.selected);
    for s in &p.inventory.slots {
        w.slot(s);
    }
    for s in &p.inventory.armor {
        w.slot(s);
    }
    w.u8(p.dim);
    write_world(&mut w, world);
    // the other dimension, if the player has visited it
    match other {
        Some(o) => {
            w.u8(1);
            write_world(&mut w, o);
        }
        None => w.u8(0),
    }
    w.0
}

fn write_world(w: &mut W, world: &World) {
    w.u32(world.edits.len() as u32);
    for (&(x, y, z), &b) in &world.edits {
        w.i32(x);
        w.u16(y as u16);
        w.i32(z);
        w.u8(b);
    }
    w.u32(world.block_entities.len() as u32);
    for (&(x, y, z), be) in &world.block_entities {
        w.i32(x);
        w.u16(y as u16);
        w.i32(z);
        match be {
            BlockEntity::Chest(slots) => {
                w.u8(0);
                w.u8(slots.len() as u8);
                for s in slots {
                    w.slot(s);
                }
            }
            BlockEntity::Furnace(f) => {
                w.u8(1);
                w.slot(&f.input);
                w.slot(&f.fuel);
                w.slot(&f.output);
                w.f32(f.burn);
                w.f32(f.burn_max);
                w.f32(f.progress);
            }
        }
    }
}

/// Name and game mode of a save, read without loading the world (for the world list).
pub fn peek(data: &[u8]) -> Option<(String, GameMode)> {
    if data.starts_with(b"KUBO1") {
        return Some(("Мой мир".into(), GameMode::Creative));
    }
    let v4 = data.starts_with(b"KUBO4");
    if !(v4 || data.starts_with(b"KUBO3") || data.starts_with(b"KUBO2")) {
        return None;
    }
    let mut r = R { d: data, p: 5 };
    let name = if v4 {
        let n = r.u8().ok()? as usize;
        String::from_utf8_lossy(r.take(n).ok()?).into_owned()
    } else {
        "Мой мир".into()
    };
    // seed, time, pos(3), yaw, pitch, health, hunger, spawn(3)
    r.take(8 + 4 * 11).ok()?;
    let mode = GameMode::from_u8(r.u8().ok()?);
    Some((name, mode))
}

pub fn load(data: &[u8]) -> Res<(World, PlayerSave)> {
    if data.starts_with(b"KUBO1") {
        // first version: only edits and position; treat it as a creative world
        let (world, pl, time) = World::from_bytes(data).map_err(|e| e.to_string())?;
        let pos = vec3(pl[0], pl[1], pl[2]);
        return Ok((
            world,
            PlayerSave {
                pos,
                yaw: pl[3],
                pitch: pl[4],
                health: 20.0,
                hunger: 20.0,
                spawn: pos,
                mode: GameMode::Creative,
                difficulty: Difficulty::Normal,
                selected: 0,
                inventory: Inventory::new(),
                time,
                dim: 0,
                other: None,
                name: "Мой мир".into(),
            },
        ));
    }
    let v4 = data.starts_with(b"KUBO4");
    let v3 = data.starts_with(b"KUBO3") || v4;
    if !data.starts_with(b"KUBO2") && !v3 {
        return Err("unknown save format".into());
    }
    let mut r = R { d: data, p: 5 };
    let name = if v4 {
        let n = r.u8()? as usize;
        String::from_utf8_lossy(r.take(n)?).into_owned()
    } else {
        "Мой мир".into()
    };
    let seed = r.u64()?;
    let time = r.f32()?;
    let pos = r.vec3()?;
    let yaw = r.f32()?;
    let pitch = r.f32()?;
    let health = r.f32()?;
    let hunger = r.f32()?;
    let spawn = r.vec3()?;
    let mode = GameMode::from_u8(r.u8()?);
    let difficulty = Difficulty::from_u8(r.u8()?);
    let selected = r.u8()?.min(8);
    let mut inventory = Inventory::new();
    for s in inventory.slots.iter_mut() {
        *s = r.slot()?;
    }
    let mut dim = 0;
    if v3 {
        for s in inventory.armor.iter_mut() {
            *s = r.slot()?;
        }
        dim = r.u8()?.min(1);
    }
    let world = read_world(&mut r, seed, dim)?;
    let other = if v3 && r.u8()? == 1 { Some(read_world(&mut r, seed, 1 - dim)?) } else { None };
    Ok((
        world,
        PlayerSave { pos, yaw, pitch, health, hunger, spawn, mode, difficulty, selected, inventory, time, dim, other, name },
    ))
}

fn read_world(r: &mut R, seed: u64, dim: u8) -> Res<World> {
    let mut world = World::new_dim(seed, dim);
    let n = r.u32()?;
    for _ in 0..n {
        let x = r.i32()?;
        let y = r.u16()? as i32;
        let z = r.i32()?;
        let b = r.u8()?;
        world.edits.insert((x, y, z), b);
        world.edits_by_chunk.entry(chunk_of(x, z)).or_default().insert((x, y, z));
    }
    let n = r.u32()?;
    for _ in 0..n {
        let x = r.i32()?;
        let y = r.u16()? as i32;
        let z = r.i32()?;
        let be = match r.u8()? {
            0 => {
                let len = r.u8()? as usize;
                let mut slots = Vec::with_capacity(len);
                for _ in 0..len {
                    slots.push(r.slot()?);
                }
                BlockEntity::Chest(slots)
            }
            _ => BlockEntity::Furnace(Furnace {
                input: r.slot()?,
                fuel: r.slot()?,
                output: r.slot()?,
                burn: r.f32()?,
                burn_max: r.f32()?,
                progress: r.f32()?,
            }),
        };
        world.block_entities.insert((x, y, z), be);
    }
    Ok(world)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::Block;

    #[test]
    fn roundtrip_v2() {
        let mut world = World::new_dim(99, 1);
        world.load_chunk(0, 0);
        world.set(3, 70, 3, Block::Chest);
        let mut chest = vec![None; 27];
        chest[4] = Some(Stack::new(Item::COAL, 12));
        world.block_entities.insert((3, 70, 3), BlockEntity::Chest(chest));
        let mut inv = Inventory::new();
        inv.add(Stack::new(Item::GEM, 5));
        let p = PlayerSave {
            pos: vec3(1.0, 2.0, 3.0),
            yaw: 0.5,
            pitch: 0.1,
            health: 13.0,
            hunger: 7.0,
            spawn: vec3(0.0, 50.0, 0.0),
            mode: GameMode::Hardcore,
            difficulty: Difficulty::Hard,
            selected: 3,
            inventory: inv,
            time: 0.4,
            dim: 1,
            other: Some(World::new_dim(99, 0)),
            name: "Тестовый мир".into(),
        };
        let bytes = save(&world, &p, p.other.as_ref());
        let (w2, p2) = load(&bytes).unwrap();
        assert_eq!(w2.seed, 99);
        assert_eq!(p2.mode, GameMode::Hardcore);
        assert_eq!(p2.difficulty, Difficulty::Hard);
        assert_eq!(p2.health, 13.0);
        assert_eq!(p2.inventory.slots[0].unwrap().item, Item::GEM);
        match &w2.block_entities[&(3, 70, 3)] {
            BlockEntity::Chest(s) => assert_eq!(s[4].unwrap().count, 12),
            _ => panic!("expected a chest"),
        }
        assert_eq!(w2.edits[&(3, 70, 3)], Block::Chest as u8);
        assert_eq!(p2.dim, 1);
        assert_eq!(p2.name, "Тестовый мир");
        assert_eq!(peek(&bytes), Some(("Тестовый мир".to_string(), GameMode::Hardcore)));
        assert_eq!(w2.generator.dim, 1);
        assert_eq!(p2.other.as_ref().unwrap().generator.dim, 0);
    }
}
