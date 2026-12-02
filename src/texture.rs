//! Procedural pixel art. All textures in the demo are generated in code, so the
//! engine ships with zero binary assets:
//!   * a 32x32-per-tile terrain atlas (grass, cobble, shingles, windows...)
//!   * a sprite sheet with animated 4-direction characters and props (trees, lamps...)
//!
//! Alpha conventions:
//!   terrain atlas : alpha 255 = emissive mask (lit windows), 0 = normal
//!   sprite sheet  : alpha 0 = transparent, 255 = opaque, 253 = opaque + emissive

use crate::util::{hash_f, hash_u32, vnoise};
use std::collections::HashMap;

pub type Rgb = [u8; 3];

pub const TILE: usize = 32;
pub const ATLAS_COLS: usize = 8;
pub const ATLAS_ROWS: usize = 4;

pub mod tiles {
    pub const GRASS_TOP: usize = 0;
    pub const GRASS_SIDE: usize = 1;
    pub const DIRT: usize = 2;
    pub const STONE: usize = 3;
    pub const COBBLE: usize = 4;
    pub const SAND: usize = 5;
    pub const PLANK: usize = 6;
    pub const ROOF_RED: usize = 7;
    pub const WALL: usize = 8;
    pub const WINDOW: usize = 9;
    pub const PATH: usize = 10;
    pub const LOG: usize = 11;
    pub const THATCH: usize = 12;
    pub const FLOWER_GRASS: usize = 13;
    pub const STONE_BRICK: usize = 14;
    pub const DOOR_BOTTOM: usize = 15;
    pub const ROOF_BLUE: usize = 16;
    pub const AWNING: usize = 17;
    pub const DOOR_TOP: usize = 18;
    pub const SANDSTONE: usize = 19;
    pub const SAND_FLOOR: usize = 20;
    pub const DARK_STONE: usize = 21;
    pub const RUNE: usize = 22;
    pub const PLATE: usize = 23;
    pub const FOREST_FLOOR: usize = 24;
    pub const MOSS_STONE: usize = 25;
    pub const GOLD_RUNE: usize = 26;
    pub const DARK_FLOOR: usize = 27;
    pub const COUNT: usize = 28;
}
use tiles::*;

// ------------------------------------------------------------------ colour helpers

pub fn hex(h: u32) -> Rgb {
    [(h >> 16) as u8, (h >> 8) as u8, h as u8]
}
pub(crate) fn mixc(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    [m(a[0], b[0]), m(a[1], b[1]), m(a[2], b[2])]
}
pub(crate) fn shade(c: Rgb, f: f32) -> Rgb {
    let m = |x: u8| (x as f32 * f).round().clamp(0.0, 255.0) as u8;
    [m(c[0]), m(c[1]), m(c[2])]
}
fn band(v: f32, pal: &[Rgb]) -> Rgb {
    let i = (v.clamp(0.0, 0.999) * pal.len() as f32) as usize;
    pal[i]
}
fn fbm(x: usize, y: usize, seed: u32) -> f32 {
    let u = x as f32 / TILE as f32;
    let v = y as f32 / TILE as f32;
    let (mut s, mut a, mut norm) = (0.0, 0.5, 0.0);
    for o in 0..3 {
        let p = 4 << o;
        s += a * vnoise(u * p as f32, v * p as f32, p, seed + o as u32 * 17);
        norm += a;
        a *= 0.5;
    }
    ((s / norm) - 0.5) * 1.9 + 0.5
}
fn h(x: usize, y: usize, seed: u32) -> f32 {
    hash_f(x as i32, y as i32, seed)
}

// ------------------------------------------------------------------ terrain tiles

fn grass(x: usize, y: usize) -> Rgb {
    let pal = [hex(0x3a7828), hex(0x479030), hex(0x58a437), hex(0x72bb46)];
    let mut c = band(fbm(x, y, 1), &pal);
    let r = h(x, y, 5);
    if r > 0.93 {
        c = pal[3];
    } else if r < 0.04 {
        c = pal[0];
    }
    c
}
fn dirt(x: usize, y: usize) -> Rgb {
    let pal = [hex(0x68442a), hex(0x7a5232), hex(0x8b6140), hex(0x9a7048)];
    let mut c = band(fbm(x, y, 3), &pal);
    let r = h(x, y, 11);
    if r > 0.965 {
        c = hex(0xb09270);
    } else if r < 0.03 {
        c = hex(0x4c3220);
    }
    c
}
fn sand(x: usize, y: usize) -> Rgb {
    let pal = [hex(0xd6bf80), hex(0xe0cb90), hex(0xe9d89f), hex(0xf0e2b0)];
    let mut c = band(fbm(x, y, 6), &pal);
    let r = h(x, y, 12);
    if r > 0.95 {
        c = hex(0xb9a468);
    }
    // faint wind ripples
    if ((x as i32 + y as i32 * 2) % 11 == 0) && h(x / 4, y, 19) > 0.4 {
        c = shade(c, 0.93);
    }
    c
}
fn stone(x: usize, y: usize) -> Rgb {
    let pal = [hex(0x70737a), hex(0x80838a), hex(0x91949b), hex(0xa3a6ac)];
    let mut c = band(fbm(x, y, 4), &pal);
    if (y + (hash_u32((x / 8) as i32, 0, 3) % 3) as usize) % 11 == 0 {
        c = shade(c, 0.82);
    }
    if h(x, y, 21) > 0.975 {
        c = shade(c, 0.7);
    }
    c
}
fn cobble(x: usize, y: usize) -> Rgb {
    let row = y / 8;
    let off = (hash_u32(row as i32, 0, 5) % 8) as usize;
    let xs = x + off;
    let col = xs / 8;
    let (lx, ly) = (xs % 8, y % 8);
    if lx == 0 || ly == 0 {
        return hex(0x4a4b50);
    }
    let pal = [hex(0x8a8a90), hex(0x9a9690), hex(0xa6a29a), hex(0x7e8088)];
    let mut c = pal[(hash_u32(col as i32, row as i32, 8) % 4) as usize];
    if lx == 1 || ly == 1 {
        c = shade(c, 1.14);
    }
    if lx == 7 || ly == 7 {
        c = shade(c, 0.82);
    }
    if h(x, y, 31) > 0.9 {
        c = shade(c, 0.93);
    }
    c
}
fn plank(x: usize, y: usize) -> Rgb {
    let row = y / 8;
    let ly = y % 8;
    if ly == 0 {
        return hex(0x5a381c);
    }
    let joint = (hash_u32(row as i32, 1, 9) % 32) as usize;
    if x == joint {
        return hex(0x5a381c);
    }
    let pal = [hex(0x9c6a38), hex(0xa8743f), hex(0x8f5e30), hex(0xb07d46)];
    let mut c = pal[(hash_u32(row as i32, (x > joint) as i32, 14) % 4) as usize];
    if h(x / (3 + row % 3), y, 3) > 0.82 {
        c = shade(c, 0.86);
    }
    if ly == 1 {
        c = shade(c, 1.1);
    }
    c
}
fn shingles(x: usize, y: usize, pal: [Rgb; 3], dark: Rgb) -> Rgb {
    let row = y / 8;
    let ly = y % 8;
    let xs = x + if row % 2 == 1 { 4 } else { 0 };
    let lx = xs % 8;
    let col = xs / 8;
    let mut c = pal[(hash_u32(col as i32, row as i32, 17) % 3) as usize];
    if ly == 7 {
        return dark;
    }
    if ly == 6 {
        c = shade(c, 0.78);
    }
    if lx == 0 {
        c = shade(c, 0.82);
    }
    if ly == 0 || ly == 1 {
        c = shade(c, 1.08);
    }
    c
}
fn timber_wall(x: usize, y: usize) -> Rgb {
    let beam = hex(0x6b4a2b);
    if x < 3 || x >= TILE - 3 || y < 3 || y >= TILE - 3 {
        let mut c = beam;
        if h(x, y / 3, 41) > 0.7 {
            c = shade(c, 0.85);
        }
        return c;
    }
    let pal = [hex(0xe0cfa6), hex(0xe8d8b2), hex(0xefe1bf)];
    let mut c = band(fbm(x, y, 7), &pal);
    if h(x, y, 44) > 0.96 {
        c = shade(c, 0.88);
    }
    c
}
fn window(x: usize, y: usize) -> (Rgb, u8) {
    let (px0, px1, py0, py1) = (8, 24, 6, 24);
    if x >= px0 && x < px1 && y >= py0 && y < py1 {
        let (lx, ly) = (x - px0, y - py0);
        if lx < 2 || lx >= 14 || ly < 2 || ly >= 16 {
            return (hex(0x4a3320), 0);
        }
        if lx == 7 || lx == 8 || ly == 8 || ly == 9 {
            return (hex(0x4a3320), 0);
        }
        // glass: warm interior seen through the pane
        let t = ly as f32 / 16.0;
        return (mixc(hex(0xf6d070), hex(0xe9a548), t), 255);
    }
    if y >= py1 && y < py1 + 3 && x >= px0 - 2 && x < px1 + 2 {
        return (hex(0x8a6038), 0); // sill
    }
    (timber_wall(x, y), 0)
}
fn door(x: usize, y: usize, top: bool) -> Rgb {
    let frame = hex(0x4a2f18);
    let (x0, x1) = (5, 27);
    if x < x0 - 2 || x >= x1 + 2 {
        return timber_wall(x, y);
    }
    // arched top
    let top_cut = if top {
        let ty = y as i32;
        let dx = (x as i32 - 16).abs();
        let arch = 8 + (dx * dx / 22).min(8);
        ty < arch - 8 + 3 - 3
    } else {
        false
    };
    if top && (y < 3 || top_cut) {
        return timber_wall(x, y);
    }
    if x < x0 || x >= x1 || (top && y < 5) {
        return frame;
    }
    let lx = x - x0;
    if lx % 7 == 0 {
        return hex(0x5a3519);
    }
    let pal = [hex(0x7a4a24), hex(0x86542a), hex(0x6e421f)];
    let mut c = pal[(lx / 7) % 3];
    if h(x, y / 4, 61) > 0.85 {
        c = shade(c, 0.88);
    }
    // handle + hinge bands
    if !top && (21..=23).contains(&x) && (14..=17).contains(&y) {
        c = hex(0xe0c060);
    }
    if y % 16 == 8 && !top {
        c = hex(0x2f2a28);
    }
    c
}
fn pathway(x: usize, y: usize) -> Rgb {
    let pal = [hex(0x9a784a), hex(0xa68256), hex(0xb4905e), hex(0xc09e6a)];
    let mut c = band(fbm(x, y, 8), &pal);
    let r = h(x, y, 13);
    if r > 0.955 {
        c = hex(0xd2c0a0);
    } else if r < 0.035 {
        c = hex(0x78603e);
    }
    c
}
fn log_tile(x: usize, y: usize) -> Rgb {
    let lx = x % 8;
    if lx == 0 {
        return hex(0x3f2814);
    }
    let pal = [hex(0x5b3a1e), hex(0x6b4527), hex(0x7a5230)];
    let mut c = pal[(lx / 3).min(2)];
    if h(x, y / 3, 71) > 0.8 {
        c = shade(c, 0.85);
    }
    c
}
fn thatch(x: usize, y: usize) -> Rgb {
    let pal = [hex(0xc09a38), hex(0xd2ae48), hex(0xe2bf5a)];
    let d = (x + y) % 6;
    let mut c = pal[(d / 2) % 3];
    if y % 8 == 7 {
        c = shade(c, 0.7);
    }
    if h(x, y, 81) > 0.93 {
        c = shade(c, 0.85);
    }
    c
}
fn flower_grass(x: usize, y: usize) -> Rgb {
    let c = grass(x, y);
    let (cx, cy) = ((x / 8) as i32, (y / 8) as i32);
    let r = hash_u32(cx, cy, 91);
    if r % 3 == 0 {
        let fx = (r >> 4) as usize % 5 + 1 + (x / 8) * 8;
        let fy = (r >> 9) as usize % 5 + 1 + (y / 8) * 8;
        let petals = [hex(0xf4f0e8), hex(0xf08ab0), hex(0xf5d24a), hex(0xb48af0)];
        let pc = petals[(r >> 14) as usize % 4];
        let (dx, dy) = (x as i32 - fx as i32, y as i32 - fy as i32);
        if dx == 0 && dy == 0 {
            return hex(0xf0b830);
        }
        if dx.abs() + dy.abs() == 1 {
            return pc;
        }
    }
    c
}
fn stone_brick(x: usize, y: usize) -> Rgb {
    let row = y / 8;
    let xs = x + if row % 2 == 1 { 8 } else { 0 };
    let (lx, ly) = (xs % 16, y % 8);
    if lx == 0 || ly == 0 {
        return hex(0x6a665c);
    }
    let pal = [hex(0xb7b09e), hex(0xc2bba8), hex(0xaaa391)];
    let mut c = pal[(hash_u32((xs / 16) as i32, row as i32, 23) % 3) as usize];
    if ly == 1 {
        c = shade(c, 1.1);
    }
    if ly == 7 {
        c = shade(c, 0.86);
    }
    if h(x, y, 29) > 0.93 {
        c = shade(c, 0.92);
    }
    c
}
fn awning(x: usize, y: usize) -> Rgb {
    let stripe = (x / 8) % 2 == 0;
    let mut c = if stripe { hex(0xc2392f) } else { hex(0xeee6d2) };
    if y > 26 && (x % 8 > 5 || x % 8 < 2) {
        c = shade(c, 0.85);
    }
    if h(x, y, 33) > 0.94 {
        c = shade(c, 0.93);
    }
    c
}


// ---- campaign tiles (desert, summit, forest)

fn sandstone(x: usize, y: usize) -> Rgb {
    let row = y / 8;
    let xs = x + if row % 2 == 1 { 8 } else { 0 };
    let (lx, ly) = (xs % 16, y % 8);
    if lx == 0 || ly == 0 {
        return hex(0x9a6a3a);
    }
    let pal = [hex(0xd9a866), hex(0xe3b673), hex(0xcf9a58)];
    let mut c = pal[(hash_u32((xs / 16) as i32, row as i32, 123) % 3) as usize];
    if ly == 1 {
        c = shade(c, 1.08);
    }
    if ly == 7 {
        c = shade(c, 0.84);
    }
    if h(x, y, 129) > 0.92 {
        c = shade(c, 0.88);
    }
    c
}
fn sand_floor(x: usize, y: usize) -> Rgb {
    let (lx, ly) = (x % 16, y % 16);
    if lx == 0 || ly == 0 {
        return hex(0xa77a44);
    }
    let pal = [hex(0xe6c486), hex(0xdcb878), hex(0xeccd94)];
    let mut c = pal[(hash_u32((x / 16) as i32, (y / 16) as i32, 131) % 3) as usize];
    if lx == 1 || ly == 1 {
        c = shade(c, 1.07);
    }
    if lx == 15 || ly == 15 {
        c = shade(c, 0.86);
    }
    // hairline cracks
    let r = hash_u32((x / 16) as i32, (y / 16) as i32, 137);
    if r % 3 == 0 && (lx as i32 - ly as i32 + (r % 5) as i32).abs() == 2 && lx > 3 && lx < 12 {
        c = shade(c, 0.8);
    }
    c
}
fn dark_stone(x: usize, y: usize) -> Rgb {
    let row = y / 8;
    let xs = x + if row % 2 == 1 { 8 } else { 0 };
    let (lx, ly) = (xs % 16, y % 8);
    if lx == 0 || ly == 0 {
        return hex(0x16131d);
    }
    let pal = [hex(0x2c2836), hex(0x353042), hex(0x3f394e)];
    let mut c = pal[(hash_u32((xs / 16) as i32, row as i32, 141) % 3) as usize];
    if ly == 1 {
        c = shade(c, 1.18);
    }
    if h(x, y, 143) > 0.95 {
        c = hex(0x5a4a7a);
    }
    c
}
fn dark_floor(x: usize, y: usize) -> Rgb {
    let (lx, ly) = (x % 16, y % 16);
    if lx == 0 || ly == 0 {
        return hex(0x1a1622);
    }
    let pal = [hex(0x34303f), hex(0x3a3546), hex(0x2f2b39)];
    let mut c = pal[(hash_u32((x / 16) as i32, (y / 16) as i32, 151) % 3) as usize];
    if lx == 1 || ly == 1 {
        c = shade(c, 1.12);
    }
    if h(x, y, 153) > 0.96 {
        c = hex(0x4a3f62);
    }
    c
}
/// Dark slab with a glowing ring glyph (alpha = emissive mask).
fn rune(x: usize, y: usize) -> (Rgb, u8) {
    let (dx, dy) = (x as f32 + 0.5 - 16.0, y as f32 + 0.5 - 16.0);
    let r = (dx * dx + dy * dy).sqrt();
    let ring = (r - 10.0).abs() < 1.0;
    let ang = dy.atan2(dx);
    let spokes = r < 9.0 && r > 4.0 && ((ang * 4.0 / std::f32::consts::PI).fract().abs() < 0.12 || (ang * 4.0 / std::f32::consts::PI).fract().abs() > 0.88);
    let dot = r < 2.0;
    if ring || spokes || dot {
        return (mixc(hex(0xd8a0ff), hex(0x9a5cff), r / 11.0), 255);
    }
    (dark_floor(x, y), 0)
}
fn plate(x: usize, y: usize) -> (Rgb, u8) {
    if x < 2 || y < 2 || x > 29 || y > 29 {
        return (hex(0x8a6236), 0);
    }
    if x < 4 || y < 4 || x > 27 || y > 27 {
        return (if x < 4 || y < 4 { hex(0xf0d39c) } else { hex(0xb08048) }, 0);
    }
    let (dx, dy) = (x as f32 + 0.5 - 16.0, y as f32 + 0.5 - 16.0);
    let r = (dx * dx + dy * dy).sqrt();
    let ang = dy.atan2(dx) / std::f32::consts::TAU * 8.0;
    let ray = r > 7.0 && r < 11.0 && (ang.fract() < 0.18 || ang.fract() > 0.82);
    if r < 5.0 || ray {
        return (mixc(hex(0xfff0a0), hex(0xffb030), r / 11.0), 255);
    }
    if r < 6.0 {
        return (hex(0x9a6a3a), 0);
    }
    (shade(sand_floor(x, y), 0.94), 0)
}
fn gold_rune(x: usize, y: usize) -> (Rgb, u8) {
    let (dx, dy) = (x as i32 - 16, y as i32 - 15);
    // a stylised sun: disc + four rays
    let d2 = dx * dx + dy * dy;
    let glyph = d2 <= 20 || (dx == 0 && dy.abs() <= 10 && dy.abs() >= 6) || (dy == 0 && dx.abs() <= 10 && dx.abs() >= 6);
    if glyph && (4..28).contains(&x) {
        return (if d2 <= 6 { hex(0xfff4c0) } else { hex(0xffc848) }, 255);
    }
    (sandstone(x, y), 0)
}
fn forest_floor(x: usize, y: usize) -> Rgb {
    let pal = [hex(0x24502a), hex(0x2c5e30), hex(0x356b36), hex(0x3f7a3c)];
    let mut c = band(fbm(x, y, 161), &pal);
    let r = h(x, y, 163);
    if r > 0.975 {
        c = hex(0xb8742c); // fallen leaf
    } else if r > 0.955 {
        c = hex(0x8a5a24);
    } else if r < 0.03 {
        c = hex(0x1a3a1e);
    }
    c
}
fn moss_stone(x: usize, y: usize) -> Rgb {
    let c = stone_brick(x, y);
    let m = fbm(x, y, 171);
    if m > 0.62 || (y % 8 < 2 && m > 0.45) {
        return band((m - 0.45) * 2.0, &[hex(0x3c6a32), hex(0x4c7e3a), hex(0x5f9446)]);
    }
    shade(c, 0.82)
}

fn paint_tile(kind: usize, x: usize, y: usize) -> ([u8; 3], u8) {
    let c = match kind {
        GRASS_TOP => grass(x, y),
        GRASS_SIDE => {
            let e = 5 + (hash_u32(x as i32, 0, 9) % 4) as usize;
            if y + 1 == e {
                shade(grass(x, y), 0.72)
            } else if y < e {
                shade(grass(x, y), 0.9)
            } else {
                dirt(x, y)
            }
        }
        DIRT => dirt(x, y),
        STONE => stone(x, y),
        COBBLE => cobble(x, y),
        SAND => sand(x, y),
        PLANK => plank(x, y),
        ROOF_RED => shingles(x, y, [hex(0xa63d32), hex(0xb94a3a), hex(0xc4573f)], hex(0x5e1f1c)),
        ROOF_BLUE => shingles(x, y, [hex(0x3d5a8c), hex(0x4a6aa0), hex(0x5878b0)], hex(0x1b2a45)),
        WALL => timber_wall(x, y),
        WINDOW => return {
            let (c, a) = window(x, y);
            (c, a)
        },
        PATH => pathway(x, y),
        LOG => log_tile(x, y),
        THATCH => thatch(x, y),
        FLOWER_GRASS => flower_grass(x, y),
        STONE_BRICK => stone_brick(x, y),
        DOOR_BOTTOM => door(x, y, false),
        DOOR_TOP => door(x, y, true),
        AWNING => awning(x, y),
        SANDSTONE => sandstone(x, y),
        SAND_FLOOR => sand_floor(x, y),
        DARK_STONE => dark_stone(x, y),
        RUNE => return rune(x, y),
        PLATE => return plate(x, y),
        FOREST_FLOOR => forest_floor(x, y),
        MOSS_STONE => moss_stone(x, y),
        GOLD_RUNE => return gold_rune(x, y),
        DARK_FLOOR => dark_floor(x, y),
        _ => [255, 0, 255],
    };
    (c, 0)
}

/// Returns (rgba pixels, width, height)
pub fn terrain_atlas() -> (Vec<u8>, u32, u32) {
    let w = ATLAS_COLS * TILE;
    let hgt = ATLAS_ROWS * TILE;
    let mut px = vec![0u8; w * hgt * 4];
    for t in 0..COUNT {
        let (cx, cy) = ((t % ATLAS_COLS) * TILE, (t / ATLAS_COLS) * TILE);
        for y in 0..TILE {
            for x in 0..TILE {
                let (c, a) = paint_tile(t, x, y);
                let i = ((cy + y) * w + cx + x) * 4;
                px[i] = c[0];
                px[i + 1] = c[1];
                px[i + 2] = c[2];
                px[i + 3] = a;
            }
        }
    }
    (px, w as u32, hgt as u32)
}

// ------------------------------------------------------------------ canvas

#[derive(Clone)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub data: Vec<[u8; 4]>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, h, data: vec![[0, 0, 0, 0]; w * h] }
    }
    pub fn set(&mut self, x: i32, y: i32, c: Rgb) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.data[y as usize * self.w + x as usize] = [c[0], c[1], c[2], 255];
        }
    }
    pub fn set_glow(&mut self, x: i32, y: i32, c: Rgb) {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            self.data[y as usize * self.w + x as usize] = [c[0], c[1], c[2], 253];
        }
    }
    pub fn get(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        if x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h {
            Some(self.data[y as usize * self.w + x as usize])
        } else {
            None
        }
    }
    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, c);
            }
        }
    }
    /// 1px outline around opaque pixels, tinted from the neighbouring colour.
    pub fn outline(&mut self) {
        let src = self.clone();
        for y in 0..self.h as i32 {
            for x in 0..self.w as i32 {
                if src.get(x, y).unwrap()[3] != 0 {
                    continue;
                }
                let mut best: Option<[u8; 4]> = None;
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    if let Some(p) = src.get(x + dx, y + dy) {
                        if p[3] != 0 {
                            best = Some(p);
                        }
                    }
                }
                if let Some(p) = best {
                    self.set(x, y, shade([p[0], p[1], p[2]], 0.28));
                }
            }
        }
    }
}

// ------------------------------------------------------------------ characters

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Front,
    Back,
    Side,
}
impl Dir {
    pub fn letter(self) -> &'static str {
        match self {
            Dir::Front => "f",
            Dir::Back => "b",
            Dir::Side => "s",
        }
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Acc {
    None,
    Sword,
    Staff,
    Bag,
    Skirt,
    Lantern,
}

#[derive(Clone, Copy)]
pub struct CharStyle {
    pub skin: Rgb,
    pub hair: Rgb,
    pub tunic: Rgb,
    pub trim: Rgb,
    pub pants: Rgb,
    pub boots: Rgb,
    pub cape: Option<Rgb>,
    pub hat: Option<Rgb>,
    pub hair_long: bool,
    pub acc: Acc,
}

#[derive(Clone, Copy)]
pub struct Pose {
    pub frame: usize,
    pub arms_up: bool,
}

pub const CHAR_W: usize = 20;
pub const CHAR_H: usize = 28;

struct Pen {
    c: Canvas,
}
impl Pen {
    /// content-space rectangle (content origin is offset inside the canvas margin)
    fn r(&mut self, x: i32, y: i32, w: i32, h: i32, col: Rgb) {
        self.c.rect(x + 2, y + 3, w, h, col);
    }
    fn p(&mut self, x: i32, y: i32, col: Rgb) {
        self.c.set(x + 2, y + 3, col);
    }
}

pub fn draw_char(s: &CharStyle, dir: Dir, pose: Pose) -> Canvas {
    let mut pen = Pen { c: Canvas::new(CHAR_W, CHAR_H) };
    let f = pose.frame % 4;
    let by: i32 = (f % 2) as i32; // body sinks 1px when legs are spread
    let dark = hex(0x2b1d17);
    let steel = hex(0xc8ccd6);
    let wood = hex(0x6b4423);
    let pants_d = shade(s.pants, 0.78);
    let tunic_d = shade(s.tunic, 0.82);
    let arm_sw: i32 = match f {
        1 => -1,
        3 => 1,
        _ => 0,
    };

    match dir {
        Dir::Front | Dir::Back => {
            let front = dir == Dir::Front;
            // cape behind the body
            if let Some(cape) = s.cape {
                let sway = (f % 2) as i32;
                if front {
                    pen.r(3, 11 + by, 1, 9, shade(cape, 0.8));
                    pen.r(12, 11 + by, 1, 9, shade(cape, 0.8));
                } else {
                    pen.r(3 - sway, 11 + by, 10 + 2 * sway, 11, cape);
                    pen.r(4, 12 + by, 8, 1, shade(cape, 1.15));
                }
            }
            // legs
            let (ll, lr) = (if f == 1 { 1 } else { 0 }, if f == 3 { 1 } else { 0 });
            pen.r(5, 18 + by, 3, 4 - by, s.pants);
            pen.r(8, 18 + by, 3, 4 - by, pants_d);
            pen.r(5, 22 - ll, 3, 2, s.boots);
            pen.r(8, 22 - lr, 3, 2, s.boots);
            // skirt
            if s.acc == Acc::Skirt {
                pen.r(3, 16 + by, 10, 4, s.tunic);
                pen.r(2, 19 + by, 12, 2, tunic_d);
                pen.r(2, 20 + by, 12, 1, s.trim);
            }
            // torso
            if !(s.cape.is_some() && !front) {
                pen.r(4, 11 + by, 8, 7, s.tunic);
                pen.r(4, 16 + by, 8, 1, s.trim);
                if front {
                    pen.r(6, 11 + by, 4, 1, s.trim);
                    pen.r(7, 12 + by, 2, 4, shade(s.tunic, 1.12));
                }
            } else {
                pen.r(4, 11 + by, 8, 1, s.trim); // collar visible over the cape
            }
            // arms
            let up = pose.arms_up;
            let (al, ar) = if up { (-5, -5) } else { (arm_sw, -arm_sw) };
            pen.r(2, 12 + by + al, 2, 5, tunic_d);
            pen.r(12, 12 + by + ar, 2, 5, tunic_d);
            pen.r(2, 17 + by + al, 2, 1, s.skin);
            pen.r(12, 17 + by + ar, 2, 1, s.skin);
            // bag
            if s.acc == Acc::Bag {
                if front {
                    for i in 0..6 {
                        pen.p(5 + i, 11 + by + i, hex(0x6b4423));
                    }
                } else {
                    pen.r(3, 10 + by, 10, 9, hex(0x8a5a2b));
                    pen.r(3, 10 + by, 10, 2, hex(0x6b4423));
                    pen.r(7, 12 + by, 2, 2, hex(0xe0c060));
                }
            }
            // head
            pen.r(4, 4 + by, 8, 7, s.skin);
            let hair = s.hair;
            if front {
                if s.hat.is_none() {
                    pen.r(5, 2 + by, 6, 1, hair);
                    pen.r(4, 3 + by, 8, 2, hair);
                    for x in [4, 5, 10, 11] {
                        pen.p(x, 5 + by, hair);
                    }
                }
                let side_len = if s.hair_long { 8 } else { 3 };
                pen.r(4, 5 + by, 1, side_len, hair);
                pen.r(11, 5 + by, 1, side_len, hair);
                pen.p(6, 7 + by, dark);
                pen.p(9, 7 + by, dark);
                pen.p(7, 9 + by, shade(s.skin, 0.8));
            } else {
                let len = if s.hair_long { 12 } else { 6 };
                pen.r(5, 2 + by, 6, 1, hair);
                pen.r(4, 3 + by, 8, len, hair);
                pen.r(5, 3 + by, 6, 1, shade(hair, 1.2));
            }
            if let Some(hat) = s.hat {
                pen.r(7, 0 + by, 2, 1, hat);
                pen.r(6, 1 + by, 4, 1, hat);
                pen.r(5, 2 + by, 6, 1, hat);
                pen.r(2, 3 + by, 12, 2, hat);
                pen.r(2, 4 + by, 12, 1, shade(hat, 0.75));
                pen.r(5, 3 + by, 6, 1, s.trim);
            }
            match s.acc {
                Acc::Sword => {
                    pen.r(2, 17 + by, 1, 5, hex(0x4a3b2a));
                    pen.p(2, 16 + by, steel);
                    pen.p(1, 17 + by, hex(0xe0c060));
                    pen.p(3, 17 + by, hex(0xe0c060));
                }
                Acc::Staff => {
                    pen.r(14, 5 + by, 1, 19, wood);
                    pen.r(13, 3 + by, 3, 3, hex(0x7a4aa8));
                    pen.c.set_glow(15, 6 + by, hex(0xe9a6ff));
                    pen.r(14, 4 + by, 1, 1, hex(0xe9a6ff));
                    pen.c.set_glow(2 + 14, 3 + 4 + by, hex(0xf4d8ff));
                }
                Acc::Lantern => {
                    // lantern hanging from the right hand (screen right in front view)
                    let lx = if front { 12 } else { 2 };
                    let ly = 18 + by + if pose.arms_up { -6 } else { ar.max(al).min(0) };
                    let iron = hex(0x2e2a30);
                    pen.r(lx, ly, 3, 1, iron);
                    pen.r(lx, ly + 4, 3, 1, iron);
                    pen.r(lx - 1, ly + 1, 1, 3, iron);
                    pen.r(lx + 3, ly + 1, 1, 3, iron);
                    for yy in 1..4 {
                        for xx in 0..3 {
                            pen.c.set_glow(lx + xx + 2, ly + yy + 3, if yy == 1 { hex(0xfff2b8) } else { hex(0xffc860) });
                        }
                    }
                }
                _ => {}
            }
        }
        Dir::Side => {
            // cape trailing behind
            if let Some(cape) = s.cape {
                let sway = (f % 2) as i32;
                pen.r(2 - sway, 11 + by, 5 + sway, 10, cape);
                pen.r(2 - sway, 11 + by, 5 + sway, 1, shade(cape, 1.15));
            }
            // legs: far leg (darker) then near leg
            let (far, near, far_lift, near_lift) = match f {
                1 => (8, 4, 0, 1),
                3 => (4, 8, 1, 0),
                _ => (6, 7, 0, 0),
            };
            pen.r(far, 18 + by, 3, 4 - by, pants_d);
            pen.r(far, 22 - far_lift, 3, 2, shade(s.boots, 0.8));
            pen.r(near, 18 + by, 3, 4 - by, s.pants);
            pen.r(near, 22 - near_lift, 4, 2, s.boots);
            if s.acc == Acc::Skirt {
                pen.r(4, 16 + by, 9, 4, s.tunic);
                pen.r(3, 19 + by, 11, 2, tunic_d);
                pen.r(3, 20 + by, 11, 1, s.trim);
            }
            if s.acc == Acc::Bag {
                pen.r(2, 11 + by, 4, 8, hex(0x8a5a2b));
                pen.r(2, 11 + by, 4, 2, hex(0x6b4423));
            }
            if s.acc == Acc::Sword {
                for (x, y) in [(4, 17), (3, 18), (3, 19), (2, 20), (2, 21), (1, 22)] {
                    pen.p(x, y + by, hex(0x4a3b2a));
                }
                pen.p(5, 16 + by, hex(0xe0c060));
            }
            // torso
            pen.r(5, 11 + by, 6, 7, s.tunic);
            pen.r(5, 16 + by, 6, 1, s.trim);
            // near arm
            let ao = match f {
                1 => 2,
                3 => -2,
                _ => 0,
            };
            pen.r(7 + ao, 12 + by, 2, 5, tunic_d);
            pen.r(7 + ao, 17 + by, 2, 1, s.skin);
            if s.acc == Acc::Staff {
                pen.r(9 + ao.max(0), 5 + by, 1, 19, wood);
                pen.r(8 + ao.max(0), 3 + by, 3, 3, hex(0x7a4aa8));
                pen.c.set_glow(9 + ao.max(0) + 2, 4 + 3 + by, hex(0xf4d8ff));
            }
            if s.acc == Acc::Lantern {
                let (lx, ly) = (9 + ao.max(-1), 18 + by);
                let iron = hex(0x2e2a30);
                pen.r(lx, ly, 3, 1, iron);
                pen.r(lx, ly + 4, 3, 1, iron);
                pen.r(lx - 1, ly + 1, 1, 3, iron);
                pen.r(lx + 3, ly + 1, 1, 3, iron);
                for yy in 1..4 {
                    for xx in 0..3 {
                        pen.c.set_glow(lx + xx + 2, ly + yy + 3, if yy == 1 { hex(0xfff2b8) } else { hex(0xffc860) });
                    }
                }
            }
            // head
            pen.r(5, 4 + by, 7, 7, s.skin);
            pen.p(12, 8 + by, s.skin);
            let hair = s.hair;
            if s.hat.is_none() {
                pen.r(5, 2 + by, 7, 3, hair);
                pen.p(4, 3 + by, hair);
                pen.p(11, 5 + by, hair);
                pen.p(10, 5 + by, hair);
            }
            let back_len = if s.hair_long { 10 } else { 5 };
            pen.r(4, 4 + by, 3, back_len, hair);
            pen.p(10, 7 + by, dark);
            if let Some(hat) = s.hat {
                pen.r(7, 0 + by, 3, 1, hat);
                pen.r(6, 1 + by, 5, 1, hat);
                pen.r(5, 2 + by, 7, 1, hat);
                pen.r(2, 3 + by, 12, 2, hat);
                pen.r(2, 4 + by, 12, 1, shade(hat, 0.75));
                pen.r(5, 3 + by, 7, 1, s.trim);
            }
        }
    }
    pen.c.outline();
    pen.c
}

/// The cast of the demo. Names are used as sprite-sheet keys.
pub fn roster() -> Vec<(&'static str, CharStyle)> {
    vec![
        ("hero", CharStyle {
            skin: hex(0xf0c8a0), hair: hex(0x5a3825), tunic: hex(0x3b6fb6), trim: hex(0xe8d28a),
            pants: hex(0x5a4636), boots: hex(0x3a2a20), cape: Some(hex(0xa83232)), hat: None,
            hair_long: false, acc: Acc::Lantern,
        }),
        ("elder", CharStyle {
            skin: hex(0xe8c09a), hair: hex(0xf2f0ea), tunic: hex(0x2e7d74), trim: hex(0xe8c860),
            pants: hex(0x24524c), boots: hex(0x2a2a24), cape: Some(hex(0x1f5a54)), hat: None,
            hair_long: true, acc: Acc::Staff,
        }),
        ("guard", CharStyle {
            skin: hex(0xc98e62), hair: hex(0x1e1610), tunic: hex(0x6a6e7a), trim: hex(0xd0b060),
            pants: hex(0x3a3a44), boots: hex(0x2a2420), cape: Some(hex(0x2d4f8a)), hat: None,
            hair_long: false, acc: Acc::Sword,
        }),
        ("mage", CharStyle {
            skin: hex(0xf0c8a0), hair: hex(0xdcdce8), tunic: hex(0x7a4aa8), trim: hex(0xf0c050),
            pants: hex(0x4a3a6a), boots: hex(0x2a2030), cape: None, hat: Some(hex(0x5a3a88)),
            hair_long: true, acc: Acc::Staff,
        }),
        ("merchant", CharStyle {
            skin: hex(0xd9a574), hair: hex(0x2a2018), tunic: hex(0x4e8a46), trim: hex(0xe0d090),
            pants: hex(0x6a5a3a), boots: hex(0x3a2a1a), cape: None, hat: None,
            hair_long: false, acc: Acc::Bag,
        }),
        ("dancer", CharStyle {
            skin: hex(0xf0c8a0), hair: hex(0xc23a3a), tunic: hex(0xd9506a), trim: hex(0xf6e08a),
            pants: hex(0xe8e0d0), boots: hex(0xd9506a), cape: None, hat: None,
            hair_long: true, acc: Acc::Skirt,
        }),
    ]
}

// ------------------------------------------------------------------ props

const LEAF_GREEN: [u32; 4] = [0x2a5f2b, 0x387a33, 0x4c9a3c, 0x74bf54];
const LEAF_AUTUMN: [u32; 4] = [0x8f3b1c, 0xb85a1f, 0xd9822b, 0xf0b040];
const LEAF_BLOSSOM: [u32; 4] = [0xc4638c, 0xd9799f, 0xea9bb8, 0xf7c3d4];

fn blob_canvas(w: usize, hh: usize, circles: &[(f32, f32, f32)], pal: [u32; 4], seed: u32, c: &mut Canvas) {
    let _ = (w, hh);
    for y in 0..c.h as i32 {
        for x in 0..c.w as i32 {
            let mut hit: Option<(f32, f32, f32)> = None;
            for &(cx, cy, r) in circles {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                if dx * dx + dy * dy <= r * r {
                    hit = Some((cx, cy, r));
                }
            }
            if let Some((cx, cy, r)) = hit {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let l = -(dx * 0.5 + dy * 0.8) / r; // light from upper-left
                let n = hash_f(x, y, seed) - 0.5;
                let mut idx = ((l * 0.5 + 0.5 + n * 0.55) * 3.99).floor() as i32;
                let rr = hash_f(x, y, seed + 9);
                if rr > 0.93 {
                    idx += 1;
                } else if rr < 0.06 {
                    idx -= 1;
                }
                c.set(x, y, hex(pal[idx.clamp(0, 3) as usize]));
            }
        }
    }
}

pub fn oak(seed: u32, variant: u32) -> Canvas {
    let mut c = Canvas::new(40, 48);
    let bark = [hex(0x4a2f1a), hex(0x5d3b22), hex(0x6f4a2b)];
    for y in 28..46i32 {
        let flare = if y > 40 { 2 } else { 0 };
        for x in (17 - flare)..(24 + flare) {
            let i = if x < 19 { 2 } else if x > 21 + flare { 0 } else { 1 };
            let mut col = bark[i];
            if hash_f(x, y, seed) > 0.9 {
                col = shade(col, 0.8);
            }
            c.set(x, y, col);
        }
    }
    let pal = match variant {
        1 => LEAF_AUTUMN,
        2 => LEAF_BLOSSOM,
        _ => LEAF_GREEN,
    };
    let circles = [
        (20.0, 17.0, 12.0),
        (11.0, 22.0, 8.0),
        (29.0, 22.0, 8.0),
        (15.0, 11.0, 7.5),
        (26.0, 11.0, 7.5),
        (20.0, 27.0, 7.0),
    ];
    blob_canvas(40, 48, &circles, pal, seed, &mut c);
    c.outline();
    c
}

pub fn pine(seed: u32) -> Canvas {
    let mut c = Canvas::new(30, 50);
    for y in 40..48 {
        for x in 13..17 {
            c.set(x, y, if x < 15 { hex(0x5d3b22) } else { hex(0x4a2f1a) });
        }
    }
    let pal = [hex(0x1c4a34), hex(0x266043), hex(0x317a52), hex(0x419565)];
    for tier in 0..4 {
        let apex = 3.0 + tier as f32 * 9.0;
        let base = apex + 15.0;
        let half = 5.0 + tier as f32 * 2.3;
        for y in apex as i32..=base as i32 {
            let w = half * (y as f32 - apex) / (base - apex);
            for x in 0..30 {
                let dx = x as f32 + 0.5 - 15.0;
                if dx.abs() <= w {
                    let l = -dx / half * 0.5 + 0.5 - ((y as f32 - apex) / 15.0) * 0.25;
                    let n = hash_f(x, y, seed) - 0.5;
                    let idx = ((l + n * 0.5) * 3.99).floor().clamp(0.0, 3.0) as usize;
                    let mut col = pal[idx];
                    if y as f32 > base - 2.0 {
                        col = shade(col, 0.7);
                    }
                    c.set(x, y, col);
                }
            }
        }
    }
    c.outline();
    c
}

pub fn bush(seed: u32, flowery: bool) -> Canvas {
    let mut c = Canvas::new(22, 16);
    blob_canvas(22, 16, &[(6.0, 9.0, 4.5), (11.0, 7.0, 5.5), (16.0, 9.0, 4.5)], LEAF_GREEN, seed, &mut c);
    if flowery {
        for i in 0..7 {
            let x = 4 + (hash_u32(i, 1, seed) % 14) as i32;
            let y = 4 + (hash_u32(i, 2, seed) % 8) as i32;
            if c.get(x, y).map_or(false, |p| p[3] != 0) {
                c.set(x, y, hex(0xf6c0d8));
            }
        }
    }
    c.outline();
    c
}

pub fn rock(seed: u32) -> Canvas {
    let mut c = Canvas::new(18, 14);
    let pal = [hex(0x5e6168), hex(0x7a7d84), hex(0x9a9da4), hex(0xb4b7bc)];
    for y in 0..14i32 {
        for x in 0..18i32 {
            let (dx, dy) = ((x as f32 + 0.5 - 9.0) / 6.5, (y as f32 + 0.5 - 8.0) / 4.8);
            if dx * dx + dy * dy <= 1.0 && y > 2 {
                let l = -(dx * 0.5 + dy * 0.8) * 0.5 + 0.5;
                let n = hash_f(x, y, seed) - 0.5;
                c.set(x, y, pal[((l + n * 0.4) * 3.99).floor().clamp(0.0, 3.0) as usize]);
            }
        }
    }
    c.outline();
    c
}

pub fn flowers(col: Rgb, seed: u32) -> Canvas {
    let mut c = Canvas::new(14, 12);
    for i in 0..4 {
        let x = 2 + i * 3 + (hash_u32(i, 0, seed) % 2) as i32;
        let top = 2 + (hash_u32(i, 1, seed) % 4) as i32;
        for y in top..10 {
            c.set(x, y, hex(0x3f8a34));
        }
        c.set(x - 1, top, col);
        c.set(x + 1, top, col);
        c.set(x, top - 1, col);
        c.set(x, top + 1, shade(col, 0.85));
        c.set(x, top, hex(0xf6d24a));
        if i % 2 == 0 {
            c.set(x + 1, 8, hex(0x58a437));
        }
    }
    c.outline();
    c
}

pub fn tuft(seed: u32) -> Canvas {
    let mut c = Canvas::new(12, 10);
    for i in 0..5 {
        let x = 2 + i * 2;
        let hgt = 4 + (hash_u32(i, 0, seed) % 4) as i32;
        let lean = (hash_u32(i, 1, seed) % 3) as i32 - 1;
        for k in 0..hgt {
            let xx = x + if k > hgt / 2 { lean } else { 0 };
            let col = mixc(hex(0x3a7828), hex(0x7cc24a), k as f32 / hgt as f32);
            c.set(xx, 8 - k, col);
        }
    }
    c.outline();
    c
}

pub fn lamp() -> Canvas {
    let mut c = Canvas::new(12, 34);
    let iron = hex(0x2e3038);
    c.rect(5, 9, 2, 22, iron);
    c.rect(4, 29, 4, 2, shade(iron, 1.3));
    c.rect(3, 31, 6, 1, iron);
    c.set(5, 12, shade(iron, 1.6));
    // lantern cage + glowing glass
    c.rect(3, 2, 6, 1, iron);
    c.rect(2, 1, 8, 1, iron);
    c.rect(4, 0, 4, 1, iron);
    c.rect(3, 8, 6, 1, iron);
    c.rect(3, 3, 1, 5, iron);
    c.rect(8, 3, 1, 5, iron);
    for y in 3..8 {
        for x in 4..8 {
            c.set_glow(x, y, if y < 5 { hex(0xfff0b0) } else { hex(0xffd070) });
        }
    }
    c.outline();
    c
}

pub fn barrel() -> Canvas {
    let mut c = Canvas::new(16, 18);
    let pal = [hex(0x7a4e28), hex(0x8e5c30), hex(0xa06a38)];
    for y in 1..15i32 {
        let bulge = if (4..11).contains(&y) { 0 } else { 1 };
        for x in (2 + bulge)..(12 - bulge) {
            let mut col = pal[((x - 2) / 3).min(2) as usize];
            if (x - 2) % 3 == 0 {
                col = shade(col, 0.8);
            }
            if y == 3 || y == 11 {
                col = hex(0x3a3a40);
            }
            c.set(x, y, col);
        }
    }
    c.rect(2, 1, 10, 1, hex(0xb98a5a));
    c.outline();
    c
}

pub fn crate_sprite() -> Canvas {
    let mut c = Canvas::new(18, 18);
    for y in 1..15i32 {
        for x in 1..15i32 {
            let edge = x < 3 || x > 12 || y < 3 || y > 12;
            let diag = (x - y).abs() <= 1;
            let col = if edge || diag { hex(0x8e5c30) } else { hex(0xb98a50) };
            c.set(x, y, if (x + y) % 5 == 0 { shade(col, 0.92) } else { col });
        }
    }
    c.outline();
    c
}

pub fn logs() -> Canvas {
    let mut c = Canvas::new(22, 12);
    for (ox, oy) in [(1, 5), (1, 8), (4, 2)] {
        for y in oy..oy + 3 {
            for x in ox..ox + 16 {
                c.set(x, y, if y == oy { hex(0x7a5230) } else { hex(0x5b3a1e) });
            }
        }
        c.set(ox + 16, oy + 1, hex(0xd9b070));
        c.set(ox + 15, oy + 1, hex(0xb98a50));
    }
    c.outline();
    c
}

pub fn mushroom(seed: u32) -> Canvas {
    let mut c = Canvas::new(12, 12);
    c.rect(5, 6, 2, 4, hex(0xefe4d0));
    c.rect(3, 3, 6, 3, hex(0xd83a34));
    c.rect(4, 2, 4, 1, hex(0xd83a34));
    c.set(4, 4, hex(0xffffff));
    c.set(7, 3, hex(0xffffff));
    let _ = seed;
    c.outline();
    c
}

pub fn reed(seed: u32) -> Canvas {
    let mut c = Canvas::new(12, 26);
    for i in 0..3 {
        let x = 3 + i * 3;
        let hgt = 14 + (hash_u32(i, 3, seed) % 6) as i32;
        for k in 0..hgt {
            c.set(x, 23 - k, mixc(hex(0x3a7828), hex(0x72bb46), k as f32 / hgt as f32));
        }
        if i != 1 {
            c.rect(x - 1, 23 - hgt - 2, 2, 4, hex(0x6b4423));
        }
    }
    c.outline();
    c
}

// ------------------------------------------------------------------ sprite sheet

#[derive(Clone, Copy, Debug)]
pub struct SpriteRect {
    /// u0, v0, u1, v1 (v0 = top)
    pub uv: [f32; 4],
    pub w: f32,
    pub h: f32,
}

pub struct SpriteSheet {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub rects: HashMap<String, SpriteRect>,
}

impl SpriteSheet {
    pub fn get(&self, name: &str) -> SpriteRect {
        *self.rects.get(name).unwrap_or_else(|| panic!("missing sprite '{name}'"))
    }
}

pub fn build_sprite_sheet() -> SpriteSheet {
    let mut items: Vec<(String, Canvas)> = Vec::new();
    for (name, style) in roster() {
        for dir in [Dir::Front, Dir::Back, Dir::Side] {
            for frame in 0..4 {
                items.push((
                    format!("{}_{}_{}", name, dir.letter(), frame),
                    draw_char(&style, dir, Pose { frame, arms_up: false }),
                ));
            }
        }
        if name == "hero" {
            for frame in 0..2 {
                items.push((format!("hero_cast_{frame}"), draw_char(&style, Dir::Front, Pose { frame, arms_up: true })));
            }
        }
        if name == "dancer" {
            for frame in 0..4 {
                items.push((
                    format!("dancer_dance_{frame}"),
                    draw_char(&style, Dir::Front, Pose { frame: if frame % 2 == 0 { 0 } else { 1 }, arms_up: frame < 2 }),
                ));
            }
        }
    }
    for v in 0..3 {
        items.push((format!("oak{v}"), oak(7 + v * 13, v)));
    }
    items.push(("oak3".into(), oak(91, 0)));
    for v in 0..2 {
        items.push((format!("pine{v}"), pine(3 + v * 5)));
    }
    items.push(("bush0".into(), bush(5, false)));
    items.push(("bush1".into(), bush(9, true)));
    items.push(("rock0".into(), rock(2)));
    items.push(("rock1".into(), rock(8)));
    items.push(("flowers_pink".into(), flowers(hex(0xf08ab0), 1)));
    items.push(("flowers_white".into(), flowers(hex(0xf4f0e8), 2)));
    items.push(("flowers_blue".into(), flowers(hex(0x8aa8f0), 3)));
    items.push(("flowers_yellow".into(), flowers(hex(0xf5d24a), 4)));
    items.push(("tuft0".into(), tuft(1)));
    items.push(("tuft1".into(), tuft(2)));
    items.push(("tuft2".into(), tuft(3)));
    items.push(("lamp".into(), lamp()));
    items.push(("barrel".into(), barrel()));
    items.push(("crate".into(), crate_sprite()));
    items.push(("logs".into(), logs()));
    items.push(("mushroom".into(), mushroom(1)));
    items.push(("reed0".into(), reed(1)));
    items.push(("reed1".into(), reed(2)));

    // ---- campaign art
    use crate::art;
    items.push(("lamp_off".into(), art::lamp_off()));
    for f in 0..4 {
        items.push((format!("wisp_{f}"), art::wisp(f)));
        items.push((format!("boss_{f}"), art::boss(f)));
    }
    items.push(("brazier_off".into(), art::brazier(false)));
    items.push(("brazier_on".into(), art::brazier(true)));
    for v in 0..3 {
        items.push((format!("thorns{v}"), art::thorns(11 + v * 7)));
        items.push((format!("cactus{v}"), art::cactus(v * 5 + 2)));
    }
    for v in 0..2 {
        items.push((format!("palm{v}"), art::palm(v)));
        items.push((format!("drybush{v}"), art::dry_bush(v + 3)));
        items.push((format!("glowshroom{v}"), art::glowshroom(v)));
        items.push((format!("rubble{v}"), art::rubble(v + 1, false)));
        items.push((format!("darkrubble{v}"), art::rubble(v + 9, true)));
    }
    items.push(("seed".into(), art::seed()));
    items.push(("ember".into(), art::ember()));
    items.push(("sign".into(), art::signpost()));

    // shelf packing
    let (sw, sh) = (1024usize, 1024usize);
    items.sort_by(|a, b| b.1.h.cmp(&a.1.h));
    let mut rgba = vec![0u8; sw * sh * 4];
    let mut rects = HashMap::new();
    let (mut x, mut y, mut row_h) = (1usize, 1usize, 0usize);
    for (name, cv) in &items {
        if x + cv.w + 1 > sw {
            x = 1;
            y += row_h + 1;
            row_h = 0;
        }
        assert!(y + cv.h + 1 <= sh, "sprite sheet overflow");
        for cy in 0..cv.h {
            for cx in 0..cv.w {
                let p = cv.data[cy * cv.w + cx];
                let i = ((y + cy) * sw + x + cx) * 4;
                rgba[i..i + 4].copy_from_slice(&p);
            }
        }
        rects.insert(
            name.clone(),
            SpriteRect {
                uv: [x as f32 / sw as f32, y as f32 / sh as f32, (x + cv.w) as f32 / sw as f32, (y + cv.h) as f32 / sh as f32],
                w: cv.w as f32,
                h: cv.h as f32,
            },
        );
        x += cv.w + 1;
        row_h = row_h.max(cv.h);
    }
    SpriteSheet { rgba, w: sw as u32, h: sh as u32, rects }
}
