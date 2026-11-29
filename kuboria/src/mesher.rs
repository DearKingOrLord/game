//! Turns chunk sections into triangle meshes (face culling + ambient occlusion).

use crate::atlas::TILES_PER_ROW;
use crate::blocks::{Block, Shape};
use crate::world::{World, CS};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

#[derive(Default)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u16>,
}

impl MeshData {
    fn quad(&mut self, v: [Vertex; 4], flip: bool) {
        let b = self.vertices.len() as u16;
        self.vertices.extend_from_slice(&v);
        if flip {
            self.indices.extend_from_slice(&[b + 1, b + 2, b + 3, b + 1, b + 3, b]);
        } else {
            self.indices.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    }
}

/// Face description: normal, origin corner, U axis, V axis (V is "up" in texture space).
pub struct Face {
    pub n: [i32; 3],
    pub origin: [i32; 3],
    pub u: [i32; 3],
    pub v: [i32; 3],
    pub shade: f32,
}

// Order matches Block::tiles(): +X, -X, +Y, -Y, +Z, -Z
pub const FACES: [Face; 6] = [
    Face { n: [1, 0, 0], origin: [1, 0, 1], u: [0, 0, -1], v: [0, 1, 0], shade: 0.8 },
    Face { n: [-1, 0, 0], origin: [0, 0, 0], u: [0, 0, 1], v: [0, 1, 0], shade: 0.8 },
    Face { n: [0, 1, 0], origin: [0, 1, 1], u: [1, 0, 0], v: [0, 0, -1], shade: 1.0 },
    Face { n: [0, -1, 0], origin: [0, 0, 0], u: [1, 0, 0], v: [0, 0, 1], shade: 0.5 },
    Face { n: [0, 0, 1], origin: [0, 0, 1], u: [1, 0, 0], v: [0, 1, 0], shade: 0.65 },
    Face { n: [0, 0, -1], origin: [1, 0, 0], u: [-1, 0, 0], v: [0, 1, 0], shade: 0.65 },
];

pub fn tile_uv(tile: u16) -> (f32, f32, f32) {
    let s = 1.0 / TILES_PER_ROW as f32;
    let u = (tile as usize % TILES_PER_ROW) as f32 * s;
    let v = (tile as usize / TILES_PER_ROW) as f32 * s;
    (u, v, s)
}

fn sky_light(world: &World, x: i32, y: i32, z: i32) -> f32 {
    let h = world.column_height(x, z);
    if y > h {
        1.0
    } else {
        (1.0 - (h - y) as f32 * 0.17).max(0.12)
    }
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: [i32; 3], s: i32) -> [i32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn face_visible(me: Block, other: Block) -> bool {
    if other.is_opaque() {
        return false;
    }
    match me {
        Block::Water | Block::Lava => other != me,
        Block::Glass | Block::Ice => other != me,
        _ => true,
    }
}

/// Vertex flags read by the shader (stored in the color's green channel).
pub const FLAG_WATER: u8 = 1;
pub const FLAG_SWAY: u8 = 2;
/// plants: only the top vertices sway (flags must be equal on a whole quad, they are interpolated)
pub const FLAG_PLANT: u8 = 3;
pub const FLAG_LAVA: u8 = 4;

/// Block light levels around one section, flood-filled from light sources (spreads around corners).
struct LightGrid {
    min: [i32; 3],
    data: Vec<u8>,
}

const LR: i32 = 15;
const LN: i32 = CS + 2 * LR;

impl LightGrid {
    #[inline]
    fn index(&self, p: [i32; 3]) -> Option<usize> {
        let (x, y, z) = (p[0] - self.min[0], p[1] - self.min[1], p[2] - self.min[2]);
        if (0..LN).contains(&x) && (0..LN).contains(&y) && (0..LN).contains(&z) {
            Some(((y * LN + z) * LN + x) as usize)
        } else {
            None
        }
    }
    fn get(&self, p: [i32; 3]) -> u8 {
        self.index(p).map_or(0, |i| self.data[i])
    }
}

fn compute_light(world: &World, cx: i32, cz: i32, sec: i32) -> Option<LightGrid> {
    let min = [cx * CS - LR, sec * CS - LR, cz * CS - LR];
    let mut grid = LightGrid { min, data: Vec::new() };
    let seeds: Vec<(i32, i32, i32, u8)> = world
        .emitters_around(cx * CS + 8, cz * CS + 8)
        .filter(|e| grid.index([e.0, e.1, e.2]).is_some())
        .copied()
        .collect();
    if seeds.is_empty() {
        return None;
    }
    grid.data = vec![0u8; (LN * LN * LN) as usize];
    let mut buckets: Vec<Vec<[i32; 3]>> = vec![Vec::new(); 16];
    for (x, y, z, l) in seeds {
        let i = grid.index([x, y, z]).unwrap();
        if grid.data[i] < l {
            grid.data[i] = l;
            buckets[l as usize].push([x, y, z]);
        }
    }
    for level in (2..=15usize).rev() {
        while let Some(p) = buckets[level].pop() {
            let i = grid.index(p).unwrap();
            if grid.data[i] as usize != level {
                continue;
            }
            for d in [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]] {
                let q = add(p, d);
                let Some(j) = grid.index(q) else { continue };
                if (grid.data[j] as usize) < level - 1 && !world.get(q[0], q[1], q[2]).is_opaque() {
                    grid.data[j] = (level - 1) as u8;
                    buckets[level - 1].push(q);
                }
            }
        }
    }
    Some(grid)
}

/// Builds (opaque, translucent) meshes for section `sec` of chunk (cx, cz).
pub fn mesh_section(world: &World, cx: i32, cz: i32, sec: i32) -> (MeshData, MeshData) {
    let mut solid = MeshData::default();
    let mut trans = MeshData::default();
    let chunk = &world.chunks[&(cx, cz)];
    let bx = cx * CS;
    let bz = cz * CS;
    let opaque = |p: [i32; 3]| world.get(p[0], p[1], p[2]).is_opaque();
    let grid = compute_light(world, cx, cz, sec);
    let block_light = |p: [i32; 3]| grid.as_ref().map_or(0, |g| g.get(p));

    for ly in 0..CS {
        let y = sec * CS + ly;
        for lz in 0..CS {
            for lx in 0..CS {
                let b = chunk.get(lx, y, lz);
                let shape = b.shape();
                if shape == Shape::None {
                    continue;
                }
                let p = [bx + lx, y, bz + lz];
                if shape == Shape::Cross {
                    let tile = b.tiles()[0];
                    let (u0, v0, s) = tile_uv(tile);
                    let l = (sky_light(world, p[0], p[1], p[2]) * 255.0) as u8;
                    let bl = block_light(p).max(b.light()) * 17;
                    let sway = if b == Block::Torch { 0 } else { FLAG_PLANT };
                    let c = [230, sway, bl, l];
                    let ct = c;
                    let (x, yy, z) = (p[0] as f32, p[1] as f32, p[2] as f32);
                    let (lo, hi, top) = if b == Block::Torch { (0.3, 0.7, 1.0) } else { (0.15, 0.85, 0.9) };
                    let d = [(lo, lo, hi, hi), (lo, hi, hi, lo)];
                    for (ax, az, bx2, bz2) in d {
                        let v = [
                            Vertex { pos: [x + ax, yy, z + az], uv: [u0, v0 + s], color: c },
                            Vertex { pos: [x + bx2, yy, z + bz2], uv: [u0 + s, v0 + s], color: c },
                            Vertex { pos: [x + bx2, yy + top, z + bz2], uv: [u0 + s, v0], color: ct },
                            Vertex { pos: [x + ax, yy + top, z + az], uv: [u0, v0], color: ct },
                        ];
                        solid.quad(v, false);
                    }
                    continue;
                }
                let tiles = b.tiles();
                let is_liquid = shape == Shape::Liquid;
                let top_h = if is_liquid && world.get(p[0], p[1] + 1, p[2]) != b { 0.875 } else { 1.0 };
                let flags = match b {
                    Block::Water => FLAG_WATER,
                    Block::Lava => FLAG_LAVA,
                    Block::Leaves => FLAG_SWAY,
                    _ => 0,
                };
                let target = if b == Block::Water || b == Block::Ice { &mut trans } else { &mut solid };
                for (fi, f) in FACES.iter().enumerate() {
                    let np = add(p, f.n);
                    let nb = world.get(np[0], np[1], np[2]);
                    if !face_visible(b, nb) {
                        continue;
                    }
                    let light = sky_light(world, np[0], np[1], np[2]);
                    let bl = block_light(np).max(b.light()) * 17;
                    let (u0, v0, s) = tile_uv(tiles[fi]);
                    let mut verts = [Vertex { pos: [0.0; 3], uv: [0.0; 2], color: [0; 4] }; 4];
                    let mut ao = [3u8; 4];
                    for (ci, (cu, cv)) in [(0, 0), (1, 0), (1, 1), (0, 1)].into_iter().enumerate() {
                        let corner = add(add(add(p, f.origin), mul(f.u, cu)), mul(f.v, cv));
                        let mut pos = [corner[0] as f32, corner[1] as f32, corner[2] as f32];
                        if is_liquid && pos[1] > p[1] as f32 + 0.5 {
                            pos[1] = p[1] as f32 + top_h;
                        }
                        if !is_liquid && b.is_opaque() {
                            let du = mul(f.u, if cu == 1 { 1 } else { -1 });
                            let dv = mul(f.v, if cv == 1 { 1 } else { -1 });
                            let s1 = opaque(add(np, du));
                            let s2 = opaque(add(np, dv));
                            let c = opaque(add(add(np, du), dv));
                            ao[ci] = if s1 && s2 { 0 } else { 3 - (s1 as u8 + s2 as u8 + c as u8) };
                        }
                        let aof = [0.5, 0.67, 0.83, 1.0][ao[ci] as usize];
                        let shade = (f.shade * aof * 255.0) as u8;
                        verts[ci] = Vertex {
                            pos,
                            uv: [u0 + cu as f32 * s, v0 + (1 - cv) as f32 * s],
                            color: [shade, flags, bl, (light * 255.0) as u8],
                        };
                    }
                    let flip = ao[0] as u16 + ao[2] as u16 > ao[1] as u16 + ao[3] as u16;
                    target.quad(verts, flip);
                }
            }
        }
    }
    (solid, trans)
}
