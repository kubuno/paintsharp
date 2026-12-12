//! `PageCanvas` - the page being edited: the web editor's page view (`PdfWriterEditorPage.tsx` with its
//! `useCanvasInteractions`), painted with the shared painters (`kubuno_paintsharp_pdfwriter_core::render`) through
//! `GfxSurface` and driven by the shared engine (`kubuno_paintsharp_pdfwriter_core::Editor`).
//!
//! The current page is shown on a gray workspace at the zoom of the view, centred or scrolled (wheel, Shift+wheel,
//! middle button or the hand tool; Ctrl+wheel zooms). Tools: select (move, resize with handles, rubber band,
//! Shift-click), text (typed in place), highlight / underline / strikethrough, sticky note, ink, rectangle,
//! ellipse, line, arrow, stamp and the placement of a drawn signature. Every edit goes through the editor, so undo
//! / redo and the dirty flag are the engine's.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::graphics::{Color, DashStyle, Pen, PointF};
use kubuno_desktop::ui::{Canvas, Rect as UiRect, Size};
use kubuno_desktop::views::component::{Component, Control, ControlCore, EventCx, Keys, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_paintsharp_pdfwriter_common::ids::{fresh_id, now_iso};
use kubuno_paintsharp_pdfwriter_core::annotation::svg_path_bounds;
use kubuno_paintsharp_pdfwriter_core::render::{caret_position, render_annotation, render_annotations, render_page_base, RenderOptions};
use kubuno_paintsharp_pdfwriter_core::{Annotation, Handle, Kind, Order, Rect};

use super::surface::GfxSurface;
use super::Shared;
use crate::Resources;

/// Margin around the page in the workspace (DIP).
const PAD: f64 = 40.0;
const MIN_ZOOM: f64 = 0.1;
const MAX_ZOOM: f64 = 6.0;
/// The size of a resize handle (DIP).
const HANDLE: f32 = 8.0;
const ACCENT: Color = Color::rgb(0x1a, 0x73, 0xe8);

/// What the window shows of the page view and its document.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct CanvasStateEventArgs {
    /// The 0-based current page and the page count.
    pub page: usize,
    pub pages: usize,
    pub zoom: f32,
    pub tool: String,
    pub selected: usize,
    /// The ids of the selection, joined: changes when the selection does.
    pub selection_key: String,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
    /// The editor's revision: changes on every edit.
    pub revision: u64,
    pub editing: bool,
}

/// What the next created element looks like (the ribbon's pickers).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolStyle {
    pub color: String,
    /// The user picked a colour: markup tools then use it instead of their own default.
    pub color_set: bool,
    pub stroke_width: f64,
    pub font_size: f64,
    pub font_family: String,
    pub stamp: String,
}

impl Default for ToolStyle {
    fn default() -> Self {
        Self { color: "#d93025".into(), color_set: false, stroke_width: 2.0, font_size: 14.0, font_family: "Helvetica".into(), stamp: "approved".into() }
    }
}

impl ToolStyle {
    fn text_color(&self) -> &str {
        if self.color_set {
            &self.color
        } else {
            "#000000"
        }
    }

    fn highlight_color(&self) -> &str {
        if self.color_set {
            &self.color
        } else {
            "#ffeb3b"
        }
    }
}

/// A signature waiting to be placed by the next click.
#[derive(Debug, Clone, PartialEq)]
struct PendingSignature {
    path: String,
    color: String,
}

/// A gesture in progress.
enum Drag {
    None,
    /// Scrolling the view: the last pointer position (local).
    Pan { lx: f32, ly: f32 },
    /// Moving the selection: the pointer where the drag began (page points) and the originals.
    Move { start: (f64, f64), orig: Vec<Annotation>, started: bool },
    /// Resizing one element with a handle.
    Resize { orig: Annotation, handle: Handle, started: bool },
    /// Drawing a box or a segment.
    Draw { tool: String, start: (f64, f64), cur: (f64, f64), shift: bool },
    /// Freehand ink: the points so far.
    Ink { points: Vec<(f64, f64)> },
    /// The rubber band: its corners (page points).
    Marquee { start: (f64, f64), cur: (f64, f64), additive: bool },
}

/// The page view (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("PdfWriter")]
#[toolbox(icon = "file-text")]
#[default_event("StateChanged")]
pub struct PageCanvas {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub state_changed: Event<CanvasStateEventArgs>,
    editor: Option<Shared>,
    /// The control's bounds in the window (DIP).
    bounds: UiRect,
    reported: Option<CanvasStateEventArgs>,
    zoom: f64,
    /// The scroll offset of the workspace (DIP), when the page is larger than the view.
    scroll: (f64, f64),
    /// A zoom-to-fit waits for the first paint (the view size is not known before).
    fit_pending: bool,
    tool: String,
    style: ToolStyle,
    drag: Drag,
    /// The element being drawn (shown until the mouse is released).
    draft: Option<Annotation>,
    /// Inline text editing: the element id and the caret (a char index).
    editing: Option<(String, usize)>,
    /// A text box created by the tool is removed again when left empty.
    editing_new: bool,
    pending_signature: Option<PendingSignature>,
    /// The page shown at the last paint: another page starts at the top.
    last_page: usize,
    /// Whether the document was already changed when a new text box was created.
    editing_was_dirty: bool,
    was_dirty_before_place: bool,
}

impl Default for PageCanvas {
    fn default() -> Self {
        Self {
            base: ControlCore::default(),
            state_changed: Event::default(),
            editor: None,
            bounds: UiRect::new(0.0, 0.0, 800.0, 600.0),
            reported: None,
            zoom: 1.0,
            scroll: (0.0, 0.0),
            fit_pending: true,
            tool: "select".into(),
            style: ToolStyle::default(),
            drag: Drag::None,
            draft: None,
            editing: None,
            editing_new: false,
            pending_signature: None,
            last_page: 0,
            editing_was_dirty: false,
            was_dirty_before_place: false,
        }
    }
}

fn dist(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

impl PageCanvas {
    /// Shows `editor`'s document.
    pub fn set_editor(&mut self, editor: Shared) {
        self.editor = Some(editor);
        self.drag = Drag::None;
        self.draft = None;
        self.editing = None;
        self.fit_pending = true;
        self.scroll = (0.0, 0.0);
        self.changed();
    }

    /// Repaints after an external change (the window edited the document, another page was chosen).
    pub fn refresh(&mut self) {
        let gone = match &self.editing {
            Some((id, _)) => !self.with_editor(|e| e.annotation(id).is_some()).unwrap_or(false),
            None => false,
        };
        if gone {
            self.editing = None;
        }
        self.clamp_scroll();
        self.changed();
    }

    pub fn tool(&self) -> &str {
        &self.tool
    }

    pub fn style(&self) -> &ToolStyle {
        &self.style
    }

    pub fn set_style(&mut self, f: impl FnOnce(&mut ToolStyle)) {
        f(&mut self.style);
    }

    /// Sets the active tool (from the ribbon).
    pub fn set_tool(&mut self, tool: &str) {
        self.commit_edit();
        self.tool = tool.to_string();
        if tool != "signature" {
            self.pending_signature = None;
        }
        self.draft = None;
        self.changed();
    }

    /// Gets ready to place a drawn signature with the next click.
    pub fn arm_signature(&mut self, path: String, color: String) {
        self.pending_signature = Some(PendingSignature { path, color });
        self.set_tool("signature");
    }

    fn with_editor<R>(&self, f: impl FnOnce(&mut kubuno_paintsharp_pdfwriter_core::Editor) -> R) -> Option<R> {
        let ed = self.editor.as_ref()?;
        let mut guard = ed.try_borrow_mut().ok()?;
        Some(f(&mut guard))
    }

    // -- View ---------------------------------------------------------------------------------------------------

    fn view_size(&self) -> (f64, f64) {
        (((self.bounds.right - self.bounds.left).max(1.0)) as f64, ((self.bounds.bottom - self.bounds.top).max(1.0)) as f64)
    }

    fn page_size(&self) -> (f64, f64) {
        self.with_editor(|e| e.current_page().display_size()).unwrap_or((595.28, 841.89))
    }

    /// The page's top-left in local coordinates.
    fn origin(&self) -> (f64, f64) {
        let (vw, vh) = self.view_size();
        let (pw, ph) = self.page_size();
        let (cw, ch) = (pw * self.zoom + 2.0 * PAD, ph * self.zoom + 2.0 * PAD);
        let ox = if cw <= vw { (vw - pw * self.zoom) / 2.0 } else { PAD - self.scroll.0 };
        let oy = if ch <= vh { (vh - ph * self.zoom) / 2.0 } else { PAD - self.scroll.1 };
        (ox, oy)
    }

    fn clamp_scroll(&mut self) {
        let (vw, vh) = self.view_size();
        let (pw, ph) = self.page_size();
        let max_x = (pw * self.zoom + 2.0 * PAD - vw).max(0.0);
        let max_y = (ph * self.zoom + 2.0 * PAD - vh).max(0.0);
        self.scroll = (self.scroll.0.clamp(0.0, max_x), self.scroll.1.clamp(0.0, max_y));
    }

    /// A local pointer position as a page point.
    fn to_page(&self, lx: f32, ly: f32) -> (f64, f64) {
        let (ox, oy) = self.origin();
        ((lx as f64 - ox) / self.zoom, (ly as f64 - oy) / self.zoom)
    }

    /// Zooms by `factor` keeping the page point under local `(lx, ly)` where it is.
    fn zoom_around(&mut self, factor: f64, lx: f64, ly: f64) {
        let (px, py) = self.to_page(lx as f32, ly as f32);
        self.zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        // Where the origin has to be for (px, py) to stay under the pointer, as a scroll offset.
        self.scroll = (PAD - (lx - px * self.zoom), PAD - (ly - py * self.zoom));
        self.clamp_scroll();
        self.changed();
    }

    pub fn zoom_in(&mut self) {
        let (vw, vh) = self.view_size();
        self.zoom_around(1.15, vw / 2.0, vh / 2.0);
    }

    pub fn zoom_out(&mut self) {
        let (vw, vh) = self.view_size();
        self.zoom_around(1.0 / 1.15, vw / 2.0, vh / 2.0);
    }

    pub fn zoom_reset(&mut self) {
        let (vw, vh) = self.view_size();
        self.zoom_around(1.0 / self.zoom, vw / 2.0, vh / 2.0);
    }

    pub fn set_zoom_percent(&mut self, percent: f32) {
        let (vw, vh) = self.view_size();
        let target = (percent as f64 / 100.0).clamp(MIN_ZOOM, MAX_ZOOM);
        if (target - self.zoom).abs() > 1e-4 {
            self.zoom_around(target / self.zoom, vw / 2.0, vh / 2.0);
        }
    }

    /// Fits the whole page in the view.
    pub fn zoom_fit(&mut self) {
        let (vw, vh) = self.view_size();
        let (pw, ph) = self.page_size();
        self.zoom = ((vw - 2.0 * PAD) / pw).min((vh - 2.0 * PAD) / ph).clamp(MIN_ZOOM, MAX_ZOOM);
        self.scroll = (0.0, 0.0);
        self.changed();
    }

    /// Fits the page's width.
    pub fn zoom_fit_width(&mut self) {
        let (vw, _) = self.view_size();
        let (pw, _) = self.page_size();
        self.zoom = ((vw - 2.0 * PAD) / pw).clamp(MIN_ZOOM, MAX_ZOOM);
        self.scroll = (0.0, 0.0);
        self.changed();
    }

    fn changed(&mut self) {
        self.invalidate();
        kubuno_desktop::controls::host::request_repaint_after(0);
    }

    // -- Editing ------------------------------------------------------------------------------------------------

    /// Applies the picked colour to the selection (each kind has its own colour field).
    pub fn apply_color_to_selection(&mut self, color: &str) {
        let color = color.to_string();
        let done = self
            .with_editor(|e| {
                e.edit_selected(|a| match a.kind() {
                    Kind::Rect | Kind::Ellipse | Kind::Line | Kind::Arrow => a.set("strokeColor", color.clone()),
                    Kind::Text | Kind::Highlight | Kind::Underline | Kind::Strikethrough | Kind::StickyNote | Kind::Freehand | Kind::Signature | Kind::Stamp => {
                        a.set("color", color.clone())
                    }
                    _ => {}
                })
            })
            .unwrap_or(false);
        if done {
            self.changed();
        }
    }

    pub fn delete_selection(&mut self) {
        self.commit_edit();
        if self.with_editor(|e| e.delete_selected()).unwrap_or(false) {
            self.changed();
        }
    }

    pub fn undo(&mut self) {
        self.commit_edit();
        self.with_editor(|e| e.undo());
        self.changed();
    }

    pub fn redo(&mut self) {
        self.commit_edit();
        self.with_editor(|e| e.redo());
        self.changed();
    }

    /// Adds `a` as the editor does and returns to the select tool, as the web editor does after every placement.
    fn place(&mut self, a: Annotation) {
        self.with_editor(|e| e.add_annotation(a));
        self.tool = "select".into();
        self.draft = None;
    }

    fn new_id() -> String {
        fresh_id()
    }

    fn page_number(&self) -> u32 {
        self.with_editor(|e| e.page_number()).unwrap_or(1)
    }

    /// The element a gesture of `tool` from `start` to `cur` draws.
    fn build_draw(&self, tool: &str, start: (f64, f64), cur: (f64, f64), shift: bool) -> Annotation {
        let id = Self::new_id();
        let now = now_iso();
        let page = self.page_number();
        match tool {
            "line" | "arrow" => {
                let mut end = cur;
                if shift {
                    let ang = (cur.1 - start.1).atan2(cur.0 - start.0);
                    let snapped = (ang / (std::f64::consts::PI / 4.0)).round() * (std::f64::consts::PI / 4.0);
                    let len = dist(start, cur);
                    end = (start.0 + snapped.cos() * len, start.1 + snapped.sin() * len);
                }
                let mut a = Annotation::new_shape(&id, tool, page, start.0, start.1, end.0 - start.0, end.1 - start.1, &self.style.color, &now);
                a.set("strokeWidth", self.style.stroke_width);
                a
            }
            "highlight" | "underline" | "strikethrough" => {
                let color = if tool == "highlight" { self.style.highlight_color().to_string() } else { self.style.color.clone() };
                Annotation::new_markup(&id, tool, page, Rect::from_corners(start, cur), &color, &now)
            }
            _ => {
                let (mut w, mut h) = (cur.0 - start.0, cur.1 - start.1);
                if shift {
                    let s = w.abs().max(h.abs());
                    w = if w < 0.0 { -s } else { s };
                    h = if h < 0.0 { -s } else { s };
                }
                let r = Rect::from_corners(start, (start.0 + w, start.1 + h));
                let mut a = Annotation::new_shape(&id, tool, page, r.x, r.y, r.w, r.h, &self.style.color, &now);
                a.set("strokeWidth", self.style.stroke_width);
                a
            }
        }
    }

    // -- Inline text editing --------------------------------------------------------------------------------------

    fn start_edit(&mut self, id: &str, is_new: bool) {
        let Some(len) = self.with_editor(|e| {
            e.select_only(Some(id));
            if !is_new {
                e.checkpoint();
            }
            e.annotation(id).and_then(|a| a.string("content").map(|c| c.chars().count()))
        }) else {
            return;
        };
        self.editing = Some((id.to_string(), len.unwrap_or(0)));
        if is_new {
            // `place` already added the box: it is the one history step to take back when the box stays empty.
            self.editing_was_dirty = self.was_dirty_before_place;
        }
        self.editing_new = is_new;
        self.changed();
    }

    fn commit_edit(&mut self) {
        let Some((id, _)) = self.editing.take() else { return };
        if self.editing_new {
            // A new text box left empty is not kept.
            let empty = self.with_editor(|e| e.annotation(&id).is_none_or(|a| a.string("content").unwrap_or("").is_empty())).unwrap_or(false);
            if empty {
                let was_dirty = self.editing_was_dirty;
                self.with_editor(|e| {
                    e.discard_last_step();
                    e.select_only(None);
                    e.dirty = was_dirty;
                });
            }
        }
        self.editing_new = false;
        self.changed();
    }

    fn edit_content(&self) -> Option<String> {
        let (id, _) = self.editing.as_ref()?;
        self.with_editor(|e| e.annotation(id).map(|a| a.string("content").unwrap_or("").to_string()))?
    }

    fn write_content(&mut self, text: &str) {
        if let Some((id, _)) = self.editing.clone() {
            let text = text.to_string();
            self.with_editor(|e| {
                if let Some(a) = e.annotation_mut(&id) {
                    a.set("content", text);
                }
                e.dirty = true;
                e.revision += 1;
            });
        }
    }

    fn edit_char(&mut self, c: char) {
        let Some((_, caret)) = self.editing.clone() else { return };
        let mut chars: Vec<char> = self.edit_content().unwrap_or_default().chars().collect();
        let caret = caret.min(chars.len());
        chars.insert(caret, c);
        self.write_content(&chars.iter().collect::<String>());
        self.set_caret(caret + 1);
    }

    /// Handles a key while editing; `true` when it was used.
    fn edit_key(&mut self, key: u16) -> bool {
        use kubuno_desktop::controls::host::vk;
        let Some((_, caret)) = self.editing.clone() else { return false };
        let mut chars: Vec<char> = self.edit_content().unwrap_or_default().chars().collect();
        let caret = caret.min(chars.len());
        match key {
            k if k == vk::ESCAPE => {
                self.commit_edit();
                return true;
            }
            k if k == vk::ENTER => {
                chars.insert(caret, '\n');
                self.write_content(&chars.iter().collect::<String>());
                self.set_caret(caret + 1);
            }
            k if k == vk::LEFT => self.set_caret(caret.saturating_sub(1)),
            k if k == vk::RIGHT => self.set_caret((caret + 1).min(chars.len())),
            k if k == vk::HOME => self.set_caret(0),
            k if k == vk::END => self.set_caret(chars.len()),
            k if k == vk::BACK => {
                if caret > 0 {
                    chars.remove(caret - 1);
                    self.write_content(&chars.iter().collect::<String>());
                    self.set_caret(caret - 1);
                }
            }
            k if k == vk::DELETE => {
                if caret < chars.len() {
                    chars.remove(caret);
                    self.write_content(&chars.iter().collect::<String>());
                }
            }
            _ => return false,
        }
        self.changed();
        true
    }

    fn set_caret(&mut self, caret: usize) {
        if let Some((_, cr)) = self.editing.as_mut() {
            *cr = caret;
        }
    }

    // -- State report --------------------------------------------------------------------------------------------

    fn state_args(&self) -> CanvasStateEventArgs {
        let base = CanvasStateEventArgs { zoom: (self.zoom * 100.0) as f32, tool: self.tool.clone(), editing: self.editing.is_some(), ..Default::default() };
        self.with_editor(|e| CanvasStateEventArgs {
            page: e.page,
            pages: e.doc.pages.len(),
            selected: e.selection.len(),
            selection_key: e.selection.join(","),
            can_undo: e.can_undo(),
            can_redo: e.can_redo(),
            dirty: e.dirty,
            revision: e.revision,
            ..base.clone()
        })
        .unwrap_or(base)
    }

    // -- Painting -----------------------------------------------------------------------------------------------

    fn paint_page(&mut self, e: &mut PaintEventCx<'_>) {
        let Some(ed) = self.editor.clone() else { return };
        let Ok(editor) = ed.try_borrow() else { return };
        let g = e.graphics();
        g.intersect_clip(self.bounds);
        let (ox, oy) = self.origin();
        let (abs_x, abs_y) = (self.bounds.left + ox as f32, self.bounds.top + oy as f32);
        let z = self.zoom as f32;
        let page = editor.current_page();
        let (pw, ph) = page.display_size();
        let page_rect = UiRect::new(abs_x, abs_y, abs_x + pw as f32 * z, abs_y + ph as f32 * z);
        // The sheet and its shadow.
        g.fill_rectangle(Color::argb(40, 0, 0, 0), UiRect::new(page_rect.left + 3.0, page_rect.top + 3.0, page_rect.right + 3.0, page_rect.bottom + 3.0));
        let note = Resources::source_note().replace("{n}", &page.source_index.map_or(0, |i| i + 1).to_string());
        let hide = self.editing.as_ref().filter(|_| false).map(|(id, _)| id.as_str());
        let opts = RenderOptions { hide, source_note: &note };
        {
            let mut s = GfxSurface::new(g, abs_x, abs_y, z);
            render_page_base(&mut s, page, &opts);
            render_annotations(&mut s, page, &opts);
            if let Some(d) = &self.draft {
                render_annotation(&mut s, d);
            }
            if let Drag::Ink { points } = &self.drag {
                let ink = Annotation::new_freehand("draft", 1, points, &self.style.color, self.style.stroke_width, "");
                render_annotation(&mut s, &ink);
            }
        }
        g.draw_rectangle(&Pen::new(Color::argb(60, 0, 0, 0), 1.0), page_rect);

        // The selection: a frame and, for one element, its handles.
        let to_screen = |p: (f64, f64)| PointF::new(abs_x + p.0 as f32 * z, abs_y + p.1 as f32 * z);
        let frame_pen = Pen::new(ACCENT, 1.0).with_dash(DashStyle::Dash);
        for a in editor.selected() {
            let b = a.bbox();
            let rot = a.rotation();
            let c = b.center();
            let corners = [(b.x, b.y), (b.x + b.w, b.y), (b.x + b.w, b.y + b.h), (b.x, b.y + b.h)];
            let rotated: Vec<PointF> = corners
                .iter()
                .map(|p| {
                    if rot == 0.0 || a.kind().is_segment() {
                        to_screen(*p)
                    } else {
                        let (s, co) = rot.to_radians().sin_cos();
                        let (dx, dy) = (p.0 - c.0, p.1 - c.1);
                        to_screen((c.0 + dx * co - dy * s, c.1 + dx * s + dy * co))
                    }
                })
                .collect();
            if !a.kind().is_segment() {
                g.draw_polygon(&frame_pen, &rotated);
            }
        }
        if editor.selection.len() == 1 {
            if let Some(a) = editor.selected().first() {
                for (_, p) in a.handle_points() {
                    let sp = to_screen(p);
                    let r = UiRect::new(sp.x - HANDLE / 2.0, sp.y - HANDLE / 2.0, sp.x + HANDLE / 2.0, sp.y + HANDLE / 2.0);
                    g.fill_rectangle(Color::WHITE, r);
                    g.draw_rectangle(&Pen::new(ACCENT, 1.5), r);
                }
            }
        }
        // The text being edited: its frame and the caret.
        if let Some((id, caret)) = &self.editing {
            if let Some(a) = editor.annotation(id) {
                let b = a.bbox();
                let tl = to_screen((b.x, b.y));
                let br = to_screen((b.x + b.w, b.y + b.h));
                g.draw_rectangle(&Pen::new(ACCENT, 1.0).with_dash(DashStyle::Dot), UiRect::new(tl.x, tl.y, br.x, br.y));
                let mut s = GfxSurface::new(g, abs_x, abs_y, z);
                let (cx, cy, ch) = caret_position(&mut s, a, *caret);
                let (p0, p1) = (to_screen((cx, cy)), to_screen((cx, cy + ch)));
                g.draw_line(&Pen::new(ACCENT, 1.5), p0, p1);
            }
        }
        if let Drag::Marquee { start, cur, .. } = &self.drag {
            let (a, b) = (to_screen(*start), to_screen(*cur));
            let r = UiRect::new(a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y));
            g.fill_rectangle(Color::argb(30, 0x1a, 0x73, 0xe8), r);
            g.draw_rectangle(&Pen::new(ACCENT, 1.0), r);
        }
        // Scroll indicators.
        let (vw, vh) = self.view_size();
        let (cw, ch) = (pw * self.zoom + 2.0 * PAD, ph * self.zoom + 2.0 * PAD);
        let thumb = Color::argb(110, 90, 90, 90);
        if ch > vh {
            let (th, ty) = ((vh / ch * vh).max(24.0), self.scroll.1 / (ch - vh) * (vh - (vh / ch * vh).max(24.0)));
            g.fill_rounded_rectangle(thumb, UiRect::new(self.bounds.right - 8.0, self.bounds.top + ty as f32 + 2.0, self.bounds.right - 3.0, self.bounds.top + (ty + th) as f32 - 2.0), 2.5);
        }
        if cw > vw {
            let (tw, tx) = ((vw / cw * vw).max(24.0), self.scroll.0 / (cw - vw) * (vw - (vw / cw * vw).max(24.0)));
            g.fill_rounded_rectangle(thumb, UiRect::new(self.bounds.left + tx as f32 + 2.0, self.bounds.bottom - 8.0, self.bounds.left + (tx + tw) as f32 - 2.0, self.bounds.bottom - 3.0), 2.5);
        }
    }
}

impl Control for PageCanvas {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 800.0, height: 600.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        {
            let c = e.canvas();
            let t = c.theme();
            c.fill_rounded(&self.bounds, 0.0, &t.surface_2);
        }
        if self.fit_pending && self.editor.is_some() && self.bounds.right - self.bounds.left > 100.0 {
            self.fit_pending = false;
            self.zoom_fit();
        }
        let page = self.with_editor(|ed| ed.page).unwrap_or(0);
        if page != self.last_page {
            self.last_page = page;
            self.scroll = (0.0, 0.0);
        }
        self.clamp_scroll();
        self.paint_page(e);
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
        let (x, y, notches, mods) = (e.args().x as f64, e.args().y as f64, e.args().delta as f64, e.args().mods);
        if mods.ctrl {
            self.zoom_around(1.1f64.powf(notches), x, y);
        } else if mods.shift {
            self.scroll.0 -= notches * 60.0;
            self.clamp_scroll();
            self.changed();
        } else {
            self.scroll.1 -= notches * 60.0;
            self.clamp_scroll();
            self.changed();
        }
        e.raise(&*self, "OnMouseWheel");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.focus();
        let (lx, ly) = (e.args().x, e.args().y);
        let button = e.args().button;
        let mods = e.args().mods;
        let clicks = e.args().clicks;
        if button == MouseButton::Middle {
            self.drag = Drag::Pan { lx, ly };
            e.raise(&*self, "OnMouseDown");
            return;
        }
        if button != MouseButton::Left || self.editor.is_none() {
            e.raise(&*self, "OnMouseDown");
            return;
        }
        let p = self.to_page(lx, ly);
        let tol = 4.0 / self.zoom;
        // A click away from the text being edited commits it.
        if let Some((id, _)) = self.editing.clone() {
            let inside = self.with_editor(|ed| ed.annotation(&id).is_some_and(|a| a.hit(p, 0.0))).unwrap_or(false);
            if inside {
                e.raise(&*self, "OnMouseDown");
                return;
            }
            self.commit_edit();
        }
        match self.tool.clone().as_str() {
            "hand" => self.drag = Drag::Pan { lx, ly },
            "freehand" => self.drag = Drag::Ink { points: vec![p] },
            t @ ("rect" | "ellipse" | "line" | "arrow" | "highlight" | "underline" | "strikethrough") => {
                self.drag = Drag::Draw { tool: t.to_string(), start: p, cur: p, shift: mods.shift };
            }
            "text" => {
                let id = Self::new_id();
                let a = Annotation::new_text(&id, self.page_number(), p.0, p.1, "", self.style.font_size, &self.style.font_family, self.style.text_color(), &now_iso());
                self.place(a);
                self.start_edit(&id, true);
            }
            "sticky" => {
                let a = Annotation::new_sticky(&Self::new_id(), self.page_number(), p.0, p.1, &now_iso());
                self.place(a);
            }
            "stamp" => {
                let custom = (self.style.stamp == "custom").then_some(("STAMP", self.style.color.as_str()));
                let a = Annotation::new_stamp(&Self::new_id(), self.page_number(), p.0 - 80.0, p.1 - 20.0, &self.style.stamp, custom, &now_iso());
                self.place(a);
            }
            "signature" => {
                if let Some(sig) = self.pending_signature.take() {
                    let (pw, _) = self.page_size();
                    let w = (pw * 0.4).min(200.0);
                    let ratio = svg_path_bounds(&sig.path).map_or(0.35, |b| b.h / b.w);
                    let h = (w * ratio).max(20.0);
                    let a = Annotation::new_signature(&Self::new_id(), self.page_number(), p.0 - w / 2.0, p.1 - h / 2.0, w, h, &sig.path, &sig.color, &now_iso());
                    self.place(a);
                }
            }
            _ => self.select_press(p, tol, clicks, mods.shift, lx, ly),
        }
        self.changed();
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let (lx, ly) = (e.args().x, e.args().y);
        if !matches!(e.args().button, MouseButton::Left | MouseButton::Middle) {
            if !matches!(self.drag, Drag::None) {
                self.drag = Drag::None;
            }
            e.raise(&*self, "OnMouseMove");
            return;
        }
        let p = self.to_page(lx, ly);
        let shift = e.args().mods.shift;
        let zoom = self.zoom;
        match &mut self.drag {
            Drag::Pan { lx: ox, ly: oy } => {
                let (dx, dy) = ((lx - *ox) as f64, (ly - *oy) as f64);
                *ox = lx;
                *oy = ly;
                self.scroll.0 -= dx;
                self.scroll.1 -= dy;
                self.clamp_scroll();
                self.changed();
            }
            Drag::Ink { points } => {
                if points.last().is_none_or(|l| dist(*l, p) * zoom > 1.5) {
                    points.push(p);
                    self.changed();
                }
            }
            Drag::Draw { cur, shift: s, .. } => {
                *cur = p;
                *s = shift;
                let Drag::Draw { tool, start, cur, shift } = &self.drag else { return };
                self.draft = Some(self.build_draw(tool, *start, *cur, *shift));
                self.changed();
            }
            Drag::Marquee { cur, .. } => {
                *cur = p;
                self.changed();
            }
            Drag::Move { start, orig, started } => {
                let (mut dx, mut dy) = (p.0 - start.0, p.1 - start.1);
                if !*started && dist(p, *start) * zoom < 3.0 {
                    e.raise(&*self, "OnMouseMove");
                    return;
                }
                if shift {
                    if dx.abs() > dy.abs() {
                        dy = 0.0;
                    } else {
                        dx = 0.0;
                    }
                }
                let first = !*started;
                *started = true;
                let moved: Vec<Annotation> = orig
                    .iter()
                    .map(|a| {
                        let mut m = a.clone();
                        m.translate(dx, dy);
                        m
                    })
                    .collect();
                self.with_editor(|ed| {
                    if first {
                        ed.checkpoint();
                    }
                    for m in moved {
                        ed.replace(m);
                    }
                });
                self.changed();
            }
            Drag::Resize { orig, handle, started } => {
                let (orig, handle) = (orig.clone(), *handle);
                let first = !*started;
                *started = true;
                self.with_editor(|ed| {
                    if first {
                        ed.checkpoint();
                    }
                    ed.resize_from(&orig, handle, p, shift);
                });
                self.changed();
            }
            Drag::None => {}
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let drag = std::mem::replace(&mut self.drag, Drag::None);
        match drag {
            Drag::Draw { tool, start, cur, shift } => {
                self.draft = None;
                let moved = (cur.0 - start.0).abs() > 3.0 || (cur.1 - start.1).abs() > 3.0;
                if moved {
                    let a = self.build_draw(&tool, start, cur, shift);
                    self.place(a);
                }
            }
            Drag::Ink { points } => {
                if points.len() > 2 {
                    let a = Annotation::new_freehand(&Self::new_id(), self.page_number(), &points, &self.style.color, self.style.stroke_width, &now_iso());
                    self.with_editor(|ed| ed.add_annotation(a));
                }
            }
            Drag::Marquee { start, cur, additive } => {
                let r = Rect::from_corners(start, cur);
                if r.w > 2.0 || r.h > 2.0 {
                    self.with_editor(|ed| ed.select_in_rect(r, additive));
                }
            }
            Drag::Move { .. } | Drag::Resize { .. } | Drag::Pan { .. } | Drag::None => {}
        }
        self.changed();
        e.raise(&*self, "OnMouseUp");
    }

    fn cursor_at(&self, _x: f32, _y: f32) -> Option<kubuno_desktop::controls::host::Cursor> {
        use kubuno_desktop::controls::host::Cursor as C;
        Some(match self.tool.as_str() {
            "hand" => C::Hand,
            "select" => C::Arrow,
            _ => C::Crosshair,
        })
    }

    fn is_input_key(&self, key: Keys) -> bool {
        use kubuno_desktop::controls::host::vk;
        if self.editing.is_some() {
            return [vk::DELETE, vk::BACK, vk::ESCAPE, vk::ENTER, vk::LEFT, vk::RIGHT, vk::HOME, vk::END].contains(&key.key.0);
        }
        [vk::LEFT, vk::RIGHT, vk::UP, vk::DOWN, vk::ESCAPE, vk::PAGE_UP, vk::PAGE_DOWN].contains(&key.key.0)
    }

    fn on_key_down(&mut self, e: &mut EventCx<'_, KeyEventArgs>) {
        use kubuno_desktop::controls::host::vk;
        let key = e.args().key.0;
        let mods = e.args().mods;
        if self.editing.is_some() {
            if self.edit_key(key) {
                e.args_mut().handled = true;
                e.args_mut().suppress_key_press = true;
            }
            e.raise(&*self, "OnKeyDown");
            return;
        }
        let mut used = true;
        let step = if mods.shift { 10.0 } else { 1.0 };
        match key {
            k if k == vk::ESCAPE => {
                self.pending_signature = None;
                self.drag = Drag::None;
                self.draft = None;
                self.with_editor(|ed| ed.select_only(None));
                self.tool = "select".into();
            }
            k if k == vk::LEFT => used = self.with_editor(|ed| ed.nudge(-step, 0.0)).unwrap_or(false),
            k if k == vk::RIGHT => used = self.with_editor(|ed| ed.nudge(step, 0.0)).unwrap_or(false),
            k if k == vk::UP => used = self.with_editor(|ed| ed.nudge(0.0, -step)).unwrap_or(false),
            k if k == vk::DOWN => used = self.with_editor(|ed| ed.nudge(0.0, step)).unwrap_or(false),
            k if k == vk::PAGE_UP => {
                self.with_editor(|ed| {
                    let p = ed.page.saturating_sub(1);
                    ed.set_page(p);
                });
                self.fit_pending = true;
            }
            k if k == vk::PAGE_DOWN => {
                self.with_editor(|ed| {
                    let p = ed.page + 1;
                    ed.set_page(p);
                });
                self.fit_pending = true;
            }
            k if mods.ctrl && k == vk::letter('A') => {
                self.with_editor(|ed| ed.select_all());
            }
            k if mods.ctrl && k == vk::letter('C') => {
                self.with_editor(|ed| ed.copy_selection());
            }
            k if mods.ctrl && k == vk::letter('X') => {
                self.with_editor(|ed| ed.cut_selection());
            }
            k if mods.ctrl && k == vk::letter('V') => {
                self.with_editor(|ed| ed.paste(fresh_id));
            }
            k if mods.ctrl && k == vk::letter('D') => {
                self.with_editor(|ed| ed.duplicate_selected(fresh_id));
            }
            k if mods.ctrl && (k == 0xBB || k == 0x6B) => self.zoom_in(),
            k if mods.ctrl && (k == 0xBD || k == 0x6D) => self.zoom_out(),
            k if mods.ctrl && k == vk::digit(0) => self.zoom_fit(),
            _ => used = false,
        }
        if used {
            e.args_mut().handled = true;
            self.changed();
        }
        e.raise(&*self, "OnKeyDown");
    }

    fn on_key_press(&mut self, e: &mut EventCx<'_, KeyPressEventArgs>) {
        let c = e.args().key_char;
        if self.editing.is_some() && !c.is_control() {
            self.edit_char(c);
            e.args_mut().handled = true;
            self.changed();
        }
        e.raise(&*self, "OnKeyPress");
    }
}

impl PageCanvas {
    /// A press of the select tool: a handle of the single selection, an element (Shift toggles), else a rubber band.
    fn select_press(&mut self, p: (f64, f64), tol: f64, clicks: u8, shift: bool, _lx: f32, _ly: f32) {
        let handle_hit = self.with_editor(|ed| {
            if ed.selection.len() != 1 {
                return None;
            }
            let a = ed.selected().first().map(|a| (*a).clone())?;
            let h = a.hit_handle(p, 8.0 / self.zoom)?;
            Some((a, h))
        });
        if let Some(Some((orig, handle))) = handle_hit {
            self.drag = Drag::Resize { orig, handle, started: false };
            return;
        }
        let hit = self.with_editor(|ed| ed.hit_test(p, tol)).flatten();
        match hit {
            Some(id) => {
                if shift {
                    self.with_editor(|ed| ed.toggle_selection(&id));
                    return;
                }
                // Double-click a text box: type in place.
                if clicks >= 2 {
                    let is_text = self.with_editor(|ed| ed.annotation(&id).is_some_and(|a| a.kind() == Kind::Text)).unwrap_or(false);
                    if is_text {
                        self.start_edit(&id, false);
                        return;
                    }
                }
                // Grabbing a selected element keeps a multi-selection; otherwise it becomes the selection.
                let keep = self.with_editor(|ed| ed.is_selected(&id) && ed.selection.len() > 1).unwrap_or(false);
                if !keep {
                    self.with_editor(|ed| ed.select_only(Some(&id)));
                }
                let orig: Vec<Annotation> = self.with_editor(|ed| ed.selected().into_iter().cloned().collect()).unwrap_or_default();
                self.drag = Drag::Move { start: p, orig, started: false };
            }
            None => {
                if !shift {
                    self.with_editor(|ed| ed.select_only(None));
                }
                self.drag = Drag::Marquee { start: p, cur: p, additive: shift };
            }
        }
    }

    /// Brings the selection to the front / back from the ribbon.
    pub fn reorder_selection(&mut self, mode: Order) {
        if self.with_editor(|ed| ed.reorder_selected(mode)).unwrap_or(false) {
            self.changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_pdfwriter_common::files::new_document;
    use kubuno_paintsharp_pdfwriter_core::Editor;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn canvas() -> PageCanvas {
        let mut c = PageCanvas::default();
        c.set_editor(Rc::new(RefCell::new(Editor::new(new_document("T")))));
        c
    }

    #[test]
    fn the_view_maps_pointer_to_page_points_and_back() {
        let mut c = canvas();
        c.zoom = 2.0;
        let (ox, oy) = c.origin();
        let p = c.to_page(ox as f32 + 100.0, oy as f32 + 50.0);
        assert!((p.0 - 50.0).abs() < 1e-6 && (p.1 - 25.0).abs() < 1e-6);
    }

    #[test]
    fn zooming_around_a_point_keeps_it_still() {
        let mut c = canvas();
        c.zoom = 3.0;
        c.scroll = (200.0, 300.0);
        let before = c.to_page(300.0, 250.0);
        c.zoom_around(1.2, 300.0, 250.0);
        let after = c.to_page(300.0, 250.0);
        assert!((before.0 - after.0).abs() < 1e-6 && (before.1 - after.1).abs() < 1e-6, "{before:?} {after:?}");
        assert!(c.zoom > 3.0);
    }

    #[test]
    fn zoom_is_clamped_and_fit_shows_the_whole_page() {
        let mut c = canvas();
        for _ in 0..80 {
            c.zoom_in();
        }
        assert_eq!(c.zoom, MAX_ZOOM);
        c.zoom_fit();
        let (vw, vh) = c.view_size();
        let (pw, ph) = c.page_size();
        assert!(pw * c.zoom + 2.0 * PAD <= vw + 1e-6 && ph * c.zoom + 2.0 * PAD <= vh + 1e-6);
        c.set_zoom_percent(50.0);
        assert!((c.zoom - 0.5).abs() < 1e-6);
    }

    #[test]
    fn drawing_gestures_build_the_web_defaults() {
        let c = canvas();
        let r = c.build_draw("rect", (100.0, 80.0), (60.0, 120.0), false);
        assert_eq!((r.base.x, r.base.y, r.width(), r.height()), (60.0, 80.0, 40.0, 40.0));
        let sq = c.build_draw("ellipse", (0.0, 0.0), (30.0, 10.0), true);
        assert_eq!((sq.width(), sq.height()), (30.0, 30.0));
        let l = c.build_draw("line", (10.0, 10.0), (20.0, 14.0), false);
        assert_eq!((l.width(), l.height()), (10.0, 4.0));
        let snapped = c.build_draw("arrow", (0.0, 0.0), (100.0, 3.0), true);
        assert!(snapped.height().abs() < 1e-9, "Shift snaps to a multiple of 45 degrees");
        let hl = c.build_draw("highlight", (0.0, 0.0), (50.0, 10.0), false);
        assert_eq!(hl.string("color"), Some("#ffeb3b"));
        assert_eq!(hl.num("opacity"), Some(0.4));
    }

    #[test]
    fn a_picked_colour_applies_to_the_selected_kinds_fields() {
        let mut c = canvas();
        let rect = c.build_draw("rect", (0.0, 0.0), (20.0, 20.0), false);
        let text = Annotation::new_text("t", 1, 50.0, 50.0, "x", 14.0, "Helvetica", "#000000", "");
        c.with_editor(|e| {
            e.add_annotation(rect);
            e.add_annotation(text);
            e.select_all();
        });
        c.apply_color_to_selection("#00ff00");
        c.with_editor(|e| {
            assert_eq!(e.current_page().annotations[0].string("strokeColor"), Some("#00ff00"));
            assert_eq!(e.current_page().annotations[1].string("color"), Some("#00ff00"));
        });
    }

    #[test]
    fn typing_in_a_new_text_box_edits_in_place_and_an_empty_one_is_dropped() {
        use kubuno_desktop::controls::host::vk;
        let mut c = canvas();
        c.set_tool("text");
        let id = "typed".to_string();
        let a = Annotation::new_text(&id, 1, 10.0, 10.0, "", 14.0, "Helvetica", "#000000", "");
        c.place(a);
        c.start_edit(&id, true);
        for ch in "Hello".chars() {
            c.edit_char(ch);
        }
        assert!(c.edit_key(vk::BACK));
        assert!(c.edit_key(vk::LEFT));
        c.edit_char('!');
        c.commit_edit();
        let content = c.with_editor(|e| e.annotation(&id).and_then(|a| a.string("content").map(str::to_string))).flatten();
        assert_eq!(content.as_deref(), Some("Hel!l"));
        // An empty new box vanishes, leaving no history behind.
        let id2 = "empty".to_string();
        c.place(Annotation::new_text(&id2, 1, 10.0, 10.0, "", 14.0, "Helvetica", "#000000", ""));
        c.start_edit(&id2, true);
        c.commit_edit();
        assert!(c.with_editor(|e| e.annotation(&id2).is_none()).unwrap_or(false));
    }

    #[test]
    fn the_state_report_follows_the_editor() {
        let mut c = canvas();
        let s0 = c.state_args();
        assert_eq!((s0.pages, s0.selected, s0.can_undo, s0.dirty), (1, 0, false, false));
        let r = c.build_draw("rect", (0.0, 0.0), (20.0, 20.0), false);
        c.place(r);
        let s1 = c.state_args();
        assert_eq!((s1.selected, s1.can_undo, s1.dirty), (1, true, true));
        assert_ne!(s0, s1);
    }
}
