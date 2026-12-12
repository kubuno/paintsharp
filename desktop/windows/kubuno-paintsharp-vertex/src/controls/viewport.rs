//! `SceneViewport` - the 3D view of the scene being edited: the web editor's `<Canvas>` (`VertexEditorPage.tsx`),
//! drawn by the portable software renderer of `kubuno-paintsharp-vertex-core` into an RGBA frame that is blitted
//! through the framework's Canvas (`draw_image`), and driven by the core's engine ([`Editor`]: operations, undo,
//! selection) and orbit camera.
//!
//! Mouse (like the web's `OrbitControls`): left drag orbits, right drag pans, middle drag and the wheel zoom;
//! a click selects the object under the pointer (Shift or Ctrl adds to the selection) and an empty click clears
//! it; with a transform tool on, the active object's gizmo handles drag along their axis (Ctrl snaps).
//! Keys (the web editor's): G / R / S the move / rotate / scale tool, X or Delete delete, Shift+D duplicate,
//! F focus, Z wireframe, H hide, Alt+H show all, the numpad 1 / 3 / 7 / 5 front / right / top / iso views.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect as UiRect, Size};
use kubuno_desktop::views::component::{Component, Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_desktop_gfx::Image as GfxImage;
use kubuno_paintsharp_vertex_core::render::{draw_corner_axes, pick_gizmo, Axis, GizmoMode, GizmoView, RenderOptions};
use kubuno_paintsharp_vertex_core::{Camera, Editor, Frame, GizmoDrag, Prim, Renderer, Scene, SceneObject, Vec3, ViewPreset};

use crate::Resources;

/// The distance the default view looks from; `100 %` zoom.
const REFERENCE_DISTANCE: f64 = 7.28;

/// The active tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Select only: no gizmo.
    Select,
    #[default]
    Move,
    Rotate,
    Scale,
}

impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Tool::Select => "select",
            Tool::Move => "move",
            Tool::Rotate => "rotate",
            Tool::Scale => "scale",
        }
    }

    fn gizmo(self) -> Option<GizmoMode> {
        match self {
            Tool::Select => None,
            Tool::Move => Some(GizmoMode::Translate),
            Tool::Rotate => Some(GizmoMode::Rotate),
            Tool::Scale => Some(GizmoMode::Scale),
        }
    }
}

/// What the window shows of the view: counts, the history and selection state, the tool, the zoom.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct ViewportState {
    pub objects: usize,
    pub vertices: usize,
    pub faces: usize,
    pub selected: usize,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
    pub tool: String,
    pub zoom: f32,
    pub grid: bool,
    pub wireframe: bool,
    pub snap: bool,
    /// Bumped by every change of the objects: the panels refresh when it moves.
    pub revision: u64,
    pub active: String,
}

/// A gesture in progress.
enum Drag {
    None,
    /// The left button is down on the scene: a click selects, a drag orbits (or pans with Shift).
    Press { start: (f32, f32), last: (f32, f32), moved: bool, additive: bool, pan: bool },
    Pan { last: (f32, f32) },
    Dolly { last: (f32, f32) },
    Gizmo(Box<GizmoDrag>),
}

/// The 3D view (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Vertex")]
#[toolbox(icon = "box")]
#[default_event("StateChanged")]
pub struct SceneViewport {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub state_changed: Event<ViewportState>,
    editor: Editor,
    camera: Camera,
    renderer: Renderer,
    frame: Frame,
    /// The last painted frame, reused until something changes.
    image: Option<GfxImage>,
    stale: bool,
    tool: Tool,
    opts: RenderOptions,
    snap: bool,
    bounds: UiRect,
    /// Pixels per DIP of the rendered frame.
    px_scale: f32,
    drag: Drag,
    hover: Option<Axis>,
    reported: Option<ViewportState>,
    /// Labels of the corner axes the last frame drew, for the text pass.
    corner: Vec<(f32, f32, Axis)>,
}

impl Default for SceneViewport {
    fn default() -> Self {
        Self {
            base: ControlCore::default(),
            state_changed: Event::default(),
            editor: Editor::new(Scene::default(), id_seed()),
            camera: Camera::default(),
            renderer: Renderer::new(),
            frame: Frame::new(2, 2),
            image: None,
            stale: true,
            tool: Tool::Move,
            opts: RenderOptions::default(),
            snap: false,
            bounds: UiRect::new(0.0, 0.0, 800.0, 600.0),
            px_scale: 1.0,
            drag: Drag::None,
            hover: None,
            reported: None,
            corner: Vec::new(),
        }
    }
}

fn id_seed() -> u64 {
    kubuno_desktop::controls::host::now_ms() as u64
}

impl SceneViewport {
    // -- The document ------------------------------------------------------------------------------------------

    /// Shows `scene` (a freshly opened document): clean history, nothing selected, the default camera.
    pub fn open(&mut self, scene: Scene) {
        self.editor = Editor::new(scene, id_seed());
        self.camera = Camera::default();
        self.drag = Drag::None;
        self.changed();
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn mark_saved(&mut self) {
        self.editor.mark_saved();
        self.changed();
    }

    /// The active object's properties, for the panel.
    pub fn active_object(&self) -> Option<SceneObject> {
        self.editor.active().cloned()
    }

    /// The OBJ and MTL texts of the visible objects.
    pub fn export_obj(&mut self, mtl_name: &str) -> (String, String) {
        kubuno_paintsharp_vertex_core::obj::export_obj(&mut self.renderer, self.editor.objects(), mtl_name)
    }

    // -- Commands (ribbon, tool column, panels) -------------------------------------------------------------------

    pub fn set_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.hover = None;
        self.changed();
    }

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn add_primitive(&mut self, prim: Prim) {
        let name = match prim {
            Prim::Box => Resources::prim_box(),
            Prim::Sphere => Resources::prim_sphere(),
            Prim::Cylinder => Resources::prim_cylinder(),
            Prim::Plane => Resources::prim_plane(),
            Prim::Cone => Resources::prim_cone(),
            _ => Resources::prim_box(),
        };
        self.editor.add_primitive(prim, name);
        self.changed();
    }

    pub fn delete_selection(&mut self) {
        self.editor.delete(&[]);
        self.changed();
    }

    pub fn duplicate_selection(&mut self) {
        self.editor.duplicate(&[]);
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

    pub fn select_all(&mut self) {
        self.editor.select_all();
        self.changed();
    }

    pub fn select_id(&mut self, id: &str, additive: bool) {
        self.editor.select(id, additive);
        self.changed();
    }

    pub fn hide_selected(&mut self) {
        self.editor.hide_selected();
        self.changed();
    }

    pub fn show_all(&mut self) {
        self.editor.show_all();
        self.changed();
    }

    pub fn toggle_visible(&mut self, id: &str) {
        if let Some(visible) = self.editor.object(id).map(|o| o.visible) {
            self.editor.set_visible(id, !visible);
            self.changed();
        }
    }

    /// Applies a Properties panel edit to the active object.
    pub fn edit_property(&mut self, key: &str, text: &str) {
        let Some(id) = self.editor.active_id().map(str::to_string) else { return };
        if kubuno_paintsharp_vertex_common::props::apply_edit(&mut self.editor, &id, key, text) {
            self.changed();
        }
    }

    pub fn set_grid(&mut self, on: bool) {
        self.opts.grid = on;
        self.changed();
    }

    pub fn set_wireframe(&mut self, on: bool) {
        self.opts.wireframe = on;
        self.changed();
    }

    pub fn set_snap(&mut self, on: bool) {
        self.snap = on;
        self.changed();
    }

    pub fn view_preset(&mut self, preset: ViewPreset) {
        self.camera.set_preset(preset);
        self.changed();
    }

    /// Centres the view on the active object (or the scene's centre).
    pub fn focus(&mut self) {
        let target = self.editor.active().map(SceneObject::position_v).unwrap_or(Vec3::ZERO);
        self.camera.focus(target);
        self.changed();
    }

    pub fn zoom_in(&mut self) {
        self.camera.zoom(2.0);
        self.changed();
    }

    pub fn zoom_out(&mut self) {
        self.camera.zoom(-2.0);
        self.changed();
    }

    pub fn zoom_reset(&mut self) {
        self.camera.distance = REFERENCE_DISTANCE;
        self.changed();
    }

    pub fn set_zoom_percent(&mut self, percent: f32) {
        self.camera.distance = (REFERENCE_DISTANCE * 100.0 / percent.max(10.0) as f64).clamp(0.2, 400.0);
        self.changed();
    }

    // -- Internals -----------------------------------------------------------------------------------------------

    fn changed(&mut self) {
        self.stale = true;
        self.invalidate();
        kubuno_desktop::controls::host::request_repaint_after(0);
    }

    /// The viewport size in rendered pixels.
    fn pixel_size(&self) -> (f64, f64) {
        let w = ((self.bounds.right - self.bounds.left).max(1.0) * self.px_scale) as f64;
        let h = ((self.bounds.bottom - self.bounds.top).max(1.0) * self.px_scale) as f64;
        (w.max(1.0), h.max(1.0))
    }

    /// A pointer position in window DIPs as a pixel of the rendered frame.
    fn local(&self, x: f32, y: f32) -> (f64, f64) {
        (((x - self.bounds.left) * self.px_scale) as f64, ((y - self.bounds.top) * self.px_scale) as f64)
    }

    fn gizmo_view(&self) -> Option<GizmoView> {
        let mode = self.tool.gizmo()?;
        let o = self.editor.active()?;
        if !o.visible || o.is_locked() {
            return None;
        }
        Some(GizmoView { mode, origin: o.position_v(), euler: o.rotation_v(), highlight: self.hover.or(match &self.drag {
            Drag::Gizmo(d) => Some(d.axis),
            _ => None,
        }) })
    }

    fn state(&self) -> ViewportState {
        let (vertices, faces) = self.editor.scene().stats();
        ViewportState {
            objects: self.editor.objects().len(),
            vertices,
            faces,
            selected: self.editor.selection().len(),
            can_undo: self.editor.can_undo(),
            can_redo: self.editor.can_redo(),
            dirty: self.editor.is_dirty(),
            tool: self.tool.name().to_string(),
            zoom: (REFERENCE_DISTANCE * 100.0 / self.camera.distance).round() as f32,
            grid: self.opts.grid,
            wireframe: self.opts.wireframe,
            snap: self.snap,
            revision: self.editor.revision(),
            active: self.editor.active_id().unwrap_or_default().to_string(),
        }
    }

    /// Renders the scene if anything changed since the last frame.
    fn render_if_stale(&mut self) {
        let (w, h) = self.pixel_size();
        let (w, h) = (w as usize, h as usize);
        if !self.stale && self.image.is_some() && self.frame.width == w && self.frame.height == h {
            return;
        }
        self.frame.resize(w, h);
        let gizmo = self.gizmo_view();
        self.renderer.render(&mut self.frame, self.editor.objects(), self.editor.selection(), &self.camera, self.opts, gizmo);
        self.corner = draw_corner_axes(&mut self.frame, &self.camera).into_iter().filter(|c| c.positive).map(|c| (c.x, c.y, c.axis)).collect();
        // The frame is opaque, so straight and premultiplied RGBA are the same bytes.
        self.image = GfxImage::from_premultiplied_rgba(self.frame.width as u32, self.frame.height as u32, self.frame.rgba.clone());
        self.stale = false;
    }

    fn pick(&mut self, x: f32, y: f32) -> Option<String> {
        let (w, h) = self.pixel_size();
        let (px, py) = self.local(x, y);
        self.renderer.pick(self.editor.objects(), &self.camera, w, h, px, py)
    }

    fn hit_gizmo(&self, x: f32, y: f32) -> Option<Axis> {
        let g = self.gizmo_view()?;
        let (w, h) = self.pixel_size();
        let (px, py) = self.local(x, y);
        pick_gizmo(&self.camera, &g, w, h, px, py, 9.0 * self.px_scale as f64)
    }
}

impl Control for SceneViewport {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 800.0, height: 600.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        let c: &dyn Canvas = e.graphics;
        let new_scale = c.scale().clamp(1.0, 1.5);
        if (new_scale - self.px_scale).abs() > f32::EPSILON {
            self.px_scale = new_scale;
            self.stale = true;
        }
        self.render_if_stale();
        c.push_clip(&self.bounds);
        if let Some(image) = &self.image {
            c.draw_image(image, &self.bounds, None, 1.0, None);
        }
        // The axis letters over the corner indicator.
        let ink = kubuno_desktop_gfx::Color::new(0.07, 0.08, 0.1, 1.0);
        for (x, y, axis) in &self.corner {
            let label = match axis {
                Axis::X => "X",
                Axis::Y => "Y",
                Axis::Z => "Z",
            };
            let (cx, cy) = (self.bounds.left + x / self.px_scale, self.bounds.top + y / self.px_scale);
            let r = UiRect::new(cx - 10.0, cy - 9.0, cx + 10.0, cy + 9.0);
            c.text(label, &r, &c.formats().caption_strong, &ink, true);
        }
        c.pop_clip();
        if !self.design_mode() {
            let state = self.state();
            if self.reported.as_ref() != Some(&state) {
                self.reported = Some(state.clone());
                self.raise_state_changed(state);
                kubuno_desktop::controls::host::request_repaint_after(0);
            }
        }
        e.raise(self, "OnPaint");
    }

    fn on_mouse_wheel(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.camera.zoom(e.args().delta as f64);
        self.changed();
        e.raise(&*self, "OnMouseWheel");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.focus();
        let (x, y) = (e.args().x, e.args().y);
        let mods = e.args().mods;
        match e.args().button {
            MouseButton::Left => {
                if let (Some(axis), Some(mode)) = (self.hit_gizmo(x, y), self.tool.gizmo()) {
                    let (w, h) = self.pixel_size();
                    let (px, py) = self.local(x, y);
                    if let Some(d) = GizmoDrag::begin(&self.editor, &self.camera, mode, axis, w, h, px, py) {
                        self.drag = Drag::Gizmo(Box::new(d));
                        self.changed();
                        e.raise(&*self, "OnMouseDown");
                        return;
                    }
                }
                self.drag = Drag::Press { start: (x, y), last: (x, y), moved: false, additive: mods.shift || mods.ctrl, pan: mods.shift };
            }
            MouseButton::Right => self.drag = Drag::Pan { last: (x, y) },
            MouseButton::Middle => self.drag = Drag::Dolly { last: (x, y) },
            MouseButton::None => {}
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let (x, y) = (e.args().x, e.args().y);
        let snap = e.args().mods.ctrl || self.snap;
        let (_, ph) = self.pixel_size();
        if e.args().button == MouseButton::None {
            // No button held: a drag whose release was missed ends; the hovered gizmo handle lights up.
            if !matches!(self.drag, Drag::None) {
                self.drag = Drag::None;
                self.changed();
            }
            let hot = self.hit_gizmo(x, y);
            if hot != self.hover {
                self.hover = hot;
                self.changed();
            }
            e.raise(&*self, "OnMouseMove");
            return;
        }
        let k = self.px_scale as f64;
        match &mut self.drag {
            Drag::Press { start, last, moved, pan, .. } => {
                if !*moved && ((x - start.0).powi(2) + (y - start.1).powi(2)).sqrt() > 3.0 {
                    *moved = true;
                }
                if *moved {
                    let (dx, dy) = ((x - last.0) as f64 * k, (y - last.1) as f64 * k);
                    if *pan {
                        self.camera.pan(dx, dy, ph);
                    } else {
                        self.camera.orbit(dx, dy, ph);
                    }
                    *last = (x, y);
                    self.stale = true;
                    self.invalidate();
                    kubuno_desktop::controls::host::request_repaint_after(0);
                }
            }
            Drag::Pan { last } => {
                self.camera.pan((x - last.0) as f64 * k, (y - last.1) as f64 * k, ph);
                *last = (x, y);
                self.stale = true;
                self.invalidate();
                kubuno_desktop::controls::host::request_repaint_after(0);
            }
            Drag::Dolly { last } => {
                self.camera.zoom(-((y - last.1) as f64) * 0.05);
                *last = (x, y);
                self.stale = true;
                self.invalidate();
                kubuno_desktop::controls::host::request_repaint_after(0);
            }
            Drag::Gizmo(d) => {
                let (w, h) = (self.frame.width as f64, self.frame.height as f64);
                let px = ((x - self.bounds.left) as f64) * k;
                let py = ((y - self.bounds.top) as f64) * k;
                d.update(&mut self.editor, &self.camera, w, h, px, py, snap);
                self.stale = true;
                self.invalidate();
                kubuno_desktop::controls::host::request_repaint_after(0);
            }
            Drag::None => {}
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        match drag {
            Drag::Press { start, moved: false, additive, .. } => match self.pick(start.0, start.1) {
                Some(id) => self.editor.select(&id, additive),
                None if !additive => self.editor.clear_selection(),
                None => {}
            },
            Drag::Gizmo(_) => self.editor.break_coalescing(),
            _ => {}
        }
        self.changed();
        e.raise(&*self, "OnMouseUp");
    }

    fn on_mouse_leave(&mut self, e: &mut EventCx<'_, kubuno_desktop::views::events::EmptyEventArgs>) {
        if self.hover.take().is_some() {
            self.changed();
        }
        e.raise(&*self, "OnMouseLeave");
    }

    fn on_key_down(&mut self, e: &mut EventCx<'_, KeyEventArgs>) {
        use kubuno_desktop::controls::host::vk;
        let (key, mods) = (e.args().key.0, e.args().mods);
        let letter = |c: char| key == vk::letter(c);
        let mut handled = true;
        if mods.ctrl {
            handled = false;
        } else if letter('G') && !mods.shift {
            self.set_tool(Tool::Move);
        } else if letter('R') {
            self.set_tool(Tool::Rotate);
        } else if letter('S') {
            self.set_tool(Tool::Scale);
        } else if letter('X') || key == vk::DELETE {
            self.delete_selection();
        } else if letter('D') && mods.shift {
            self.duplicate_selection();
        } else if letter('F') {
            self.focus();
        } else if letter('Z') {
            let on = !self.opts.wireframe;
            self.set_wireframe(on);
        } else if letter('H') && mods.alt {
            self.show_all();
        } else if letter('H') {
            self.hide_selected();
        } else if key == 0x61 {
            self.view_preset(ViewPreset::Front);
        } else if key == 0x63 {
            self.view_preset(ViewPreset::Right);
        } else if key == 0x67 {
            self.view_preset(ViewPreset::Top);
        } else if key == 0x65 {
            self.view_preset(ViewPreset::Iso);
        } else if key == vk::ESCAPE {
            self.editor.clear_selection();
            self.changed();
        } else {
            handled = false;
        }
        if handled {
            e.args_mut().suppress();
        }
        e.raise(&*self, "OnKeyDown");
    }
}
