//! PNG export: the first artboard painted by the engine's renderer over the portable raster canvas (the same
//! `Surface` adapter as the window's, so the export looks like what is on screen, without the selection overlay).

use kubuno_desktop_raster::tiny_skia::Pixmap;
use kubuno_desktop_raster::{encode_png, RasterCanvas, RasterContext};
use kubuno_drive_desktop_app_controls::gfx::Color;
use kubuno_drive_desktop_app_controls::{Canvas, TextFormats, Theme};
use kubuno_paintsharp_apex_core::doc::Doc;
use kubuno_paintsharp_apex_core::render::{render_page, Surface};

use super::canvas_surface::CanvasSurface;

/// The largest side of an export, in pixels.
const MAX_SIDE: f64 = 16384.0;

/// The PNG of the first artboard at `scale` (1 = one pixel per document unit).
pub fn render_png(doc: &Doc, scale: f32) -> Result<Vec<u8>, String> {
    let ab = doc.artboards.first().ok_or("the document has no artboard")?;
    let s = f64::from(scale);
    let (w, h) = ((ab.width * s).round(), (ab.height * s).round());
    if !(w >= 1.0 && h >= 1.0 && w <= MAX_SIDE && h <= MAX_SIDE) {
        return Err(format!("the artboard size {w} x {h} is out of range"));
    }
    let mut pixmap = Pixmap::new(w as u32, h as u32).ok_or("the image could not be allocated")?;
    let ctx = RasterContext::new();
    let theme = Theme::light();
    let formats = TextFormats::new(None);
    {
        let canvas = RasterCanvas::new(&ctx, &mut pixmap, 1.0, &theme, &formats);
        canvas.clear(Color::new(0.0, 0.0, 0.0, 0.0));
        let mut surface = CanvasSurface::new(&canvas as &dyn Canvas);
        // The artboard's origin goes to the image's origin.
        use kubuno_paintsharp_apex_core::geom::Affine;
        surface.push_transform(&Affine::scale(s, s));
        surface.push_transform(&Affine::translate(-ab.x, -ab.y));
        render_page(&mut surface, doc, s, false);
        surface.pop_transform();
        surface.pop_transform();
    }
    encode_png(w as u32, h as u32, pixmap.data())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_apex_core::doc::Doc;

    #[test]
    fn a_blank_page_exports_a_png_of_the_artboard_size() {
        let doc = Doc::blank("ab1");
        let bytes = render_png(&doc, 0.1).expect("png");
        assert_eq!(&bytes[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
        // The IHDR holds the size: 1920 x 1080 at 10 %.
        assert_eq!(u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]), 192);
        assert_eq!(u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]), 108);
    }
}
