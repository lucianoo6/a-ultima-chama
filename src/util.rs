//! Small shared helpers: RNG, hashing, tileable value noise, interpolation.

pub struct Rng(pub u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed.max(1))
    }
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    /// Uniform in [0, 1)
    pub fn f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f32() < p
    }
    pub fn pick<'a, T>(&mut self, s: &'a [T]) -> &'a T {
        &s[(self.next_u32() as usize) % s.len()]
    }
}

pub fn hash_u32(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1)
        ^ (y as u32).wrapping_mul(0x85EB_CA77)
        ^ seed.wrapping_mul(0xC2B2_AE3D);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h
}

/// Hash to [0, 1)
pub fn hash_f(x: i32, y: i32, seed: u32) -> f32 {
    (hash_u32(x, y, seed) & 0x00FF_FFFF) as f32 / 16_777_216.0
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Value noise that tiles with the given integer `period`.
pub fn vnoise(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let xf = x.floor();
    let yf = y.floor();
    let fx = x - xf;
    let fy = y - yf;
    let (xi, yi) = (xf as i32, yf as i32);
    let w = |v: i32| v.rem_euclid(period);
    let a = hash_f(w(xi), w(yi), seed);
    let b = hash_f(w(xi + 1), w(yi), seed);
    let c = hash_f(w(xi), w(yi + 1), seed);
    let d = hash_f(w(xi + 1), w(yi + 1), seed);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    lerp(lerp(a, b, sx), lerp(c, d, sx), sy)
}
