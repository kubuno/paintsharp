//! Paint bucket: contiguous flood fill with a tolerance.

use crate::bitmap::{Bitmap, Rect};
use crate::selection::Selection;

fn similar(a: &[u8], b: [u8; 4], tol: i32) -> bool {
    // Two fully transparent pixels are the same whatever their colour channels hold.
    if a[3] == 0 && b[3] == 0 {
        return true;
    }
    (0..4).all(|k| (a[k] as i32 - b[k] as i32).abs() <= tol)
}

/// Fills the area around (`sx`, `sy`) whose pixels are within `tolerance` (0..=100) of the seed's, with `color`
/// (straight RGBA, painted over; the selection limits where it paints). Returns the rectangle changed.
pub fn bucket(bm: &mut Bitmap, sx: i32, sy: i32, tolerance: f32, color: [u8; 4], selection: Option<&Selection>) -> Rect {
    let (w, h) = (bm.w as i32, bm.h as i32);
    let Some(seed) = bm.get(sx, sy) else { return Rect::default() };
    if selection.is_some_and(|s| s.coverage(sx, sy) == 0) {
        return Rect::default();
    }
    let tol = (tolerance.clamp(0.0, 100.0) * 2.55).round() as i32;
    let mut seen = vec![false; w as usize * h as usize];
    let mut region: Vec<(i32, i32, i32)> = Vec::new();
    let mut stack = vec![(sx, sy)];
    let ok = |bm: &Bitmap, x: i32, y: i32| {
        let i = bm.idx(x as u32, y as u32);
        similar(&bm.px[i..i + 4], seed, tol)
    };
    while let Some((x, y)) = stack.pop() {
        if seen[y as usize * w as usize + x as usize] || !ok(bm, x, y) {
            continue;
        }
        // Grow the run on this row, then queue the rows above and below.
        let (mut l, mut r) = (x, x);
        while l > 0 && !seen[y as usize * w as usize + (l - 1) as usize] && ok(bm, l - 1, y) {
            l -= 1;
        }
        while r + 1 < w && !seen[y as usize * w as usize + (r + 1) as usize] && ok(bm, r + 1, y) {
            r += 1;
        }
        for xx in l..=r {
            seen[y as usize * w as usize + xx as usize] = true;
        }
        region.push((l, r, y));
        for ny in [y - 1, y + 1] {
            if ny < 0 || ny >= h {
                continue;
            }
            for xx in l..=r {
                if !seen[ny as usize * w as usize + xx as usize] {
                    stack.push((xx, ny));
                }
            }
        }
    }
    let mut changed = Rect::default();
    for (l, r, y) in region {
        for x in l..=r {
            let a = selection.map_or(255, |s| s.coverage(x, y)) as f32 / 255.0;
            if a <= 0.0 {
                continue;
            }
            paint_over(bm, x, y, color, a);
            changed = changed.union(&Rect::new(x, y, x + 1, y + 1));
        }
    }
    changed
}

/// Source-over of `color` at coverage `a` on straight pixel (`x`, `y`).
pub fn paint_over(bm: &mut Bitmap, x: i32, y: i32, color: [u8; 4], a: f32) {
    let i = bm.idx(x as u32, y as u32);
    let a = a * color[3] as f32 / 255.0;
    let da = bm.px[i + 3] as f32 / 255.0;
    let oa = a + da * (1.0 - a);
    if oa <= 0.0 {
        bm.px[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
        return;
    }
    let wgt = a / oa;
    for (k, c) in color.iter().take(3).enumerate() {
        bm.px[i + k] = (bm.px[i + k] as f32 + (*c as f32 - bm.px[i + k] as f32) * wgt + 0.5).clamp(0.0, 255.0) as u8;
    }
    bm.px[i + 3] = (oa * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wall() -> Bitmap {
        // A 6x3 white image split by a black vertical wall at x = 3.
        let mut bm = Bitmap::filled(6, 3, [255, 255, 255, 255]);
        for y in 0..3 {
            bm.set(3, y, [0, 0, 0, 255]);
        }
        bm
    }

    #[test]
    fn the_fill_stops_at_the_wall() {
        let mut bm = wall();
        let r = bucket(&mut bm, 0, 0, 0.0, [255, 0, 0, 255], None);
        assert_eq!(r, Rect::new(0, 0, 3, 3));
        assert_eq!(bm.get(2, 2), Some([255, 0, 0, 255]));
        assert_eq!(bm.get(4, 0), Some([255, 255, 255, 255]));
        assert_eq!(bm.get(3, 1), Some([0, 0, 0, 255]));
    }

    #[test]
    fn the_tolerance_lets_the_fill_cross_near_colours() {
        let mut bm = wall();
        bm.set(3, 0, [250, 250, 250, 255]);
        bucket(&mut bm, 0, 0, 0.0, [0, 0, 255, 255], None);
        assert_eq!(bm.get(4, 0), Some([255, 255, 255, 255]));
        let mut bm = wall();
        bm.set(3, 0, [250, 250, 250, 255]);
        bucket(&mut bm, 0, 0, 10.0, [0, 0, 255, 255], None);
        assert_eq!(bm.get(4, 0), Some([0, 0, 255, 255]));
    }

    #[test]
    fn a_selection_limits_the_paint_but_not_the_region() {
        let mut bm = Bitmap::filled(6, 2, [255, 255, 255, 255]);
        let sel = Selection::new(crate::selection::SelShape::Rect, Rect::new(0, 0, 3, 2));
        let r = bucket(&mut bm, 1, 0, 0.0, [1, 2, 3, 255], Some(&sel));
        assert_eq!(r, Rect::new(0, 0, 3, 2));
        assert_eq!(bm.get(5, 0), Some([255, 255, 255, 255]));
        assert!(bucket(&mut bm, 5, 0, 0.0, [1, 2, 3, 255], Some(&sel)).is_empty());
    }

    #[test]
    fn transparent_pixels_fill_as_one_area() {
        let mut bm = Bitmap::new(4, 4);
        bm.set(1, 1, [9, 9, 9, 0]);
        bucket(&mut bm, 0, 0, 0.0, [5, 5, 5, 255], None);
        assert_eq!(bm.get(1, 1), Some([5, 5, 5, 255]));
        assert_eq!(bm.get(3, 3), Some([5, 5, 5, 255]));
    }
}
