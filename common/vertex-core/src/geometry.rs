//! Triangle meshes and the primitive generators.
//!
//! The generators are ports of Three.js' geometries (`BoxGeometry`, `SphereGeometry`, `CylinderGeometry`,
//! `ConeGeometry`, `PlaneGeometry`, `TorusGeometry`) with the SAME vertex order: a scene stores only the deformed
//! vertex positions of a primitive and rebuilds its topology from `primType`, so a stored `mesh.positions` array
//! only fits if the generator lays its vertices out exactly as the web editor's does.

use std::f64::consts::PI;

use crate::math::Vec3;

/// An indexed triangle mesh in local space.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    /// Three indices per triangle.
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn position(&self, i: u32) -> Vec3 {
        let p = self.positions[i as usize];
        Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64)
    }

    /// Smooth vertex normals as Three.js' `computeVertexNormals` (the face normals, weighted by area, summed per
    /// vertex INDEX: vertices a generator duplicates along a seam keep a crease there, as on the web).
    pub fn vertex_normals(&self) -> Vec<[f32; 3]> {
        let mut acc = vec![Vec3::ZERO; self.positions.len()];
        for t in self.indices.chunks_exact(3) {
            let (a, b, c) = (self.position(t[0]), self.position(t[1]), self.position(t[2]));
            let n = (c - b).cross(a - b);
            for &i in t {
                if let Some(slot) = acc.get_mut(i as usize) {
                    *slot = *slot + n;
                }
            }
        }
        acc.into_iter()
            .map(|n| {
                let n = n.normalized();
                [n.x as f32, n.y as f32, n.z as f32]
            })
            .collect()
    }

    /// The local axis-aligned bounds `(min, max)`, `None` for an empty mesh.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let mut it = self.positions.iter();
        let first = it.next()?;
        let mut lo = [first[0], first[1], first[2]];
        let mut hi = lo;
        for p in it {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        Some((Vec3::new(lo[0] as f64, lo[1] as f64, lo[2] as f64), Vec3::new(hi[0] as f64, hi[1] as f64, hi[2] as f64)))
    }
}

/// The primitive kinds of the web editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Prim {
    Box,
    Sphere,
    Cylinder,
    Torus,
    Cone,
    Plane,
    Icosphere,
    Capsule,
    TorusKnot,
    Custom,
    Container,
}

impl Prim {
    /// The `primType` string of a stored object; an unknown one reads as a box (the web's `default` branch).
    pub fn parse(s: &str) -> Prim {
        match s {
            "sphere" => Prim::Sphere,
            "cylinder" => Prim::Cylinder,
            "torus" => Prim::Torus,
            "cone" => Prim::Cone,
            "plane" => Prim::Plane,
            "icosphere" => Prim::Icosphere,
            "capsule" => Prim::Capsule,
            "torusknot" => Prim::TorusKnot,
            "custom" => Prim::Custom,
            "container" => Prim::Container,
            _ => Prim::Box,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Prim::Box => "box",
            Prim::Sphere => "sphere",
            Prim::Cylinder => "cylinder",
            Prim::Torus => "torus",
            Prim::Cone => "cone",
            Prim::Plane => "plane",
            Prim::Icosphere => "icosphere",
            Prim::Capsule => "capsule",
            Prim::TorusKnot => "torusknot",
            Prim::Custom => "custom",
            Prim::Container => "container",
        }
    }

    /// The primitives the toolbar can add.
    pub const ADDABLE: [Prim; 5] = [Prim::Box, Prim::Sphere, Prim::Cylinder, Prim::Plane, Prim::Cone];

    /// Whether this generator reproduces the web's topology exactly (so stored deformed positions fit).
    pub fn is_exact(self) -> bool {
        matches!(self, Prim::Box | Prim::Sphere | Prim::Cylinder | Prim::Torus | Prim::Cone | Prim::Plane)
    }
}

/// How finely a primitive is tessellated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Detail {
    /// The web editor's resolution (what a stored deformed `mesh.positions` is laid out for).
    Full,
    /// A coarser tessellation for interactive display of an undeformed primitive.
    Display,
}

/// The base mesh of a primitive at `detail`. `Detail::Full` matches the web editor's `createBaseGeometry`.
/// Primitives without an exact port (capsule, torus knot, icosphere) get a stand-in of similar size.
pub fn primitive(prim: Prim, detail: Detail) -> Mesh {
    let full = detail == Detail::Full;
    let pick = |f: usize, d: usize| if full { f } else { d };
    match prim {
        Prim::Sphere => sphere(0.8, pick(48, 28), pick(48, 20)),
        Prim::Icosphere => sphere(0.85, pick(48, 28), pick(48, 20)),
        Prim::Cylinder => cylinder(0.5, 0.5, 1.5, pick(32, 28), pick(12, 1), false),
        Prim::Cone => cylinder(0.0, 0.6, 1.4, pick(36, 32), pick(16, 1), false),
        Prim::Torus => torus(0.7, 0.25, pick(32, 16), pick(64, 40)),
        Prim::Plane => plane(1.6, 1.6, pick(28, 1), pick(28, 1)),
        Prim::Capsule => cylinder(0.45, 0.45, 1.7, pick(32, 24), pick(12, 1), false),
        Prim::TorusKnot => torus(0.5, 0.16, pick(24, 12), pick(128, 48)),
        Prim::Container | Prim::Box | Prim::Custom => {
            let n = pick(12, 1);
            cuboid(1.0, 1.0, 1.0, n, n, n)
        }
    }
}

fn vertex_counts_equal(prim: Prim, positions: usize) -> bool {
    prim.is_exact() && primitive(prim, Detail::Full).vertex_count() == positions
}

/// Whether `positions` (a stored deformed vertex count) fits the web topology of `prim`.
pub fn fits_primitive(prim: Prim, positions: usize) -> bool {
    vertex_counts_equal(prim, positions)
}

/// The Three.js `BoxGeometry(width, height, depth, ws, hs, ds)`.
pub fn cuboid(width: f64, height: f64, depth: f64, ws: usize, hs: usize, ds: usize) -> Mesh {
    let mut m = Mesh::default();
    // (u, v, w) axis indices, udir, vdir, width, height, depth, gridX, gridY
    let faces: [(usize, usize, usize, f64, f64, f64, f64, f64, usize, usize); 6] = [
        (2, 1, 0, -1.0, -1.0, depth, height, width, ds, hs),
        (2, 1, 0, 1.0, -1.0, depth, height, -width, ds, hs),
        (0, 2, 1, 1.0, 1.0, width, depth, height, ws, ds),
        (0, 2, 1, 1.0, -1.0, width, depth, -height, ws, ds),
        (0, 1, 2, 1.0, -1.0, width, height, depth, ws, hs),
        (0, 1, 2, -1.0, -1.0, width, height, -depth, ws, hs),
    ];
    for (u, v, w, udir, vdir, pw, ph, pd, gx, gy) in faces {
        let (gx, gy) = (gx.max(1), gy.max(1));
        let base = m.positions.len() as u32;
        let (seg_w, seg_h) = (pw / gx as f64, ph / gy as f64);
        let (half_w, half_h, half_d) = (pw / 2.0, ph / 2.0, pd / 2.0);
        for iy in 0..=gy {
            let y = iy as f64 * seg_h - half_h;
            for ix in 0..=gx {
                let x = ix as f64 * seg_w - half_w;
                let mut p = [0.0f64; 3];
                p[u] = x * udir;
                p[v] = y * vdir;
                p[w] = half_d;
                m.positions.push([p[0] as f32, p[1] as f32, p[2] as f32]);
            }
        }
        let g1 = gx as u32 + 1;
        for iy in 0..gy as u32 {
            for ix in 0..gx as u32 {
                let a = base + ix + g1 * iy;
                let b = base + ix + g1 * (iy + 1);
                let c = base + (ix + 1) + g1 * (iy + 1);
                let d = base + (ix + 1) + g1 * iy;
                m.indices.extend_from_slice(&[a, b, d, b, c, d]);
            }
        }
    }
    m
}

/// The Three.js `SphereGeometry(radius, widthSegments, heightSegments)`.
pub fn sphere(radius: f64, ws: usize, hs: usize) -> Mesh {
    let (ws, hs) = (ws.max(3), hs.max(2));
    let mut m = Mesh::default();
    let mut grid: Vec<Vec<u32>> = Vec::with_capacity(hs + 1);
    for iy in 0..=hs {
        let v = iy as f64 / hs as f64;
        let mut row = Vec::with_capacity(ws + 1);
        for ix in 0..=ws {
            let u = ix as f64 / ws as f64;
            let phi = u * 2.0 * PI;
            let theta = v * PI;
            let x = -radius * phi.cos() * theta.sin();
            let y = radius * theta.cos();
            let z = radius * phi.sin() * theta.sin();
            row.push(m.positions.len() as u32);
            m.positions.push([x as f32, y as f32, z as f32]);
        }
        grid.push(row);
    }
    for iy in 0..hs {
        for ix in 0..ws {
            let a = grid[iy][ix + 1];
            let b = grid[iy][ix];
            let c = grid[iy + 1][ix];
            let d = grid[iy + 1][ix + 1];
            if iy != 0 {
                m.indices.extend_from_slice(&[a, b, d]);
            }
            if iy != hs - 1 {
                m.indices.extend_from_slice(&[b, c, d]);
            }
        }
    }
    m
}

/// The Three.js `CylinderGeometry(radiusTop, radiusBottom, height, radialSegments, heightSegments, openEnded)`;
/// `ConeGeometry(r, h, ...)` is `cylinder(0, r, h, ...)`.
pub fn cylinder(radius_top: f64, radius_bottom: f64, height: f64, rs: usize, hs: usize, open_ended: bool) -> Mesh {
    let (rs, hs) = (rs.max(3), hs.max(1));
    let mut m = Mesh::default();
    let half = height / 2.0;
    let mut grid: Vec<Vec<u32>> = Vec::with_capacity(hs + 1);
    for y in 0..=hs {
        let v = y as f64 / hs as f64;
        let radius = v * (radius_bottom - radius_top) + radius_top;
        let mut row = Vec::with_capacity(rs + 1);
        for x in 0..=rs {
            let theta = x as f64 / rs as f64 * 2.0 * PI;
            row.push(m.positions.len() as u32);
            m.positions.push([(radius * theta.sin()) as f32, (-v * height + half) as f32, (radius * theta.cos()) as f32]);
        }
        grid.push(row);
    }
    for x in 0..rs {
        for y in 0..hs {
            let a = grid[y][x];
            let b = grid[y + 1][x];
            let c = grid[y + 1][x + 1];
            let d = grid[y][x + 1];
            if radius_top > 0.0 || y != 0 {
                m.indices.extend_from_slice(&[a, b, d]);
            }
            if radius_bottom > 0.0 || y != hs - 1 {
                m.indices.extend_from_slice(&[b, c, d]);
            }
        }
    }
    if !open_ended {
        for (top, radius) in [(true, radius_top), (false, radius_bottom)] {
            if radius <= 0.0 {
                continue;
            }
            let sign = if top { 1.0 } else { -1.0 };
            let center_start = m.positions.len() as u32;
            for _ in 1..=rs {
                m.positions.push([0.0, (half * sign) as f32, 0.0]);
            }
            let center_end = m.positions.len() as u32;
            for x in 0..=rs {
                let theta = x as f64 / rs as f64 * 2.0 * PI;
                m.positions.push([(radius * theta.sin()) as f32, (half * sign) as f32, (radius * theta.cos()) as f32]);
            }
            for x in 0..rs as u32 {
                let c = center_start + x;
                let i = center_end + x;
                if top {
                    m.indices.extend_from_slice(&[i, i + 1, c]);
                } else {
                    m.indices.extend_from_slice(&[i + 1, i, c]);
                }
            }
        }
    }
    m
}

/// The Three.js `PlaneGeometry(width, height, ws, hs)`.
pub fn plane(width: f64, height: f64, ws: usize, hs: usize) -> Mesh {
    let (ws, hs) = (ws.max(1), hs.max(1));
    let mut m = Mesh::default();
    let (seg_w, seg_h) = (width / ws as f64, height / hs as f64);
    for iy in 0..=hs {
        let y = iy as f64 * seg_h - height / 2.0;
        for ix in 0..=ws {
            let x = ix as f64 * seg_w - width / 2.0;
            m.positions.push([x as f32, (-y) as f32, 0.0]);
        }
    }
    let g1 = ws as u32 + 1;
    for iy in 0..hs as u32 {
        for ix in 0..ws as u32 {
            let a = ix + g1 * iy;
            let b = ix + g1 * (iy + 1);
            let c = (ix + 1) + g1 * (iy + 1);
            let d = (ix + 1) + g1 * iy;
            m.indices.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }
    m
}

/// The Three.js `TorusGeometry(radius, tube, radialSegments, tubularSegments)`.
pub fn torus(radius: f64, tube: f64, radial: usize, tubular: usize) -> Mesh {
    let (radial, tubular) = (radial.max(3), tubular.max(3));
    let mut m = Mesh::default();
    for j in 0..=radial {
        for i in 0..=tubular {
            let u = i as f64 / tubular as f64 * 2.0 * PI;
            let v = j as f64 / radial as f64 * 2.0 * PI;
            let r = radius + tube * v.cos();
            m.positions.push([(r * u.cos()) as f32, (r * u.sin()) as f32, (tube * v.sin()) as f32]);
        }
    }
    let t1 = tubular as u32 + 1;
    for j in 1..=radial as u32 {
        for i in 1..=tubular as u32 {
            let a = t1 * j + i - 1;
            let b = t1 * (j - 1) + i - 1;
            let c = t1 * (j - 1) + i;
            let d = t1 * j + i;
            m.indices.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_has_the_web_vertex_and_triangle_counts() {
        // BoxGeometry(1, 1, 1, 12, 12, 12): 6 faces of 13 x 13 vertices, 12 x 12 x 2 triangles each.
        let m = primitive(Prim::Box, Detail::Full);
        assert_eq!(m.vertex_count(), 6 * 13 * 13);
        assert_eq!(m.triangle_count(), 6 * 12 * 12 * 2);
    }

    #[test]
    fn the_sphere_drops_the_degenerate_pole_triangles() {
        let m = primitive(Prim::Sphere, Detail::Full);
        assert_eq!(m.vertex_count(), 49 * 49);
        assert_eq!(m.triangle_count(), 48 * 48 * 2 - 2 * 48);
    }

    #[test]
    fn a_cone_has_no_top_cap() {
        let m = primitive(Prim::Cone, Detail::Full);
        // torso (36 + 1) x (16 + 1) + bottom cap (36 centres + 37 rim)
        assert_eq!(m.vertex_count(), 37 * 17 + 36 + 37);
    }

    #[test]
    fn every_triangle_index_is_in_range() {
        for p in [Prim::Box, Prim::Sphere, Prim::Cylinder, Prim::Torus, Prim::Cone, Prim::Plane, Prim::Capsule, Prim::TorusKnot, Prim::Icosphere] {
            for d in [Detail::Full, Detail::Display] {
                let m = primitive(p, d);
                assert!(m.indices.iter().all(|&i| (i as usize) < m.vertex_count()), "{p:?} {d:?}");
            }
        }
    }

    #[test]
    fn a_unit_box_has_unit_bounds_and_outward_normals() {
        let m = primitive(Prim::Box, Detail::Display);
        let (lo, hi) = m.bounds().expect("bounds");
        assert_eq!((lo, hi), (Vec3::new(-0.5, -0.5, -0.5), Vec3::new(0.5, 0.5, 0.5)));
        let n = m.vertex_normals();
        for (p, n) in m.positions.iter().zip(&n) {
            // Each vertex normal points away from the centre on its face.
            let d = p[0] * n[0] + p[1] * n[1] + p[2] * n[2];
            assert!(d > 0.0, "{p:?} {n:?}");
        }
    }

    #[test]
    fn stored_positions_fit_only_the_exact_topology() {
        assert!(fits_primitive(Prim::Box, 6 * 13 * 13));
        assert!(!fits_primitive(Prim::Box, 100));
        assert!(!fits_primitive(Prim::Capsule, 100));
    }
}
