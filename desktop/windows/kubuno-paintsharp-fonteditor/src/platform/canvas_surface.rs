//! The editor's [`Surface`] over the framework's Canvas v2: paths with brushes and pens, and text.
//!
//! The renderer of the engine (`kubuno_paintsharp_fonteditor_core::render`) draws in the control's own
//! coordinates; the surface shifts them by the control's origin in the window with `push_offset`.

use kubuno_drive_desktop_app_controls::gfx::{Brush, Color, FillRule, LineCap, LineJoin, Path, Pen, TextFormat};
use kubuno_desktop::ui::{Canvas, Rect};
use kubuno_paintsharp_fonteditor_core::render::{Path as EnginePath, PathCmd, Rgba, Surface};

const FAMILY: &str = "Segoe UI";

/// The surface over one frame of a [`Canvas`].
pub struct CanvasSurface<'a> {
    canvas: &'a dyn Canvas,
    /// The control's size, for the clip.
    width: f32,
    height: f32,
}

fn color(c: Rgba) -> Color {
    Color::rgba8(c.r, c.g, c.b, f32::from(c.a) / 255.0)
}

/// The engine's path as a Canvas path.
pub fn to_path(p: &EnginePath) -> Path {
    let mut out = Path::new();
    for cmd in &p.0 {
        match *cmd {
            PathCmd::Move(x, y) => out.move_to((x, y)),
            PathCmd::Line(x, y) => out.line_to((x, y)),
            PathCmd::Cubic(a, b, c, d, e, f) => out.curve_to((a, b), (c, d), (e, f)),
            PathCmd::Close => out.close_path(),
        }
    }
    out
}

impl<'a> CanvasSurface<'a> {
    /// A surface drawing in the `(left, top, right, bottom)` box of `canvas` (window DIPs), clipped to it.
    pub fn begin(canvas: &'a dyn Canvas, bounds: Rect) -> Self {
        canvas.push_clip(&bounds);
        canvas.push_offset(bounds.left, bounds.top);
        Self { canvas, width: bounds.right - bounds.left, height: bounds.bottom - bounds.top }
    }

    /// Ends the frame: undoes the offset and the clip.
    pub fn end(self) {
        self.canvas.pop_offset();
        self.canvas.pop_clip();
    }

    pub fn size(&self) -> (f32, f32) {
        (self.width, self.height)
    }
}

impl Surface for CanvasSurface<'_> {
    fn fill_path(&mut self, path: &EnginePath, c: Rgba, even_odd: bool) {
        let rule = if even_odd { FillRule::EvenOdd } else { FillRule::NonZero };
        self.canvas.fill_path(&to_path(path), rule, &Brush::Solid(color(c)));
    }

    fn stroke_path(&mut self, path: &EnginePath, c: Rgba, width: f64, dash: &[f64]) {
        let w = (width as f32).max(0.1);
        let mut pen = Pen::solid(w);
        pen.start_cap = LineCap::Round;
        pen.end_cap = LineCap::Round;
        pen.join = LineJoin::Round;
        if !dash.is_empty() {
            // The pen's dash pattern is in multiples of the width.
            pen.dash = Some(dash.iter().map(|d| *d as f32 / w).collect());
        }
        self.canvas.stroke_path(&to_path(path), &pen, &Brush::Solid(color(c)));
    }

    fn text(&mut self, text: &str, x: f64, baseline_y: f64, size: f64, c: Rgba, right: bool) {
        let format = TextFormat::new(FAMILY, size as f32, 400);
        let m = self.canvas.measure_text(text, &format);
        let left = if right { x as f32 - m.width } else { x as f32 };
        let top = baseline_y as f32 - m.ascent;
        let rect = Rect::new(left, top, left + m.width + 2.0, top + m.height);
        self.canvas.text(text, &rect, &format, &color(c), false);
    }
}
