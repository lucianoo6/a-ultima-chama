//! The four phases of the campaign. Each builder returns a `Level`: the world
//! (terrain + structures), decoration sprites and every gameplay object.
//!
//!   I   Vila Sunshade        - light the town lamps (tutorial)
//!   II  Bosque dos Sussurros - recover 3 seeds of light, avoid the shadow wisps
//!   III Ruínas de Âmbar      - push stone blocks onto the sun plates to open the temple
//!   IV  Cume do Eclipse      - ignite 4 braziers to defeat the Devourer of Suns

use crate::mesh::MeshBuilder;
use crate::renderer::SpriteInstance;
use crate::texture::{tiles::*, SpriteSheet};
use crate::util::{hash_f, Rng};
use crate::world::{Surface, World};
use glam::Vec3;

pub const LEVEL_COUNT: usize = 4;

// ------------------------------------------------------------------ data

#[derive(Clone)]
pub struct Actor {
    pub style: &'static str,
    pub pos: Vec3,
    pub home: Vec3,
    pub radius: f32,
    pub face: Vec3,
    pub anim: f32,
    pub moving: bool,
    pub target: Option<Vec3>,
    pub wait: f32,
    pub dancer: bool,
}

impl Actor {
    pub fn new(style: &'static str, x: f32, z: f32, y: f32, radius: f32) -> Self {
        Self { style, pos: Vec3::new(x, y, z), home: Vec3::new(x, y, z), radius, face: Vec3::Z, anim: 0.0, moving: false, target: None, wait: 0.5, dancer: false }
    }
}

pub struct Npc {
    pub actor: Actor,
    pub name: &'static str,
    pub lines: Vec<&'static str>,
    /// lines used once the phase objective is complete
    pub after: Vec<&'static str>,
}

#[derive(Clone)]
pub struct Lamp {
    pub pos: Vec3,
    pub lit: bool,
    /// counts towards the "light the lamps" objective
    pub goal: bool,
    /// respawn point + safe zone that wisps will not enter
    pub checkpoint: bool,
    pub lit_t: f32,
}

#[derive(Clone)]
pub struct Pickup {
    pub pos: Vec3,
    pub taken: bool,
}

#[derive(Clone)]
pub struct Wisp {
    pub pos: Vec3,
    pub home: Vec3,
    pub roam: f32,
    pub target: Vec3,
    pub dead: f32,
    pub stun: f32,
    pub chasing: bool,
    pub tint: [f32; 3],
    pub phase: f32,
    pub summoned: bool,
}

impl Wisp {
    pub fn new(x: f32, z: f32, y: f32, roam: f32, tint: [f32; 3]) -> Self {
        let p = Vec3::new(x, y, z);
        Self { pos: p, home: p, roam, target: p, dead: 0.0, stun: 0.0, chasing: false, tint, phase: x * 1.7 + z, summoned: false }
    }
}

#[derive(Clone)]
pub struct Block {
    pub cell: (i32, i32),
    pub start: (i32, i32),
    pub from: (f32, f32),
    pub t: f32,
}

pub struct Gate {
    pub cells: Vec<(i32, i32)>,
    pub base: f32,
    pub height: f32,
    pub sink: f32,
    pub open: bool,
}

pub struct Thorns {
    pub sprites: Vec<SpriteInstance>,
    pub blocker: [f32; 4],
    pub open: f32,
}

#[derive(Clone)]
pub struct Brazier {
    pub pos: Vec3,
    pub lit: bool,
    pub charge: f32,
}

pub struct Sign {
    pub pos: Vec3,
    pub text: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ambience {
    Town,
    Forest,
    Desert,
    Summit,
}

/// Per-level lighting mood applied on top of the time-of-day keys.
#[derive(Clone, Copy)]
pub struct SkyMod {
    pub sun: Vec3,
    pub ambient: Vec3,
    pub horizon: Vec3,
    pub fog: f32,
    pub exposure: f32,
    pub eclipse: f32,
}

impl Default for SkyMod {
    fn default() -> Self {
        Self { sun: Vec3::ONE, ambient: Vec3::ONE, horizon: Vec3::ONE, fog: 0.0045, exposure: 1.0, eclipse: 0.0 }
    }
}

pub struct Level {
    pub id: usize,
    #[allow(dead_code)]
    pub name: &'static str,
    #[allow(dead_code)]
    pub subtitle: &'static str,
    pub world: World,
    pub sprites: Vec<SpriteInstance>,
    pub spawn: Vec3,
    pub time_start: f32,
    pub time_speed: f32,
    pub sky: SkyMod,
    pub ambience: Ambience,
    pub lamps: Vec<Lamp>,
    pub npcs: Vec<Npc>,
    pub embers: Vec<Pickup>,
    pub seeds: Vec<Pickup>,
    pub wisps: Vec<Wisp>,
    pub blocks: Vec<Block>,
    pub plates: Vec<(i32, i32)>,
    pub pillars: Vec<(i32, i32)>,
    pub gate: Option<Gate>,
    pub thorns: Option<Thorns>,
    pub braziers: Vec<Brazier>,
    pub boss_home: Option<Vec3>,
    pub portal: Vec3,
    pub signs: Vec<Sign>,
    pub chimneys: Vec<Vec3>,
    pub campfire: Option<Vec3>,
    pub door_lights: Vec<Vec3>,
    pub trees: Vec<Vec3>,
    pub glows: Vec<(Vec3, Vec3, f32)>,
    pub fireflies: Vec<(Vec3, f32, f32)>,
    pub intro: Vec<(&'static str, &'static str)>,
    pub center: Vec3,
    pub radius: f32,
    pub cam_pitch: f32,
    pub cam_dist: f32,
}

impl Level {
    fn empty(id: usize, name: &'static str, subtitle: &'static str, world: World) -> Self {
        let (w, d) = (world.w as f32, world.d as f32);
        Self {
            id,
            name,
            subtitle,
            world,
            sprites: Vec::new(),
            spawn: Vec3::new(w / 2.0, 2.0, d - 4.0),
            time_start: 12.0,
            time_speed: 0.0,
            sky: SkyMod::default(),
            ambience: Ambience::Town,
            lamps: Vec::new(),
            npcs: Vec::new(),
            embers: Vec::new(),
            seeds: Vec::new(),
            wisps: Vec::new(),
            blocks: Vec::new(),
            plates: Vec::new(),
            pillars: Vec::new(),
            gate: None,
            thorns: None,
            braziers: Vec::new(),
            boss_home: None,
            portal: Vec3::ZERO,
            signs: Vec::new(),
            chimneys: Vec::new(),
            campfire: None,
            door_lights: Vec::new(),
            trees: Vec::new(),
            glows: Vec::new(),
            fireflies: Vec::new(),
            intro: Vec::new(),
            center: Vec3::new(w / 2.0, 2.0, d / 2.0),
            radius: w.max(d) * 0.9,
            cam_pitch: 33f32.to_radians(),
            cam_dist: 36.0,
        }
    }
}

pub fn build(id: usize, sheet: &SpriteSheet) -> Level {
    match id {
        0 => town(sheet),
        1 => forest(sheet),
        2 => desert(sheet),
        _ => summit(sheet),
    }
}

pub fn level_name(id: usize) -> (&'static str, &'static str) {
    match id {
        0 => ("Vila Sunshade", "O crepúsculo que não termina"),
        1 => ("Bosque dos Sussurros", "Onde as sombras caçam"),
        2 => ("Ruínas de Âmbar", "O templo do sol adormecido"),
        _ => ("Cume do Eclipse", "A última chama"),
    }
}

// ------------------------------------------------------------------ helpers

pub fn make_sprite(sheet: &SpriteSheet, name: &str, pos: Vec3, ppu: f32, flip: bool, tint: [f32; 3], emissive: f32, sway: f32) -> SpriteInstance {
    let r = sheet.get(name);
    let size = [r.w / ppu, r.h / ppu];
    // tall props (trees, palms) stay closer to upright so they don't topple over the paths
    let lean = if size[1] > 2.4 { 0.35 } else { 1.0 };
    SpriteInstance { pos: pos.to_array(), emissive, size, flip: flip as u32 as f32, sway, uv: r.uv, tint: [tint[0], tint[1], tint[2], lean] }
}

fn tint(rng: &mut Rng) -> [f32; 3] {
    let t = rng.range(0.92, 1.08);
    [t, t, t * rng.range(0.97, 1.03)]
}

fn house(mb: &mut MeshBuilder, base: f32, (x0, z0, sx, sz): (i32, i32, i32, i32), wall_h: i32, door_x: i32, roof: usize, ridge_x: bool) {
    let (xf, zf) = (x0 as f32, z0 as f32);
    let (x1, z1) = (xf + sx as f32, zf + sz as f32);
    let y = base;
    let door_i = (door_x - x0) as usize;
    let wh = wall_h as usize;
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
    mb.grid(Vec3::new(x1, y, zf), -Vec3::X * sx as f32, Vec3::Y * wall_h as f32, sx as usize, wh, -Vec3::Z, 0.92, true, |i, j| if j == 1 && i % 2 == 1 { (WINDOW, 1.0) } else { (WALL, 0.0) });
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
    mb.cuboid(Vec3::new(xf - 0.3, base + hh, zf - 0.3), Vec3::new(sx as f32 + 0.6, 0.4, sz as f32 + 0.6), STONE_BRICK, STONE_BRICK, 1.0);
    mb.stepped_roof((xf, zf, x1, z1), base + hh + 0.4, ROOF_BLUE);
}

fn stall(mb: &mut MeshBuilder, blockers: &mut Vec<[f32; 4]>, base: f32, x0: f32, z0: f32, sx: f32, sz: f32) {
    for (px, pz) in [(x0, z0), (x0 + sx - 0.25, z0), (x0, z0 + sz - 0.25), (x0 + sx - 0.25, z0 + sz - 0.25)] {
        mb.cuboid(Vec3::new(px, base, pz), Vec3::new(0.25, 2.3, 0.25), LOG, LOG, 1.0);
    }
    mb.slope(Vec3::new(x0 - 0.2, base + 2.2, z0 + sz + 0.4), Vec3::X * (sx + 0.4), Vec3::new(0.0, 0.6, -(sz + 0.8)), AWNING, Vec3::new(0.0, 1.0, 0.5), 1.0);
    mb.cuboid(Vec3::new(x0 + 0.1, base, z0 + sz - 0.7), Vec3::new(sx - 0.2, 0.9, 0.6), PLANK, PLANK, 1.0);
    blockers.push([x0, z0 + sz - 0.8, x0 + sx, z0 + sz]);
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

/// Block/pillar that also blocks movement.
fn pillar(mb: &mut MeshBuilder, w: &mut World, x: f32, z: f32, sx: f32, sz: f32, base: f32, h: f32, top: usize, side: usize) {
    mb.cuboid(Vec3::new(x, base, z), Vec3::new(sx, h, sz), top, side, 1.0);
    w.blockers.push([x, z, x + sx, z + sz]);
}

fn lamp_at(w: &World, x: f32, z: f32, goal: bool, checkpoint: bool) -> Lamp {
    Lamp { pos: Vec3::new(x, w.height_at(x, z), z), lit: false, goal, checkpoint, lit_t: 0.0 }
}

fn pickup(w: &World, x: f32, z: f32) -> Pickup {
    Pickup { pos: Vec3::new(x, w.height_at(x, z), z), taken: false }
}

fn dist_seg(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dz * dz;
    let t = if l2 > 0.0 { (((p.0 - a.0) * dx + (p.1 - a.1) * dz) / l2).clamp(0.0, 1.0) } else { 0.0 };
    let (qx, qz) = (a.0 + dx * t, a.1 + dz * t);
    ((p.0 - qx).powi(2) + (p.1 - qz).powi(2)).sqrt()
}

/// A walkable cell suitable for a free-standing decoration (not path, not solid, not blocked).
fn decor_ok(w: &World, x: f32, z: f32, surfaces: &[Surface], margin: f32) -> bool {
    let (ix, iz) = (x.floor() as i32, z.floor() as i32);
    if !w.in_bounds(ix, iz) {
        return false;
    }
    let s = w.surf(ix, iz).unwrap();
    surfaces.contains(&s)
        && w.h(ix, iz).unwrap_or(0) >= 2
        && w.blockers.iter().all(|bk| !(x > bk[0] - margin && x < bk[2] + margin && z > bk[1] - margin && z < bk[3] + margin))
}

// ------------------------------------------------------------------ I. town

fn town(sheet: &SpriteSheet) -> Level {
    const MAP: usize = 52;
    let mut w = World::new(MAP, MAP);
    let c = MAP as f32 / 2.0;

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

    let houses = [(10, 14, 5, 5), (36, 14, 6, 5), (9, 29, 9, 6), (34, 37, 6, 5)];
    let tower_rect = (32, 22, 4, 4);
    let mut occupied = vec![false; MAP * MAP];
    let mut mark = |w: &mut World, x0: i32, z0: i32, x1: i32, z1: i32, surf: Surface| {
        for z in z0.max(0)..z1.min(MAP as i32) {
            for x in x0.max(0)..x1.min(MAP as i32) {
                occupied[z as usize * MAP + x as usize] = true;
                w.set(x as usize, z as usize, 2, surf);
            }
        }
    };
    for &(x, z, sx, sz) in houses.iter().chain(std::iter::once(&tower_rect)) {
        mark(&mut w, x - 1, z - 1, x + sx + 1, z + sz + 1, Surface::Grass);
    }
    mark(&mut w, 19, 22, 31, 32, Surface::Cobble);
    for (x0, z0, x1, z1) in [(25, 12, 28, 22), (25, 32, 28, 45), (8, 26, 19, 28), (31, 26, 44, 28), (12, 19, 14, 26), (38, 19, 40, 26), (13, 35, 15, 38), (36, 42, 38, 45)] {
        mark(&mut w, x0, z0, x1, z1, Surface::Path);
    }
    for z in 8..12 {
        for x in 25..28 {
            w.set(x, z, 2 + (12 - z as i32), Surface::Cobble);
            occupied[z as usize * MAP + x as usize] = true;
        }
    }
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
    for z in 4..10 {
        for x in 23..31 {
            let (dx, dz) = (x as f32 + 0.5 - 26.5, z as f32 + 0.5 - 6.5);
            if dx * dx + dz * dz < 2.2 * 2.2 && w.h(x, z) == Some(6) {
                w.set(x as usize, z as usize, 6, Surface::Rune);
            }
        }
    }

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
    for &(cx, cz) in &[(11.2f32, 15.6f32), (10.8f32, 31.2f32)] {
        mb.cuboid(Vec3::new(cx, 4.8, cz), Vec3::new(1.0, 2.4, 1.0), STONE_BRICK, STONE_BRICK, 0.95);
        chimneys.push(Vec3::new(cx + 0.5, 7.4, cz + 0.5));
    }
    tower(&mut mb, b, tower_rect, 7);
    blockers.push([32.0, 22.0, 36.0, 26.0]);
    stall(&mut mb, &mut blockers, b, 20.0, 23.0, 3.0, 2.0);
    stall(&mut mb, &mut blockers, b, 28.0, 23.0, 3.0, 2.0);
    mb.cuboid(Vec3::new(24.0, b, 27.0), Vec3::new(2.0, 1.1, 2.0), STONE_BRICK, STONE_BRICK, 1.0);
    for (px, pz) in [(24.05, 27.05), (25.75, 27.05)] {
        mb.cuboid(Vec3::new(px, b + 1.1, pz), Vec3::new(0.2, 1.3, 0.2), LOG, LOG, 1.0);
    }
    mb.gable_roof((24.0, 27.0, 26.0, 29.0), b + 2.4, 0.9, 0.3, false, ROOF_RED, WALL);
    blockers.push([24.0, 27.0, 26.0, 29.0]);
    fence(&mut mb, &mut blockers, b, 9.0, 21.0, 4, true);
    fence(&mut mb, &mut blockers, b, 15.0, 21.0, 3, true);
    fence(&mut mb, &mut blockers, b, 40.0, 21.0, 5, true);
    for (px, pz) in [(34.0, 30.7), (36.7, 30.7), (34.0, 32.0), (36.7, 32.0)] {
        mb.cuboid(Vec3::new(px, 0.9, pz), Vec3::new(0.3, 2.0, 0.3), LOG, LOG, 1.0);
    }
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

    let mut rng = Rng::new(20240607);
    let mut sprites: Vec<SpriteInstance> = Vec::new();
    let mut trees: Vec<Vec3> = Vec::new();
    let free = |w: &World, occ: &[bool], x: f32, z: f32| -> bool {
        let (ix, iz) = (x.floor() as i32, z.floor() as i32);
        matches!(w.surf(ix, iz), Some(Surface::Grass) | Some(Surface::Flowers))
            && !occ[iz as usize * MAP + ix as usize]
            && w.blockers.iter().all(|bk| !(x > bk[0] - 0.8 && x < bk[2] + 0.8 && z > bk[1] - 0.8 && z < bk[3] + 0.8))
    };
    // gameplay positions that decoration must not cover
    let lamp_spots = [(24.3, 14.0), (28.7, 21.5), (24.3, 32.5), (28.7, 40.0), (17.5, 27.3), (31.8, 27.5), (13.0, 36.3), (39.0, 26.0), (36.75, 31.2)];
    let ember_spots = [(12.5, 12.6), (35.3, 31.5), (22.6, 6.4), (40.5, 12.6), (6.5, 33.0)];
    let reserved: Vec<[f32; 4]> = lamp_spots.iter().chain(ember_spots.iter()).map(|&(x, z)| [x - 0.3, z - 0.3, x + 0.3, z + 0.3]).collect();
    w.blockers.extend(reserved.iter().copied());
    let mut attempts = 0;
    let (mut oaks, mut pines) = (0, 0);
    while (oaks < 34 || pines < 22) && attempts < 6000 {
        attempts += 1;
        let (x, z) = (rng.range(2.0, MAP as f32 - 2.0), rng.range(2.0, MAP as f32 - 2.0));
        if !free(&w, &occupied, x, z) || trees.iter().any(|t| (t.x - x).powi(2) + (t.z - z).powi(2) < 6.5) {
            continue;
        }
        let y = w.height_at(x, z);
        let hh = |dx: f32, dz: f32| w.height_at(x + dx, z + dz);
        if [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)].iter().any(|&(dx, dz)| (hh(dx, dz) - y).abs() > 1.5) {
            continue;
        }
        let pos = Vec3::new(x, y, z);
        if y >= 3.0 || (z < 18.0 && rng.chance(0.4)) {
            if pines < 22 {
                let n = format!("pine{}", rng.next_u32() % 2);
                sprites.push(make_sprite(sheet, &n, pos, 10.5, rng.chance(0.5), tint(&mut rng), 0.0, 0.05));
                pines += 1;
            } else {
                continue;
            }
        } else if oaks < 34 {
            let n = ["oak0", "oak0", "oak1", "oak2", "oak3"][rng.next_u32() as usize % 5];
            sprites.push(make_sprite(sheet, n, pos, 11.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.06));
            oaks += 1;
        } else {
            continue;
        }
        trees.push(pos);
        w.blockers.push([x - 0.35, z - 0.35, x + 0.35, z + 0.35]);
    }
    let (mut placed, mut tries) = (0, 0);
    while placed < 40 && tries < 4000 {
        tries += 1;
        let (x, z) = (rng.range(2.0, 50.0), rng.range(2.0, 50.0));
        if free(&w, &occupied, x, z) {
            let n = if rng.chance(0.4) { "bush1" } else { "bush0" };
            sprites.push(make_sprite(sheet, n, Vec3::new(x, w.height_at(x, z), z), 13.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.04));
            placed += 1;
        }
    }
    for &(x, z, sx, sz) in &houses {
        for k in 0..sx {
            if k % 3 == 1 {
                continue;
            }
            let (px, pz) = (x as f32 + k as f32 + 0.5, (z + sz) as f32 + 0.45);
            if !matches!(w.surf(px as i32, pz as i32), Some(Surface::Path)) {
                sprites.push(make_sprite(sheet, "bush1", Vec3::new(px, 2.0, pz), 13.0, k % 2 == 0, [1.0; 3], 0.0, 0.03));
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
                sprites.push(make_sprite(sheet, n, Vec3::new(x, w.height_at(x, z), z), 12.0, rng.chance(0.5), [1.0; 3], 0.0, 0.10));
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
            sprites.push(make_sprite(sheet, &n, Vec3::new(x, w.height_at(x, z), z), 14.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.10));
            placed += 1;
        }
    }
    for _ in 0..16 {
        let (x, z) = (rng.range(3.0, 49.0), rng.range(3.0, 49.0));
        let ok = matches!(w.surf(x as i32, z as i32), Some(Surface::Grass) | Some(Surface::Sand)) && !occupied[z as usize * MAP + x as usize] && w.height_at(x, z) >= 2.0 && free(&w, &occupied, x, z);
        if ok {
            let n = if rng.chance(0.5) { "rock0" } else { "rock1" };
            sprites.push(make_sprite(sheet, n, Vec3::new(x, w.height_at(x, z), z), 12.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.0));
            w.blockers.push([x - 0.4, z - 0.3, x + 0.4, z + 0.3]);
        }
    }
    for _ in 0..8 {
        let (x, z) = (rng.range(3.0, 49.0), rng.range(3.0, 49.0));
        if free(&w, &occupied, x, z) {
            sprites.push(make_sprite(sheet, "mushroom", Vec3::new(x, w.height_at(x, z), z), 14.0, false, [1.0; 3], 0.0, 0.0));
        }
    }
    for k in 0..22 {
        let a = k as f32 / 22.0 * std::f32::consts::TAU + rng.range(-0.1, 0.1);
        let e = rng.range(0.92, 1.12);
        let (x, z) = (38.0 + a.cos() * 4.5 * e, 32.0 + a.sin() * 3.5 * e);
        if a.sin() > 0.8 && (x - 35.0).abs() < 2.5 {
            continue;
        }
        if a.sin() < -0.7 && (x - 35.5).abs() < 3.0 {
            continue; // keep the dock clear
        }
        sprites.push(make_sprite(sheet, if k % 2 == 0 { "reed0" } else { "reed1" }, Vec3::new(x, w.height_at(x, z), z), 12.0, rng.chance(0.5), [1.0; 3], 0.0, 0.12));
    }
    for (n, x, z) in [("barrel", 8.4, 35.6), ("barrel", 9.5, 35.9), ("crate", 17.8, 35.8), ("crate", 19.0, 34.2), ("barrel", 20.6, 22.7), ("crate", 31.7, 24.7), ("barrel", 33.2, 26.7)] {
        sprites.push(make_sprite(sheet, n, Vec3::new(x, 2.0, z), 17.0, false, [1.0; 3], 0.0, 0.0));
        w.blockers.push([x - 0.35, z - 0.25, x + 0.35, z + 0.25]);
    }
    let campfire = Vec3::new(31.0, 2.0, 41.0);
    sprites.push(make_sprite(sheet, "logs", campfire + Vec3::new(0.0, 0.0, 0.1), 16.0, false, [1.0; 3], 0.0, 0.0));
    sprites.push(make_sprite(sheet, "logs", campfire + Vec3::new(-2.2, 0.0, 0.6), 20.0, true, [1.0; 3], 0.0, 0.0));
    w.blockers.push([campfire.x - 0.6, campfire.z - 0.4, campfire.x + 0.6, campfire.z + 0.4]);
    sprites.push(make_sprite(sheet, "sign", Vec3::new(29.3, 2.0, 33.4), 16.0, false, [1.0; 3], 0.0, 0.0));
    w.blockers.push([29.0, 33.2, 29.6, 33.6]);

    w.blockers.retain(|b| !reserved.contains(b));
    let lamps: Vec<Lamp> = lamp_spots.iter().map(|&(x, z)| lamp_at(&w, x, z, true, false)).collect();
    for l in &lamps {
        // the reserved spot becomes the real lamp post collider
        w.blockers.push([l.pos.x - 0.18, l.pos.z - 0.18, l.pos.x + 0.18, l.pos.z + 0.18]);
    }

    let fireflies = (0..42)
        .map(|i| {
            let (x, z) = if i % 2 == 0 { (38.0 + rng.range(-7.0, 7.0), 32.0 + rng.range(-6.0, 6.0)) } else { (rng.range(6.0, 46.0), rng.range(16.0, 46.0)) };
            (Vec3::new(x, w.height_at(x, z).max(2.0) + rng.range(0.6, 2.2), z), rng.range(0.0, 6.28), rng.range(0.4, 0.9))
        })
        .collect();

    let embers = ember_spots.iter().map(|&(x, z)| pickup(&w, x, z)).collect();
    let mut odila = Actor::new("elder", 26.6, 34.6, 2.0, 0.0);
    odila.face = Vec3::new(0.0, 0.0, 1.0);
    let mut zaira = Actor::new("dancer", 28.7, 41.9, 2.0, 0.0);
    zaira.dancer = true;
    let npcs = vec![
        Npc {
            actor: odila,
            name: "Mestra Odila",
            lines: vec![
                "Lio! Que bom que a sua lanterna ainda queima.",
                "Os lampiões da Chama se apagaram ao mesmo tempo. Isso não é acaso: o Eclipse está despertando.",
                "Aproxime-se de cada lampião apagado e aperte ESPAÇO. São nove ao todo.",
                "Quando todos brilharem, o círculo de pedras no alto do morro vai se abrir. Suba as escadas ao norte.",
            ],
            after: vec!["O círculo de pedras desperta! Vá, Lio. A Chama confia em você."],
        },
        Npc {
            actor: Actor::new("merchant", 21.5, 26.7, 2.0, 2.5),
            name: "Bento",
            lines: vec!["Sem os lampiões ninguém compra nada... nem eu vendo!", "Dizem que brasas da Chama se escondem pela vila. Procure atrás das casas."],
            after: vec!["Ah, que luz bonita! Os negócios vão voltar."],
        },
        Npc {
            actor: zaira,
            name: "Zaira",
            lines: vec!["Enquanto a fogueira dançar, eu danço também!", "Olhe o píer do lago. Vi algo brilhando por lá."],
            after: vec!["A vila inteira está brilhando. Que noite!"],
        },
        Npc {
            actor: Actor::new("guard", 30.2, 28.6, 2.0, 1.5),
            name: "Tobias",
            lines: vec!["Fiquei de guarda na torre a noite toda.", "Use Q e E para girar a câmera, e a roda do mouse para o zoom. Ajuda a achar os cantos escondidos."],
            after: vec!["Bom trabalho, aprendiz."],
        },
        Npc {
            actor: Actor::new("mage", 24.6, 9.0, 5.0, 0.4),
            name: "Ravi",
            lines: vec!["Este é o Círculo do Amanhecer. Ele só desperta quando a vila inteira brilha."],
            after: vec!["O círculo está aberto! Pise no centro dele."],
        },
    ];

    let mut lv = Level::empty(0, "Vila Sunshade", "O crepúsculo que não termina", w);
    lv.sprites = sprites;
    lv.spawn = Vec3::new(26.5, 2.0, 37.5);
    lv.time_start = 18.2;
    lv.time_speed = 0.035;
    lv.ambience = Ambience::Town;
    lv.lamps = lamps;
    lv.npcs = npcs;
    lv.embers = embers;
    lv.portal = Vec3::new(26.5, 6.0, 6.5);
    lv.signs = vec![Sign { pos: Vec3::new(29.3, 2.0, 33.4), text: "PRAÇA DE SUNSHADE. Ao norte: o Círculo do Amanhecer. Ao leste: o lago." }];
    lv.chimneys = chimneys;
    lv.campfire = Some(campfire);
    lv.door_lights = door_lights;
    lv.trees = trees;
    lv.fireflies = fireflies;
    lv.intro = vec![("Mestra Odila", "Lio! Venha cá, depressa!")];
    lv.center = Vec3::new(26.0, 2.0, 26.0);
    lv.radius = 46.0;
    lv
}

// ------------------------------------------------------------------ II. forest

fn forest(sheet: &SpriteSheet) -> Level {
    const MAP: usize = 56;
    let mut w = World::new(MAP, MAP);
    w.cliff_tile = MOSS_STONE;
    let main_path: &[(f32, f32)] = &[(28.0, 54.0), (28.0, 45.0), (22.5, 38.5), (24.0, 30.0), (28.5, 24.0), (28.5, 9.0)];
    let branches: &[[(f32, f32); 2]] = &[[(22.5, 38.5), (12.0, 35.0)], [(28.0, 45.0), (43.0, 42.0)], [(28.5, 24.0), (43.0, 19.0)]];
    let clearings = [(12.0, 35.0, 4.6), (43.0, 42.0, 4.4), (43.0, 19.0, 4.6), (28.5, 8.0, 5.0), (28.0, 51.0, 3.0)];
    let path_r = 1.7;

    let mut walk = vec![false; MAP * MAP];
    let mut path_cell = vec![false; MAP * MAP];
    for z in 0..MAP {
        for x in 0..MAP {
            let p = (x as f32 + 0.5, z as f32 + 0.5);
            let mut dp = f32::MAX;
            for s in main_path.windows(2) {
                dp = dp.min(dist_seg(p, s[0], s[1]));
            }
            for b in branches {
                dp = dp.min(dist_seg(p, b[0], b[1]));
            }
            let wob = (p.0 * 0.7).sin() * 0.25 + (p.1 * 0.53).cos() * 0.25;
            let on_path = dp < path_r + wob;
            let in_clear = clearings.iter().any(|&(cx, cz, r)| ((p.0 - cx).powi(2) + (p.1 - cz).powi(2)).sqrt() < r + wob);
            walk[z * MAP + x] = on_path || in_clear;
            path_cell[z * MAP + x] = dp < 0.9;
        }
    }
    for z in 0..MAP {
        for x in 0..MAP {
            let i = z * MAP + x;
            let (fx, fz) = (x as f32, z as f32);
            let edge = x < 2 || z < 2 || x >= MAP - 2 || z >= MAP - 2;
            if walk[i] && !edge {
                let s = if path_cell[i] { Surface::Path } else { Surface::Forest };
                w.set(x, z, 2, s);
            } else {
                let hn = hash_f(x as i32 / 3, z as i32 / 3, 41);
                let h = if hn > 0.75 { 4 } else if hn > 0.4 { 3 } else { 2 };
                w.set(x, z, if edge { 2 } else { h }, Surface::Forest);
                w.solid[i] = true;
                let _ = (fx, fz);
            }
        }
    }
    // shrine plateau
    for z in 3..13 {
        for x in 22..36 {
            let (dx, dz) = (x as f32 + 0.5 - 28.5, z as f32 + 0.5 - 8.0);
            let r = (dx * dx + dz * dz).sqrt();
            if r < 4.2 && !w.solid[z * MAP + x] {
                w.set(x, z, 3, if r < 1.2 { Surface::Rune } else { Surface::Cobble });
            }
        }
    }
    // a stream crossing the forest, with a plank bridge on the main path
    for x in 0..MAP {
        let zc = 30.5 + (x as f32 * 0.25).sin() * 1.4;
        for z in 0..MAP {
            let d = (z as f32 + 0.5 - zc).abs();
            if d < 1.3 {
                let i = z * MAP + x;
                let on_bridge = (x as i32 - 24).abs() <= 1 && walk[i];
                if on_bridge {
                    w.set(x, z, 2, Surface::Plank);
                } else {
                    w.set(x, z, 1, Surface::Sand);
                    w.solid[i] = true;
                }
            } else if d < 2.0 && w.solid[z * MAP + x] {
                w.set(x, z, 2, Surface::Sand);
            }
        }
    }
    // west clearing pond
    for z in 30..42 {
        for x in 4..12 {
            let e = ((x as f32 + 0.5 - 8.0) / 2.6).powi(2) + ((z as f32 + 0.5 - 37.5) / 1.8).powi(2);
            if e < 1.0 {
                w.set(x, z, 1, Surface::Sand);
                w.solid[z * MAP + x] = true;
            }
        }
    }

    let mut mb = MeshBuilder::default();
    // bridge rails
    let bz0 = (0..MAP).find(|&z| w.surf(24, z as i32) == Some(Surface::Plank)).unwrap_or(29) as f32;
    let bz1 = (0..MAP).rev().find(|&z| w.surf(24, z as i32) == Some(Surface::Plank)).unwrap_or(31) as f32 + 1.0;
    for x in [22.85f32, 25.95] {
        mb.cuboid(Vec3::new(x, 2.0, bz0), Vec3::new(0.2, 0.9, bz1 - bz0), LOG, LOG, 1.0);
        w.blockers.push([x - 0.05, bz0, x + 0.25, bz1]);
    }
    // seed altars and the shrine stones
    for &(cx, cz, _) in &clearings[..3] {
        mb.cuboid(Vec3::new(cx - 0.5, 2.0, cz - 0.5), Vec3::new(1.0, 0.7, 1.0), MOSS_STONE, MOSS_STONE, 1.0);
        w.blockers.push([cx - 0.5, cz - 0.5, cx + 0.5, cz + 0.5]);
    }
    for k in 0..7 {
        let a = k as f32 / 7.0 * std::f32::consts::TAU + 0.3;
        let (px, pz) = (28.5 + a.cos() * 3.2 - 0.5, 8.0 + a.sin() * 2.9 - 0.5);
        if pz > 9.5 && (px + 0.5 - 28.5).abs() < 1.6 {
            continue; // entrance
        }
        let hgt = 2.0 + hash_f(k, 0, 3) * 1.6;
        mb.cuboid(Vec3::new(px, 3.0, pz), Vec3::new(1.0, hgt, 1.0), MOSS_STONE, MOSS_STONE, 1.0);
        w.blockers.push([px, pz, px + 1.0, pz + 1.0]);
    }
    w.structures = mb;

    // decoration
    let mut rng = Rng::new(777);
    let mut sprites = Vec::new();
    let mut trees = Vec::new();
    for z in 0..MAP as i32 {
        for x in 0..MAP as i32 {
            let i = z as usize * MAP + x as usize;
            if !w.solid[i] || w.h(x, z).unwrap() < 2 {
                continue;
            }
            // one tree per cell on a jittered 2x2 lattice
            if (x + z * 3) % 2 != 0 && rng.chance(0.7) {
                continue;
            }
            let (px, pz) = (x as f32 + rng.range(0.15, 0.85), z as f32 + rng.range(0.15, 0.85));
            let pos = Vec3::new(px, w.h(x, z).unwrap() as f32, pz);
            let near_walk = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| w.in_bounds(x + dx, z + dz) && !w.solid[(z + dz) as usize * MAP + (x + dx) as usize]);
            // just south of a trail (between it and the camera) only low bushes grow
            let open_north = (1..=2).any(|k| w.in_bounds(x, z - k) && !w.solid[(z - k) as usize * MAP + x as usize] && w.h(x, z - k).unwrap_or(0) >= 2);
            if open_north {
                let p2 = pos + Vec3::new(0.0, 0.0, rng.range(-0.2, 0.2));
                sprites.push(make_sprite(sheet, if rng.chance(0.5) { "bush0" } else { "bush1" }, p2, rng.range(9.0, 11.0), rng.chance(0.5), [0.75, 0.9, 0.85], 0.0, 0.04));
                continue;
            }
            if rng.chance(0.62) {
                let n = format!("pine{}", rng.next_u32() % 2);
                let mut t = tint(&mut rng);
                t = [t[0] * 0.85, t[1] * 0.95, t[2]];
                sprites.push(make_sprite(sheet, &n, pos, rng.range(10.0, 12.5), rng.chance(0.5), t, 0.0, 0.05));
            } else {
                let n = ["oak0", "oak0", "oak3", "oak1"][rng.next_u32() as usize % 4];
                sprites.push(make_sprite(sheet, n, pos, rng.range(10.5, 12.5), rng.chance(0.5), tint(&mut rng), 0.0, 0.06));
            }
            if near_walk && rng.chance(0.5) {
                let p2 = pos + Vec3::new(rng.range(-0.4, 0.4), 0.0, rng.range(0.3, 0.6));
                sprites.push(make_sprite(sheet, if rng.chance(0.5) { "bush0" } else { "bush1" }, p2, 13.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.04));
            }
            trees.push(pos);
        }
    }
    let surf = [Surface::Forest];
    let mut glows = Vec::new();
    let mut n_glow = 0;
    for _ in 0..1600 {
        let (x, z) = (rng.range(2.0, 54.0), rng.range(2.0, 54.0));
        if !decor_ok(&w, x, z, &surf, 0.5) || w.solid[z as usize * MAP + x as usize] {
            continue;
        }
        let p = Vec3::new(x, w.height_at(x, z), z);
        let r = rng.f32();
        if r < 0.05 && n_glow < 26 {
            let v = rng.next_u32() % 2;
            sprites.push(make_sprite(sheet, &format!("glowshroom{v}"), p, 14.0, rng.chance(0.5), [1.0; 3], 2.2, 0.0));
            if n_glow % 3 == 0 {
                let col = if v == 0 { Vec3::new(0.35, 0.8, 1.0) } else { Vec3::new(0.75, 0.45, 1.0) };
                glows.push((p + Vec3::Y * 0.5, col, 4.0));
            }
            n_glow += 1;
        } else if r < 0.5 {
            sprites.push(make_sprite(sheet, &format!("tuft{}", rng.next_u32() % 3), p, 14.0, rng.chance(0.5), [0.8, 0.95, 0.9], 0.0, 0.1));
        } else if r < 0.58 {
            sprites.push(make_sprite(sheet, if rng.chance(0.5) { "flowers_blue" } else { "flowers_white" }, p, 12.0, rng.chance(0.5), [1.0; 3], 0.0, 0.1));
        } else if r < 0.6 {
            sprites.push(make_sprite(sheet, "mushroom", p, 14.0, false, [1.0; 3], 0.0, 0.0));
        }
    }
    for k in 0..16 {
        let a = k as f32 / 16.0 * std::f32::consts::TAU;
        let (x, z) = (8.0 + a.cos() * 3.0, 37.5 + a.sin() * 2.2);
        if decor_ok(&w, x, z, &[Surface::Forest, Surface::Sand], 0.2) {
            sprites.push(make_sprite(sheet, if k % 2 == 0 { "reed0" } else { "reed1" }, Vec3::new(x, w.height_at(x, z), z), 12.0, k % 3 == 0, [0.9, 1.0, 0.95], 0.0, 0.12));
        }
    }

    // thorn barrier in front of the shrine
    let tz = 15.2;
    let mut thorn_sprites = Vec::new();
    for k in 0..9 {
        let x = 25.6 + k as f32 * 0.75;
        thorn_sprites.push(make_sprite(sheet, &format!("thorns{}", k % 3), Vec3::new(x, 2.0, tz + (k % 2) as f32 * 0.3), 11.0, k % 2 == 0, [1.0; 3], 0.0, 0.03));
    }
    let thorns = Thorns { sprites: thorn_sprites, blocker: [24.0, tz - 0.5, 33.0, tz + 0.8], open: 0.0 };

    let lamps = vec![lamp_at(&w, 29.9, 48.0, false, true), lamp_at(&w, 20.9, 37.0, false, true), lamp_at(&w, 26.6, 26.0, false, true), lamp_at(&w, 30.2, 18.0, false, true)];
    for l in &lamps {
        w.blockers.push([l.pos.x - 0.18, l.pos.z - 0.18, l.pos.x + 0.18, l.pos.z + 0.18]);
    }
    let seeds = clearings[..3].iter().map(|&(cx, cz, _)| Pickup { pos: Vec3::new(cx, 2.7, cz), taken: false }).collect();
    let wt = [1.0, 1.0, 1.0];
    let wisps = vec![
        Wisp::new(14.0, 33.0, 2.3, 3.0, wt),
        Wisp::new(10.0, 32.5, 2.3, 3.0, wt),
        Wisp::new(41.0, 40.0, 2.3, 3.0, wt),
        Wisp::new(45.0, 44.0, 2.3, 3.0, wt),
        Wisp::new(36.0, 43.0, 2.3, 3.5, wt),
        Wisp::new(41.0, 17.5, 2.3, 3.0, wt),
        Wisp::new(45.0, 21.0, 2.3, 3.0, wt),
        Wisp::new(36.0, 21.5, 2.3, 3.0, wt),
        Wisp::new(23.0, 33.0, 2.3, 2.5, wt),
        Wisp::new(28.5, 12.0, 2.3, 2.0, wt),
    ];
    let embers = [(14.2, 38.4), (46.0, 40.0), (46.5, 18.2), (24.0, 41.5), (25.4, 6.4)].iter().map(|&(x, z)| pickup(&w, x, z)).collect();
    let fireflies = (0..70)
        .map(|_| {
            let (x, z) = (rng.range(6.0, 50.0), rng.range(4.0, 52.0));
            (Vec3::new(x, w.height_at(x, z).max(2.0) + rng.range(0.6, 2.6), z), rng.range(0.0, 6.28), rng.range(0.4, 0.9))
        })
        .collect();

    let mut lv = Level::empty(1, "Bosque dos Sussurros", "Onde as sombras caçam", w);
    lv.sprites = sprites;
    lv.spawn = Vec3::new(28.0, 2.0, 50.5);
    lv.time_start = 22.6;
    lv.time_speed = 0.0;
    lv.sky = SkyMod { sun: Vec3::new(1.0, 1.15, 1.2), ambient: Vec3::new(1.35, 1.6, 1.6), horizon: Vec3::new(0.6, 0.9, 0.9), fog: 0.007, exposure: 1.45, eclipse: 0.0 };
    lv.cam_pitch = 36f32.to_radians();
    lv.cam_dist = 32.0;
    lv.ambience = Ambience::Forest;
    lv.lamps = lamps;
    lv.seeds = seeds;
    lv.wisps = wisps;
    lv.embers = embers;
    lv.thorns = Some(thorns);
    lv.portal = Vec3::new(28.5, 3.0, 8.0);
    lv.trees = trees;
    lv.glows = glows;
    lv.fireflies = fireflies;
    lv.signs = vec![];
    lv.intro = vec![
        ("Lio", "O círculo me trouxe ao Bosque dos Sussurros... está tão escuro."),
        ("Mestra Odila", "(Uma voz ecoa da lanterna) Lio, as Sementes de Luz foram roubadas pelas sombras. São três, espalhadas pelas clareiras."),
        ("Mestra Odila", "Os espectros temem a Chama. Aperte F para soltar um CLARÃO que os dissipa. Ele precisa de alguns segundos para recarregar."),
        ("Mestra Odila", "Acenda os lampiões do caminho: eles protegem você e guardam o seu progresso."),
    ];
    lv.npcs = vec![];
    lv
}

// ------------------------------------------------------------------ III. desert

fn desert(sheet: &SpriteSheet) -> Level {
    const MAP: usize = 56;
    let mut w = World::new(MAP, MAP);
    w.cliff_tile = SANDSTONE;
    w.step_tile = SAND;
    let c = MAP as f32 / 2.0;
    for z in 0..MAP {
        for x in 0..MAP {
            let (fx, fz) = (x as f32 + 0.5, z as f32 + 0.5);
            let r = (fx - c).abs().max((fz - c).abs()) / c;
            let wob = (fx * 0.31).sin() * 0.03 + (fz * 0.43 + 0.7).sin() * 0.03;
            let d = r + wob;
            let dune = ((fx * 0.16).sin() + (fz * 0.21 + fx * 0.07).cos()) * 0.5 + hash_f(x as i32 / 4, z as i32 / 4, 5) * 0.4;
            let h = if d > 0.96 { 0 } else if d > 0.9 { 1 } else if dune > 0.75 { 3 } else { 2 };
            w.set(x, z, h, Surface::Sand);
        }
    }
    // oasis
    for z in 0..MAP {
        for x in 0..MAP {
            let e = ((x as f32 + 0.5 - 12.0) / 4.2).powi(2) + ((z as f32 + 0.5 - 41.0) / 3.4).powi(2);
            if e < 1.0 {
                w.set(x, z, 1, Surface::Sand);
            } else if e < 2.6 {
                w.set(x, z, 2, if e < 1.8 { Surface::Grass } else { Surface::Sand });
            }
        }
    }
    // courtyard x 18..38, z 20..35, flat flagstones
    for z in 19..36 {
        for x in 17..40 {
            w.set(x, z, 2, Surface::SandFloor);
        }
    }
    // approach from the south
    for z in 36..52 {
        for x in 26..31 {
            w.set(x, z, 2, if (27..30).contains(&x) { Surface::SandFloor } else { Surface::Sand });
        }
    }
    // the temple sits on a sheer platform: keep the dunes around it low
    for z in 1..21 {
        for x in 15..42 {
            if w.h(x, z).unwrap_or(0) > 2 {
                w.set(x as usize, z as usize, 2, Surface::Sand);
            }
        }
    }
    // temple platform + stairs
    for z in 4..17 {
        for x in 19..38 {
            w.set(x, z, 4, Surface::SandFloor);
        }
    }
    for x in 26..31 {
        w.set(x, 17, 3, Surface::SandFloor);
        w.set(x, 18, 2, Surface::SandFloor);
    }
    let plates = vec![(22, 24), (34, 24), (28, 29)];
    for &(x, z) in &plates {
        w.set(x as usize, z as usize, 2, Surface::Plate);
    }

    let mut mb = MeshBuilder::default();
    // courtyard walls (low, 1.6 high) with a south opening and the north gate opening
    let wall = |mb: &mut MeshBuilder, w: &mut World, x0: i32, z0: i32, x1: i32, z1: i32| {
        for z in z0..=z1 {
            for x in x0..=x1 {
                let hh = 1.4 + hash_f(x, z, 9) * 0.5;
                pillar(mb, w, x as f32, z as f32, 1.0, 1.0, 2.0, hh, SAND_FLOOR, SANDSTONE);
            }
        }
    };
    wall(&mut mb, &mut w, 17, 35, 26, 35);
    wall(&mut mb, &mut w, 31, 35, 39, 35);
    wall(&mut mb, &mut w, 17, 19, 25, 19);
    wall(&mut mb, &mut w, 31, 19, 39, 19);
    wall(&mut mb, &mut w, 17, 20, 17, 34);
    wall(&mut mb, &mut w, 39, 20, 39, 34);
    // pillars (fixed obstacles) - the one at (25,28) stops a block exactly where it is needed
    let pillars = vec![(25, 28), (31, 30), (20, 31), (36, 31), (27, 22)];
    for &(x, z) in &pillars {
        pillar(&mut mb, &mut w, x as f32 + 0.1, z as f32 + 0.1, 0.8, 0.8, 2.0, 2.6, GOLD_RUNE, SANDSTONE);
    }
    // obelisks flanking the stairs (also stop anyone climbing around the gate)
    for &(x, z) in &[(25, 17), (25, 18), (31, 17), (31, 18)] {
        pillar(&mut mb, &mut w, x as f32, z as f32, 1.0, 1.0, 2.0, if z == 17 { 3.4 } else { 2.2 }, GOLD_RUNE, SANDSTONE);
    }
    // temple: four columns, a lintel roof and rune walls
    for (x, z) in [(24.0, 8.0), (31.2, 8.0), (24.0, 12.6), (31.2, 12.6)] {
        pillar(&mut mb, &mut w, x, z, 0.8, 0.8, 4.0, 4.0, SANDSTONE, SANDSTONE);
    }
    mb.cuboid(Vec3::new(23.4, 8.0, 7.4), Vec3::new(9.2, 0.8, 6.4), SAND_FLOOR, SANDSTONE, 1.0);
    mb.stepped_roof((24.0, 8.0, 32.0, 13.4), 8.8, SANDSTONE);
    mb.grid(Vec3::new(24.0, 4.0, 7.0), Vec3::X * 8.0, Vec3::Y * 4.0, 8, 4, Vec3::Z, 1.0, true, |i, j| if j == 2 && (i == 2 || i == 5) { (GOLD_RUNE, 2.4) } else { (SANDSTONE, 0.0) });
    mb.cuboid(Vec3::new(24.0, 4.0, 6.0), Vec3::new(8.0, 4.0, 1.0), SAND_FLOOR, SANDSTONE, 0.9);
    w.blockers.push([24.0, 6.0, 32.0, 7.6]);
    // ruined walls in the dunes
    for &(x, z, sx, sz, h) in &[(8.0, 14.0, 4.0, 1.0, 2.0), (8.0, 15.0, 1.0, 3.0, 1.5), (44.0, 12.0, 1.0, 5.0, 2.2), (45.0, 16.0, 3.0, 1.0, 1.2), (43.0, 30.0, 4.0, 1.0, 1.6), (9.0, 24.0, 1.0, 3.0, 2.4)] {
        let base = w.height_at(x + 0.5, z + 0.5);
        pillar(&mut mb, &mut w, x, z, sx, sz, base, h, SAND_FLOOR, SANDSTONE);
    }
    w.structures = mb;

    let mut rng = Rng::new(4242);
    let mut sprites = Vec::new();
    let mut trees = Vec::new();
    for k in 0..9 {
        let a = k as f32 / 9.0 * std::f32::consts::TAU + 0.4;
        let (x, z) = (12.0 + a.cos() * 5.6, 41.0 + a.sin() * 4.4);
        if decor_ok(&w, x, z, &[Surface::Grass, Surface::Sand], 0.3) {
            let p = Vec3::new(x, w.height_at(x, z), z);
            sprites.push(make_sprite(sheet, &format!("palm{}", k % 2), p, 10.0, k % 3 == 0, tint(&mut rng), 0.0, 0.07));
            w.blockers.push([x - 0.3, z - 0.3, x + 0.3, z + 0.3]);
            trees.push(p);
        }
    }
    let mut placed = 0;
    for _ in 0..3000 {
        let (x, z) = (rng.range(3.0, 53.0), rng.range(3.0, 53.0));
        if !decor_ok(&w, x, z, &[Surface::Sand, Surface::Grass], 0.7) {
            continue;
        }
        if (x > 16.0 && x < 40.0 && z > 3.0 && z < 37.0) || ((x - 28.5).abs() < 3.5 && z > 35.0) {
            continue;
        }
        let p = Vec3::new(x, w.height_at(x, z), z);
        let r = rng.f32();
        if r < 0.18 && placed < 40 {
            sprites.push(make_sprite(sheet, &format!("cactus{}", rng.next_u32() % 3), p, 12.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.0));
            w.blockers.push([x - 0.3, z - 0.25, x + 0.3, z + 0.25]);
            placed += 1;
        } else if r < 0.28 {
            sprites.push(make_sprite(sheet, &format!("drybush{}", rng.next_u32() % 2), p, 14.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.05));
        } else if r < 0.55 {
            sprites.push(make_sprite(sheet, &format!("rubble{}", rng.next_u32() % 2), p, 14.0, rng.chance(0.5), tint(&mut rng), 0.0, 0.0));
        } else if r < 0.62 {
            sprites.push(make_sprite(sheet, if rng.chance(0.5) { "rock0" } else { "rock1" }, p, 12.0, rng.chance(0.5), [1.05, 0.92, 0.75], 0.0, 0.0));
            w.blockers.push([x - 0.4, z - 0.3, x + 0.4, z + 0.3]);
        }
    }
    for k in 0..14 {
        let a = k as f32 / 14.0 * std::f32::consts::TAU;
        let (x, z) = (12.0 + a.cos() * 4.3, 41.0 + a.sin() * 3.4);
        if decor_ok(&w, x, z, &[Surface::Grass, Surface::Sand], 0.1) {
            sprites.push(make_sprite(sheet, if k % 2 == 0 { "reed0" } else { "reed1" }, Vec3::new(x, w.height_at(x, z), z), 12.0, k % 3 == 0, [1.0; 3], 0.0, 0.12));
        }
    }
    sprites.push(make_sprite(sheet, "sign", Vec3::new(31.6, 2.0, 37.6), 16.0, false, [1.0; 3], 0.0, 0.0));
    w.blockers.push([31.3, 37.4, 31.9, 37.8]);

    let blocks = [(22, 27), (31, 27), (25, 32)]
        .iter()
        .map(|&c| Block { cell: c, start: c, from: (c.0 as f32, c.1 as f32), t: 1.0 })
        .collect();
    let gate = Gate { cells: vec![(26, 19), (27, 19), (28, 19), (29, 19), (30, 19)], base: 2.0, height: 3.2, sink: 0.0, open: false };
    let at = [1.0, 0.75, 0.45];
    let wisps = vec![Wisp::new(10.0, 20.0, 2.6, 4.0, at), Wisp::new(46.0, 24.0, 2.6, 4.0, at), Wisp::new(45.0, 44.0, 2.6, 4.0, at), Wisp::new(9.0, 9.0, 2.6, 3.0, at)];
    let embers = [(9.0, 44.0), (11.0, 16.5), (46.5, 14.0), (38.0, 21.0), (35.5, 10.5)].iter().map(|&(x, z)| pickup(&w, x, z)).collect();

    let mut lv = Level::empty(2, "Ruínas de Âmbar", "O templo do sol adormecido", w);
    lv.sprites = sprites;
    lv.spawn = Vec3::new(28.5, 2.0, 49.0);
    lv.time_start = 16.4;
    lv.time_speed = 0.012;
    lv.sky = SkyMod { sun: Vec3::new(1.12, 1.0, 0.85), ambient: Vec3::new(1.1, 1.0, 0.9), horizon: Vec3::new(1.1, 0.95, 0.8), fog: 0.0055, exposure: 1.0, eclipse: 0.0 };
    lv.ambience = Ambience::Desert;
    lv.blocks = blocks;
    lv.plates = plates;
    lv.pillars = pillars;
    lv.gate = Some(gate);
    lv.wisps = wisps;
    lv.embers = embers;
    lv.portal = Vec3::new(28.0, 4.0, 10.4);
    lv.trees = trees;
    lv.signs = vec![Sign { pos: Vec3::new(31.6, 2.0, 37.6), text: "TRÊS PLACAS DO SOL DESPERTAM O PORTÃO. Empurre as pedras andando contra elas. Se ficar preso, aperte X para recomeçar o enigma." }];
    lv.intro = vec![
        ("Lio", "Areia até onde a vista alcança... e um templo adormecido."),
        ("Mestra Odila", "O Templo do Sol guarda o caminho até o Cume do Eclipse. O portão só abre quando as três placas do sol forem pressionadas."),
        ("Mestra Odila", "Empurre os blocos de pedra caminhando contra eles. Pense antes de empurrar: pedra não volta sozinha!"),
    ];
    lv.center = Vec3::new(28.0, 2.0, 28.0);
    lv.radius = 48.0;
    lv.cam_pitch = 34f32.to_radians();
    lv
}

// ------------------------------------------------------------------ IV. summit

fn summit(sheet: &SpriteSheet) -> Level {
    const MAP: usize = 46;
    let mut w = World::new(MAP, MAP);
    w.cliff_tile = DARK_STONE;
    w.step_tile = DARK_STONE;
    let c = MAP as f32 / 2.0;
    for z in 0..MAP {
        for x in 0..MAP {
            let (dx, dz) = (x as f32 + 0.5 - c, z as f32 + 0.5 - c);
            let r = (dx * dx + dz * dz).sqrt() + (dx.atan2(dz) * 5.0).sin() * 0.6;
            let (h, s) = if r > 21.0 {
                (0, Surface::DarkFloor)
            } else if r > 19.0 {
                (2, Surface::DarkFloor)
            } else if (r - 7.5).abs() < 0.55 {
                (3, Surface::Rune)
            } else {
                (3, Surface::DarkFloor)
            };
            w.set(x, z, h, s);
        }
    }
    // central dais (boss)
    for z in 0..MAP {
        for x in 0..MAP {
            let (dx, dz) = (x as f32 + 0.5 - c, z as f32 + 0.5 - c);
            if dx * dx + dz * dz < 2.6 * 2.6 {
                w.set(x, z, 4, Surface::Rune);
                w.solid[z * MAP + x] = true;
            }
        }
    }
    let mut mb = MeshBuilder::default();
    let mut rng = Rng::new(31337);
    let mut sprites = Vec::new();
    for k in 0..12 {
        let a = k as f32 / 12.0 * std::f32::consts::TAU + 0.13;
        let (px, pz) = (c + a.cos() * 15.0 - 0.6, c + a.sin() * 15.0 - 0.6);
        if (a.sin() > 0.9) && (px - c).abs() < 3.0 {
            continue; // keep the entrance free
        }
        let h = if k % 3 == 0 { 1.2 + rng.range(0.0, 0.8) } else { 3.5 + rng.range(0.0, 2.5) };
        pillar(&mut mb, &mut w, px, pz, 1.2, 1.2, 3.0, h, DARK_STONE, DARK_STONE);
        if k % 3 == 0 {
            sprites.push(make_sprite(sheet, &format!("darkrubble{}", k % 2), Vec3::new(px + 1.8, 3.0, pz + 0.4), 13.0, k % 2 == 0, [1.0; 3], 0.0, 0.0));
        }
    }
    // rune walls on the dais
    mb.cuboid(Vec3::new(c - 1.5, 4.0, c - 1.5), Vec3::new(3.0, 0.5, 3.0), RUNE, DARK_STONE, 1.0);
    w.structures = mb;
    for _ in 0..140 {
        let (x, z) = (rng.range(4.0, 42.0), rng.range(4.0, 42.0));
        let r = ((x - c).powi(2) + (z - c).powi(2)).sqrt();
        if r > 17.5 || r < 4.0 || !decor_ok(&w, x, z, &[Surface::DarkFloor], 0.4) {
            continue;
        }
        if rng.chance(0.3) {
            sprites.push(make_sprite(sheet, &format!("darkrubble{}", rng.next_u32() % 2), Vec3::new(x, 3.0, z), 15.0, rng.chance(0.5), [1.0; 3], 0.0, 0.0));
        } else if rng.chance(0.3) {
            sprites.push(make_sprite(sheet, &format!("tuft{}", rng.next_u32() % 3), Vec3::new(x, 3.0, z), 14.0, rng.chance(0.5), [0.55, 0.45, 0.75], 0.0, 0.1));
        }
    }
    let braziers: Vec<Brazier> = (0..4)
        .map(|k| {
            let a = std::f32::consts::FRAC_PI_4 + k as f32 * std::f32::consts::FRAC_PI_2;
            Brazier { pos: Vec3::new(c + a.cos() * 10.5, 3.0, c + a.sin() * 10.5), lit: false, charge: 0.0 }
        })
        .collect();
    for b in &braziers {
        w.blockers.push([b.pos.x - 0.45, b.pos.z - 0.3, b.pos.x + 0.45, b.pos.z + 0.3]);
    }

    let mut lv = Level::empty(3, "Cume do Eclipse", "A última chama", w);
    lv.sprites = sprites;
    lv.spawn = Vec3::new(c, 3.0, 39.5);
    lv.time_start = 0.6;
    lv.time_speed = 0.0;
    lv.sky = SkyMod { sun: Vec3::new(1.5, 0.6, 1.7), ambient: Vec3::new(1.6, 1.05, 1.9), horizon: Vec3::new(1.4, 0.6, 1.5), fog: 0.009, exposure: 1.5, eclipse: 1.0 };
    lv.cam_pitch = 35f32.to_radians();
    lv.cam_dist = 40.0;
    lv.glows = (0..6)
        .map(|k| {
            let a = k as f32 / 6.0 * std::f32::consts::TAU;
            (Vec3::new(c + a.cos() * 7.5, 3.6, c + a.sin() * 7.5), Vec3::new(0.7, 0.4, 1.0), 6.0)
        })
        .collect();
    lv.ambience = Ambience::Summit;
    lv.braziers = braziers;
    lv.boss_home = Some(Vec3::new(c, 4.5, c));
    lv.portal = Vec3::new(c, 3.0, c);
    lv.intro = vec![
        ("Lio", "O Cume do Eclipse... o céu inteiro está devorado."),
        ("Devorador de Sóis", "UMA FAGULHA. VOCÊ VEIO ATÉ MIM SÓ COM UMA FAGULHA?"),
        ("Mestra Odila", "Lio, os quatro braseiros! Fique perto de cada um e SEGURE ESPAÇO para acendê-los. Cada chama vai ferir o Devorador."),
        ("Mestra Odila", "Desvie dos orbes e das poças de sombra. Use o CLARÃO (F) para dissipar o que chegar perto!"),
    ];
    lv.center = Vec3::new(c, 3.0, c);
    lv.radius = 34.0;
    lv
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Flood fill over walkable positions (0.5 grid) from the spawn.
    fn reachable(lv: &Level) -> Vec<Vec3> {
        let w = &lv.world;
        let step = 0.5;
        let (nx, nz) = ((w.w as f32 / step) as i32, (w.d as f32 / step) as i32);
        let mut seen = vec![false; (nx * nz) as usize];
        let mut out = Vec::new();
        let mut q = VecDeque::new();
        let s = ((lv.spawn.x / step).round() as i32, (lv.spawn.z / step).round() as i32);
        assert!(w.can_stand(lv.spawn.x, lv.spawn.z, w.height_at(lv.spawn.x, lv.spawn.z), 0.3), "spawn not standable in {}", lv.name);
        q.push_back(s);
        seen[(s.1 * nx + s.0) as usize] = true;
        while let Some((x, z)) = q.pop_front() {
            let p = Vec3::new(x as f32 * step, 0.0, z as f32 * step);
            let h = w.height_at(p.x, p.z);
            out.push(Vec3::new(p.x, h, p.z));
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (ax, az) = (x + dx, z + dz);
                if ax < 0 || az < 0 || ax >= nx || az >= nz || seen[(az * nx + ax) as usize] {
                    continue;
                }
                let np = Vec3::new(ax as f32 * step, 0.0, az as f32 * step);
                if w.can_stand(np.x, np.z, h, 0.3) {
                    seen[(az * nx + ax) as usize] = true;
                    q.push_back((ax, az));
                }
            }
        }
        out
    }

    fn near(pts: &[Vec3], p: Vec3, r: f32) -> bool {
        pts.iter().any(|q| (q.x - p.x).powi(2) + (q.z - p.z).powi(2) < r * r)
    }

    #[test]
    fn every_objective_is_reachable() {
        let sheet = crate::texture::build_sprite_sheet();
        for id in 0..LEVEL_COUNT {
            let mut lv = build(id, &sheet);
            // closed barriers must really keep the player from the exit
            if let Some(t) = &lv.thorns {
                lv.world.blockers.push(t.blocker);
                let pts = reachable(&lv);
                assert!(!near(&pts, lv.portal, 3.0), "{}: the thorns can be bypassed", lv.name);
            }
            if let Some(g) = &lv.gate {
                let cells: Vec<[f32; 4]> = g.cells.iter().map(|&(x, z)| [x as f32, z as f32, x as f32 + 1.0, z as f32 + 1.0]).collect();
                lv.world.blockers.extend(cells.iter().copied());
                let pts = reachable(&lv);
                assert!(!near(&pts, lv.portal, 3.0), "{}: the gate can be bypassed", lv.name);
                lv.world.blockers.retain(|b| !cells.contains(b));
            }
            // open every barrier the objectives will open
            if let Some(t) = &lv.thorns {
                let b = t.blocker;
                lv.world.blockers.retain(|x| *x != b);
            }
            let pts = reachable(&lv);
            for l in &lv.lamps {
                assert!(near(&pts, l.pos, 1.5), "{}: lamp at {:?} unreachable", lv.name, l.pos);
                if l.checkpoint {
                    let r = lv.world.free_spot_near(l.pos);
                    assert!(near(&pts, r, 0.5), "{}: respawn {:?} next to lamp {:?} is not on the walkable path", lv.name, r, l.pos);
                }
            }
            for e in &lv.embers {
                assert!(near(&pts, e.pos, 1.0), "{}: ember at {:?} unreachable", lv.name, e.pos);
            }
            for s in &lv.seeds {
                assert!(near(&pts, s.pos, 1.3), "{}: seed at {:?} unreachable", lv.name, s.pos);
            }
            for b in &lv.braziers {
                assert!(near(&pts, b.pos, 1.6), "{}: brazier unreachable", lv.name);
            }
            for n in &lv.npcs {
                assert!(near(&pts, n.actor.pos, 1.8), "{}: npc {} unreachable", lv.name, n.name);
            }
            for &(x, z) in &lv.plates {
                assert!(near(&pts, Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5), 0.6), "{}: plate unreachable", lv.name);
            }
            if lv.gate.is_none() && lv.boss_home.is_none() {
                assert!(near(&pts, lv.portal, 1.2), "{}: portal unreachable", lv.name);
            }
        }
    }
}
