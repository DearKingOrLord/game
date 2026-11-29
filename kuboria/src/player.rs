//! First-person player: movement, collision, ray picking.

use crate::blocks::Block;
use crate::world::World;
use macroquad::prelude::*;

pub const HALF_W: f32 = 0.3;
pub const HEIGHT: f32 = 1.8;
pub const EYE: f32 = 1.62;

pub struct Player {
    pub pos: Vec3, // feet, centre
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub flying: bool,
    pub in_water: bool,
    pub head_in_water: bool,
    pub in_lava: bool,
    pub head_in_lava: bool,
    pub sprinting: bool,
    bob: f32,
    // survival
    pub health: f32,
    pub hunger: f32,
    pub air: f32,
    pub hurt_timer: f32,
    /// highest point of the current fall
    fall_peak: f32,
    /// fall distance of the last landing, read and cleared by the game
    pub landed_fall: f32,
}

pub struct Input {
    pub forward: f32,
    pub strafe: f32,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
}

impl Player {
    pub fn new(pos: Vec3) -> Player {
        Player {
            pos,
            vel: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            on_ground: false,
            flying: false,
            in_water: false,
            head_in_water: false,
            in_lava: false,
            head_in_lava: false,
            sprinting: false,
            bob: 0.0,
            health: 20.0,
            hunger: 20.0,
            air: 10.0,
            hurt_timer: 0.0,
            fall_peak: pos.y,
            landed_fall: 0.0,
        }
    }

    pub fn look_dir(&self) -> Vec3 {
        Vec3::new(
            self.yaw.cos() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.sin() * self.pitch.cos(),
        )
    }

    pub fn eye(&self) -> Vec3 {
        let bob = if self.on_ground && !self.flying { (self.bob * 2.0).sin().abs() * 0.06 } else { 0.0 };
        self.pos + Vec3::new(0.0, EYE - bob, 0.0)
    }

    fn collides(&self, world: &World, p: Vec3) -> bool {
        let min = p - Vec3::new(HALF_W, 0.0, HALF_W);
        let max = p + Vec3::new(HALF_W, HEIGHT, HALF_W);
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

    /// Does the player's box overlap block cell (x, y, z)?
    pub fn overlaps_block(&self, x: i32, y: i32, z: i32) -> bool {
        let min = self.pos - Vec3::new(HALF_W, 0.0, HALF_W);
        let max = self.pos + Vec3::new(HALF_W, HEIGHT, HALF_W);
        (x as f32) < max.x
            && (x as f32 + 1.0) > min.x
            && (y as f32) < max.y
            && (y as f32 + 1.0) > min.y
            && (z as f32) < max.z
            && (z as f32 + 1.0) > min.z
    }

    pub fn update(&mut self, world: &World, input: &Input, dt: f32) {
        let feet = world.get(self.pos.x.floor() as i32, (self.pos.y + 0.2).floor() as i32, self.pos.z.floor() as i32);
        let eye = self.eye();
        let head = world.get(eye.x.floor() as i32, eye.y.floor() as i32, eye.z.floor() as i32);
        self.in_lava = feet == Block::Lava;
        self.head_in_lava = head == Block::Lava;
        // lava behaves like a thick liquid for movement
        self.in_water = feet == Block::Water || feet == Block::Lava;
        self.head_in_water = head == Block::Water;

        let fwd = Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin());
        let right = Vec3::new(-self.yaw.sin(), 0.0, self.yaw.cos());
        let mut wish = fwd * input.forward + right * input.strafe;
        if wish.length_squared() > 1.0 {
            wish = wish.normalize();
        }
        self.sprinting = input.sprint && input.forward > 0.0 && !input.sneak;

        let speed = if self.flying {
            if self.sprinting { 22.0 } else { 11.0 }
        } else if self.in_water {
            2.6
        } else if input.sneak {
            1.6
        } else if self.sprinting {
            5.8
        } else {
            4.3
        };
        let target = wish * speed;
        let accel = if self.flying || self.on_ground { 14.0 } else if self.in_water { 6.0 } else { 3.5 };
        let k = (accel * dt).min(1.0);
        self.vel.x += (target.x - self.vel.x) * k;
        self.vel.z += (target.z - self.vel.z) * k;

        if self.flying {
            let vy = if input.jump { speed } else if input.sneak { -speed } else { 0.0 };
            self.vel.y += (vy - self.vel.y) * (10.0 * dt).min(1.0);
        } else if self.in_water {
            self.vel.y -= 9.0 * dt;
            self.vel.y *= 1.0 - (3.0 * dt).min(1.0);
            if input.jump {
                self.vel.y = self.vel.y.max(3.2);
            }
        } else {
            self.vel.y -= 28.0 * dt;
            self.vel.y = self.vel.y.max(-55.0);
            if input.jump && self.on_ground {
                self.vel.y = 8.6;
            }
        }

        // sneaking keeps you on ledges
        let guard_edges = input.sneak && self.on_ground && !self.flying;

        let delta = self.vel * dt;
        let was_falling = !self.on_ground;
        self.on_ground = false;
        for axis in [1usize, 0, 2] {
            let mut np = self.pos;
            np[axis] += delta[axis];
            if self.collides(world, np) {
                if axis == 1 {
                    if self.vel.y < 0.0 {
                        self.on_ground = true;
                        // snap onto the block top
                        np.y = np.y.floor() + 1.0;
                        if self.collides(world, np) {
                            np = self.pos;
                        }
                        self.pos = np;
                    }
                    self.vel.y = 0.0;
                } else {
                    // auto step-up when walking into a 1-block ledge isn't vanilla-like: just stop
                    self.vel[axis] = 0.0;
                }
            } else {
                if guard_edges && axis != 1 {
                    let below = np - Vec3::new(0.0, 0.1, 0.0);
                    if !self.collides(world, below) {
                        self.vel[axis] = 0.0;
                        continue;
                    }
                }
                self.pos = np;
            }
        }
        // fall tracking: water and flying cancel a fall
        if self.flying || self.in_water || self.on_ground && !was_falling {
            self.fall_peak = self.pos.y;
        } else if !self.on_ground {
            self.fall_peak = self.fall_peak.max(self.pos.y);
        } else {
            self.landed_fall = (self.fall_peak - self.pos.y).max(0.0);
            self.fall_peak = self.pos.y;
        }
        let hs = Vec2::new(self.vel.x, self.vel.z).length();
        if self.on_ground && hs > 0.5 {
            self.bob += hs * dt * 1.2;
        }
    }
}

pub struct Hit {
    pub block: (i32, i32, i32),
    pub before: (i32, i32, i32),
}

/// Voxel DDA ray cast.
pub fn raycast(world: &World, origin: Vec3, dir: Vec3, max_dist: f32) -> Option<Hit> {
    let mut cell = (origin.x.floor() as i32, origin.y.floor() as i32, origin.z.floor() as i32);
    let step = (dir.x.signum() as i32, dir.y.signum() as i32, dir.z.signum() as i32);
    let inv = |d: f32| if d.abs() < 1e-9 { f32::INFINITY } else { 1.0 / d.abs() };
    let t_delta = Vec3::new(inv(dir.x), inv(dir.y), inv(dir.z));
    let frac = |o: f32, d: f32| if d > 0.0 { o.floor() + 1.0 - o } else { o - o.floor() };
    let mut t_max = Vec3::new(
        frac(origin.x, dir.x) * t_delta.x,
        frac(origin.y, dir.y) * t_delta.y,
        frac(origin.z, dir.z) * t_delta.z,
    );
    let mut prev = cell;
    let mut t = 0.0;
    while t <= max_dist {
        if world.get(cell.0, cell.1, cell.2).is_targetable() {
            return Some(Hit { block: cell, before: prev });
        }
        prev = cell;
        if t_max.x < t_max.y && t_max.x < t_max.z {
            cell.0 += step.0;
            t = t_max.x;
            t_max.x += t_delta.x;
        } else if t_max.y < t_max.z {
            cell.1 += step.1;
            t = t_max.y;
            t_max.y += t_delta.y;
        } else {
            cell.2 += step.2;
            t = t_max.z;
            t_max.z += t_delta.z;
        }
    }
    None
}
