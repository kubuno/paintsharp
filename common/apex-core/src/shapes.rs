//! Parametric shapes and shape conversions, ported from `web/src/apex/editor/shapes.ts` (generators) and
//! `pathEdit.ts` (`toPathElement`). A parametric path keeps its `shape` name and parameters, so its points
//! can be regenerated whenever its box changes.

use crate::element::{Element, PathPoint};
use crate::geom::{path_bounds, KAPPA};

/// A regular polygon fitting the `(cx, cy, rx, ry)` ellipse, first vertex at the top.
pub fn gen_polygon(cx: f64, cy: f64, rx: f64, ry: f64, sides: usize) -> Vec<PathPoint> {
    (0..sides)
        .map(|i| {
            let a = -std::f64::consts::FRAC_PI_2 + (i as f64) * std::f64::consts::TAU / sides as f64;
            PathPoint::at(cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

/// A star with `points` spikes; `inner_ratio` is the inner / outer radius.
pub fn gen_star(cx: f64, cy: f64, rx: f64, ry: f64, points: usize, inner_ratio: f64) -> Vec<PathPoint> {
    (0..points * 2)
        .map(|i| {
            let a = -std::f64::consts::FRAC_PI_2 + (i as f64) * std::f64::consts::PI / points as f64;
            let k = if i % 2 == 0 { 1.0 } else { inner_ratio };
            PathPoint::at(cx + rx * k * a.cos(), cy + ry * k * a.sin())
        })
        .collect()
}

/// A right-pointing arrow: `head` = head length ratio of the width, `shaft` = shaft thickness ratio.
pub fn gen_arrow(cx: f64, cy: f64, rx: f64, ry: f64, head: f64, shaft: f64) -> Vec<PathPoint> {
    let (x0, x2) = (cx - rx, cx + rx);
    let x1 = x2 - head * 2.0 * rx;
    let hs = shaft * ry;
    vec![
        PathPoint::at(x0, cy - hs),
        PathPoint::at(x1, cy - hs),
        PathPoint::at(x1, cy - ry),
        PathPoint::at(x2, cy),
        PathPoint::at(x1, cy + ry),
        PathPoint::at(x1, cy + hs),
        PathPoint::at(x0, cy + hs),
    ]
}

/// A plus sign; `shaft` = arm thickness ratio.
pub fn gen_cross(cx: f64, cy: f64, rx: f64, ry: f64, shaft: f64) -> Vec<PathPoint> {
    let (hx, hy) = (shaft * rx, shaft * ry);
    [
        (cx - hx, cy - ry),
        (cx + hx, cy - ry),
        (cx + hx, cy - hy),
        (cx + rx, cy - hy),
        (cx + rx, cy + hy),
        (cx + hx, cy + hy),
        (cx + hx, cy + ry),
        (cx - hx, cy + ry),
        (cx - hx, cy + hy),
        (cx - rx, cy + hy),
        (cx - rx, cy - hy),
        (cx - hx, cy - hy),
    ]
    .iter()
    .map(|&(x, y)| PathPoint::at(x, y))
    .collect()
}

/// A trapezoid; `top` = top edge length ratio of the bottom edge.
pub fn gen_trapezoid(x: f64, y: f64, w: f64, h: f64, top: f64) -> Vec<PathPoint> {
    let inset = w * (1.0 - top) / 2.0;
    vec![PathPoint::at(x + inset, y), PathPoint::at(x + w - inset, y), PathPoint::at(x + w, y + h), PathPoint::at(x, y + h)]
}

/// A two-lobe bézier heart in the box.
pub fn gen_heart(x: f64, y: f64, w: f64, h: f64) -> Vec<PathPoint> {
    // (ux, uy, hInX, hInY, hOutX, hOutY) in unit coordinates, handles relative.
    const U: [[f64; 6]; 6] = [
        [0.50, 0.35, 0.00, 0.15, 0.00, -0.15],
        [0.20, 0.00, 0.15, 0.00, -0.15, 0.00],
        [0.00, 0.35, 0.00, -0.15, 0.00, 0.20],
        [0.50, 1.00, -0.30, -0.25, 0.30, -0.25],
        [1.00, 0.35, 0.00, 0.20, 0.00, -0.15],
        [0.80, 0.00, 0.15, 0.00, -0.15, 0.00],
    ];
    U.iter()
        .map(|u| PathPoint { x: x + u[0] * w, y: y + u[1] * h, h_in: Some([u[2] * w, u[3] * h]), h_out: Some([u[4] * w, u[5] * h]), ..PathPoint::default() })
        .collect()
}

/// Rounds the corners of a closed polygon: each vertex is trimmed back by `radius` along both edges (capped to
/// half the shorter adjacent edge) and bridged with a bézier arc.
pub fn round_corners(pts: &[PathPoint], radius: f64) -> Vec<PathPoint> {
    let n = pts.len();
    if n < 3 || radius <= 0.0 {
        return pts.to_vec();
    }
    const K: f64 = 0.5523;
    let mut out = Vec::with_capacity(n * 2);
    for i in 0..n {
        let (v, p, nx) = (&pts[i], &pts[(i + n - 1) % n], &pts[(i + 1) % n]);
        let (ivx, ivy) = (v.x - p.x, v.y - p.y);
        let ilen = ivx.hypot(ivy).max(1e-9);
        let (ovx, ovy) = (nx.x - v.x, nx.y - v.y);
        let olen = ovx.hypot(ovy).max(1e-9);
        let t = radius.min(ilen / 2.0).min(olen / 2.0);
        let (dix, diy) = (ivx / ilen, ivy / ilen);
        let (dox, doy) = (ovx / olen, ovy / olen);
        out.push(PathPoint { x: v.x - dix * t, y: v.y - diy * t, h_out: Some([dix * t * K, diy * t * K]), ..PathPoint::default() });
        out.push(PathPoint { x: v.x + dox * t, y: v.y + doy * t, h_in: Some([-dox * t * K, -doy * t * K]), ..PathPoint::default() });
    }
    out
}

/// Maps points (and their handles) affinely so their true bounds fill the target box.
pub fn fit_points_to_box(pts: &[PathPoint], x: f64, y: f64, w: f64, h: f64, closed: bool) -> Vec<PathPoint> {
    let b = path_bounds(pts, closed);
    if b.w < 1e-6 || b.h < 1e-6 {
        return pts.to_vec();
    }
    let (sx, sy) = (w / b.w, h / b.h);
    pts.iter()
        .map(|p| PathPoint {
            x: x + (p.x - b.x) * sx,
            y: y + (p.y - b.y) * sy,
            h_in: p.h_in.map(|h| [h[0] * sx, h[1] * sy]),
            h_out: p.h_out.map(|h| [h[0] * sx, h[1] * sy]),
            ..p.clone()
        })
        .collect()
}

/// Whether the points of `shape` can be regenerated from its box and parameters here.
pub fn is_regenerable(shape: &str) -> bool {
    matches!(shape, "polygon" | "star" | "arrow" | "cross" | "trapezoid" | "heart")
}

fn shape_param(el: &Element, key: &str, def: f64) -> f64 {
    el.param(key).unwrap_or(def)
}

/// The points of a parametric path regenerated from its box and parameters; the points as they are for a
/// shape this version cannot regenerate (its parameters stay stored for the web editor).
pub fn regen_shape_points(el: &Element) -> Vec<PathPoint> {
    let (cx, cy, rx, ry) = (el.x + el.w / 2.0, el.y + el.h / 2.0, el.w / 2.0, el.h / 2.0);
    let cr = shape_param(el, "cornerRadius", 0.0);
    match el.shape.as_deref() {
        Some("star") => {
            let spikes = el.spikes.unwrap_or(5.0).round().max(3.0) as usize;
            let inner = el.inner_ratio.unwrap_or(0.45).clamp(0.05, 0.95);
            round_corners(&gen_star(cx, cy, rx, ry, spikes, inner), cr)
        }
        Some("polygon") => round_corners(&gen_polygon(cx, cy, rx, ry, el.sides.unwrap_or(6.0).round().max(3.0) as usize), cr),
        Some("arrow") => gen_arrow(cx, cy, rx, ry, shape_param(el, "head", 0.4), shape_param(el, "shaft", 0.45)),
        Some("cross") => gen_cross(cx, cy, rx, ry, shape_param(el, "shaft", 0.34)),
        Some("heart") => gen_heart(el.x, el.y, el.w, el.h),
        Some("trapezoid") => round_corners(&gen_trapezoid(el.x, el.y, el.w, el.h, shape_param(el, "top", 0.6)), cr),
        _ => el.pts().to_vec(),
    }
}

/// A rect or ellipse as an editable path with bézier nodes (a path stays as it is).
pub fn to_path(el: &Element) -> Element {
    if el.ty == "path" {
        return el.clone();
    }
    let (x, y, w, h) = (el.x, el.y, el.w, el.h);
    let points: Vec<PathPoint> = if el.ty == "ellipse" {
        let (rx, ry) = (w / 2.0, h / 2.0);
        let (cx, cy) = (x + rx, y + ry);
        let mk = |px: f64, py: f64, hi: [f64; 2], ho: [f64; 2]| PathPoint { x: px, y: py, h_in: Some(hi), h_out: Some(ho), ..PathPoint::default() };
        vec![
            mk(cx, y, [-KAPPA * rx, 0.0], [KAPPA * rx, 0.0]),
            mk(x + w, cy, [0.0, -KAPPA * ry], [0.0, KAPPA * ry]),
            mk(cx, y + h, [KAPPA * rx, 0.0], [-KAPPA * rx, 0.0]),
            mk(x, cy, [0.0, KAPPA * ry], [0.0, -KAPPA * ry]),
        ]
    } else {
        let r = el.corner_radius.unwrap_or(0.0);
        let rr = el.corners.unwrap_or([r, r, r, r]);
        if rr.iter().any(|v| *v > 0.0) {
            let cs: Vec<f64> = rr.iter().map(|v| v.max(0.0).min(w / 2.0).min(h / 2.0)).collect();
            let ks: Vec<f64> = cs.iter().map(|c| c * KAPPA).collect();
            let mut pts: Vec<PathPoint> = Vec::new();
            let mut add = |px: f64, py: f64, hi: Option<[f64; 2]>, ho: Option<[f64; 2]>| {
                if let Some(prev) = pts.last_mut() {
                    if (prev.x - px).abs() < 1e-6 && (prev.y - py).abs() < 1e-6 {
                        if ho.is_some() {
                            prev.h_out = ho;
                        }
                        return;
                    }
                }
                pts.push(PathPoint { x: px, y: py, h_in: hi, h_out: ho, ..PathPoint::default() });
            };
            let nz = |v: f64, f: [f64; 2]| if v > 0.0 { Some(f) } else { None };
            add(x + cs[0], y, nz(cs[0], [-ks[0], 0.0]), None);
            add(x + w - cs[1], y, None, nz(cs[1], [ks[1], 0.0]));
            add(x + w, y + cs[1], nz(cs[1], [0.0, -ks[1]]), None);
            add(x + w, y + h - cs[2], None, nz(cs[2], [0.0, ks[2]]));
            add(x + w - cs[2], y + h, nz(cs[2], [ks[2], 0.0]), None);
            add(x + cs[3], y + h, None, nz(cs[3], [-ks[3], 0.0]));
            add(x, y + h - cs[3], nz(cs[3], [0.0, ks[3]]), None);
            add(x, y + cs[0], None, nz(cs[0], [0.0, -ks[0]]));
            pts
        } else {
            vec![PathPoint::at(x, y), PathPoint::at(x + w, y), PathPoint::at(x + w, y + h), PathPoint::at(x, y + h)]
        }
    };
    let mut out = el.clone();
    out.ty = "path".into();
    out.points = Some(points);
    out.closed = Some(true);
    out.corner_radius = None;
    out.corners = None;
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_polygon_has_its_vertices_on_the_ellipse_starting_at_the_top() {
        let p = gen_polygon(50.0, 50.0, 50.0, 50.0, 4);
        assert_eq!(p.len(), 4);
        assert!((p[0].x - 50.0).abs() < 1e-9 && p[0].y.abs() < 1e-9);
        assert!((p[1].x - 100.0).abs() < 1e-9 && (p[1].y - 50.0).abs() < 1e-9);
    }

    #[test]
    fn a_star_alternates_outer_and_inner_vertices() {
        let s = gen_star(0.0, 0.0, 10.0, 10.0, 5, 0.5);
        assert_eq!(s.len(), 10);
        assert!((s[0].x.hypot(s[0].y) - 10.0).abs() < 1e-9);
        assert!((s[1].x.hypot(s[1].y) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn rounding_a_square_doubles_the_anchors_and_adds_handles() {
        let sq = vec![PathPoint::at(0.0, 0.0), PathPoint::at(10.0, 0.0), PathPoint::at(10.0, 10.0), PathPoint::at(0.0, 10.0)];
        let r = round_corners(&sq, 2.0);
        assert_eq!(r.len(), 8);
        assert!(r[0].h_out.is_some() && r[1].h_in.is_some());
    }

    #[test]
    fn a_parametric_star_regenerates_from_its_box() {
        let mut e = Element::with_type("s", "path", "Star");
        e.shape = Some("star".into());
        e.spikes = Some(6.0);
        e.x = 0.0;
        e.y = 0.0;
        e.w = 100.0;
        e.h = 100.0;
        assert_eq!(regen_shape_points(&e).len(), 12);
        e.w = 200.0;
        let b = path_bounds(&regen_shape_points(&e), true);
        assert!(b.w > 170.0, "the star follows the wider box: {b:?}");
    }

    #[test]
    fn converting_an_ellipse_keeps_its_bounds() {
        let mut e = Element::with_type("e", "ellipse", "Ellipse");
        (e.x, e.y, e.w, e.h) = (10.0, 20.0, 100.0, 60.0);
        let p = to_path(&e);
        assert_eq!(p.ty, "path");
        let b = path_bounds(p.pts(), true);
        assert!((b.x - 10.0).abs() < 1e-6 && (b.w - 100.0).abs() < 1e-6 && (b.h - 60.0).abs() < 1e-6, "{b:?}");
    }

    #[test]
    fn a_rounded_rect_becomes_a_path_with_eight_anchors() {
        let mut r = Element::with_type("r", "rect", "Rect");
        (r.w, r.h, r.corner_radius) = (100.0, 50.0, Some(10.0));
        let p = to_path(&r);
        assert_eq!(p.pts().len(), 8);
        assert!(p.corner_radius.is_none());
    }
}
