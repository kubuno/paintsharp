//! `SignaturePad` - the drawing area of the signature dialog (the web's `PdfSignatureDialog`): the user draws one or
//! several strokes with the mouse; they are returned as the SVG path the document stores
//! ([`kubuno_paintsharp_pdfwriter_core::annotation::strokes_to_svg_path`]).

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::graphics::{Color, DashStyle, LineCap, LineJoin, Pen, PointF};
use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_paintsharp_pdfwriter_core::annotation::strokes_to_svg_path;

use crate::Resources;

/// The pad (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("PdfWriter")]
#[toolbox(icon = "pen-line")]
#[default_event("StrokesChanged")]
pub struct SignaturePad {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub strokes_changed: Event<kubuno_desktop::views::events::EmptyEventArgs>,
    strokes: Vec<Vec<(f64, f64)>>,
    drawing: bool,
    bounds: Rect,
    /// The colour of the ink (`#rrggbb`).
    ink: String,
}

impl Default for SignaturePad {
    fn default() -> Self {
        Self { base: ControlCore::default(), strokes_changed: Event::default(), strokes: Vec::new(), drawing: false, bounds: Rect::new(0.0, 0.0, 400.0, 160.0), ink: "#000000".into() }
    }
}

impl SignaturePad {
    /// Whether anything is drawn.
    pub fn has_ink(&self) -> bool {
        self.strokes.iter().any(|s| s.len() > 1)
    }

    /// The drawing as an SVG path, `None` when empty.
    pub fn path(&self) -> Option<String> {
        let strokes: Vec<Vec<(f64, f64)>> = self.strokes.iter().filter(|s| s.len() > 1).cloned().collect();
        (!strokes.is_empty()).then(|| strokes_to_svg_path(&strokes))
    }

    pub fn clear(&mut self) {
        self.strokes.clear();
        self.invalidate();
        self.raise_strokes_changed(Default::default());
    }

    pub fn set_ink(&mut self, color: &str) {
        self.ink = color.to_string();
        self.invalidate();
    }

    pub fn ink(&self) -> &str {
        &self.ink
    }

    fn color(&self) -> Color {
        Color::from_hex(&self.ink).unwrap_or(Color::BLACK)
    }
}

impl Control for SignaturePad {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 400.0, height: 160.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        let b = self.bounds;
        let g = e.graphics();
        g.fill_rectangle(Color::WHITE, b);
        g.draw_rectangle(&Pen::new(Color::argb(90, 0, 0, 0), 1.0), b);
        // The signing line.
        let y = b.top + (b.bottom - b.top) * 0.72;
        g.draw_line(&Pen::new(Color::argb(70, 0, 0, 0), 1.0).with_dash(DashStyle::Dash), PointF::new(b.left + 14.0, y), PointF::new(b.right - 14.0, y));
        let pen = Pen::new(self.color(), 2.5).with_caps(LineCap::Round).with_join(LineJoin::Round);
        for s in &self.strokes {
            let pts: Vec<PointF> = s.iter().map(|p| PointF::new(b.left + p.0 as f32, b.top + p.1 as f32)).collect();
            if pts.len() > 1 {
                g.draw_lines(&pen, &pts);
            } else if let Some(p) = pts.first() {
                g.draw_line(&pen, *p, PointF::new(p.x + 0.1, p.y));
            }
        }
        if self.strokes.is_empty() {
            let hint = Resources::sign_hint();
            g.draw_string_at(
                hint,
                &kubuno_desktop::ui::graphics::Font::with_dip("Segoe UI", 12.0, kubuno_desktop::ui::graphics::FontStyle::REGULAR),
                Color::argb(110, 0, 0, 0),
                PointF::new(b.left + 16.0, b.top + 12.0),
            );
        }
        e.raise(self, "OnPaint");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if e.args().button == MouseButton::Left {
            self.drawing = true;
            self.strokes.push(vec![(e.args().x as f64, e.args().y as f64)]);
            self.invalidate();
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if self.drawing {
            let p = (e.args().x as f64, e.args().y as f64);
            if let Some(s) = self.strokes.last_mut() {
                if s.last().is_none_or(|l| (l.0 - p.0).abs() + (l.1 - p.1).abs() > 1.0) {
                    s.push(p);
                    self.invalidate();
                }
            }
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if std::mem::take(&mut self.drawing) {
            self.raise_strokes_changed(Default::default());
        }
        e.raise(&*self, "OnMouseUp");
    }

    fn cursor_at(&self, _x: f32, _y: f32) -> Option<kubuno_desktop::controls::host::Cursor> {
        Some(kubuno_desktop::controls::host::Cursor::Crosshair)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_become_an_svg_path_and_clear_empties_the_pad() {
        let mut p = SignaturePad::default();
        assert!(!p.has_ink() && p.path().is_none());
        p.strokes.push(vec![(1.0, 2.0), (3.0, 4.0), (5.0, 6.0)]);
        p.strokes.push(vec![(9.0, 9.0)]);
        assert!(p.has_ink());
        let d = p.path().unwrap_or_default();
        assert!(d.starts_with('M') && d.contains('L'), "{d}");
        p.strokes.clear();
        assert!(p.path().is_none());
    }
}
