//! CPU particle system. Particles are drawn as camera-facing quads with a
//! premultiplied-alpha blend so one pipeline handles both glowing (additive)
//! and opaque-ish (smoke, leaves, dust) particles.

use crate::renderer::ParticleInstance;
use crate::util::Rng;
use glam::Vec3;

#[derive(Clone, Copy)]
pub struct Particle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub life: f32,
    pub max_life: f32,
    pub size0: f32,
    pub size1: f32,
    pub color0: [f32; 4],
    pub color1: [f32; 4],
    pub square: bool,
    pub additive: f32,
    pub intensity: f32,
    pub drag: f32,
    pub gravity: f32,
    pub sway: f32,
}

pub struct ParticleSystem {
    pub list: Vec<Particle>,
    pub rng: Rng,
}

impl ParticleSystem {
    pub fn new() -> Self {
        Self { list: Vec::with_capacity(2048), rng: Rng::new(0xBEEF) }
    }

    pub fn spawn(&mut self, p: Particle) {
        if self.list.len() < 6000 {
            self.list.push(p);
        }
    }

    pub fn update(&mut self, dt: f32, time: f32) {
        for p in &mut self.list {
            p.life -= dt;
            p.vel.y -= p.gravity * dt;
            p.vel *= (1.0 - p.drag * dt).max(0.0);
            let sway = (time * 2.0 + p.pos.y * 3.0 + p.max_life * 7.0).sin() * p.sway;
            p.pos += p.vel * dt + Vec3::new(sway * dt, 0.0, 0.0);
        }
        self.list.retain(|p| p.life > 0.0);
    }

    pub fn write(&self, out: &mut Vec<ParticleInstance>) {
        for p in &self.list {
            let t = 1.0 - (p.life / p.max_life).clamp(0.0, 1.0);
            let lerp = |a: f32, b: f32| a + (b - a) * t;
            // fade in quickly, fade out at the end
            let fade = (t * 8.0).min(1.0) * (1.0 - t).min(0.35) / 0.35;
            out.push(ParticleInstance {
                pos: p.pos.to_array(),
                size: lerp(p.size0, p.size1),
                color: [
                    lerp(p.color0[0], p.color1[0]),
                    lerp(p.color0[1], p.color1[1]),
                    lerp(p.color0[2], p.color1[2]),
                    lerp(p.color0[3], p.color1[3]) * fade.clamp(0.0, 1.0),
                ],
                params: [if p.square { 1.0 } else { 0.0 }, p.additive, p.intensity, 0.0],
            });
        }
    }
}
