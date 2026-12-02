//! A "diorama" camera: narrow field of view, tilted down, orbiting a target.
//! This is the core of the HD-2D look - a long lens makes the perspective gentle
//! while the pitch shows both the ground and the vertical faces of the world.

use glam::{Mat4, Vec3};

#[derive(Clone)]
pub struct Camera {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov_y: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
}

impl Camera {
    pub fn new(aspect: f32) -> Self {
        Self {
            target: Vec3::new(26.0, 2.0, 28.0),
            yaw: 0.0,
            pitch: 33f32.to_radians(),
            distance: 40.0,
            fov_y: 26f32.to_radians(),
            aspect,
            near: 1.0,
            far: 400.0,
        }
    }

    pub fn eye(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        self.target + Vec3::new(sy * cp, sp, cy * cp) * self.distance
    }

    pub fn view_proj(&self) -> Mat4 {
        let view = Mat4::look_at_rh(self.eye(), self.target, Vec3::Y);
        let proj = Mat4::perspective_rh(self.fov_y, self.aspect, self.near, self.far);
        proj * view
    }

    /// Horizontal direction the camera looks along (away from the viewer).
    pub fn forward_xz(&self) -> Vec3 {
        let f = self.target - self.eye();
        Vec3::new(f.x, 0.0, f.z).normalize_or_zero()
    }

    /// Horizontal screen-right vector.
    pub fn right_xz(&self) -> Vec3 {
        self.forward_xz().cross(Vec3::Y).normalize_or_zero()
    }

    /// Up vector used for sprite billboards. A camera looking down sees an upright
    /// sprite foreshortened (squashed), so sprites lean their top *away* from the
    /// camera until they almost face it. Their base stays planted on the ground.
    pub fn billboard_up(&self) -> Vec3 {
        let tilt = self.pitch * 0.85;
        (Vec3::Y * tilt.cos() + self.forward_xz() * tilt.sin()).normalize()
    }
}
