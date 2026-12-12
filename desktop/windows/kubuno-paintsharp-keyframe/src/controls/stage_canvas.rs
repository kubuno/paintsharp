//! `StageCanvas` - the animation's stage: the composition drawn at the playhead with the core's renderer
//! (`kubuno_paintsharp_keyframe_core::render`) over the framework's `Graphics`, with the direct editing of the
//! web editor's stage (`KeyframeEditorPage.tsx`): select, move, scale with the 8 handles, rotate with the
//! handle above the box, create a rectangle / ellipse / text where you click, zoom (Ctrl + wheel) and pan
//! (wheel, middle button).
//!
//! The control reads and edits the shared session (`crate::state`) and tells the window with
//! [`ChangedEventArgs`] after every change.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::graphics::Graphics;
use kubuno_desktop::ui::{Canvas, Rect as UiRect, Size};
use kubuno_desktop::views::component::{Component, Control, ControlCore, EventCx, Keys, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_paintsharp_keyframe_core::color::Rgba;
use kubuno_paintsharp_keyframe_core::editor::{MoveStart, NewLayer, ResizeStart, RotateStart};
use kubuno_paintsharp_keyframe_core::render::{self, RenderOptions, Surface};
use kubuno_paintsharp_keyframe_core::scene::{hit_handle, pick, ROTATE_HANDLE};

use super::draw::GraphicsSurface;
use super::ChangedEventArgs;
use crate::state;
use crate::Resources;

/// The zoom limits.
const MIN_ZOOM: f64 = 0.1;
const MAX_ZOOM: f64 = 8.0;

/// A gesture in progress.
enum Drag {
    None,
    /// Panning (middle button or the hand): the last pointer position.
    Pan { lx: f32, ly: f32 },
    Move { start: MoveStart, from: (f64, f64) },
    Resize(ResizeStart),
    Rotate(RotateStart),
}

/// The stage (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Keyframe")]
#[toolbox(icon = "clapperboard")]
#[default_event("Changed")]
pub struct StageCanvas {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub changed: Event<ChangedEventArgs>,
    bounds: UiRect,
    /// Pixels per composition pixel.
    zoom: f64,
    /// The composition centre's offset from the control centre.
    pan: (f64, f64),
    /// The first paint fits the composition into the control.
    fit_pending: bool,
    tool: String,
    onion: bool,
    drag: Drag,
    /// The zoom last reported to the window.
    reported_zoom: f64,
}

impl Default for StageCanvas {
    fn default() -> Self {
        Self {
            base: ControlCore::default(),
            changed: Event::default(),
            bounds: UiRect::new(0.0, 0.0, 800.0, 500.0),
            zoom: 1.0,
            pan: (0.0, 0.0),
            fit_pending: true,
            tool: "select".into(),
            onion: false,
            drag: Drag::None,
            reported_zoom: 0.0,
        }
    }
}

impl StageCanvas {
    // -- Commands (ribbon) ---------------------------------------------------------

    pub fn set_tool(&mut self, tool: &str) {
        self.tool = tool.to_string();
        self.redraw();
    }

    pub fn set_onion(&mut self, on: bool) {
        self.onion = on;
        self.redraw();
    }

    pub fn zoom_percent(&self) -> f32 {
        (self.zoom * 100.0) as f32
    }

    pub fn zoom_in(&mut self) {
        self.zoom_around(1.2, None);
    }

    pub fn zoom_out(&mut self) {
        self.zoom_around(1.0 / 1.2, None);
    }

    pub fn zoom_reset(&mut self) {
        self.zoom = 1.0;
        self.pan = (0.0, 0.0);
        self.redraw();
    }

    pub fn zoom_fit(&mut self) {
        self.fit();
        self.redraw();
    }

    pub fn set_zoom_percent(&mut self, percent: f32) {
        self.zoom = (f64::from(percent) / 100.0).clamp(MIN_ZOOM, MAX_ZOOM);
        self.redraw();
    }

    /// Repaints after the window changed the document.
    pub fn refresh(&mut self) {
        self.redraw();
    }

    /// Forgets the view (a new document was opened).
    pub fn reset_view(&mut self) {
        self.fit_pending = true;
        self.drag = Drag::None;
        self.redraw();
    }

    // -- View ---------------------------------------------------------------------

    fn redraw(&mut self) {
        self.invalidate();
        kubuno_desktop::controls::host::request_repaint_after(0);
    }

    fn size(&self) -> (f64, f64) {
        (f64::from((self.bounds.right - self.bounds.left).max(1.0)), f64::from((self.bounds.bottom - self.bounds.top).max(1.0)))
    }

    fn comp_size(&self) -> (f64, f64) {
        state::with(|e| (f64::from(e.doc.summary.composition.width), f64::from(e.doc.summary.composition.height))).unwrap_or((720.0, 480.0))
    }

    /// Fits the composition in the control (never above 100 % for the first view, as the web does).
    fn fit(&mut self) {
        let (w, h) = self.size();
        let (cw, ch) = self.comp_size();
        self.zoom = ((w - 48.0) / cw).min((h - 48.0) / ch).clamp(MIN_ZOOM, 1.0);
        self.pan = (0.0, 0.0);
    }

    /// The screen position of the composition's top-left corner.
    fn origin(&self) -> (f64, f64) {
        let (w, h) = self.size();
        let (cw, ch) = self.comp_size();
        (f64::from(self.bounds.left) + w / 2.0 + self.pan.0 - cw * self.zoom / 2.0, f64::from(self.bounds.top) + h / 2.0 + self.pan.1 - ch * self.zoom / 2.0)
    }

    fn to_world(&self, x: f32, y: f32) -> (f64, f64) {
        let (ox, oy) = self.origin();
        ((f64::from(x) - ox) / self.zoom, (f64::from(y) - oy) / self.zoom)
    }

    /// Zooms by `factor` keeping the point under `at` (or the centre) still.
    fn zoom_around(&mut self, factor: f64, at: Option<(f32, f32)>) {
        let nz = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let k = nz / self.zoom;
        let (w, h) = self.size();
        let (cx, cy) = at.map_or((0.0, 0.0), |(x, y)| (f64::from(x - self.bounds.left) - w / 2.0, f64::from(y - self.bounds.top) - h / 2.0));
        self.pan = (k * self.pan.0 + (1.0 - k) * cx, k * self.pan.1 + (1.0 - k) * cy);
        self.zoom = nz;
        self.redraw();
    }

    fn notify(&mut self, command: &str) {
        self.raise_changed(ChangedEventArgs { command: command.to_string() });
    }

    // -- Painting -----------------------------------------------------------------

    fn paint_stage(&self, c: &dyn Canvas) {
        let g = Graphics::new(c);
        let b = self.bounds;
        c.push_clip(&b);
        // The work area.
        g.fill_rectangle(kubuno_desktop::ui::graphics::Color::rgb(0x2b, 0x2b, 0x30), b);
        let drawn = state::with(|e| {
            let comp = &e.doc.summary.composition;
            let (cw, ch) = (f64::from(comp.width), f64::from(comp.height));
            let (ox, oy) = self.origin();
            let onion = if self.onion { vec![e.frame - 2.0, e.frame - 1.0, e.frame + 1.0, e.frame + 2.0] } else { Vec::new() };
            // The composition, clipped to its rectangle.
            let comp_rect = UiRect::new(ox as f32, oy as f32, (ox + cw * self.zoom) as f32, (oy + ch * self.zoom) as f32);
            c.push_clip(&comp_rect);
            g.translate_transform(ox as f32, oy as f32);
            g.scale_transform(self.zoom as f32, self.zoom as f32);
            {
                let mut s = GraphicsSurface::new(&g);
                let opts = RenderOptions { onion_frames: onion, background: Some((cw, ch, comp.background.clone())), ..Default::default() };
                render::render(&mut s, e.anim(), e.frame, &opts);
            }
            c.pop_clip();
            // The selection overlay is not clipped: its handles may sit outside the composition.
            let mut s = GraphicsSurface::new(&g);
            if let Some(layer) = e.selected_layer().filter(|l| l.active_at(e.frame)) {
                render::draw_selection(&mut s, layer, e.frame, self.zoom);
            }
            // The composition's outline.
            s.stroke_rect(0.0, 0.0, cw, ch, 0.0, Rgba::rgb(0x55, 0x58, 0x66), 1.0 / self.zoom);
        });
        if drawn.is_none() {
            c.text(Resources::stage_empty(), &b, &c.formats().body, &c.theme().text_tertiary, true);
        }
        c.pop_clip();
    }
}

impl Control for StageCanvas {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 800.0, height: 500.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        if self.fit_pending && state::is_open() {
            self.fit_pending = false;
            self.fit();
        }
        let c: &dyn Canvas = e.graphics;
        self.paint_stage(c);
        if !self.design_mode() && (self.zoom - self.reported_zoom).abs() > 1e-9 {
            self.reported_zoom = self.zoom;
            self.notify("zoom");
        }
        e.raise(self, "OnPaint");
    }

    fn on_mouse_wheel(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = *e.args();
        if a.mods.ctrl {
            self.zoom_around(1.1f64.powf(f64::from(a.delta)), Some((a.x, a.y)));
        } else if a.mods.shift {
            self.pan.0 += f64::from(a.delta) * 40.0;
            self.redraw();
        } else {
            self.pan.1 += f64::from(a.delta) * 40.0;
            self.redraw();
        }
        e.raise(&*self, "OnMouseWheel");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.focus();
        let a = *e.args();
        if a.button == MouseButton::Middle || self.tool == "hand" {
            self.drag = Drag::Pan { lx: a.x, ly: a.y };
            e.raise(&*self, "OnMouseDown");
            return;
        }
        if a.button != MouseButton::Left || !state::is_open() {
            e.raise(&*self, "OnMouseDown");
            return;
        }
        let (wx, wy) = self.to_world(a.x, a.y);
        let zoom = self.zoom;
        match self.tool.as_str() {
            "rectangle" | "ellipse" | "text" => {
                let (kind, name, text) = match self.tool.as_str() {
                    "rectangle" => (NewLayer::Rectangle, Resources::layer_rectangle(), String::new()),
                    "ellipse" => (NewLayer::Ellipse, Resources::layer_ellipse(), String::new()),
                    _ => (NewLayer::Text, Resources::layer_text(), Resources::default_text().to_string()),
                };
                state::with_mut(|ed| ed.add_layer(kind, wx, wy, &text, name));
                self.tool = "select".into();
                self.notify("tool:select");
                self.notify("");
                self.redraw();
            }
            _ => {
                let started = state::with_mut(|ed| {
                    let frame = ed.frame;
                    // A handle of the selected layer first.
                    if let Some(l) = ed.selected_layer().filter(|l| l.active_at(frame) && !l.locked) {
                        if let Some(h) = hit_handle(l, frame, wx, wy, 8.0 / zoom, zoom) {
                            let id = l.id.clone();
                            ed.begin_gesture();
                            if h == ROTATE_HANDLE {
                                return ed.begin_rotate(&id, wx, wy).map(Drag::Rotate);
                            }
                            return ed.begin_resize(&id, h).map(Drag::Resize);
                        }
                    }
                    let hit = pick(ed.layers(), frame, wx, wy).map(|l| l.id.clone());
                    match hit {
                        Some(id) => {
                            if ed.selected.as_deref() != Some(id.as_str()) {
                                ed.select_layer(Some(&id));
                            }
                            ed.begin_gesture();
                            ed.begin_move(&id).map(|start| Drag::Move { start, from: (wx, wy) })
                        }
                        None => {
                            ed.select_layer(None);
                            None
                        }
                    }
                });
                self.drag = started.flatten().unwrap_or(Drag::None);
                self.notify("");
                self.redraw();
            }
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = *e.args();
        let (wx, wy) = self.to_world(a.x, a.y);
        let shift = a.mods.shift;
        let mut changed = false;
        match &mut self.drag {
            Drag::None => {}
            Drag::Pan { lx, ly } => {
                self.pan.0 += f64::from(a.x - *lx);
                self.pan.1 += f64::from(a.y - *ly);
                *lx = a.x;
                *ly = a.y;
                self.redraw();
            }
            Drag::Move { start, from } => {
                let (start, from) = (start.clone(), *from);
                state::with_mut(|ed| ed.drag_move(&start, wx - from.0, wy - from.1));
                changed = true;
            }
            Drag::Resize(rs) => {
                let rs = rs.clone();
                state::with_mut(|ed| ed.drag_resize(&rs, wx, wy, shift));
                changed = true;
            }
            Drag::Rotate(rs) => {
                let rs = rs.clone();
                state::with_mut(|ed| ed.drag_rotate(&rs, wx, wy, shift));
                changed = true;
            }
        }
        if changed {
            self.notify("");
            self.redraw();
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let was = std::mem::replace(&mut self.drag, Drag::None);
        if !matches!(was, Drag::None | Drag::Pan { .. }) {
            state::with_mut(|ed| ed.end_gesture());
            self.notify("");
            self.redraw();
        }
        e.raise(&*self, "OnMouseUp");
    }

    fn cursor_at(&self, x: f32, y: f32) -> Option<kubuno_desktop::controls::host::Cursor> {
        use kubuno_desktop::controls::host::Cursor as C;
        match self.tool.as_str() {
            "hand" => return Some(C::Hand),
            "rectangle" | "ellipse" | "text" => return Some(C::Crosshair),
            _ => {}
        }
        let (wx, wy) = self.to_world(x, y);
        let zoom = self.zoom;
        state::with(|ed| {
            let l = ed.selected_layer().filter(|l| l.active_at(ed.frame) && !l.locked)?;
            match hit_handle(l, ed.frame, wx, wy, 8.0 / zoom, zoom)? {
                ROTATE_HANDLE => Some(C::Hand),
                0 | 4 => Some(C::ResizeNWSE),
                2 | 6 => Some(C::ResizeNESW),
                1 | 5 => Some(C::ResizeNS),
                _ => Some(C::ResizeEW),
            }
        })
        .flatten()
        .or(Some(C::Arrow))
    }

    fn is_input_key(&self, key: Keys) -> bool {
        use kubuno_desktop::controls::host::vk;
        [vk::LEFT, vk::RIGHT, vk::HOME, vk::END, vk::SPACE].contains(&key.key.0)
    }

    fn on_key_down(&mut self, e: &mut EventCx<'_, KeyEventArgs>) {
        let (key, mods) = (e.args().key.0, e.args().mods);
        if let Some(c) = super::key_command(key, mods.ctrl || mods.alt) {
            self.notify(c);
            e.args_mut().handled = true;
        }
        e.raise(&*self, "OnKeyDown");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_keyframe_core::file::new_document;
    use kubuno_paintsharp_keyframe_core::Editor;

    #[test]
    fn the_view_maps_screen_and_world() {
        state::install(Editor::new(new_document("T", 1), 1));
        let mut s = StageCanvas { bounds: UiRect::new(0.0, 0.0, 1000.0, 600.0), ..StageCanvas::default() };
        s.fit();
        // The composition is centred: its centre maps to the control's centre.
        let (cw, ch) = s.comp_size();
        let (ox, oy) = s.origin();
        assert!((ox + cw * s.zoom / 2.0 - 500.0).abs() < 1e-6);
        assert!((oy + ch * s.zoom / 2.0 - 300.0).abs() < 1e-6);
        let (wx, wy) = s.to_world(500.0, 300.0);
        assert!((wx - cw / 2.0).abs() < 1e-6 && (wy - ch / 2.0).abs() < 1e-6);
        // Zooming at the pointer keeps the world point under it.
        let before = s.to_world(200.0, 100.0);
        s.zoom_around(2.0, Some((200.0, 100.0)));
        let after = s.to_world(200.0, 100.0);
        assert!((before.0 - after.0).abs() < 1e-6 && (before.1 - after.1).abs() < 1e-6);
    }
}
