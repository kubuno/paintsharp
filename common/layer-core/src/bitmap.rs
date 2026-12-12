//! Pixel buffers: [`Bitmap`] (straight-alpha RGBA8, row-major) and [`Rect`] (integer, half-open).

/// A half-open integer rectangle (`x1`/`y1` are exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Rect {
    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Self {
        Self { x0, y0, x1, y1 }
    }

    /// A rectangle from two corners in any order.
    pub fn from_corners(ax: i32, ay: i32, bx: i32, by: i32) -> Self {
        Self::new(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
    }

    pub fn width(&self) -> i32 {
        (self.x1 - self.x0).max(0)
    }

    pub fn height(&self) -> i32 {
        (self.y1 - self.y0).max(0)
    }

    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }

    pub fn union(&self, o: &Rect) -> Rect {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        Rect::new(self.x0.min(o.x0), self.y0.min(o.y0), self.x1.max(o.x1), self.y1.max(o.y1))
    }

    pub fn intersect(&self, o: &Rect) -> Rect {
        let r = Rect::new(self.x0.max(o.x0), self.y0.max(o.y0), self.x1.min(o.x1), self.y1.min(o.y1));
        if r.is_empty() {
            Rect::default()
        } else {
            r
        }
    }

    /// The part of this rectangle inside a `w` x `h` bitmap.
    pub fn clamp_to(&self, w: u32, h: u32) -> Rect {
        self.intersect(&Rect::new(0, 0, w as i32, h as i32))
    }
}

/// Straight (non-premultiplied) RGBA8 pixels, row-major, no padding.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Bitmap {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Bitmap {
    /// A fully transparent bitmap.
    pub fn new(w: u32, h: u32) -> Self {
        Self { w, h, px: vec![0; w as usize * h as usize * 4] }
    }

    /// A bitmap filled with `rgba`.
    pub fn filled(w: u32, h: u32, rgba: [u8; 4]) -> Self {
        let mut px = Vec::with_capacity(w as usize * h as usize * 4);
        for _ in 0..(w as usize * h as usize) {
            px.extend_from_slice(&rgba);
        }
        Self { w, h, px }
    }

    pub fn from_raw(w: u32, h: u32, px: Vec<u8>) -> Option<Self> {
        (px.len() == w as usize * h as usize * 4).then_some(Self { w, h, px })
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w as i32, self.h as i32)
    }

    #[inline]
    pub fn idx(&self, x: u32, y: u32) -> usize {
        (y as usize * self.w as usize + x as usize) * 4
    }

    pub fn get(&self, x: i32, y: i32) -> Option<[u8; 4]> {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return None;
        }
        let i = self.idx(x as u32, y as u32);
        Some([self.px[i], self.px[i + 1], self.px[i + 2], self.px[i + 3]])
    }

    pub fn set(&mut self, x: i32, y: i32, c: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 {
            return;
        }
        let i = self.idx(x as u32, y as u32);
        self.px[i..i + 4].copy_from_slice(&c);
    }

    /// Whether every pixel is fully transparent.
    pub fn is_blank(&self) -> bool {
        self.px.chunks_exact(4).all(|p| p[3] == 0)
    }

    /// The pixels of `r` (clipped to the bitmap), as a packed buffer of the clipped size.
    pub fn read_rect(&self, r: &Rect) -> Vec<u8> {
        let r = r.clamp_to(self.w, self.h);
        let mut out = Vec::with_capacity(r.width() as usize * r.height() as usize * 4);
        for y in r.y0..r.y1 {
            let a = self.idx(r.x0 as u32, y as u32);
            out.extend_from_slice(&self.px[a..a + r.width() as usize * 4]);
        }
        out
    }

    /// Writes a packed buffer (as [`Bitmap::read_rect`] returns) back at `r`.
    pub fn write_rect(&mut self, r: &Rect, data: &[u8]) {
        let c = r.clamp_to(self.w, self.h);
        if c != *r || data.len() != r.width() as usize * r.height() as usize * 4 {
            return;
        }
        let row = r.width() as usize * 4;
        for (n, y) in (r.y0..r.y1).enumerate() {
            let a = self.idx(r.x0 as u32, y as u32);
            self.px[a..a + row].copy_from_slice(&data[n * row..(n + 1) * row]);
        }
    }

    /// A copy of `r` (clipped) as a new bitmap.
    pub fn crop(&self, r: &Rect) -> Bitmap {
        let r = r.clamp_to(self.w, self.h);
        Bitmap { w: r.width() as u32, h: r.height() as u32, px: self.read_rect(&r) }
    }

    /// The bitmap shifted by (`dx`, `dy`): what leaves the canvas is lost, what enters is transparent.
    pub fn translated(&self, dx: i32, dy: i32) -> Bitmap {
        let mut out = Bitmap::new(self.w, self.h);
        let (w, h) = (self.w as i32, self.h as i32);
        let sx0 = (-dx).max(0);
        let sx1 = (w - dx).min(w);
        if sx1 <= sx0 {
            return out;
        }
        let n = (sx1 - sx0) as usize * 4;
        for sy in (-dy).max(0)..(h - dy).min(h) {
            let s = self.idx(sx0 as u32, sy as u32);
            let d = out.idx((sx0 + dx) as u32, (sy + dy) as u32);
            out.px[d..d + n].copy_from_slice(&self.px[s..s + n]);
        }
        out
    }

    /// `src` drawn at (`ox`, `oy`) over a transparent bitmap of `w` x `h` (clipped).
    pub fn placed(src: &Bitmap, w: u32, h: u32, ox: i32, oy: i32) -> Bitmap {
        let mut out = Bitmap::new(w, h);
        for sy in 0..src.h as i32 {
            let dy = sy + oy;
            if dy < 0 || dy >= h as i32 {
                continue;
            }
            let x0 = (-ox).max(0);
            let x1 = (w as i32 - ox).min(src.w as i32);
            if x1 <= x0 {
                continue;
            }
            let s = src.idx(x0 as u32, sy as u32);
            let d = out.idx((x0 + ox) as u32, dy as u32);
            let n = (x1 - x0) as usize * 4;
            out.px[d..d + n].copy_from_slice(&src.px[s..s + n]);
        }
        out
    }

    /// `src` stretched (nearest neighbour) to `w` x `h`.
    pub fn stretched(src: &Bitmap, w: u32, h: u32) -> Bitmap {
        if src.w == w && src.h == h {
            return src.clone();
        }
        let mut out = Bitmap::new(w, h);
        if src.w == 0 || src.h == 0 {
            return out;
        }
        for y in 0..h {
            let sy = (y as u64 * src.h as u64 / h as u64) as u32;
            for x in 0..w {
                let sx = (x as u64 * src.w as u64 / w as u64) as u32;
                let s = src.idx(sx, sy);
                let d = out.idx(x, y);
                out.px[d..d + 4].copy_from_slice(&src.px[s..s + 4]);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects_union_and_intersect() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 20, 20);
        assert_eq!(a.union(&b), Rect::new(0, 0, 20, 20));
        assert_eq!(a.intersect(&b), Rect::new(5, 5, 10, 10));
        assert!(a.intersect(&Rect::new(10, 0, 12, 4)).is_empty());
        assert_eq!(Rect::default().union(&b), b);
    }

    #[test]
    fn read_and_write_rect_round_trip() {
        let mut bm = Bitmap::filled(4, 4, [1, 2, 3, 255]);
        let r = Rect::new(1, 1, 3, 3);
        let patch = bm.read_rect(&r);
        assert_eq!(patch.len(), 16);
        bm.write_rect(&r, &[9; 16]);
        assert_eq!(bm.get(1, 1), Some([9, 9, 9, 9]));
        assert_eq!(bm.get(0, 0), Some([1, 2, 3, 255]));
        bm.write_rect(&r, &patch);
        assert_eq!(bm.get(1, 1), Some([1, 2, 3, 255]));
    }

    #[test]
    fn translate_loses_what_leaves_and_adds_transparent() {
        let mut bm = Bitmap::new(3, 1);
        bm.set(0, 0, [255, 0, 0, 255]);
        bm.set(2, 0, [0, 255, 0, 255]);
        let t = bm.translated(1, 0);
        assert_eq!(t.get(0, 0), Some([0, 0, 0, 0]));
        assert_eq!(t.get(1, 0), Some([255, 0, 0, 255]));
        assert_eq!(t.get(2, 0), Some([0, 0, 0, 0]));
        assert_eq!(bm.translated(-1, 0).get(1, 0), Some([0, 255, 0, 255]));
        assert!(bm.translated(5, 5).is_blank());
    }

    #[test]
    fn placed_clips_to_the_canvas() {
        let src = Bitmap::filled(2, 2, [7, 7, 7, 255]);
        let p = Bitmap::placed(&src, 3, 3, 2, 2);
        assert_eq!(p.get(2, 2), Some([7, 7, 7, 255]));
        assert_eq!(p.get(1, 1), Some([0, 0, 0, 0]));
    }
}
