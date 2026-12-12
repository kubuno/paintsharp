//! `LayerCanvas` - the image being edited: the web editor's WebGL canvas and its pointer handlers
//! (`LayerEditorPage.tsx`, `tools/handlers/`), driven by the portable raster engine of `kubuno-paintsharp-layer-core`.
//!
//! The control owns the editing session ([`Editor`]). It paints the flattened image through the framework's
//! canvas (Canvas v2 `draw_image`, the same on Windows, Linux and macOS): only the part of the document in view,
//! scaled to the viewport by the core ([`render_view`]) and kept until the image, the zoom or the pan changes,
//! while the engine recomposites only the rectangle a brush dab touched. On top it draws the selection's marching
//! ants, the brush outline and the rubber band of a selection being dragged.
//!
//! Input: the active tool's gesture with the left button (brush, eraser, bucket, eyedropper, selections, move,
//! hand, zoom), the wheel zooms at the pointer, Space + drag or the middle button pans; the shortcut letters of the
//! web editor switch tools (`B E G I M V H Z`), `X` swaps and `D` resets the colours, `[` `]` the brush size and
//! `{` `}` its hardness. The window drives everything else (ribbon commands) through [`LayerCanvas::edit`], and
//! learns what changed from the `StateChanged` event.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect as UiRect, Size};
use kubuno_desktop::views::component::{Component, Control, ControlCore, EventCx, Keys, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_drive_desktop_app_controls::gfx::{Brush, Color as GfxColor, Image, Path, Pen};
use kubuno_paintsharp_layer_core::bitmap::Rect;
use kubuno_paintsharp_layer_core::brush::BrushParams;
use kubuno_paintsharp_layer_core::editor::Editor;
use kubuno_paintsharp_layer_core::selection::SelShape;
use kubuno_paintsharp_layer_core::view::{render_view, ViewParams};

use super::layer_list::LayerRow;
use crate::Resources;

/// The zoom limits (document pixels to DIP).
const MIN_ZOOM: f32 = 0.02;
const MAX_ZOOM: f32 = 64.0;
/// The colour around the image (a neutral grey, whatever the theme).
const GROUND: [u8; 3] = [72, 72, 72];
/// One wheel notch.
const WHEEL_FACTOR: f32 = 1.1;

/// What the window shows of the canvas: the tool, the undo state, the zoom, the layers, the colours and the brush.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct CanvasStateEventArgs {
    pub tool: String,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
    pub has_document: bool,
    pub can_paint: bool,
    pub has_selection: bool,
    /// The zoom in percent.
    pub zoom: f32,
    pub width: u32,
    pub height: u32,
    pub has_cursor: bool,
    pub cursor_x: i32,
    pub cursor_y: i32,
    /// The selection as `x, y  w x h`, empty for none.
    pub selection_text: String,
    pub layers: Vec<LayerRow>,
    pub active: String,
    pub active_opacity: f32,
    pub active_blend: String,
    pub fg: String,
    pub bg: String,
    pub size: f32,
    pub hardness: f32,
    pub opacity: f32,
    pub flow: f32,
    pub tolerance: f32,
    /// A message for the status bar (the layer is locked...), empty for none.
    pub message: String,
}

/// The tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Brush,
    Eraser,
    Bucket,
    Eyedropper,
    RectSelect,
    EllipseSelect,
    Move,
    Hand,
    Zoom,
}

impl Tool {
    pub fn id(self) -> &'static str {
        match self {
            Tool::Brush => "brush",
            Tool::Eraser => "eraser",
            Tool::Bucket => "bucket",
            Tool::Eyedropper => "eyedropper",
            Tool::RectSelect => "rect_select",
            Tool::EllipseSelect => "ellipse_select",
            Tool::Move => "move",
            Tool::Hand => "hand",
            Tool::Zoom => "zoom",
        }
    }

    pub fn from_id(id: &str) -> Option<Tool> {
        [Tool::Brush, Tool::Eraser, Tool::Bucket, Tool::Eyedropper, Tool::RectSelect, Tool::EllipseSelect, Tool::Move, Tool::Hand, Tool::Zoom].into_iter().find(|t| t.id() == id)
    }

    /// The tool of a shortcut letter (the web editor's).
    pub fn from_key(c: char) -> Option<Tool> {
        Some(match c.to_ascii_lowercase() {
            'b' => Tool::Brush,
            'e' => Tool::Eraser,
            'g' => Tool::Bucket,
            'i' => Tool::Eyedropper,
            'm' => Tool::RectSelect,
            'v' => Tool::Move,
            'h' => Tool::Hand,
            'z' => Tool::Zoom,
            _ => return None,
        })
    }
}

/// A gesture in progress.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Drag {
    #[default]
    None,
    Pan {
        last: (f32, f32),
    },
    Stroke,
    Move,
    Eyedrop {
        background: bool,
    },
    Select {
        start: (f32, f32),
        cur: (f32, f32),
    },
}

/// What the cached viewport image was rendered for.
#[derive(Debug, Clone, Copy, PartialEq)]
struct ViewKey {
    revision: u64,
    zoom: f32,
    pan: (f32, f32),
    size: (u32, u32),
    scale: f32,
}

/// `#rrggbb` (or `#rrggbbaa`, `#rgb`) to straight RGBA.
pub fn parse_hex(text: &str) -> Option<[u8; 4]> {
    let h = text.trim().trim_start_matches('#');
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        3 => {
            let n = |i: usize| u8::from_str_radix(h.get(i..i + 1)?, 16).ok().map(|v| v * 17);
            Some([n(0)?, n(1)?, n(2)?, 255])
        }
        6 => Some([byte(0)?, byte(2)?, byte(4)?, 255]),
        8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
        _ => None,
    }
}

/// `#rrggbb` of a colour (the alpha is dropped).
pub fn to_hex(c: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// The zoom and pan that fit a `dw` x `dh` image in a `vw` x `vh` viewport with a margin (never magnified).
pub fn fit(vw: f32, vh: f32, dw: f32, dh: f32) -> (f32, (f32, f32)) {
    let zoom = ((vw - 48.0) / dw.max(1.0)).min((vh - 48.0) / dh.max(1.0)).clamp(MIN_ZOOM, 1.0);
    (zoom, ((vw - dw * zoom) / 2.0, (vh - dh * zoom) / 2.0))
}

/// The image canvas (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Layer")]
#[toolbox(icon = "image")]
#[default_event("StateChanged")]
pub struct LayerCanvas {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub state_changed: Event<CanvasStateEventArgs>,
    editor: Option<Editor>,
    tool: Tool,
    size: f32,
    hardness: f32,
    opacity: f32,
    flow: f32,
    tolerance: f32,
    fg: [u8; 4],
    bg: [u8; 4],
    zoom: f32,
    pan: (f32, f32),
    /// Whether the image follows the window: fitted again at every paint until the user zooms or pans.
    fit_pending: bool,
    scale: f32,
    bounds: UiRect,
    view: Option<(ViewKey, Image)>,
    space: bool,
    drag: Drag,
    hover: Option<(f32, f32)>,
    message: String,
    reported: Option<CanvasStateEventArgs>,
}

impl Default for LayerCanvas {
    fn default() -> Self {
        Self {
            base: ControlCore::default(),
            state_changed: Event::default(),
            editor: None,
            tool: Tool::Brush,
            size: 20.0,
            hardness: 80.0,
            opacity: 100.0,
            flow: 100.0,
            tolerance: 32.0,
            fg: [0, 0, 0, 255],
            bg: [255, 255, 255, 255],
            zoom: 1.0,
            pan: (0.0, 0.0),
            fit_pending: true,
            scale: 1.0,
            bounds: UiRect::new(0.0, 0.0, 800.0, 600.0),
            view: None,
            space: false,
            drag: Drag::None,
            hover: None,
            message: String::new(),
            reported: None,
        }
    }
}

impl LayerCanvas {
    // -- The session ---------------------------------------------------------------------

    /// Shows `editor`, fitted in the view.
    pub fn open(&mut self, editor: Editor) {
        self.editor = Some(editor);
        self.drag = Drag::None;
        self.fit_pending = true;
        self.view = None;
        self.message.clear();
        self.invalidate();
    }

    pub fn editor(&self) -> Option<&Editor> {
        self.editor.as_ref()
    }

    /// Runs `f` on the session and repaints. A change of the document's size refits the view.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Editor) -> R) -> Option<R> {
        let ed = self.editor.as_mut()?;
        let size = (ed.width(), ed.height());
        let r = f(ed);
        if (ed.width(), ed.height()) != size {
            self.fit_pending = true;
        }
        self.invalidate();
        Some(r)
    }

    // -- Tool and options ------------------------------------------------------------------

    pub fn tool(&self) -> Tool {
        self.tool
    }

    pub fn set_tool(&mut self, tool: Tool) {
        if self.tool != tool {
            self.tool = tool;
            self.invalidate();
        }
    }

    /// Sets a tool option by its key: `size`, `hardness`, `opacity`, `flow`, `tolerance`.
    pub fn set_option(&mut self, key: &str, value: f32) {
        match key {
            "size" => self.size = value.clamp(1.0, 500.0),
            "hardness" => self.hardness = value.clamp(0.0, 100.0),
            "opacity" => self.opacity = value.clamp(1.0, 100.0),
            "flow" => self.flow = value.clamp(1.0, 100.0),
            "tolerance" => self.tolerance = value.clamp(0.0, 100.0),
            _ => return,
        }
        self.invalidate();
    }

    pub fn set_colors(&mut self, fg: Option<[u8; 4]>, bg: Option<[u8; 4]>) {
        if let Some(c) = fg {
            self.fg = c;
        }
        if let Some(c) = bg {
            self.bg = c;
        }
        self.invalidate();
    }

    pub fn fg(&self) -> [u8; 4] {
        self.fg
    }

    pub fn bg(&self) -> [u8; 4] {
        self.bg
    }

    pub fn swap_colors(&mut self) {
        std::mem::swap(&mut self.fg, &mut self.bg);
        self.invalidate();
    }

    pub fn reset_colors(&mut self) {
        self.fg = [0, 0, 0, 255];
        self.bg = [255, 255, 255, 255];
        self.invalidate();
    }

    fn params(&self) -> BrushParams {
        BrushParams { size: self.size, hardness: self.hardness, opacity: self.opacity, flow: self.flow, color: self.fg }
    }

    // -- View ---------------------------------------------------------------------------------------

    pub fn zoom_percent(&self) -> f32 {
        self.zoom * 100.0
    }

    fn center(&self) -> (f32, f32) {
        ((self.bounds.right - self.bounds.left) / 2.0, (self.bounds.bottom - self.bounds.top) / 2.0)
    }

    /// Zooms by `factor`, keeping the viewport point (`x`, `y`) still.
    fn zoom_at(&mut self, factor: f32, x: f32, y: f32) {
        let z = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let k = z / self.zoom;
        self.pan = (x - (x - self.pan.0) * k, y - (y - self.pan.1) * k);
        self.zoom = z;
        self.fit_pending = false;
        self.invalidate();
    }

    pub fn zoom_in(&mut self) {
        let (x, y) = self.center();
        self.zoom_at(WHEEL_FACTOR * WHEEL_FACTOR, x, y);
    }

    pub fn zoom_out(&mut self) {
        let (x, y) = self.center();
        self.zoom_at(1.0 / (WHEEL_FACTOR * WHEEL_FACTOR), x, y);
    }

    /// 100 %.
    pub fn zoom_reset(&mut self) {
        let (x, y) = self.center();
        self.zoom_at(1.0 / self.zoom, x, y);
    }

    pub fn zoom_fit(&mut self) {
        self.fit_pending = true;
        self.invalidate();
    }

    pub fn set_zoom_percent(&mut self, percent: f32) {
        if percent > 0.0 && (percent - self.zoom_percent()).abs() > 0.5 {
            let (x, y) = self.center();
            self.zoom_at(percent / 100.0 / self.zoom, x, y);
        }
    }

    /// A mouse position in the control's own coordinates (the framework already reports them relative to the control).
    fn local(&self, x: f32, y: f32) -> (f32, f32) {
        (x, y)
    }

    fn to_doc(&self, x: f32, y: f32) -> (f32, f32) {
        ((x - self.pan.0) / self.zoom, (y - self.pan.1) / self.zoom)
    }

    fn to_screen(&self, dx: f32, dy: f32) -> (f32, f32) {
        (self.bounds.left + self.pan.0 + dx * self.zoom, self.bounds.top + self.pan.1 + dy * self.zoom)
    }

    fn apply_fit(&mut self) {
        let (w, h) = (self.bounds.right - self.bounds.left, self.bounds.bottom - self.bounds.top);
        let Some(ed) = &self.editor else { return };
        if w > 64.0 && h > 64.0 {
            let (z, p) = fit(w, h, ed.width() as f32, ed.height() as f32);
            self.zoom = z;
            self.pan = p;
        }
    }

    // -- Painting ------------------------------------------------------------------------------------------

    /// The viewport image, rendered again only when what it shows changed.
    fn viewport_image(&mut self, w: u32, h: u32, ground: [u8; 3]) -> Option<Image> {
        let key = ViewKey { revision: self.editor.as_ref()?.revision(), zoom: self.zoom, pan: self.pan, size: (w, h), scale: self.scale };
        if let Some((k, img)) = &self.view {
            if *k == key {
                return Some(img.clone());
            }
        }
        let (zoom, pan, scale) = (self.zoom, self.pan, self.scale);
        let flat = self.editor.as_mut()?.flat();
        let params = ViewParams {
            zoom: zoom * scale,
            ox: pan.0 * scale,
            oy: pan.1 * scale,
            out_w: w,
            out_h: h,
            ground,
            checker_a: [255, 255, 255],
            checker_b: [204, 204, 204],
            checker_size: ((8.0 * scale).round() as u32).max(4),
        };
        let px = render_view(flat, &params);
        let img = Image::from_premultiplied_rgba(w, h, px)?;
        self.view = Some((key, img.clone()));
        Some(img)
    }

    fn outline(&self, c: &dyn Canvas, sel: kubuno_paintsharp_layer_core::selection::Selection) {
        self.outline_rect(c, sel.shape, sel.rect);
    }

    fn outline_rect(&self, c: &dyn Canvas, shape: SelShape, r: Rect) {
        let (x0, y0) = self.to_screen(r.x0 as f32, r.y0 as f32);
        let (x1, y1) = self.to_screen(r.x1 as f32, r.y1 as f32);
        let mut path = Path::new();
        match shape {
            SelShape::Rect => {
                path.move_to((x0 as f64, y0 as f64));
                path.line_to((x1 as f64, y0 as f64));
                path.line_to((x1 as f64, y1 as f64));
                path.line_to((x0 as f64, y1 as f64));
                path.close_path();
            }
            SelShape::Ellipse => {
                let (cx, cy, rx, ry) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0) / 2.0, (y1 - y0) / 2.0);
                const N: usize = 72;
                for i in 0..N {
                    let a = i as f64 / N as f64 * std::f64::consts::TAU;
                    let p = (cx as f64 + rx as f64 * a.cos(), cy as f64 + ry as f64 * a.sin());
                    if i == 0 {
                        path.move_to(p);
                    } else {
                        path.line_to(p);
                    }
                }
                path.close_path();
            }
        }
        // Marching ants: a white line with black dashes on top, visible on any picture.
        c.stroke_path(&path, &Pen::solid(1.0), &Brush::Solid(GfxColor::rgba8(255, 255, 255, 1.0)));
        let dashed = Pen { dash: Some(vec![4.0, 4.0]), ..Pen::solid(1.0) };
        c.stroke_path(&path, &dashed, &Brush::Solid(GfxColor::rgba8(0, 0, 0, 1.0)));
    }

    fn brush_cursor(&self, c: &dyn Canvas) {
        let Some((x, y)) = self.hover else { return };
        if !matches!(self.tool, Tool::Brush | Tool::Eraser) || self.space || self.size * self.zoom < 3.0 {
            return;
        }
        let r = (self.size * self.zoom / 2.0) as f64;
        let (cx, cy) = (self.bounds.left as f64 + x as f64, self.bounds.top as f64 + y as f64);
        let mut path = Path::new();
        const N: usize = 48;
        for i in 0..N {
            let a = i as f64 / N as f64 * std::f64::consts::TAU;
            let p = (cx + r * a.cos(), cy + r * a.sin());
            if i == 0 {
                path.move_to(p);
            } else {
                path.line_to(p);
            }
        }
        path.close_path();
        c.stroke_path(&path, &Pen::solid(1.0), &Brush::Solid(GfxColor::rgba8(255, 255, 255, 0.9)));
        c.stroke_path(&path, &Pen { dash: Some(vec![3.0, 3.0]), ..Pen::solid(1.0) }, &Brush::Solid(GfxColor::rgba8(0, 0, 0, 0.9)));
    }

    // -- The state the window shows ------------------------------------------------------------------------

    fn state(&self) -> CanvasStateEventArgs {
        let mut s = CanvasStateEventArgs {
            tool: self.tool.id().to_string(),
            zoom: (self.zoom * 100.0).round(),
            fg: to_hex(self.fg),
            bg: to_hex(self.bg),
            size: self.size,
            hardness: self.hardness,
            opacity: self.opacity,
            flow: self.flow,
            tolerance: self.tolerance,
            message: self.message.clone(),
            has_cursor: self.hover.is_some() && self.editor.is_some(),
            ..Default::default()
        };
        if let Some((x, y)) = self.hover {
            let (dx, dy) = self.to_doc(x, y);
            s.cursor_x = dx.floor() as i32;
            s.cursor_y = dy.floor() as i32;
        }
        if let Some(ed) = &self.editor {
            s.has_document = true;
            s.can_undo = ed.can_undo();
            s.can_redo = ed.can_redo();
            s.dirty = ed.is_dirty();
            s.can_paint = ed.can_paint();
            s.width = ed.width();
            s.height = ed.height();
            if let Some(sel) = ed.selection() {
                s.has_selection = true;
                s.selection_text = format!("{}, {}  {} x {}", sel.rect.x0, sel.rect.y0, sel.rect.width(), sel.rect.height());
            }
            let rows = ed.rows();
            s.active = ed.active().unwrap_or_default().to_string();
            if let Some(r) = rows.iter().find(|r| r.id == s.active) {
                s.active_opacity = r.opacity as f32;
                s.active_blend = r.blend.clone();
            }
            s.layers = rows.into_iter().map(|r| LayerRow { id: r.id, name: r.name, visible: r.visible, locked: r.locked, depth: r.depth, is_group: r.is_group }).collect();
        }
        s
    }

    fn report(&mut self) {
        if self.design_mode() {
            return;
        }
        let args = self.state();
        if self.reported.as_ref() != Some(&args) {
            self.reported = Some(args.clone());
            self.raise_state_changed(args);
            kubuno_desktop::controls::host::request_repaint_after(0);
        }
    }

    // -- Pointer gestures -------------------------------------------------------------------------------------

    fn say(&mut self, text: String) {
        self.message = text;
        self.invalidate();
    }

    fn begin(&mut self, x: f32, y: f32, alt: bool) {
        let (dx, dy) = self.to_doc(x, y);
        let (ix, iy) = (dx.floor() as i32, dy.floor() as i32);
        self.message.clear();
        let tool = if alt && matches!(self.tool, Tool::Brush | Tool::Bucket) { Tool::Eyedropper } else { self.tool };
        let params = self.params();
        let (tol, fg) = (self.tolerance, self.fg);
        let Some(ed) = self.editor.as_mut() else { return };
        match tool {
            Tool::Brush | Tool::Eraser => {
                if ed.begin_stroke(params, tool == Tool::Eraser, dx, dy) {
                    self.drag = Drag::Stroke;
                } else {
                    self.say(Resources::msg_cannot_paint().to_string());
                }
            }
            Tool::Bucket => {
                if !ed.bucket(ix, iy, tol, fg) && !ed.can_paint() {
                    self.say(Resources::msg_cannot_paint().to_string());
                }
            }
            Tool::Eyedropper => {
                self.drag = Drag::Eyedrop { background: alt };
                self.pick(ix, iy, alt);
            }
            Tool::RectSelect | Tool::EllipseSelect => self.drag = Drag::Select { start: (dx, dy), cur: (dx, dy) },
            Tool::Move => {
                if ed.begin_move(dx, dy) {
                    self.drag = Drag::Move;
                } else {
                    self.say(Resources::msg_cannot_paint().to_string());
                }
            }
            Tool::Hand => self.drag = Drag::Pan { last: (x, y) },
            Tool::Zoom => self.zoom_at(if alt { 1.0 / 1.5 } else { 1.5 }, x, y),
        }
        self.invalidate();
    }

    /// Takes the colour under the pointer as the foreground (or the background).
    fn pick(&mut self, x: i32, y: i32, background: bool) {
        let Some(c) = self.editor.as_mut().and_then(|e| e.sample(x, y, true)) else { return };
        if c[3] == 0 {
            return;
        }
        let c = [c[0], c[1], c[2], 255];
        if background {
            self.bg = c;
        } else {
            self.fg = c;
        }
    }

    fn drag_to(&mut self, x: f32, y: f32) {
        let (dx, dy) = self.to_doc(x, y);
        match self.drag {
            Drag::Pan { last } => {
                self.pan = (self.pan.0 + x - last.0, self.pan.1 + y - last.1);
                self.drag = Drag::Pan { last: (x, y) };
                self.fit_pending = false;
            }
            Drag::Stroke => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.stroke_to(dx, dy);
                }
            }
            Drag::Move => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.move_to(dx, dy);
                }
            }
            Drag::Eyedrop { background } => self.pick(dx.floor() as i32, dy.floor() as i32, background),
            Drag::Select { start, .. } => self.drag = Drag::Select { start, cur: (dx, dy) },
            Drag::None => {}
        }
        self.invalidate();
    }

    fn select_rect(start: (f32, f32), cur: (f32, f32)) -> Rect {
        Rect::from_corners(start.0.round() as i32, start.1.round() as i32, cur.0.round() as i32, cur.1.round() as i32)
    }

    fn end_drag(&mut self) {
        let tool = self.tool;
        match std::mem::take(&mut self.drag) {
            Drag::Stroke => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.end_stroke();
                }
            }
            Drag::Move => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.end_move();
                }
            }
            Drag::Select { start, cur } => {
                let r = Self::select_rect(start, cur);
                let shape = if tool == Tool::EllipseSelect { SelShape::Ellipse } else { SelShape::Rect };
                if let Some(ed) = self.editor.as_mut() {
                    // A click without a drag deselects, as in every image editor.
                    ed.select(shape, if r.width() < 2 && r.height() < 2 { Rect::default() } else { r });
                }
            }
            Drag::Pan { .. } | Drag::Eyedrop { .. } | Drag::None => {}
        }
        self.invalidate();
    }
}

impl Control for LayerCanvas {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 800.0, height: 600.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        let b = e.clip_rectangle;
        self.bounds = b;
        let c: &dyn Canvas = e.graphics;
        self.scale = c.scale().max(1.0);
        let ground = GROUND;
        if self.fit_pending {
            self.apply_fit();
        }
        let (w, h) = (((b.right - b.left) * self.scale).round() as u32, ((b.bottom - b.top) * self.scale).round() as u32);
        c.fill_rounded(&b, 0.0, &GfxColor::rgba8(GROUND[0], GROUND[1], GROUND[2], 1.0));
        if w > 0 && h > 0 && self.editor.is_some() {
            if let Some(img) = self.viewport_image(w, h, ground) {
                c.draw_image(&img, &b, None, 1.0, None);
            }
            c.push_clip(&b);
            if let Some(sel) = self.editor.as_ref().and_then(|ed| ed.selection()) {
                self.outline(c, sel);
            }
            if let Drag::Select { start, cur } = self.drag {
                let shape = if self.tool == Tool::EllipseSelect { SelShape::Ellipse } else { SelShape::Rect };
                self.outline_rect(c, shape, Self::select_rect(start, cur));
            }
            self.brush_cursor(c);
            c.pop_clip();
        }
        self.report();
        e.raise(self, "OnPaint");
    }

    fn cursor_at(&self, _x: f32, _y: f32) -> Option<kubuno_desktop::controls::host::Cursor> {
        use kubuno_desktop::controls::host::Cursor;
        Some(if self.space || matches!(self.tool, Tool::Hand) {
            Cursor::Hand
        } else if matches!(self.tool, Tool::Move) {
            Cursor::Move
        } else {
            Cursor::Crosshair
        })
    }

    fn is_input_key(&self, key: Keys) -> bool {
        use kubuno_desktop::controls::host::vk;
        [vk::SPACE, vk::LEFT, vk::RIGHT, vk::UP, vk::DOWN].contains(&key.key.0)
    }

    fn on_mouse_wheel(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let (x, y) = self.local(e.args().x, e.args().y);
        let notches = e.args().delta;
        if notches != 0.0 && self.editor.is_some() {
            // A scroll away from the user (positive delta) zooms in.
            self.zoom_at(WHEEL_FACTOR.powf(notches), x, y);
        }
        e.raise(&*self, "OnMouseWheel");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let (x, y) = self.local(e.args().x, e.args().y);
        let (button, alt) = (e.args().button, e.args().mods.alt);
        self.focus();
        self.hover = Some((x, y));
        if self.editor.is_some() && self.drag == Drag::None {
            if button == MouseButton::Middle || (button == MouseButton::Left && self.space) {
                self.drag = Drag::Pan { last: (x, y) };
            } else if button == MouseButton::Left {
                self.begin(x, y, alt);
            }
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let (x, y) = self.local(e.args().x, e.args().y);
        self.hover = Some((x, y));
        if self.drag == Drag::None {
            if matches!(self.tool, Tool::Brush | Tool::Eraser) {
                self.invalidate();
            }
        } else {
            self.drag_to(x, y);
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if self.drag != Drag::None {
            self.end_drag();
        }
        e.raise(&*self, "OnMouseUp");
    }

    fn on_mouse_leave(&mut self, e: &mut EventCx<'_, kubuno_desktop::views::events::EmptyEventArgs>) {
        if self.hover.take().is_some() {
            self.invalidate();
        }
        e.raise(&*self, "OnMouseLeave");
    }

    fn on_key_down(&mut self, e: &mut EventCx<'_, KeyEventArgs>) {
        use kubuno_desktop::controls::host::vk;
        if e.args().key.0 == vk::SPACE {
            self.space = true;
            e.args_mut().suppress();
            self.invalidate();
        }
        e.raise(&*self, "OnKeyDown");
    }

    fn on_key_up(&mut self, e: &mut EventCx<'_, KeyEventArgs>) {
        use kubuno_desktop::controls::host::vk;
        if e.args().key.0 == vk::SPACE {
            self.space = false;
            self.invalidate();
        }
        e.raise(&*self, "OnKeyUp");
    }

    fn on_key_press(&mut self, e: &mut EventCx<'_, KeyPressEventArgs>) {
        let c = e.args().key_char;
        let mut used = true;
        if let Some(t) = Tool::from_key(c) {
            self.set_tool(t);
        } else {
            match c {
                'x' | 'X' => self.swap_colors(),
                'd' | 'D' => self.reset_colors(),
                '[' => self.set_option("size", step(self.size, -1.0)),
                ']' => self.set_option("size", step(self.size, 1.0)),
                '{' => self.set_option("hardness", self.hardness - 10.0),
                '}' => self.set_option("hardness", self.hardness + 10.0),
                _ => used = false,
            }
        }
        if used {
            e.args_mut().handled = true;
        }
        e.raise(&*self, "OnKeyPress");
    }
}

/// The brush size one `[` or `]` away (the web's steps: 1 below 10, 5 below 50, 10 above).
fn step(v: f32, dir: f32) -> f32 {
    let delta = if dir > 0.0 {
        if v >= 50.0 {
            10.0
        } else if v >= 10.0 {
            5.0
        } else {
            1.0
        }
    } else if v > 50.0 {
        10.0
    } else if v > 10.0 {
        5.0
    } else {
        1.0
    };
    v + dir * delta
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse_and_print() {
        assert_eq!(parse_hex("#ff8000"), Some([255, 128, 0, 255]));
        assert_eq!(parse_hex("f80"), Some([255, 136, 0, 255]));
        assert_eq!(parse_hex("#11223344"), Some([17, 34, 51, 68]));
        assert_eq!(parse_hex("nope"), None);
        assert_eq!(to_hex([1, 2, 255, 9]), "#0102ff");
    }

    #[test]
    fn fitting_centres_the_image_and_never_magnifies() {
        let (z, (px, py)) = fit(1000.0, 800.0, 400.0, 200.0);
        assert_eq!(z, 1.0);
        assert_eq!((px, py), (300.0, 300.0));
        let (z, (px, _)) = fit(500.0, 500.0, 2000.0, 1000.0);
        assert!(z < 0.25 && px > 0.0);
    }

    #[test]
    fn tools_follow_the_web_shortcuts() {
        assert_eq!(Tool::from_key('B'), Some(Tool::Brush));
        assert_eq!(Tool::from_key('e'), Some(Tool::Eraser));
        assert_eq!(Tool::from_key('g'), Some(Tool::Bucket));
        assert_eq!(Tool::from_key('q'), None);
        for t in [Tool::Brush, Tool::Hand, Tool::EllipseSelect] {
            assert_eq!(Tool::from_id(t.id()), Some(t));
        }
    }

    #[test]
    fn the_brush_size_steps_like_the_web() {
        assert_eq!(step(20.0, 1.0), 25.0);
        assert_eq!(step(20.0, -1.0), 15.0);
        assert_eq!(step(5.0, 1.0), 6.0);
        assert_eq!(step(60.0, 1.0), 70.0);
        assert_eq!(step(10.0, -1.0), 9.0);
    }
}
