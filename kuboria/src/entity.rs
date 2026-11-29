//! Mobs, the boss, dropped items, projectiles and particles.

use crate::blocks::{tile, Block, Shape};
use crate::items::{Item, Stack};
use crate::mesher::{tile_uv, FACES};
use crate::world::{World, CH};
use macroquad::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MobKind {
    Boar,
    Ghoul,
    Spider,
    Slime,
    Guardian,
    Imp,
    MagmaSlime,
}

impl MobKind {
    /// (half width, height)
    pub fn size(self) -> (f32, f32) {
        match self {
            MobKind::Boar => (0.45, 0.9),
            MobKind::Ghoul => (0.3, 1.9),
            MobKind::Spider => (0.65, 0.8),
            MobKind::Slime | MobKind::MagmaSlime => (0.45, 0.9),
            MobKind::Guardian => (1.0, 3.0),
            MobKind::Imp => (0.3, 1.6),
        }
    }
    pub fn max_health(self) -> f32 {
        match self {
            MobKind::Boar => 10.0,
            MobKind::Ghoul => 20.0,
            MobKind::Spider => 16.0,
            MobKind::Slime => 12.0,
            MobKind::Guardian => 180.0,
            MobKind::Imp => 14.0,
            MobKind::MagmaSlime => 14.0,
        }
    }
    pub fn hostile(self) -> bool {
        self != MobKind::Boar
    }
    pub fn name(self) -> &'static str {
        match self {
            MobKind::Boar => "Кабан",
            MobKind::Ghoul => "Упырь",
            MobKind::Spider => "Паук",
            MobKind::Slime => "Слизень",
            MobKind::Guardian => "Древний Страж",
            MobKind::Imp => "Огненный бес",
            MobKind::MagmaSlime => "Магмовый слизень",
        }
    }
    fn speed(self) -> f32 {
        match self {
            MobKind::Boar => 1.6,
            MobKind::Ghoul => 2.6,
            MobKind::Spider => 3.6,
            MobKind::Slime | MobKind::MagmaSlime => 3.2,
            MobKind::Guardian => 2.4,
            MobKind::Imp => 2.8,
        }
    }
    fn damage(self) -> f32 {
        match self {
            MobKind::Boar => 0.0,
            MobKind::Ghoul => 3.0,
            MobKind::Spider => 2.0,
            MobKind::Slime => 2.0,
            MobKind::Guardian => 8.0,
            MobKind::Imp => 3.0,
            MobKind::MagmaSlime => 3.0,
        }
    }
}

pub struct Mob {
    pub kind: MobKind,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub health: f32,
    pub hurt: f32,
    attack_cd: f32,
    on_ground: bool,
    wander_yaw: f32,
    wander_t: f32,
    walking: bool,
    flee_t: f32,
    anim: f32,
    hop_t: f32,
    pub ability_t: f32,
    squash: f32,
}

impl Mob {
    pub fn new(kind: MobKind, pos: Vec3) -> Mob {
        Mob {
            kind,
            pos,
            vel: Vec3::ZERO,
            yaw: 0.0,
            health: kind.max_health(),
            hurt: 0.0,
            attack_cd: 1.0,
            on_ground: false,
            wander_yaw: 0.0,
            wander_t: 0.0,
            walking: false,
            flee_t: 0.0,
            anim: 0.0,
            hop_t: 1.0,
            ability_t: 3.0,
            squash: 0.0,
        }
    }
    pub fn center(&self) -> Vec3 {
        self.pos + vec3(0.0, self.kind.size().1 * 0.5, 0.0)
    }
}

pub struct Drop {
    pub pos: Vec3,
    vel: Vec3,
    pub stack: Stack,
    age: f32,
}

pub struct Projectile {
    pos: Vec3,
    vel: Vec3,
    life: f32,
}

struct Particle {
    pos: Vec3,
    vel: Vec3,
    life: f32,
    color: Color,
    size: f32,
    gravity: bool,
}

/// Something that happened to the player this frame.
pub enum Event {
    PlayerHit { damage: f32, from: Vec3 },
}

pub struct UpdateCtx {
    pub dt: f32,
    pub daylight: f32,
    pub player_pos: Vec3,
    /// false in creative mode or while dead: monsters ignore the player
    pub player_targetable: bool,
    /// false on peaceful difficulty
    pub hostile_spawning: bool,
    /// 0 = overworld, 1 = underworld
    pub dim: u8,
}

pub struct Entities {
    pub mobs: Vec<Mob>,
    pub drops: Vec<Drop>,
    projectiles: Vec<Projectile>,
    particles: Vec<Particle>,
    spawn_timer: f32,
    rng: u64,
}

// ------------------------------------------------------------------ physics

fn collides(world: &World, p: Vec3, hw: f32, h: f32) -> bool {
    let min = p - vec3(hw, 0.0, hw);
    let max = p + vec3(hw, h, hw);
    for x in min.x.floor() as i32..=(max.x - 1e-4).floor() as i32 {
        for y in min.y.floor() as i32..=(max.y - 1e-4).floor() as i32 {
            for z in min.z.floor() as i32..=(max.z - 1e-4).floor() as i32 {
                if world.is_solid_at(x, y, z) {
                    return true;
                }
            }
        }
    }
    false
}

/// Moves an AABB through the world. Returns (on_ground, hit_wall).
fn move_box(world: &World, pos: &mut Vec3, vel: &mut Vec3, hw: f32, h: f32, dt: f32) -> (bool, bool) {
    let steps = ((vel.length() * dt) / 0.3).ceil().clamp(1.0, 6.0) as i32;
    let sdt = dt / steps as f32;
    let mut on_ground = false;
    let mut wall = false;
    for _ in 0..steps {
        for axis in [1usize, 0, 2] {
            let mut np = *pos;
            np[axis] += vel[axis] * sdt;
            if collides(world, np, hw, h) {
                if axis == 1 {
                    if vel.y < 0.0 {
                        on_ground = true;
                        let mut snap = np;
                        snap.y = np.y.floor() + 1.0;
                        if !collides(world, snap, hw, h) {
                            *pos = snap;
                        }
                    }
                    vel.y = 0.0;
                } else {
                    wall = true;
                    vel[axis] = 0.0;
                }
            } else {
                *pos = np;
            }
        }
    }
    (on_ground, wall)
}

pub fn sky_light_at(world: &World, p: Vec3) -> f32 {
    let (x, y, z) = (p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
    let h = world.column_height(x, z);
    if y > h { 1.0 } else { (1.0 - (h - y) as f32 * 0.17).max(0.12) }
}

fn ray_box(origin: Vec3, dir: Vec3, min: Vec3, max: Vec3) -> Option<f32> {
    let mut t0: f32 = 0.0;
    let mut t1: f32 = f32::INFINITY;
    for a in 0..3 {
        if dir[a].abs() < 1e-8 {
            if origin[a] < min[a] || origin[a] > max[a] {
                return None;
            }
        } else {
            let inv = 1.0 / dir[a];
            let (mut ta, mut tb) = ((min[a] - origin[a]) * inv, (max[a] - origin[a]) * inv);
            if ta > tb {
                std::mem::swap(&mut ta, &mut tb);
            }
            t0 = t0.max(ta);
            t1 = t1.min(tb);
            if t0 > t1 {
                return None;
            }
        }
    }
    Some(t0)
}

impl Entities {
    pub fn new(seed: u64) -> Entities {
        Entities {
            mobs: Vec::new(),
            drops: Vec::new(),
            projectiles: Vec::new(),
            particles: Vec::new(),
            spawn_timer: 2.0,
            rng: seed | 1,
        }
    }

    pub fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn boss(&self) -> Option<&Mob> {
        self.mobs.iter().find(|m| m.kind == MobKind::Guardian)
    }

    pub fn spawn_drop(&mut self, pos: Vec3, stack: Stack) {
        let v = vec3(self.rand() - 0.5, 0.5, self.rand() - 0.5) * vec3(3.0, 4.0, 3.0);
        self.drops.push(Drop { pos, vel: v, stack, age: 0.0 });
    }

    pub fn burst(&mut self, pos: Vec3, color: Color, n: usize, speed: f32) {
        for _ in 0..n {
            let v = vec3(self.rand() - 0.5, self.rand() * 0.8 + 0.2, self.rand() - 0.5) * speed;
            let size = 0.06 + self.rand() * 0.08;
            let life = 0.5 + self.rand() * 0.5;
            self.particles.push(Particle { pos, vel: v, life, color, size, gravity: true });
        }
    }

    /// Block-breaking crumbs using the block's average color.
    pub fn block_burst(&mut self, pos: Vec3, color: Color) {
        self.burst(pos, color, 14, 4.0);
    }

    pub fn summon_boss(&mut self, at: Vec3) {
        self.mobs.retain(|m| m.kind != MobKind::Guardian);
        self.mobs.push(Mob::new(MobKind::Guardian, at));
        self.burst(at + vec3(0.0, 1.5, 0.0), Color::new(0.4, 1.0, 0.95, 1.0), 60, 9.0);
    }

    /// Nearest mob hit by a ray, within `max` blocks: (index, distance).
    pub fn ray_mob(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<(usize, f32)> {
        let mut best = None;
        for (i, m) in self.mobs.iter().enumerate() {
            let (hw, h) = m.kind.size();
            let min = m.pos - vec3(hw, 0.0, hw);
            let maxp = m.pos + vec3(hw, h, hw);
            if let Some(t) = ray_box(origin, dir, min, maxp) {
                if t <= max && best.map_or(true, |(_, bt)| t < bt) {
                    best = Some((i, t));
                }
            }
        }
        best
    }

    /// Player attacks mob `i`. Returns true if it died.
    pub fn hit_mob(&mut self, i: usize, damage: f32, from: Vec3) -> bool {
        let m = &mut self.mobs[i];
        if m.hurt > 0.25 {
            return false; // short invulnerability after a hit
        }
        m.health -= damage;
        m.hurt = 0.4;
        let mut dir = m.pos - from;
        dir.y = 0.0;
        let dir = dir.normalize_or_zero();
        let kb = if m.kind == MobKind::Guardian { 1.0 } else { 6.0 };
        m.vel += dir * kb + vec3(0.0, if m.kind == MobKind::Guardian { 0.0 } else { 4.5 }, 0.0);
        if m.kind == MobKind::Boar {
            m.flee_t = 5.0;
        }
        let center = m.center();
        self.burst(center, Color::new(0.8, 0.1, 0.1, 1.0), 6, 3.0);
        if self.mobs[i].health <= 0.0 {
            self.kill(i);
            return true;
        }
        false
    }

    fn kill(&mut self, i: usize) {
        let m = self.mobs.remove(i);
        let c = m.center();
        self.burst(c, Color::new(0.9, 0.9, 0.9, 1.0), 20, 4.0);
        let r = self.rand();
        let n = |a: u8, b: u8, r: f32| a + ((b - a + 1) as f32 * r) as u8;
        let mut drops = Vec::new();
        match m.kind {
            MobKind::Boar => {
                drops.push(Stack::new(Item::RAW_MEAT, n(1, 3, r)));
                let hide = n(0, 2, self.rand());
                if hide > 0 {
                    drops.push(Stack::new(Item::HIDE, hide));
                }
            }
            MobKind::Imp => {
                drops.push(Stack::new(Item::COAL, n(0, 2, r).max(1)));
                if self.rand() < 0.15 {
                    drops.push(Stack::one(Item::GOLD_INGOT));
                }
            }
            MobKind::MagmaSlime => drops.push(Stack::new(Item::SLIMEBALL, n(1, 2, r))),
            MobKind::Ghoul => {
                let c = n(0, 2, r);
                if c > 0 {
                    drops.push(Stack::new(Item::ROTTEN, c));
                }
                if self.rand() < 0.06 {
                    drops.push(Stack::one(Item::IRON_INGOT));
                }
            }
            MobKind::Spider => {
                let c = n(0, 2, r);
                if c > 0 {
                    drops.push(Stack::new(Item::SILK, c));
                }
            }
            MobKind::Slime => drops.push(Stack::new(Item::SLIMEBALL, n(1, 2, r))),
            MobKind::Guardian => {
                drops.push(Stack::one(Item::GUARDIAN_CORE));
                drops.push(Stack::new(Item::GEM, 8));
                drops.push(Stack::new(Item::GOLD_INGOT, 10));
                self.burst(c, Color::new(0.4, 1.0, 0.95, 1.0), 120, 12.0);
            }
        }
        for d in drops {
            self.spawn_drop(c, d);
        }
    }

    fn try_spawn(&mut self, world: &World, ctx: &UpdateCtx) {
        let passive = self.mobs.iter().filter(|m| m.kind == MobKind::Boar).count();
        let hostile = self.mobs.iter().filter(|m| m.kind.hostile() && m.kind != MobKind::Guardian).count();
        let a = self.rand() * std::f32::consts::TAU;
        let d = 22.0 + self.rand() * 22.0;
        let x = (ctx.player_pos.x + a.cos() * d).floor() as i32;
        let z = (ctx.player_pos.z + a.sin() * d).floor() as i32;
        if ctx.dim == 1 {
            // the underworld is always dark: monsters on any ledge
            if !ctx.hostile_spawning || hostile >= 14 || !world.is_loaded(x.div_euclid(16), z.div_euclid(16)) {
                return;
            }
            let start = crate::world::UW_LAVA + 1 + (self.rand() * 40.0) as i32;
            for y in start..crate::world::UW_TOP - 2 {
                if world.get(x, y, z) == Block::Air
                    && world.get(x, y + 1, z) == Block::Air
                    && world.get(x, y - 1, z).is_solid()
                    && world.block_light_near(x, y, z) < 12
                {
                    let kind = if self.rand() < 0.6 { MobKind::Imp } else { MobKind::MagmaSlime };
                    let p = vec3(x as f32 + 0.5, y as f32, z as f32 + 0.5);
                    let (hw, hgt) = kind.size();
                    if !collides(world, p, hw, hgt) {
                        self.mobs.push(Mob::new(kind, p));
                    }
                    break;
                }
            }
            return;
        }
        let h = world.column_height(x, z);
        if h < 0 || h >= CH - 3 {
            return; // unloaded or invalid column
        }
        let surface_ok = world.get(x, h + 1, z) == Block::Air && world.get(x, h + 2, z) == Block::Air;
        let roll = self.rand();
        if roll < 0.5 {
            // animals on grass in daylight
            if passive < 8 && ctx.daylight > 0.5 && surface_ok && world.get(x, h, z) == Block::Grass {
                let group = 1 + (self.rand() * 3.0) as i32;
                for i in 0..group {
                    let p = vec3(x as f32 + 0.5 + i as f32 * 0.7, h as f32 + 1.0, z as f32 + 0.5);
                    self.mobs.push(Mob::new(MobKind::Boar, p));
                }
            }
            return;
        }
        if !ctx.hostile_spawning || hostile >= 12 {
            return;
        }
        // monsters: on the surface at night, or in dark caves at any time
        let mut spot = None;
        if ctx.daylight < 0.35 && surface_ok && world.get(x, h, z) != Block::Water && world.block_light_near(x, h + 1, z) < 8 {
            spot = Some(vec3(x as f32 + 0.5, h as f32 + 1.0, z as f32 + 0.5));
        } else {
            for _ in 0..6 {
                let y = 4 + (self.rand() * (h - 6).max(1) as f32) as i32;
                if world.get(x, y, z) == Block::Air
                    && world.get(x, y + 1, z) == Block::Air
                    && world.get(x, y - 1, z).is_solid()
                    && sky_light_at(world, vec3(x as f32, y as f32, z as f32)) < 0.3
                    && world.block_light_near(x, y, z) < 8
                {
                    spot = Some(vec3(x as f32 + 0.5, y as f32, z as f32 + 0.5));
                    break;
                }
            }
        }
        if let Some(p) = spot {
            let r = self.rand();
            let kind = if r < 0.5 {
                MobKind::Ghoul
            } else if r < 0.8 {
                MobKind::Spider
            } else {
                MobKind::Slime
            };
            let (hw, hgt) = kind.size();
            if !collides(world, p, hw, hgt) {
                self.mobs.push(Mob::new(kind, p));
            }
        }
    }

    pub fn update(&mut self, world: &World, ctx: &UpdateCtx) -> Vec<Event> {
        let dt = ctx.dt;
        let mut events = Vec::new();
        self.spawn_timer -= dt;
        if self.spawn_timer <= 0.0 {
            self.spawn_timer = 1.0;
            self.try_spawn(world, ctx);
        }
        let target = ctx.player_pos;
        let player_center = target + vec3(0.0, 0.9, 0.0);

        // despawn far mobs (never the boss)
        self.mobs.retain(|m| m.kind == MobKind::Guardian || m.pos.distance(target) < 80.0);
        if !ctx.hostile_spawning {
            self.mobs.retain(|m| !m.kind.hostile() || m.kind == MobKind::Guardian);
        }

        let mut new_projectiles = Vec::new();
        let n = self.mobs.len();
        for i in 0..n {
            let r1 = self.rand();
            let r2 = self.rand();
            let m = &mut self.mobs[i];
            let (hw, h) = m.kind.size();
            m.hurt = (m.hurt - dt).max(0.0);
            m.attack_cd -= dt;
            m.flee_t -= dt;
            m.hop_t -= dt;
            m.ability_t -= dt;
            m.squash = (m.squash - dt * 3.0).max(0.0);

            let to_player = target - m.pos;
            let dist = Vec2::new(to_player.x, to_player.z).length();
            let feet = world.get(m.pos.x.floor() as i32, (m.pos.y + 0.3).floor() as i32, m.pos.z.floor() as i32);
            let in_water = feet == Block::Water || feet == Block::Lava;
            let chasing = m.kind.hostile() && ctx.player_targetable && dist < 24.0;

            // choose a direction
            let mut want = Vec3::ZERO;
            let speed = m.kind.speed();
            if chasing {
                m.yaw = to_player.z.atan2(to_player.x);
                if m.kind != MobKind::Guardian || dist > 5.0 {
                    want = vec3(m.yaw.cos(), 0.0, m.yaw.sin()) * speed;
                }
            } else if m.kind == MobKind::Boar && m.flee_t > 0.0 {
                m.yaw = (-to_player.z).atan2(-to_player.x);
                want = vec3(m.yaw.cos(), 0.0, m.yaw.sin()) * 4.2;
            } else {
                m.wander_t -= dt;
                if m.wander_t <= 0.0 {
                    m.wander_t = 2.0 + r1 * 4.0;
                    m.walking = r2 < 0.6;
                    m.wander_yaw = r1 * std::f32::consts::TAU * 7.3;
                }
                if m.walking {
                    m.yaw += (m.wander_yaw - m.yaw).sin() * dt * 3.0;
                    want = vec3(m.yaw.cos(), 0.0, m.yaw.sin()) * speed * 0.55;
                }
            }

            if m.kind == MobKind::Imp && chasing && dist > 4.0 && dist < 18.0 && m.ability_t <= 0.0 {
                m.ability_t = 3.0 + r2 * 1.5;
                let from = m.pos + vec3(0.0, 1.4, 0.0);
                let dir = (player_center - from).normalize_or_zero();
                new_projectiles.push(Projectile { pos: from + dir * 0.6, vel: dir * 10.0, life: 5.0 });
            }
            match m.kind {
                MobKind::Slime | MobKind::MagmaSlime => {
                    // slimes only move by hopping
                    if m.on_ground {
                        m.vel.x *= 0.5;
                        m.vel.z *= 0.5;
                        if m.hop_t <= 0.0 && (want.length_squared() > 0.0 || r1 < 0.02) {
                            m.hop_t = 1.0 + r2 * 0.8;
                            m.vel.x = want.x;
                            m.vel.z = want.z;
                            m.vel.y = 6.5;
                            m.squash = 1.0;
                        }
                    }
                }
                MobKind::Guardian => {
                    // hover about two blocks above the ground
                    let ground = world.column_height(m.pos.x.floor() as i32, m.pos.z.floor() as i32) as f32 + 1.0;
                    let target_y = ground.max(target.y - 1.0) + 1.5;
                    m.vel.y += ((target_y - m.pos.y) * 3.0 - m.vel.y) * (dt * 2.0).min(1.0);
                    m.vel.x += (want.x - m.vel.x) * (dt * 2.0).min(1.0);
                    m.vel.z += (want.z - m.vel.z) * (dt * 2.0).min(1.0);
                    if chasing && m.ability_t <= 0.0 {
                        m.ability_t = 3.2;
                        if dist < 6.5 {
                            // ground slam
                            m.squash = 1.0;
                            events.push(Event::PlayerHit { damage: m.kind.damage(), from: m.pos });
                        } else {
                            let from = m.pos + vec3(0.0, 2.6, 0.0);
                            let dir = (player_center - from).normalize_or_zero();
                            for k in -1..=1 {
                                let side = vec3(-dir.z, 0.0, dir.x) * (k as f32 * 0.18);
                                new_projectiles.push(Projectile {
                                    pos: from,
                                    vel: (dir + side).normalize() * 11.0,
                                    life: 6.0,
                                });
                            }
                        }
                    }
                }
                _ => {
                    let accel = if m.on_ground { 10.0 } else { 2.0 };
                    let k = (accel * dt).min(1.0);
                    m.vel.x += (want.x - m.vel.x) * k;
                    m.vel.z += (want.z - m.vel.z) * k;
                }
            }

            if m.kind != MobKind::Guardian {
                if in_water {
                    m.vel.y = (m.vel.y + 14.0 * dt).min(2.0); // float
                } else {
                    m.vel.y = (m.vel.y - 28.0 * dt).max(-50.0);
                }
            }
            let (ground, wall) = move_box(world, &mut m.pos, &mut m.vel, hw, h, dt);
            m.on_ground = ground;
            if wall && want.length_squared() > 0.0 {
                if m.kind == MobKind::Spider {
                    m.vel.y = 4.0; // climbs walls
                } else if ground && m.kind != MobKind::Slime {
                    m.vel.y = 8.6;
                }
            }
            let hs = Vec2::new(m.vel.x, m.vel.z).length();
            m.anim += hs * dt * 2.2;

            // melee attack
            if chasing && m.kind != MobKind::Guardian && m.attack_cd <= 0.0 {
                let reach = hw + 0.9;
                let vertical = (target.y - m.pos.y).abs();
                if dist < reach && vertical < h.max(1.5) {
                    m.attack_cd = 1.0;
                    events.push(Event::PlayerHit { damage: m.kind.damage(), from: m.pos });
                }
            }
        }
        self.projectiles.extend(new_projectiles);

        // projectiles
        let mut i = 0;
        while i < self.projectiles.len() {
            let p = &mut self.projectiles[i];
            p.pos += p.vel * dt;
            p.life -= dt;
            let hit_player = ctx.player_targetable && p.pos.distance(player_center) < 1.0;
            let hit_block = world.is_solid_at(p.pos.x.floor() as i32, p.pos.y.floor() as i32, p.pos.z.floor() as i32);
            if hit_player || hit_block || p.life <= 0.0 {
                let pos = p.pos;
                if hit_player {
                    events.push(Event::PlayerHit { damage: 5.0, from: pos - p.vel });
                }
                self.projectiles.remove(i);
                self.burst(pos, Color::new(1.0, 0.55, 0.1, 1.0), 12, 5.0);
            } else {
                if self.rand() < 0.5 {
                    let pp = self.projectiles[i].pos;
                    self.particles.push(Particle {
                        pos: pp,
                        vel: Vec3::ZERO,
                        life: 0.4,
                        color: Color::new(1.0, 0.75, 0.2, 1.0),
                        size: 0.15,
                        gravity: false,
                    });
                }
                i += 1;
            }
        }

        // dropped items
        for d in self.drops.iter_mut() {
            d.age += dt;
            d.vel.y = (d.vel.y - 20.0 * dt).max(-20.0);
            d.vel.x *= 1.0 - (3.0 * dt).min(1.0);
            d.vel.z *= 1.0 - (3.0 * dt).min(1.0);
            // magnet towards the player when close
            let to = player_center - d.pos;
            if d.age > 0.6 && to.length() < 2.2 {
                d.vel += to.normalize_or_zero() * 30.0 * dt;
            }
            let (_, _) = move_box(world, &mut d.pos, &mut d.vel, 0.12, 0.25, dt);
        }
        self.drops.retain(|d| d.age < 300.0 && d.pos.y > -20.0);

        // particles
        for p in self.particles.iter_mut() {
            p.life -= dt;
            if p.gravity {
                p.vel.y -= 14.0 * dt;
            }
            p.pos += p.vel * dt;
        }
        self.particles.retain(|p| p.life > 0.0);

        events
    }

    /// Picks up items near the player. Returns true if anything was picked up.
    pub fn collect(&mut self, player_pos: Vec3, mut give: impl FnMut(Stack) -> u8) -> bool {
        let center = player_pos + vec3(0.0, 0.9, 0.0);
        let mut any = false;
        for d in self.drops.iter_mut() {
            if d.age > 0.6 && d.pos.distance(center) < 1.3 && d.stack.count > 0 {
                let left = give(d.stack);
                if left < d.stack.count {
                    any = true;
                }
                d.stack.count = left;
            }
        }
        self.drops.retain(|d| d.stack.count > 0);
        any
    }

    // ------------------------------------------------------------ drawing

    pub fn draw(&self, world: &World, atlas: &Texture2D, daylight: f32, cam_pos: Vec3) {
        let light_at = |p: Vec3| {
            let blk = world.block_light_near(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32) as f32 / 15.0;
            let base = if world.generator.dim == 1 { 0.35 } else { 0.1 };
            (base + (sky_light_at(world, p) * daylight).max(blk) * (1.0 - base)).min(1.0)
        };
        for m in &self.mobs {
            if m.pos.distance(cam_pos) > 120.0 {
                continue;
            }
            draw_mob(m, atlas, light_at(m.center()));
        }
        for d in &self.drops {
            draw_drop(d, atlas, light_at(d.pos), cam_pos);
        }
        for p in &self.projectiles {
            draw_cube(p.pos, vec3(0.4, 0.4, 0.4), None, Color::new(1.0, 0.6, 0.1, 1.0));
            draw_cube(p.pos, vec3(0.25, 0.25, 0.25), None, Color::new(1.0, 0.95, 0.6, 1.0));
        }
        for p in &self.particles {
            let s = p.size * (p.life * 2.0).min(1.0);
            draw_cube(p.pos, vec3(s, s, s), None, p.color);
        }
    }
}

// ------------------------------------------------------------------ box models

struct Builder {
    verts: Vec<macroquad::models::Vertex>,
    idx: Vec<u16>,
    uv: (f32, f32, f32),
}

impl Builder {
    fn new(tile_id: u16) -> Builder {
        Builder { verts: Vec::new(), idx: Vec::new(), uv: tile_uv(tile_id) }
    }

    /// Adds a box from `min` to `max` in part space, transformed by `m`.
    fn cuboid(&mut self, m: &Mat4, min: Vec3, max: Vec3, color: Color) {
        let (u0, v0, s) = self.uv;
        for f in FACES.iter() {
            let base = self.verts.len() as u16;
            let shade = f.shade;
            let c = Color::new(color.r * shade, color.g * shade, color.b * shade, color.a);
            for (cu, cv) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                let corner = [
                    f.origin[0] + f.u[0] * cu + f.v[0] * cv,
                    f.origin[1] + f.u[1] * cu + f.v[1] * cv,
                    f.origin[2] + f.u[2] * cu + f.v[2] * cv,
                ];
                let local = vec3(
                    if corner[0] == 1 { max.x } else { min.x },
                    if corner[1] == 1 { max.y } else { min.y },
                    if corner[2] == 1 { max.z } else { min.z },
                );
                let p = m.transform_point3(local);
                self.verts.push(macroquad::models::Vertex::new2(
                    p,
                    vec2(u0 + cu as f32 * s, v0 + (1 - cv) as f32 * s),
                    c,
                ));
            }
            self.idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    fn flush(self, atlas: &Texture2D) {
        draw_mesh(&Mesh { vertices: self.verts, indices: self.idx, texture: Some(atlas.clone()) });
    }
}

fn lit(c: Color, light: f32, hurt: bool) -> Color {
    if hurt {
        Color::new((c.r * light + 0.6).min(1.0), c.g * light * 0.4, c.b * light * 0.4, c.a)
    } else {
        Color::new(c.r * light, c.g * light, c.b * light, c.a)
    }
}

fn rgb(r: f32, g: f32, b: f32) -> Color {
    Color::new(r, g, b, 1.0)
}

/// Rotation of a limb around the model's side axis (z) through a pivot.
fn limb(model: &Mat4, pivot: Vec3, angle: f32) -> Mat4 {
    *model * Mat4::from_translation(pivot) * Mat4::from_rotation_z(angle) * Mat4::from_translation(-pivot)
}

fn draw_mob(m: &Mob, atlas: &Texture2D, light: f32) {
    let hurt = m.hurt > 0.15;
    let model = Mat4::from_translation(m.pos) * Mat4::from_rotation_y(-m.yaw);
    let swing = (m.anim * 2.0).sin() * 0.7;
    let mut b = Builder::new(tile::MOB_SKIN);
    let l = |c: Color| lit(c, light, hurt);
    let glow = |c: Color| if hurt { Color::new(1.0, 0.3, 0.3, 1.0) } else { c };
    match m.kind {
        MobKind::Boar => {
            let fur = l(rgb(0.45, 0.29, 0.19));
            let dark = l(rgb(0.25, 0.16, 0.1));
            b.cuboid(&model, vec3(-0.5, 0.3, -0.3), vec3(0.5, 0.85, 0.3), fur);
            b.cuboid(&model, vec3(-0.4, 0.85, -0.05), vec3(0.4, 0.92, 0.05), dark);
            b.cuboid(&model, vec3(0.45, 0.38, -0.22), vec3(0.85, 0.8, 0.22), fur);
            b.cuboid(&model, vec3(0.85, 0.42, -0.11), vec3(0.97, 0.6, 0.11), l(rgb(0.78, 0.52, 0.47)));
            b.cuboid(&model, vec3(0.8, 0.4, 0.12), vec3(0.92, 0.5, 0.17), l(rgb(0.95, 0.93, 0.85)));
            b.cuboid(&model, vec3(0.8, 0.4, -0.17), vec3(0.92, 0.5, -0.12), l(rgb(0.95, 0.93, 0.85)));
            b.cuboid(&model, vec3(0.85, 0.66, 0.1), vec3(0.86, 0.72, 0.16), rgb(0.05, 0.05, 0.05));
            b.cuboid(&model, vec3(0.85, 0.66, -0.16), vec3(0.86, 0.72, -0.1), rgb(0.05, 0.05, 0.05));
            for (i, (x, z)) in [(0.3, 0.18), (0.3, -0.18), (-0.3, 0.18), (-0.3, -0.18)].into_iter().enumerate() {
                let a = if i % 3 == 0 { swing } else { -swing };
                let lm = limb(&model, vec3(x, 0.35, z), a);
                b.cuboid(&lm, vec3(x - 0.08, 0.0, z - 0.08), vec3(x + 0.08, 0.35, z + 0.08), dark);
            }
        }
        MobKind::Ghoul => {
            let skin = l(rgb(0.48, 0.58, 0.43));
            let cloth = l(rgb(0.33, 0.28, 0.24));
            let pants = l(rgb(0.24, 0.26, 0.34));
            for (z, a) in [(0.12, swing), (-0.12, -swing)] {
                let lm = limb(&model, vec3(0.0, 0.75, z), a);
                b.cuboid(&lm, vec3(-0.11, 0.0, z - 0.11), vec3(0.11, 0.75, z + 0.11), pants);
            }
            b.cuboid(&model, vec3(-0.15, 0.75, -0.25), vec3(0.15, 1.45, 0.25), cloth);
            let sway = (m.anim * 1.3).sin() * 0.15;
            for (z0, z1, a) in [(0.25, 0.45, sway), (-0.45, -0.25, -sway)] {
                let lm = limb(&model, vec3(0.0, 1.35, 0.0), a);
                b.cuboid(&lm, vec3(0.0, 1.25, z0), vec3(0.65, 1.45, z1), skin);
            }
            b.cuboid(&model, vec3(-0.22, 1.45, -0.22), vec3(0.22, 1.9, 0.22), skin);
            let eye = glow(rgb(1.0, 0.2, 0.15));
            b.cuboid(&model, vec3(0.22, 1.66, 0.06), vec3(0.23, 1.72, 0.14), eye);
            b.cuboid(&model, vec3(0.22, 1.66, -0.14), vec3(0.23, 1.72, -0.06), eye);
            b.cuboid(&model, vec3(0.22, 1.52, -0.08), vec3(0.23, 1.56, 0.08), rgb(0.08, 0.05, 0.05));
        }
        MobKind::Spider => {
            let body = l(rgb(0.2, 0.17, 0.19));
            let mark = l(rgb(0.6, 0.12, 0.1));
            b.cuboid(&model, vec3(-0.8, 0.25, -0.4), vec3(-0.1, 0.75, 0.4), body);
            b.cuboid(&model, vec3(-0.6, 0.75, -0.08), vec3(-0.25, 0.77, 0.08), mark);
            b.cuboid(&model, vec3(-0.15, 0.25, -0.25), vec3(0.25, 0.55, 0.25), body);
            b.cuboid(&model, vec3(0.25, 0.25, -0.22), vec3(0.55, 0.55, 0.22), body);
            let eye = glow(rgb(0.9, 0.1, 0.1));
            for (y, z) in [(0.45, 0.08), (0.45, -0.08), (0.37, 0.15), (0.37, -0.15)] {
                b.cuboid(&model, vec3(0.55, y, z - 0.03), vec3(0.56, y + 0.05, z + 0.03), eye);
            }
            for (i, x) in [-0.3f32, -0.1, 0.1, 0.3].into_iter().enumerate() {
                for side in [1.0f32, -1.0] {
                    let off = ((m.anim * 2.5) + i as f32 * 1.3 + side).sin() * 0.1;
                    let x = x + off;
                    let (za, zb) = if side > 0.0 { (0.25, 0.8) } else { (-0.8, -0.25) };
                    b.cuboid(&model, vec3(x - 0.03, 0.4, za), vec3(x + 0.03, 0.46, zb), body);
                    let zf = if side > 0.0 { 0.8 } else { -0.86 };
                    b.cuboid(&model, vec3(x - 0.03, 0.0, zf), vec3(x + 0.03, 0.46, zf + 0.06), body);
                }
            }
        }
        MobKind::Slime | MobKind::MagmaSlime => {
            let magma = m.kind == MobKind::MagmaSlime;
            let sq = m.squash * 0.25;
            let sm = model * Mat4::from_scale(vec3(1.0 + sq * 0.5, 1.0 - sq, 1.0 + sq * 0.5));
            let mut core = if magma { glow(rgb(1.0, 0.55, 0.1)) } else { l(rgb(0.25, 0.6, 0.25)) };
            core.a = 1.0;
            b.cuboid(&sm, vec3(-0.22, 0.2, -0.22), vec3(0.22, 0.6, 0.22), core);
            let eye = if magma { glow(rgb(1.0, 0.9, 0.3)) } else { rgb(0.05, 0.1, 0.05) };
            b.cuboid(&sm, vec3(0.44, 0.55, 0.1), vec3(0.46, 0.68, 0.2), eye);
            b.cuboid(&sm, vec3(0.44, 0.55, -0.2), vec3(0.46, 0.68, -0.1), eye);
            let mut outer = if magma { l(rgb(0.35, 0.12, 0.08)) } else { l(rgb(0.45, 0.88, 0.4)) };
            outer.a = if magma { 0.85 } else { 0.7 };
            b.cuboid(&sm, vec3(-0.45, 0.0, -0.45), vec3(0.45, 0.9, 0.45), outer);
        }
        MobKind::Imp => {
            let skin = l(rgb(0.62, 0.16, 0.12));
            let dark = l(rgb(0.3, 0.08, 0.07));
            for (z, a) in [(0.1, swing), (-0.1, -swing)] {
                let lm = limb(&model, vec3(0.0, 0.6, z), a);
                b.cuboid(&lm, vec3(-0.09, 0.0, z - 0.09), vec3(0.09, 0.6, z + 0.09), dark);
            }
            b.cuboid(&model, vec3(-0.14, 0.6, -0.22), vec3(0.14, 1.18, 0.22), skin);
            for (z0, z1, a) in [(0.22, 0.36, -swing * 0.6), (-0.36, -0.22, swing * 0.6)] {
                let lm = limb(&model, vec3(0.0, 1.1, 0.0), a);
                b.cuboid(&lm, vec3(-0.07, 0.62, z0), vec3(0.07, 1.14, z1), skin);
            }
            b.cuboid(&model, vec3(-0.2, 1.18, -0.2), vec3(0.2, 1.56, 0.2), skin);
            // horns
            b.cuboid(&model, vec3(-0.04, 1.56, 0.1), vec3(0.04, 1.72, 0.17), l(rgb(0.15, 0.1, 0.08)));
            b.cuboid(&model, vec3(-0.04, 1.56, -0.17), vec3(0.04, 1.72, -0.1), l(rgb(0.15, 0.1, 0.08)));
            let eye = glow(rgb(1.0, 0.85, 0.2));
            b.cuboid(&model, vec3(0.2, 1.38, 0.05), vec3(0.21, 1.44, 0.12), eye);
            b.cuboid(&model, vec3(0.2, 1.38, -0.12), vec3(0.21, 1.44, -0.05), eye);
            // small wings
            let flap = (get_time() as f32 * 9.0).sin() * 0.4;
            for (s, z) in [(1.0f32, 0.18), (-1.0, -0.18)] {
                let wm = model
                    * Mat4::from_translation(vec3(-0.14, 1.05, z))
                    * Mat4::from_rotation_x(s * (0.5 + flap));
                b.cuboid(&wm, vec3(-0.02, 0.0, 0.0), vec3(0.0, 0.35, 0.35 * s), dark);
            }
        }
        MobKind::Guardian => {
            let stone = l(rgb(0.46, 0.46, 0.52));
            let dark = l(rgb(0.3, 0.3, 0.36));
            let cyan = glow(rgb(0.45, 1.0, 0.95));
            b.cuboid(&model, vec3(-0.7, 0.8, -0.9), vec3(0.7, 2.4, 0.9), stone);
            b.cuboid(&model, vec3(-0.75, 0.6, -0.6), vec3(0.75, 0.8, 0.6), dark);
            b.cuboid(&model, vec3(-0.5, 2.4, -0.5), vec3(0.6, 3.0, 0.5), stone);
            b.cuboid(&model, vec3(0.6, 2.6, -0.35), vec3(0.62, 2.75, 0.35), cyan);
            b.cuboid(&model, vec3(0.7, 1.4, -0.2), vec3(0.76, 1.8, 0.2), cyan);
            let slam = m.squash;
            for (z0, z1, s) in [(0.9, 1.3, 1.0f32), (-1.3, -0.9, -1.0)] {
                let a = (m.anim * 1.2).sin() * 0.25 * s - slam * 1.2;
                let lm = limb(&model, vec3(0.0, 2.2, 0.0), a);
                b.cuboid(&lm, vec3(-0.25, 0.6, z0), vec3(0.25, 2.3, z1), dark);
                b.cuboid(&lm, vec3(0.25, 0.8, z0 + 0.1), vec3(0.27, 1.0, z1 - 0.1), cyan);
            }
            let t = get_time() as f32;
            for k in 0..3 {
                let a = t * 1.5 + k as f32 * 2.094;
                let c = vec3(a.cos() * 1.7, 1.6 + (t * 2.0 + k as f32).sin() * 0.3, a.sin() * 1.7);
                b.cuboid(&model, c - vec3(0.18, 0.18, 0.18), c + vec3(0.18, 0.18, 0.18), dark);
            }
        }
    }
    b.flush(atlas);
}

fn draw_drop(d: &Drop, atlas: &Texture2D, light: f32, cam: Vec3) {
    let t = get_time() as f32;
    let bob = (t * 2.5 + d.pos.x).sin() * 0.06 + 0.12;
    let p = d.pos + vec3(0.0, bob, 0.0);
    let c = Color::new(light, light, light, 1.0);
    if let Some(block) = d.stack.item.as_block().filter(|b| b.shape() == Shape::Cube) {
        let tiles = block.tiles();
        let m = Mat4::from_translation(p) * Mat4::from_rotation_y(t * 1.5);
        let mut verts = Vec::new();
        let mut idx = Vec::new();
        let s = 0.13;
        for (fi, f) in FACES.iter().enumerate() {
            let (u0, v0, ts) = tile_uv(tiles[fi]);
            let base = verts.len() as u16;
            let shade = f.shade;
            for (cu, cv) in [(0, 0), (1, 0), (1, 1), (0, 1)] {
                let corner = [
                    f.origin[0] + f.u[0] * cu + f.v[0] * cv,
                    f.origin[1] + f.u[1] * cu + f.v[1] * cv,
                    f.origin[2] + f.u[2] * cu + f.v[2] * cv,
                ];
                let local = vec3(
                    (corner[0] as f32 * 2.0 - 1.0) * s,
                    (corner[1] as f32 * 2.0 - 1.0) * s,
                    (corner[2] as f32 * 2.0 - 1.0) * s,
                );
                verts.push(macroquad::models::Vertex::new2(
                    m.transform_point3(local),
                    vec2(u0 + cu as f32 * ts, v0 + (1 - cv) as f32 * ts),
                    Color::new(c.r * shade, c.g * shade, c.b * shade, 1.0),
                ));
            }
            idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
        draw_mesh(&Mesh { vertices: verts, indices: idx, texture: Some(atlas.clone()) });
    } else {
        // flat sprite turned towards the camera
        let (u0, v0, ts) = tile_uv(d.stack.item.icon_tile());
        let to_cam = cam - p;
        let right = vec3(-to_cam.z, 0.0, to_cam.x).normalize_or_zero() * 0.2;
        let up = vec3(0.0, 0.4, 0.0);
        let base = p - right - up * 0.5;
        let verts = vec![
            macroquad::models::Vertex::new2(base, vec2(u0, v0 + ts), c),
            macroquad::models::Vertex::new2(base + right * 2.0, vec2(u0 + ts, v0 + ts), c),
            macroquad::models::Vertex::new2(base + right * 2.0 + up, vec2(u0 + ts, v0), c),
            macroquad::models::Vertex::new2(base + up, vec2(u0, v0), c),
        ];
        draw_mesh(&Mesh { vertices: verts, indices: vec![0, 1, 2, 0, 2, 3], texture: Some(atlas.clone()) });
    }
}
