//! Small 3D math: vectors, 4x4 matrices and the Euler (`XYZ`, Three.js' default order) rotations the scene format
//! stores. Everything is `f64`; the renderer narrows where it needs to.

use std::ops::{Add, Mul, Neg, Sub};

/// A 3D vector (or point).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vec3 {
    pub const ZERO: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 0.0 };
    pub const X: Vec3 = Vec3 { x: 1.0, y: 0.0, z: 0.0 };
    pub const Y: Vec3 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };
    pub const Z: Vec3 = Vec3 { x: 0.0, y: 0.0, z: 1.0 };

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn from_array(a: [f64; 3]) -> Self {
        Self::new(a[0], a[1], a[2])
    }

    pub fn to_array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }

    pub fn dot(self, o: Vec3) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    pub fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }

    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    /// The unit vector, or zero for a (near) zero vector.
    pub fn normalized(self) -> Vec3 {
        let l = self.length();
        if l < 1e-12 {
            Vec3::ZERO
        } else {
            self * (1.0 / l)
        }
    }

    pub fn lerp(self, o: Vec3, t: f64) -> Vec3 {
        self + (o - self) * t
    }
}

impl Add for Vec3 {
    type Output = Vec3;
    fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl Sub for Vec3 {
    type Output = Vec3;
    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

impl Mul<f64> for Vec3 {
    type Output = Vec3;
    fn mul(self, k: f64) -> Vec3 {
        Vec3::new(self.x * k, self.y * k, self.z * k)
    }
}

impl Neg for Vec3 {
    type Output = Vec3;
    fn neg(self) -> Vec3 {
        Vec3::new(-self.x, -self.y, -self.z)
    }
}

/// A row-major 4x4 matrix: `m[row][col]`, applied to column vectors (`M * v`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4(pub [[f64; 4]; 4]);

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    pub fn translation(t: Vec3) -> Mat4 {
        let mut m = Mat4::IDENTITY;
        m.0[0][3] = t.x;
        m.0[1][3] = t.y;
        m.0[2][3] = t.z;
        m
    }

    pub fn scaling(s: Vec3) -> Mat4 {
        let mut m = Mat4::IDENTITY;
        m.0[0][0] = s.x;
        m.0[1][1] = s.y;
        m.0[2][2] = s.z;
        m
    }

    pub fn rotation_x(a: f64) -> Mat4 {
        let (s, c) = a.sin_cos();
        Mat4([[1.0, 0.0, 0.0, 0.0], [0.0, c, -s, 0.0], [0.0, s, c, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    pub fn rotation_y(a: f64) -> Mat4 {
        let (s, c) = a.sin_cos();
        Mat4([[c, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    pub fn rotation_z(a: f64) -> Mat4 {
        let (s, c) = a.sin_cos();
        Mat4([[c, -s, 0.0, 0.0], [s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    /// Rotation of `angle` radians about the unit `axis`.
    pub fn rotation_axis(axis: Vec3, angle: f64) -> Mat4 {
        let a = axis.normalized();
        let (s, c) = angle.sin_cos();
        let t = 1.0 - c;
        Mat4([
            [t * a.x * a.x + c, t * a.x * a.y - s * a.z, t * a.x * a.z + s * a.y, 0.0],
            [t * a.x * a.y + s * a.z, t * a.y * a.y + c, t * a.y * a.z - s * a.x, 0.0],
            [t * a.x * a.z - s * a.y, t * a.y * a.z + s * a.x, t * a.z * a.z + c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// The rotation of Euler angles in Three.js' `XYZ` order (`R = Rx * Ry * Rz`).
    pub fn rotation_euler(e: Vec3) -> Mat4 {
        Mat4::rotation_x(e.x).mul(&Mat4::rotation_y(e.y)).mul(&Mat4::rotation_z(e.z))
    }

    /// `T * R * S`, as Three.js' `Matrix4.compose`.
    pub fn compose(position: Vec3, euler: Vec3, scale: Vec3) -> Mat4 {
        Mat4::translation(position).mul(&Mat4::rotation_euler(euler)).mul(&Mat4::scaling(scale))
    }

    pub fn mul(&self, o: &Mat4) -> Mat4 {
        let mut r = [[0.0; 4]; 4];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = (0..4).map(|k| self.0[i][k] * o.0[k][j]).sum();
            }
        }
        Mat4(r)
    }

    pub fn transpose(&self) -> Mat4 {
        let mut r = [[0.0; 4]; 4];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, cell) in row.iter_mut().enumerate() {
                *cell = self.0[j][i];
            }
        }
        Mat4(r)
    }

    /// The point `p` transformed (w = 1, no perspective divide).
    pub fn transform_point(&self, p: Vec3) -> Vec3 {
        let m = &self.0;
        Vec3::new(
            m[0][0] * p.x + m[0][1] * p.y + m[0][2] * p.z + m[0][3],
            m[1][0] * p.x + m[1][1] * p.y + m[1][2] * p.z + m[1][3],
            m[2][0] * p.x + m[2][1] * p.y + m[2][2] * p.z + m[2][3],
        )
    }

    /// The direction `d` transformed (w = 0).
    pub fn transform_dir(&self, d: Vec3) -> Vec3 {
        let m = &self.0;
        Vec3::new(
            m[0][0] * d.x + m[0][1] * d.y + m[0][2] * d.z,
            m[1][0] * d.x + m[1][1] * d.y + m[1][2] * d.z,
            m[2][0] * d.x + m[2][1] * d.y + m[2][2] * d.z,
        )
    }

    /// The full homogeneous product `M * [p, 1]`.
    pub fn transform_h(&self, p: Vec3) -> [f64; 4] {
        let m = &self.0;
        [
            m[0][0] * p.x + m[0][1] * p.y + m[0][2] * p.z + m[0][3],
            m[1][0] * p.x + m[1][1] * p.y + m[1][2] * p.z + m[1][3],
            m[2][0] * p.x + m[2][1] * p.y + m[2][2] * p.z + m[2][3],
            m[3][0] * p.x + m[3][1] * p.y + m[3][2] * p.z + m[3][3],
        ]
    }

    pub fn determinant3(&self) -> f64 {
        let m = &self.0;
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }

    /// The inverse of an affine matrix (last row `0 0 0 1`), `None` when singular.
    pub fn inverse_affine(&self) -> Option<Mat4> {
        let m = &self.0;
        let det = self.determinant3();
        if det.abs() < 1e-14 {
            return None;
        }
        let inv = 1.0 / det;
        let mut r = Mat4::IDENTITY;
        r.0[0][0] = (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * inv;
        r.0[0][1] = (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * inv;
        r.0[0][2] = (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv;
        r.0[1][0] = (m[1][2] * m[2][0] - m[1][0] * m[2][2]) * inv;
        r.0[1][1] = (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv;
        r.0[1][2] = (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * inv;
        r.0[2][0] = (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * inv;
        r.0[2][1] = (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * inv;
        r.0[2][2] = (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv;
        let t = Vec3::new(m[0][3], m[1][3], m[2][3]);
        let rt = r.transform_dir(t);
        r.0[0][3] = -rt.x;
        r.0[1][3] = -rt.y;
        r.0[2][3] = -rt.z;
        Some(r)
    }

    /// A view matrix looking from `eye` at `target`.
    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
        let f = (target - eye).normalized();
        let mut s = f.cross(up).normalized();
        if s.length() < 1e-9 {
            // Looking straight along `up`: pick any perpendicular.
            s = f.cross(Vec3::Z).normalized();
        }
        let u = s.cross(f);
        Mat4([
            [s.x, s.y, s.z, -s.dot(eye)],
            [u.x, u.y, u.z, -u.dot(eye)],
            [-f.x, -f.y, -f.z, f.dot(eye)],
            [0.0, 0.0, 0.0, 1.0],
        ])
    }

    /// An OpenGL-style perspective projection (clip z in `[-w, w]`).
    pub fn perspective(fov_y: f64, aspect: f64, near: f64, far: f64) -> Mat4 {
        let f = 1.0 / (fov_y / 2.0).tan();
        Mat4([
            [f / aspect, 0.0, 0.0, 0.0],
            [0.0, f, 0.0, 0.0],
            [0.0, 0.0, (far + near) / (near - far), 2.0 * far * near / (near - far)],
            [0.0, 0.0, -1.0, 0.0],
        ])
    }
}

/// The Euler angles (`XYZ` order) of a rotation matrix, as Three.js' `Euler.setFromRotationMatrix`.
pub fn euler_from_matrix(m: &Mat4) -> Vec3 {
    let r = &m.0;
    let y = r[0][2].clamp(-1.0, 1.0).asin();
    if r[0][2].abs() < 0.999_999_9 {
        Vec3::new((-r[1][2]).atan2(r[2][2]), y, (-r[0][1]).atan2(r[0][0]))
    } else {
        Vec3::new(r[2][1].atan2(r[1][1]), y, 0.0)
    }
}

/// An RGB colour from `#rrggbb` / `#rgb` (what the scene stores), `None` when it is not one.
pub fn parse_hex_color(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().strip_prefix('#')?;
    let digit = |c: char| c.to_digit(16).map(|d| d as u8);
    let cs: Vec<char> = h.chars().collect();
    match cs.len() {
        6 => {
            let b = |i: usize| Some(digit(cs[i])? * 16 + digit(cs[i + 1])?);
            Some([b(0)?, b(2)?, b(4)?])
        }
        3 => {
            let b = |i: usize| Some(digit(cs[i])? * 17);
            Some([b(0)?, b(1)?, b(2)?])
        }
        _ => None,
    }
}

/// `#rrggbb`.
pub fn hex_color(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn a_rotation_about_z_turns_x_into_y() {
        let m = Mat4::rotation_euler(Vec3::new(0.0, 0.0, std::f64::consts::FRAC_PI_2));
        assert!(close(m.transform_dir(Vec3::X), Vec3::Y));
    }

    #[test]
    fn compose_applies_scale_then_rotation_then_translation() {
        let m = Mat4::compose(Vec3::new(1.0, 2.0, 3.0), Vec3::new(0.0, 0.0, std::f64::consts::FRAC_PI_2), Vec3::new(2.0, 1.0, 1.0));
        assert!(close(m.transform_point(Vec3::X), Vec3::new(1.0, 4.0, 3.0)));
    }

    #[test]
    fn the_affine_inverse_undoes_the_matrix() {
        let m = Mat4::compose(Vec3::new(1.0, -2.0, 0.5), Vec3::new(0.3, -0.7, 1.1), Vec3::new(2.0, 0.5, 1.5));
        let inv = m.inverse_affine().expect("invertible");
        let p = Vec3::new(0.4, 0.9, -1.3);
        assert!(close(inv.transform_point(m.transform_point(p)), p));
    }

    #[test]
    fn euler_angles_survive_a_matrix_round_trip() {
        let e = Vec3::new(0.4, -0.8, 1.2);
        let back = euler_from_matrix(&Mat4::rotation_euler(e));
        assert!(close(e, back), "{back:?}");
    }

    #[test]
    fn a_rotation_about_an_axis_matches_the_axis_rotations() {
        let a = Mat4::rotation_axis(Vec3::Y, 0.7);
        let b = Mat4::rotation_y(0.7);
        assert!(close(a.transform_dir(Vec3::new(1.0, 2.0, 3.0)), b.transform_dir(Vec3::new(1.0, 2.0, 3.0))));
    }

    #[test]
    fn look_at_puts_the_target_in_front_of_the_camera() {
        let v = Mat4::look_at(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y);
        let p = v.transform_point(Vec3::ZERO);
        assert!(close(p, Vec3::new(0.0, 0.0, -5.0)));
    }

    #[test]
    fn colours_parse_and_print() {
        assert_eq!(parse_hex_color("#6ea8e6"), Some([0x6e, 0xa8, 0xe6]));
        assert_eq!(parse_hex_color("#fff"), Some([255, 255, 255]));
        assert_eq!(parse_hex_color("red"), None);
        assert_eq!(hex_color([1, 2, 255]), "#0102ff");
    }
}
