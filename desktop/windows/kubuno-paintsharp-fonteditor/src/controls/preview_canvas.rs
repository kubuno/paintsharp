//! `PreviewCanvas` - the text preview (the web's `PreviewPanel`): a sample string set with the current glyphs,
//! kerning included, at a chosen size.

use kubuno_desktop::ui::{Canvas, Rect as UiRect, Size};
use kubuno_desktop::views::component::{Control, ControlCore, PaintEventCx};
use kubuno_paintsharp_fonteditor_core::render::{layout_text, render_lines, Palette, Path, Surface, TextMetrics};

use crate::platform::canvas_surface::CanvasSurface;
use crate::shared;

/// The preview canvas (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("FontEditor")]
#[toolbox(icon = "type")]
pub struct PreviewCanvas {
    base: ControlCore,
    bounds: UiRect,
    text: String,
    size: f64,
}

impl Default for PreviewCanvas {
    fn default() -> Self {
        Self { base: ControlCore::default(), bounds: UiRect::new(0.0, 0.0, 300.0, 200.0), text: String::new(), size: 48.0 }
    }
}

impl PreviewCanvas {
    /// Shows `text` at `size` pixels.
    pub fn show(&mut self, text: &str, size: f64) {
        self.text = text.to_string();
        self.size = size.clamp(8.0, 400.0);
        self.refresh();
    }

    /// Repaints after the font changed.
    pub fn refresh(&mut self) {
        self.invalidate();
        kubuno_desktop::controls::host::request_repaint_after(0);
    }
}

impl Control for PreviewCanvas {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 300.0, height: 200.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        let (w, h) = (f64::from((self.bounds.right - self.bounds.left).max(1.0)), f64::from((self.bounds.bottom - self.bounds.top).max(1.0)));
        let pal = Palette::dark();
        let mut surface = CanvasSurface::begin(e.canvas(), self.bounds);
        let mut bg = Path::new();
        bg.rect(0.0, 0.0, w, h);
        surface.fill_path(&bg, pal.background, false);
        shared::with(|s| {
            let font = s.font();
            let m = TextMetrics::new(font, self.size);
            let lines = layout_text(&m, &self.text, w - 24.0);
            render_lines(&mut surface, &m, &lines, (12.0, 12.0), (self.size * 1.25, self.size), &pal);
        });
        surface.end();
        e.raise(self, "OnPaint");
    }
}
