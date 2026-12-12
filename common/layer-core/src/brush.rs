//! Brush and eraser strokes, ported from the web editor (`web/src/layer/tools/handlers/paintExtra.ts`): dabs laid
//! along the path every `spacing` pixels; each dab adds coverage with the soft-edge falloff, the flow builds the
//! stroke up, and the opacity is a ceiling for the whole stroke (a stroke crossing itself never exceeds it).

use crate::bitmap::{Bitmap, Rect};
use crate::selection::Selection;

/// What the user set for a stroke.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrushParams {
    /// Diameter in document pixels.
    pub size: f32,
    /// 0..=100.
    pub hardness: f32,
    /// 0..=100: the ceiling of the stroke.
    pub opacity: f32,
    /// 0..=100: how fast a stroke builds up.
    pub flow: f32,
    /// Straight RGBA (the alpha is ignored: the opacity rules).
    pub color: [u8; 4],
}

impl Default for BrushParams {
    fn default() -> Self {
        Self { size: 20.0, hardness: 80.0, opacity: 100.0, flow: 100.0, color: [0, 0, 0, 255] }
    }
}

/// A stroke in progress on one layer's pixels.
pub struct Stroke {
    params: BrushParams,
    erase: bool,
    radius: f32,
    solid: f32,
    flow: f32,
    opacity: f32,
    spacing: f32,
    w: u32,
    h: u32,
    /// What the stroke has laid on each pixel so far, in 1/65535.
    cov: Vec<u16>,
    selection: Option<Selection>,
    lock_alpha: bool,
    last: Option<(f32, f32)>,
    carry: f32,
    /// The pixels touched by the stroke so far.
    bbox: Rect,
    /// The pixels touched since [`Stroke::take_dirty`].
    pending: Rect,
}

fn clamp_byte(v: f32) -> u8 {
    (v + 0.5).clamp(0.0, 255.0) as u8
}

impl Stroke {
    pub fn new(params: BrushParams, erase: bool, w: u32, h: u32, selection: Option<Selection>, lock_alpha: bool) -> Self {
        let size = params.size.clamp(1.0, 2000.0);
        let radius = size / 2.0;
        Self {
            params,
            erase,
            radius,
            solid: (params.hardness / 100.0).clamp(0.0, 0.98),
            flow: (params.flow / 100.0).clamp(0.0, 1.0),
            opacity: (params.opacity / 100.0).clamp(0.0, 1.0),
            spacing: (size * 0.1).max(0.75),
            w,
            h,
            cov: vec![0; w as usize * h as usize],
            selection,
            lock_alpha,
            last: None,
            carry: 0.0,
            bbox: Rect::default(),
            pending: Rect::default(),
        }
    }

    /// The pixels touched by the whole stroke.
    pub fn bbox(&self) -> Rect {
        self.bbox
    }

    /// The pixels touched since the last call.
    pub fn take_dirty(&mut self) -> Rect {
        std::mem::take(&mut self.pending)
    }

    /// Geometric coverage of the pixel centred on (`px`, `py`) by a dab at (`cx`, `cy`), 0..=1.
    fn coverage(&self, cx: f32, cy: f32, px: f32, py: f32) -> f32 {
        let d = ((px - cx) * (px - cx) + (py - cy) * (py - cy)).sqrt();
        // A thin falloff is kept even at full hardness: that rim is the anti-aliasing.
        let inner = (self.radius * self.solid).min((self.radius - 1.0).max(0.0));
        if d <= inner {
            1.0
        } else if d >= self.radius {
            0.0
        } else {
            (self.radius - d) / (self.radius - inner)
        }
    }

    /// The alpha this dab may still lay on pixel (`x`, `y`); updates the coverage record.
    fn dab_alpha(&mut self, i: usize, x: i32, y: i32, cov: f32) -> f32 {
        let mut c = cov;
        if let Some(s) = &self.selection {
            c *= s.coverage(x, y) as f32 / 255.0;
        }
        if c <= 0.0 {
            return 0.0;
        }
        let prev = self.cov[i] as f32 / 65535.0;
        let target = self.opacity;
        if prev >= target || prev >= 1.0 {
            return 0.0;
        }
        let desired = (prev + (target - prev) * (c * self.flow).min(1.0)).min(target);
        self.cov[i] = (desired * 65535.0).round() as u16;
        (desired - prev) / (1.0 - prev)
    }

    fn dab(&mut self, bm: &mut Bitmap, cx: f32, cy: f32) {
        let r = self.radius + 1.0;
        let x0 = ((cx - r).floor() as i32).max(0);
        let y0 = ((cy - r).floor() as i32).max(0);
        let x1 = (((cx + r).ceil() as i32) + 1).min(self.w as i32);
        let y1 = (((cy + r).ceil() as i32) + 1).min(self.h as i32);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let [cr, cg, cb, _] = self.params.color;
        let mut touched = Rect::default();
        for y in y0..y1 {
            for x in x0..x1 {
                let cov = self.coverage(cx, cy, x as f32 + 0.5, y as f32 + 0.5);
                if cov <= 0.0 {
                    continue;
                }
                let ci = y as usize * self.w as usize + x as usize;
                let a = self.dab_alpha(ci, x, y, cov);
                if a <= 0.0 {
                    continue;
                }
                let i = ci * 4;
                if self.erase {
                    if !self.lock_alpha {
                        bm.px[i + 3] = clamp_byte(bm.px[i + 3] as f32 * (1.0 - a));
                    }
                } else {
                    let da = bm.px[i + 3] as f32 / 255.0;
                    if self.lock_alpha {
                        if da > 0.0 {
                            for (k, c) in [cr, cg, cb].into_iter().enumerate() {
                                bm.px[i + k] = clamp_byte(bm.px[i + k] as f32 + (c as f32 - bm.px[i + k] as f32) * a);
                            }
                        }
                    } else {
                        let oa = a + da * (1.0 - a);
                        if oa <= 0.0 {
                            bm.px[i..i + 4].copy_from_slice(&[0, 0, 0, 0]);
                        } else {
                            // A lerp of weight a / oa: a fully opaque dab writes the colour byte for byte.
                            let wgt = a / oa;
                            for (k, c) in [cr, cg, cb].into_iter().enumerate() {
                                bm.px[i + k] = clamp_byte(bm.px[i + k] as f32 + (c as f32 - bm.px[i + k] as f32) * wgt);
                            }
                            bm.px[i + 3] = clamp_byte(oa * 255.0);
                        }
                    }
                }
                touched = touched.union(&Rect::new(x, y, x + 1, y + 1));
            }
        }
        if !touched.is_empty() {
            self.bbox = self.bbox.union(&touched);
            self.pending = self.pending.union(&touched);
        }
    }

    /// Continues the stroke to (`x`, `y`): dabs every `spacing` pixels along the segment.
    pub fn to(&mut self, bm: &mut Bitmap, x: f32, y: f32) {
        let Some((lx, ly)) = self.last else {
            self.dab(bm, x, y);
            self.last = Some((x, y));
            self.carry = 0.0;
            return;
        };
        let (dx, dy) = (x - lx, y - ly);
        let len = (dx * dx + dy * dy).sqrt();
        if len <= 0.0 {
            return;
        }
        let (ux, uy) = (dx / len, dy / len);
        let step = self.spacing.max(0.25);
        let mut at = (step - self.carry).max(0.0);
        let mut guard = (len / step).ceil() as i64 + 2;
        while at <= len && guard > 0 {
            self.dab(bm, lx + ux * at, ly + uy * at);
            at += step;
            guard -= 1;
        }
        // `at - step` is where the last dab fell, or negative when none did: the carry then keeps growing.
        self.carry = (len - (at - step)).max(0.0);
        self.last = Some((x, y));
    }

    /// The final dab on the release point, so a short click or the tail of a stroke reaches the pointer.
    pub fn finish(&mut self, bm: &mut Bitmap) {
        if let Some((x, y)) = self.last {
            if self.carry > 0.0 {
                self.dab(bm, x, y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(size: f32, hardness: f32, opacity: f32, flow: f32, color: [u8; 4]) -> BrushParams {
        BrushParams { size, hardness, opacity, flow, color }
    }

    #[test]
    fn a_click_paints_a_dot_and_nothing_outside_it() {
        let mut bm = Bitmap::new(40, 40);
        let mut s = Stroke::new(params(10.0, 100.0, 100.0, 100.0, [255, 0, 0, 255]), false, 40, 40, None, false);
        s.to(&mut bm, 20.0, 20.0);
        s.finish(&mut bm);
        assert_eq!(bm.get(20, 20), Some([255, 0, 0, 255]));
        assert_eq!(bm.get(30, 30), Some([0, 0, 0, 0]));
        let b = s.bbox();
        assert!(b.x0 >= 14 && b.x1 <= 27 && b.y0 >= 14 && b.y1 <= 27, "{b:?}");
    }

    #[test]
    fn the_opacity_is_a_ceiling_even_when_the_stroke_crosses_itself() {
        let mut bm = Bitmap::new(30, 30);
        let mut s = Stroke::new(params(12.0, 100.0, 50.0, 100.0, [0, 0, 0, 255]), false, 30, 30, None, false);
        for (x, y) in [(5.0, 15.0), (25.0, 15.0), (5.0, 15.0), (25.0, 15.0)] {
            s.to(&mut bm, x, y);
        }
        let a = bm.get(15, 15).map(|p| p[3]).unwrap_or(0);
        assert!((126..=129).contains(&a), "alpha {a}");
    }

    #[test]
    fn a_low_flow_builds_up_over_the_stroke() {
        let mut bm = Bitmap::new(30, 30);
        let mut s = Stroke::new(params(10.0, 100.0, 100.0, 20.0, [0, 0, 0, 255]), false, 30, 30, None, false);
        s.to(&mut bm, 15.0, 15.0);
        let first = bm.get(15, 15).map(|p| p[3]).unwrap_or(0);
        for _ in 0..10 {
            s.to(&mut bm, 16.0, 15.0);
            s.to(&mut bm, 15.0, 15.0);
        }
        let later = bm.get(15, 15).map(|p| p[3]).unwrap_or(0);
        assert!(first < 100 && later > first, "{first} -> {later}");
    }

    #[test]
    fn the_eraser_lowers_alpha_and_respects_the_selection() {
        let mut bm = Bitmap::filled(20, 20, [10, 20, 30, 255]);
        let sel = Selection::new(crate::selection::SelShape::Rect, Rect::new(0, 0, 10, 20));
        let mut s = Stroke::new(params(30.0, 100.0, 100.0, 100.0, [0; 4]), true, 20, 20, Some(sel), false);
        s.to(&mut bm, 10.0, 10.0);
        assert_eq!(bm.get(5, 10).map(|p| p[3]), Some(0));
        assert_eq!(bm.get(15, 10).map(|p| p[3]), Some(255));
        // The colour channels stay (straight alpha).
        assert_eq!(bm.get(5, 10).map(|p| p[0]), Some(10));
    }

    #[test]
    fn lock_alpha_never_paints_transparent_pixels() {
        let mut bm = Bitmap::new(10, 10);
        bm.set(5, 5, [0, 0, 0, 255]);
        let mut s = Stroke::new(params(10.0, 100.0, 100.0, 100.0, [255, 0, 0, 255]), false, 10, 10, None, true);
        s.to(&mut bm, 5.0, 5.0);
        assert_eq!(bm.get(5, 5), Some([255, 0, 0, 255]));
        assert_eq!(bm.get(4, 5), Some([0, 0, 0, 0]));
    }
}
