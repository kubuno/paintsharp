//! Plane geometry of the Apex engine: points, rectangles, affine maps, path segments (cubic Béziers),
//! flattening, exact bounds with curve extrema, and the point-in-path / distance-to-stroke tests the hit
//! testing is made of. Ported from `web/src/apex/editor/geometry.ts` (`pathBounds`) and `render.ts`
//! (`buildPathInto`). No allocation tricks, no platform types: it builds for `wasm32-unknown-unknown`.

use crate::element::PathPoint;

/// A point of the plane (world units: the document's pixels).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Pt {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn dist(self, o: Pt) -> f64 {
        (self.x - o.x).hypot(self.y - o.y)
    }
}

/// An axis-aligned rectangle (`x`, `y` = top-left; `w`, `h` >= 0 once normalised).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    /// The rectangle through two opposite corners.
    pub fn from_corners(a: Pt, b: Pt) -> Self {
        Self { x: a.x.min(b.x), y: a.y.min(b.y), w: (a.x - b.x).abs(), h: (a.y - b.y).abs() }
    }
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    pub fn center(&self) -> Pt {
        Pt::new(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn contains(&self, p: Pt) -> bool {
        p.x >= self.x && p.x <= self.right() && p.y >= self.y && p.y <= self.bottom()
    }
    pub fn intersects(&self, o: &Rect) -> bool {
        self.x <= o.right() && o.x <= self.right() && self.y <= o.bottom() && o.y <= self.bottom()
    }
    pub fn union(&self, o: &Rect) -> Rect {
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect { x, y, w: self.right().max(o.right()) - x, h: self.bottom().max(o.bottom()) - y }
    }
    pub fn inflate(&self, d: f64) -> Rect {
        Rect { x: self.x - d, y: self.y - d, w: self.w + 2.0 * d, h: self.h + 2.0 * d }
    }
    /// The four corners clockwise from the top-left.
    pub fn corners(&self) -> [Pt; 4] {
        [Pt::new(self.x, self.y), Pt::new(self.right(), self.y), Pt::new(self.right(), self.bottom()), Pt::new(self.x, self.bottom())]
    }
}

/// An affine map `(x, y) -> (a x + c y + e, b x + d y + f)` (the canvas' `setTransform` order).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Affine {
    pub const IDENTITY: Affine = Affine { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0 };

    pub fn translate(dx: f64, dy: f64) -> Self {
        Self { e: dx, f: dy, ..Self::IDENTITY }
    }
    pub fn scale(sx: f64, sy: f64) -> Self {
        Self { a: sx, d: sy, ..Self::IDENTITY }
    }
    /// A rotation by `deg` degrees (clockwise on screen, y pointing down) about `(cx, cy)`.
    pub fn rotate_deg(deg: f64, cx: f64, cy: f64) -> Self {
        let r = deg.to_radians();
        let (s, c) = r.sin_cos();
        Self { a: c, b: s, c: -s, d: c, e: cx - c * cx + s * cy, f: cy - s * cx - c * cy }
    }
    /// `self` applied after `first` (`self * first`): the point goes through `first`, then `self`.
    pub fn after(&self, first: &Affine) -> Affine {
        Affine {
            a: self.a * first.a + self.c * first.b,
            b: self.b * first.a + self.d * first.b,
            c: self.a * first.c + self.c * first.d,
            d: self.b * first.c + self.d * first.d,
            e: self.a * first.e + self.c * first.f + self.e,
            f: self.b * first.e + self.d * first.f + self.f,
        }
    }
    pub fn apply(&self, p: Pt) -> Pt {
        Pt::new(self.a * p.x + self.c * p.y + self.e, self.b * p.x + self.d * p.y + self.f)
    }
    /// The vector `v` mapped without the translation.
    pub fn apply_vec(&self, v: Pt) -> Pt {
        Pt::new(self.a * v.x + self.c * v.y, self.b * v.x + self.d * v.y)
    }
    pub fn invert(&self) -> Option<Affine> {
        let det = self.a * self.d - self.b * self.c;
        if det.abs() < 1e-12 {
            return None;
        }
        let (a, b, c, d) = (self.d / det, -self.b / det, -self.c / det, self.a / det);
        Some(Affine { a, b, c, d, e: -(a * self.e + c * self.f), f: -(b * self.e + d * self.f) })
    }
}

/// The fill rule of a path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillRule {
    NonZero,
    EvenOdd,
}

/// One drawing command of a path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    MoveTo(Pt),
    LineTo(Pt),
    CubicTo(Pt, Pt, Pt),
    Close,
}

/// The kappa constant of a quarter-circle cubic.
pub const KAPPA: f64 = 0.552_284_749_830_793_6;

fn handle_abs(p: &PathPoint, out: bool) -> Pt {
    let h = if out { p.h_out } else { p.h_in };
    match h {
        Some([hx, hy]) => Pt::new(p.x + hx, p.y + hy),
        None => Pt::new(p.x, p.y),
    }
}

fn cubic_between(a: &PathPoint, b: &PathPoint) -> Seg {
    Seg::CubicTo(handle_abs(a, true), handle_abs(b, false), Pt::new(b.x, b.y))
}

/// The segments of a bézier path (the web's `buildPathInto`): a `move` point starts a new sub-path; when
/// `closed`, each sub-path is closed with the segment back to its first anchor.
pub fn path_segs(pts: &[PathPoint], closed: bool) -> Vec<Seg> {
    let mut out = Vec::new();
    if pts.is_empty() {
        return out;
    }
    out.push(Seg::MoveTo(Pt::new(pts[0].x, pts[0].y)));
    let mut sub_start = 0usize;
    let close_sub = |out: &mut Vec<Seg>, end: usize, sub_start: usize| {
        if closed && end > sub_start {
            out.push(cubic_between(&pts[end], &pts[sub_start]));
            out.push(Seg::Close);
        }
    };
    for i in 1..pts.len() {
        if pts[i].is_move() {
            close_sub(&mut out, i - 1, sub_start);
            out.push(Seg::MoveTo(Pt::new(pts[i].x, pts[i].y)));
            sub_start = i;
            continue;
        }
        out.push(cubic_between(&pts[i - 1], &pts[i]));
    }
    close_sub(&mut out, pts.len() - 1, sub_start);
    out
}

/// The sub-paths of a point list (split on `move` markers), as index ranges `(start, end)` inclusive.
pub fn subpaths(pts: &[PathPoint]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0usize;
    for (i, p) in pts.iter().enumerate().skip(1) {
        if p.is_move() {
            out.push((start, i - 1));
            start = i;
        }
    }
    if !pts.is_empty() {
        out.push((start, pts.len() - 1));
    }
    out
}

/// A rectangle as segments, with per-corner radii `[tl, tr, br, bl]` (clamped to half the sides).
pub fn rect_segs(x: f64, y: f64, w: f64, h: f64, radii: [f64; 4]) -> Vec<Seg> {
    let (w, h) = (w.abs(), h.abs());
    let lim = (w / 2.0).min(h / 2.0).max(0.0);
    let r: Vec<f64> = radii.iter().map(|v| v.max(0.0).min(lim)).collect();
    let (tl, tr, br, bl) = (r[0], r[1], r[2], r[3]);
    let p = Pt::new;
    let mut s = vec![Seg::MoveTo(p(x + tl, y)), Seg::LineTo(p(x + w - tr, y))];
    if tr > 0.0 {
        s.push(Seg::CubicTo(p(x + w - tr + tr * KAPPA, y), p(x + w, y + tr - tr * KAPPA), p(x + w, y + tr)));
    }
    s.push(Seg::LineTo(p(x + w, y + h - br)));
    if br > 0.0 {
        s.push(Seg::CubicTo(p(x + w, y + h - br + br * KAPPA), p(x + w - br + br * KAPPA, y + h), p(x + w - br, y + h)));
    }
    s.push(Seg::LineTo(p(x + bl, y + h)));
    if bl > 0.0 {
        s.push(Seg::CubicTo(p(x + bl - bl * KAPPA, y + h), p(x, y + h - bl + bl * KAPPA), p(x, y + h - bl)));
    }
    s.push(Seg::LineTo(p(x, y + tl)));
    if tl > 0.0 {
        s.push(Seg::CubicTo(p(x, y + tl - tl * KAPPA), p(x + tl - tl * KAPPA, y), p(x + tl, y)));
    }
    s.push(Seg::Close);
    s
}

/// An ellipse inscribed in the box, as four cubics.
pub fn ellipse_segs(x: f64, y: f64, w: f64, h: f64) -> Vec<Seg> {
    let (rx, ry) = (w.abs() / 2.0, h.abs() / 2.0);
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let p = Pt::new;
    vec![
        Seg::MoveTo(p(cx + rx, cy)),
        Seg::CubicTo(p(cx + rx, cy + ky), p(cx + kx, cy + ry), p(cx, cy + ry)),
        Seg::CubicTo(p(cx - kx, cy + ry), p(cx - rx, cy + ky), p(cx - rx, cy)),
        Seg::CubicTo(p(cx - rx, cy - ky), p(cx - kx, cy - ry), p(cx, cy - ry)),
        Seg::CubicTo(p(cx + kx, cy - ry), p(cx + rx, cy - ky), p(cx + rx, cy)),
        Seg::Close,
    ]
}

/// The segments under an affine map.
pub fn transform_segs(segs: &[Seg], m: &Affine) -> Vec<Seg> {
    segs.iter()
        .map(|s| match *s {
            Seg::MoveTo(p) => Seg::MoveTo(m.apply(p)),
            Seg::LineTo(p) => Seg::LineTo(m.apply(p)),
            Seg::CubicTo(a, b, c) => Seg::CubicTo(m.apply(a), m.apply(b), m.apply(c)),
            Seg::Close => Seg::Close,
        })
        .collect()
}

/// A flattened sub-path.
#[derive(Debug, Clone, PartialEq)]
pub struct Polyline {
    pub pts: Vec<Pt>,
    pub closed: bool,
}

/// The point of the cubic `p0 p1 p2 p3` at `t`.
pub fn cubic_at(p0: Pt, p1: Pt, p2: Pt, p3: Pt, t: f64) -> Pt {
    let u = 1.0 - t;
    let (w0, w1, w2, w3) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    Pt::new(w0 * p0.x + w1 * p1.x + w2 * p2.x + w3 * p3.x, w0 * p0.y + w1 * p1.y + w2 * p2.y + w3 * p3.y)
}

/// Flattens segments into polylines, `steps` straight pieces per cubic.
pub fn flatten(segs: &[Seg], steps: usize) -> Vec<Polyline> {
    let steps = steps.max(1);
    let mut out: Vec<Polyline> = Vec::new();
    let mut cur: Option<Polyline> = None;
    let mut last = Pt::default();
    let mut start = Pt::default();
    for s in segs {
        match *s {
            Seg::MoveTo(p) => {
                if let Some(c) = cur.take() {
                    out.push(c);
                }
                cur = Some(Polyline { pts: vec![p], closed: false });
                last = p;
                start = p;
            }
            Seg::LineTo(p) => {
                if let Some(c) = cur.as_mut() {
                    c.pts.push(p);
                }
                last = p;
            }
            Seg::CubicTo(a, b, c3) => {
                if let Some(c) = cur.as_mut() {
                    for i in 1..=steps {
                        c.pts.push(cubic_at(last, a, b, c3, i as f64 / steps as f64));
                    }
                }
                last = c3;
            }
            Seg::Close => {
                if let Some(mut c) = cur.take() {
                    c.closed = true;
                    out.push(c);
                }
                last = start;
            }
        }
    }
    if let Some(c) = cur.take() {
        out.push(c);
    }
    out
}

/// Real roots in (0, 1) of the derivative of the 1-D cubic `p0 c1 c2 p3`, evaluated back on the curve.
fn axis_extrema(p0: f64, c1: f64, c2: f64, p3: f64, out: &mut Vec<f64>) {
    let (lo, hi) = (p0.min(p3), p0.max(p3));
    if c1 >= lo && c1 <= hi && c2 >= lo && c2 <= hi {
        return;
    }
    let (a, b, c) = (c1 - p0, c2 - c1, p3 - c2);
    let (qa, qb, qc) = (a - 2.0 * b + c, 2.0 * (b - a), a);
    let mut ts = Vec::new();
    if qa.abs() < 1e-12 {
        if qb.abs() > 1e-12 {
            ts.push(-qc / qb);
        }
    } else {
        let disc = qb * qb - 4.0 * qa * qc;
        if disc >= 0.0 {
            let s = disc.sqrt();
            ts.push((-qb + s) / (2.0 * qa));
            ts.push((-qb - s) / (2.0 * qa));
        }
    }
    for t in ts {
        if t <= 0.0 || t >= 1.0 {
            continue;
        }
        let u = 1.0 - t;
        out.push(u * u * u * p0 + 3.0 * u * u * t * c1 + 3.0 * u * t * t * c2 + t * t * t * p3);
    }
}

/// The true bounding box of a bézier path, INCLUDING the curve extrema (`pathBounds` of the web editor).
pub fn path_bounds(pts: &[PathPoint], closed: bool) -> Rect {
    if pts.is_empty() {
        return Rect::default();
    }
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut ext = |x: f64, y: f64| {
        min_x = min_x.min(x);
        max_x = max_x.max(x);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
    };
    let seg = |a: &PathPoint, b: &PathPoint, ext: &mut dyn FnMut(f64, f64)| {
        if a.h_out.is_none() && b.h_in.is_none() {
            return;
        }
        let (c1, c2) = (handle_abs(a, true), handle_abs(b, false));
        let (mut xs, mut ys) = (Vec::new(), Vec::new());
        axis_extrema(a.x, c1.x, c2.x, b.x, &mut xs);
        axis_extrema(a.y, c1.y, c2.y, b.y, &mut ys);
        for x in xs {
            ext(x, a.y);
        }
        for y in ys {
            ext(a.x, y);
        }
    };
    for (s, e) in subpaths(pts) {
        for p in &pts[s..=e] {
            ext(p.x, p.y);
        }
        for i in s..e {
            seg(&pts[i], &pts[i + 1], &mut ext);
        }
        if closed && e - s + 1 > 2 {
            seg(&pts[e], &pts[s], &mut ext);
        }
    }
    Rect { x: min_x, y: min_y, w: max_x - min_x, h: max_y - min_y }
}

/// The bounding box of segments (exact for cubics through flattening of the extrema: control hulls are
/// avoided by sampling 24 points per curve, plenty for hit and marquee tests).
pub fn segs_bounds(segs: &[Seg]) -> Option<Rect> {
    let polys = flatten(segs, 24);
    let mut it = polys.iter().flat_map(|p| p.pts.iter());
    let first = it.next()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in it {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
}

/// The winding number of `p` against a closed polygon (implicitly closed).
fn winding(poly: &[Pt], p: Pt) -> i32 {
    let mut w = 0;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let side = (b.x - a.x) * (p.y - a.y) - (p.x - a.x) * (b.y - a.y);
        if a.y <= p.y {
            if b.y > p.y && side > 0.0 {
                w += 1;
            }
        } else if b.y <= p.y && side < 0.0 {
            w -= 1;
        }
    }
    w
}

/// Whether `p` is inside the filled region of the polylines (every sub-path implicitly closed, as a canvas
/// `fill` does).
pub fn point_in_fill(polys: &[Polyline], p: Pt, rule: FillRule) -> bool {
    match rule {
        FillRule::NonZero => polys.iter().filter(|q| q.pts.len() >= 3).map(|q| winding(&q.pts, p)).sum::<i32>() != 0,
        FillRule::EvenOdd => polys.iter().filter(|q| q.pts.len() >= 3).map(|q| i32::from(winding(&q.pts, p) != 0)).sum::<i32>() % 2 == 1,
    }
}

/// The distance from `p` to the segment `a b`.
pub fn dist_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let l2 = dx * dx + dy * dy;
    if l2 < 1e-18 {
        return p.dist(a);
    }
    let t = (((p.x - a.x) * dx + (p.y - a.y) * dy) / l2).clamp(0.0, 1.0);
    p.dist(Pt::new(a.x + t * dx, a.y + t * dy))
}

/// The distance from `p` to the outline of the polylines (closing the closed ones).
pub fn dist_to_outline(polys: &[Polyline], p: Pt) -> f64 {
    let mut best = f64::INFINITY;
    for q in polys {
        let n = q.pts.len();
        if n == 1 {
            best = best.min(p.dist(q.pts[0]));
        }
        for i in 0..n.saturating_sub(1) {
            best = best.min(dist_to_segment(p, q.pts[i], q.pts[i + 1]));
        }
        if q.closed && n > 2 {
            best = best.min(dist_to_segment(p, q.pts[n - 1], q.pts[0]));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corner(x: f64, y: f64) -> PathPoint {
        PathPoint::at(x, y)
    }

    #[test]
    fn affine_rotation_and_inverse_round_trip() {
        let m = Affine::rotate_deg(90.0, 10.0, 10.0);
        let p = m.apply(Pt::new(20.0, 10.0));
        assert!((p.x - 10.0).abs() < 1e-9 && (p.y - 20.0).abs() < 1e-9, "{p:?}");
        let back = m.invert().expect("invertible").apply(p);
        assert!((back.x - 20.0).abs() < 1e-9 && (back.y - 10.0).abs() < 1e-9);
    }

    #[test]
    fn affine_composition_applies_the_first_map_first() {
        let m = Affine::translate(5.0, 0.0).after(&Affine::scale(2.0, 2.0));
        assert_eq!(m.apply(Pt::new(1.0, 1.0)), Pt::new(7.0, 2.0));
    }

    #[test]
    fn bounds_include_the_curve_bulge() {
        // A bow: the anchors are on y = 0 but the handles pull the curve up to y = -75 (3/4 of 100).
        let mut a = corner(0.0, 0.0);
        a.h_out = Some([0.0, -100.0]);
        let mut b = corner(100.0, 0.0);
        b.h_in = Some([0.0, -100.0]);
        let r = path_bounds(&[a, b], false);
        assert!((r.y + 75.0).abs() < 1e-9 && r.h > 74.0 && r.w == 100.0, "{r:?}");
    }

    #[test]
    fn closed_path_bounds_follow_the_closing_curve() {
        let a = corner(0.0, 0.0);
        let b = corner(10.0, 0.0);
        let mut c = corner(10.0, 10.0);
        c.h_out = Some([-30.0, 0.0]);
        let r = path_bounds(&[a, b, c], true);
        assert!(r.x < 0.0, "the closing curve from c back to a bulges left: {r:?}");
    }

    #[test]
    fn move_markers_make_compound_paths() {
        let mut m = corner(20.0, 20.0);
        m.move_to = Some(true);
        let pts = vec![corner(0.0, 0.0), corner(10.0, 0.0), corner(10.0, 10.0), m, corner(30.0, 20.0), corner(30.0, 30.0)];
        assert_eq!(subpaths(&pts), vec![(0, 2), (3, 5)]);
        let segs = path_segs(&pts, true);
        assert_eq!(segs.iter().filter(|s| matches!(s, Seg::MoveTo(_))).count(), 2);
        assert_eq!(segs.iter().filter(|s| matches!(s, Seg::Close)).count(), 2);
    }

    #[test]
    fn even_odd_punches_a_hole_but_non_zero_does_not_for_same_winding() {
        let ring = |x0: f64, x1: f64| Polyline { pts: vec![Pt::new(x0, x0), Pt::new(x1, x0), Pt::new(x1, x1), Pt::new(x0, x1)], closed: true };
        let polys = vec![ring(0.0, 100.0), ring(25.0, 75.0)];
        let c = Pt::new(50.0, 50.0);
        assert!(!point_in_fill(&polys, c, FillRule::EvenOdd));
        assert!(point_in_fill(&polys, c, FillRule::NonZero));
        assert!(point_in_fill(&polys, Pt::new(10.0, 10.0), FillRule::EvenOdd));
    }

    #[test]
    fn rounded_rect_and_ellipse_flatten_to_closed_loops() {
        let polys = flatten(&rect_segs(0.0, 0.0, 100.0, 50.0, [10.0; 4]), 8);
        assert_eq!(polys.len(), 1);
        assert!(polys[0].closed);
        assert!(point_in_fill(&polys, Pt::new(50.0, 25.0), FillRule::NonZero));
        assert!(!point_in_fill(&polys, Pt::new(0.5, 0.5), FillRule::NonZero), "the rounded corner is cut");
        let e = flatten(&ellipse_segs(0.0, 0.0, 100.0, 100.0), 16);
        assert!(point_in_fill(&e, Pt::new(50.0, 50.0), FillRule::NonZero));
        assert!(!point_in_fill(&e, Pt::new(2.0, 2.0), FillRule::NonZero));
    }

    #[test]
    fn distance_to_the_outline_is_measured_to_the_segments() {
        let polys = vec![Polyline { pts: vec![Pt::new(0.0, 0.0), Pt::new(10.0, 0.0)], closed: false }];
        assert!((dist_to_outline(&polys, Pt::new(5.0, 3.0)) - 3.0).abs() < 1e-9);
        assert!((dist_to_outline(&polys, Pt::new(13.0, 4.0)) - 5.0).abs() < 1e-9);
    }
}
