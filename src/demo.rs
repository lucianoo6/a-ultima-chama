//! The demo scene: a small HD-2D diorama town ("Sunshade Hollow") that exercises
//! every feature of the engine - terraced terrain, voxel buildings, pixel-art
//! billboards, animated water, day/night lighting, shadows, particles, DoF + bloom.

use crate::camera::Camera;
use crate::input::Input;
use crate::mesh::MeshBuilder;
use crate::particles::{Particle, ParticleSystem};
use crate::renderer::{FrameData, ParticleInstance, PointLight, PostSettings, SpriteInstance};
use crate::sky::{sky_state, SkyState};
use crate::texture::{tiles::*, SpriteSheet};
use crate::util::Rng;
use crate::world::{Surface, World};
use glam::Vec3;
use winit::keyboard::KeyCode;

const MAP: usize = 52;

pub struct Settings {
    pub dof: bool,
    pub bloom: bool,
    pub shadows: bool,
    pub vignette: bool,
    pub auto_time: bool,
    pub orbit: bool,
    pub fast_time: bool,
}

#[derive(PartialEq, Clone, Copy)]
enum Kind {
    Hero,
    Wanderer,
    Dancer,
}

struct Actor {
    style: &'static str,
    kind: Kind,
    pos: Vec3,
    home: Vec3,
    radius: f32,
    face: Vec3,
    anim: f32,
    moving: bool,
    target: Option<Vec3>,
    wait: f32,
}

impl Actor {
    fn new(style: &'static str, kind: Kind, x: f32, z: f32, radius: f32, y: f32) -> Self {
        Self { style, kind, pos: Vec3::new(x, y, z), home: Vec3::new(x, y, z), radius, face: Vec3::Z, anim: 0.0, moving: false, target: None, wait: 0.5 }
    }
}

struct Firefly {
    home: Vec3,
    phase: f32,
    speed: f32,
}

pub struct Demo {
    pub world: World,
    pub camera: Camera,
    pub settings: Settings,
    pub time_of_day: f32,
    pub elapsed: f32,
    sheet: SpriteSheet,
    hero: Actor,
    npcs: Vec<Actor>,
    static_sprites: Vec<SpriteInstance>,
    lamps: Vec<Vec3>,
    door_lights: Vec<Vec3>,
    chimneys: Vec<Vec3>,
    trees: Vec<Vec3>,
    campfire: Vec3,
    fireflies: Vec<Firefly>,
    particles: ParticleSystem,
    rng: Rng,
    out_sprites: Vec<SpriteInstance>,
    out_particles: Vec<ParticleInstance>,
    out_lights: Vec<PointLight>,
}

// ------------------------------------------------------------------ helpers

fn make_sprite(sheet: &SpriteSheet, name: &str, pos: Vec3, ppu: f32, flip: bool, tint: [f32; 3], emissive: f32, sway: f32) -> SpriteInstance {
    let r = sheet.get(name);
    SpriteInstance { pos: pos.to_array(), emissive, size: [r.w / ppu, r.h / ppu], flip: flip as u32 as f32, sway, uv: r.uv, tint: [tint[0], tint[1], tint[2], 1.0] }
}

fn house(mb: &mut MeshBuilder, base: f32, (x0, z0, sx, sz): (i32, i32, i32, i32), wall_h: i32, door_x: i32, roof: usize, ridge_x: bool) {
    let (xf, zf) = (x0 as f32, z0 as f32);
    let (x1, z1) = (xf + sx as f32, zf + sz as f32);
    let y = base;
    let door_i = (door_x - x0) as usize;
    let wh = wall_h as usize;
    // front (+Z) with door and windows
    mb.grid(Vec3::new(xf, y, z1), Vec3::X * sx as f32, Vec3::Y * wall_h as f32, sx as usize, wh, Vec3::Z, 1.0, true, |i, j| {
        if i == door_i {
            match j {
                0 => (DOOR_BOTTOM, 0.0),
                1 => (DOOR_TOP, 0.0),
                _ => (WALL, 0.0),
            }
        } else if j == 1 && (i as i32 - door_i as i32).abs() % 2 == 0 {
            (WINDOW, 1.0)
        } else {
            (WALL, 0.0)
        }
    });
    // back
    mb.grid(Vec3::new(x1, y, zf), -Vec3::X * sx as f32, Vec3::Y * wall_h as f32, sx as usize, wh, -Vec3::Z, 0.92, true, |i, j| if j == 1 && i % 2 == 1 { (WINDOW, 1.0) } else { (WALL, 0.0) });
    // sides
    let mid = (sz / 2) as usize;
    mb.grid(Vec3::new(x1, y, z1), -Vec3::Z * sz as f32, Vec3::Y * wall_h as f32, sz as usize, wh, Vec3::X, 0.88, true, |i, j| if j == 1 && i == mid { (WINDOW, 1.0) } else { (WALL, 0.0) });
    mb.grid(Vec3::new(xf, y, zf), Vec3::Z * sz as f32, Vec3::Y * wall_h as f32, sz as usize, wh, -Vec3::X, 0.88, true, |i, j| if j == 1 && i == mid { (WINDOW, 1.0) } else { (WALL, 0.0) });
    mb.gable_roof((xf, zf, x1, z1), y + wall_h as f32, 2.0, 0.5, ridge_x, roof, WALL);
}

fn tower(mb: &mut MeshBuilder, base: f32, (x0, z0, sx, sz): (i32, i32, i32, i32), wall_h: usize) {
    let (xf, zf) = (x0 as f32, z0 as f32);
    let (x1, z1) = (xf + sx as f32, zf + sz as f32);
    let win = |i: usize, j: usize| if j == wall_h - 2 && i == 1 { (WINDOW, 1.0) } else { (STONE_BRICK, 0.0) };
    let hh = wall_h as f32;
    mb.grid(Vec3::new(xf, base, z1), Vec3::X * sx as f32, Vec3::Y * hh, sx as usize, wall_h, Vec3::Z, 1.0, true, win);
    mb.grid(Vec3::new(x1, base, zf), -Vec3::X * sx as f32, Vec3::Y * hh, sx as usize, wall_h, -Vec3::Z, 0.92, true, win);
    mb.grid(Vec3::new(x1, base, z1), -Vec3::Z * sz as f32, Vec3::Y * hh, sz as usize, wall_h, Vec3::X, 0.88, true, win);
    mb.grid(Vec3::new(xf, base, zf), Vec3::Z * sz as f32, Vec3::Y * hh, sz as usize, wall_h, -Vec3::X, 0.88, true, win);
    // balcony ring + stepped blue roof
    mb.cuboid(Vec3::new(xf - 0.3, base + hh, zf - 0.3), Vec3::new(sx as f32 + 0.6, 0.4, sz as f32 + 0.6), STONE_BRICK, STONE_BRICK, 1.0);
    mb.stepped_roof((xf, zf, x1, z1), base + hh + 0.4, ROOF_BLUE);
}

fn stall(mb: &mut MeshBuilder, world_blockers: &mut Vec<[f32; 4]>, base: f32, x0: f32, z0: f32, sx: f32, sz: f32) {
    for (px, pz) in [(x0, z0), (x0 + sx - 0.25, z0), (x0, z0 + sz - 0.25), (x0 + sx - 0.25, z0 + sz - 0.25)] {
        mb.cuboid(Vec3::new(px, base, pz), Vec3::new(0.25, 2.3, 0.25), LOG, LOG, 1.0);
    }
    // sloped striped awning
    mb.slope(Vec3::new(x0 - 0.2, base + 2.2, z0 + sz + 0.4), Vec3::X * (sx + 0.4), Vec3::new(0.0, 0.6, -(sz + 0.8)), AWNING, Vec3::new(0.0, 1.0, 0.5), 1.0);
    mb.cuboid(Vec3::new(x0 + 0.1, base, z0 + sz - 0.7), Vec3::new(sx - 0.2, 0.9, 0.6), PLANK, PLANK, 1.0);
    world_blockers.push([x0, z0 + sz - 0.8, x0 + sx, z0 + sz]);
}

fn fence(mb: &mut MeshBuilder, blockers: &mut Vec<[f32; 4]>, base: f32, x: f32, z: f32, len: i32, along_x: bool) {
    let step = |i: f32| if along_x { Vec3::new(x + i, base, z) } else { Vec3::new(x, base, z + i) };
    for i in 0..=len {
        mb.cuboid(step(i as f32), Vec3::new(0.2, 1.0, 0.2), LOG, LOG, 1.0);
    }
    for yy in [0.35, 0.7] {
        let o = step(0.0) + Vec3::Y * yy;
        let size = if along_x { Vec3::new(len as f32, 0.12, 0.1) } else { Vec3::new(0.1, 0.12, len as f32) };
        mb.cuboid(o + Vec3::new(0.05, 0.0, 0.05), size, PLANK, PLANK, 1.0);
    }
    if along_x {
        blockers.push([x, z - 0.05, x + len as f32 + 0.2, z + 0.25]);
    } else {
        blockers.push([x - 0.05, z, x + 0.25, z + len as f32 + 0.2]);
    }
}

// ------------------------------------------------------------------ construction

impl Demo {
    pub fn new(sheet: SpriteSheet) -> Self {
        let mut w = World::new(MAP, MAP);
        let c = MAP as f32 / 2.0;

        // --- island, beaches and the terraced hill to the north
        for z in 0..MAP {
            for x in 0..MAP {
                let (fx, fz) = (x as f32 + 0.5, z as f32 + 0.5);
                let r = (fx - c).abs().max((fz - c).abs()) / c;
                let wob = (fx * 0.45).sin() * 0.03 + (fz * 0.37 + 1.3).sin() * 0.03 + ((fx + fz) * 0.21).sin() * 0.03;
                let d = r + wob;
                let (mut hgt, mut s) = if d > 0.97 {
                    (0, Surface::Sand)
                } else if d > 0.90 {
                    (1, Surface::Sand)
                } else if d > 0.84 {
                    (2, Surface::Sand)
                } else {
                    (2, Surface::Grass)
                };
                if d <= 0.84 && (fx - c).abs() < 17.0 + (fz * 0.3).sin() * 1.5 {
                    let hz = fz + (fx * 0.5).sin() * 1.2 + (fx * 0.19).cos();
                    hgt = if hz < 9.0 { 6 } else if hz < 11.5 { 4 } else if hz < 13.5 { 3 } else { 2 };
                }
                if s == Surface::Grass && hgt == 2 && (x * 7 + z * 13) % 11 == 0 {
                    s = Surface::Flowers;
                }
                w.set(x, z, hgt, s);
            }
        }

        // --- flatten building sites
        let houses = [(10, 14, 5, 5), (36, 14, 6, 5), (9, 29, 9, 6), (34, 37, 6, 5)];
        let tower_rect = (32, 22, 4, 4);
        let mut occupied = vec![false; MAP * MAP];
        let mut mark = |w: &mut World, x0: i32, z0: i32, x1: i32, z1: i32, flatten: bool, surf: Option<Surface>| {
            for z in z0.max(0)..z1.min(MAP as i32) {
                for x in x0.max(0)..x1.min(MAP as i32) {
                    occupied[z as usize * MAP + x as usize] = true;
                    if flatten {
                        let s = surf.unwrap_or(w.surf(x, z).unwrap());
                        w.set(x as usize, z as usize, 2, s);
                    } else if let Some(s) = surf {
                        let h = w.h(x, z).unwrap();
                        w.set(x as usize, z as usize, h, s);
                    }
                }
            }
        };
        for &(x, z, sx, sz) in houses.iter().chain(std::iter::once(&tower_rect)) {
            mark(&mut w, x - 1, z - 1, x + sx + 1, z + sz + 1, true, Some(Surface::Grass));
        }
        mark(&mut w, 19, 22, 31, 32, true, Some(Surface::Cobble)); // plaza
        for (x0, z0, x1, z1) in [(25, 12, 28, 22), (25, 32, 28, 45), (8, 26, 19, 28), (31, 26, 44, 28), (12, 19, 14, 26), (38, 19, 40, 26), (13, 35, 15, 38), (36, 42, 38, 45)] {
            mark(&mut w, x0, z0, x1, z1, true, Some(Surface::Path));
        }
        // stairs up the hill
        for z in 8..12 {
            for x in 25..28 {
                w.set(x, z, 2 + (12 - z as i32), Surface::Cobble);
                occupied[z as usize * MAP + x as usize] = true;
            }
        }
        // pond, bank and dock
        for z in 0..MAP {
            for x in 0..MAP {
                let (fx, fz) = (x as f32 + 0.5, z as f32 + 0.5);
                let e = ((fx - 38.0) / 4.5).powi(2) + ((fz - 32.0) / 3.5).powi(2);
                if e < 1.0 {
                    w.set(x, z, 1, Surface::Sand);
                    occupied[z * MAP + x] = true;
                } else if e < 1.5 {
                    w.set(x, z, 2, Surface::Sand);
                    occupied[z * MAP + x] = true;
                }
            }
        }
        for x in 34..37 {
            w.set(x, 31, 2, Surface::Plank);
        }
        // stone circle on the plateau
        for z in 5..9 {
            for x in 24..30 {
                let (dx, dz) = (x as f32 + 0.5 - 26.5, z as f32 + 0.5 - 6.5);
                if dx * dx + dz * dz < 2.2 * 2.2 && w.h(x, z) == Some(6) {
                    w.set(x as usize, z as usize, 6, Surface::Stone);
                }
            }
        }

        // --- structures
        let mut mb = MeshBuilder::default();
        let mut blockers: Vec<[f32; 4]> = Vec::new();
        let mut door_lights = Vec::new();
        let mut chimneys = Vec::new();
        let b = 2.0;
        house(&mut mb, b, houses[0], 3, 12, ROOF_RED, true);
        house(&mut mb, b, houses[1], 3, 38, ROOF_BLUE, true);
        house(&mut mb, b, houses[2], 3, 13, ROOF_RED, true);
        house(&mut mb, b, houses[3], 3, 36, ROOF_BLUE, false);
        for (i, &(x, z, sx, sz)) in houses.iter().enumerate() {
            blockers.push([x as f32, z as f32, (x + sx) as f32, (z + sz) as f32]);
            let door_x = [12.0, 38.0, 13.0, 36.0][i];
            door_lights.push(Vec3::new(door_x + 0.5, 3.4, (z + sz) as f32 + 0.9));
        }
        // chimneys on house A and the tavern
        for &(cx, cz) in &[(11.2f32, 15.6f32), (10.8f32, 31.2f32)] {
            mb.cuboid(Vec3::new(cx, 4.8, cz), Vec3::new(1.0, 2.4, 1.0), STONE_BRICK, STONE_BRICK, 0.95);
            chimneys.push(Vec3::new(cx + 0.5, 7.4, cz + 0.5));
        }
        tower(&mut mb, b, tower_rect, 7);
        blockers.push([32.0, 22.0, 36.0, 26.0]);
        stall(&mut mb, &mut blockers, b, 20.0, 23.0, 3.0, 2.0);
        stall(&mut mb, &mut blockers, b, 28.0, 23.0, 3.0, 2.0);
        // well
        mb.cuboid(Vec3::new(24.0, b, 27.0), Vec3::new(2.0, 1.1, 2.0), STONE_BRICK, STONE_BRICK, 1.0);
        for (px, pz) in [(24.05, 27.05), (25.75, 27.05)] {
            mb.cuboid(Vec3::new(px, b + 1.1, pz), Vec3::new(0.2, 1.3, 0.2), LOG, LOG, 1.0);
        }
        mb.gable_roof((24.0, 27.0, 26.0, 29.0), b + 2.4, 0.9, 0.3, false, ROOF_RED, WALL);
        blockers.push([24.0, 27.0, 26.0, 29.0]);
        // fences
        fence(&mut mb, &mut blockers, b, 9.0, 21.0, 4, true);
        fence(&mut mb, &mut blockers, b, 15.0, 21.0, 3, true);
        fence(&mut mb, &mut blockers, b, 40.0, 21.0, 5, true);
        // dock posts
        for (px, pz) in [(34.0, 30.7), (36.7, 30.7), (34.0, 32.0), (36.7, 32.0)] {
            mb.cuboid(Vec3::new(px, 0.9, pz), Vec3::new(0.3, 2.0, 0.3), LOG, LOG, 1.0);
        }
        // standing stones
        for k in 0..6 {
            if k == 1 {
                continue;
            }
            let a = k as f32 / 6.0 * std::f32::consts::TAU;
            let (px, pz) = (26.5 + a.cos() * 2.4 - 0.5, 6.5 + a.sin() * 2.4 - 0.5);
            mb.cuboid(Vec3::new(px, 6.0, pz), Vec3::new(1.0, 2.6, 1.0), STONE, STONE, 1.0);
            blockers.push([px, pz, px + 1.0, pz + 1.0]);
        }
        w.structures = mb;
        w.blockers.extend(blockers);

        // --- props
        let mut rng = Rng::new(20240607);
        let mut sprites: Vec<SpriteInstance> = Vec::new();
        let mut trees: Vec<Vec3> = Vec::new();
        let tint = |rng: &mut Rng| {
            let t = rng.range(0.92, 1.08);
            [t, t, t * rng.range(0.97, 1.03)]
        };
        let free = |w: &World, occ: &[bool], x: f32, z: f32| -> bool {
            let (ix, iz) = (x.floor() as i32, z.floor() as i32);
            matches!(w.surf(ix, iz), Some(Surface::Grass) | Some(Surface::Flowers))
                && !occ[iz as usize * MAP + ix as usize]
                && w.blockers.iter().all(|bk| !(x > bk[0] - 0.8 && x < bk[2] + 0.8 && z > bk[1] - 0.8 && z < bk[3] + 0.8))
        };
        // trees
        let mut attempts = 0;
        let mut oaks = 0;
        let mut pines = 0;
        while (oaks < 34 || pines < 22) && attempts < 6000 {
            attempts += 1;
            let (x, z) = (rng.range(2.0, MAP as f32 - 2.0), rng.range(2.0, MAP as f32 - 2.0));
            if !free(&w, &occupied, x, z) || trees.iter().any(|t| (t.x - x).powi(2) + (t.z - z).powi(2) < 6.5) {
                continue;
            }
            let y = w.height_at(x, z);
            // keep tree trunks off cliff edges
            let hh = |dx: f32, dz: f32| w.height_at(x + dx, z + dz);
            if [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].iter().any(|&(dx, dz)| (hh(dx, dz) - y).abs() > 1.5) {
                continue;
            }
            let pos = Vec3::new(x, y, z);
            if y >= 3.0 || (z < 18.0 && rng.chance(0.4)) {
                if pines < 22 {
                    let n = format!("pine{}", rng.next_u32() % 2);
                    sprites.push(make_sprite(&sheet, &n, pos, 10.5, rng.chance(0.5), tint(&mut rng), 0.0, 0.05));
                    pines += 1;
                } else {
                    continue;
                }
            } else if oaks < 34 {
                let n = ["oak0", "oak0", "oak1", "oak2", "oak3"][rng.next_u32() as usize % 5];
                sprites.push(make_sprite(&sheet, n, pos, 11.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.06));
                oaks += 1;
            } else {
                continue;
            }
            trees.push(pos);
            w.blockers.push([x - 0.35, z - 0.35, x + 0.35, z + 0.35]);
        }
        // bushes, flowers, rocks, mushrooms, grass tufts
        let mut placed = 0;
        let mut tries = 0;
        while placed < 40 && tries < 4000 {
            tries += 1;
            let (x, z) = (rng.range(2.0, 50.0), rng.range(2.0, 50.0));
            if free(&w, &occupied, x, z) {
                let n = if rng.chance(0.4) { "bush1" } else { "bush0" };
                sprites.push(make_sprite(&sheet, n, Vec3::new(x, w.height_at(x, z), z), 13.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.04));
                placed += 1;
            }
        }
        // bushes hugging the house walls
        for &(x, z, sx, sz) in &houses {
            for k in 0..sx {
                if k % 3 == 1 {
                    continue;
                }
                let (px, pz) = (x as f32 + k as f32 + 0.5, (z + sz) as f32 + 0.45);
                if !matches!(w.surf(px as i32, pz as i32), Some(Surface::Path)) {
                    sprites.push(make_sprite(&sheet, "bush1", Vec3::new(px, 2.0, pz), 13.0, k % 2 == 0, [1.0; 3], 0.0, 0.03));
                }
            }
        }
        placed = 0;
        tries = 0;
        while placed < 70 && tries < 6000 {
            tries += 1;
            let (cx, cz) = (rng.range(2.0, 50.0), rng.range(2.0, 50.0));
            if !free(&w, &occupied, cx, cz) {
                continue;
            }
            let n = *rng.pick(&["flowers_pink", "flowers_white", "flowers_blue", "flowers_yellow"]);
            for _ in 0..rng.next_u32() % 3 + 2 {
                let (x, z) = (cx + rng.range(-1.0, 1.0), cz + rng.range(-1.0, 1.0));
                if free(&w, &occupied, x, z) {
                    sprites.push(make_sprite(&sheet, n, Vec3::new(x, w.height_at(x, z), z), 12.0, rng.chance(0.5), [1.0; 3], 0.0, 0.10));
                }
            }
            placed += 1;
        }
        placed = 0;
        tries = 0;
        while placed < 320 && tries < 8000 {
            tries += 1;
            let (x, z) = (rng.range(1.0, 51.0), rng.range(1.0, 51.0));
            if matches!(w.surf(x as i32, z as i32), Some(Surface::Grass) | Some(Surface::Flowers)) && !occupied[z as usize * MAP + x as usize] && w.blockers.iter().all(|bk| !(x > bk[0] && x < bk[2] && z > bk[1] && z < bk[3])) {
                let n = format!("tuft{}", rng.next_u32() % 3);
                sprites.push(make_sprite(&sheet, &n, Vec3::new(x, w.height_at(x, z), z), 14.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.10));
                placed += 1;
            }
        }
        for _ in 0..16 {
            let (x, z) = (rng.range(3.0, 49.0), rng.range(3.0, 49.0));
            let ok = matches!(w.surf(x as i32, z as i32), Some(Surface::Grass) | Some(Surface::Sand)) && !occupied[z as usize * MAP + x as usize] && w.height_at(x, z) >= 2.0;
            if ok {
                let n = if rng.chance(0.5) { "rock0" } else { "rock1" };
                sprites.push(make_sprite(&sheet, n, Vec3::new(x, w.height_at(x, z), z), 12.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.0));
                w.blockers.push([x - 0.4, z - 0.3, x + 0.4, z + 0.3]);
            }
        }
        for _ in 0..8 {
            let (x, z) = (rng.range(3.0, 49.0), rng.range(3.0, 49.0));
            if free(&w, &occupied, x, z) {
                sprites.push(make_sprite(&sheet, "mushroom", Vec3::new(x, w.height_at(x, z), z), 14.0, false, [1.0; 3], 0.0, 0.0));
            }
        }
        // reeds around the pond
        for k in 0..22 {
            let a = k as f32 / 22.0 * std::f32::consts::TAU + rng.range(-0.1, 0.1);
            let e = rng.range(0.92, 1.12);
            let (x, z) = (38.0 + a.cos() * 4.5 * e, 32.0 + a.sin() * 3.5 * e);
            if a.sin() > 0.8 && (x - 35.0).abs() < 2.5 {
                continue; // keep the dock clear
            }
            sprites.push(make_sprite(&sheet, if k % 2 == 0 { "reed0" } else { "reed1" }, Vec3::new(x, w.height_at(x, z), z), 12.0, rng.chance(0.5), [1.0; 3], 0.0, 0.12));
        }
        // barrels & crates
        for (n, x, z) in [("barrel", 8.4, 35.6), ("barrel", 9.5, 35.9), ("crate", 17.8, 35.8), ("crate", 19.0, 34.2), ("barrel", 20.6, 22.7), ("crate", 31.7, 24.7), ("barrel", 33.2, 26.7)] {
            sprites.push(make_sprite(&sheet, n, Vec3::new(x, 2.0, z), 17.0, false, [1.0; 3], 0.0, 0.0));
            w.blockers.push([x - 0.35, z - 0.25, x + 0.35, z + 0.25]);
        }
        // lamps along the roads
        let lamps: Vec<Vec3> = [
            (24.3, 14.0), (28.7, 14.0), (24.3, 21.5), (28.7, 21.5), (24.3, 32.5), (28.7, 32.5), (24.3, 40.0), (28.7, 40.0),
            (17.5, 27.3), (31.8, 27.5), (13.0, 36.3), (39.0, 26.0), (33.0, 30.5), (37.7, 30.4),
        ]
        .iter()
        .map(|&(x, z)| Vec3::new(x, w.height_at(x, z), z))
        .collect();
        for &l in &lamps {
            sprites.push(make_sprite(&sheet, "lamp", l, 12.0, false, [1.0; 3], 3.5, 0.0));
            w.blockers.push([l.x - 0.15, l.z - 0.15, l.x + 0.15, l.z + 0.15]);
        }
        // campfire with log seats
        let campfire = Vec3::new(31.0, 2.0, 41.0);
        sprites.push(make_sprite(&sheet, "logs", campfire + Vec3::new(0.0, 0.0, 0.1), 16.0, false, [1.0; 3], 0.0, 0.0));
        sprites.push(make_sprite(&sheet, "logs", campfire + Vec3::new(-2.2, 0.0, 0.6), 20.0, true, [1.0; 3], 0.0, 0.0));
        w.blockers.push([campfire.x - 0.6, campfire.z - 0.4, campfire.x + 0.6, campfire.z + 0.4]);

        // --- actors
        let hero = Actor::new("hero", Kind::Hero, 27.5, 30.0, 0.0, 2.0);
        let npcs = vec![
            Actor::new("merchant", Kind::Wanderer, 21.5, 26.7, 2.5, 2.0),
            Actor::new("mage", Kind::Wanderer, 30.0, 35.0, 5.0, 2.0),
            Actor::new("merchant", Kind::Wanderer, 14.0, 24.0, 5.0, 2.0),
            Actor::new("mage", Kind::Wanderer, 26.5, 7.6, 0.8, 6.0),
            Actor::new("dancer", Kind::Dancer, 28.7, 41.9, 0.0, 2.0),
        ];

        let fireflies = (0..42)
            .map(|i| {
                let (x, z) = if i % 2 == 0 { (38.0 + rng.range(-7.0, 7.0), 32.0 + rng.range(-6.0, 6.0)) } else { (rng.range(6.0, 46.0), rng.range(16.0, 46.0)) };
                Firefly { home: Vec3::new(x, w.height_at(x, z).max(2.0) + rng.range(0.6, 2.2), z), phase: rng.range(0.0, 6.28), speed: rng.range(0.4, 0.9) }
            })
            .collect();

        let mut camera = Camera::new(16.0 / 9.0);
        camera.target = Vec3::new(hero.pos.x, 3.0, hero.pos.z);

        Self {
            world: w,
            camera,
            settings: Settings { dof: true, bloom: true, shadows: true, vignette: true, auto_time: true, orbit: false, fast_time: false },
            time_of_day: 16.6,
            elapsed: 0.0,
            sheet,
            hero,
            npcs,
            static_sprites: sprites,
            lamps,
            door_lights,
            chimneys,
            trees,
            campfire,
            fireflies,
            particles: ParticleSystem::new(),
            rng,
            out_sprites: Vec::new(),
            out_particles: Vec::new(),
            out_lights: Vec::new(),
        }
    }

    // ------------------------------------------------------------------ update

    pub fn sky(&self) -> SkyState {
        sky_state(self.time_of_day)
    }

    pub fn update(&mut self, dt: f32, input: &Input, aspect: f32) {
        let dt = dt.min(0.1);
        self.elapsed += dt;
        self.camera.aspect = aspect;

        // toggles
        for k in &input.pressed {
            match k {
                KeyCode::Digit1 => self.settings.dof = !self.settings.dof,
                KeyCode::Digit2 => self.settings.bloom = !self.settings.bloom,
                KeyCode::Digit3 => self.settings.shadows = !self.settings.shadows,
                KeyCode::Digit4 => self.settings.vignette = !self.settings.vignette,
                KeyCode::Digit5 => self.settings.fast_time = !self.settings.fast_time,
                KeyCode::KeyT => self.settings.auto_time = !self.settings.auto_time,
                KeyCode::KeyO => self.settings.orbit = !self.settings.orbit,
                KeyCode::BracketLeft => self.time_of_day = (self.time_of_day - 0.5).rem_euclid(24.0),
                KeyCode::BracketRight => self.time_of_day = (self.time_of_day + 0.5).rem_euclid(24.0),
                _ => {}
            }
        }
        if self.settings.auto_time {
            self.time_of_day = (self.time_of_day + dt * if self.settings.fast_time { 1.5 } else { 0.12 }).rem_euclid(24.0);
        }

        // camera controls
        let cam = &mut self.camera;
        if self.settings.orbit {
            cam.yaw += 0.12 * dt;
        }
        if input.is_down(KeyCode::KeyQ) {
            cam.yaw -= 1.4 * dt;
        }
        if input.is_down(KeyCode::KeyE) {
            cam.yaw += 1.4 * dt;
        }
        if input.is_down(KeyCode::KeyR) {
            cam.pitch = (cam.pitch + 0.8 * dt).min(1.2);
        }
        if input.is_down(KeyCode::KeyF) {
            cam.pitch = (cam.pitch - 0.8 * dt).max(0.12);
        }
        cam.yaw -= input.drag.0 * 0.005;
        cam.pitch = (cam.pitch + input.drag.1 * 0.004).clamp(0.12, 1.2);
        if input.scroll != 0.0 {
            cam.distance = (cam.distance * (1.0 - input.scroll * 0.08)).clamp(14.0, 70.0);
        }

        // hero movement (camera relative)
        let fwd = self.camera.forward_xz();
        let right = self.camera.right_xz();
        let mut mv = Vec3::ZERO;
        if input.is_down(KeyCode::KeyW) || input.is_down(KeyCode::ArrowUp) {
            mv += fwd;
        }
        if input.is_down(KeyCode::KeyS) || input.is_down(KeyCode::ArrowDown) {
            mv -= fwd;
        }
        if input.is_down(KeyCode::KeyD) || input.is_down(KeyCode::ArrowRight) {
            mv += right;
        }
        if input.is_down(KeyCode::KeyA) || input.is_down(KeyCode::ArrowLeft) {
            mv -= right;
        }
        let run = input.is_down(KeyCode::ShiftLeft);
        Self::move_actor(&self.world, &mut self.hero, mv.normalize_or_zero(), if run { 7.0 } else { 4.2 }, dt);
        if self.hero.moving && self.rng.chance(dt * if run { 18.0 } else { 9.0 }) {
            let p = self.hero.pos;
            self.particles.spawn(Particle {
                pos: p + Vec3::new(0.0, 0.08, 0.0), vel: Vec3::new(self.rng.range(-0.3, 0.3), 0.4, self.rng.range(-0.3, 0.3)), life: 0.6, max_life: 0.6,
                size0: 0.2, size1: 0.5, color0: [0.85, 0.75, 0.55, 0.45], color1: [0.85, 0.75, 0.55, 0.0], square: false, additive: 0.0, intensity: 1.0, drag: 2.0, gravity: 0.0, sway: 0.0,
            });
        }

        // NPCs
        for i in 0..self.npcs.len() {
            let (kind, pos, home, radius) = (self.npcs[i].kind, self.npcs[i].pos, self.npcs[i].home, self.npcs[i].radius);
            match kind {
                Kind::Dancer => {
                    self.npcs[i].anim += dt;
                }
                _ => {
                    let a = &mut self.npcs[i];
                    let mut dir = Vec3::ZERO;
                    if a.wait > 0.0 {
                        a.wait -= dt;
                    } else if let Some(t) = a.target {
                        let d = t - pos;
                        if d.length() < 0.15 {
                            a.target = None;
                            a.wait = self.rng.range(1.0, 4.0);
                        } else {
                            dir = Vec3::new(d.x, 0.0, d.z).normalize();
                        }
                    } else {
                        let t = home + Vec3::new(self.rng.range(-radius, radius), 0.0, self.rng.range(-radius, radius));
                        if self.world.can_stand(t.x, t.z, self.world.height_at(pos.x, pos.z), 0.3) {
                            a.target = Some(t);
                        } else {
                            a.wait = 0.2;
                        }
                    }
                    let before = a.pos;
                    Self::move_actor(&self.world, a, dir, 1.7, dt);
                    if dir != Vec3::ZERO && (a.pos - before).length() < 0.2 * dt {
                        a.target = None; // stuck: pick a new destination
                        a.wait = 0.3;
                    }
                }
            }
        }

        // camera follows the hero smoothly
        let want = Vec3::new(self.hero.pos.x, self.hero.pos.y + 1.0, self.hero.pos.z);
        let k = 1.0 - (-5.0 * dt).exp();
        self.camera.target = self.camera.target.lerp(want, k);

        self.emit_particles(dt);
        self.particles.update(dt, self.elapsed);
    }

    fn move_actor(world: &World, a: &mut Actor, dir: Vec3, speed: f32, dt: f32) {
        a.moving = dir != Vec3::ZERO;
        if a.moving {
            let d = dir * speed * dt;
            let cur = world.height_at(a.pos.x, a.pos.z);
            if world.can_stand(a.pos.x + d.x, a.pos.z, cur, 0.3) {
                a.pos.x += d.x;
            }
            if world.can_stand(a.pos.x, a.pos.z + d.z, cur, 0.3) {
                a.pos.z += d.z;
            }
            a.face = dir;
            a.anim += dt * speed / 4.2;
        }
        let gy = world.height_at(a.pos.x, a.pos.z);
        a.pos.y += (gy - a.pos.y) * (1.0 - (-14.0 * dt).exp());
    }

    fn emit_particles(&mut self, dt: f32) {
        let night = self.sky().night;
        let r = &mut self.rng;
        let ps = &mut self.particles;
        // campfire
        let c = self.campfire;
        for _ in 0..3 {
            if r.chance(dt * 22.0) {
                ps.spawn(Particle {
                    pos: c + Vec3::new(r.range(-0.25, 0.25), 0.25, r.range(-0.15, 0.15)), vel: Vec3::new(r.range(-0.2, 0.2), r.range(0.9, 1.6), 0.0), life: 0.8, max_life: 0.8,
                    size0: 0.55, size1: 0.1, color0: [1.0, 0.75, 0.25, 1.0], color1: [1.0, 0.15, 0.02, 0.0], square: false, additive: 1.0, intensity: 2.6, drag: 0.5, gravity: -0.4, sway: 0.0,
                });
            }
        }
        if r.chance(dt * 7.0) {
            let l = r.range(1.4, 2.6);
            ps.spawn(Particle {
                pos: c + Vec3::new(r.range(-0.2, 0.2), 0.5, 0.0), vel: Vec3::new(r.range(-0.5, 0.5), r.range(1.0, 2.2), r.range(-0.3, 0.3)), life: l, max_life: l,
                size0: 0.09, size1: 0.04, color0: [1.0, 0.65, 0.2, 1.0], color1: [1.0, 0.3, 0.1, 0.0], square: true, additive: 1.0, intensity: 6.0, drag: 0.2, gravity: 0.0, sway: 0.4,
            });
        }
        if r.chance(dt * 4.0) {
            ps.spawn(Particle {
                pos: c + Vec3::new(0.0, 1.0, 0.0), vel: Vec3::new(0.2, 0.9, 0.0), life: 3.0, max_life: 3.0,
                size0: 0.5, size1: 1.8, color0: [0.35, 0.35, 0.38, 0.45], color1: [0.3, 0.3, 0.33, 0.0], square: false, additive: 0.0, intensity: 1.0, drag: 0.3, gravity: 0.0, sway: 0.5,
            });
        }
        // chimney smoke
        for ch in &self.chimneys {
            if r.chance(dt * 2.2) {
                ps.spawn(Particle {
                    pos: *ch, vel: Vec3::new(0.25, 0.8, 0.0), life: 4.5, max_life: 4.5,
                    size0: 0.4, size1: 2.0, color0: [0.75, 0.75, 0.78, 0.5], color1: [0.7, 0.7, 0.75, 0.0], square: false, additive: 0.0, intensity: 1.0, drag: 0.2, gravity: 0.0, sway: 0.6,
                });
            }
        }
        // falling leaves
        if !self.trees.is_empty() && r.chance(dt * 3.0) {
            let t = self.trees[(r.next_u32() as usize) % self.trees.len()];
            let col = if r.chance(0.5) { [0.4, 0.65, 0.2, 1.0] } else { [0.85, 0.5, 0.15, 1.0] };
            ps.spawn(Particle {
                pos: t + Vec3::new(r.range(-1.5, 1.5), r.range(2.5, 4.5), r.range(-0.8, 0.8)), vel: Vec3::new(0.15, -0.5, 0.0), life: 7.0, max_life: 7.0,
                size0: 0.11, size1: 0.11, color0: col, color1: col, square: true, additive: 0.0, intensity: 1.0, drag: 0.0, gravity: 0.0, sway: 1.6,
            });
        }
        let _ = night;
    }

    // ------------------------------------------------------------------ frame assembly

    fn actor_sprite(&self, a: &Actor) -> SpriteInstance {
        let right = self.camera.right_xz();
        let fwd = self.camera.forward_xz();
        let (name, flip);
        if a.kind == Kind::Dancer {
            name = format!("dancer_dance_{}", (a.anim * 3.0) as usize % 4);
            flip = false;
        } else {
            let (lx, ly) = (a.face.dot(right), a.face.dot(fwd));
            let (dir, fl) = if lx.abs() > ly.abs() { ("s", lx < 0.0) } else if ly > 0.0 { ("b", false) } else { ("f", false) };
            let frame = if a.moving { (a.anim * 6.0) as usize % 4 } else { 0 };
            name = format!("{}_{}_{}", a.style, dir, frame);
            flip = fl;
        }
        let bob = if a.kind == Kind::Dancer { ((a.anim * 6.0).sin().abs()) * 0.12 } else { 0.0 };
        make_sprite(&self.sheet, &name, a.pos + Vec3::Y * bob, 15.0, flip, [1.0; 3], 0.0, 0.0)
    }

    pub fn prepare(&mut self) {
        let sky = self.sky();
        let night = sky.night;
        let t = self.elapsed;

        self.out_sprites.clear();
        self.out_sprites.extend_from_slice(&self.static_sprites);
        let mut actors: Vec<SpriteInstance> = self.npcs.iter().map(|a| self.actor_sprite(a)).collect();
        actors.push(self.actor_sprite(&self.hero));
        self.out_sprites.extend(actors);

        self.out_particles.clear();
        self.particles.write(&mut self.out_particles);
        // lamp halos
        for l in &self.lamps {
            self.out_particles.push(ParticleInstance { pos: [l.x, l.y + 2.4, l.z + 0.15], size: 2.1, color: [1.0, 0.72, 0.38, 0.35 + 0.65 * night], params: [0.0, 1.0, 1.0 + 0.7 * night, 0.0] });
        }
        // campfire glow
        let flick = 1.0 + (t * 17.0).sin() * 0.08 + (t * 9.3).sin() * 0.06;
        self.out_particles.push(ParticleInstance { pos: [self.campfire.x, self.campfire.y + 0.6, self.campfire.z + 0.2], size: 4.2, color: [1.0, 0.5, 0.18, 0.55], params: [0.0, 1.0, 1.5 * flick, 0.0] });
        // fireflies
        let fa = ((night - 0.4) / 0.6).clamp(0.0, 1.0);
        if fa > 0.0 {
            for f in &self.fireflies {
                let s = t * f.speed + f.phase;
                let p = f.home + Vec3::new(s.sin() * 0.9, (s * 1.7).sin() * 0.35, (s * 0.8).cos() * 0.9);
                let blink = (0.5 + 0.5 * (t * 2.2 + f.phase * 5.0).sin()).powf(2.0);
                self.out_particles.push(ParticleInstance { pos: p.to_array(), size: 0.55, color: [0.9, 1.0, 0.35, 0.8 * blink * fa], params: [0.0, 1.0, 3.0, 0.0] });
                self.out_particles.push(ParticleInstance { pos: p.to_array(), size: 0.09, color: [1.0, 1.0, 0.6, blink * fa], params: [1.0, 1.0, 8.0, 0.0] });
            }
        }

        // point lights
        self.out_lights.clear();
        for l in &self.lamps {
            self.out_lights.push(PointLight { pos: *l + Vec3::new(0.0, 2.3, 0.3), radius: 7.5, color: Vec3::new(1.0, 0.72, 0.4), intensity: 0.1 + 1.5 * night });
        }
        for d in &self.door_lights {
            self.out_lights.push(PointLight { pos: *d, radius: 5.5, color: Vec3::new(1.0, 0.7, 0.35), intensity: 1.4 * night });
        }
        self.out_lights.push(PointLight { pos: self.campfire + Vec3::new(0.0, 0.8, 0.0), radius: 11.0, color: Vec3::new(1.0, 0.55, 0.22), intensity: 3.4 * flick });
    }

    pub fn frame_data(&self) -> FrameData<'_> {
        FrameData {
            camera: &self.camera,
            sky: self.sky(),
            time: self.elapsed,
            lights: &self.out_lights,
            sprites: &self.out_sprites,
            particles: &self.out_particles,
            post: PostSettings {
                dof: self.settings.dof,
                bloom: self.settings.bloom,
                shadows: self.settings.shadows,
                vignette: if self.settings.vignette { 0.55 } else { 0.0 },
                bloom_intensity: 0.55,
                saturation: 1.12,
                contrast: 1.06,
            },
        }
    }

    pub fn title(&self, fps: f32) -> String {
        let h = self.time_of_day;
        format!(
            "OCTO-ENGINE HD-2D demo | {:02}:{:02} | {:.0} fps | DoF[1]:{} Bloom[2]:{} Shadows[3]:{}",
            h as u32, ((h.fract()) * 60.0) as u32, fps, self.settings.dof as u8, self.settings.bloom as u8, self.settings.shadows as u8
        )
    }
}
