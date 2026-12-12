//! `MonitorCanvas` - the program monitor (the web's preview canvas): the frame at the playhead, composed by the
//! engine's renderer (`kubuno_paintsharp_motion_core::render`) over the framework's canvas. Title clips and fades
//! are drawn for real; a video clip shows its poster frame (nothing here decodes video).

use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::EmptyEventArgs;
use kubuno_paintsharp_motion_core::render::{fit_rect, render_frame, Labels, Rect as FrameRect, Rgba};
use kubuno_paintsharp_motion_core::time::frame_to_time;

use crate::platform::canvas_surface::{color, CanvasSurface};
use crate::shared::Shared;
use crate::Resources;

/// The program monitor (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Motion")]
#[toolbox(icon = "monitor")]
pub struct MonitorCanvas {
    base: ControlCore,
    editor: Option<Shared>,
}

#[allow(clippy::derivable_impls)]
impl Default for MonitorCanvas {
    fn default() -> Self {
        Self { base: ControlCore::default(), editor: None }
    }
}

impl MonitorCanvas {
    pub fn attach(&mut self, editor: Shared) {
        self.editor = Some(editor);
        self.invalidate();
    }

    /// Repaints after the session changed.
    pub fn refresh(&mut self) {
        self.invalidate();
    }
}

impl Control for MonitorCanvas {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 640.0, height: 360.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        let c: &dyn Canvas = e.graphics;
        let b: Rect = e.clip_rectangle;
        let (w, h) = (f64::from(b.right - b.left), f64::from(b.bottom - b.top));
        c.fill_rounded(&b, 0.0, &color(Rgba::new(0x07, 0x08, 0x0a, 1.0)));
        if let Some(shared) = self.editor.clone() {
            let ed = shared.borrow();
            let comp = (f64::from(ed.composition.width.max(1)), f64::from(ed.composition.height.max(1)));
            let r = fit_rect(0.0, 0.0, w, h, comp.0, comp.1, 12.0);
            let labels = Labels { no_preview: Resources::monitor_no_preview(), empty_text: Resources::clip_text_default() };
            let mut surface = CanvasSurface::new(c, b.left, b.top);
            render_frame(&mut surface, FrameRect { x: r.x, y: r.y, w: r.w, h: r.h }, comp, &ed.timeline, &ed.media, ed.frame(), &labels);
            drop(surface);
            // The frame's border and the timecode under it.
            c.stroke_rounded_w(&Rect::new(b.left + r.x as f32, b.top + r.y as f32, b.left + (r.x + r.w) as f32, b.top + (r.y + r.h) as f32), 0.0, &color(Rgba::new(0x2a, 0x2f, 0x3a, 1.0)), 1.0);
            let tc = format!("{} / {}", frame_to_time(ed.frame(), ed.fps()), frame_to_time(ed.duration_frames(), ed.fps()));
            let band = Rect::new(b.left + r.x as f32, b.top + (r.y + r.h) as f32 + 2.0, b.left + (r.x + r.w) as f32, b.top + (r.y + r.h) as f32 + 20.0);
            if band.bottom <= b.bottom {
                c.text(&tc, &band, &c.formats().caption, &color(Rgba::new(0x9c, 0xa3, 0xaf, 1.0)), true);
            }
        }
        e.raise(self, "OnPaint");
    }

    fn on_mouse_leave(&mut self, e: &mut EventCx<'_, EmptyEventArgs>) {
        e.raise(&*self, "OnMouseLeave");
    }
}
