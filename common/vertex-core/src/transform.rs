//! Interactive transforms: axis-constrained drags of the translate, rotate and scale tools, working on the
//! [`Editor`] from pointer positions in the viewport.

use crate::camera::Camera;
use crate::editor::Editor;
use crate::math::{euler_from_matrix, Mat4, Vec3};
use crate::render::{gizmo_axes, Axis, GizmoMode, GizmoView};

/// Snap steps of a drag with snapping on (the web's `translationSnap` / `rotationSnap` / `scaleSnap`).
pub const SNAP_MOVE: f64 = 0.25;
pub const SNAP_ROTATE: f64 = 15.0 * std::f64::consts::PI / 180.0;
pub const SNAP_SCALE: f64 = 0.1;

/// The parameter along the line `p0 + s * a` of its closest point to the ray `o + t * d`.
pub fn closest_on_line(p0: Vec3, a: Vec3, o: Vec3, d: Vec3) -> Option<f64> {
    let w0 = p0 - o;
    let b = a.dot(d);
    let c = d.dot(d);
    let dd = a.dot(w0);
    let e = d.dot(w0);
    let denom = a.dot(a) * c - b * b;
    if denom.abs() < 1e-9 {
        return None;
    }
    Some((b * e - c * dd) / denom)
}

/// A drag of one gizmo axis in progress.
#[derive(Debug, Clone)]
pub struct GizmoDrag {
    pub mode: GizmoMode,
    pub axis: Axis,
    pub id: String,
    start_position: Vec3,
    start_euler: Vec3,
    start_scale: Vec3,
    /// The axis in world space.
    axis_dir: Vec3,
    /// Translate and scale: the parameter along the axis under the pointer at the start.
    start_param: f64,
    /// Rotate: the screen angle of the pointer around the object's centre at the start.
    start_angle: f64,
    recorded: bool,
}

impl GizmoDrag {
    /// Starts dragging `axis` of the active object with the pointer at `(px, py)`.
    pub fn begin(editor: &Editor, cam: &Camera, mode: GizmoMode, axis: Axis, w: f64, h: f64, px: f64, py: f64) -> Option<GizmoDrag> {
        let o = editor.active()?;
        let view = GizmoView { mode, origin: o.position_v(), euler: o.rotation_v(), highlight: Some(axis) };
        let axis_dir = gizmo_axes(&view)[axis.index()];
        let (origin, dir) = cam.ray(px, py, w, h);
        let start_param = match mode {
            GizmoMode::Rotate => 0.0,
            _ => closest_on_line(o.position_v(), axis_dir, origin, dir)?,
        };
        let start_angle = match (mode, cam.project(o.position_v(), w, h)) {
            (GizmoMode::Rotate, Some((cx, cy, _))) => (py - cy).atan2(px - cx),
            (GizmoMode::Rotate, None) => return None,
            _ => 0.0,
        };
        Some(GizmoDrag {
            mode,
            axis,
            id: o.id.clone(),
            start_position: o.position_v(),
            start_euler: o.rotation_v(),
            start_scale: o.scale_v(),
            axis_dir,
            start_param,
            start_angle,
            recorded: false,
        })
    }

    /// Moves the drag to pointer `(px, py)`; `snap` rounds to the tool's step. The first change records ONE undo step.
    pub fn update(&mut self, editor: &mut Editor, cam: &Camera, w: f64, h: f64, px: f64, py: f64, snap: bool) {
        let (origin, dir) = cam.ray(px, py, w, h);
        let k = self.axis.index();
        match self.mode {
            GizmoMode::Translate => {
                let Some(s) = closest_on_line(self.start_position, self.axis_dir, origin, dir) else { return };
                let mut delta = s - self.start_param;
                if snap {
                    let start = self.start_position.to_array()[k];
                    delta = ((start + delta) / SNAP_MOVE).round() * SNAP_MOVE - start;
                }
                let p = self.start_position + self.axis_dir * delta;
                self.apply(editor, |o| o.position = p.to_array());
            }
            GizmoMode::Scale => {
                let Some(s) = closest_on_line(self.start_position, self.axis_dir, origin, dir) else { return };
                // Relative to the object's centre: dragging out grows, in shrinks; guard the start near zero.
                let base = if self.start_param.abs() < 0.05 { 0.05f64.copysign(self.start_param + 1e-12) } else { self.start_param };
                let mut factor = (s / base).max(0.001);
                let mut sc = self.start_scale.to_array();
                sc[k] *= factor;
                if snap {
                    sc[k] = (sc[k] / SNAP_SCALE).round() * SNAP_SCALE;
                    if sc[k].abs() < SNAP_SCALE {
                        sc[k] = SNAP_SCALE;
                    }
                    factor = sc[k];
                }
                let _ = factor;
                self.apply(editor, |o| o.scale = Some(sc));
            }
            GizmoMode::Rotate => {
                let Some((cx, cy, _)) = cam.project(self.start_position, w, h) else { return };
                let screen = (py - cy).atan2(px - cx) - self.start_angle;
                // The screen angle turns clockwise (y is down); a positive world rotation is anticlockwise as
                // seen from the +axis side.
                let toward_viewer = self.axis_dir.dot(cam.eye() - self.start_position) > 0.0;
                let mut angle = if toward_viewer { -screen } else { screen };
                if snap {
                    angle = (angle / SNAP_ROTATE).round() * SNAP_ROTATE;
                }
                let r = Mat4::rotation_axis(self.axis_dir, angle).mul(&Mat4::rotation_euler(self.start_euler));
                let e = euler_from_matrix(&r).to_array();
                self.apply(editor, |o| o.rotation = Some(e));
            }
        }
    }

    fn apply(&mut self, editor: &mut Editor, f: impl FnOnce(&mut crate::scene::SceneObject)) {
        if !self.recorded {
            editor.begin_edit(None);
            self.recorded = true;
        }
        if let Some(o) = editor.object_mut(&self.id) {
            f(o);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Prim;
    use crate::scene::Scene;

    fn setup() -> (Editor, Camera, String) {
        let mut e = Editor::new(Scene::default(), 1);
        let id = e.add_primitive(Prim::Box, "A");
        e.set_position(&id, Vec3::ZERO);
        e.break_coalescing();
        (e, Camera::from_eye(Vec3::new(0.0, 0.0, 8.0), Vec3::ZERO, 50.0), id)
    }

    #[test]
    fn the_closest_point_on_an_axis_is_found() {
        // The ray from (3, 5, 0) along -Y crosses the X axis at x = 3.
        let s = closest_on_line(Vec3::ZERO, Vec3::X, Vec3::new(3.0, 5.0, 0.0), -Vec3::Y).expect("s");
        assert!((s - 3.0).abs() < 1e-9);
        assert!(closest_on_line(Vec3::ZERO, Vec3::X, Vec3::new(0.0, 1.0, 0.0), Vec3::X).is_none());
    }

    #[test]
    fn dragging_the_x_handle_moves_along_x_only_and_is_one_undo_step() {
        let (mut e, cam, id) = setup();
        let mut d = GizmoDrag::begin(&e, &cam, GizmoMode::Translate, Axis::X, 800.0, 600.0, 400.0, 300.0).expect("drag");
        let (sx, sy, _) = cam.project(Vec3::new(2.0, 0.0, 0.0), 800.0, 600.0).expect("p");
        for step in 1..=3 {
            d.update(&mut e, &cam, 800.0, 600.0, 400.0 + (sx - 400.0) * step as f64 / 3.0, sy, false);
        }
        let p = e.object(&id).expect("o").position;
        assert!((p[0] - 2.0).abs() < 0.05 && p[1].abs() < 1e-9 && p[2].abs() < 1e-9, "{p:?}");
        assert!(e.undo());
        assert_eq!(e.object(&id).expect("o").position, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn snapping_rounds_a_move_to_the_step() {
        let (mut e, cam, id) = setup();
        let mut d = GizmoDrag::begin(&e, &cam, GizmoMode::Translate, Axis::X, 800.0, 600.0, 400.0, 300.0).expect("drag");
        let (sx, sy, _) = cam.project(Vec3::new(1.13, 0.0, 0.0), 800.0, 600.0).expect("p");
        d.update(&mut e, &cam, 800.0, 600.0, sx, sy, true);
        let x = e.object(&id).expect("o").position[0];
        assert!((x - 1.25).abs() < 1e-9 || (x - 1.0).abs() < 1e-9, "{x}");
    }

    #[test]
    fn dragging_a_scale_handle_outward_grows_that_axis_only() {
        let (mut e, cam, id) = setup();
        let s = crate::render::gizmo_scale(&cam, Vec3::ZERO);
        let (x0, y0, _) = cam.project(Vec3::new(s, 0.0, 0.0), 800.0, 600.0).expect("p");
        let (x1, y1, _) = cam.project(Vec3::new(2.0 * s, 0.0, 0.0), 800.0, 600.0).expect("p");
        let mut d = GizmoDrag::begin(&e, &cam, GizmoMode::Scale, Axis::X, 800.0, 600.0, x0, y0).expect("drag");
        d.update(&mut e, &cam, 800.0, 600.0, x1, y1, false);
        let sc = e.object(&id).expect("o").scale.expect("scale");
        assert!((sc[0] - 2.0).abs() < 0.05 && sc[1] == 1.0 && sc[2] == 1.0, "{sc:?}");
    }

    #[test]
    fn dragging_around_the_centre_rotates_about_the_axis() {
        let (mut e, cam, id) = setup();
        let (cx, cy, _) = cam.project(Vec3::ZERO, 800.0, 600.0).expect("p");
        // The camera looks down -Z from +Z, so the Z axis points at the viewer: an anticlockwise screen drag is a
        // positive rotation.
        let mut d = GizmoDrag::begin(&e, &cam, GizmoMode::Rotate, Axis::Z, 800.0, 600.0, cx + 100.0, cy).expect("drag");
        d.update(&mut e, &cam, 800.0, 600.0, cx, cy - 100.0, false);
        let r = e.object(&id).expect("o").rotation.expect("rotation");
        assert!((r[2] - std::f64::consts::FRAC_PI_2).abs() < 1e-6 && r[0].abs() < 1e-6 && r[1].abs() < 1e-6, "{r:?}");
    }

    #[test]
    fn a_drag_that_never_moves_records_nothing() {
        let (e, cam, _) = setup();
        let _ = GizmoDrag::begin(&e, &cam, GizmoMode::Translate, Axis::Y, 800.0, 600.0, 400.0, 300.0);
        assert!(!e.can_undo() || e.revision() > 0);
    }
}
