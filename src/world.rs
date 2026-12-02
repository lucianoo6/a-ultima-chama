//! The world is a heightfield of 1x1 blocks (like a diorama) plus hand-placed
//! structures. This module owns the data, collision queries and terrain/water meshing.

use crate::mesh::MeshBuilder;
use crate::texture::tiles::*;
use crate::util::hash_u32;
use glam::Vec3;

pub const WATER_LEVEL: f32 = 1.75;

#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surface {
    Grass,
    Flowers,
    Sand,
    Path,
    Cobble,
    Stone,
    Plank,
    Dirt,
    SandFloor,
    DarkFloor,
    Rune,
    Plate,
    Forest,
}

fn top_tile(s: Surface) -> usize {
    match s {
        Surface::Grass => GRASS_TOP,
        Surface::Flowers => FLOWER_GRASS,
        Surface::Sand => SAND,
        Surface::Path => PATH,
        Surface::Cobble => COBBLE,
        Surface::Stone => STONE,
        Surface::Plank => PLANK,
        Surface::Dirt => DIRT,
        Surface::SandFloor => SAND_FLOOR,
        Surface::DarkFloor => DARK_FLOOR,
        Surface::Rune => RUNE,
        Surface::Plate => PLATE,
        Surface::Forest => FOREST_FLOOR,
    }
}

fn side_tile_top(s: Surface) -> usize {
    match s {
        Surface::Grass | Surface::Flowers => GRASS_SIDE,
        Surface::Sand => SAND,
        Surface::Path | Surface::Dirt => DIRT,
        Surface::Cobble => STONE_BRICK,
        Surface::Stone => STONE,
        Surface::Plank => LOG,
        Surface::SandFloor | Surface::Plate => SANDSTONE,
        Surface::DarkFloor | Surface::Rune => DARK_STONE,
        Surface::Forest => GRASS_SIDE,
    }
}

pub struct World {
    pub w: usize,
    pub d: usize,
    pub height: Vec<i32>,
    pub surface: Vec<Surface>,
    /// Axis aligned collision rectangles: [min_x, min_z, max_x, max_z]
    pub blockers: Vec<[f32; 4]>,
    /// Hand-built structures (houses, towers...) appended to the terrain mesh.
    pub structures: MeshBuilder,
    /// Cells that cannot be walked on (dense forest, deep ruins...).
    pub solid: Vec<bool>,
    /// Blockers that change at runtime (pushable blocks, gates); rebuilt by the game.
    pub dyn_blockers: Vec<[f32; 4]>,
    /// Tile used for tall cliff faces and for 1-high earth steps.
    pub cliff_tile: usize,
    pub step_tile: usize,
}

impl World {
    pub fn new(w: usize, d: usize) -> Self {
        Self {
            w,
            d,
            height: vec![2; w * d],
            surface: vec![Surface::Grass; w * d],
            blockers: Vec::new(),
            structures: MeshBuilder::default(),
            solid: vec![false; w * d],
            dyn_blockers: Vec::new(),
            cliff_tile: STONE,
            step_tile: DIRT,
        }
    }

    pub fn idx(&self, x: usize, z: usize) -> usize {
        z * self.w + x
    }

    pub fn in_bounds(&self, x: i32, z: i32) -> bool {
        x >= 0 && z >= 0 && (x as usize) < self.w && (z as usize) < self.d
    }

    pub fn h(&self, x: i32, z: i32) -> Option<i32> {
        self.in_bounds(x, z).then(|| self.height[self.idx(x as usize, z as usize)])
    }

    pub fn surf(&self, x: i32, z: i32) -> Option<Surface> {
        self.in_bounds(x, z).then(|| self.surface[self.idx(x as usize, z as usize)])
    }

    pub fn set(&mut self, x: usize, z: usize, h: i32, s: Surface) {
        let i = self.idx(x, z);
        self.height[i] = h;
        self.surface[i] = s;
    }

    pub fn height_at(&self, x: f32, z: f32) -> f32 {
        self.h(x.floor() as i32, z.floor() as i32).unwrap_or(0) as f32
    }

    fn blocked_by_object(&self, x: f32, z: f32, r: f32) -> bool {
        self.blockers
            .iter()
            .chain(self.dyn_blockers.iter())
            .any(|b| x > b[0] - r && x < b[2] + r && z > b[1] - r && z < b[3] + r)
    }

    /// Can a circle of radius `r` stand at (x, z) when coming from height `from_h`?
    pub fn can_stand(&self, x: f32, z: f32, from_h: f32, r: f32) -> bool {
        for (ox, oz) in [(-r, -r), (r, -r), (-r, r), (r, r)] {
            match self.h((x + ox).floor() as i32, (z + oz).floor() as i32) {
                Some(h) => {
                    let (cx, cz) = ((x + ox).floor() as usize, (z + oz).floor() as usize);
                    if h < 2 || (h as f32 - from_h).abs() > 1.01 || self.solid[self.idx(cx, cz)] {
                        return false;
                    }
                }
                None => return false,
            }
        }
        !self.blocked_by_object(x, z, r * 0.8)
    }

    /// Closest spot (searching outward from `p`) where the player can stand on open
    /// ground - used to place respawn points next to lamps without getting stuck.
    pub fn free_spot_near(&self, p: Vec3) -> Vec3 {
        let ok = |x: f32, z: f32| {
            let (ix, iz) = (x.floor() as i32, z.floor() as i32);
            self.in_bounds(ix, iz) && !self.solid[self.idx(ix as usize, iz as usize)] && self.can_stand(x, z, self.height_at(x, z), 0.35)
        };
        for ring in 0..24 {
            let r = 0.7 + ring as f32 * 0.25;
            for k in 0..16 {
                // prefer the side facing the camera (+z) first
                let a = std::f32::consts::FRAC_PI_2 + (k as f32 / 16.0) * std::f32::consts::TAU;
                let (x, z) = (p.x + a.cos() * r, p.z + a.sin() * r);
                if ok(x, z) {
                    return Vec3::new(x, self.height_at(x, z), z);
                }
            }
        }
        p
    }

    // ------------------------------------------------------------------ meshing

    pub fn terrain_mesh(&self) -> MeshBuilder {
        let mut mb = MeshBuilder::default();
        let hf = |x: i32, z: i32| self.h(x, z);
        for z in 0..self.d as i32 {
            for x in 0..self.w as i32 {
                let h = hf(x, z).unwrap();
                let s = self.surf(x, z).unwrap();
                let hv = h as f32;
                let rnd = hash_u32(x, z, 77);
                let jitter = 1.0 + ((rnd & 255) as f32 / 255.0 - 0.5) * 0.10;

                // Per-corner ambient occlusion from taller neighbours.
                let ao = |cx: i32, cz: i32| -> f32 {
                    let dx = if cx == 0 { -1 } else { 1 };
                    let dz = if cz == 0 { -1 } else { 1 };
                    let mut c = 0;
                    for (nx, nz) in [(x + dx, z), (x, z + dz), (x + dx, z + dz)] {
                        if let Some(nh) = hf(nx, nz) {
                            if nh > h {
                                c += 1;
                            }
                        }
                    }
                    1.0 - 0.13 * c as f32
                };
                let (xf, zf) = (x as f32, z as f32);
                let p = [
                    Vec3::new(xf, hv, zf),
                    Vec3::new(xf + 1.0, hv, zf),
                    Vec3::new(xf + 1.0, hv, zf + 1.0),
                    Vec3::new(xf, hv, zf + 1.0),
                ];
                let a = [ao(0, 0), ao(1, 0), ao(1, 1), ao(0, 1)];
                let glow = if s == Surface::Rune { 1.9 } else { 0.0 };
                let tint = a.map(|v| [v * jitter, v * jitter, v * jitter, glow]);
                let rot = match s {
                    Surface::Plank | Surface::Cobble => ((rnd >> 9) as usize % 2) * 2 * (s == Surface::Cobble) as usize,
                    Surface::Plate | Surface::Rune => 0,
                    _ => (rnd >> 9) as usize % 4,
                };
                mb.quad(p, Vec3::Y, top_tile(s), tint, rot);

                // Side walls, one unit-high quad per block so the tile keeps its pixel density.
                let dirs: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                for (dx, dz) in dirs {
                    let nh = hf(x + dx, z + dz).unwrap_or(-4);
                    if nh >= h {
                        continue;
                    }
                    for lvl in nh..h {
                        let y0 = lvl as f32;
                        let tile = if lvl == h - 1 {
                            side_tile_top(s)
                        } else if h - nh >= 2 || nh == -4 {
                            self.cliff_tile
                        } else {
                            self.step_tile
                        };
                        let (q, n) = match (dx, dz) {
                            (1, 0) => ([Vec3::new(xf + 1.0, y0, zf + 1.0), Vec3::new(xf + 1.0, y0, zf), Vec3::new(xf + 1.0, y0 + 1.0, zf), Vec3::new(xf + 1.0, y0 + 1.0, zf + 1.0)], Vec3::X),
                            (-1, 0) => ([Vec3::new(xf, y0, zf), Vec3::new(xf, y0, zf + 1.0), Vec3::new(xf, y0 + 1.0, zf + 1.0), Vec3::new(xf, y0 + 1.0, zf)], -Vec3::X),
                            (0, 1) => ([Vec3::new(xf, y0, zf + 1.0), Vec3::new(xf + 1.0, y0, zf + 1.0), Vec3::new(xf + 1.0, y0 + 1.0, zf + 1.0), Vec3::new(xf, y0 + 1.0, zf + 1.0)], Vec3::Z),
                            _ => ([Vec3::new(xf + 1.0, y0, zf), Vec3::new(xf, y0, zf), Vec3::new(xf, y0 + 1.0, zf), Vec3::new(xf + 1.0, y0 + 1.0, zf)], -Vec3::Z),
                        };
                        let side_shade = 0.86 + 0.0 * (dx + dz) as f32;
                        let (lo, hi) = (side_shade * 0.78 * jitter, side_shade * jitter);
                        mb.quad(q, n, tile, [[lo, lo, lo, 0.0], [lo, lo, lo, 0.0], [hi, hi, hi, 0.0], [hi, hi, hi, 0.0]], 0);
                    }
                }
            }
        }
        mb.append(&self.structures);
        mb
    }

    /// Water surface: per-vertex depth (stored in tint.x) drives colour, opacity and shore foam.
    pub fn water_mesh(&self) -> MeshBuilder {
        let mut mb = MeshBuilder::default();
        let (w, d) = (self.w as i32, self.d as i32);
        // depth at grid vertices = average over the 4 surrounding cells
        let vdepth = |vx: i32, vz: i32| -> f32 {
            let mut s = 0.0;
            for (cx, cz) in [(vx - 1, vz - 1), (vx, vz - 1), (vx - 1, vz), (vx, vz)] {
                let h = self.h(cx, cz).unwrap_or(0) as f32;
                s += (WATER_LEVEL - h).max(0.0);
            }
            s / 4.0
        };
        let mut push = |p: [Vec3; 4], depth: [f32; 4]| {
            let base = mb.vertices.len() as u32;
            for i in 0..4 {
                mb.vertices.push(crate::mesh::Vertex {
                    pos: p[i].to_array(),
                    normal: [0.0, 1.0, 0.0],
                    uv: [p[i].x, p[i].z],
                    tint: [depth[i], 0.0, 0.0, 0.0],
                });
            }
            mb.indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        };
        let y = WATER_LEVEL;
        for z in 0..d {
            for x in 0..w {
                if self.h(x, z).unwrap() as f32 >= WATER_LEVEL {
                    continue;
                }
                let (xf, zf) = (x as f32, z as f32);
                push(
                    [Vec3::new(xf, y, zf), Vec3::new(xf + 1.0, y, zf), Vec3::new(xf + 1.0, y, zf + 1.0), Vec3::new(xf, y, zf + 1.0)],
                    [vdepth(x, z), vdepth(x + 1, z), vdepth(x + 1, z + 1), vdepth(x, z + 1)],
                );
            }
        }
        // Endless sea around the island: two rings, depth fading to "open ocean".
        let edge = 1.75;
        let rings = [(0.0f32, 8.0f32, edge, 3.2f32), (8.0, 600.0, 3.2, 3.2)];
        for (r0, r1, d0, d1) in rings {
            let (x0, z0, x1, z1) = (-r0, -r0, w as f32 + r0, d as f32 + r0);
            let (ox0, oz0, ox1, oz1) = (-r1, -r1, w as f32 + r1, d as f32 + r1);
            let v = |x: f32, z: f32, depth: f32| (Vec3::new(x, y, z), depth);
            let quads = [
                // north, south, west, east strips
                [v(ox0, oz0, d1), v(ox1, oz0, d1), v(x1, z0, d0), v(x0, z0, d0)],
                [v(x0, z1, d0), v(x1, z1, d0), v(ox1, oz1, d1), v(ox0, oz1, d1)],
                [v(ox0, oz0, d1), v(x0, z0, d0), v(x0, z1, d0), v(ox0, oz1, d1)],
                [v(x1, z0, d0), v(ox1, oz0, d1), v(ox1, oz1, d1), v(x1, z1, d0)],
            ];
            for q in quads {
                push([q[0].0, q[1].0, q[2].0, q[3].0], [q[0].1, q[1].1, q[2].1, q[3].1]);
            }
        }
        mb
    }
}
