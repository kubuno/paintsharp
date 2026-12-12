//! The portable software renderer of the viewport: a z-buffered triangle rasteriser with near-plane clipping,
//! back-face culling and Lambert (+ a soft specular) shading, a depth-tested grid, and the overlays (selection
//! boxes, the transform gizmo, the corner axes). It paints into an RGBA [`Frame`] the window blits through its
//! canvas control; there is no GPU dependency and no platform type.

use std::collections::HashMap;
use std::sync::Arc;

use crate::camera::Camera;
use crate::geometry::{fits_primitive, primitive, Detail, Mesh, Prim};
use crate::math::{parse_hex_color, Mat4, Vec3};
use crate::scene::SceneObject;

/// The viewport background (a dark neutral, like the web editor's).
pub const BACKGROUND: [u8; 3] = [0x1e, 0x20, 0x26];
/// The selection / accent colour.
pub const ACCENT: [u8; 3] = [0xff, 0x9a, 0x2e];
/// The axis colours of the gizmos and the grid (X, Y, Z).
pub const AXIS_COLORS: [[u8; 3]; 3] = [[0xe5, 0x4b, 0x4b], [0x6c, 0xc4, 0x4a], [0x4b, 0x7b, 0xe5]];

/// An RGBA8 picture with a depth buffer.
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    /// Straight RGBA, row-major; every pixel is opaque.
    pub rgba: Vec<u8>,
    depth: Vec<f32>,
}

impl Frame {
    pub fn new(width: usize, height: usize) -> Frame {
        let (width, height) = (width.max(1), height.max(1));
        Frame { width, height, rgba: vec![255; width * height * 4], depth: vec![f32::INFINITY; width * height] }
    }

    /// Resizes (and clears) when the size changed.
    pub fn resize(&mut self, width: usize, height: usize) {
        let (width, height) = (width.max(1), height.max(1));
        if width != self.width || height != self.height {
            *self = Frame::new(width, height);
        }
    }

    pub fn clear(&mut self, rgb: [u8; 3]) {
        for px in self.rgba.chunks_exact_mut(4) {
            px[0] = rgb[0];
            px[1] = rgb[1];
            px[2] = rgb[2];
            px[3] = 255;
        }
        self.depth.fill(f32::INFINITY);
    }

    pub fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.width + x) * 4;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }

    fn blend(&mut self, x: i32, y: i32, rgb: [f32; 3], alpha: f32) {
        if x < 0 || y < 0 || x as usize >= self.width || y as usize >= self.height {
            return;
        }
        let i = (y as usize * self.width + x as usize) * 4;
        for (k, c) in rgb.iter().enumerate() {
            let dst = self.rgba[i + k] as f32;
            self.rgba[i + k] = (dst + (c * 255.0 - dst) * alpha).clamp(0.0, 255.0) as u8;
        }
    }

    /// A filled disc (screen space, no depth).
    pub fn fill_disc(&mut self, cx: f32, cy: f32, r: f32, rgb: [u8; 3], alpha: f32) {
        let c = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0];
        for y in (cy - r - 1.0).floor() as i32..=(cy + r + 1.0).ceil() as i32 {
            for x in (cx - r - 1.0).floor() as i32..=(cx + r + 1.0).ceil() as i32 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let cover = (r + 0.5 - d).clamp(0.0, 1.0);
                if cover > 0.0 {
                    self.blend(x, y, c, alpha * cover);
                }
            }
        }
    }

    /// A filled axis-aligned square (screen space, no depth).
    pub fn fill_square(&mut self, cx: f32, cy: f32, half: f32, rgb: [u8; 3]) {
        let c = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0];
        for y in (cy - half).floor() as i32..(cy + half).ceil() as i32 {
            for x in (cx - half).floor() as i32..(cx + half).ceil() as i32 {
                self.blend(x, y, c, 1.0);
            }
        }
    }
}

/// A screen-space vertex: pixel position, NDC depth and colour.
#[derive(Clone, Copy)]
struct Sv {
    x: f32,
    y: f32,
    z: f32,
    c: [f32; 3],
}

/// How a triangle writes the frame.
#[derive(Clone, Copy)]
struct Raster {
    alpha: f32,
    test_depth: bool,
    write_depth: bool,
}

fn raster_triangle(frame: &mut Frame, v: [Sv; 3], mode: Raster) {
    let area = (v[1].x - v[0].x) * (v[2].y - v[0].y) - (v[1].y - v[0].y) * (v[2].x - v[0].x);
    if area.abs() < 1e-8 || !area.is_finite() {
        return;
    }
    let min_x = v.iter().map(|p| p.x).fold(f32::INFINITY, f32::min).floor().max(0.0) as i32;
    let max_x = v.iter().map(|p| p.x).fold(f32::NEG_INFINITY, f32::max).ceil().min(frame.width as f32 - 1.0) as i32;
    let min_y = v.iter().map(|p| p.y).fold(f32::INFINITY, f32::min).floor().max(0.0) as i32;
    let max_y = v.iter().map(|p| p.y).fold(f32::NEG_INFINITY, f32::max).ceil().min(frame.height as f32 - 1.0) as i32;
    if min_x > max_x || min_y > max_y {
        return;
    }
    let inv = 1.0 / area;
    // Barycentric weights are affine in x and y: step them instead of recomputing.
    let (x0, y0) = (min_x as f32 + 0.5, min_y as f32 + 0.5);
    let w0_dx = -(v[2].y - v[1].y) * inv;
    let w0_dy = (v[2].x - v[1].x) * inv;
    let w1_dx = -(v[0].y - v[2].y) * inv;
    let w1_dy = (v[0].x - v[2].x) * inv;
    let w0_row0 = ((v[2].x - v[1].x) * (y0 - v[1].y) - (v[2].y - v[1].y) * (x0 - v[1].x)) * inv;
    let w1_row0 = ((v[0].x - v[2].x) * (y0 - v[2].y) - (v[0].y - v[2].y) * (x0 - v[2].x)) * inv;
    let eps = -1e-4;
    let width = frame.width;
    for (row, y) in (min_y..=max_y).enumerate() {
        let mut w0 = w0_row0 + w0_dy * row as f32;
        let mut w1 = w1_row0 + w1_dy * row as f32;
        for x in min_x..=max_x {
            let w2 = 1.0 - w0 - w1;
            if w0 >= eps && w1 >= eps && w2 >= eps {
                let z = w0 * v[0].z + w1 * v[1].z + w2 * v[2].z;
                let i = y as usize * width + x as usize;
                if !mode.test_depth || z < frame.depth[i] {
                    let c = [
                        w0 * v[0].c[0] + w1 * v[1].c[0] + w2 * v[2].c[0],
                        w0 * v[0].c[1] + w1 * v[1].c[1] + w2 * v[2].c[1],
                        w0 * v[0].c[2] + w1 * v[1].c[2] + w2 * v[2].c[2],
                    ];
                    if mode.alpha >= 0.999 {
                        let p = i * 4;
                        frame.rgba[p] = (c[0] * 255.0).clamp(0.0, 255.0) as u8;
                        frame.rgba[p + 1] = (c[1] * 255.0).clamp(0.0, 255.0) as u8;
                        frame.rgba[p + 2] = (c[2] * 255.0).clamp(0.0, 255.0) as u8;
                    } else {
                        frame.blend(x, y, c, mode.alpha);
                    }
                    if mode.write_depth {
                        frame.depth[i] = z;
                    }
                }
            }
            w0 += w0_dx;
            w1 += w1_dx;
        }
    }
}

/// A clip-space vertex with its colour (for near-plane clipping).
#[derive(Clone, Copy)]
struct Cv {
    p: [f64; 4],
    c: [f32; 3],
}

fn lerp_cv(a: &Cv, b: &Cv, t: f64) -> Cv {
    let mut p = [0.0; 4];
    for (k, slot) in p.iter_mut().enumerate() {
        *slot = a.p[k] + (b.p[k] - a.p[k]) * t;
    }
    let tf = t as f32;
    Cv { p, c: [a.c[0] + (b.c[0] - a.c[0]) * tf, a.c[1] + (b.c[1] - a.c[1]) * tf, a.c[2] + (b.c[2] - a.c[2]) * tf] }
}

/// Distance to the near plane (`z + w >= 0` in OpenGL clip space).
fn near_dist(p: &[f64; 4]) -> f64 {
    p[2] + p[3]
}

/// Clips a polygon against the near plane.
fn clip_near(poly: &[Cv]) -> Vec<Cv> {
    let mut out = Vec::with_capacity(poly.len() + 1);
    for i in 0..poly.len() {
        let (a, b) = (&poly[i], &poly[(i + 1) % poly.len()]);
        let (da, db) = (near_dist(&a.p), near_dist(&b.p));
        if da >= 0.0 {
            out.push(*a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(lerp_cv(a, b, da / (da - db)));
        }
    }
    out
}

fn to_screen(c: &Cv, w: f32, h: f32) -> Sv {
    let iw = 1.0 / c.p[3] as f32;
    Sv { x: (c.p[0] as f32 * iw * 0.5 + 0.5) * w, y: (0.5 - c.p[1] as f32 * iw * 0.5) * h, z: c.p[2] as f32 * iw, c: c.c }
}

/// A line in screen space with depth: anti-aliased (coverage split between the two nearest pixels).
fn raster_line(frame: &mut Frame, a: (f32, f32, f32), b: (f32, f32, f32), rgb: [f32; 3], alpha: f32, test_depth: bool) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let steep = dy.abs() > dx.abs();
    let (mut p0, mut p1) = if steep { ((a.1, a.0, a.2), (b.1, b.0, b.2)) } else { ((a.0, a.1, a.2), (b.0, b.1, b.2)) };
    if p0.0 > p1.0 {
        std::mem::swap(&mut p0, &mut p1);
    }
    let span = p1.0 - p0.0;
    if !span.is_finite() || span > 20_000.0 {
        return;
    }
    let slope = if span.abs() < 1e-6 { 0.0 } else { (p1.1 - p0.1) / span };
    let start = p0.0.floor() as i32;
    let end = p1.0.ceil() as i32;
    for m in start..=end {
        let major = m as f32 + 0.5;
        if major < p0.0 - 0.5 || major > p1.0 + 0.5 {
            continue;
        }
        let t = if span.abs() < 1e-6 { 0.0 } else { ((major - p0.0) / span).clamp(0.0, 1.0) };
        let minor = p0.1 + slope * (major - p0.0);
        let z = p0.2 + (p1.2 - p0.2) * t;
        let base = (minor - 0.5).floor();
        let frac = minor - 0.5 - base;
        for (off, cover) in [(0, 1.0 - frac), (1, frac)] {
            let n = base as i32 + off;
            let (x, y) = if steep { (n, m) } else { (m, n) };
            if x < 0 || y < 0 || x as usize >= frame.width || y as usize >= frame.height {
                continue;
            }
            if test_depth && z > frame.depth[y as usize * frame.width + x as usize] + 1e-4 {
                continue;
            }
            frame.blend(x, y, rgb, alpha * cover);
        }
    }
}

fn rgb_f(c: [u8; 3]) -> [f32; 3] {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
}

/// A mesh ready to draw: local positions, smooth normals, triangles and local bounds.
#[derive(Debug)]
pub struct RenderMesh {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub bounds: Option<(Vec3, Vec3)>,
}

impl RenderMesh {
    pub fn from_mesh(m: Mesh) -> RenderMesh {
        let n = m.positions.len() as u32;
        let mut m = m;
        // Drop triangles that point outside the vertex array (a corrupt stored index).
        let kept: Vec<u32> = m.indices.chunks_exact(3).filter(|t| t.iter().all(|&i| i < n)).flatten().copied().collect();
        m.indices = kept;
        let normals = m.vertex_normals();
        let bounds = m.bounds();
        RenderMesh { positions: m.positions, normals, indices: m.indices, bounds }
    }
}

/// Builds the mesh an object is drawn with: its primitive (with the stored deformed positions when they fit),
/// or its stored topology (a `custom` mesh).
fn build_object_mesh(o: &SceneObject, cache: &mut HashMap<Prim, Arc<RenderMesh>>) -> Arc<RenderMesh> {
    let prim = o.prim();
    if let Some(data) = o.mesh.as_ref().filter(|d| !d.positions.is_empty()) {
        let positions: Vec<[f32; 3]> = data.positions.chunks_exact(3).map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
        if prim == Prim::Custom {
            let indices = match &data.index {
                Some(i) => i.clone(),
                None => (0..positions.len() as u32).collect(),
            };
            return Arc::new(RenderMesh::from_mesh(Mesh { positions, indices }));
        }
        if fits_primitive(prim, positions.len()) {
            let mut m = primitive(prim, Detail::Full);
            m.positions = positions;
            return Arc::new(RenderMesh::from_mesh(m));
        }
    }
    cache.entry(prim).or_insert_with(|| Arc::new(RenderMesh::from_mesh(primitive(prim, Detail::Display)))).clone()
}

/// What the viewport shows besides the objects.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderOptions {
    pub grid: bool,
    pub wireframe: bool,
    pub selection_boxes: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        RenderOptions { grid: true, wireframe: false, selection_boxes: true }
    }
}

/// The transform tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoMode {
    Translate,
    Rotate,
    Scale,
}

/// A gizmo axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Axis; 3] = [Axis::X, Axis::Y, Axis::Z];

    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }

    pub fn dir(self) -> Vec3 {
        match self {
            Axis::X => Vec3::X,
            Axis::Y => Vec3::Y,
            Axis::Z => Vec3::Z,
        }
    }
}

/// What the gizmo draws: the active object's position and rotation, the tool and the highlighted axis.
#[derive(Debug, Clone, Copy)]
pub struct GizmoView {
    pub mode: GizmoMode,
    pub origin: Vec3,
    /// The rotation of the object (the scale tool follows the object's axes).
    pub euler: Vec3,
    pub highlight: Option<Axis>,
}

/// One axis of the corner gizmo, for the window to label.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CornerAxis {
    pub x: f32,
    pub y: f32,
    pub axis: Axis,
    pub positive: bool,
}

/// The renderer: keeps the mesh caches between frames.
#[derive(Default)]
pub struct Renderer {
    prims: HashMap<Prim, Arc<RenderMesh>>,
    objects: HashMap<String, (usize, usize, Arc<RenderMesh>)>,
}

/// A directional light.
struct Light {
    dir: Vec3,
    color: [f32; 3],
}

fn lights() -> [Light; 2] {
    [
        Light { dir: Vec3::new(5.0, 8.0, 5.0).normalized(), color: [1.0, 0.98, 0.95] },
        Light { dir: Vec3::new(-6.0, 3.0, -2.0).normalized(), color: [0.55, 0.65, 1.0] },
    ]
}

/// The lit colour of a surface with world normal `n` seen along `view` (from the surface to the eye).
fn shade(n: Vec3, view: Vec3, base: [f32; 3], rough: f32, metal: f32, ls: &[Light; 2]) -> [f32; 3] {
    let sky = 0.5 + 0.5 * n.y as f32;
    let hemi = [0.16 + 0.56 * sky, 0.18 + 0.60 * sky, 0.23 + 0.67 * sky];
    let mut diff = [0.28 + 0.30 * hemi[0], 0.28 + 0.30 * hemi[1], 0.28 + 0.30 * hemi[2]];
    for (k, l) in ls.iter().enumerate() {
        let k_gain = if k == 0 { 0.72 } else { 0.22 };
        let d = n.dot(l.dir).max(0.0) as f32 * k_gain;
        for (c, lc) in diff.iter_mut().zip(l.color) {
            *c += d * lc;
        }
    }
    let body = 1.0 - 0.75 * metal;
    let mut out = [base[0] * diff[0] * body, base[1] * diff[1] * body, base[2] * diff[2] * body];
    // A soft specular lobe from the key light: sharper and stronger for smooth, metallic surfaces.
    let smooth = 1.0 - rough;
    let h = (ls[0].dir + view).normalized();
    let spec = n.dot(h).max(0.0).powf((4.0 + smooth * smooth * 110.0) as f64) as f32;
    let ks = (0.05 + metal * 0.85) * smooth.powf(1.2) * 1.3 * spec;
    for k in 0..3 {
        let tint = 1.0 + (base[k] - 1.0) * metal;
        out[k] += ks * tint;
    }
    out
}

impl Renderer {
    pub fn new() -> Renderer {
        Renderer::default()
    }

    /// The mesh of `o` (cached by the identity of its stored mesh payload).
    pub fn mesh_of(&mut self, o: &SceneObject) -> Arc<RenderMesh> {
        let key = (o.mesh.as_ref().map_or(0, |m| Arc::as_ptr(m) as usize), o.prim() as usize);
        if let Some((a, b, m)) = self.objects.get(&o.id) {
            if (*a, *b) == key {
                return m.clone();
            }
        }
        let m = build_object_mesh(o, &mut self.prims);
        self.objects.insert(o.id.clone(), (key.0, key.1, m.clone()));
        m
    }

    /// Paints the scene into `frame`.
    pub fn render(&mut self, frame: &mut Frame, objects: &[SceneObject], selection: &[String], cam: &Camera, opts: RenderOptions, gizmo: Option<GizmoView>) {
        frame.clear(BACKGROUND);
        let (w, h) = (frame.width as f32, frame.height as f32);
        let vp = cam.view_projection(w as f64 / h as f64);
        let eye = cam.eye();
        // Forget the meshes of deleted objects.
        if self.objects.len() > objects.len() + 16 {
            self.objects.retain(|id, _| objects.iter().any(|o| &o.id == id));
        }
        let mut transparent: Vec<(f64, &SceneObject)> = Vec::new();
        for o in objects.iter().filter(|o| o.visible) {
            if o.prim() == Prim::Container {
                continue;
            }
            if o.opacity_or_one() < 0.999 {
                transparent.push(((o.position_v() - eye).length(), o));
            } else {
                self.draw_object(frame, o, selection.contains(&o.id), &vp, eye, opts, 1.0);
            }
        }
        if opts.grid {
            draw_grid(frame, &vp);
        }
        transparent.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        for (_, o) in transparent {
            self.draw_object(frame, o, selection.contains(&o.id), &vp, eye, opts, o.opacity_or_one() as f32);
        }
        for o in objects.iter().filter(|o| o.visible) {
            let selected = selection.contains(&o.id);
            if o.prim() == Prim::Container {
                let (lo, hi) = (Vec3::new(-0.5, -0.5, -0.5), Vec3::new(0.5, 0.5, 0.5));
                let col = if selected { ACCENT } else { [0x8a, 0xa0, 0xc8] };
                draw_box_wire(frame, &vp, &o.model_matrix(), lo, hi, col, if selected { 1.0 } else { 0.6 }, false);
            } else if selected && opts.selection_boxes {
                if let Some((lo, hi)) = self.mesh_of(o).bounds {
                    draw_box_wire(frame, &vp, &o.model_matrix(), lo, hi, ACCENT, 0.95, false);
                }
            }
        }
        if let Some(g) = gizmo {
            draw_gizmo(frame, cam, &vp, &g);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_object(&mut self, frame: &mut Frame, o: &SceneObject, selected: bool, vp: &Mat4, eye: Vec3, opts: RenderOptions, alpha: f32) {
        let mesh = self.mesh_of(o);
        let model = o.model_matrix();
        let mvp = vp.mul(&model);
        let normal_m = model.inverse_affine().map_or(Mat4::IDENTITY, |i| i.transpose());
        let mirrored = model.determinant3() < 0.0;
        let mut base = parse_hex_color(o.color_or_default()).map_or([0.62, 0.75, 0.9], rgb_f);
        if selected {
            for (c, a) in base.iter_mut().zip(rgb_f(ACCENT)) {
                *c = *c * 0.88 + a * 0.12;
            }
        }
        let rough = o.roughness_or_default() as f32;
        let metal = o.metalness_or_default() as f32;
        let flat = o.shade_flat.unwrap_or(false);
        // Planes are single surfaces: lit and drawn from both sides.
        let double = o.prim() == Prim::Plane;
        let ls = lights();
        let (w, h) = (frame.width as f32, frame.height as f32);

        let world: Vec<Vec3> = mesh.positions.iter().map(|p| model.transform_point(Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64))).collect();
        let clip: Vec<[f64; 4]> = mesh.positions.iter().map(|p| mvp.transform_h(Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64))).collect();
        let world_n = |i: usize| normal_m.transform_dir(Vec3::new(mesh.normals[i][0] as f64, mesh.normals[i][1] as f64, mesh.normals[i][2] as f64)).normalized();
        // Smooth shading: one colour per vertex (front and, for planes, back).
        let (front_c, back_c): (Vec<[f32; 3]>, Vec<[f32; 3]>) = if flat {
            (Vec::new(), Vec::new())
        } else {
            let mut f = Vec::with_capacity(world.len());
            let mut b = Vec::new();
            for i in 0..world.len() {
                let n = world_n(i);
                let v = (eye - world[i]).normalized();
                f.push(shade(n, v, base, rough, metal, &ls));
                if double {
                    b.push(shade(-n, v, base, rough, metal, &ls));
                }
            }
            (f, b)
        };
        let mode = Raster { alpha, test_depth: true, write_depth: alpha >= 0.999 };
        for t in mesh.indices.chunks_exact(3) {
            let (i0, i1, i2) = (t[0] as usize, t[1] as usize, t[2] as usize);
            // Facing: the geometric normal of the world triangle against the direction to the eye.
            let gn = (world[i1] - world[i0]).cross(world[i2] - world[i0]);
            let gn = if mirrored { -gn } else { gn };
            let facing = gn.dot(eye - world[i0]) > 0.0;
            if !facing && !double {
                continue;
            }
            let cols: [[f32; 3]; 3] = if flat {
                let n = gn.normalized() * if facing { 1.0 } else { -1.0 };
                let mid = (world[i0] + world[i1] + world[i2]) * (1.0 / 3.0);
                let c = shade(n, (eye - mid).normalized(), base, rough, metal, &ls);
                [c, c, c]
            } else if facing || !double {
                [front_c[i0], front_c[i1], front_c[i2]]
            } else {
                [back_c[i0], back_c[i1], back_c[i2]]
            };
            let poly = [Cv { p: clip[i0], c: cols[0] }, Cv { p: clip[i1], c: cols[1] }, Cv { p: clip[i2], c: cols[2] }];
            let all_in = poly.iter().all(|v| near_dist(&v.p) >= 0.0);
            let any_in = poly.iter().any(|v| near_dist(&v.p) >= 0.0);
            if !any_in {
                continue;
            }
            let clipped;
            let verts: &[Cv] = if all_in {
                &poly
            } else {
                clipped = clip_near(&poly);
                &clipped
            };
            if verts.len() < 3 {
                continue;
            }
            let sv: Vec<Sv> = verts.iter().map(|v| to_screen(v, w, h)).collect();
            for k in 1..sv.len() - 1 {
                raster_triangle(frame, [sv[0], sv[k], sv[k + 1]], mode);
            }
            if opts.wireframe {
                let wc = [0.05, 0.06, 0.08];
                for k in 0..sv.len() {
                    let (a, b) = (sv[k], sv[(k + 1) % sv.len()]);
                    raster_line(frame, (a.x, a.y, a.z - 2e-4), (b.x, b.y, b.z - 2e-4), wc, 0.55, true);
                }
            }
        }
    }

    /// The nearest visible, unlocked object under pixel `(px, py)`, with the distance along the ray.
    pub fn pick(&mut self, objects: &[SceneObject], cam: &Camera, w: f64, h: f64, px: f64, py: f64) -> Option<String> {
        let (origin, dir) = cam.ray(px, py, w, h);
        let mut best: Option<(f64, String)> = None;
        for o in objects.iter().filter(|o| o.visible && !o.is_locked()) {
            let model = o.model_matrix();
            let Some(inv) = model.inverse_affine() else { continue };
            let (lo, ld) = (inv.transform_point(origin), inv.transform_dir(dir));
            let t = if o.prim() == Prim::Container {
                ray_aabb(lo, ld, Vec3::new(-0.5, -0.5, -0.5), Vec3::new(0.5, 0.5, 0.5))
            } else {
                let mesh = self.mesh_of(o);
                let Some((bl, bh)) = mesh.bounds else { continue };
                if ray_aabb(lo, ld, bl, bh).is_none() {
                    continue;
                }
                ray_mesh(&mesh, lo, ld)
            };
            if let Some(t) = t {
                if best.as_ref().is_none_or(|(bt, _)| t < *bt) {
                    best = Some((t, o.id.clone()));
                }
            }
        }
        best.map(|(_, id)| id)
    }
}

/// Slab test: the entry distance of a ray against a box, `None` on a miss.
fn ray_aabb(o: Vec3, d: Vec3, lo: Vec3, hi: Vec3) -> Option<f64> {
    let (mut tmin, mut tmax) = (0.0f64, f64::INFINITY);
    for (oc, dc, l, h) in [(o.x, d.x, lo.x, hi.x), (o.y, d.y, lo.y, hi.y), (o.z, d.z, lo.z, hi.z)] {
        if dc.abs() < 1e-12 {
            if oc < l - 1e-9 || oc > h + 1e-9 {
                return None;
            }
        } else {
            let (mut t0, mut t1) = ((l - oc) / dc, (h - oc) / dc);
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
            }
            tmin = tmin.max(t0);
            tmax = tmax.min(t1);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

/// Möller-Trumbore over every triangle of `m`; the distance of the nearest hit (both faces).
fn ray_mesh(m: &RenderMesh, o: Vec3, d: Vec3) -> Option<f64> {
    let mut best: Option<f64> = None;
    let p = |i: u32| {
        let v = m.positions[i as usize];
        Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64)
    };
    for t in m.indices.chunks_exact(3) {
        let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
        let (e1, e2) = (b - a, c - a);
        let pv = d.cross(e2);
        let det = e1.dot(pv);
        if det.abs() < 1e-14 {
            continue;
        }
        let inv = 1.0 / det;
        let tv = o - a;
        let u = tv.dot(pv) * inv;
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let qv = tv.cross(e1);
        let v = d.dot(qv) * inv;
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let dist = e2.dot(qv) * inv;
        if dist > 1e-9 && best.is_none_or(|b| dist < b) {
            best = Some(dist);
        }
    }
    best
}

/// A world-space line, clipped to the near plane, drawn with `thickness` pixels.
#[allow(clippy::too_many_arguments)]
fn line3d(frame: &mut Frame, vp: &Mat4, a: Vec3, b: Vec3, rgb: [u8; 3], alpha: f32, thickness: f32, test_depth: bool) {
    let (w, h) = (frame.width as f32, frame.height as f32);
    let (mut ca, mut cb) = (Cv { p: vp.transform_h(a), c: [0.0; 3] }, Cv { p: vp.transform_h(b), c: [0.0; 3] });
    let (da, db) = (near_dist(&ca.p), near_dist(&cb.p));
    if da < 0.0 && db < 0.0 {
        return;
    }
    if da < 0.0 {
        ca = lerp_cv(&ca, &cb, da / (da - db));
    } else if db < 0.0 {
        cb = lerp_cv(&ca, &cb, da / (da - db));
    }
    let (sa, sb) = (to_screen(&ca, w, h), to_screen(&cb, w, h));
    let col = rgb_f(rgb);
    let (dx, dy) = (sb.x - sa.x, sb.y - sa.y);
    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
    let (nx, ny) = (-dy / len, dx / len);
    let steps = thickness.max(1.0).round() as i32;
    for k in 0..steps {
        let off = k as f32 - (steps - 1) as f32 / 2.0;
        raster_line(frame, (sa.x + nx * off, sa.y + ny * off, sa.z), (sb.x + nx * off, sb.y + ny * off, sb.z), col, alpha, test_depth);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_box_wire(frame: &mut Frame, vp: &Mat4, model: &Mat4, lo: Vec3, hi: Vec3, rgb: [u8; 3], alpha: f32, test_depth: bool) {
    let corner = |i: usize| model.transform_point(Vec3::new(if i & 1 == 0 { lo.x } else { hi.x }, if i & 2 == 0 { lo.y } else { hi.y }, if i & 4 == 0 { lo.z } else { hi.z }));
    for i in 0..8usize {
        for bit in [1usize, 2, 4] {
            if i & bit == 0 {
                line3d(frame, vp, corner(i), corner(i | bit), rgb, alpha, 1.0, test_depth);
            }
        }
    }
}

/// The ground grid: 1-unit cells, a stronger line every 5, the X and Z axes coloured.
fn draw_grid(frame: &mut Frame, vp: &Mat4) {
    const HALF: i32 = 10;
    for i in -HALF..=HALF {
        let major = i % 5 == 0;
        let (col, alpha) = if major { ([0x3a, 0x4c, 0x6a], 0.9) } else { ([0x2c, 0x36, 0x4a], 0.8) };
        let f = i as f64;
        let h = HALF as f64;
        let x_col = if i == 0 { AXIS_COLORS[2] } else { col };
        let z_col = if i == 0 { AXIS_COLORS[0] } else { col };
        // Lines along Z at x = i, along X at z = i.
        line3d(frame, vp, Vec3::new(f, 0.0, -h), Vec3::new(f, 0.0, h), x_col, if i == 0 { 1.0 } else { alpha }, 1.0, true);
        line3d(frame, vp, Vec3::new(-h, 0.0, f), Vec3::new(h, 0.0, f), z_col, if i == 0 { 1.0 } else { alpha }, 1.0, true);
    }
}

/// The world-size of a gizmo at `origin` so it keeps a constant size on screen.
pub fn gizmo_scale(cam: &Camera, origin: Vec3) -> f64 {
    ((origin - cam.eye()).dot(cam.basis().2)).max(0.1) * (cam.fov.to_radians() / 2.0).tan() * 0.42
}

/// The world axes the tool of `g` works along: the world's, except the scale tool which follows the object.
pub fn gizmo_axes(g: &GizmoView) -> [Vec3; 3] {
    if g.mode == GizmoMode::Scale {
        let r = Mat4::rotation_euler(g.euler);
        [r.transform_dir(Vec3::X), r.transform_dir(Vec3::Y), r.transform_dir(Vec3::Z)]
    } else {
        [Vec3::X, Vec3::Y, Vec3::Z]
    }
}

fn draw_gizmo(frame: &mut Frame, cam: &Camera, vp: &Mat4, g: &GizmoView) {
    let s = gizmo_scale(cam, g.origin);
    let axes = gizmo_axes(g);
    let (w, h) = (frame.width as f64, frame.height as f64);
    for (k, axis) in Axis::ALL.iter().enumerate() {
        let hot = g.highlight == Some(*axis);
        let col = if hot { [0xff, 0xe0, 0x4a] } else { AXIS_COLORS[k] };
        let a = axes[k];
        let thick = if hot { 3.0 } else { 2.0 };
        match g.mode {
            GizmoMode::Translate => {
                line3d(frame, vp, g.origin, g.origin + a * s, col, 1.0, thick, false);
                // An arrow head: a small fan of triangles around the axis.
                let (u, v) = perpendicular_pair(a);
                let base = g.origin + a * (s * 0.8);
                let tip = g.origin + a * (s * 1.12);
                let ring: Vec<Vec3> = (0..10).map(|i| {
                    let t = i as f64 / 10.0 * std::f64::consts::TAU;
                    base + (u * t.cos() + v * t.sin()) * (s * 0.055)
                }).collect();
                for i in 0..ring.len() {
                    let tri = [tip, ring[i], ring[(i + 1) % ring.len()]];
                    fill_world_triangle(frame, cam, tri, col, w, h);
                }
            }
            GizmoMode::Scale => {
                line3d(frame, vp, g.origin, g.origin + a * s, col, 1.0, thick, false);
                if let Some((x, y, _)) = cam.project(g.origin + a * s, w, h) {
                    frame.fill_square(x as f32, y as f32, if hot { 6.0 } else { 5.0 }, col);
                }
            }
            GizmoMode::Rotate => {
                let (u, v) = perpendicular_pair(a);
                let n = 64;
                let pts: Vec<Vec3> = (0..=n).map(|i| {
                    let t = i as f64 / n as f64 * std::f64::consts::TAU;
                    g.origin + (u * t.cos() + v * t.sin()) * (s * 0.9)
                }).collect();
                for pair in pts.windows(2) {
                    line3d(frame, vp, pair[0], pair[1], col, 1.0, if hot { 3.0 } else { 2.0 }, false);
                }
            }
        }
    }
}

fn fill_world_triangle(frame: &mut Frame, cam: &Camera, tri: [Vec3; 3], rgb: [u8; 3], w: f64, h: f64) {
    let mut sv = [Sv { x: 0.0, y: 0.0, z: 0.0, c: rgb_f(rgb) }; 3];
    for (slot, p) in sv.iter_mut().zip(tri) {
        let Some((x, y, z)) = cam.project(p, w, h) else { return };
        slot.x = x as f32;
        slot.y = y as f32;
        slot.z = z as f32;
    }
    raster_triangle(frame, sv, Raster { alpha: 1.0, test_depth: false, write_depth: false });
}

/// Two unit vectors perpendicular to `a` and to each other.
pub fn perpendicular_pair(a: Vec3) -> (Vec3, Vec3) {
    let helper = if a.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = a.cross(helper).normalized();
    (u, a.cross(u).normalized())
}

/// Draws the small axes indicator in the bottom-right corner (the web's `GizmoViewport`) and returns where its
/// letters go.
pub fn draw_corner_axes(frame: &mut Frame, cam: &Camera) -> Vec<CornerAxis> {
    let size = 34.0f32;
    let (cx, cy) = (frame.width as f32 - 62.0, frame.height as f32 - 62.0);
    frame.fill_disc(cx, cy, size + 12.0, [0x30, 0x34, 0x3e], 0.35);
    let (right, up, forward) = cam.basis();
    let mut axes: Vec<(f32, Axis, bool, f32, f32)> = Vec::new();
    for axis in Axis::ALL {
        for positive in [true, false] {
            let d = axis.dir() * if positive { 1.0 } else { -1.0 };
            let (sx, sy, depth) = (d.dot(right) as f32, -d.dot(up) as f32, d.dot(forward) as f32);
            axes.push((depth, axis, positive, cx + sx * size, cy + sy * size));
        }
    }
    // Far to near, so the near axes draw on top.
    axes.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = Vec::new();
    for (_, axis, positive, x, y) in axes {
        let col = AXIS_COLORS[axis.index()];
        if positive {
            raster_line(frame, (cx, cy, 0.0), (x, y, 0.0), rgb_f(col), 1.0, false);
            frame.fill_disc(x, y, 9.5, col, 1.0);
            out.push(CornerAxis { x, y, axis, positive });
        } else {
            frame.fill_disc(x, y, 5.5, col, 0.55);
        }
    }
    out
}

/// The axis handle under pixel `(px, py)`, `None` if none within `radius` pixels. Translate and scale test the
/// axis segments, rotate the rings.
pub fn pick_gizmo(cam: &Camera, g: &GizmoView, w: f64, h: f64, px: f64, py: f64, radius: f64) -> Option<Axis> {
    let s = gizmo_scale(cam, g.origin);
    let axes = gizmo_axes(g);
    let mut best: Option<(f64, Axis)> = None;
    for (k, axis) in Axis::ALL.iter().enumerate() {
        let a = axes[k];
        let d = match g.mode {
            GizmoMode::Translate | GizmoMode::Scale => {
                let (p0, p1) = (cam.project(g.origin, w, h), cam.project(g.origin + a * s * 1.1, w, h));
                match (p0, p1) {
                    (Some(p0), Some(p1)) => dist_to_segment((px, py), (p0.0, p0.1), (p1.0, p1.1)),
                    _ => f64::INFINITY,
                }
            }
            GizmoMode::Rotate => {
                let (u, v) = perpendicular_pair(a);
                let n = 48;
                let pts: Vec<Option<(f64, f64)>> = (0..=n).map(|i| {
                    let t = i as f64 / n as f64 * std::f64::consts::TAU;
                    cam.project(g.origin + (u * t.cos() + v * t.sin()) * (s * 0.9), w, h).map(|p| (p.0, p.1))
                }).collect();
                pts.windows(2).filter_map(|p| Some(dist_to_segment((px, py), p[0]?, p[1]?))).fold(f64::INFINITY, f64::min)
            }
        };
        if d <= radius && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, *axis));
        }
    }
    best.map(|(_, a)| a)
}

fn dist_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 < 1e-9 { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0) };
    ((p.0 - (a.0 + t * dx)).powi(2) + (p.1 - (a.1 + t * dy)).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Prim;

    fn obj(id: &str, prim: Prim, pos: [f64; 3]) -> SceneObject {
        let mut o = SceneObject::new(id, id, prim);
        o.position = pos;
        o.color = Some("#ff0000".into());
        o
    }

    #[test]
    fn a_centred_cube_paints_the_middle_of_the_frame_and_not_the_corner() {
        let mut r = Renderer::new();
        let mut f = Frame::new(320, 240);
        let cam = Camera::from_eye(Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 50.0);
        let cube = obj("c", Prim::Box, [0.0, 0.0, 0.0]);
        r.render(&mut f, &[cube], &[], &cam, RenderOptions { grid: false, ..Default::default() }, None);
        let mid = f.pixel(160, 120);
        assert!(mid[0] > 60 && mid[1] < 40 && mid[2] < 40, "{mid:?}");
        assert_eq!(f.pixel(3, 3), BACKGROUND);
    }

    #[test]
    fn the_nearer_object_hides_the_farther_one() {
        let mut r = Renderer::new();
        let mut f = Frame::new(200, 200);
        let cam = Camera::from_eye(Vec3::new(0.0, 0.0, 6.0), Vec3::ZERO, 50.0);
        let mut near = obj("near", Prim::Box, [0.0, 0.0, 1.0]);
        near.color = Some("#00ff00".into());
        let far = obj("far", Prim::Box, [0.0, 0.0, -1.0]);
        // Painting order must not matter.
        for order in [[near.clone(), far.clone()], [far.clone(), near.clone()]] {
            r.render(&mut f, &order, &[], &cam, RenderOptions { grid: false, ..Default::default() }, None);
            let p = f.pixel(100, 100);
            assert!(p[1] > p[0], "{p:?}");
        }
    }

    #[test]
    fn a_hidden_object_is_not_drawn() {
        let mut r = Renderer::new();
        let mut f = Frame::new(100, 100);
        let cam = Camera::from_eye(Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 50.0);
        let mut c = obj("c", Prim::Sphere, [0.0, 0.0, 0.0]);
        c.visible = false;
        r.render(&mut f, &[c], &[], &cam, RenderOptions { grid: false, ..Default::default() }, None);
        assert_eq!(f.pixel(50, 50), BACKGROUND);
    }

    #[test]
    fn the_far_face_of_a_closed_object_is_culled() {
        // Looking from inside a big cube: every face points away, so nothing is painted.
        let mut r = Renderer::new();
        let mut f = Frame::new(100, 100);
        let cam = Camera::from_eye(Vec3::new(0.0, 0.0, 0.0001), Vec3::new(0.0, 0.0, -1.0), 50.0);
        let mut c = obj("c", Prim::Box, [0.0, 0.0, 0.0]);
        c.scale = Some([10.0, 10.0, 10.0]);
        r.render(&mut f, &[c], &[], &cam, RenderOptions { grid: false, ..Default::default() }, None);
        assert_eq!(f.pixel(50, 50), BACKGROUND);
    }

    #[test]
    fn a_triangle_crossing_the_near_plane_is_clipped_not_dropped() {
        // The camera sits inside the plane's extent, looking along it: the plane crosses the near plane.
        let mut r = Renderer::new();
        let mut f = Frame::new(120, 120);
        let cam = Camera::from_eye(Vec3::new(0.0, 0.5, 0.3), Vec3::new(0.0, 0.0, -1.0), 70.0);
        let mut p = obj("p", Prim::Plane, [0.0, 0.0, 0.0]);
        p.rotation = Some([-std::f64::consts::FRAC_PI_2, 0.0, 0.0]);
        p.scale = Some([20.0, 20.0, 1.0]);
        r.render(&mut f, &[p], &[], &cam, RenderOptions { grid: false, ..Default::default() }, None);
        assert_ne!(f.pixel(60, 100), BACKGROUND);
    }

    #[test]
    fn picking_returns_the_front_object_under_the_pointer() {
        let mut r = Renderer::new();
        let cam = Camera::from_eye(Vec3::new(0.0, 0.0, 6.0), Vec3::ZERO, 50.0);
        let objs = [obj("far", Prim::Sphere, [0.0, 0.0, -2.0]), obj("near", Prim::Sphere, [0.0, 0.0, 1.0])];
        assert_eq!(r.pick(&objs, &cam, 400.0, 400.0, 200.0, 200.0).as_deref(), Some("near"));
        assert_eq!(r.pick(&objs, &cam, 400.0, 400.0, 5.0, 5.0), None);
    }

    #[test]
    fn locked_and_hidden_objects_cannot_be_picked() {
        let mut r = Renderer::new();
        let cam = Camera::from_eye(Vec3::new(0.0, 0.0, 6.0), Vec3::ZERO, 50.0);
        let mut a = obj("a", Prim::Box, [0.0; 3]);
        a.locked = Some(true);
        let mut b = obj("b", Prim::Box, [0.0; 3]);
        b.visible = false;
        assert_eq!(r.pick(&[a, b], &cam, 400.0, 400.0, 200.0, 200.0), None);
    }

    #[test]
    fn a_stored_deformation_of_a_matching_primitive_moves_its_vertices() {
        let base = primitive(Prim::Plane, Detail::Full);
        let mut o = obj("p", Prim::Plane, [0.0; 3]);
        let mut pos: Vec<f64> = base.positions.iter().flat_map(|p| [p[0] as f64, p[1] as f64, p[2] as f64 + 1.0]).collect();
        pos[0] += 0.0;
        o.mesh = Some(Arc::new(crate::scene::MeshData { positions: pos, ..Default::default() }));
        let mut r = Renderer::new();
        let m = r.mesh_of(&o);
        assert_eq!(m.positions.len(), base.positions.len());
        assert!((m.positions[0][2] - 1.0).abs() < 1e-6);
        // A stored array that does not fit the topology falls back to the primitive.
        o.mesh = Some(Arc::new(crate::scene::MeshData { positions: vec![0.0; 9], ..Default::default() }));
        assert_ne!(r.mesh_of(&o).positions.len(), 3);
    }

    #[test]
    fn a_few_thousand_triangles_render_quickly() {
        let mut r = Renderer::new();
        let mut f = Frame::new(1280, 720);
        let cam = Camera::default();
        let objs: Vec<SceneObject> = (0..12).map(|i| obj(&format!("s{i}"), Prim::Sphere, [(i % 4) as f64 * 1.2 - 2.0, 0.5, (i / 4) as f64 * 1.2 - 1.2])).collect();
        r.render(&mut f, &objs, &[], &cam, RenderOptions::default(), None);
        let t = std::time::Instant::now();
        for _ in 0..3 {
            r.render(&mut f, &objs, &["s1".to_string()], &cam, RenderOptions::default(), None);
        }
        let per = t.elapsed().as_secs_f64() / 3.0;
        // 12 spheres of ~1000 triangles at 1280x720; debug builds are slow, so the bound is generous.
        assert!(per < 2.0, "{per}s per frame");
    }

    #[test]
    fn the_gizmo_handle_under_the_pointer_is_found() {
        let cam = Camera::from_eye(Vec3::new(0.0, 0.0, 6.0), Vec3::ZERO, 50.0);
        let g = GizmoView { mode: GizmoMode::Translate, origin: Vec3::ZERO, euler: Vec3::ZERO, highlight: None };
        let s = gizmo_scale(&cam, g.origin);
        let (x, y, _) = cam.project(Vec3::new(s * 0.6, 0.0, 0.0), 400.0, 400.0).expect("p");
        assert_eq!(pick_gizmo(&cam, &g, 400.0, 400.0, x, y, 8.0), Some(Axis::X));
        assert_eq!(pick_gizmo(&cam, &g, 400.0, 400.0, 10.0, 10.0, 8.0), None);
    }

    #[test]
    fn the_corner_axes_label_the_three_positive_axes() {
        let mut f = Frame::new(300, 300);
        f.clear(BACKGROUND);
        let axes = draw_corner_axes(&mut f, &Camera::default());
        assert_eq!(axes.len(), 3);
    }
}
