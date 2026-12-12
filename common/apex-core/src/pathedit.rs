//! Anchor and handle editing of bézier paths (the direct-selection tool), ported from
//! `web/src/apex/editor/pathEdit.ts`. Every function works in the path's local frame (rotation baked in first,
//! see [`crate::ops::bake_rotation`]) and returns the edited element with its box refreshed.

use crate::element::{Element, PathPoint};
use crate::geom::{cubic_at, Pt};
use crate::ops::refresh_box;

/// How an anchor's handles behave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorType {
    /// A cusp: no handles.
    Sharp,
    /// Collinear handles (their own lengths).
    Smooth,
    /// Mirrored, equal-length handles.
    Symmetric,
    /// Auto tangent from the neighbours, kept up to date as they move.
    Smart,
}

/// The closest point of a path to a location.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Nearest {
    /// The segment `seg -> seg + 1`.
    pub seg: usize,
    pub t: f64,
    pub pt: Pt,
    pub dist: f64,
}

fn abs_handle(p: &PathPoint, out: bool) -> Pt {
    match if out { p.h_out } else { p.h_in } {
        Some([hx, hy]) => Pt::new(p.x + hx, p.y + hy),
        None => Pt::new(p.x, p.y),
    }
}

/// The point at `t` of the segment from anchor `a` to anchor `b`.
pub fn segment_at(a: &PathPoint, b: &PathPoint, t: f64) -> Pt {
    cubic_at(Pt::new(a.x, a.y), abs_handle(a, true), abs_handle(b, false), Pt::new(b.x, b.y), t)
}

/// The closest point of the path to `p` (the closing segment included for a closed path).
pub fn nearest_on_path(el: &Element, p: Pt) -> Option<Nearest> {
    let pts = el.pts();
    let n = pts.len();
    if n < 2 {
        return None;
    }
    let last = if el.is_closed() { n } else { n - 1 };
    let mut best: Option<Nearest> = None;
    for i in 0..last {
        let (a, b) = (&pts[i], &pts[(i + 1) % n]);
        if b.is_move() {
            continue;
        }
        for s in 0..=24 {
            let t = s as f64 / 24.0;
            let q = segment_at(a, b, t);
            let d = q.dist(p);
            if best.is_none_or(|bst| d < bst.dist) {
                best = Some(Nearest { seg: i, t, pt: q, dist: d });
            }
        }
    }
    // Refine around the coarse winner (the distance is unimodal over one sample step).
    if let Some(b) = best.as_mut() {
        let (a, c) = (&pts[b.seg], &pts[(b.seg + 1) % n]);
        let (mut lo, mut hi) = ((b.t - 1.0 / 24.0).max(0.0), (b.t + 1.0 / 24.0).min(1.0));
        for _ in 0..30 {
            let (m1, m2) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
            if segment_at(a, c, m1).dist(p) < segment_at(a, c, m2).dist(p) {
                hi = m2;
            } else {
                lo = m1;
            }
        }
        b.t = (lo + hi) / 2.0;
        b.pt = segment_at(a, c, b.t);
        b.dist = b.pt.dist(p);
    }
    best
}

/// Splits the segment after anchor `seg` at `t` (de Casteljau), inserting an anchor that keeps the curve exact.
pub fn insert_anchor(el: &Element, seg: usize, t: f64) -> Element {
    let mut out = el.clone();
    let Some(pts) = out.points.as_mut() else { return out };
    let n = pts.len();
    if n < 2 || seg >= n {
        return out;
    }
    let bi = (seg + 1) % n;
    let (a, b) = (pts[seg].clone(), pts[bi].clone());
    let p0 = Pt::new(a.x, a.y);
    let p1 = abs_handle(&a, true);
    let p2 = abs_handle(&b, false);
    let p3 = Pt::new(b.x, b.y);
    let lerp = |u: Pt, v: Pt| Pt::new(u.x + (v.x - u.x) * t, u.y + (v.y - u.y) * t);
    let (ab, bc, cd) = (lerp(p0, p1), lerp(p1, p2), lerp(p2, p3));
    let (abc, bcd) = (lerp(ab, bc), lerp(bc, cd));
    let f = lerp(abc, bcd);
    pts[seg].h_out = Some([ab.x - a.x, ab.y - a.y]);
    pts[bi].h_in = Some([cd.x - b.x, cd.y - b.y]);
    let np = PathPoint { x: f.x, y: f.y, h_in: Some([abc.x - f.x, abc.y - f.y]), h_out: Some([bcd.x - f.x, bcd.y - f.y]), ..PathPoint::default() };
    pts.insert(seg + 1, np);
    refresh_box(&mut out);
    out
}

/// The neighbours of anchor `idx` inside its own sub-path (open ends have none on one side).
pub fn anchor_neighbours(pts: &[PathPoint], idx: usize, closed: bool) -> (Option<usize>, Option<usize>) {
    let mut start = 0;
    for i in (0..=idx).rev() {
        if i == 0 || pts[i].is_move() {
            start = i;
            break;
        }
    }
    let mut end = pts.len() - 1;
    for (i, p) in pts.iter().enumerate().skip(idx + 1) {
        if p.is_move() {
            end = i - 1;
            break;
        }
    }
    let n = end - start + 1;
    let rel = idx - start;
    let is_trailing = end == pts.len() - 1;
    let sub_closed = start > 0 || !is_trailing || closed;
    let prev = if rel > 0 { Some(start + rel - 1) } else if sub_closed && n > 1 { Some(end) } else { None };
    let next = if rel + 1 < n { Some(start + rel + 1) } else if sub_closed && n > 1 { Some(start) } else { None };
    (prev, next)
}

fn tangent(pts: &[PathPoint], idx: usize, prev: Option<usize>, next: Option<usize>) -> Option<(f64, f64)> {
    let p = &pts[idx];
    let (tx, ty) = match (prev, next) {
        (Some(a), Some(b)) => (pts[b].x - pts[a].x, pts[b].y - pts[a].y),
        (None, Some(b)) => (pts[b].x - p.x, pts[b].y - p.y),
        (Some(a), None) => (p.x - pts[a].x, p.y - pts[a].y),
        (None, None) => return None,
    };
    let l = tx.hypot(ty).max(1e-12);
    Some((tx / l, ty / l))
}

/// Converts an anchor to `ty` (the direct-selection toolbar's node kinds).
pub fn convert_anchor(el: &Element, idx: usize, ty: AnchorType) -> Element {
    let mut out = el.clone();
    let closed = el.is_closed();
    let Some(pts) = out.points.as_mut() else { return out };
    if idx >= pts.len() {
        return out;
    }
    if ty != AnchorType::Smart {
        pts[idx].auto = None;
    }
    if ty == AnchorType::Sharp {
        pts[idx].h_in = None;
        pts[idx].h_out = None;
        return out;
    }
    let (prev, next) = anchor_neighbours(pts, idx, closed);
    let Some((tx, ty_)) = tangent(pts, idx, prev, next) else { return out };
    let p = pts[idx].clone();
    let d_prev = prev.map(|a| (p.x - pts[a].x).hypot(p.y - pts[a].y)).unwrap_or(0.0);
    let d_next = next.map(|b| (pts[b].x - p.x).hypot(pts[b].y - p.y)).unwrap_or(0.0);
    let len = |h: Option<[f64; 2]>| h.map(|v| v[0].hypot(v[1]));
    match ty {
        AnchorType::Symmetric => {
            let cur = len(p.h_in).unwrap_or(0.0).max(len(p.h_out).unwrap_or(0.0));
            let l = if cur > 0.01 { cur } else { (d_prev + d_next) / 2.0 * 0.33 };
            pts[idx].h_in = prev.map(|_| [-tx * l, -ty_ * l]);
            pts[idx].h_out = next.map(|_| [tx * l, ty_ * l]);
        }
        AnchorType::Smart => {
            pts[idx].auto = Some(true);
            pts[idx].h_in = prev.map(|_| [-tx * d_prev * 0.33, -ty_ * d_prev * 0.33]);
            pts[idx].h_out = next.map(|_| [tx * d_next * 0.33, ty_ * d_next * 0.33]);
        }
        _ => {
            let in_len = len(p.h_in).unwrap_or(d_prev * 0.33);
            let out_len = len(p.h_out).unwrap_or(d_next * 0.33);
            pts[idx].h_in = prev.map(|_| [-tx * in_len, -ty_ * in_len]);
            pts[idx].h_out = next.map(|_| [tx * out_len, ty_ * out_len]);
        }
    }
    out
}

/// Classifies an anchor for the toolbar's active state (`None` = a broken, non-collinear tangent).
pub fn classify_anchor(el: &Element, idx: usize) -> Option<AnchorType> {
    let p = el.pts().get(idx)?;
    if p.is_auto() {
        return Some(AnchorType::Smart);
    }
    match (p.h_in, p.h_out) {
        (None, None) => Some(AnchorType::Sharp),
        (Some(_), None) | (None, Some(_)) => Some(AnchorType::Smooth),
        (Some(a), Some(b)) => {
            let (la, lb) = (a[0].hypot(a[1]), b[0].hypot(b[1]));
            let cross = a[0] * b[1] - a[1] * b[0];
            let dot = a[0] * b[0] + a[1] * b[1];
            if cross.abs() < la * lb * 0.03 && dot < 0.0 {
                Some(if (la - lb).abs() < la.max(lb).max(1.0) * 0.06 { AnchorType::Symmetric } else { AnchorType::Smooth })
            } else {
                None
            }
        }
    }
}

/// Recomputes the handles of every auto-smooth anchor from its neighbours.
pub fn reflow_auto(pts: &mut [PathPoint], closed: bool) {
    if !pts.iter().any(PathPoint::is_auto) {
        return;
    }
    for i in 0..pts.len() {
        if !pts[i].is_auto() {
            continue;
        }
        let (prev, next) = anchor_neighbours(pts, i, closed);
        let Some((tx, ty)) = tangent(pts, i, prev, next) else { continue };
        let p = pts[i].clone();
        let d_prev = prev.map(|a| (p.x - pts[a].x).hypot(p.y - pts[a].y)).unwrap_or(0.0);
        let d_next = next.map(|b| (pts[b].x - p.x).hypot(pts[b].y - p.y)).unwrap_or(0.0);
        pts[i].h_in = prev.map(|_| [-tx * d_prev * 0.33, -ty * d_prev * 0.33]);
        pts[i].h_out = next.map(|_| [tx * d_next * 0.33, ty * d_next * 0.33]);
    }
}

/// Moves anchors (with their handles) by `(dx, dy)`.
pub fn move_anchors(el: &Element, idxs: &[usize], dx: f64, dy: f64) -> Element {
    let mut out = el.clone();
    let closed = el.is_closed();
    if let Some(pts) = out.points.as_mut() {
        for &i in idxs {
            if let Some(p) = pts.get_mut(i) {
                p.x += dx;
                p.y += dy;
            }
        }
        reflow_auto(pts, closed);
    }
    refresh_box(&mut out);
    out
}

/// Drags the handle of anchor `idx` to the absolute position `pos`. Unless `break_symmetry`, the opposite
/// handle (when there is one) is mirrored in direction and keeps its own length: a smooth anchor stays smooth.
pub fn set_handle(el: &Element, idx: usize, out_handle: bool, pos: Pt, break_symmetry: bool) -> Element {
    let mut out = el.clone();
    if let Some(pts) = out.points.as_mut() {
        if let Some(p) = pts.get_mut(idx) {
            let v = [pos.x - p.x, pos.y - p.y];
            p.auto = None;
            let (this, other) = if out_handle { (&mut p.h_out, p.h_in) } else { (&mut p.h_in, p.h_out) };
            *this = Some(v);
            let l = v[0].hypot(v[1]);
            if !break_symmetry && l > 1e-9 {
                if let Some(o) = other {
                    let ol = o[0].hypot(o[1]);
                    let m = [-v[0] / l * ol, -v[1] / l * ol];
                    if out_handle {
                        p.h_in = Some(m);
                    } else {
                        p.h_out = Some(m);
                    }
                }
            }
        }
    }
    refresh_box(&mut out);
    out
}

/// Deletes anchors. A path left with fewer than two anchors comes back as `None` (delete the element).
pub fn delete_anchors(el: &Element, idxs: &[usize]) -> Option<Element> {
    let mut out = el.clone();
    let closed = el.is_closed();
    let pts = out.points.as_mut()?;
    let mut keep: Vec<PathPoint> = Vec::with_capacity(pts.len());
    let mut carry_move = false;
    for (i, p) in pts.iter().enumerate() {
        if idxs.contains(&i) {
            // Deleting the first anchor of a sub-path hands its `move` marker to the next one.
            carry_move = carry_move || p.is_move();
            continue;
        }
        let mut q = p.clone();
        if carry_move {
            q.move_to = Some(true);
            carry_move = false;
        }
        keep.push(q);
    }
    if keep.len() < 2 {
        return None;
    }
    reflow_auto(&mut keep, closed);
    *pts = keep;
    refresh_box(&mut out);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::path_bounds;

    fn line() -> Element {
        let mut e = Element::with_type("p", "path", "Path");
        e.points = Some(vec![PathPoint::at(0.0, 0.0), PathPoint::at(100.0, 0.0)]);
        e.closed = Some(false);
        refresh_box(&mut e);
        e
    }

    fn triangle() -> Element {
        let mut e = Element::with_type("t", "path", "Triangle");
        e.points = Some(vec![PathPoint::at(0.0, 0.0), PathPoint::at(100.0, 0.0), PathPoint::at(50.0, 80.0)]);
        e.closed = Some(true);
        e
    }

    #[test]
    fn the_nearest_point_of_a_segment_is_found_with_its_parameter() {
        let n = nearest_on_path(&line(), Pt::new(25.0, 7.0)).expect("hit");
        assert_eq!(n.seg, 0);
        assert!((n.pt.x - 25.0).abs() < 0.2 && (n.dist - 7.0).abs() < 0.2, "{n:?}");
    }

    #[test]
    fn inserting_an_anchor_keeps_a_curve_exact() {
        let mut e = line();
        if let Some(p) = e.points.as_mut() {
            p[0].h_out = Some([0.0, -60.0]);
            p[1].h_in = Some([0.0, -60.0]);
        }
        let before = segment_at(&e.pts()[0], &e.pts()[1], 0.5);
        let o = insert_anchor(&e, 0, 0.5);
        assert_eq!(o.pts().len(), 3);
        assert!((o.pts()[1].x - before.x).abs() < 1e-9 && (o.pts()[1].y - before.y).abs() < 1e-9);
        // The two halves still reach the same bulge.
        let b = path_bounds(o.pts(), false);
        assert!((b.y - path_bounds(e.pts(), false).y).abs() < 1e-6);
    }

    #[test]
    fn converting_to_smooth_gives_collinear_handles_and_to_sharp_removes_them() {
        let e = triangle();
        let s = convert_anchor(&e, 1, AnchorType::Symmetric);
        assert_eq!(classify_anchor(&s, 1), Some(AnchorType::Symmetric));
        let k = convert_anchor(&s, 1, AnchorType::Sharp);
        assert_eq!(classify_anchor(&k, 1), Some(AnchorType::Sharp));
        let a = convert_anchor(&e, 1, AnchorType::Smart);
        assert!(a.pts()[1].is_auto());
    }

    #[test]
    fn dragging_a_handle_mirrors_the_other_one_unless_alt() {
        let e = convert_anchor(&triangle(), 1, AnchorType::Symmetric);
        let o = set_handle(&e, 1, true, Pt::new(100.0, 30.0), false);
        let (i, ou) = (o.pts()[1].h_in.expect("in"), o.pts()[1].h_out.expect("out"));
        assert!((ou[0] - 0.0).abs() < 1e-9 && (ou[1] - 30.0).abs() < 1e-9);
        assert!(i[1] < 0.0 && i[0].abs() < 1e-9, "the in handle points the other way: {i:?}");
        let b = set_handle(&e, 1, true, Pt::new(100.0, 30.0), true);
        assert_eq!(b.pts()[1].h_in, e.pts()[1].h_in);
    }

    #[test]
    fn moving_an_anchor_refreshes_the_box_and_reflows_auto_neighbours() {
        let e = convert_anchor(&triangle(), 2, AnchorType::Smart);
        let m = move_anchors(&e, &[0], -50.0, 0.0);
        assert!((m.x + 50.0).abs() < 1e-9);
        assert_ne!(m.pts()[2].h_out, e.pts()[2].h_out, "the auto anchor re-derived its handles");
    }

    #[test]
    fn deleting_anchors_keeps_at_least_two() {
        let e = triangle();
        assert_eq!(delete_anchors(&e, &[1]).map(|p| p.pts().len()), Some(2));
        assert!(delete_anchors(&e, &[0, 1]).is_none());
    }
}
