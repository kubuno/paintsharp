//! Snapping a moving box to the artboards and to the other objects (`web/src/apex/editor/snap.ts`, reduced to
//! edges and centres): the nearest candidate within the threshold wins on each axis, and the guide lines to
//! draw are returned with it.

use crate::geom::Rect;

/// A guide line to draw while snapping: a vertical line at `x = pos` (or a horizontal one at `y = pos`)
/// spanning `from..to` on the other axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapLine {
    pub vertical: bool,
    pub pos: f64,
    pub from: f64,
    pub to: f64,
}

fn lines(r: &Rect, horizontal: bool) -> [f64; 3] {
    if horizontal {
        [r.y, r.y + r.h / 2.0, r.y + r.h]
    } else {
        [r.x, r.x + r.w / 2.0, r.x + r.w]
    }
}

/// The adjustment `(dx, dy)` that snaps `moving` to the nearest edge or centre of `targets` within `thr`
/// (world units), with the guide lines it produces.
pub fn snap_box(moving: &Rect, targets: &[Rect], thr: f64) -> (f64, f64, Vec<SnapLine>) {
    let mut best_x: Option<(f64, f64, Rect)> = None; // (adjust, position, target)
    let mut best_y: Option<(f64, f64, Rect)> = None;
    for t in targets {
        for m in lines(moving, false) {
            for c in lines(t, false) {
                let d = c - m;
                if d.abs() <= thr && best_x.as_ref().is_none_or(|b| d.abs() < b.0.abs()) {
                    best_x = Some((d, c, *t));
                }
            }
        }
        for m in lines(moving, true) {
            for c in lines(t, true) {
                let d = c - m;
                if d.abs() <= thr && best_y.as_ref().is_none_or(|b| d.abs() < b.0.abs()) {
                    best_y = Some((d, c, *t));
                }
            }
        }
    }
    let (dx, dy) = (best_x.map_or(0.0, |b| b.0), best_y.map_or(0.0, |b| b.0));
    let moved = Rect::new(moving.x + dx, moving.y + dy, moving.w, moving.h);
    let mut out = Vec::new();
    if let Some((_, pos, t)) = best_x {
        out.push(SnapLine { vertical: true, pos, from: moved.y.min(t.y), to: moved.bottom().max(t.bottom()) });
    }
    if let Some((_, pos, t)) = best_y {
        out.push(SnapLine { vertical: false, pos, from: moved.x.min(t.x), to: moved.right().max(t.right()) });
    }
    (dx, dy, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_snaps_its_edge_to_a_near_target_edge() {
        let moving = Rect::new(97.0, 10.0, 20.0, 20.0);
        let target = Rect::new(0.0, 0.0, 100.0, 100.0);
        let (dx, dy, lines) = snap_box(&moving, &[target], 5.0);
        assert_eq!(dx, 3.0, "its left edge goes to the target's right edge at x = 100");
        assert_eq!(dy, 0.0, "nothing near vertically");
        assert!(lines.iter().any(|l| l.vertical && l.pos == 100.0));
    }

    #[test]
    fn centres_snap_too_and_far_boxes_do_not() {
        let moving = Rect::new(40.0, 200.0, 20.0, 20.0);
        let target = Rect::new(0.0, 0.0, 100.0, 100.0);
        let (dx, dy, _) = snap_box(&moving, &[target], 6.0);
        assert_eq!((dx, dy), (0.0, 0.0), "the centres already match in x (50), y is far");
        let (dx, _, _) = snap_box(&Rect::new(44.0, 200.0, 20.0, 20.0), &[target], 6.0);
        assert_eq!(dx, -4.0);
    }
}
