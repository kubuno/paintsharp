//! The core's [`Surface`] over the framework's WinForms-like [`Graphics`]: what the stage paints a frame with.

use kubuno_desktop::ui::graphics::{
    Color, Font, FontStyle, Graphics, GraphicsState, PointF, Pen, StringAlignment, StringFormat, StringFormatFlags, StringTrimming,
};
use kubuno_desktop::ui::Rect;
use kubuno_paintsharp_keyframe_core::color::Rgba;
use kubuno_paintsharp_keyframe_core::render::{Surface, TextAlign};

/// A framework colour from a CSS colour, with the surface's current opacity applied.
pub fn color(c: Rgba, alpha: f64) -> Color {
    Color::rgba_f(f32::from(c.r) / 255.0, f32::from(c.g) / 255.0, f32::from(c.b) / 255.0, (c.a * alpha).clamp(0.0, 1.0) as f32)
}

/// Draws the core's frames on a `Graphics`.
pub struct GraphicsSurface<'a> {
    g: &'a Graphics<'a>,
    alpha: f64,
    stack: Vec<(GraphicsState, f64)>,
}

impl<'a> GraphicsSurface<'a> {
    pub fn new(g: &'a Graphics<'a>) -> Self {
        Self { g, alpha: 1.0, stack: Vec::new() }
    }

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect::new(x as f32, y as f32, (x + w) as f32, (y + h) as f32)
    }

    fn pen(&self, c: Rgba, width: f64, dash: Option<(f64, f64)>) -> Pen {
        let w = width.max(0.01) as f32;
        let pen = Pen::new(color(c, self.alpha), w);
        match dash {
            // Dash lengths are in multiples of the pen width.
            Some((d, gap)) => pen.with_dash_pattern(&[d as f32 / w, gap as f32 / w]),
            None => pen,
        }
    }
}

impl Surface for GraphicsSurface<'_> {
    fn save(&mut self) {
        self.stack.push((self.g.save(), self.alpha));
    }

    fn restore(&mut self) {
        if let Some((state, alpha)) = self.stack.pop() {
            self.g.restore(state);
            self.alpha = alpha;
        }
    }

    fn translate(&mut self, dx: f64, dy: f64) {
        self.g.translate_transform(dx as f32, dy as f32);
    }

    fn rotate(&mut self, radians: f64) {
        self.g.rotate_transform(radians.to_degrees() as f32);
    }

    fn scale(&mut self, sx: f64, sy: f64) {
        self.g.scale_transform(sx as f32, sy as f32);
    }

    fn mul_alpha(&mut self, a: f64) {
        self.alpha *= a.clamp(0.0, 1.0);
    }

    fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64, c: Rgba) {
        let (r, b) = (Self::rect(x, y, w, h), color(c, self.alpha));
        if radius > 0.0 {
            self.g.fill_rounded_rectangle(b, r, radius as f32);
        } else {
            self.g.fill_rectangle(b, r);
        }
    }

    fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64, c: Rgba, width: f64) {
        let (r, pen) = (Self::rect(x, y, w, h), self.pen(c, width, None));
        if radius > 0.0 {
            self.g.draw_rounded_rectangle(&pen, r, radius as f32);
        } else {
            self.g.draw_rectangle(&pen, r);
        }
    }

    fn fill_ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, c: Rgba) {
        self.g.fill_ellipse(color(c, self.alpha), Self::rect(cx - rx, cy - ry, 2.0 * rx, 2.0 * ry));
    }

    fn stroke_ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, c: Rgba, width: f64) {
        let pen = self.pen(c, width, None);
        self.g.draw_ellipse(&pen, Self::rect(cx - rx, cy - ry, 2.0 * rx, 2.0 * ry));
    }

    fn text(&mut self, text: &str, x: f64, y: f64, size: f64, weight: u32, family: &str, align: TextAlign, c: Rgba) {
        if text.is_empty() {
            return;
        }
        let style = if weight >= 600 { FontStyle::BOLD } else { FontStyle::REGULAR };
        let family = family.split(',').next().unwrap_or("Segoe UI").trim().trim_matches('"');
        let font = Font::with_dip(if family.is_empty() { "Segoe UI" } else { family }, size as f32, style);
        let (alignment, left) = match align {
            TextAlign::Left => (StringAlignment::Near, x),
            TextAlign::Center => (StringAlignment::Center, x - 2000.0),
            TextAlign::Right => (StringAlignment::Far, x - 4000.0),
        };
        let format = StringFormat::generic_default()
            .with_alignment(alignment)
            .with_flags(StringFormatFlags::NO_WRAP | StringFormatFlags::NO_CLIP)
            .with_trimming(StringTrimming::None);
        let rect = Self::rect(left, y, 4000.0, size * 1.6);
        self.g.draw_string(text, &font, color(c, self.alpha), rect, &format);
    }

    fn polyline(&mut self, points: &[(f64, f64)], closed: bool, c: Rgba, width: f64, dash: Option<(f64, f64)>) {
        if points.len() < 2 {
            return;
        }
        let pen = self.pen(c, width, dash);
        let pts: Vec<PointF> = points.iter().map(|&(x, y)| PointF { x: x as f32, y: y as f32 }).collect();
        if closed {
            self.g.draw_polygon(&pen, &pts);
        } else {
            self.g.draw_lines(&pen, &pts);
        }
    }

    fn placeholder(&mut self, w: f64, h: f64, label: &str) {
        // A pale hatched box with its kind: stands for content the engine cannot draw yet.
        let ink = Rgba::rgb(0xb0, 0xb8, 0xc8);
        self.fill_rect(0.0, 0.0, w, h, 0.0, ink.with_alpha(0.12));
        self.stroke_rect(0.0, 0.0, w, h, 0.0, ink.with_alpha(0.7), 1.0);
        let step = 24.0;
        let mut d = step;
        let pen = self.pen(ink.with_alpha(0.35), 1.0, None);
        while d < w + h {
            let (x0, y0) = (d.min(w), (d - w).max(0.0));
            let (x1, y1) = ((d - h).max(0.0), d.min(h));
            self.g.draw_line(&pen, PointF { x: x0 as f32, y: y0 as f32 }, PointF { x: x1 as f32, y: y1 as f32 });
            d += step;
        }
        self.text(label, w / 2.0, h / 2.0 - 9.0, 14.0, 400, "Segoe UI", TextAlign::Center, ink);
    }
}
