//! Geometry of elements: outlines, boxes, rotation frames, translation / scaling / rotation, hit testing.
//! Ported from `web/src/apex/editor/geometry.ts`, `pathEdit.ts` and `render.ts`.
//!
//! An element is an axis-aligned local box (`x`, `y`, `w`, `h`) and a rotation about that box's centre. A
//! path's anchors live in the same un-rotated frame; its box is their true bounds.

use crate::element::{Element, Kind, PathPoint};
use crate::geom::{
    dist_to_outline, ellipse_segs, flatten, path_bounds, path_segs, point_in_fill, rect_segs, subpaths, transform_segs, Affine, FillRule, Pt, Rect, Seg,
};
use crate::shapes::to_path;

/// The local box of an element: the true bounds of a path's curves, the stored box for the others.
pub fn elem_bbox(el: &Element) -> Rect {
    if el.kind() == Kind::Path && !el.pts().is_empty() {
        return path_bounds(el.pts(), el.is_closed());
    }
    Rect::new(el.x, el.y, el.w, el.h)
}

/// The centre the element rotates about (the stored box, as the web editor renders it).
pub fn rotation_center(el: &Element) -> Pt {
    Pt::new(el.x + el.w / 2.0, el.y + el.h / 2.0)
}

/// Local frame -> world.
pub fn world_transform(el: &Element) -> Affine {
    if el.rotation == 0.0 {
        return Affine::IDENTITY;
    }
    let c = rotation_center(el);
    Affine::rotate_deg(el.rotation, c.x, c.y)
}

/// A world point into the element's local (un-rotated) frame.
pub fn world_to_local(el: &Element, p: Pt) -> Pt {
    if el.rotation == 0.0 {
        return p;
    }
    let c = rotation_center(el);
    Affine::rotate_deg(-el.rotation, c.x, c.y).apply(p)
}

/// A local point into the world.
pub fn local_to_world(el: &Element, p: Pt) -> Pt {
    world_transform(el).apply(p)
}

/// The outline of a leaf element in its local frame (empty for text, images and containers).
pub fn local_segs(el: &Element) -> Vec<Seg> {
    match el.kind() {
        Kind::Rect => {
            let r = el.corner_radius.unwrap_or(0.0);
            rect_segs(el.x, el.y, el.w, el.h, el.corners.unwrap_or([r, r, r, r]))
        }
        Kind::Ellipse => ellipse_segs(el.x, el.y, el.w, el.h),
        Kind::Path => path_segs(el.pts(), el.is_closed()),
        _ => Vec::new(),
    }
}

/// A compound path (with `move` markers) fills even-odd so merged objects punch real holes.
pub fn fill_rule(el: &Element) -> FillRule {
    if el.kind() == Kind::Path && el.pts().iter().any(PathPoint::is_move) {
        FillRule::EvenOdd
    } else {
        FillRule::NonZero
    }
}

/// The outline of a leaf in world space.
pub fn world_segs(el: &Element) -> Vec<Seg> {
    transform_segs(&local_segs(el), &world_transform(el))
}

/// The element's box corners in the world (rotated with the element), clockwise from the top-left.
pub fn world_corners(el: &Element) -> [Pt; 4] {
    let m = world_transform(el);
    let b = elem_bbox(el);
    let c = b.corners();
    [m.apply(c[0]), m.apply(c[1]), m.apply(c[2]), m.apply(c[3])]
}

/// The axis-aligned box of the element in the world (its rotated box).
pub fn world_bounds(el: &Element) -> Rect {
    let c = world_corners(el);
    let (mut x0, mut y0, mut x1, mut y1) = (c[0].x, c[0].y, c[0].x, c[0].y);
    for p in &c[1..] {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// The union of the world boxes of `els`.
pub fn union_bounds<'a>(els: impl IntoIterator<Item = &'a Element>) -> Option<Rect> {
    els.into_iter().map(world_bounds).reduce(|a, b| a.union(&b))
}

/// Translates an element by `(dx, dy)` (a path's anchors move with it).
pub fn translate(el: &mut Element, dx: f64, dy: f64) {
    el.x += dx;
    el.y += dy;
    if let Some(pts) = el.points.as_mut() {
        for p in pts {
            p.x += dx;
            p.y += dy;
        }
    }
    if el.ty == "symmetry" {
        el.cx = el.cx.map(|v| v + dx);
        el.cy = el.cy.map(|v| v + dy);
    }
}

/// A translated copy.
pub fn translated(el: &Element, dx: f64, dy: f64) -> Element {
    let mut c = el.clone();
    translate(&mut c, dx, dy);
    c
}

fn rot_vec(v: [f64; 2], c: f64, s: f64) -> [f64; 2] {
    [c * v[0] - s * v[1], s * v[0] + c * v[1]]
}

/// Rotates an element about an arbitrary world pivot: its centre follows the rotation and its own angle grows
/// (rendering rotates about the element's own centre, so this is the exact isometry).
pub fn rotate_around(el: &Element, px: f64, py: f64, ang_deg: f64) -> Element {
    if el.is_container() {
        return el.clone();
    }
    let r = ang_deg.to_radians();
    let (si, co) = r.sin_cos();
    let (cx, cy) = (el.x + el.w / 2.0, el.y + el.h / 2.0);
    let nx = px + co * (cx - px) - si * (cy - py);
    let ny = py + si * (cx - px) + co * (cy - py);
    let mut out = translated(el, nx - cx, ny - cy);
    out.rotation = (((el.rotation + ang_deg) % 360.0) + 360.0) % 360.0;
    out
}

/// Bakes the element's rotation into its geometry (paths and the shapes converted to paths), so its anchors
/// can be edited without the rotation centre moving under them.
pub fn bake_rotation(el: &Element) -> Element {
    if el.rotation == 0.0 {
        return el.clone();
    }
    let mut p = if el.kind() == Kind::Path { el.clone() } else { to_path(el) };
    if p.kind() != Kind::Path {
        return el.clone();
    }
    let c = rotation_center(&p);
    let r = p.rotation.to_radians();
    let (s, co) = r.sin_cos();
    if let Some(pts) = p.points.as_mut() {
        for pt in pts.iter_mut() {
            let (dx, dy) = (pt.x - c.x, pt.y - c.y);
            pt.x = c.x + co * dx - s * dy;
            pt.y = c.y + s * dx + co * dy;
            pt.h_in = pt.h_in.map(|h| rot_vec(h, co, s));
            pt.h_out = pt.h_out.map(|h| rot_vec(h, co, s));
        }
    }
    p.rotation = 0.0;
    refresh_box(&mut p);
    p
}

/// Recomputes the stored box of a path from its anchors.
pub fn refresh_box(el: &mut Element) {
    if el.kind() == Kind::Path && !el.pts().is_empty() {
        let b = path_bounds(el.pts(), el.is_closed());
        el.x = b.x;
        el.y = b.y;
        el.w = b.w;
        el.h = b.h;
    }
}

/// Scales an element by `(sx, sy)` about `(ax, ay)` given in a frame rotated by `ang` degrees about `(px, py)`
/// (the web's `scaleElementInFrame`). A rect / ellipse keeps its type for an axis-aligned scale and becomes a
/// path otherwise.
#[allow(clippy::too_many_arguments)]
pub fn scale_in_frame(el: &Element, px: f64, py: f64, ang: f64, ax: f64, ay: f64, sx: f64, sy: f64) -> Element {
    let ar = ang.to_radians();
    let (s, c) = ar.sin_cos();
    let to_local = |x: f64, y: f64| {
        let (dx, dy) = (x - px, y - py);
        (px + c * dx + s * dy, py - s * dx + c * dy)
    };
    let to_world = |lx: f64, ly: f64| {
        let (dx, dy) = (lx - px, ly - py);
        (px + c * dx - s * dy, py + s * dx + c * dy)
    };
    let m = |x: f64, y: f64| {
        let (lx, ly) = to_local(x, y);
        to_world(ax + (lx - ax) * sx, ay + (ly - ay) * sy)
    };
    let l = |vx: f64, vy: f64| {
        let (llx, lly) = (c * vx + s * vy, -s * vx + c * vy);
        let (xx, yy) = (llx * sx, lly * sy);
        [c * xx - s * yy, s * xx + c * yy]
    };
    let axis_aligned = ang % 360.0 == 0.0;
    match el.kind() {
        Kind::Symmetry => {
            let mut o = el.clone();
            if let (Some(cx), Some(cy)) = (el.cx, el.cy) {
                let (nx, ny) = m(cx, cy);
                o.cx = Some(nx);
                o.cy = Some(ny);
            }
            o
        }
        Kind::Group => el.clone(),
        Kind::Path => {
            let mut o = el.clone();
            if let Some(pts) = o.points.as_mut() {
                for p in pts.iter_mut() {
                    let (nx, ny) = m(p.x, p.y);
                    p.x = nx;
                    p.y = ny;
                    p.h_in = p.h_in.map(|h| l(h[0], h[1]));
                    p.h_out = p.h_out.map(|h| l(h[0], h[1]));
                }
            }
            refresh_box(&mut o);
            o
        }
        Kind::Rect | Kind::Ellipse => {
            if axis_aligned && el.rotation == 0.0 {
                let (x1, y1) = m(el.x, el.y);
                let (x2, y2) = m(el.x + el.w, el.y + el.h);
                let mut o = el.clone();
                o.x = x1.min(x2);
                o.y = y1.min(y2);
                o.w = (x2 - x1).abs();
                o.h = (y2 - y1).abs();
                if el.kind() == Kind::Rect {
                    if let Some(r) = el.corner_radius.filter(|r| *r != 0.0) {
                        o.corner_radius = Some(r * sx.abs().min(sy.abs()));
                    }
                }
                o
            } else {
                scale_in_frame(&to_path(el), px, py, ang, ax, ay, sx, sy)
            }
        }
        _ => {
            let (x1, y1) = m(el.x, el.y);
            let (x2, y2) = m(el.x + el.w, el.y + el.h);
            let mut o = el.clone();
            o.x = x1.min(x2);
            o.y = y1.min(y2);
            o.w = (x2 - x1).abs();
            o.h = (y2 - y1).abs();
            if el.kind() == Kind::Text {
                o.font_size = Some((el.font_size.unwrap_or(16.0) * sy.abs()).max(1.0));
            }
            o
        }
    }
}

/// Fits a leaf's geometry to the local box `target` (no rotation involved): paths scale their anchors, the
/// other types take the box; a text's font size follows the height ratio.
pub fn fit_to_box(el: &Element, target: Rect) -> Element {
    let b = elem_bbox(el);
    let sx = if b.w.abs() < 1e-9 { 1.0 } else { target.w / b.w };
    let sy = if b.h.abs() < 1e-9 { 1.0 } else { target.h / b.h };
    match el.kind() {
        Kind::Path => {
            let mut o = el.clone();
            if let Some(pts) = o.points.as_mut() {
                for p in pts.iter_mut() {
                    p.x = target.x + (p.x - b.x) * sx;
                    p.y = target.y + (p.y - b.y) * sy;
                    p.h_in = p.h_in.map(|h| [h[0] * sx, h[1] * sy]);
                    p.h_out = p.h_out.map(|h| [h[0] * sx, h[1] * sy]);
                }
            }
            o.x = target.x;
            o.y = target.y;
            o.w = target.w;
            o.h = target.h;
            o
        }
        _ => {
            let mut o = el.clone();
            o.x = target.x;
            o.y = target.y;
            o.w = target.w;
            o.h = target.h;
            if el.kind() == Kind::Text {
                o.font_size = Some((el.font_size.unwrap_or(16.0) * sy.abs()).max(1.0));
            }
            o
        }
    }
}

/// Resizes a single leaf to the local box `new_box` of its (rotated) frame, keeping the rotation visually
/// anchored: the box centre is carried through the old rotation (so dragging one side of a rotated shape keeps
/// the opposite side in place).
pub fn resize_single(orig: &Element, new_box: Rect) -> Element {
    let old_c = rotation_center(orig);
    let mut o = fit_to_box(orig, new_box);
    // The new box centre, as it is in the local frame, then rotated about the OLD pivot into the world.
    let local_c = new_box.center();
    let want = Affine::rotate_deg(orig.rotation, old_c.x, old_c.y).apply(local_c);
    let have = Pt::new(o.x + o.w / 2.0, o.y + o.h / 2.0);
    translate(&mut o, want.x - have.x, want.y - have.y);
    o
}

/// Precise, rotation-aware hit test of a leaf: its fill region (when it has a fill) or a band around its
/// outline (at least `grab / zoom` wide).
pub fn hit_test(el: &Element, p: Pt, zoom: f64) -> bool {
    if el.is_container() {
        return false;
    }
    let lp = world_to_local(el, p);
    match el.kind() {
        Kind::Text | Kind::Image => {
            let pad = 2.0 / zoom;
            lp.x >= el.x - pad && lp.x <= el.x + el.w + pad && lp.y >= el.y - pad && lp.y <= el.y + el.h + pad
        }
        Kind::Unknown => false,
        _ => {
            let segs = local_segs(el);
            if segs.is_empty() {
                return false;
            }
            let polys = flatten(&segs, 24);
            if !el.fill.is_none() && point_in_fill(&polys, lp, fill_rule(el)) {
                return true;
            }
            let grab = 8.0 / zoom;
            let sw = el.stroke.as_ref().map(|s| s.width.max(0.0)).unwrap_or(0.0);
            dist_to_outline(&polys, lp) <= sw.max(grab) / 2.0
        }
    }
}

/// The interior angle readout is not needed by the desktop editor; this returns the anchors of a path in the
/// world (for node hit testing), paired with their index.
pub fn world_anchors(el: &Element) -> Vec<(usize, Pt)> {
    let m = world_transform(el);
    el.pts().iter().enumerate().map(|(i, p)| (i, m.apply(Pt::new(p.x, p.y)))).collect()
}

/// Sub-path index ranges of a path element (re-exported for the editor).
pub fn path_subpaths(el: &Element) -> Vec<(usize, usize)> {
    subpaths(el.pts())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::{Fill, Stroke};

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Element {
        let mut e = Element::with_type("r", "rect", "Rect");
        (e.x, e.y, e.w, e.h) = (x, y, w, h);
        e.fill = Fill::solid("#ff0000");
        e
    }

    #[test]
    fn a_rotated_rect_is_hit_where_it_is_drawn() {
        let mut r = rect(0.0, 0.0, 100.0, 20.0);
        r.rotation = 90.0;
        // Rotated 90 degrees about (50, 10): it now spans x in 40..60, y in -40..60.
        assert!(hit_test(&r, Pt::new(50.0, 50.0), 1.0));
        assert!(!hit_test(&r, Pt::new(90.0, 10.0), 1.0));
    }

    #[test]
    fn an_unfilled_shape_is_only_hit_on_its_outline() {
        let mut r = rect(0.0, 0.0, 100.0, 100.0);
        r.fill = Fill::None;
        r.stroke = Some(Stroke::new("#000000", 2.0));
        assert!(!hit_test(&r, Pt::new(50.0, 50.0), 1.0));
        assert!(hit_test(&r, Pt::new(2.0, 50.0), 1.0));
        // A comfortable grab band at low zoom.
        assert!(hit_test(&r, Pt::new(-10.0, 50.0), 0.25));
    }

    #[test]
    fn rotate_around_a_pivot_moves_the_centre_and_adds_the_angle() {
        let r = rect(10.0, 0.0, 20.0, 20.0);
        let o = rotate_around(&r, 0.0, 10.0, 90.0);
        // The centre (20, 10) turned 90 degrees about (0, 10) lands on (0, 30).
        let c = rotation_center(&o);
        assert!((c.x - 0.0).abs() < 1e-9 && (c.y - 30.0).abs() < 1e-9, "{c:?}");
        assert_eq!(o.rotation, 90.0);
    }

    #[test]
    fn scaling_a_rect_in_an_axis_frame_keeps_its_type_and_scales_the_radius() {
        let mut r = rect(10.0, 10.0, 100.0, 50.0);
        r.corner_radius = Some(10.0);
        let o = scale_in_frame(&r, 0.0, 0.0, 0.0, 10.0, 10.0, 2.0, 2.0);
        assert_eq!((o.ty.as_str(), o.x, o.y, o.w, o.h, o.corner_radius), ("rect", 10.0, 10.0, 200.0, 100.0, Some(20.0)));
    }

    #[test]
    fn scaling_a_rotated_rect_turns_it_into_a_path() {
        let mut r = rect(0.0, 0.0, 10.0, 10.0);
        r.rotation = 30.0;
        let o = scale_in_frame(&r, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 1.0);
        assert_eq!(o.ty, "path");
    }

    #[test]
    fn resizing_a_rotated_shape_keeps_the_opposite_side_fixed() {
        let mut r = rect(0.0, 0.0, 100.0, 40.0);
        r.rotation = 90.0;
        let before = world_corners(&r);
        // Drag the right edge (local) from x = 100 to x = 160: the local left edge stays.
        let o = resize_single(&r, Rect::new(0.0, 0.0, 160.0, 40.0));
        let after = world_corners(&o);
        // The local top-left corner (index 0) must not move in the world.
        assert!((before[0].x - after[0].x).abs() < 1e-9 && (before[0].y - after[0].y).abs() < 1e-9, "{before:?} {after:?}");
        assert_eq!(o.w, 160.0);
    }

    #[test]
    fn baking_a_rotated_ellipse_gives_an_unrotated_path_at_the_same_place() {
        let mut e = Element::with_type("e", "ellipse", "E");
        (e.x, e.y, e.w, e.h, e.rotation) = (0.0, 0.0, 100.0, 40.0, 90.0);
        let before = world_bounds(&e);
        let p = bake_rotation(&e);
        assert_eq!((p.ty.as_str(), p.rotation), ("path", 0.0));
        let b = elem_bbox(&p);
        assert!((b.x - before.x).abs() < 1e-6 && (b.w - before.w).abs() < 1e-6 && (b.h - before.h).abs() < 1e-6, "{b:?} {before:?}");
    }

    #[test]
    fn translating_a_path_moves_its_anchors_and_box() {
        let mut p = Element::with_type("p", "path", "P");
        p.points = Some(vec![PathPoint::at(0.0, 0.0), PathPoint::at(10.0, 10.0)]);
        translate(&mut p, 5.0, -5.0);
        assert_eq!((p.pts()[1].x, p.pts()[1].y, p.x, p.y), (15.0, 5.0, 5.0, -5.0));
    }
}
