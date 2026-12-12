//! Painting the flattened image into a viewport at a zoom: the part of the document in view, scaled
//! (nearest when magnified, 2x2 supersampled when reduced) over a transparency checkerboard. RGBA8 out, opaque,
//! so straight and premultiplied agree.

use crate::bitmap::Bitmap;

/// Where the document sits in the viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewParams {
    /// Viewport pixels per document pixel.
    pub zoom: f32,
    /// The viewport position of the document's top-left corner.
    pub ox: f32,
    pub oy: f32,
    pub out_w: u32,
    pub out_h: u32,
    /// What surrounds the document.
    pub ground: [u8; 3],
    pub checker_a: [u8; 3],
    pub checker_b: [u8; 3],
    /// A checkerboard square, in viewport pixels.
    pub checker_size: u32,
}

fn checker(p: &ViewParams, x: u32, y: u32) -> [u8; 3] {
    let s = p.checker_size.max(1);
    if (x / s + y / s).is_multiple_of(2) {
        p.checker_a
    } else {
        p.checker_b
    }
}

/// The viewport as RGBA8 (`out_w * out_h * 4` bytes).
pub fn render_view(flat: &Bitmap, p: &ViewParams) -> Vec<u8> {
    let (ow, oh) = (p.out_w as usize, p.out_h as usize);
    let mut out = vec![255u8; ow * oh * 4];
    let zoom = p.zoom.max(1e-4);
    let inv = 1.0 / zoom;
    let (fw, fh) = (flat.w as f32, flat.h as f32);
    // The viewport rows and columns that can touch the document.
    let x_lo = (p.ox.floor().max(0.0) as usize).min(ow);
    let x_hi = ((p.ox + fw * zoom).ceil().max(0.0) as usize).min(ow);
    let y_lo = (p.oy.floor().max(0.0) as usize).min(oh);
    let y_hi = ((p.oy + fh * zoom).ceil().max(0.0) as usize).min(oh);
    for px in out.chunks_exact_mut(4) {
        px[0] = p.ground[0];
        px[1] = p.ground[1];
        px[2] = p.ground[2];
    }
    let sub: &[f32] = if zoom < 1.0 { &[0.25, 0.75] } else { &[0.5] };
    for y in y_lo..y_hi {
        for x in x_lo..x_hi {
            let (mut r, mut g, mut b, mut n) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
            let back = checker(p, x as u32, y as u32);
            for sy in sub {
                for sx in sub {
                    let u = ((x as f32 + sx) - p.ox) * inv;
                    let v = ((y as f32 + sy) - p.oy) * inv;
                    if u < 0.0 || v < 0.0 || u >= fw || v >= fh {
                        continue;
                    }
                    let i = flat.idx(u as u32, v as u32);
                    let a = flat.px[i + 3] as f32 / 255.0;
                    r += flat.px[i] as f32 * a + back[0] as f32 * (1.0 - a);
                    g += flat.px[i + 1] as f32 * a + back[1] as f32 * (1.0 - a);
                    b += flat.px[i + 2] as f32 * a + back[2] as f32 * (1.0 - a);
                    n += 1.0;
                }
            }
            if n > 0.0 {
                let o = (y * ow + x) * 4;
                out[o] = (r / n + 0.5) as u8;
                out[o + 1] = (g / n + 0.5) as u8;
                out[o + 2] = (b / n + 0.5) as u8;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(zoom: f32, ox: f32, oy: f32) -> ViewParams {
        ViewParams { zoom, ox, oy, out_w: 8, out_h: 8, ground: [10, 10, 10], checker_a: [200, 200, 200], checker_b: [100, 100, 100], checker_size: 4 }
    }

    #[test]
    fn magnified_pixels_are_blocks_around_a_ground() {
        let mut bm = Bitmap::new(2, 2);
        bm.set(0, 0, [255, 0, 0, 255]);
        let out = render_view(&bm, &params(2.0, 2.0, 2.0));
        // The document covers viewport 2..6; its (0,0) pixel is the 2x2 block at 2..4.
        assert_eq!(&out[(2 * 8 + 2) * 4..(2 * 8 + 2) * 4 + 3], &[255, 0, 0]);
        assert_eq!(&out[(3 * 8 + 3) * 4..(3 * 8 + 3) * 4 + 3], &[255, 0, 0]);
        // Outside the document: the ground.
        assert_eq!(&out[0..3], &[10, 10, 10]);
    }

    #[test]
    fn transparency_shows_the_checkerboard() {
        let bm = Bitmap::new(8, 8);
        let out = render_view(&bm, &params(1.0, 0.0, 0.0));
        assert_eq!(&out[0..3], &[200, 200, 200]);
        assert_eq!(&out[(4 * 4)..(4 * 4) + 3], &[100, 100, 100]);
    }

    #[test]
    fn reduced_views_average_the_pixels() {
        let mut bm = Bitmap::filled(4, 4, [0, 0, 0, 255]);
        for y in 0..4 {
            bm.set(1, y, [255, 255, 255, 255]);
            bm.set(3, y, [255, 255, 255, 255]);
        }
        let out = render_view(&bm, &params(0.5, 0.0, 0.0));
        // Each output pixel covers a black and a white column: mid grey.
        assert!((out[0] as i32 - 128).abs() <= 2);
    }
}
