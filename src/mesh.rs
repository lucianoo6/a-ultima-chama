//! CPU-side geometry building. Everything in the world is built from unit-sized
//! textured quads so every face shows exactly one 32x32 tile of the pixel-art atlas.

use crate::texture::{ATLAS_COLS, ATLAS_ROWS, TILE};
use bytemuck::{Pod, Zeroable};
use glam::Vec3;

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    /// rgb = colour multiplier (AO / variation), w = emissive amount (windows)
    pub tint: [f32; 4],
}

#[derive(Default)]
pub struct MeshBuilder {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

/// UV rectangle (u0, v0, u1, v1) of an atlas tile, inset slightly to avoid bleeding.
pub fn tile_uv(tile: usize) -> [f32; 4] {
    let col = (tile % ATLAS_COLS) as f32;
    let row = (tile / ATLAS_COLS) as f32;
    let aw = (ATLAS_COLS * TILE) as f32;
    let ah = (ATLAS_ROWS * TILE) as f32;
    let e = 0.02;
    [
        (col * TILE as f32 + e) / aw,
        (row * TILE as f32 + e) / ah,
        ((col + 1.0) * TILE as f32 - e) / aw,
        ((row + 1.0) * TILE as f32 - e) / ah,
    ]
}

impl MeshBuilder {
    pub fn append(&mut self, other: &MeshBuilder) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices.extend(other.indices.iter().map(|i| i + base));
    }

    /// Add a quad. `p` is ordered bottom-left, bottom-right, top-right, top-left
    /// (as seen from outside). `rot` rotates the texture in 90 degree steps.
    pub fn quad(&mut self, p: [Vec3; 4], n: Vec3, tile: usize, tint: [[f32; 4]; 4], rot: usize) {
        let r = tile_uv(tile);
        let uvs = [[r[0], r[3]], [r[2], r[3]], [r[2], r[1]], [r[0], r[1]]];
        let base = self.vertices.len() as u32;
        for i in 0..4 {
            self.vertices.push(Vertex {
                pos: p[i].to_array(),
                normal: n.to_array(),
                uv: uvs[(i + rot) % 4],
                tint: tint[i],
            });
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// A rectangular patch (`u` and `v` are the *total* edge vectors) split into
    /// nu x nv cells, each mapped to one full tile chosen by `f(i, j) -> (tile, glow)`.
    #[allow(clippy::too_many_arguments)]
    pub fn grid<F: Fn(usize, usize) -> (usize, f32)>(
        &mut self,
        origin: Vec3,
        u: Vec3,
        v: Vec3,
        nu: usize,
        nv: usize,
        normal: Vec3,
        tint: f32,
        gradient: bool,
        f: F,
    ) {
        let du = u / nu as f32;
        let dv = v / nv as f32;
        for j in 0..nv {
            for i in 0..nu {
                let o = origin + du * i as f32 + dv * j as f32;
                let (tile, glow) = f(i, j);
                let (b, t) = if gradient { (0.80, 1.0) } else { (1.0, 1.0) };
                self.quad(
                    [o, o + du, o + du + dv, o + dv],
                    normal,
                    tile,
                    [
                        [tint * b, tint * b, tint * b, glow],
                        [tint * b, tint * b, tint * b, glow],
                        [tint * t, tint * t, tint * t, glow],
                        [tint * t, tint * t, tint * t, glow],
                    ],
                    0,
                );
            }
        }
    }

    /// Axis aligned box (no bottom face). Cells are ~1 unit so tiles keep their pixel density.
    pub fn cuboid(&mut self, min: Vec3, size: Vec3, top: usize, side: usize, tint: f32) {
        let max = min + size;
        let nx = (size.x.ceil() as usize).max(1);
        let ny = (size.y.ceil() as usize).max(1);
        let nz = (size.z.ceil() as usize).max(1);
        let s = move |_: usize, _: usize| (side, 0.0);
        // +Z
        self.grid(Vec3::new(min.x, min.y, max.z), Vec3::X * size.x, Vec3::Y * size.y, nx, ny, Vec3::Z, tint, true, s);
        // -Z
        self.grid(Vec3::new(max.x, min.y, min.z), -Vec3::X * size.x, Vec3::Y * size.y, nx, ny, -Vec3::Z, tint, true, s);
        // +X
        self.grid(Vec3::new(max.x, min.y, max.z), -Vec3::Z * size.z, Vec3::Y * size.y, nz, ny, Vec3::X, tint, true, s);
        // -X
        self.grid(Vec3::new(min.x, min.y, min.z), Vec3::Z * size.z, Vec3::Y * size.y, nz, ny, -Vec3::X, tint, true, s);
        // top
        self.grid(Vec3::new(min.x, max.y, max.z), Vec3::X * size.x, -Vec3::Z * size.z, nx, nz, Vec3::Y, tint, false, move |_, _| (top, 0.0));
    }

    /// Cuboid whose side faces carry an emissive amount (see `fs_terrain`).
    pub fn cuboid_glow(&mut self, min: Vec3, size: Vec3, top: usize, side: usize, glow: f32) {
        let max = min + size;
        let nx = (size.x.ceil() as usize).max(1);
        let ny = (size.y.ceil() as usize).max(1);
        let nz = (size.z.ceil() as usize).max(1);
        let s = move |_: usize, _: usize| (side, glow);
        self.grid(Vec3::new(min.x, min.y, max.z), Vec3::X * size.x, Vec3::Y * size.y, nx, ny, Vec3::Z, 1.0, true, s);
        self.grid(Vec3::new(max.x, min.y, min.z), -Vec3::X * size.x, Vec3::Y * size.y, nx, ny, -Vec3::Z, 1.0, true, s);
        self.grid(Vec3::new(max.x, min.y, max.z), -Vec3::Z * size.z, Vec3::Y * size.y, nz, ny, Vec3::X, 1.0, true, s);
        self.grid(Vec3::new(min.x, min.y, min.z), Vec3::Z * size.z, Vec3::Y * size.y, nz, ny, -Vec3::X, 1.0, true, s);
        self.grid(Vec3::new(min.x, max.y, max.z), Vec3::X * size.x, -Vec3::Z * size.z, nx, nz, Vec3::Y, 1.0, false, move |_, _| (top, glow));
    }

    /// A parallelogram patch with a computed normal that is flipped to face `hint`.
    pub fn slope(&mut self, origin: Vec3, u: Vec3, v: Vec3, tile: usize, hint: Vec3, tint: f32) {
        let nu = (u.length().ceil() as usize).max(1);
        let nv = (v.length().ceil() as usize).max(1);
        let mut n = u.cross(v).normalize();
        if n.dot(hint) < 0.0 {
            n = -n;
        }
        self.grid(origin, u, v, nu, nv, n, tint, false, move |_, _| (tile, 0.0));
    }

    /// Gable roof over a footprint [x0,x1] x [z0,z1].
    #[allow(clippy::too_many_arguments)]
    pub fn gable_roof(
        &mut self,
        (x0, z0, x1, z1): (f32, f32, f32, f32),
        base_y: f32,
        rise: f32,
        over: f32,
        ridge_along_x: bool,
        roof_tile: usize,
        gable_tile: usize,
    ) {
        // Work in (a = along ridge, b = across ridge) space.
        let (a0, a1, b0, b1) = if ridge_along_x { (x0, x1, z0, z1) } else { (z0, z1, x0, x1) };
        let m = |a: f32, y: f32, b: f32| if ridge_along_x { Vec3::new(a, y, b) } else { Vec3::new(b, y, a) };
        let hint = |up: f32, side: f32| if ridge_along_x { Vec3::new(0.0, up, side) } else { Vec3::new(side, up, 0.0) };
        let ov = 0.3;
        let (aa, ab) = (a0 - ov, a1 + ov);
        let bc = (b0 + b1) * 0.5;
        let half = (b1 - b0) * 0.5;
        let slope = rise / half;
        let eave = base_y - slope * over;
        let ridge = base_y + rise;
        let (bl, bh) = (b0 - over, b1 + over);
        // low-b slope
        self.slope(m(aa, eave, bl), m(ab - aa, 0.0, 0.0) , m(0.0, ridge - eave, bc - bl), roof_tile, hint(1.0, -1.0), 1.0);
        // high-b slope
        self.slope(m(aa, eave, bh), m(ab - aa, 0.0, 0.0), m(0.0, ridge - eave, bc - bh), roof_tile, hint(1.0, 1.0), 1.0);
        // gable end triangles
        for (a, sign) in [(a0, -1.0f32), (a1, 1.0f32)] {
            let n = if ridge_along_x { Vec3::new(sign, 0.0, 0.0) } else { Vec3::new(0.0, 0.0, sign) };
            let p = [m(a, base_y, b0), m(a, base_y, b1), m(a, ridge, bc), m(a, ridge, bc)];
            let t = [[0.92, 0.92, 0.92, 0.0]; 4];
            self.quad(p, n, gable_tile, t, 0);
        }
    }

    /// Stepped (ziggurat) pyramid roof, matches the voxel style of the world.
    pub fn stepped_roof(&mut self, (x0, z0, x1, z1): (f32, f32, f32, f32), base_y: f32, tile: usize) {
        let (mut ax, mut az, mut bx, mut bz) = (x0 - 0.5, z0 - 0.5, x1 + 0.5, z1 + 0.5);
        let mut y = base_y;
        let h = 0.9;
        while bx - ax > 0.4 && bz - az > 0.4 {
            self.cuboid(Vec3::new(ax, y, az), Vec3::new(bx - ax, h, bz - az), tile, tile, 1.0);
            ax += 0.5;
            az += 0.5;
            bx -= 0.5;
            bz -= 0.5;
            y += h;
        }
    }
}
