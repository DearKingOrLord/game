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
        Block::Water => other != Block::Water,
        Block::Glass | Block::Ice => other != me,
        _ => true,
    }
}

/// Builds (opaque, translucent) meshes for section `sec` of chunk (cx, cz).
pub fn mesh_section(world: &World, cx: i32, cz: i32, sec: i32) -> (MeshData, MeshData) {
    let mut solid = MeshData::default();
    let mut trans = MeshData::default();
    let chunk = &world.chunks[&(cx, cz)];
    let bx = cx * CS;
    let bz = cz * CS;
    let opaque = |p: [i32; 3]| world.get(p[0], p[1], p[2]).is_opaque();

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
                    let c = [230, 230, 230, l];
                    let (x, yy, z) = (p[0] as f32, p[1] as f32, p[2] as f32);
                    let d = [(0.15, 0.15, 0.85, 0.85), (0.15, 0.85, 0.85, 0.15)];
                    for (ax, az, bx2, bz2) in d {
                        let v = [
                            Vertex { pos: [x + ax, yy, z + az], uv: [u0, v0 + s], color: c },
                            Vertex { pos: [x + bx2, yy, z + bz2], uv: [u0 + s, v0 + s], color: c },
                            Vertex { pos: [x + bx2, yy + 0.9, z + bz2], uv: [u0 + s, v0], color: c },
                            Vertex { pos: [x + ax, yy + 0.9, z + az], uv: [u0, v0], color: c },
                        ];
                        solid.quad(v, false);
                    }
                    continue;
                }
                let tiles = b.tiles();
                let is_liquid = shape == Shape::Liquid;
                let top_h = if is_liquid && world.get(p[0], p[1] + 1, p[2]) != Block::Water {
                    0.875
                } else {
                    1.0
                };
                let target = if is_liquid || b == Block::Ice { &mut trans } else { &mut solid };
                for (fi, f) in FACES.iter().enumerate() {
                    let np = add(p, f.n);
                    let nb = world.get(np[0], np[1], np[2]);
                    if !face_visible(b, nb) {
                        continue;
                    }
                    let light = sky_light(world, np[0], np[1], np[2]);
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
                            color: [shade, shade, shade, (light * 255.0) as u8],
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
