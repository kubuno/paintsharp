//! [`GfxSurface`]: the core's [`Surface`] over the framework's `Graphics` (Direct2D when the renderer lends a
//! device, Canvas v2 otherwise). Everything the painters draw is in points of the page; the surface places the page at
//! `(ox, oy)` on screen and scales it by `zoom` itself (so text is laid out at its final size, not scaled bitmaps).

use kubuno_desktop::ui::graphics::{Color, Font, FontStyle, Graphics, GraphicsState, LineCap, LineJoin, Pen, PointF, StringFormat};
use kubuno_desktop::ui::Rect as UiRect;
use kubuno_paintsharp_pdfwriter_core::render::{Stroke, Surface, TextStyle};
use kubuno_paintsharp_pdfwriter_core::{Rect, Rgba};

/// The system font a PDF font family is shown with (the standard-14 names are not Windows fonts).
pub fn system_family(family: &str) -> &str {
    let f = family.to_ascii_lowercase();
    if f.is_empty() || f.starts_with("helvetica") {
        "Arial"
    } else if f.starts_with("times") && !f.contains("new roman") {
        "Times New Roman"
    } else if f.starts_with("courier") && !f.contains("new") {
        "Courier New"
    } else {
        family
    }
}

pub fn gfx_color(c: Rgba) -> Color {
    Color::rgba_f(c.r, c.g, c.b, c.a)
}

/// The surface over one `Graphics`.
pub struct GfxSurface<'a> {
    g: &'a Graphics<'a>,
    ox: f32,
    oy: f32,
    zoom: f32,
    saved: Vec<GraphicsState>,
}

impl<'a> GfxSurface<'a> {
    /// A surface placing the page's origin at `(ox, oy)` (window DIP) at scale `zoom`.
    pub fn new(g: &'a Graphics<'a>, ox: f32, oy: f32, zoom: f32) -> Self {
        Self { g, ox, oy, zoom, saved: Vec::new() }
    }

    fn pt(&self, x: f64, y: f64) -> PointF {
        PointF::new(self.ox + x as f32 * self.zoom, self.oy + y as f32 * self.zoom)
    }

    fn rect_of(&self, r: Rect) -> UiRect {
        let a = self.pt(r.x, r.y);
        let b = self.pt(r.x + r.w, r.y + r.h);
        UiRect::new(a.x, a.y, b.x, b.y)
    }

    fn pen(&self, s: &Stroke) -> Pen {
        let width = (s.width as f32 * self.zoom).max(0.5);
        let mut pen = Pen::new(gfx_color(s.color), width).with_caps(LineCap::Round).with_join(LineJoin::Round);
        if !s.dash.is_empty() {
            // Dash patterns are measured in pen widths.
            let pattern: Vec<f32> = s.dash.iter().map(|d| (*d as f32 * self.zoom / width).max(0.1)).collect();
            pen = pen.with_dash_pattern(&pattern);
        }
        pen
    }

    fn font(&self, style: &TextStyle) -> Font {
        let mut font = Font::with_dip(system_family(&style.family), (style.size as f32 * self.zoom).max(1.0), FontStyle::REGULAR);
        if style.bold {
            font = font.bold();
        }
        if style.italic {
            font = font.italic();
        }
        font
    }
}

impl Surface for GfxSurface<'_> {
    fn save(&mut self) {
        let state = self.g.save();
        self.saved.push(state);
    }

    fn restore(&mut self) {
        if let Some(state) = self.saved.pop() {
            self.g.restore(state);
        }
    }

    fn rotate(&mut self, degrees: f64, cx: f64, cy: f64) {
        self.g.rotate_transform_at(degrees as f32, self.pt(cx, cy));
    }

    fn rect(&mut self, r: Rect, radius: f64, fill: Option<Rgba>, stroke: Option<&Stroke>) {
        let ui = self.rect_of(r);
        let rad = (radius as f32 * self.zoom).min((ui.right - ui.left) / 2.0).min((ui.bottom - ui.top) / 2.0);
        if let Some(c) = fill {
            if rad > 0.5 {
                self.g.fill_rounded_rectangle(gfx_color(c), ui, rad);
            } else {
                self.g.fill_rectangle(gfx_color(c), ui);
            }
        }
        if let Some(s) = stroke {
            let pen = self.pen(s);
            if rad > 0.5 {
                self.g.draw_rounded_rectangle(&pen, ui, rad);
            } else {
                self.g.draw_rectangle(&pen, ui);
            }
        }
    }

    fn ellipse(&mut self, r: Rect, fill: Option<Rgba>, stroke: Option<&Stroke>) {
        let ui = self.rect_of(r);
        if let Some(c) = fill {
            self.g.fill_ellipse(gfx_color(c), ui);
        }
        if let Some(s) = stroke {
            self.g.draw_ellipse(&self.pen(s), ui);
        }
    }

    fn polyline(&mut self, points: &[(f64, f64)], stroke: &Stroke) {
        if points.len() < 2 {
            return;
        }
        let pts: Vec<PointF> = points.iter().map(|p| self.pt(p.0, p.1)).collect();
        self.g.draw_lines(&self.pen(stroke), &pts);
    }

    fn polygon(&mut self, points: &[(f64, f64)], fill: Option<Rgba>, stroke: Option<&Stroke>) {
        if points.len() < 3 {
            return;
        }
        let pts: Vec<PointF> = points.iter().map(|p| self.pt(p.0, p.1)).collect();
        if let Some(c) = fill {
            self.g.fill_polygon(gfx_color(c), &pts);
        }
        if let Some(s) = stroke {
            self.g.draw_polygon(&self.pen(s), &pts);
        }
    }

    fn text(&mut self, text: &str, x: f64, y: f64, style: &TextStyle) {
        if text.is_empty() {
            return;
        }
        self.g.draw_string_at(text, &self.font(style), gfx_color(style.color), self.pt(x, y));
    }

    fn measure(&mut self, text: &str, style: &TextStyle) -> f64 {
        if text.is_empty() {
            return 0.0;
        }
        let w = self.g.measure_string(text, &self.font(style), None, &StringFormat::generic_typographic()).width;
        w as f64 / self.zoom as f64
    }
}
