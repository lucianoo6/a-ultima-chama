//! Time-of-day: interpolates between hand-tuned keyframes to produce all the
//! lighting parameters the renderer needs (sun, ambient, sky, exposure...).

use crate::util::smoothstep;
use glam::Vec3;

#[derive(Clone, Copy)]
pub struct SkyState {
    pub sun_dir: Vec3, // direction *towards* the light
    pub sun_color: Vec3,
    pub sun_intensity: f32,
    pub sky_ambient: Vec3,
    pub ground_ambient: Vec3,
    pub ambient: f32,
    pub horizon: Vec3,
    pub zenith: Vec3,
    pub night: f32,
    pub exposure: f32,
    pub fog_density: f32,
}

struct Key {
    t: f32,
    sun: [f32; 3],
    sun_i: f32,
    sky: [f32; 3],
    ground: [f32; 3],
    amb: f32,
    horizon: [f32; 3],
    zenith: [f32; 3],
    night: f32,
    exposure: f32,
}

#[rustfmt::skip]
const KEYS: &[Key] = &[
    Key { t: 0.0,  sun: [0.50,0.60,1.00], sun_i: 0.55, sky: [0.20,0.26,0.50], ground: [0.10,0.11,0.22], amb: 0.38, horizon: [0.10,0.14,0.30], zenith: [0.02,0.03,0.10], night: 1.0, exposure: 1.0 },
    Key { t: 5.0,  sun: [0.50,0.60,1.00], sun_i: 0.55, sky: [0.22,0.28,0.52], ground: [0.11,0.12,0.24], amb: 0.40, horizon: [0.16,0.20,0.40], zenith: [0.04,0.06,0.16], night: 0.9, exposure: 1.0 },
    Key { t: 6.5,  sun: [1.00,0.62,0.36], sun_i: 1.70, sky: [0.55,0.52,0.72], ground: [0.38,0.30,0.28], amb: 0.60, horizon: [1.00,0.66,0.46], zenith: [0.36,0.50,0.86], night: 0.2, exposure: 1.05 },
    Key { t: 9.0,  sun: [1.00,0.94,0.82], sun_i: 2.30, sky: [0.55,0.72,1.00], ground: [0.42,0.40,0.34], amb: 0.60, horizon: [0.76,0.88,1.00], zenith: [0.26,0.50,0.95], night: 0.0, exposure: 1.00 },
    Key { t: 13.0, sun: [1.00,0.97,0.90], sun_i: 2.50, sky: [0.55,0.72,1.00], ground: [0.44,0.42,0.36], amb: 0.60, horizon: [0.78,0.90,1.00], zenith: [0.24,0.48,0.94], night: 0.0, exposure: 0.95 },
    Key { t: 16.5, sun: [1.00,0.86,0.66], sun_i: 2.30, sky: [0.58,0.68,0.95], ground: [0.45,0.38,0.30], amb: 0.60, horizon: [0.95,0.84,0.70], zenith: [0.28,0.48,0.90], night: 0.0, exposure: 1.00 },
    Key { t: 18.6, sun: [1.00,0.50,0.25], sun_i: 1.80, sky: [0.66,0.50,0.62], ground: [0.40,0.28,0.26], amb: 0.60, horizon: [1.00,0.52,0.34], zenith: [0.30,0.34,0.70], night: 0.3, exposure: 1.10 },
    Key { t: 20.0, sun: [0.62,0.42,0.80], sun_i: 0.90, sky: [0.34,0.28,0.55], ground: [0.20,0.16,0.28], amb: 0.60, horizon: [0.56,0.30,0.46], zenith: [0.10,0.12,0.32], night: 0.75, exposure: 1.05 },
    Key { t: 22.0, sun: [0.50,0.60,1.00], sun_i: 0.55, sky: [0.20,0.26,0.50], ground: [0.10,0.11,0.22], amb: 0.38, horizon: [0.10,0.14,0.30], zenith: [0.02,0.03,0.10], night: 1.0, exposure: 1.0 },
    Key { t: 24.0, sun: [0.50,0.60,1.00], sun_i: 0.55, sky: [0.20,0.26,0.50], ground: [0.10,0.11,0.22], amb: 0.38, horizon: [0.10,0.14,0.30], zenith: [0.02,0.03,0.10], night: 1.0, exposure: 1.0 },
];

fn lin(c: [f32; 3]) -> Vec3 {
    Vec3::new(c[0].powf(2.2), c[1].powf(2.2), c[2].powf(2.2))
}

pub fn sky_state(hour: f32) -> SkyState {
    let t = hour.rem_euclid(24.0);
    let mut i = 0;
    while i + 2 < KEYS.len() && KEYS[i + 1].t <= t {
        i += 1;
    }
    let (a, b) = (&KEYS[i], &KEYS[i + 1]);
    let f = ((t - a.t) / (b.t - a.t)).clamp(0.0, 1.0);
    let f = f * f * (3.0 - 2.0 * f);
    let mix3 = |x: [f32; 3], y: [f32; 3]| lin(x).lerp(lin(y), f);
    let mixf = |x: f32, y: f32| x + (y - x) * f;

    // Light direction: the sun arcs east->west (+x -> -x) and leans toward the camera (+z).
    // We cross-fade to a fixed moon direction at night so shadows swing smoothly.
    let ang = (t - 6.0) / 12.0 * std::f32::consts::PI;
    let sun = Vec3::new(ang.cos(), ang.sin().max(0.30), 0.55).normalize();
    let moon = Vec3::new(-0.45, 0.72, 0.50).normalize();
    let w_sun = smoothstep(4.5, 7.5, t) * (1.0 - smoothstep(17.5, 20.5, t));
    let dir = moon.lerp(sun, w_sun).normalize();

    SkyState {
        sun_dir: dir,
        sun_color: mix3(a.sun, b.sun),
        sun_intensity: mixf(a.sun_i, b.sun_i),
        sky_ambient: mix3(a.sky, b.sky),
        ground_ambient: mix3(a.ground, b.ground),
        ambient: mixf(a.amb, b.amb),
        horizon: mix3(a.horizon, b.horizon),
        zenith: mix3(a.zenith, b.zenith),
        night: mixf(a.night, b.night),
        exposure: mixf(a.exposure, b.exposure),
        fog_density: 0.0045,
    }
}
