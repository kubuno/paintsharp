//! `ApexCanvas` - the infinite canvas of the editor: the artboards and the objects painted by the engine's
//! renderer (`kubuno_paintsharp_apex_core::render`) over the Canvas v2 surface of `crate::platform`, with the
//! tools, the pan and zoom, and the web editor's keyboard shortcuts (`useKeyboard.ts`) on top of the engine's
//! `Editor` (gestures, undo, selection).
//!
//! The control owns the open document (the `Editor`); the window opens a document into it, reads what it
//! reports (`StateChanged`: zoom, tool, selection, undo state, unsaved changes) and turns the ribbon's commands
//! into calls on the editor.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect as UiRect, Size};
use kubuno_desktop::views::component::{Component, Control, ControlCore, EventCx, Keys, PaintEventCx};
use kubuno_desktop::views::events::{EmptyEventArgs, Event};
use kubuno_drive_desktop_app_controls::gfx::Color;
use kubuno_paintsharp_apex_core::doc::Doc;
use kubuno_paintsharp_apex_core::editor::{Align, Editor, Reorder, Tool};
use kubuno_paintsharp_apex_core::geom::{Affine, Pt, Rect};
use kubuno_paintsharp_apex_core::gesture::{CursorHint, Mods};
use kubuno_paintsharp_apex_core::overlay::draw_overlay;
use kubuno_paintsharp_apex_core::render::{render_page, Surface};

use crate::platform::canvas_surface::CanvasSurface;

/// What the ribbon, the panels and the status bar show of the canvas.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct ApexStateEventArgs {
    /// Bumped by every change of the document or the selection, so the window refreshes its panels.
    pub revision: u64,
    pub zoom: f32,
    /// The active tool's id (`select`, `node`, `rect`, ...).
    pub tool: String,
    pub selected: usize,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
    pub snapping: bool,
}

/// The id of a tool, as the ribbon and the tools column name it.
pub fn tool_id(t: Tool) -> &'static str {
    match t {
        Tool::Select => "select",
        Tool::Node => "node",
        Tool::Rect => "rect",
        Tool::Ellipse => "ellipse",
        Tool::Line => "line",
        Tool::Polygon => "polygon",
        Tool::Star => "star",
        Tool::Pen => "pen",
        Tool::Text => "text",
        Tool::Hand => "hand",
        Tool::Zoom => "zoom",
    }
}

/// The tool of an id.
pub fn tool_of(id: &str) -> Option<Tool> {
    Some(match id {
        "select" => Tool::Select,
        "node" => Tool::Node,
        "rect" => Tool::Rect,
        "ellipse" => Tool::Ellipse,
        "line" => Tool::Line,
        "polygon" => Tool::Polygon,
        "star" => Tool::Star,
        "pen" => Tool::Pen,
        "text" => Tool::Text,
        "hand" => Tool::Hand,
        "zoom" => Tool::Zoom,
        _ => return None,
    })
}

/// A pan in progress: the last pointer position (window DIPs).
struct PanDrag {
    lx: f32,
    ly: f32,
}

/// The editor canvas (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Apex")]
#[toolbox(icon = "pen-tool")]
#[default_event("StateChanged")]
pub struct ApexCanvas {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub state_changed: Event<ApexStateEventArgs>,
    editor: Editor,
    bounds: UiRect,
    /// The viewport: `screen = world * zoom + (tx, ty)`.
    zoom: f64,
    tx: f64,
    ty: f64,
    revision: u64,
    reported: Option<ApexStateEventArgs>,
    pan: Option<PanDrag>,
    /// The space bar is down: the next drag pans.
    space: bool,
    /// A pointer gesture of the editor is in progress (left button).
    down: bool,
    hint: CursorHint,
    /// The view is fitted once the control has its size.
    fitted: bool,
}

fn seed() -> u64 {
    kubuno_desktop::controls::host::now_ms() as u64 ^ 0x9e37_79b9_7f4a_7c15
}

impl Default for ApexCanvas {
    fn default() -> Self {
        Self {
            base: ControlCore::default(),
            state_changed: Event::default(),
            editor: Editor::new(Doc::blank("artboard-1"), seed()),
            bounds: UiRect::new(0.0, 0.0, 800.0, 600.0),
            zoom: 0.5,
            tx: 40.0,
            ty: 40.0,
            revision: 0,
            reported: None,
            pan: None,
            space: false,
            down: false,
            hint: CursorHint::Default,
            fitted: false,
        }
    }
}

fn mods_of(m: &kubuno_desktop::controls::host::Modifiers) -> Mods {
    Mods { shift: m.shift, alt: m.alt, ctrl: m.ctrl }
}

impl ApexCanvas {
    /// Opens `doc` (a fresh history, the view fitted to its content).
    pub fn open(&mut self, doc: Doc) {
        self.editor = Editor::new(doc, seed());
        self.pan = None;
        self.down = false;
        self.fitted = false;
        self.changed();
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    /// The editor, for the window's commands; call [`ApexCanvas::refresh`] afterwards.
    pub fn editor_mut(&mut self) -> &mut Editor {
        &mut self.editor
    }

    /// Repaints and reports after an edit made through [`ApexCanvas::editor_mut`].
    pub fn refresh(&mut self) {
        self.changed();
    }

    fn changed(&mut self) {
        self.revision += 1;
        self.invalidate();
        kubuno_desktop::controls::host::request_repaint_after(0);
    }

    fn size(&self) -> (f64, f64) {
        (f64::from((self.bounds.right - self.bounds.left).max(1.0)), f64::from((self.bounds.bottom - self.bounds.top).max(1.0)))
    }

    /// A pointer position (local to the control, as the events report it) as a world point.
    fn world(&self, x: f32, y: f32) -> Pt {
        Pt::new((f64::from(x) - self.tx) / self.zoom, (f64::from(y) - self.ty) / self.zoom)
    }

    // -- View ------------------------------------------------------------------------------------------

    pub fn zoom_percent(&self) -> f32 {
        (self.zoom * 100.0) as f32
    }

    /// Zooms by `factor` keeping the screen point `(sx, sy)` (control coordinates) fixed.
    fn zoom_at(&mut self, factor: f64, sx: f64, sy: f64) {
        let nz = (self.zoom * factor).clamp(0.02, 64.0);
        let k = nz / self.zoom;
        self.tx = sx - (sx - self.tx) * k;
        self.ty = sy - (sy - self.ty) * k;
        self.zoom = nz;
        self.changed();
    }

    pub fn zoom_in(&mut self) {
        let (w, h) = self.size();
        self.zoom_at(1.25, w / 2.0, h / 2.0);
    }

    pub fn zoom_out(&mut self) {
        let (w, h) = self.size();
        self.zoom_at(0.8, w / 2.0, h / 2.0);
    }

    pub fn zoom_reset(&mut self) {
        let (w, h) = self.size();
        let k = 1.0 / self.zoom;
        self.zoom_at(k, w / 2.0, h / 2.0);
    }

    pub fn set_zoom_percent(&mut self, percent: f32) {
        let (w, h) = self.size();
        let target = f64::from(percent.max(2.0)) / 100.0;
        if (target - self.zoom).abs() > 1e-4 {
            self.zoom_at(target / self.zoom, w / 2.0, h / 2.0);
        }
    }

    /// Fits the content (artboards and objects) in the control.
    pub fn zoom_fit(&mut self) {
        let (w, h) = self.size();
        let Some(r) = self.editor.content_bounds() else { return };
        self.zoom = ((w - 96.0) / r.w.max(1.0)).min((h - 96.0) / r.h.max(1.0)).clamp(0.02, 8.0);
        self.tx = (w - r.w * self.zoom) / 2.0 - r.x * self.zoom;
        self.ty = (h - r.h * self.zoom) / 2.0 - r.y * self.zoom;
        self.changed();
    }

    // -- Commands (ribbon, keyboard) -------------------------------------------------------------------

    pub fn set_tool(&mut self, tool: Tool) {
        self.editor.set_tool(tool);
        self.changed();
    }

    pub fn undo(&mut self) {
        self.editor.undo();
        self.changed();
    }

    pub fn redo(&mut self) {
        self.editor.redo();
        self.changed();
    }

    pub fn delete(&mut self) {
        if self.editor.tool == Tool::Node && !self.editor.node_sel.is_empty() {
            self.editor.delete_nodes();
        } else {
            self.editor.delete_selection();
        }
        self.changed();
    }

    pub fn copy(&mut self) {
        self.editor.copy_selection();
    }

    pub fn cut(&mut self) {
        self.editor.cut_selection();
        self.changed();
    }

    pub fn paste(&mut self) {
        self.editor.paste(20.0, 20.0);
        self.changed();
    }

    pub fn duplicate(&mut self) {
        self.editor.duplicate_selection(20.0, 20.0);
        self.changed();
    }

    pub fn select_all(&mut self) {
        self.editor.select_all();
        self.changed();
    }

    pub fn group(&mut self) {
        self.editor.group_selection();
        self.changed();
    }

    pub fn ungroup(&mut self) {
        self.editor.ungroup_selection();
        self.changed();
    }

    pub fn reorder(&mut self, how: Reorder) {
        self.editor.reorder(how);
        self.changed();
    }

    pub fn align(&mut self, how: Align) {
        self.editor.align(how);
        self.changed();
    }

    /// Locks (or unlocks) the selection.
    pub fn toggle_lock(&mut self) {
        let ids = self.editor.selection.clone();
        let lock = ids.iter().any(|id| self.editor.get(id).is_some_and(|e| !e.locked));
        for id in ids {
            self.editor.set_locked(&id, lock);
        }
        self.changed();
    }

    /// Hides the selection.
    pub fn hide_selection(&mut self) {
        for id in self.editor.selection.clone() {
            self.editor.set_visible(&id, false);
        }
        self.editor.clear_selection();
        self.changed();
    }

    pub fn set_snapping(&mut self, on: bool) {
        self.editor.snapping = on;
        self.changed();
    }

    /// The bounds of the first artboard (what the exports frame), for the window.
    pub fn artboard(&self) -> Option<Rect> {
        self.editor.artboard_rect()
    }

    fn nudge(&mut self, dx: f64, dy: f64) {
        if self.editor.tool == Tool::Node && !self.editor.node_sel.is_empty() {
            // Arrow keys move the selected anchors in the node tool.
            if let Some(el) = self.editor.node_target().cloned() {
                self.editor.checkpoint();
                let moved = kubuno_paintsharp_apex_core::pathedit::move_anchors(&el, &self.editor.node_sel.clone(), dx, dy);
                if let Some(slot) = self.editor.doc.element_mut(&el.id) {
                    *slot = moved;
                }
            }
        } else {
            self.editor.translate_selection(dx, dy);
        }
        self.changed();
    }

    /// The shortcuts of the web editor; `true` when the key was used. Undo, redo and save are the window's
    /// commands (their shortcuts).
    fn handle_key(&mut self, code: u16, m: &kubuno_desktop::controls::host::Modifiers) -> bool {
        use kubuno_desktop::controls::host::vk;
        const OEM_BACKSLASH: u16 = 0xDC;
        const OEM_CLOSE_BRACKET: u16 = 0xDD;
        const OEM_OPEN_BRACKET: u16 = 0xDB;
        const OEM_PLUS: u16 = 0xBB;
        const OEM_MINUS: u16 = 0xBD;
        const NUM_PLUS: u16 = 0x6B;
        const NUM_MINUS: u16 = 0x6D;
        let (ctrl, shift) = (m.ctrl, m.shift);
        let step = if shift { 10.0 } else { 1.0 };
        match code {
            vk::SPACE => {
                self.space = true;
                return true;
            }
            vk::ESCAPE => {
                if self.editor.pen_state().is_some() {
                    self.editor.pen_cancel();
                } else if self.editor.tool != Tool::Select {
                    self.editor.set_tool(Tool::Select);
                } else {
                    self.editor.clear_selection();
                }
            }
            vk::ENTER => {
                if self.editor.pen_state().is_some() {
                    self.editor.pen_commit(false);
                } else {
                    return false;
                }
            }
            vk::DELETE | vk::BACK => self.delete(),
            vk::LEFT => self.nudge(-step, 0.0),
            vk::RIGHT => self.nudge(step, 0.0),
            vk::UP => self.nudge(0.0, -step),
            vk::DOWN => self.nudge(0.0, step),
            c if ctrl && c == vk::letter('a') => self.select_all(),
            c if ctrl && c == vk::letter('c') => self.copy(),
            c if ctrl && c == vk::letter('x') => self.cut(),
            c if ctrl && c == vk::letter('v') => self.paste(),
            c if ctrl && c == vk::letter('d') => self.duplicate(),
            c if ctrl && c == vk::letter('g') => {
                if shift {
                    self.ungroup();
                } else {
                    self.group();
                }
            }
            OEM_CLOSE_BRACKET if ctrl => self.reorder(if shift { Reorder::Front } else { Reorder::Forward }),
            OEM_OPEN_BRACKET if ctrl => self.reorder(if shift { Reorder::Back } else { Reorder::Backward }),
            c if ctrl && c == vk::digit(2) => self.toggle_lock(),
            c if ctrl && c == vk::digit(3) => self.hide_selection(),
            OEM_PLUS | NUM_PLUS if ctrl => self.zoom_in(),
            OEM_MINUS | NUM_MINUS if ctrl => self.zoom_out(),
            c if ctrl && c == vk::digit(0) => self.zoom_fit(),
            c if ctrl && c == vk::digit(1) => self.zoom_reset(),
            _ if ctrl || m.alt => return false,
            OEM_BACKSLASH => self.set_tool(Tool::Line),
            c if c == vk::letter('v') => self.set_tool(Tool::Select),
            c if c == vk::letter('a') => self.set_tool(Tool::Node),
            c if c == vk::letter('m') || c == vk::letter('r') => self.set_tool(Tool::Rect),
            c if c == vk::letter('l') => self.set_tool(Tool::Ellipse),
            c if c == vk::letter('p') => self.set_tool(Tool::Pen),
            c if c == vk::letter('t') => self.set_tool(Tool::Text),
            c if c == vk::letter('h') => self.set_tool(Tool::Hand),
            c if c == vk::letter('z') => self.set_tool(Tool::Zoom),
            _ => return false,
        }
        true
    }

    fn state_args(&self) -> ApexStateEventArgs {
        ApexStateEventArgs {
            revision: self.revision,
            zoom: self.zoom_percent(),
            tool: tool_id(self.editor.tool).to_string(),
            selected: self.editor.selection.len(),
            can_undo: self.editor.can_undo(),
            can_redo: self.editor.can_redo(),
            dirty: self.editor.is_dirty(),
            snapping: self.editor.snapping,
        }
    }
}

impl Control for ApexCanvas {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 800.0, height: 600.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        let (w, _) = self.size();
        if !self.fitted && w > 120.0 {
            self.fitted = true;
            self.zoom_fit();
        }
        let c = e.canvas();
        c.push_clip(&self.bounds);
        let t = c.theme();
        // The pasteboard around the artboards.
        let back: Color = t.surface_2;
        c.fill_rounded(&self.bounds, 0.0, &back);
        c.push_transform(&kubuno_drive_desktop_app_controls::gfx::Affine::translate((f64::from(self.bounds.left), f64::from(self.bounds.top))));
        let mut s = CanvasSurface::new(c);
        s.push_transform(&Affine { a: self.zoom, b: 0.0, c: 0.0, d: self.zoom, e: self.tx, f: self.ty });
        render_page(&mut s, &self.editor.doc, self.zoom, false);
        draw_overlay(&mut s, &self.editor, self.zoom);
        s.pop_transform();
        c.pop_transform();
        c.pop_clip();
        if !self.design_mode() {
            let args = self.state_args();
            if self.reported.as_ref() != Some(&args) {
                self.reported = Some(args.clone());
                self.raise_state_changed(args);
                kubuno_desktop::controls::host::request_repaint_after(0);
            }
        }
        e.raise(self, "OnPaint");
    }

    fn on_mouse_wheel(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = *e.args();
        let (lx, ly) = (f64::from(a.x), f64::from(a.y));
        if a.mods.ctrl || !a.mods.shift {
            self.zoom_at(1.1f64.powf(f64::from(a.delta)), lx, ly);
        } else {
            self.tx += f64::from(a.delta) * 60.0;
            self.changed();
        }
        e.raise(&*self, "OnMouseWheel");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.focus();
        let a = *e.args();
        let p = self.world(a.x, a.y);
        match a.button {
            MouseButton::Middle => self.pan = Some(PanDrag { lx: a.x, ly: a.y }),
            MouseButton::Left if self.space || self.editor.tool == Tool::Hand => self.pan = Some(PanDrag { lx: a.x, ly: a.y }),
            MouseButton::Left if self.editor.tool == Tool::Zoom => {
                let (lx, ly) = (f64::from(a.x), f64::from(a.y));
                self.zoom_at(if a.mods.alt { 0.5 } else { 2.0 }, lx, ly);
            }
            MouseButton::Left => {
                self.editor.pointer_down(p, self.zoom, mods_of(&a.mods), u32::from(a.clicks));
                self.down = true;
                self.changed();
            }
            _ => {}
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = *e.args();
        if let Some(pan) = self.pan.as_mut() {
            if matches!(a.button, MouseButton::Left | MouseButton::Middle) {
                self.tx += f64::from(a.x - pan.lx);
                self.ty += f64::from(a.y - pan.ly);
                pan.lx = a.x;
                pan.ly = a.y;
                self.changed();
            } else {
                self.pan = None;
            }
        } else {
            let p = self.world(a.x, a.y);
            if self.down && a.button == MouseButton::Left {
                self.editor.pointer_move(p, self.zoom, mods_of(&a.mods));
                self.changed();
            } else {
                if self.down {
                    // The button was released outside the control.
                    self.editor.pointer_up(p, self.zoom, mods_of(&a.mods));
                    self.down = false;
                    self.changed();
                }
                let hint = self.editor.pointer_hover(p, self.zoom);
                if hint != self.hint {
                    self.hint = hint;
                }
                // The pen's rubber band follows the pointer.
                if self.editor.pen_state().is_some() {
                    self.changed();
                }
            }
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = *e.args();
        if self.pan.take().is_none() && self.down {
            let p = self.world(a.x, a.y);
            self.editor.pointer_up(p, self.zoom, mods_of(&a.mods));
            self.down = false;
            self.changed();
        }
        e.raise(&*self, "OnMouseUp");
    }

    fn cursor_at(&self, _x: f32, _y: f32) -> Option<kubuno_desktop::controls::host::Cursor> {
        use kubuno_desktop::controls::host::Cursor as C;
        if self.pan.is_some() || self.space || self.editor.tool == Tool::Hand {
            return Some(C::Hand);
        }
        Some(match self.hint {
            CursorHint::Default => C::Arrow,
            CursorHint::Move => C::Move,
            CursorHint::Crosshair => C::Crosshair,
            CursorHint::ResizeNs => C::ResizeNS,
            CursorHint::ResizeEw => C::ResizeEW,
            CursorHint::ResizeNwse => C::ResizeNWSE,
            CursorHint::ResizeNesw => C::ResizeNESW,
            CursorHint::Rotate => C::Hand,
            CursorHint::Text => C::IBeam,
            CursorHint::Hand => C::Hand,
            CursorHint::Node => C::Arrow,
        })
    }

    fn is_input_key(&self, key: Keys) -> bool {
        use kubuno_desktop::controls::host::vk;
        let k = key.key.0;
        [vk::DELETE, vk::BACK, vk::ESCAPE, vk::ENTER, vk::LEFT, vk::RIGHT, vk::UP, vk::DOWN, vk::SPACE, 0xDB, 0xDC, 0xDD, 0xBB, 0xBD].contains(&k)
            || (0x41..=0x5A).contains(&k)
            || (0x30..=0x39).contains(&k)
    }

    fn on_key_down(&mut self, e: &mut EventCx<'_, KeyEventArgs>) {
        use kubuno_desktop::controls::host::vk;
        let (code, m) = (e.args().key.0, e.args().mods);
        // Undo, redo and save are the window's commands.
        let window_command = m.ctrl && (code == vk::letter('z') || code == vk::letter('y') || code == vk::letter('s'));
        if !window_command && self.handle_key(code, &m) {
            e.args_mut().suppress();
            self.changed();
        }
        e.raise(&*self, "OnKeyDown");
    }

    fn on_key_up(&mut self, e: &mut EventCx<'_, KeyEventArgs>) {
        if e.args().key.0 == kubuno_desktop::controls::host::vk::SPACE {
            self.space = false;
        }
        e.raise(&*self, "OnKeyUp");
    }

    fn on_lost_focus(&mut self, e: &mut EventCx<'_, EmptyEventArgs>) {
        self.space = false;
        e.raise(&*self, "OnLostFocus");
    }
}
