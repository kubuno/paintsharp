//! The program monitor's [`Surface`] over the framework's Canvas: the engine's frame renderer
//! (`kubuno_paintsharp_motion_core::render`) draws through it with rectangles and one-line texts.

use kubuno_desktop::ui::{Canvas, Rect};
use kubuno_drive_desktop_app_controls::gfx::FontStyle;
use kubuno_drive_desktop_app_controls::{Color, TextAlign, TextFormat};
use kubuno_paintsharp_motion_core::render::{HAlign, Rgba, Surface, TextStyle};

/// The framework colour of an engine colour.
pub fn color(c: Rgba) -> Color {
    Color::new(f32::from(c.r) / 255.0, f32::from(c.g) / 255.0, f32::from(c.b) / 255.0, c.a)
}

/// The text format of an engine text style (the web's `sans-serif` is the UI font).
pub fn format(style: &TextStyle) -> TextFormat {
    let family = match style.family {
        "" | "sans-serif" | "system-ui" => "Segoe UI",
        other => other.split(',').next().map_or(other, |f| f.trim().trim_matches(|c| c == '"' || c == '\'')),
    };
    let mut f = TextFormat::new(family, style.size.max(1.0) as f32, if style.bold { 700 } else { 400 });
    if style.italic {
        f.style = FontStyle::Italic;
    }
    f
}

/// A surface drawing on `canvas`, `(left, top)` being the control's offset in the window.
pub struct CanvasSurface<'a> {
    canvas: &'a dyn Canvas,
    left: f32,
    top: f32,
    clips: usize,
}

impl<'a> CanvasSurface<'a> {
    pub fn new(canvas: &'a dyn Canvas, left: f32, top: f32) -> Self {
        Self { canvas, left, top, clips: 0 }
    }

    fn rect(&self, x: f64, y: f64, w: f64, h: f64) -> Rect {
        let (l, t) = (self.left + x as f32, self.top + y as f32);
        Rect::new(l, t, l + w as f32, t + h as f32)
    }
}

impl Drop for CanvasSurface<'_> {
    fn drop(&mut self) {
        // A renderer that forgot to pop must not leave the canvas clipped for the next control.
        while self.clips > 0 {
            self.canvas.pop_clip();
            self.clips -= 1;
        }
    }
}

impl Surface for CanvasSurface<'_> {
    fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, c: Rgba) {
        if w > 0.0 && h > 0.0 && c.a > 0.0 {
            self.canvas.fill_rounded(&self.rect(x, y, w, h), 0.0, &color(c));
        }
    }

    fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64, line: f64, c: Rgba) {
        if w > 0.0 && h > 0.0 && c.a > 0.0 {
            self.canvas.stroke_rounded_w(&self.rect(x, y, w, h), 0.0, &color(c), line as f32);
        }
    }

    fn draw_text(&mut self, text: &str, x: f64, y: f64, style: &TextStyle) {
        if text.is_empty() || style.color.a <= 0.0 {
            return;
        }
        let f = format(style);
        let w = f64::from(self.canvas.measure(text, &f));
        let left = match style.align {
            HAlign::Left => x,
            HAlign::Center => x - w / 2.0,
            HAlign::Right => x - w,
        };
        let h = style.size * 1.6;
        let r = self.rect(left, y - h / 2.0, w + 4.0, h);
        self.canvas.text_aligned(text, &r, &f, &color(style.color), TextAlign::Leading);
    }

    fn measure_text(&mut self, text: &str, style: &TextStyle) -> f64 {
        f64::from(self.canvas.measure(text, &format(style)))
    }

    fn push_clip(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.canvas.push_clip(&self.rect(x, y, w.max(0.0), h.max(0.0)));
        self.clips += 1;
    }

    fn pop_clip(&mut self) {
        if self.clips > 0 {
            self.canvas.pop_clip();
            self.clips -= 1;
        }
    }
}
