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

    /// Paint a tile from 16 rows of ASCII art. '.' is transparent; other chars come from the palette.
    fn sprite(&mut self, tile: u16, rows: &[&str], pal: &[(char, u32)]) {
        for y in 0..TILE {
            for x in 0..TILE {
                self.put(tile, x, y, [0.0; 3], 0.0);
            }
        }
        for (y, row) in rows.iter().enumerate().take(TILE) {
            for (x, ch) in row.chars().enumerate().take(TILE) {
                if let Some(&(_, c)) = pal.iter().find(|(k, _)| *k == ch) {
                    let n = hash3(tile as u64 * 31 + 7, x as i32, y as i32, 5);
                    self.put(tile, x, y, scale(rgb(c), 0.94 + n * 0.12), 1.0);
                }
            }
        }
    }

    fn paint_extra(&mut self) {
        let planks = rgb(0xb4874f);
        let plank = |x: usize, y: usize, r: f32| {
            let board = y / 4;
            let seam = y % 4 == 3 || (x + board * 5) % 16 == 0;
            scale(planks, if seam { 0.6 } else { 0.85 + r * 0.15 })
        };
        let cobble = |x: usize, y: usize, r: f32| {
            let cx = (x + if (y / 5) % 2 == 0 { 0 } else { 3 }) % 6;
            let mortar = cx == 0 || y % 5 == 0;
            scale(rgb(0x8b8b8b), if mortar { 0.45 + r * 0.1 } else { 0.8 + r * 0.35 })
        };
        // crafting table
        self.paint(TABLE_TOP, |x, y, r| {
            let edge = x == 0 || y == 0 || x == 15 || y == 15;
            let grid = (x == 5 || x == 10 || y == 5 || y == 10) && !edge;
            if edge {
                (scale(rgb(0x6b4a2b), 0.9 + r * 0.1), 1.0)
            } else if grid {
                (scale(rgb(0x5a3d22), 1.0), 1.0)
            } else {
                (scale(rgb(0xc19a62), 0.9 + r * 0.12), 1.0)
            }
        });
        self.paint(TABLE_SIDE, |x, y, r| {
            if y < 3 {
                (scale(rgb(0x6b4a2b), 0.9 + r * 0.1), 1.0)
            } else if (y == 6 || y == 7) && (3..13).contains(&x) {
                (rgb(0x9a9a9a), 1.0) // saw blade
            } else if y == 8 && (3..13).contains(&x) && x % 2 == 0 {
                (rgb(0x6a6a6a), 1.0)
            } else {
                (plank(x, y, r), 1.0)
            }
        });
        self.paint(TABLE_FRONT, |x, y, r| {
            if y < 3 {
                (scale(rgb(0x6b4a2b), 0.9 + r * 0.1), 1.0)
            } else if (x == 4 && (5..13).contains(&y)) || (y == 5 && (3..7).contains(&x)) {
                (rgb(0x8a8a8a), 1.0) // hammer
            } else if x == 11 && (4..14).contains(&y) {
                (rgb(0x5a3d22), 1.0) // handle
            } else if (y == 4 || y == 5) && (9..14).contains(&x) {
                (rgb(0xa0a0a0), 1.0)
            } else {
                (plank(x, y, r), 1.0)
            }
        });
        // furnace
        self.paint(FURNACE_SIDE, |x, y, r| (cobble(x, y, r), 1.0));
        self.paint(FURNACE_TOP, |_, _, r| (scale(rgb(0x7e7e80), 0.85 + r * 0.2), 1.0));
        self.paint(FURNACE_FRONT, |x, y, r| {
            let opening = (4..12).contains(&x) && (8..13).contains(&y);
            let grate = (4..12).contains(&x) && y == 3;
            if opening {
                let ember = y == 12 && r > 0.5;
                (if ember { rgb(0xe06a20) } else { rgb(0x151212) }, 1.0)
            } else if grate {
                (rgb(0x3a3a3a), 1.0)
            } else {
                (scale(rgb(0x8f8f8f), 0.8 + r * 0.25), 1.0)
            }
        });
        // chest
        let chest = |x: usize, y: usize, r: f32| {
            let edge = x == 0 || x == 15 || y == 0 || y == 15;
            if edge {
                scale(rgb(0x4a3018), 1.0)
            } else {
                scale(rgb(0xa8743a), 0.85 + r * 0.15 - if (x + y * 3) % 7 == 0 { 0.08 } else { 0.0 })
            }
        };
        self.paint(CHEST_SIDE, |x, y, r| {
            if y == 5 { (rgb(0x4a3018), 1.0) } else { (chest(x, y, r), 1.0) }
        });
        self.paint(CHEST_TOP, |x, y, r| (chest(x, y, r), 1.0));
        self.paint(CHEST_FRONT, |x, y, r| {
            if (7..9).contains(&x) && (4..8).contains(&y) {
                (rgb(0xd9d0b8), 1.0) // latch
            } else if y == 5 {
                (rgb(0x4a3018), 1.0)
            } else {
                (chest(x, y, r), 1.0)
            }
        });
        // altar
        self.paint(ALTAR_SIDE, |x, y, r| {
            let rune = (x == 3 || x == 12) && (3..13).contains(&y) || (y == 3 || y == 12) && (3..13).contains(&x);
            let glyph = (x as i32 - 7).abs() + (y as i32 - 8).abs() == 3;
            if rune {
                (scale(rgb(0xe8c040), 0.85 + r * 0.2), 1.0)
            } else if glyph {
                (rgb(0x55e6e0), 1.0)
            } else {
                (mix(rgb(0x140c20), rgb(0x3b2a5a), r * r), 1.0)
            }
        });
        self.paint(ALTAR_TOP, |x, y, r| {
            let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt();
            if d < 3.0 {
                (scale(rgb(0x7ff5ef), 0.85 + r * 0.2), 1.0)
            } else if d < 4.2 {
                (rgb(0xe8c040), 1.0)
            } else {
                (mix(rgb(0x140c20), rgb(0x3b2a5a), r * r), 1.0)
            }
        });
        self.paint(MOB_SKIN, |_, _, r| ([0.86 + r * 0.14; 3], 1.0));

        // ---- items ----
        let stick_pal: &[(char, u32)] = &[('s', 0x8a6436), ('t', 0x5e4426)];
        self.sprite(STICK, &[
            "................",
            "................",
            "............st..",
            "...........st...",
            "..........st....",
            ".........st.....",
            "........st......",
            ".......st.......",
            "......st........",
            ".....st.........",
            "....st..........",
            "...st...........",
            "..st............",
            "................",
            "................",
            "................",
        ], stick_pal);
        let lump = |a: &mut Atlas, t: u16, c: u32, hi: u32| {
            a.paint(t, |x, y, r| {
                let dx = x as f32 - 7.5;
                let dy = y as f32 - 8.0;
                let wobble = hash3(t as u64, (x / 3) as i32, (y / 3) as i32, 0) * 1.5;
                let d = (dx * dx * 1.1 + dy * dy).sqrt();
                if d < 5.5 + wobble {
                    let lit = if dx + dy < -3.0 { rgb(hi) } else { scale(rgb(c), 0.8 + r * 0.3) };
                    (lit, 1.0)
                } else {
                    ([0.0; 3], 0.0)
                }
            });
        };
        lump(self, COAL_ITEM, 0x262626, 0x5a5a5a);
        let ingot = [
            "................",
            "................",
            "................",
            "................",
            "................",
            ".....hhhhhhh....",
            "....hHHHHHHhd...",
            "...hHHHHHHhdd...",
            "..hhhhhhhhddd...",
            "..mmmmmmmmdd....",
            "..mmmmmmmmd.....",
            "..ddddddddd.....",
            "................",
            "................",
            "................",
            "................",
        ];
        self.sprite(IRON_INGOT, &ingot, &[('h', 0xd8d8d8), ('H', 0xffffff), ('m', 0xbdbdbd), ('d', 0x7c7c7c)]);
        self.sprite(GOLD_INGOT, &ingot, &[('h', 0xf2cf3a), ('H', 0xfff3a0), ('m', 0xdcb22a), ('d', 0x9c7410)]);
        self.sprite(GEM, &[
            "................",
            "................",
            "................",
            ".....dhhhhd.....",
            "....dhHHHHhd....",
            "...dhHHhhhhhd...",
            "..dhhhhhhhhhhd..",
            "...dhhhhhhhhd...",
            "....dhhhhhhd....",
            ".....dhhhhd.....",
            "......dhhd......",
            ".......dd.......",
            "................",
            "................",
            "................",
            "................",
        ], &[('h', 0x3fd6cf), ('H', 0xb4fffa), ('d', 0x167a74)]);
        let meat = [
            "................",
            "................",
            "................",
            ".......oooo.....",
            ".....ooMMMMoo...",
            "....oMMMmmMMMo..",
            "...oMMmmMMMMMo..",
            "...oMMMMMMMMfo..",
            "...oMMMMMMMffo..",
            "....oMMMMMffo...",
            ".....ooMMffo....",
            ".......oooo.....",
            "................",
            "................",
            "................",
            "................",
        ];
        self.sprite(RAW_MEAT, &meat, &[('o', 0x7a1e1e), ('M', 0xd9555a), ('m', 0xf0a0a0), ('f', 0xf3e0d8)]);
        self.sprite(COOKED_MEAT, &meat, &[('o', 0x3f220f), ('M', 0x8c5226), ('m', 0xb87a40), ('f', 0xd8b080)]);
        self.sprite(ROTTEN, &meat, &[('o', 0x3a3a1a), ('M', 0x7f7a3a), ('m', 0x9aa050), ('f', 0x5e6a2a)]);
        self.sprite(APPLE, &[
            "................",
            "........l.......",
            ".......sll......",
            ".......s........",
            "....rrr.rrr.....",
            "...rRRRrRRRr....",
            "..rRWRRRRRRRr...",
            "..rRWRRRRRRRr...",
            "..rRRRRRRRRRr...",
            "..rRRRRRRRRRr...",
            "...rRRRRRRRr....",
            "...rRRRRRRRr....",
            "....rrRRRrr.....",
            "......rrr.......",
            "................",
            "................",
        ], &[('r', 0x7a0d0d), ('R', 0xd8262a), ('W', 0xff9a9a), ('s', 0x5e4426), ('l', 0x4d9a33)]);
        self.paint(SLIMEBALL, |x, y, r| {
            let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 8.0).powi(2)).sqrt();
            if d < 5.0 {
                let hi = x < 7 && y < 7 && d > 2.0;
                (if hi { rgb(0xc8ffb0) } else { scale(rgb(0x5fd04a), 0.85 + r * 0.2) }, 1.0)
            } else {
                ([0.0; 3], 0.0)
            }
        });
        self.sprite(SILK, &[
            "................",
            "................",
            "..w.............",
            "...w.......ww...",
            "....w.....w..w..",
            ".....w...w....w.",
            "......w.w.....w.",
            ".......w.....w..",
            "......w.w...w...",
            ".....w...w.w....",
            "....w.....w.....",
            "...w.....w.w....",
            "..w.....w...w...",
            "........w....w..",
            ".........ww.....",
            "................",
        ], &[('w', 0xf2f2f2)]);
        self.paint(GUARDIAN_CORE, |x, y, r| {
            let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt();
            if d < 3.2 {
                (scale(rgb(0x9ffff6), 0.9 + r * 0.1), 1.0)
            } else if d < 5.0 {
                (scale(rgb(0x2fbab3), 0.85 + r * 0.2), 1.0)
            } else if d < 7.0 && (x + y) % 3 != 0 {
                (scale(rgb(0x6a6a70), 0.8 + r * 0.3), 1.0)
            } else {
                ([0.0; 3], 0.0)
            }
        });
        // tools: kind order = pickaxe, axe, shovel, sword; tier order = wood, stone, iron, crystal
        let tools: [[&str; 16]; 4] = [
            [
                "................",
                "...dhhhhhhd.....",
                "..dhHHHHHHhd....",
                ".dh....ss..hd...",
                ".d....ss....hd..",
                "......ss.....d..",
                ".....ss.........",
                "....ss..........",
                "...ss...........",
                "..ss............",
                ".ss.............",
                "ss..............",
                "................",
                "................",
                "................",
                "................",
            ],
            [
                "................",
                "......hhh.......",
                ".....hHHHh......",
                "....hHHHHhss....",
                "....hHHHHss.....",
                ".....hHHss......",
                "......dss.......",
                ".....ss.........",
                "....ss..........",
                "...ss...........",
                "..ss............",
                ".ss.............",
                "................",
                "................",
                "................",
                "................",
            ],
            [
                "...........dhh..",
                "..........dHHhh.",
                ".........dHHHHh.",
                "..........dHHh..",
                ".........ss.d...",
                "........ss......",
                ".......ss.......",
                "......ss........",
                ".....ss.........",
                "....ss..........",
                "...ss...........",
                "..ss............",
                ".ss.............",
                "................",
                "................",
                "................",
            ],
            [
                "..............dh",
                ".............dHh",
                "............dHh.",
                "...........dHh..",
                "..........dHh...",
                ".........dHh....",
                "........dHh.....",
                "...g...dHh......",
                "...gg.dHh.......",
                "....ggHh........",
                ".....sgg........",
                "....ss.gg.......",
                "...ss...g.......",
                "..ss............",
                ".pp.............",
                ".pp.............",
            ],
        ];
        let tiers = [
            (0x9c7a48u32, 0xc49a5cu32, 0x5e4426u32),
            (0x8a8a8a, 0xb4b4b4, 0x4e4e4e),
            (0xd8d8d8, 0xffffff, 0x8c8c8c),
            (0x3fd6cf, 0xa8fff8, 0x167a74),
        ];
        for (k, rows) in tools.iter().enumerate() {
            for (t, &(h, hi, d)) in tiers.iter().enumerate() {
                let pal = [('h', h), ('H', hi), ('d', d), ('s', 0x7a5530), ('g', 0x4a3a2a), ('p', h)];
                self.sprite(TOOLS + (k * 4 + t) as u16, rows, &pal);
            }
        }

        // ---- HUD icons ----
        let heart = [
            "................",
            "................",
            "...ooo....ooo...",
            "..oRRRo..oRRRo..",
            ".oRWRRRooRRRRRo.",
            ".oRWRRRRRRRRRRo.",
            ".oRRRRRRRRRRRRo.",
            ".oRRRRRRRRRRRRo.",
            "..oRRRRRRRRRRo..",
            "...oRRRRRRRRo...",
            "....oRRRRRRo....",
            ".....oRRRRo.....",
            "......oRRo......",
            ".......oo.......",
            "................",
            "................",
        ];
        self.sprite(HEART_FULL, &heart, &[('o', 0x2a0505), ('R', 0xd8202c), ('W', 0xffb0b0)]);
        self.sprite(HEART_EMPTY, &heart, &[('o', 0x111111), ('R', 0x3a3434), ('W', 0x4a4444)]);
        let half: Vec<String> = heart
            .iter()
            .map(|row| row.chars().enumerate().map(|(i, c)| if i >= 8 && (c == 'R' || c == 'W') { 'E' } else { c }).collect())
            .collect();
        let half_refs: Vec<&str> = half.iter().map(|s| s.as_str()).collect();
        self.sprite(HEART_HALF, &half_refs, &[('o', 0x2a0505), ('R', 0xd8202c), ('W', 0xffb0b0), ('E', 0x3a3434)]);
        let food = [
            "................",
            "................",
            "......ooooo.....",
            "....ooMMMMMoo...",
            "...oMMmMMMMMMo..",
            "..oMMmMMMMMMMMo.",
            "..oMMMMMMMMMMMo.",
            "..oMMMMMMMMMMMo.",
            "...oMMMMMMMMMo..",
            "....ooMMMMMoo...",
            "......oooooBB...",
            "...........BBB..",
            "............BBB.",
            ".............BB.",
            "................",
            "................",
        ];
        self.sprite(FOOD_FULL, &food, &[('o', 0x3f1d0a), ('M', 0xc0603a), ('m', 0xe8a070), ('B', 0xeeeadd)]);
        self.sprite(FOOD_EMPTY, &food, &[('o', 0x111111), ('M', 0x3a3434), ('m', 0x4a4444), ('B', 0x555050)]);
        let fhalf: Vec<String> = food
            .iter()
            .map(|row| row.chars().enumerate().map(|(i, c)| if i < 8 && (c == 'M' || c == 'm') { 'E' } else { c }).collect())
            .collect();
        let fhalf_refs: Vec<&str> = fhalf.iter().map(|s| s.as_str()).collect();
        self.sprite(FOOD_HALF, &fhalf_refs, &[('o', 0x3f1d0a), ('M', 0xc0603a), ('m', 0xe8a070), ('B', 0xeeeadd), ('E', 0x3a3434)]);
        self.paint(BUBBLE, |x, y, _| {
            let d = ((x as f32 - 7.5).powi(2) + (y as f32 - 7.5).powi(2)).sqrt();
            if (4.5..6.0).contains(&d) {
                (rgb(0xcfe8ff), 1.0)
            } else if d < 4.5 && x < 7 && y < 7 && d > 2.5 {
                (rgb(0xffffff), 1.0)
            } else if d < 4.5 {
                (rgb(0x4a7fd8), 0.45)
            } else {
                ([0.0; 3], 0.0)
            }
        });

        // ---- new blocks ----
        self.sprite(TORCH, &[
            "................",
            "................",
            "................",
            ".......y........",
            "......yOy.......",
            "......OWO.......",
            "......oOo.......",
            ".......s........",
            ".......s........",
            ".......t........",
            ".......s........",
            ".......t........",
            ".......s........",
            ".......t........",
            ".......s........",
            ".......t........",
        ], &[('y', 0xffe070), ('O', 0xffa020), ('W', 0xfff8d0), ('o', 0xd06010), ('s', 0x8a6436), ('t', 0x6b4a2b)]);
        self.paint(LAVA, |x, y, r| {
            let w = ((x as f32 * 0.9 + (y as f32 * 0.6).sin() * 2.0).sin() * 0.5 + 0.5) * 0.35;
            let c = mix(rgb(0xc83a08), rgb(0xffb020), w + r * 0.2);
            (c, 1.0)
        });
        self.paint(GLOWSTONE, |x, y, r| {
            let cell = hash3(55, x as i32 / 3, y as i32 / 3, 0);
            let edge = x % 3 == 0 || y % 3 == 0;
            let c = if edge { rgb(0x8a6a2a) } else { mix(rgb(0xd8a040), rgb(0xfff0a0), cell) };
            (scale(c, 0.9 + r * 0.15), 1.0)
        });
        self.paint(BED_TOP, |x, y, r| {
            if y < 5 {
                (scale(rgb(0xf2f0ea), 0.92 + r * 0.08), 1.0) // pillow
            } else if x == 0 || x == 15 {
                (rgb(0x6b2020), 1.0)
            } else {
                (scale(rgb(0xb8302c), 0.85 + r * 0.15 - if y % 4 == 0 { 0.08 } else { 0.0 }), 1.0)
            }
        });
        self.paint(BED_SIDE, |x, y, r| {
            if y < 6 {
                ([0.0; 3], 0.0)
            } else if y < 10 {
                (scale(rgb(0xb8302c), 0.85 + r * 0.15), 1.0)
            } else if (x < 3 || x > 12) || y < 12 {
                (scale(rgb(0x8a6436), 0.85 + r * 0.15), 1.0)
            } else {
                ([0.0; 3], 0.0)
            }
        });
        let metal = |a: &mut Atlas, t: u16, base: u32, hi: u32, lo: u32| {
            a.paint(t, |x, y, r| {
                let edge = x == 0 || y == 0 || x == 15 || y == 15;
                let bevel = x == 1 || y == 1;
                let c = if edge { rgb(lo) } else if bevel { rgb(hi) } else { scale(rgb(base), 0.94 + r * 0.1) };
                (c, 1.0)
            });
        };
        metal(self, IRON_BLOCK, 0xdcdcdc, 0xffffff, 0x8c8c8c);
        metal(self, GOLD_BLOCK, 0xf2cf3a, 0xfff3a0, 0x9c7410);
        metal(self, CRYSTAL_BLOCK, 0x3fd6cf, 0xb4fffa, 0x167a74);
        self.paint(HELLSTONE, |x, y, r| {
            let vein = hash3(66, x as i32 / 2, y as i32 / 2, 0) > 0.82;
            let c = if vein { rgb(0x9a2a2a) } else { rgb(0x6e2424) };
            (scale(c, 0.75 + r * 0.4), 1.0)
        });
        self.paint(ASH, |x, y, r| {
            let ember = hash3(67, x as i32, y as i32, 0) > 0.97;
            (if ember { rgb(0xe06a20) } else { scale(rgb(0x4a4240), 0.8 + r * 0.35) }, 1.0)
        });
        self.paint(GATE, |x, y, _| {
            let dx = x as f32 - 7.5;
            let dy = y as f32 - 7.5;
            let d = (dx * dx + dy * dy).sqrt();
            let a = dy.atan2(dx);
            let swirl = ((a * 3.0 + d * 0.9).sin() * 0.5 + 0.5).powf(1.5);
            let edge = x == 0 || y == 0 || x == 15 || y == 15;
            let c = if edge { rgb(0x2a1a10) } else { mix(rgb(0x5a1060), rgb(0xff7a20), swirl) };
            (c, 1.0)
        });
        self.sprite(HIDE, &[
            "................",
            "................",
            "...bb......bb...",
            "...bHHHHHHHHb...",
            "....HhHHHHhH....",
            "....HHHHHHHH....",
            "...bHHHhHHHHb...",
            "...bHHHHHHhHb...",
            "....HHhHHHHH....",
            "....HHHHHHHH....",
            "...bHHHHhHHHb...",
            "...bb......bb...",
            "................",
            "................",
            "................",
            "................",
        ], &[('b', 0x5a3a20), ('H', 0x9a6a40), ('h', 0xb88a5a)]);
        // armor: helmet, chestplate, leggings, boots x hide, iron, gold, crystal
        let armor: [[&str; 16]; 4] = [
            [
                "................",
                "................",
                "................",
                "....dhhhhhhd....",
                "...dhHHHHHHhd...",
                "...dh......hd...",
                "...dh......hd...",
                "...dd......dd...",
                "................",
                "................",
                "................",
                "................",
                "................",
                "................",
                "................",
                "................",
            ],
            [
                "................",
                "................",
                "..ddd....ddd....",
                "..dhhd..dhhd....",
                "..dhHhddhHhd....",
                "...dhHHHHhd.....",
                "...dhhHHhhd.....",
                "...dhhhhhhd.....",
                "...dhhhhhhd.....",
                "...dhhhhhhd.....",
                "...dddddddd.....",
                "................",
                "................",
                "................",
                "................",
                "................",
            ],
            [
                "................",
                "................",
                "....dddddddd....",
                "....dhHHHHhd....",
                "....dhhhhhhd....",
                "....dhhddhhd....",
                "....dhd..dhd....",
                "....dhd..dhd....",
                "....dhd..dhd....",
                "....dhd..dhd....",
                "....ddd..ddd....",
                "................",
                "................",
                "................",
                "................",
                "................",
            ],
            [
                "................",
                "................",
                "................",
                "................",
                "................",
                "...ddd....ddd...",
                "...dhd....dhd...",
                "...dhd....dhd...",
                "..dhHd....dHhd..",
                "..dhhd....dhhd..",
                "..dddd....dddd..",
                "................",
                "................",
                "................",
                "................",
                "................",
            ],
        ];
        let atiers = [
            (0x9a6a40u32, 0xc49a6au32, 0x4a3020u32),
            (0xd8d8d8, 0xffffff, 0x6c6c6c),
            (0xf2cf3a, 0xfff3a0, 0x8c6410),
            (0x3fd6cf, 0xa8fff8, 0x167a74),
        ];
        for (k, rows) in armor.iter().enumerate() {
            for (t, &(h, hi, d)) in atiers.iter().enumerate() {
                self.sprite(ARMOR + (k * 4 + t) as u16, rows, &[('h', h), ('H', hi), ('d', d)]);
            }
        }
        self.sprite(ARMOR_ICON, &armor[1], &[('h', 0xd8d8d8), ('H', 0xffffff), ('d', 0x3a3a3a)]);
        self.sprite(ARMOR_EMPTY, &armor[1], &[('h', 0x3a3434), ('H', 0x4a4444), ('d', 0x111111)]);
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
        a.paint_extra();
        a
    }
}
