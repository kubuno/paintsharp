//! The engine's [`Surface`] over the framework's Canvas v2: paths with brushes and pens, transforms, clip
//! layers and text. The default renderer of the desktop framework is the CPU one, which lends no Direct2D
//! device, so a control can only draw through `Canvas` - and so does the PNG export (a raster canvas over a
//! pixmap).

use kubuno_desktop::ui::Canvas;
use kubuno_drive_desktop_app_controls::gfx::{Affine, Brush, Color, FillRule as GFill, FontStyle, GradientStop, LineCap, LineJoin, Path, Pen, Point, TextFormat, TextLayout};
use kubuno_paintsharp_apex_core::geom::{Affine as CoreAffine, FillRule, Seg};
use kubuno_paintsharp_apex_core::render::{Cap, Font, Join, Paint, Rgba, StrokeStyle, Surface, TextAlign};

/// The surface over one frame of a [`Canvas`].
pub struct CanvasSurface<'a> {
    canvas: &'a dyn Canvas,
}

fn color(c: Rgba) -> Color {
    Color::new(c.r, c.g, c.b, c.a)
}

/// The engine's affine map as a Canvas one.
pub fn affine(m: &CoreAffine) -> Affine {
    Affine::new([m.a, m.b, m.c, m.d, m.e, m.f])
}

/// The engine's segments as a Canvas path.
pub fn to_path(segs: &[Seg]) -> Path {
    let mut p = Path::new();
    for s in segs {
        match *s {
            Seg::MoveTo(a) => p.move_to((a.x, a.y)),
            Seg::LineTo(a) => p.line_to((a.x, a.y)),
            Seg::CubicTo(a, b, c) => p.curve_to((a.x, a.y), (b.x, b.y), (c.x, c.y)),
            Seg::Close => p.close_path(),
        }
    }
    p
}

fn brush(p: &Paint) -> Brush {
    let stops = |s: &[kubuno_paintsharp_apex_core::render::GradStop]| s.iter().map(|g| GradientStop { offset: g.pos, color: color(g.color) }).collect::<Vec<_>>();
    match p {
        Paint::Solid(c) => Brush::Solid(color(*c)),
        Paint::Linear { from, to, stops: s } => Brush::Linear { start: Point::new(from.x as f32, from.y as f32), end: Point::new(to.x as f32, to.y as f32), stops: stops(s) },
        Paint::Radial { center, radius, stops: s } => Brush::Radial { center: Point::new(center.x as f32, center.y as f32), radius_x: *radius as f32, radius_y: *radius as f32, stops: stops(s) },
    }
}

fn pen(s: &StrokeStyle) -> Pen {
    let w = s.width.max(1e-6) as f32;
    let mut pen = Pen::solid(w);
    let cap = match s.cap {
        Cap::Butt => LineCap::Butt,
        Cap::Round => LineCap::Round,
        Cap::Square => LineCap::Square,
    };
    pen.start_cap = cap;
    pen.end_cap = cap;
    pen.join = match s.join {
        Join::Miter => LineJoin::Miter,
        Join::Round => LineJoin::Round,
        Join::Bevel => LineJoin::Bevel,
    };
    pen.miter_limit = s.miter_limit as f32;
    if s.dash.iter().any(|d| *d > 0.0) {
        // Direct2D's convention: the dash lengths are multiples of the width.
        pen.dash = Some(s.dash.iter().map(|d| *d as f32 / w).collect());
    }
    pen
}

fn format(f: &Font) -> TextFormat {
    let mut t = TextFormat::new(&f.family, f.size as f32, f.weight);
    if f.italic {
        t.style = FontStyle::Italic;
    }
    t
}

impl<'a> CanvasSurface<'a> {
    pub fn new(canvas: &'a dyn Canvas) -> Self {
        Self { canvas }
    }
}

impl Surface for CanvasSurface<'_> {
    fn push_transform(&mut self, m: &CoreAffine) {
        self.canvas.push_transform(&affine(m));
    }
    fn pop_transform(&mut self) {
        self.canvas.pop_transform();
    }
    fn push_clip(&mut self, segs: &[Seg], _rule: FillRule) {
        self.canvas.push_layer(1.0, Some(&to_path(segs)));
    }
    fn pop_clip(&mut self) {
        self.canvas.pop_layer();
    }
    fn fill_path(&mut self, segs: &[Seg], rule: FillRule, paint: &Paint) {
        let rule = match rule {
            FillRule::NonZero => GFill::NonZero,
            FillRule::EvenOdd => GFill::EvenOdd,
        };
        self.canvas.fill_path(&to_path(segs), rule, &brush(paint));
    }
    fn stroke_path(&mut self, segs: &[Seg], stroke: &StrokeStyle, paint: &Paint) {
        self.canvas.stroke_path(&to_path(segs), &pen(stroke), &brush(paint));
    }
    fn draw_text(&mut self, text: &str, x: f64, y: f64, font: &Font, align: TextAlign, c: Rgba) {
        if text.is_empty() {
            return;
        }
        let fmt = format(font);
        let m = self.canvas.measure_text(text, &fmt);
        let w = f64::from(m.width);
        let ox = match align {
            TextAlign::Left => x,
            TextAlign::Center => x - w / 2.0,
            TextAlign::Right => x - w,
        };
        let layout = TextLayout::new(text, fmt, m.width + 4.0, m.height + 4.0);
        self.canvas.draw_text_layout(&layout, Point::new(ox as f32, y as f32), &Brush::Solid(color(c)));
    }
    fn measure_text(&mut self, text: &str, font: &Font) -> f64 {
        f64::from(self.canvas.measure_text(text, &format(font)).width)
    }
}
