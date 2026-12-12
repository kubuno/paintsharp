//! Pure geometry of glyph contours, ported from `web/src/fonteditor/fontGeometry.ts`.
//!
//! Coordinates are FONT UNITS with y pointing UP (the baseline is 0). A contour is implicitly closed: the last
//! point connects back to the first. A segment is curved as soon as one of its two end points carries the handle
//! that faces it (`h_out` of the first, `h_in` of the second); the handles are absolute coordinates.

use crate::model::{FontData, FontPoint};

/// A closed contour.
pub type Contour = Vec<FontPoint>;

/// A point of the plane.
pub type Pt = [f64; 2];

fn cubic_at(p0: f64, c1: f64, c2: f64, p1: f64, t: f64) -> f64 {
    let mt = 1.0 - t;
    mt * mt * mt * p0 + 3.0 * mt * mt * t * c1 + 3.0 * mt * t * t * c2 + t * t * t * p1
}

/// Segment `a` to `b` expanded to its cubic control points: `(c1, c2, curved)`.
pub fn segment_controls(a: &FontPoint, b: &FontPoint) -> (Pt, Pt, bool) {
    let c1 = a.h_out.unwrap_or([a.x, a.y]);
    let c2 = b.h_in.unwrap_or([b.x, b.y]);
    (c1, c2, a.h_out.is_some() || b.h_in.is_some())
}

/// The point of segment `a` to `b` at parameter `t`.
pub fn segment_point(a: &FontPoint, b: &FontPoint, t: f64) -> Pt {
    let (c1, c2, _) = segment_controls(a, b);
    [cubic_at(a.x, c1[0], c2[0], b.x, t), cubic_at(a.y, c1[1], c2[1], b.y, t)]
}

/// Flattens a closed contour into a polygon (hit tests, windings, bounds).
pub fn flatten_contour(contour: &[FontPoint], steps: usize) -> Vec<Pt> {
    let n = contour.len();
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let a = &contour[i];
        let b = &contour[(i + 1) % n];
        let (c1, c2, curved) = segment_controls(a, b);
        out.push([a.x, a.y]);
        if curved {
            for s in 1..steps {
                let t = s as f64 / steps as f64;
                out.push([cubic_at(a.x, c1[0], c2[0], b.x, t), cubic_at(a.y, c1[1], c2[1], b.y, t)]);
            }
        }
    }
    out
}

/// The signed area of a polygon (positive: counter-clockwise with y up).
pub fn signed_area(poly: &[Pt]) -> f64 {
    let mut area = 0.0;
    for i in 0..poly.len() {
        let [x1, y1] = poly[i];
        let [x2, y2] = poly[(i + 1) % poly.len()];
        area += x1 * y2 - x2 * y1;
    }
    area / 2.0
}

/// The even-odd containment test.
pub fn point_in_polygon(pt: Pt, poly: &[Pt]) -> bool {
    let mut inside = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let [xi, yi] = poly[i];
        let [xj, yj] = poly[j];
        if (yi > pt[1]) != (yj > pt[1]) && pt[0] < (xj - xi) * (pt[1] - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Reverses a contour: the point order and the in/out handles of every point.
pub fn reverse_contour(contour: &[FontPoint]) -> Contour {
    contour
        .iter()
        .rev()
        .map(|p| {
            let mut q = p.clone();
            q.h_in = p.h_out;
            q.h_out = p.h_in;
            q
        })
        .collect()
}

/// Normalises the windings for a non-zero rasteriser (PostScript convention: outer contours counter-clockwise,
/// holes clockwise): a contour contained in an odd number of others is a hole.
pub fn normalize_windings(contours: &[Contour]) -> Vec<Contour> {
    let polys: Vec<Vec<Pt>> = contours.iter().map(|c| flatten_contour(c, 12)).collect();
    contours
        .iter()
        .enumerate()
        .map(|(i, c)| {
            if c.len() < 3 {
                return c.clone();
            }
            let sample = polys[i][0];
            let depth = (0..polys.len()).filter(|&j| j != i && polys[j].len() >= 3 && point_in_polygon(sample, &polys[j])).count();
            let ccw = signed_area(&polys[i]) > 0.0;
            let want_ccw = depth % 2 == 0;
            if ccw == want_ccw {
                c.clone()
            } else {
                reverse_contour(c)
            }
        })
        .collect()
}

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

/// The bounds of the flattened contours, `None` when there is no point.
pub fn contours_bounds(contours: &[Contour]) -> Option<Bounds> {
    let mut b = Bounds { min_x: f64::INFINITY, min_y: f64::INFINITY, max_x: f64::NEG_INFINITY, max_y: f64::NEG_INFINITY };
    for c in contours {
        for [x, y] in flatten_contour(c, 8) {
            b.min_x = b.min_x.min(x);
            b.min_y = b.min_y.min(y);
            b.max_x = b.max_x.max(x);
            b.max_y = b.max_y.max(y);
        }
    }
    b.min_x.is_finite().then_some(b)
}

/// The closest point (`t` in 0..1) of segment `a` to `b` to `pt`, with its distance.
pub fn closest_on_segment(a: &FontPoint, b: &FontPoint, pt: Pt, samples: usize) -> (f64, f64) {
    let mut best = (0.0, f64::INFINITY);
    for s in 0..=samples {
        let t = s as f64 / samples as f64;
        let [x, y] = segment_point(a, b, t);
        let d = (x - pt[0]).hypot(y - pt[1]);
        if d < best.1 {
            best = (t, d);
        }
    }
    best
}

fn lerp(p: Pt, q: Pt, t: f64) -> Pt {
    [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
}

fn round2(v: Pt) -> Pt {
    [v[0].round(), v[1].round()]
}

/// de Casteljau split of segment `a` to `b` at `t`: the end points with their updated handles and the new
/// middle point (all rounded to font units, as the web does).
pub fn split_segment(a: &FontPoint, b: &FontPoint, t: f64) -> (FontPoint, FontPoint, FontPoint) {
    let (c1, c2, _) = segment_controls(a, b);
    let p0 = [a.x, a.y];
    let p3 = [b.x, b.y];
    let q0 = lerp(p0, c1, t);
    let q1 = lerp(c1, c2, t);
    let q2 = lerp(c2, p3, t);
    let r0 = lerp(q0, q1, t);
    let r1 = lerp(q1, q2, t);
    let m = lerp(r0, r1, t);
    let mut na = a.clone();
    na.h_out = Some(round2(q0));
    let mut nb = b.clone();
    nb.h_in = Some(round2(q2));
    let mut mid = FontPoint::corner(m[0].round(), m[1].round());
    mid.h_in = Some(round2(r0));
    mid.h_out = Some(round2(r1));
    (na, mid, nb)
}

fn rdp(points: &[Pt], eps: f64) -> Vec<Pt> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let [ax, ay] = points[0];
    let [bx, by] = points[points.len() - 1];
    let (dx, dy) = (bx - ax, by - ay);
    let len = dx.hypot(dy);
    let len = if len == 0.0 { 1.0 } else { len };
    let mut max_d = -1.0;
    let mut idx = 0;
    for (i, p) in points.iter().enumerate().take(points.len() - 1).skip(1) {
        let d = ((p[0] - ax) * dy - (p[1] - ay) * dx).abs() / len;
        if d > max_d {
            max_d = d;
            idx = i;
        }
    }
    if max_d <= eps {
        return vec![points[0], points[points.len() - 1]];
    }
    let left = rdp(&points[..=idx], eps);
    let right = rdp(&points[idx..], eps);
    let mut out = left[..left.len() - 1].to_vec();
    out.extend(right);
    out
}

/// Reduces a contour to fewer corner points (Ramer-Douglas-Peucker over the flattened outline).
pub fn simplify_contour(contour: &[FontPoint], eps: f64) -> Contour {
    let flat = flatten_contour(contour, 16);
    if flat.len() < 4 {
        return contour.to_vec();
    }
    // Closed RDP: split at the point farthest from the first, simplify both halves.
    let mut far = 1;
    let mut best = -1.0;
    for (i, p) in flat.iter().enumerate().skip(1) {
        let d = (p[0] - flat[0][0]).hypot(p[1] - flat[0][1]);
        if d > best {
            best = d;
            far = i;
        }
    }
    let h1 = rdp(&flat[..=far], eps);
    let mut second: Vec<Pt> = flat[far..].to_vec();
    second.push(flat[0]);
    let h2 = rdp(&second, eps);
    let mut pts: Vec<Pt> = h1[..h1.len() - 1].to_vec();
    pts.extend_from_slice(&h2[..h2.len() - 1]);
    if pts.len() < 3 {
        return contour.to_vec();
    }
    pts.iter().map(|p| FontPoint::corner(p[0].round(), p[1].round())).collect()
}

/// Gives every point symmetric Catmull-Rom style handles.
pub fn smooth_contour(contour: &[FontPoint]) -> Contour {
    let n = contour.len();
    if n < 3 {
        return contour.to_vec();
    }
    (0..n)
        .map(|i| {
            let p = &contour[i];
            let prev = &contour[(i + n - 1) % n];
            let next = &contour[(i + 1) % n];
            let tx = (next.x - prev.x) / 6.0;
            let ty = (next.y - prev.y) / 6.0;
            let mut q = FontPoint::corner(p.x, p.y);
            q.extra = p.extra.clone();
            q.h_in = Some([(p.x - tx).round(), (p.y - ty).round()]);
            q.h_out = Some([(p.x + tx).round(), (p.y + ty).round()]);
            q
        })
        .collect()
}

/// Offsets every contour along its outward normal: a positive `d` fattens the shape (outer contours grow, holes
/// shrink), a negative one thins it. The result is polygonal (vertex normals with a clamped miter).
pub fn offset_contours(contours: &[Contour], d: f64) -> Vec<Contour> {
    let mut out = Vec::new();
    for c in normalize_windings(contours) {
        let ring = flatten_contour(&c, 16);
        let n = ring.len();
        if n < 3 {
            out.push(c);
            continue;
        }
        let sign = if signed_area(&ring) > 0.0 { 1.0 } else { -1.0 };
        let mut off: Contour = Vec::with_capacity(n);
        for i in 0..n {
            let [px, py] = ring[(i + n - 1) % n];
            let [cx, cy] = ring[i];
            let [nx, ny] = ring[(i + 1) % n];
            let (e1x, e1y) = (cx - px, cy - py);
            let (e2x, e2y) = (nx - cx, ny - cy);
            let l1 = e1x.hypot(e1y).max(1e-9);
            let l2 = e2x.hypot(e2y).max(1e-9);
            let (n1x, n1y) = (e1y / l1 * sign, -e1x / l1 * sign);
            let (n2x, n2y) = (e2y / l2 * sign, -e2x / l2 * sign);
            let (mut bx, mut by) = (n1x + n2x, n1y + n2y);
            let bl = bx.hypot(by);
            let bl = if bl == 0.0 { 1.0 } else { bl };
            bx /= bl;
            by /= bl;
            let cos = (n1x * bx + n1y * by).max(0.3);
            off.push(FontPoint::corner((cx + bx * d / cos).round(), (cy + by * d / cos).round()));
        }
        if off.len() >= 3 {
            out.push(off);
        }
    }
    out
}

/// The default advance width of a code point yet to be drawn.
pub fn default_advance(font: &FontData, cp: u32) -> f64 {
    if cp == 32 {
        (font.units_per_em * 0.3).round()
    } else {
        (font.units_per_em * 0.55).round()
    }
}

/// How many glyphs have at least one contour.
pub fn count_drawn_glyphs(font: &FontData) -> u32 {
    u32::try_from(font.glyphs.values().filter(|g| !g.contours.is_empty()).count()).unwrap_or(u32::MAX)
}

/// The shortest distance from `p` to the segment `a`-`b`.
pub fn dist_to_segment(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}

/// A closed polygon of four corners.
pub fn rect_contour(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
    vec![FontPoint::corner(x0, y0), FontPoint::corner(x1, y0), FontPoint::corner(x1, y1), FontPoint::corner(x0, y1)]
}

/// An ellipse as four Bezier points (the web's `0.5523` kappa).
pub fn ellipse_contour(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
    let (kx, ky) = (rx * 0.5523, ry * 0.5523);
    let r = f64::round;
    let pt = |x: f64, y: f64, hi: Pt, ho: Pt| {
        let mut p = FontPoint::corner(r(x), r(y));
        p.h_in = Some([r(hi[0]), r(hi[1])]);
        p.h_out = Some([r(ho[0]), r(ho[1])]);
        p
    };
    vec![
        pt(cx + rx, cy, [cx + rx, cy - ky], [cx + rx, cy + ky]),
        pt(cx, cy + ry, [cx + kx, cy + ry], [cx - kx, cy + ry]),
        pt(cx - rx, cy, [cx - rx, cy + ky], [cx - rx, cy - ky]),
        pt(cx, cy - ry, [cx - kx, cy - ry], [cx + kx, cy - ry]),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Contour {
        rect_contour(0.0, 0.0, 100.0, 100.0)
    }

    #[test]
    fn a_straight_segment_is_not_curved_and_a_handle_curves_it() {
        let a = FontPoint::corner(0.0, 0.0);
        let mut b = FontPoint::corner(10.0, 0.0);
        assert!(!segment_controls(&a, &b).2);
        b.h_in = Some([5.0, 5.0]);
        assert!(segment_controls(&a, &b).2);
        assert_eq!(segment_point(&a, &FontPoint::corner(10.0, 0.0), 0.5), [5.0, 0.0]);
    }

    #[test]
    fn the_area_sign_follows_the_winding_and_reversing_flips_it() {
        let c = square();
        assert_eq!(signed_area(&flatten_contour(&c, 12)), 10000.0);
        let r = reverse_contour(&c);
        assert_eq!(signed_area(&flatten_contour(&r, 12)), -10000.0);
        assert_eq!(reverse_contour(&r), c);
    }

    #[test]
    fn reversing_swaps_the_handles() {
        let mut a = FontPoint::corner(0.0, 0.0);
        a.h_out = Some([1.0, 2.0]);
        let r = reverse_contour(&[a, FontPoint::corner(5.0, 5.0)]);
        assert_eq!(r[1].h_in, Some([1.0, 2.0]));
        assert_eq!(r[1].h_out, None);
    }

    #[test]
    fn a_hole_is_wound_the_other_way() {
        let outer = square();
        // A hole drawn counter-clockwise like its outer: normalising must flip it.
        let hole = rect_contour(25.0, 25.0, 75.0, 75.0);
        let n = normalize_windings(&[outer, hole]);
        assert!(signed_area(&flatten_contour(&n[0], 12)) > 0.0);
        assert!(signed_area(&flatten_contour(&n[1], 12)) < 0.0);
    }

    #[test]
    fn point_in_polygon_is_even_odd() {
        let poly = flatten_contour(&square(), 12);
        assert!(point_in_polygon([50.0, 50.0], &poly));
        assert!(!point_in_polygon([150.0, 50.0], &poly));
    }

    #[test]
    fn bounds_cover_a_curve_not_only_its_points() {
        let mut a = FontPoint::corner(0.0, 0.0);
        a.h_out = Some([0.0, 100.0]);
        let mut b = FontPoint::corner(100.0, 0.0);
        b.h_in = Some([100.0, 100.0]);
        let bounds = contours_bounds(&[vec![a, b]]).expect("bounds");
        assert!(bounds.max_y > 50.0, "the bump of the curve is inside the bounds: {bounds:?}");
        assert_eq!(contours_bounds(&[]), None);
    }

    #[test]
    fn splitting_a_line_puts_the_middle_point_on_it() {
        let a = FontPoint::corner(0.0, 0.0);
        let b = FontPoint::corner(100.0, 0.0);
        let (na, mid, nb) = split_segment(&a, &b, 0.5);
        assert_eq!((mid.x, mid.y), (50.0, 0.0));
        assert_eq!(na.h_out, Some([0.0, 0.0]));
        assert_eq!(nb.h_in, Some([100.0, 0.0]));
        let (t, d) = closest_on_segment(&a, &b, [30.0, 5.0], 24);
        // The parameter is the curve's (eased between the end points), not the distance along the line.
        let [x, _] = segment_point(&a, &b, t);
        assert!(d < 6.0 && (x - 30.0).abs() < 6.0, "t={t} x={x} d={d}");
    }

    #[test]
    fn simplify_drops_collinear_points_and_smooth_adds_handles() {
        let c: Contour = vec![
            FontPoint::corner(0.0, 0.0),
            FontPoint::corner(50.0, 0.0),
            FontPoint::corner(100.0, 0.0),
            FontPoint::corner(100.0, 100.0),
            FontPoint::corner(0.0, 100.0),
        ];
        let s = simplify_contour(&c, 2.0);
        assert!(s.len() < c.len(), "{} points left", s.len());
        let sm = smooth_contour(&s);
        assert!(sm.iter().all(|p| p.h_in.is_some() && p.h_out.is_some()));
    }

    #[test]
    fn offsetting_grows_and_shrinks_a_square() {
        let grown = offset_contours(&[square()], 10.0);
        let b = contours_bounds(&grown).expect("b");
        assert!(b.max_x > 100.0 && b.min_x < 0.0, "{b:?}");
        let thin = offset_contours(&[square()], -10.0);
        let b = contours_bounds(&thin).expect("b");
        assert!(b.max_x < 100.0 && b.min_x > 0.0, "{b:?}");
    }

    #[test]
    fn the_ellipse_has_four_round_points_and_the_rect_four_corners() {
        let e = ellipse_contour(0.0, 0.0, 200.0, 100.0);
        assert_eq!(e.len(), 4);
        assert!(e.iter().all(FontPoint::has_handles));
        assert!(rect_contour(0.0, 0.0, 1.0, 1.0).iter().all(|p| !p.has_handles()));
    }

    #[test]
    fn default_advances_follow_the_em() {
        let mut f = FontData::empty("A");
        assert_eq!(default_advance(&f, 32), 300.0);
        assert_eq!(default_advance(&f, 65), 550.0);
        f.glyphs.insert("65".into(), crate::FontGlyph::new(65, 1.0));
        assert_eq!(count_drawn_glyphs(&f), 0);
    }
}
