//! Procedural pixel art for the campaign: enemies, the final boss, braziers,
//! desert and forest props, collectibles. Same conventions as `texture.rs`
//! (alpha 253 = emissive pixel).

use crate::texture::{hex, lamp, mixc, shade, Canvas, Rgb};
use crate::util::{hash_f, hash_u32};

fn glow_disc(c: &mut Canvas, cx: f32, cy: f32, r: f32, inner: Rgb, outer: Rgb) {
    for y in (cy - r - 1.0) as i32..=(cy + r + 1.0) as i32 {
        for x in (cx - r - 1.0) as i32..=(cx + r + 1.0) as i32 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            if d <= r {
                c.set_glow(x, y, mixc(inner, outer, (d / r).powf(1.5)));
            }
        }
    }
}

/// A lamp whose glass is cold and dark (not yet lit).
pub fn lamp_off() -> Canvas {
    let mut c = lamp();
    for y in 3..8 {
        for x in 4..8 {
            c.set(x, y, if y < 5 { hex(0x4a5466) } else { hex(0x323a4a) });
        }
    }
    c.set(5, 4, hex(0x7a869a));
    c
}

/// Shadow wisp - the enemy that haunts the campaign. 4 animation frames.
pub fn wisp(frame: usize) -> Canvas {
    let mut c = Canvas::new(20, 24);
    let pal = [hex(0x120a1e), hex(0x22143a), hex(0x3a2560), hex(0x5a3d8a)];
    let ph = frame as f32 * std::f32::consts::FRAC_PI_2;
    for y in 0..24i32 {
        for x in 0..20i32 {
            let fy = y as f32 + 0.5;
            let fx = x as f32 + 0.5;
            // head: ellipse; tail: tapering wavy flame
            let head = ((fx - 10.0) / 7.0).powi(2) + ((fy - 9.0) / 6.5).powi(2) <= 1.0;
            let t = ((fy - 9.0) / 13.0).clamp(0.0, 1.0);
            let wob = (fy * 0.7 + ph).sin() * 2.2 * t;
            let half = 7.0 * (1.0 - t).powf(0.8);
            let tail = fy > 9.0 && fy < 23.0 && (fx - 10.0 - wob).abs() < half;
            if head || tail {
                let l = -((fx - 10.0) * 0.45 + (fy - 9.0) * 0.5) / 8.0;
                let n = hash_f(x, y, 5 + frame as u32) - 0.5;
                let idx = ((l * 0.5 + 0.5 + n * 0.35) * 3.99).floor().clamp(0.0, 3.0) as usize;
                c.set(x, y, pal[idx]);
            }
        }
    }
    // glowing eyes
    for (ex, ey) in [(7, 8), (12, 8)] {
        c.set_glow(ex, ey, hex(0xfff0a0));
        c.set_glow(ex, ey + 1, hex(0xffc040));
        c.set_glow(ex + 1, ey + 1, hex(0xffc040));
    }
    c.outline();
    c
}

/// The final boss: a hooded devourer with an eclipse for a heart. 4 frames.
pub fn boss(frame: usize) -> Canvas {
    let (w, h) = (72usize, 88usize);
    let mut c = Canvas::new(w, h);
    let pal = [hex(0x0b0713), hex(0x150d22), hex(0x211633), hex(0x2f2148), hex(0x45306a)];
    let ph = frame as f32 * std::f32::consts::FRAC_PI_2;
    let cx = 36.0;
    let paint = |c: &mut Canvas, x: i32, y: i32, lx: f32, seed: u32| {
        let n = hash_f(x, y, seed) - 0.5;
        let idx = ((lx + n * 0.3) * 4.99).floor().clamp(0.0, 4.0) as usize;
        c.set(x, y, pal[idx]);
    };
    // cloak
    for y in 18..h as i32 {
        let fy = y as f32 + 0.5;
        let half = 9.0 + (fy - 18.0) * 0.36;
        for x in 0..w as i32 {
            let fx = x as f32 + 0.5;
            let bottom = 80.0 + 4.0 * (fx * 0.55 + ph).sin() + 2.0 * (fx * 1.3 - ph * 2.0).sin();
            if (fx - cx).abs() < half && fy < bottom {
                let lx = 0.5 - (fx - cx) / half * 0.45 - (fy - 18.0) / 70.0 * 0.3;
                paint(&mut c, x, y, lx, 11);
            }
        }
    }
    // reaching arms / claws
    for side in [-1.0f32, 1.0] {
        let lift = (ph + if side < 0.0 { 0.0 } else { 1.5 }).sin() * 3.0;
        for k in 0..26 {
            let t = k as f32 / 25.0;
            let x = cx + side * (12.0 + t * 20.0);
            let y = 40.0 - t * 10.0 + t * t * 14.0 + lift * t;
            let th = (4.0 * (1.0 - t) + 1.0) as i32;
            for o in -th..=th {
                paint(&mut c, x as i32, y as i32 + o, 0.55 - t * 0.3, 13);
            }
        }
        // three talons
        let tx = cx + side * 32.0;
        let ty = 44.0 + lift;
        for f in 0..3 {
            for k in 0..5 {
                c.set((tx + side * k as f32) as i32, (ty + f as f32 * 2.0 + k as f32 * 0.6) as i32, pal[4]);
            }
        }
    }
    // hood
    for y in 4..34i32 {
        for x in 18..54i32 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - 20.0);
            if (dx / 13.0).powi(2) + (dy / 14.0).powi(2) <= 1.0 {
                paint(&mut c, x, y, 0.55 - dx / 26.0 - dy / 40.0, 17);
            }
        }
    }
    // horns
    for side in [-1.0f32, 1.0] {
        for k in 0..18 {
            let t = k as f32 / 17.0;
            let x = cx + side * (8.0 + t * 12.0 + t * t * 4.0);
            let y = 10.0 - t * 10.0 + t * t * 2.0;
            let th = ((1.0 - t) * 2.5) as i32;
            for o in 0..=th {
                c.set(x as i32, y as i32 + o, if o == 0 { hex(0x6a4aa0) } else { pal[2] });
            }
        }
    }
    // face void + eyes
    for y in 14..30i32 {
        for x in 26..47i32 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - 22.0);
            if (dx / 8.5).powi(2) + (dy / 7.5).powi(2) <= 1.0 {
                c.set(x, y, hex(0x030207));
            }
        }
    }
    let blink = frame == 3;
    for ex in [31, 39] {
        if !blink {
            c.set_glow(ex, 21, hex(0xfff6c0));
            c.set_glow(ex + 1, 21, hex(0xffe070));
            c.set_glow(ex, 22, hex(0xffb030));
            c.set_glow(ex + 1, 22, hex(0xff8020));
        } else {
            c.set_glow(ex, 22, hex(0xffb030));
            c.set_glow(ex + 1, 22, hex(0xffb030));
        }
    }
    // the eclipse heart: black disc wrapped in a burning corona
    let (hx, hy) = (cx, 50.0);
    let pulse = 1.0 + (ph).sin() * 0.6;
    for y in 38..62i32 {
        for x in 24..48i32 {
            let d = ((x as f32 + 0.5 - hx).powi(2) + (y as f32 + 0.5 - hy).powi(2)).sqrt();
            if d < 5.0 {
                c.set(x, y, hex(0x020104));
            } else if d < 7.0 + pulse {
                let a = (y as f32 - hy).atan2(x as f32 - hx);
                let flick = hash_u32((a * 9.0) as i32, frame as i32, 3) % 3 == 0;
                c.set_glow(x, y, if d < 6.0 { hex(0xfff0d0) } else if flick { hex(0xffa040) } else { hex(0xd070ff) });
            }
        }
    }
    c.outline();
    c
}

pub fn brazier(lit: bool) -> Canvas {
    let mut c = Canvas::new(22, 26);
    let stone = [hex(0x5a5866), hex(0x6e6c7a), hex(0x84828e)];
    for y in 12..22i32 {
        for x in 8..14i32 {
            c.set(x, y, stone[if x < 10 { 2 } else if x > 11 { 0 } else { 1 }]);
        }
    }
    for y in 21..25i32 {
        for x in 4..18i32 {
            c.set(x, y, if y == 21 { stone[2] } else { stone[(x as usize / 3) % 2] });
        }
    }
    // bowl
    for y in 6..12i32 {
        let inset = (y - 6) / 2;
        for x in (2 + inset)..(20 - inset) {
            c.set(x, y, if y == 6 { hex(0xc8a860) } else if x < 8 { hex(0x4a4250) } else { hex(0x332c3a) });
        }
    }
    if lit {
        for x in 4..18i32 {
            for y in 3..6i32 {
                if hash_u32(x, y, 77) % 4 != 0 || y == 5 {
                    c.set_glow(x, y, if y == 5 { hex(0xff7a20) } else { hex(0xffc050) });
                }
            }
        }
    } else {
        for x in 4..18i32 {
            c.set(x, 5, if x % 3 == 0 { hex(0x8a8a90) } else { hex(0x5a5a60) });
        }
    }
    c.outline();
    c
}

pub fn thorns(seed: u32) -> Canvas {
    let mut c = Canvas::new(30, 24);
    let pal = [hex(0x2a1630), hex(0x3c1f44), hex(0x56305e)];
    for v in 0..5 {
        let amp = 3.0 + (hash_u32(v, 0, seed) % 4) as f32;
        let base = 22.0 - (hash_u32(v, 1, seed) % 6) as f32;
        let freq = 0.25 + (hash_u32(v, 2, seed) % 10) as f32 * 0.02;
        let ph = (hash_u32(v, 3, seed) % 100) as f32 * 0.1;
        for x in 0..30 {
            let fx = x as f32;
            let y = base - (fx * freq + ph).sin().abs() * amp * 2.2 - (fx - 15.0).abs().max(0.0) * -0.0 - (15.0 - (fx - 15.0).abs()) * 0.45;
            let col = pal[(v as usize) % 3];
            c.set(x, y as i32, col);
            c.set(x, y as i32 + 1, shade(col, 0.8));
            if hash_u32(x, v, seed) % 5 == 0 {
                c.set(x, y as i32 - 1, hex(0x9a7aa8));
            }
        }
    }
    c.outline();
    c
}

pub fn cactus(seed: u32) -> Canvas {
    let mut c = Canvas::new(18, 30);
    let pal = [hex(0x2f6b3a), hex(0x3d8a48), hex(0x52a85a)];
    let stalk = |c: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32| {
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((x - x0) * 3 / (x1 - x0)) as usize;
                let mut col = pal[2 - i.min(2)];
                if (x - x0) % 2 == 1 && y % 4 == 0 {
                    col = hex(0xe8e4c0);
                }
                c.set(x, y, col);
            }
        }
    };
    stalk(&mut c, 7, 3, 12, 29);
    let la = 10 + (hash_u32(0, 0, seed) % 6) as i32;
    stalk(&mut c, 2, la, 7, la + 3);
    stalk(&mut c, 2, la - 7, 5, la + 1);
    let ra = 13 + (hash_u32(1, 0, seed) % 6) as i32;
    stalk(&mut c, 12, ra, 16, ra + 3);
    stalk(&mut c, 13, ra - 6, 16, ra + 1);
    if seed % 2 == 0 {
        c.set(9, 2, hex(0xf06a9a));
        c.set(10, 2, hex(0xf8a0c0));
    }
    c.outline();
    c
}

pub fn palm(seed: u32) -> Canvas {
    let mut c = Canvas::new(44, 56);
    // curved trunk
    for k in 0..40 {
        let t = k as f32 / 39.0;
        let x = 20.0 + t * t * 6.0 * if seed % 2 == 0 { 1.0 } else { -1.0 };
        let y = 54.0 - t * 38.0;
        let band = (k / 3) % 2 == 0;
        for o in -1..=1 {
            let col = if band { hex(0x8a6236) } else { hex(0x6e4a28) };
            c.set(x as i32 + o, y as i32, if o == 1 { shade(col, 0.8) } else { col });
        }
    }
    let top_x = 20.0 + 6.0 * if seed % 2 == 0 { 1.0 } else { -1.0 };
    let pal = [hex(0x2a6a2a), hex(0x3a8a34), hex(0x5aaa44)];
    for f in 0..7 {
        let a = -std::f32::consts::PI + f as f32 / 6.0 * std::f32::consts::PI;
        let len = 15.0 + (hash_u32(f, 0, seed) % 5) as f32;
        for k in 0..len as i32 {
            let t = k as f32 / len;
            let x = top_x + a.cos() * k as f32;
            let y = 16.0 + a.sin() * k as f32 * 0.55 + t * t * 9.0;
            let th = ((1.0 - t) * 2.0) as i32 + 1;
            for o in 0..th {
                c.set(x as i32, y as i32 + o, pal[(o as usize).min(2)]);
            }
            if k % 2 == 0 {
                c.set(x as i32, y as i32 + th, shade(pal[0], 0.85));
            }
        }
    }
    for (dx, dy) in [(-1, 0), (1, 1), (0, 2)] {
        c.set(top_x as i32 + dx, 17 + dy, hex(0x5a3a1e));
    }
    c.outline();
    c
}

pub fn dry_bush(seed: u32) -> Canvas {
    let mut c = Canvas::new(20, 14);
    for b in 0..9 {
        let a = -2.6 + b as f32 * 0.25 + hash_f(b, 0, seed) * 0.2;
        for k in 0..9 {
            let x = 10.0 + a.cos() * k as f32 * 1.1;
            let y = 12.0 + a.sin() * k as f32 * 0.9;
            c.set(x as i32, y as i32, if k > 5 { hex(0xb09048) } else { hex(0x7a5a30) });
        }
    }
    c.outline();
    c
}

pub fn glowshroom(seed: u32) -> Canvas {
    let mut c = Canvas::new(14, 14);
    let cap = if seed % 2 == 0 { (hex(0x9af0ff), hex(0x3aa8e8)) } else { (hex(0xe0b0ff), hex(0x8a4ae0)) };
    c.rect(6, 7, 2, 5, hex(0xd8e4e8));
    for y in 2..7i32 {
        for x in 2..12i32 {
            let (dx, dy) = (x as f32 + 0.5 - 7.0, y as f32 + 0.5 - 7.0);
            if (dx / 5.0).powi(2) + (dy / 4.5).powi(2) <= 1.0 {
                c.set_glow(x, y, mixc(cap.0, cap.1, (dy + 4.5) / 6.0));
            }
        }
    }
    c.set(4, 4, hex(0xffffff));
    c.set(9, 3, hex(0xffffff));
    // little one
    c.rect(11, 10, 1, 2, hex(0xd8e4e8));
    c.set_glow(10, 9, cap.1);
    c.set_glow(11, 9, cap.0);
    c.set_glow(12, 9, cap.1);
    c.outline();
    c
}

/// Seed of light - the key item of the forest.
pub fn seed() -> Canvas {
    let mut c = Canvas::new(14, 18);
    glow_disc(&mut c, 7.0, 11.0, 4.6, hex(0xfffbe0), hex(0xffb030));
    for (x, y) in [(7, 6), (7, 5), (6, 4), (5, 3), (4, 3), (8, 5), (9, 4), (10, 4)] {
        c.set(x, y, hex(0x58b040));
    }
    c.set(3, 2, hex(0x7cd050));
    c.set(11, 3, hex(0x7cd050));
    c.outline();
    c
}

/// Ember crystal - the optional collectible ("Brasa").
pub fn ember() -> Canvas {
    let mut c = Canvas::new(12, 16);
    for y in 1..15i32 {
        let t = y as f32 / 14.0;
        let half = if t < 0.55 { t / 0.55 * 4.5 } else { (1.0 - t) / 0.45 * 4.5 };
        for x in 0..12i32 {
            let dx = (x as f32 + 0.5 - 6.0).abs();
            if dx <= half {
                let col = if dx < half * 0.35 { hex(0xfff2c0) } else if x < 6 { hex(0xffb040) } else { hex(0xff6a20) };
                c.set_glow(x, y, col);
            }
        }
    }
    c.outline();
    c
}

pub fn signpost() -> Canvas {
    let mut c = Canvas::new(18, 22);
    c.rect(8, 9, 2, 12, hex(0x5d3b22));
    c.rect(2, 2, 14, 8, hex(0xa8743f));
    c.rect(2, 2, 14, 1, hex(0xc8935a));
    c.rect(2, 9, 14, 1, hex(0x7a5230));
    for (y, w) in [(4, 9), (6, 7)] {
        c.rect(4, y, w, 1, hex(0x4a2f18));
    }
    c.outline();
    c
}

/// Broken stone pillar chunk used as decoration in the ruins.
pub fn rubble(seed: u32, dark: bool) -> Canvas {
    let mut c = Canvas::new(20, 12);
    let pal = if dark { [hex(0x2c2836), hex(0x3f394e), hex(0x57506a)] } else { [hex(0xb08048), hex(0xcf9a58), hex(0xe8bd7c)] };
    for k in 0..4 {
        let (cx, cy, r) = (4.0 + k as f32 * 4.0 + hash_f(k, 0, seed) * 2.0, 8.0 + hash_f(k, 1, seed) * 2.0, 2.0 + hash_f(k, 2, seed) * 1.8);
        for y in 0..12i32 {
            for x in 0..20i32 {
                let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                if dx.abs() + dy.abs() * 1.2 <= r {
                    let l = (-dx - dy) / r * 0.5 + 0.5;
                    c.set(x, y, pal[(l * 2.99).clamp(0.0, 2.0) as usize]);
                }
            }
        }
    }
    c.outline();
    c
}
