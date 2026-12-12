//! The orbit camera of the viewport, behaving like Three.js' `OrbitControls` (left drag rotates, right drag pans,
//! the wheel dollies), looking at a target with Y up; the default view is the web editor's `[4, 4, 6]` at 50 degrees.

use crate::math::{Mat4, Vec3};

const MIN_DISTANCE: f64 = 0.2;
const MAX_DISTANCE: f64 = 400.0;
const MAX_PITCH: f64 = 89.9 * std::f64::consts::PI / 180.0;
const NEAR: f64 = 0.05;
const FAR: f64 = 1000.0;

/// The numpad view presets of the web editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewPreset {
    Front,
    Right,
    Top,
    Iso,
}

/// An orbit camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub target: Vec3,
    /// Rotation about Y, radians: 0 looks from +Z.
    pub yaw: f64,
    /// Elevation above the ground plane, radians.
    pub pitch: f64,
    pub distance: f64,
    /// Vertical field of view, degrees.
    pub fov: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Camera::from_eye(Vec3::new(4.0, 4.0, 6.0), Vec3::ZERO, 50.0)
    }
}

impl Camera {
    pub fn from_eye(eye: Vec3, target: Vec3, fov: f64) -> Camera {
        let d = eye - target;
        let distance = d.length().max(MIN_DISTANCE);
        Camera { target, yaw: d.x.atan2(d.z), pitch: (d.y / distance).clamp(-1.0, 1.0).asin().clamp(-MAX_PITCH, MAX_PITCH), distance, fov }
    }

    pub fn eye(&self) -> Vec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        self.target + Vec3::new(cp * sy, sp, cp * cy) * self.distance
    }

    pub fn view(&self) -> Mat4 {
        Mat4::look_at(self.eye(), self.target, Vec3::Y)
    }

    pub fn projection(&self, aspect: f64) -> Mat4 {
        Mat4::perspective(self.fov.to_radians(), aspect.max(1e-6), NEAR, FAR)
    }

    pub fn view_projection(&self, aspect: f64) -> Mat4 {
        self.projection(aspect).mul(&self.view())
    }

    /// The camera's right, up and forward unit vectors.
    pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let forward = (self.target - self.eye()).normalized();
        let right = forward.cross(Vec3::Y).normalized();
        let up = right.cross(forward);
        (right, up, forward)
    }

    /// Orbits by a mouse drag of `(dx, dy)` pixels in a viewport `height` pixels tall.
    pub fn orbit(&mut self, dx: f64, dy: f64, height: f64) {
        let k = std::f64::consts::TAU / height.max(1.0);
        self.yaw -= dx * k;
        self.pitch = (self.pitch + dy * k).clamp(-MAX_PITCH, MAX_PITCH);
    }

    /// Pans by a mouse drag of `(dx, dy)` pixels: the scene follows the pointer.
    pub fn pan(&mut self, dx: f64, dy: f64, height: f64) {
        let (right, up, _) = self.basis();
        let k = 2.0 * self.distance * (self.fov.to_radians() / 2.0).tan() / height.max(1.0);
        self.target = self.target + right * (-dx * k) + up * (dy * k);
    }

    /// Dollies by `notches` wheel notches (positive zooms in), as `OrbitControls`' `0.95 ^ zoomSpeed` per notch.
    pub fn zoom(&mut self, notches: f64) {
        self.distance = (self.distance * 0.95f64.powf(notches)).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    /// Centres on `target`, keeping the viewing direction and the distance.
    pub fn focus(&mut self, target: Vec3) {
        self.target = target;
    }

    /// Looks at `target` from the preset direction, at least 2 units away (the web's numpad views).
    pub fn set_preset(&mut self, preset: ViewPreset) {
        let dist = self.distance.max(2.0);
        let dir = match preset {
            ViewPreset::Front => Vec3::new(0.0, 0.0, 1.0),
            ViewPreset::Right => Vec3::new(1.0, 0.0, 0.0),
            ViewPreset::Top => Vec3::new(0.0, 1.0, 0.0),
            ViewPreset::Iso => Vec3::new(1.0, 1.0, 1.0).normalized(),
        };
        *self = Camera::from_eye(self.target + dir * dist, self.target, self.fov);
    }

    /// The world ray through pixel `(px, py)` of a `w` x `h` viewport: `(origin, unit direction)`.
    pub fn ray(&self, px: f64, py: f64, w: f64, h: f64) -> (Vec3, Vec3) {
        let (right, up, forward) = self.basis();
        let t = (self.fov.to_radians() / 2.0).tan();
        let nx = (2.0 * px / w.max(1.0) - 1.0) * t * (w / h.max(1.0));
        let ny = (1.0 - 2.0 * py / h.max(1.0)) * t;
        (self.eye(), (forward + right * nx + up * ny).normalized())
    }

    /// The pixel of world point `p` in a `w` x `h` viewport and its NDC depth, `None` behind the camera.
    pub fn project(&self, p: Vec3, w: f64, h: f64) -> Option<(f64, f64, f64)> {
        let c = self.view_projection(w / h.max(1.0)).transform_h(p);
        if c[3] <= NEAR * 0.5 {
            return None;
        }
        let (nx, ny, nz) = (c[0] / c[3], c[1] / c[3], c[2] / c[3]);
        Some(((nx * 0.5 + 0.5) * w, (0.5 - ny * 0.5) * h, nz))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_view_is_the_web_s() {
        let c = Camera::default();
        let e = c.eye();
        assert!((e - Vec3::new(4.0, 4.0, 6.0)).length() < 1e-9, "{e:?}");
        assert_eq!(c.fov, 50.0);
    }

    #[test]
    fn the_origin_projects_to_the_centre_of_the_viewport() {
        let c = Camera::default();
        let (x, y, _) = c.project(Vec3::ZERO, 800.0, 600.0).expect("visible");
        assert!((x - 400.0).abs() < 1e-6 && (y - 300.0).abs() < 1e-6);
    }

    #[test]
    fn a_ray_through_a_projected_point_passes_through_it() {
        let c = Camera::default();
        let p = Vec3::new(1.0, 0.5, -0.5);
        let (x, y, _) = c.project(p, 800.0, 600.0).expect("visible");
        let (o, d) = c.ray(x, y, 800.0, 600.0);
        let t = (p - o).dot(d);
        assert!((o + d * t - p).length() < 1e-6);
    }

    #[test]
    fn dragging_right_orbits_the_camera_left_and_the_pitch_is_clamped() {
        let mut c = Camera::default();
        let yaw = c.yaw;
        c.orbit(50.0, 0.0, 600.0);
        assert!(c.yaw < yaw);
        c.orbit(0.0, 100_000.0, 600.0);
        assert!(c.pitch <= MAX_PITCH + 1e-12);
        assert!(c.eye().y.is_finite());
    }

    #[test]
    fn panning_moves_the_target_with_the_pointer() {
        let mut c = Camera::default();
        let before = c.project(Vec3::ZERO, 800.0, 600.0).expect("p");
        c.pan(40.0, 0.0, 600.0);
        let after = c.project(Vec3::ZERO, 800.0, 600.0).expect("p");
        assert!((after.0 - before.0 - 40.0).abs() < 1.0, "{} {}", before.0, after.0);
    }

    #[test]
    fn zooming_in_shortens_the_distance_within_the_limits() {
        let mut c = Camera::default();
        let d = c.distance;
        c.zoom(1.0);
        assert!(c.distance < d);
        c.zoom(10_000.0);
        assert_eq!(c.distance, MIN_DISTANCE);
        c.zoom(-100_000.0);
        assert_eq!(c.distance, MAX_DISTANCE);
    }

    #[test]
    fn the_presets_look_along_the_axes() {
        let mut c = Camera::default();
        c.set_preset(ViewPreset::Top);
        assert!(c.eye().y > 1.9 && c.eye().x.abs() < 0.01);
        c.set_preset(ViewPreset::Front);
        assert!(c.eye().z > 1.9 && c.eye().y.abs() < 1e-6);
    }
}
