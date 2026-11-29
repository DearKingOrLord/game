//! Procedurally painted texture atlas (no external image files).

use crate::blocks::tile::*;
use crate::noise::hash3;

pub const TILE: usize = 16;
pub const TILES_PER_ROW: usize = 16;
pub const ATLAS: usize = TILE * TILES_PER_ROW;

pub struct Atlas {
    pub pixels: Vec<u8>,
}

type Rgb = [f32; 3];

fn rgb(hex: u32) -> Rgb {
    [
        ((hex >> 16) & 255) as f32 / 255.0,
        ((hex >> 8) & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
    ]
}
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn scale(a: Rgb, s: f32) -> Rgb {
    [a[0] * s, a[1] * s, a[2] * s]
}

impl Atlas {
    fn put(&mut self, tile: u16, x: usize, y: usize, c: Rgb, a: f32) {
        let tx = (tile as usize % TILES_PER_ROW) * TILE + x;
        let ty = (tile as usize / TILES_PER_ROW) * TILE + y;
        let i = (ty * ATLAS + tx) * 4;
        self.pixels[i] = (c[0].clamp(0.0, 1.0) * 255.0) as u8;
        self.pixels[i + 1] = (c[1].clamp(0.0, 1.0) * 255.0) as u8;
        self.pixels[i + 2] = (c[2].clamp(0.0, 1.0) * 255.0) as u8;
        self.pixels[i + 3] = (a.clamp(0.0, 1.0) * 255.0) as u8;
    }

    /// Paint every pixel of a tile with a closure returning (color, alpha).
    fn paint(&mut self, tile: u16, f: impl Fn(usize, usize, f32) -> (Rgb, f32)) {
        for y in 0..TILE {
            for x in 0..TILE {
                let r = hash3(tile as u64 * 7919, x as i32, y as i32, 0);
                let (c, a) = f(x, y, r);
                self.put(tile, x, y, c, a);
            }
        }
    }

    fn speckle(&mut self, tile: u16, base: u32, var: f32) {
        let b = rgb(base);
        self.paint(tile, |_, _, r| (scale(b, 1.0 - var + r * var * 2.0), 1.0));
    }

    fn ore(&mut self, tile: u16, ore: u32, seed: u64) {
        let stone = rgb(0x7d7d80);
        let o = rgb(ore);
        self.paint(tile, |x, y, r| {
            let blob = hash3(seed, x as i32 / 3, y as i32 / 3, 1);
            let edge = hash3(seed, x as i32, y as i32, 2);
            if blob > 0.72 && edge > 0.25 {
                (scale(o, 0.8 + r * 0.4), 1.0)
            } else {
                (scale(stone, 0.85 + r * 0.25), 1.0)
            }
        });
    }

    pub fn generate() -> Atlas {
        let mut a = Atlas { pixels: vec![0; ATLAS * ATLAS * 4] };
        let grass = rgb(0x5fa83a);
        let dirt = rgb(0x8a5e3c);

        a.paint(GRASS_TOP, |_, _, r| (scale(grass, 0.8 + r * 0.35), 1.0));
        a.paint(GRASS_SIDE, |x, y, r| {
            let fringe = 3 + (hash3(77, x as i32, 0, 0) * 3.0) as usize;
            if y < fringe {
                (scale(grass, 0.8 + r * 0.3), 1.0)
            } else {
                (scale(dirt, 0.8 + r * 0.3), 1.0)
            }
        });
        a.speckle(DIRT, 0x8a5e3c, 0.18);
        a.paint(STONE, |x, y, r| {
            let crack = hash3(5, x as i32 / 4, y as i32 / 2, 0) > 0.85;
            let c = rgb(0x7d7d80);
            (scale(c, if crack { 0.75 } else { 0.88 + r * 0.22 }), 1.0)
        });
        a.paint(COBBLE, |x, y, r| {
            // irregular rounded stones with dark mortar
            let cx = (x + if (y / 5) % 2 == 0 { 0 } else { 3 }) % 6;
            let cy = y % 5;
            let mortar = cx == 0 || cy == 0;
            let c = rgb(0x8b8b8b);
            if mortar {
                (scale(c, 0.45 + r * 0.1), 1.0)
            } else {
                (scale(c, 0.8 + r * 0.35), 1.0)
            }
        });
        a.speckle(SAND, 0xdccf91, 0.08);
        a.paint(WATER, |x, y, r| {
            let w = ((x as f32 * 0.7 + y as f32 * 0.4).sin() * 0.5 + 0.5) * 0.15;
            (scale(rgb(0x2f64c8), 0.85 + w + r * 0.08), 0.72)
        });
        a.paint(LOG_SIDE, |x, _, r| {
            let stripe = (x % 4 == 0) as i32 as f32;
            (scale(rgb(0x6b4a2b), 0.9 - stripe * 0.25 + r * 0.15), 1.0)
        });
        a.paint(LOG_TOP, |x, y, r| {
            let dx = x as f32 - 7.5;
            let dy = y as f32 - 7.5;
            let d = (dx * dx + dy * dy).sqrt();
            if d > 7.0 {
                (scale(rgb(0x6b4a2b), 0.85 + r * 0.15), 1.0)
            } else {
                let ring = ((d * 1.3).sin() * 0.5 + 0.5) * 0.2;
                (scale(rgb(0xb89060), 0.85 + ring + r * 0.05), 1.0)
            }
        });
        a.paint(LEAVES, |_, _, r| {
            if r < 0.18 {
                ([0.0; 3], 0.0)
            } else {
                (scale(rgb(0x3d8a2a), 0.65 + r * 0.45), 1.0)
            }
        });
        a.paint(PLANKS, |x, y, r| {
            let board = y / 4;
            let seam = y % 4 == 3 || (x + board * 5) % 16 == 0;
            let c = rgb(0xb4874f);
            (scale(c, if seam { 0.6 } else { 0.85 + r * 0.15 }), 1.0)
        });
        a.paint(GLASS, |x, y, _| {
            let border = x == 0 || y == 0 || x == 15 || y == 15;
            let glint = (x + y == 6 || x + y == 8) && x > 1 && y > 1;
            if border {
                (rgb(0xcfe8ee), 1.0)
            } else if glint {
                (rgb(0xffffff), 0.8)
            } else {
                ([0.0; 3], 0.0)
            }
        });
        a.paint(BRICK, |x, y, r| {
            let row = y / 4;
            let off = if row % 2 == 0 { 0 } else { 4 };
            let mortar = y % 4 == 3 || (x + off) % 8 == 7;
            if mortar {
                (scale(rgb(0xcfc6b8), 0.9 + r * 0.1), 1.0)
            } else {
                (scale(rgb(0xa0483a), 0.85 + r * 0.2), 1.0)
            }
        });
        a.speckle(SNOW, 0xf4f8fc, 0.04);
        a.paint(SNOW_SIDE, |x, y, r| {
            let fringe = 3 + (hash3(91, x as i32, 0, 0) * 3.0) as usize;
            if y < fringe {
                (scale(rgb(0xf4f8fc), 0.95 + r * 0.05), 1.0)
            } else {
                (scale(dirt, 0.8 + r * 0.3), 1.0)
            }
        });
        a.paint(GRAVEL, |x, y, r| {
            let pebble = hash3(13, x as i32 / 2, y as i32 / 2, 0);
            let c = mix(rgb(0x6f6a66), rgb(0xa29b94), pebble);
            (scale(c, 0.85 + r * 0.25), 1.0)
        });
        a.paint(BEDROCK, |_, _, r| (scale(rgb(0x505050), 0.35 + r * 0.7), 1.0));
        a.ore(COAL, 0x1e1e1e, 1);
        a.ore(IRON, 0xd8a382, 2);
        a.ore(GOLD, 0xf2d04a, 3);
        a.ore(CRYSTAL, 0x55e6e0, 4);
        a.paint(CACTUS_SIDE, |x, _, r| {
            let spine = x % 5 == 2 && r > 0.7;
            if spine {
                (rgb(0xe8e2a8), 1.0)
            } else {
                (scale(rgb(0x3c8a3a), 0.8 + r * 0.2 - if x % 5 == 0 { 0.2 } else { 0.0 }), 1.0)
            }
        });
        a.paint(CACTUS_TOP, |x, y, r| {
            let edge = x == 0 || y == 0 || x == 15 || y == 15;
            (scale(rgb(0x4f9c45), if edge { 0.7 } else { 0.9 + r * 0.15 }), 1.0)
        });
        a.paint(TALL_GRASS, |x, y, r| {
            let blade_h = (hash3(31, x as i32, 0, 0) * 12.0) as usize + 3;
            let blade = hash3(32, x as i32, 0, 0) > 0.35;
            if blade && y >= 16 - blade_h {
                (scale(grass, 0.7 + r * 0.4), 1.0)
            } else {
                ([0.0; 3], 0.0)
            }
        });
        let flower = |a: &mut Atlas, t: u16, petal: u32, center: u32| {
            a.paint(t, |x, y, r| {
                let (fx, fy) = (x as i32 - 7, y as i32 - 5);
                let d2 = fx * fx + fy * fy;
                if d2 <= 1 {
                    (rgb(center), 1.0)
                } else if d2 <= 9 && (fx.abs() + fy.abs()) % 2 == 1 || d2 <= 5 {
                    (scale(rgb(petal), 0.85 + r * 0.2), 1.0)
                } else if (x == 7 || x == 8) && y > 7 {
                    (rgb(0x3f7f2a), 1.0)
                } else if y == 11 && (5..=10).contains(&x) && x != 7 && x != 8 && r > 0.4 {
                    (rgb(0x4d9a33), 1.0)
                } else {
                    ([0.0; 3], 0.0)
                }
            });
        };
        flower(&mut a, RED_FLOWER, 0xd8322c, 0xf4d03f);
        flower(&mut a, YELLOW_FLOWER, 0xf2d230, 0xa0601a);
        a.paint(SANDSTONE_SIDE, |_, y, r| {
            let band = if y < 3 { 1.05 } else if y % 5 == 0 { 0.88 } else { 0.97 };
            (scale(rgb(0xd8c88a), band + r * 0.05), 1.0)
        });
        a.speckle(SANDSTONE_TOP, 0xdccc8f, 0.05);
        a.paint(STONE_BRICK, |x, y, r| {
            let off = if (y / 8) % 2 == 0 { 0 } else { 8 };
            let seam = y % 8 == 7 || (x + off) % 16 == 15;
            (scale(rgb(0x7a7a7e), if seam { 0.55 } else { 0.9 + r * 0.15 }), 1.0)
        });
        a.paint(ICE, |x, y, r| {
            let streak = (x + 2 * y) % 11 == 0;
            (scale(rgb(0x9cc4f2), if streak { 1.15 } else { 0.95 + r * 0.08 }), 0.85)
        });
        a.speckle(CLAY, 0x9fa4b0, 0.06);
        a.paint(OBSIDIAN, |_, _, r| {
            let c = mix(rgb(0x140c20), rgb(0x3b2a5a), r * r);
            (c, 1.0)
        });
        // crack overlays (8 stages)
        for stage in 0..8u16 {
            let t = CRACK0 + stage;
            let amount = (stage as f32 + 1.0) / 8.0;
            a.paint(t, |x, y, _| {
                // branching cracks: pixel is a crack if a hashed walk covers it
                let h = hash3(999, x as i32, y as i32, 0);
                let line = ((x as i32 - 8).abs() == (y as i32 - 8).abs() / 2)
                    || ((x as i32 - 8).abs() / 2 == (y as i32 - 8).abs())
                    || (x as i32 - 8 == 0 && h > 0.3)
                    || (y as i32 - 8 == 0 && h > 0.3);
                let dist = (((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt()) / 11.0;
                if line && dist < amount && h > 0.15 {
                    ([0.0; 3], 0.75)
                } else {
                    ([0.0; 3], 0.0)
                }
            });
        }
        a
    }
}
