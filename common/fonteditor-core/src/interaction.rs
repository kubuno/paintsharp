//! The glyph editing session: the tools, the selection, the pointer gestures and the glyph commands, ported
//! from `FontEditorPage.tsx`, `useHitTesting.ts` and `useGlyphOps.ts`.
//!
//! A window owns one [`FontSession`] (shared by its controls); the canvas control forwards the pointer and the
//! keys to it in canvas pixels and paints it through [`crate::render`]. Every edit is one undo step: a drag is
//! a [`crate::history::Gesture`] that is finished on release.

use std::collections::BTreeSet;

use crate::geometry::{
    closest_on_segment, contours_bounds, default_advance, dist_to_segment, ellipse_contour, flatten_contour, point_in_polygon, rect_contour,
    reverse_contour, simplify_contour, smooth_contour, offset_contours, split_segment, Contour,
};
use crate::history::{FontEditor, Gesture, Scope};
use crate::model::{FontData, FontGlyph, FontKernPair, FontPoint};
use crate::render::{CanvasScene, Guide, GuideLabels, MetricKey, View};

/// The tools of the rail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Node,
    Pen,
    Pencil,
    Rect,
    Ellipse,
    Hand,
    Zoom,
}

impl Tool {
    /// The tool of a shortcut letter (V A P N R E H Z, as the web).
    pub fn from_key(c: char) -> Option<Tool> {
        Some(match c.to_ascii_lowercase() {
            'v' => Tool::Select,
            'a' => Tool::Node,
            'p' => Tool::Pen,
            'n' => Tool::Pencil,
            'r' => Tool::Rect,
            'e' => Tool::Ellipse,
            'h' => Tool::Hand,
            'z' => Tool::Zoom,
            _ => return None,
        })
    }
}

/// The modifier keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// A key the session understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Escape,
    Enter,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Char(char),
}

/// Which handle of a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    In,
    Out,
}

/// The pointer buttons the canvas uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
}

/// The side the flip or the rotation goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

enum Drag {
    Pan { sx: f64, sy: f64, orig: View },
    PenHandle { index: usize },
    Advance { gesture: Gesture },
    Metric { key: MetricKey, gesture: Gesture },
    MovePoints { start: (f64, f64), orig: FontGlyph, keys: Vec<(usize, usize)>, gesture: Gesture },
    MoveContours { start: (f64, f64), orig: FontGlyph, idxs: Vec<usize>, gesture: Gesture },
    Handle { ci: usize, pi: usize, side: Side, mirrored: bool, orig: FontGlyph, gesture: Gesture },
    Shape { x0: f64, y0: f64 },
    Marquee { x0: f64, y0: f64 },
    Pencil,
}

/// What the status line and the panels need to know.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionInfo {
    pub cp: Option<u32>,
    pub contours: usize,
    pub selected: usize,
    pub zoom_percent: f64,
    pub can_undo: bool,
    pub can_redo: bool,
    pub dirty: bool,
    pub drawn: u32,
}

/// The editing session of one font.
pub struct FontSession {
    pub editor: FontEditor,
    /// The glyph being edited; `None` shows the overview.
    pub cp: Option<u32>,
    pub tool: Tool,
    pub view: View,
    pub selected_contours: BTreeSet<usize>,
    pub selected_points: BTreeSet<(usize, usize)>,
    pub pen: Option<Vec<FontPoint>>,
    pub pen_mouse: Option<(f64, f64)>,
    pub marquee: Option<(f64, f64, f64, f64)>,
    pub shape_draft: Option<(f64, f64, f64, f64)>,
    pub pencil: Option<Vec<(f64, f64)>>,
    pub show_fill: bool,
    pub show_grid: bool,
    pub snap: bool,
    pub hot_guide: Option<Guide>,
    /// The canvas size in pixels.
    pub size: (f64, f64),
    pub clipboard: Vec<Contour>,
    pub labels: GuideLabels,
    drag: Option<Drag>,
}

fn clone_glyph_or_new(font: &FontData, cp: u32) -> FontGlyph {
    font.glyph(cp).cloned().unwrap_or_else(|| FontGlyph::new(cp, default_advance(font, cp)))
}

fn move_point(p: &mut FontPoint, dx: f64, dy: f64) {
    p.x += dx;
    p.y += dy;
    if let Some(h) = p.h_in.as_mut() {
        h[0] += dx;
        h[1] += dy;
    }
    if let Some(h) = p.h_out.as_mut() {
        h[0] += dx;
        h[1] += dy;
    }
}

impl FontSession {
    pub fn new(font: FontData) -> Self {
        Self {
            editor: FontEditor::new(font),
            cp: None,
            tool: Tool::Select,
            view: View::default(),
            selected_contours: BTreeSet::new(),
            selected_points: BTreeSet::new(),
            pen: None,
            pen_mouse: None,
            marquee: None,
            shape_draft: None,
            pencil: None,
            show_fill: true,
            show_grid: false,
            snap: true,
            hot_guide: None,
            size: (800.0, 600.0),
            clipboard: Vec::new(),
            labels: GuideLabels::default(),
            drag: None,
        }
    }

    pub fn font(&self) -> &FontData {
        self.editor.font()
    }

    /// The scene the renderer draws, for the open glyph.
    pub fn scene(&self) -> Option<CanvasScene<'_>> {
        let cp = self.cp?;
        Some(CanvasScene {
            font: self.editor.font(),
            cp,
            view: self.view,
            width: self.size.0,
            height: self.size.1,
            tool: self.tool,
            selected_contours: &self.selected_contours,
            selected_points: &self.selected_points,
            show_fill: self.show_fill,
            show_grid: self.show_grid,
            hot_guide: self.hot_guide,
            pen: self.pen.as_deref(),
            pen_mouse: self.pen_mouse,
            pencil: self.pencil.as_deref(),
            shape_draft: self.shape_draft,
            marquee: self.marquee,
            labels: &self.labels,
        })
    }

    pub fn info(&self) -> SessionInfo {
        let g = self.cp.and_then(|cp| self.font().glyph(cp));
        SessionInfo {
            cp: self.cp,
            contours: g.map_or(0, |g| g.contours.len()),
            selected: if self.selected_points.is_empty() { self.selected_contours.len() } else { self.selected_points.len() },
            zoom_percent: (self.view.zoom * 100.0).round(),
            can_undo: self.editor.can_undo(),
            can_redo: self.editor.can_redo(),
            dirty: self.editor.is_dirty(),
            drawn: crate::geometry::count_drawn_glyphs(self.font()),
        }
    }

    /// The advance of the open glyph (the default one when it is not created yet).
    pub fn advance(&self) -> f64 {
        match self.cp {
            Some(cp) => self.font().glyph(cp).map_or_else(|| default_advance(self.font(), cp), |g| g.advance),
            None => 600.0,
        }
    }

    pub fn glyph(&self) -> Option<&FontGlyph> {
        self.cp.and_then(|cp| self.font().glyph(cp))
    }

    // ── Opening, view ──────────────────────────────────────────────────────────

    /// Opens glyph `cp` in the editor, fitted to the canvas.
    pub fn open_glyph(&mut self, cp: u32) {
        self.cp = Some(cp);
        self.clear_selection();
        self.cancel_pen();
        self.drag = None;
        self.fit();
    }

    /// Back to the overview.
    pub fn close_glyph(&mut self) {
        self.cp = None;
        self.clear_selection();
        self.cancel_pen();
        self.drag = None;
    }

    pub fn fit(&mut self) {
        self.view = View::fit(self.editor.font(), self.advance(), self.size.0, self.size.1);
    }

    pub fn zoom_by(&mut self, factor: f64) {
        self.view.zoom_at(self.size.0 / 2.0, self.size.1 / 2.0, factor);
    }

    /// Replaces the document.
    pub fn load(&mut self, font: FontData) {
        self.editor.replace(font);
        self.cp = None;
        self.clear_selection();
        self.cancel_pen();
        self.drag = None;
    }

    pub fn clear_selection(&mut self) {
        self.selected_contours.clear();
        self.selected_points.clear();
    }

    fn cancel_pen(&mut self) {
        self.pen = None;
        self.pen_mouse = None;
        self.pencil = None;
        self.shape_draft = None;
        self.marquee = None;
    }

    /// Switches tool; a tool other than the pen drops the pen in progress.
    pub fn set_tool(&mut self, tool: Tool) {
        if tool != Tool::Pen {
            self.pen = None;
            self.pen_mouse = None;
        }
        self.pencil = None;
        self.tool = tool;
    }

    // ── Undo ────────────────────────────────────────────────────────────────────

    pub fn undo(&mut self) -> bool {
        self.clear_selection();
        self.editor.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.clear_selection();
        self.editor.redo()
    }

    // ── Hit testing (canvas pixels) ──────────────────────────────────────────────

    /// The selected contours, plus the contours of the selected points.
    pub fn selected_contour_idxs(&self) -> Vec<usize> {
        let mut set: BTreeSet<usize> = self.selected_contours.clone();
        set.extend(self.selected_points.iter().map(|(c, _)| *c));
        set.into_iter().collect()
    }

    fn target_idxs(&self) -> Vec<usize> {
        let sel = self.selected_contour_idxs();
        if !sel.is_empty() {
            return sel;
        }
        self.glyph().map_or_else(Vec::new, |g| (0..g.contours.len()).collect())
    }

    /// The on-curve point under `(sx, sy)` (within 6 px).
    pub fn hit_point(&self, sx: f64, sy: f64) -> Option<(usize, usize)> {
        let g = self.glyph()?;
        for (ci, c) in g.contours.iter().enumerate() {
            for (pi, p) in c.iter().enumerate() {
                let (px, py) = self.view.to_screen(p.x, p.y);
                if (px - sx).hypot(py - sy) <= 6.0 {
                    return Some((ci, pi));
                }
            }
        }
        None
    }

    /// The handle under `(sx, sy)`; only the handles of selected contours are visible.
    pub fn hit_handle(&self, sx: f64, sy: f64) -> Option<(usize, usize, Side)> {
        let g = self.glyph()?;
        let visible: BTreeSet<usize> = self.selected_contour_idxs().into_iter().collect();
        for (ci, c) in g.contours.iter().enumerate() {
            if !visible.contains(&ci) {
                continue;
            }
            for (pi, p) in c.iter().enumerate() {
                for (side, h) in [(Side::In, p.h_in), (Side::Out, p.h_out)] {
                    if let Some(h) = h {
                        let (px, py) = self.view.to_screen(h[0], h[1]);
                        if (px - sx).hypot(py - sy) <= 6.0 {
                            return Some((ci, pi, side));
                        }
                    }
                }
            }
        }
        None
    }

    /// The contour under `(sx, sy)`: inside its outline or within 4 px of it; the topmost wins.
    pub fn hit_contour(&self, sx: f64, sy: f64) -> Option<usize> {
        let g = self.glyph()?;
        let (fx, fy) = self.view.to_font(sx, sy);
        let tol = 4.0 / self.view.zoom;
        for ci in (0..g.contours.len()).rev() {
            let poly = flatten_contour(&g.contours[ci], 16);
            if poly.len() < 2 {
                continue;
            }
            if poly.len() >= 3 && point_in_polygon([fx, fy], &poly) {
                return Some(ci);
            }
            let near = (0..poly.len()).any(|i| dist_to_segment([fx, fy], poly[i], poly[(i + 1) % poly.len()]) <= tol);
            if near {
                return Some(ci);
            }
        }
        None
    }

    /// The vertical guide within 5 px of `sy` (the baseline is excluded: it is the origin).
    pub fn hit_metric(&self, sy: f64) -> Option<MetricKey> {
        let f = self.font();
        let mut best: Option<(MetricKey, f64)> = None;
        for key in MetricKey::ALL {
            let (_, gy) = self.view.to_screen(0.0, key.value(f));
            let d = (gy - sy).abs();
            if d <= 5.0 && best.is_none_or(|(_, bd)| d < bd) {
                best = Some((key, d));
            }
        }
        best.map(|(k, _)| k)
    }

    /// The segment within 6 px of `(sx, sy)`: contour, index of its first point, and the parameter on it.
    pub fn hit_segment(&self, sx: f64, sy: f64) -> Option<(usize, usize, f64)> {
        let g = self.glyph()?;
        let (fx, fy) = self.view.to_font(sx, sy);
        let tol = 6.0 / self.view.zoom;
        let mut best: Option<(usize, usize, f64, f64)> = None;
        for (ci, c) in g.contours.iter().enumerate() {
            for pi in 0..c.len() {
                let (t, d) = closest_on_segment(&c[pi], &c[(pi + 1) % c.len()], [fx, fy], 24);
                if d <= tol && best.is_none_or(|b| d < b.3) {
                    best = Some((ci, pi, t, d));
                }
            }
        }
        best.map(|(ci, pi, t, _)| (ci, pi, t))
    }

    fn snap_pt(&self, x: f64, y: f64) -> (f64, f64) {
        let (mut sx, mut sy) = (x.round(), y.round());
        if self.snap {
            let f = self.font();
            let tol = 6.0 / self.view.zoom;
            for gx in [0.0, self.advance()] {
                if (x - gx).abs() < tol {
                    sx = gx;
                }
            }
            for gy in [0.0, f.x_height, f.cap_height, f.ascender, f.descender] {
                if (y - gy).abs() < tol {
                    sy = gy;
                }
            }
        }
        (sx, sy)
    }

    fn guide_at(&self, sx: f64, sy: f64) -> Option<Guide> {
        let (adv_sx, _) = self.view.to_screen(self.advance(), 0.0);
        if (adv_sx - sx).abs() <= 5.0 {
            return Some(Guide::Advance);
        }
        let key = self.hit_metric(sy)?;
        (self.hit_point(sx, sy).is_none() && self.hit_handle(sx, sy).is_none() && self.hit_contour(sx, sy).is_none()).then_some(Guide::Metric(key))
    }

    // ── Pointer ────────────────────────────────────────────────────────────────

    /// A pointer press at `(sx, sy)` canvas pixels. `pan` is the space-bar pan. Returns whether the picture changed.
    pub fn pointer_down(&mut self, sx: f64, sy: f64, button: Button, mods: Mods, pan: bool) -> bool {
        let Some(cp) = self.cp else { return false };
        let (fx, fy) = self.view.to_font(sx, sy);
        if button == Button::Middle || self.tool == Tool::Hand || pan {
            self.drag = Some(Drag::Pan { sx, sy, orig: self.view });
            return false;
        }
        match self.tool {
            Tool::Zoom => {
                self.view.zoom_at(sx, sy, if mods.alt { 1.0 / 1.25 } else { 1.25 });
                return true;
            }
            Tool::Pencil => {
                self.pencil = Some(vec![(fx, fy)]);
                self.drag = Some(Drag::Pencil);
                return true;
            }
            Tool::Pen => {
                if let Some(pts) = self.pen.as_ref().filter(|p| p.len() >= 2) {
                    let (f0x, f0y) = self.view.to_screen(pts[0].x, pts[0].y);
                    if (f0x - sx).hypot(f0y - sy) <= 8.0 {
                        self.close_pen();
                        return true;
                    }
                }
                let (x, y) = self.snap_pt(fx, fy);
                let pts = self.pen.get_or_insert_with(Vec::new);
                pts.push(FontPoint::corner(x, y));
                self.drag = Some(Drag::PenHandle { index: pts.len() - 1 });
                return true;
            }
            Tool::Rect | Tool::Ellipse => {
                let (x, y) = self.snap_pt(fx, fy);
                self.drag = Some(Drag::Shape { x0: x, y0: y });
                self.shape_draft = Some((x, y, x, y));
                return true;
            }
            _ => {}
        }

        // The advance line and the vertical guides (select and node tools).
        match self.guide_at(sx, sy) {
            Some(Guide::Advance) => {
                self.drag = Some(Drag::Advance { gesture: self.editor.begin(Scope::Glyph(cp)) });
                return true;
            }
            Some(Guide::Metric(key)) => {
                self.drag = Some(Drag::Metric { key, gesture: self.editor.begin(Scope::Meta) });
                return true;
            }
            None => {}
        }

        if self.tool == Tool::Node {
            if let Some((ci, pi, side)) = self.hit_handle(sx, sy) {
                let orig = clone_glyph_or_new(self.font(), cp);
                let mut mirrored = false;
                if let Some(p) = orig.contours.get(ci).and_then(|c| c.get(pi)) {
                    if let (Some(hi), Some(ho)) = (p.h_in, p.h_out) {
                        mirrored = ((ho[0] - p.x) + (hi[0] - p.x)).abs() < 2.0 && ((ho[1] - p.y) + (hi[1] - p.y)).abs() < 2.0;
                    }
                }
                self.drag = Some(Drag::Handle { ci, pi, side, mirrored, orig, gesture: self.editor.begin(Scope::Glyph(cp)) });
                return true;
            }
            if let Some(key) = self.hit_point(sx, sy) {
                if mods.shift {
                    if !self.selected_points.remove(&key) {
                        self.selected_points.insert(key);
                    }
                    self.selected_contours.clear();
                } else if !self.selected_points.contains(&key) {
                    self.selected_contours.clear();
                    self.selected_points = BTreeSet::from([key]);
                }
                let orig = clone_glyph_or_new(self.font(), cp);
                let keys = self.selected_points.iter().copied().collect();
                self.drag = Some(Drag::MovePoints { start: (fx, fy), orig, keys, gesture: self.editor.begin(Scope::Glyph(cp)) });
                return true;
            }
        }

        if let Some(ci) = self.hit_contour(sx, sy) {
            if mods.shift {
                if !self.selected_contours.remove(&ci) {
                    self.selected_contours.insert(ci);
                }
            } else if !self.selected_contours.contains(&ci) {
                self.selected_contours = BTreeSet::from([ci]);
            }
            self.selected_points.clear();
            let orig = clone_glyph_or_new(self.font(), cp);
            let idxs = self.selected_contours.iter().copied().collect();
            self.drag = Some(Drag::MoveContours { start: (fx, fy), orig, idxs, gesture: self.editor.begin(Scope::Glyph(cp)) });
            return true;
        }

        if !mods.shift {
            self.clear_selection();
        }
        self.drag = Some(Drag::Marquee { x0: fx, y0: fy });
        self.marquee = Some((fx, fy, fx, fy));
        true
    }

    /// A pointer move; `down` says whether the left button is held. Returns whether the picture changed.
    pub fn pointer_move(&mut self, sx: f64, sy: f64, mods: Mods, down: bool) -> bool {
        let Some(cp) = self.cp else { return false };
        let (fx, fy) = self.view.to_font(sx, sy);
        if !down || self.drag.is_none() {
            if self.drag.is_some() {
                // The button was released outside the control.
                self.pointer_up();
            }
            let mut changed = false;
            if self.tool == Tool::Pen && self.pen.as_ref().is_some_and(|p| !p.is_empty()) {
                self.pen_mouse = Some((fx, fy));
                changed = true;
            }
            let over = if matches!(self.tool, Tool::Select | Tool::Node) { self.guide_at(sx, sy) } else { None };
            if over != self.hot_guide {
                self.hot_guide = over;
                changed = true;
            }
            return changed;
        }
        let (snx, sny) = self.snap_pt(fx, fy);
        let Some(drag) = self.drag.take() else { return false };
        let keep = match drag {
            Drag::Pan { sx: ox, sy: oy, orig } => {
                self.view = View { pan_x: orig.pan_x + (sx - ox), pan_y: orig.pan_y + (sy - oy), ..orig };
                Drag::Pan { sx: ox, sy: oy, orig }
            }
            Drag::PenHandle { index } => {
                if let Some(p) = self.pen.as_mut().and_then(|p| p.get_mut(index)) {
                    if (snx - p.x).hypot(sny - p.y) > 2.0 {
                        p.h_out = Some([snx, sny]);
                        p.h_in = Some([2.0 * p.x - snx, 2.0 * p.y - sny]);
                    } else {
                        p.h_out = None;
                        p.h_in = None;
                    }
                }
                Drag::PenHandle { index }
            }
            Drag::Advance { gesture } => {
                let mut x = fx.round();
                if self.snap && fx.abs() < 6.0 / self.view.zoom {
                    x = 0.0;
                }
                FontEditor::ensure_glyph(self.editor.font_mut(), cp).advance = x.max(0.0);
                self.hot_guide = Some(Guide::Advance);
                Drag::Advance { gesture }
            }
            Drag::Metric { key, gesture } => {
                let f = self.editor.font_mut();
                let v = key.clamp(f, fy.round());
                key.set(f, v);
                self.hot_guide = Some(Guide::Metric(key));
                Drag::Metric { key, gesture }
            }
            Drag::MovePoints { start, orig, keys, gesture } => {
                let (dx, dy) = ((fx - start.0).round(), (fy - start.1).round());
                let mut g = orig.clone();
                for (ci, pi) in &keys {
                    if let Some(p) = g.contours.get_mut(*ci).and_then(|c| c.get_mut(*pi)) {
                        move_point(p, dx, dy);
                    }
                }
                self.editor.font_mut().glyphs.insert(cp.to_string(), g);
                Drag::MovePoints { start, orig, keys, gesture }
            }
            Drag::MoveContours { start, orig, idxs, gesture } => {
                let (dx, dy) = ((fx - start.0).round(), (fy - start.1).round());
                let mut g = orig.clone();
                for ci in &idxs {
                    if let Some(c) = g.contours.get_mut(*ci) {
                        c.iter_mut().for_each(|p| move_point(p, dx, dy));
                    }
                }
                self.editor.font_mut().glyphs.insert(cp.to_string(), g);
                Drag::MoveContours { start, orig, idxs, gesture }
            }
            Drag::Handle { ci, pi, side, mirrored, orig, gesture } => {
                let mirror = mirrored && !mods.alt;
                let mut g = orig.clone();
                if let Some(p) = g.contours.get_mut(ci).and_then(|c| c.get_mut(pi)) {
                    let (px, py) = (p.x, p.y);
                    match side {
                        Side::In => {
                            p.h_in = Some([snx, sny]);
                            if mirror && p.h_out.is_some() {
                                p.h_out = Some([2.0 * px - snx, 2.0 * py - sny]);
                            }
                        }
                        Side::Out => {
                            p.h_out = Some([snx, sny]);
                            if mirror && p.h_in.is_some() {
                                p.h_in = Some([2.0 * px - snx, 2.0 * py - sny]);
                            }
                        }
                    }
                }
                self.editor.font_mut().glyphs.insert(cp.to_string(), g);
                Drag::Handle { ci, pi, side, mirrored, orig, gesture }
            }
            Drag::Shape { x0, y0 } => {
                self.shape_draft = Some((x0, y0, snx, sny));
                Drag::Shape { x0, y0 }
            }
            Drag::Marquee { x0, y0 } => {
                self.marquee = Some((x0, y0, fx, fy));
                Drag::Marquee { x0, y0 }
            }
            Drag::Pencil => {
                if let Some(p) = self.pencil.as_mut() {
                    p.push((fx, fy));
                }
                Drag::Pencil
            }
        };
        self.drag = Some(keep);
        true
    }

    /// The release of the pointer: finishes the gesture.
    pub fn pointer_up(&mut self) -> bool {
        let Some(drag) = self.drag.take() else {
            self.marquee = None;
            return false;
        };
        let Some(cp) = self.cp else { return false };
        match drag {
            Drag::Pan { .. } | Drag::PenHandle { .. } => {}
            Drag::Advance { gesture } | Drag::Metric { gesture, .. } | Drag::MovePoints { gesture, .. } | Drag::MoveContours { gesture, .. } | Drag::Handle { gesture, .. } => {
                self.editor.finish(gesture);
            }
            Drag::Shape { .. } => {
                let draft = self.shape_draft.take();
                if let Some((a, b, c, d)) = draft {
                    let (x0, x1) = (a.min(c), a.max(c));
                    let (y0, y1) = (b.min(d), b.max(d));
                    if x1 - x0 >= 4.0 && y1 - y0 >= 4.0 {
                        let contour = if self.tool == Tool::Rect { rect_contour(x0, y0, x1, y1) } else { ellipse_contour(x0, y0, x1, y1) };
                        self.add_contour(cp, contour);
                    }
                }
            }
            Drag::Marquee { .. } => {
                let m = self.marquee.take();
                if let Some((a, b, c, d)) = m {
                    let (x0, x1) = (a.min(c), a.max(c));
                    let (y0, y1) = (b.min(d), b.max(d));
                    if x1 - x0 >= 3.0 || y1 - y0 >= 3.0 {
                        self.select_in(x0, y0, x1, y1);
                    }
                }
            }
            Drag::Pencil => {
                let pts = self.pencil.take();
                if let Some(pts) = pts.filter(|p| p.len() >= 3) {
                    let eps = (3.0 / self.view.zoom).max(1.0);
                    let raw: Contour = pts.iter().map(|(x, y)| FontPoint::corner(x.round(), y.round())).collect();
                    let contour = smooth_contour(&simplify_contour(&raw, eps));
                    if contour.len() >= 3 {
                        self.add_contour(cp, contour);
                    }
                }
            }
        }
        true
    }

    fn select_in(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        let Some(g) = self.glyph() else { return };
        if self.tool == Tool::Node {
            let pts: BTreeSet<(usize, usize)> = g
                .contours
                .iter()
                .enumerate()
                .flat_map(|(ci, c)| c.iter().enumerate().filter(|(_, p)| p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1).map(move |(pi, _)| (ci, pi)))
                .collect();
            self.selected_contours.clear();
            self.selected_points = pts;
        } else {
            let cts: BTreeSet<usize> = g
                .contours
                .iter()
                .enumerate()
                .filter(|(_, c)| contours_bounds(std::slice::from_ref(*c)).is_some_and(|b| b.min_x >= x0 && b.max_x <= x1 && b.min_y >= y0 && b.max_y <= y1))
                .map(|(ci, _)| ci)
                .collect();
            self.selected_points.clear();
            self.selected_contours = cts;
        }
    }

    /// A double click (node tool): toggles a point smooth / corner, or inserts a point on a segment.
    pub fn double_click(&mut self, sx: f64, sy: f64) -> bool {
        if self.cp.is_none() || self.tool != Tool::Node {
            return false;
        }
        if let Some((ci, pi)) = self.hit_point(sx, sy) {
            return self.toggle_point_smooth(ci, pi);
        }
        match self.hit_segment(sx, sy) {
            Some((ci, pi, t)) => self.insert_point(ci, pi, t),
            None => false,
        }
    }

    // ── Pen ────────────────────────────────────────────────────────────────────

    /// Commits the pen contour (two points at least) and selects it.
    pub fn close_pen(&mut self) -> bool {
        let Some(cp) = self.cp else { return false };
        self.pen_mouse = None;
        match self.pen.take() {
            Some(pts) if pts.len() >= 2 => {
                self.add_contour(cp, pts);
                true
            }
            _ => false,
        }
    }

    fn add_contour(&mut self, cp: u32, contour: Contour) {
        let n = self.editor.edit(Scope::Glyph(cp), |f| {
            let g = FontEditor::ensure_glyph(f, cp);
            g.contours.push(contour);
            g.contours.len()
        });
        self.selected_points.clear();
        self.selected_contours = BTreeSet::from([n - 1]);
    }

    // ── Keys ───────────────────────────────────────────────────────────────────

    /// A key pressed on the canvas. Returns whether it was used.
    pub fn key(&mut self, key: Key, mods: Mods) -> bool {
        if mods.ctrl {
            return match key {
                Key::Char(c) => match c.to_ascii_lowercase() {
                    'z' => {
                        if mods.shift {
                            self.redo()
                        } else {
                            self.undo()
                        }
                    }
                    'y' => self.redo(),
                    'a' => self.select_all(),
                    'c' => self.copy_selection(),
                    'x' => self.cut_selection(),
                    'v' => self.paste(),
                    'd' => self.duplicate_selection(),
                    _ => false,
                },
                _ => false,
            };
        }
        if self.cp.is_none() {
            return false;
        }
        let step = if mods.shift { 10.0 } else { 1.0 };
        match key {
            Key::Escape => {
                if self.pen.is_some() {
                    self.pen = None;
                    self.pen_mouse = None;
                } else {
                    self.clear_selection();
                }
                true
            }
            Key::Enter => self.close_pen(),
            Key::Delete => self.delete_selection(),
            Key::Left => self.nudge(-step, 0.0),
            Key::Right => self.nudge(step, 0.0),
            Key::Up => self.nudge(0.0, step),
            Key::Down => self.nudge(0.0, -step),
            Key::Char(c) if !mods.alt => match Tool::from_key(c) {
                Some(t) => {
                    self.set_tool(t);
                    true
                }
                None => false,
            },
            Key::Char(_) => false,
        }
    }

    // ── Glyph commands ─────────────────────────────────────────────────────────

    /// Points: toggles smooth (symmetric handles) and corner (none).
    pub fn toggle_point_smooth(&mut self, ci: usize, pi: usize) -> bool {
        let Some(cp) = self.cp else { return false };
        self.editor.edit(Scope::Glyph(cp), |f| {
            let Some(c) = f.glyphs.get_mut(&cp.to_string()).and_then(|g| g.contours.get_mut(ci)) else { return false };
            let n = c.len();
            if pi >= n {
                return false;
            }
            if c[pi].has_handles() {
                c[pi].h_in = None;
                c[pi].h_out = None;
            } else {
                let (prev, next) = (c[(pi + n - 1) % n].clone(), c[(pi + 1) % n].clone());
                let (dx, dy) = (next.x - prev.x, next.y - prev.y);
                let len = dx.hypot(dy);
                let len = if len == 0.0 { 1.0 } else { len };
                let hl = (len / 4.0).max(20.0);
                let p = &mut c[pi];
                p.h_out = Some([(p.x + dx / len * hl).round(), (p.y + dy / len * hl).round()]);
                p.h_in = Some([(p.x - dx / len * hl).round(), (p.y - dy / len * hl).round()]);
            }
            true
        })
    }

    /// Inserts a point on segment `pi` of contour `ci` at `t`.
    pub fn insert_point(&mut self, ci: usize, pi: usize, t: f64) -> bool {
        let Some(cp) = self.cp else { return false };
        self.editor.edit(Scope::Glyph(cp), |f| {
            let Some(c) = f.glyphs.get_mut(&cp.to_string()).and_then(|g| g.contours.get_mut(ci)) else { return false };
            if pi >= c.len() {
                return false;
            }
            let next = (pi + 1) % c.len();
            let (a, mid, b) = split_segment(&c[pi], &c[next], t);
            c[pi] = a;
            c[next] = b;
            c.insert(pi + 1, mid);
            true
        })
    }

    /// Deletes one point (the whole contour when it would be left with fewer than three).
    pub fn delete_point(&mut self, ci: usize, pi: usize) -> bool {
        let Some(cp) = self.cp else { return false };
        let done = self.editor.edit(Scope::Glyph(cp), |f| {
            let Some(g) = f.glyphs.get_mut(&cp.to_string()) else { return false };
            let Some(c) = g.contours.get_mut(ci) else { return false };
            if c.len() <= 3 {
                g.contours.remove(ci);
            } else if pi < c.len() {
                c.remove(pi);
            }
            true
        });
        self.clear_selection();
        done
    }

    /// Delete: the selected points (contours left with fewer than three are dropped), else the selected contours.
    pub fn delete_selection(&mut self) -> bool {
        let Some(cp) = self.cp else { return false };
        if self.selected_points.is_empty() && self.selected_contours.is_empty() {
            return false;
        }
        let (points, contours) = (self.selected_points.clone(), self.selected_contours.clone());
        self.editor.edit(Scope::Glyph(cp), |f| {
            let Some(g) = f.glyphs.get_mut(&cp.to_string()) else { return };
            if !points.is_empty() {
                let old = std::mem::take(&mut g.contours);
                for (ci, c) in old.into_iter().enumerate() {
                    if !points.iter().any(|(pc, _)| *pc == ci) {
                        g.contours.push(c);
                        continue;
                    }
                    let rest: Contour = c.into_iter().enumerate().filter(|(pi, _)| !points.contains(&(ci, *pi))).map(|(_, p)| p).collect();
                    if rest.len() >= 3 {
                        g.contours.push(rest);
                    }
                }
            } else {
                let old = std::mem::take(&mut g.contours);
                g.contours = old.into_iter().enumerate().filter(|(ci, _)| !contours.contains(ci)).map(|(_, c)| c).collect();
            }
        });
        self.clear_selection();
        true
    }

    /// Selects every contour of the glyph.
    pub fn select_all(&mut self) -> bool {
        let Some(g) = self.glyph() else { return false };
        let all: BTreeSet<usize> = (0..g.contours.len()).collect();
        self.selected_points.clear();
        self.selected_contours = all;
        true
    }

    /// Moves the selection by `(dx, dy)` font units.
    pub fn nudge(&mut self, dx: f64, dy: f64) -> bool {
        let Some(cp) = self.cp else { return false };
        if self.selected_points.is_empty() && self.selected_contours.is_empty() {
            return false;
        }
        let (points, contours) = (self.selected_points.clone(), self.selected_contours.clone());
        self.editor.edit(Scope::Glyph(cp), |f| {
            let Some(g) = f.glyphs.get_mut(&cp.to_string()) else { return };
            if !points.is_empty() {
                for (ci, pi) in &points {
                    if let Some(p) = g.contours.get_mut(*ci).and_then(|c| c.get_mut(*pi)) {
                        move_point(p, dx, dy);
                    }
                }
            } else {
                for ci in &contours {
                    if let Some(c) = g.contours.get_mut(*ci) {
                        c.iter_mut().for_each(|p| move_point(p, dx, dy));
                    }
                }
            }
        });
        true
    }

    fn target_contours(&self) -> Vec<Contour> {
        let Some(g) = self.glyph() else { return Vec::new() };
        self.target_idxs().into_iter().filter_map(|i| g.contours.get(i).cloned()).collect()
    }

    pub fn copy_selection(&mut self) -> bool {
        let c = self.target_contours();
        if c.is_empty() {
            return false;
        }
        self.clipboard = c;
        true
    }

    pub fn cut_selection(&mut self) -> bool {
        let Some(cp) = self.cp else { return false };
        let idxs = self.target_idxs();
        if idxs.is_empty() {
            return false;
        }
        self.clipboard = self.target_contours();
        self.editor.edit(Scope::Glyph(cp), |f| {
            if let Some(g) = f.glyphs.get_mut(&cp.to_string()) {
                let old = std::mem::take(&mut g.contours);
                g.contours = old.into_iter().enumerate().filter(|(i, _)| !idxs.contains(i)).map(|(_, c)| c).collect();
            }
        });
        self.clear_selection();
        true
    }

    /// Pastes the clipboard's contours into the open glyph and selects them.
    pub fn paste(&mut self) -> bool {
        let Some(cp) = self.cp else { return false };
        self.paste_into(cp)
    }

    /// Pastes the clipboard into glyph `cp` (the overview's context menu).
    pub fn paste_into(&mut self, cp: u32) -> bool {
        if self.clipboard.is_empty() {
            return false;
        }
        let clip = self.clipboard.clone();
        let prev = self.editor.edit(Scope::Glyph(cp), |f| {
            let g = FontEditor::ensure_glyph(f, cp);
            let prev = g.contours.len();
            g.contours.extend(clip.iter().cloned());
            prev
        });
        if self.cp == Some(cp) {
            self.selected_points.clear();
            self.selected_contours = (prev..prev + clip.len()).collect();
        }
        true
    }

    /// Copies the contours of glyph `cp` (the overview's context menu).
    pub fn copy_glyph(&mut self, cp: u32) {
        self.clipboard = self.font().glyph(cp).map(|g| g.contours.clone()).unwrap_or_default();
    }

    /// Removes every contour of glyph `cp`.
    pub fn clear_glyph(&mut self, cp: u32) -> bool {
        if self.font().glyph(cp).is_none_or(|g| g.contours.is_empty()) {
            return false;
        }
        self.editor.edit(Scope::Glyph(cp), |f| {
            if let Some(g) = f.glyphs.get_mut(&cp.to_string()) {
                g.contours.clear();
            }
        });
        if self.cp == Some(cp) {
            self.clear_selection();
        }
        true
    }

    /// Duplicates the target contours, offset down-right, and selects the copies.
    pub fn duplicate_selection(&mut self) -> bool {
        let Some(cp) = self.cp else { return false };
        let copies = self.target_contours();
        if copies.is_empty() {
            return false;
        }
        let off = (self.font().units_per_em / 40.0).round().max(1.0);
        let moved: Vec<Contour> = copies
            .into_iter()
            .map(|mut c| {
                c.iter_mut().for_each(|p| move_point(p, off, -off));
                c
            })
            .collect();
        let n = moved.len();
        let prev = self.editor.edit(Scope::Glyph(cp), |f| {
            let g = FontEditor::ensure_glyph(f, cp);
            let prev = g.contours.len();
            g.contours.extend(moved);
            prev
        });
        self.selected_points.clear();
        self.selected_contours = (prev..prev + n).collect();
        true
    }

    /// Replaces the target contours (selection, else all) by `f(targets)`, appended at the end.
    fn apply_to_targets(&mut self, f: impl FnOnce(Vec<Contour>) -> Vec<Contour>) -> bool {
        let Some(cp) = self.cp else { return false };
        let idxs = self.target_idxs();
        if idxs.is_empty() {
            return false;
        }
        let targets = self.target_contours();
        let result = f(targets);
        self.editor.edit(Scope::Glyph(cp), |font| {
            if let Some(g) = font.glyphs.get_mut(&cp.to_string()) {
                let old = std::mem::take(&mut g.contours);
                g.contours = old.into_iter().enumerate().filter(|(i, _)| !idxs.contains(i)).map(|(_, c)| c).collect();
                g.contours.extend(result);
            }
        });
        self.clear_selection();
        true
    }

    /// Flips the target contours around the centre of their bounds.
    pub fn flip(&mut self, axis: Axis) -> bool {
        self.apply_to_targets_in_place(|targets| {
            let Some(b) = contours_bounds(targets) else { return };
            for c in targets.iter_mut() {
                for p in c.iter_mut() {
                    let mx = |x: f64, y: f64| match axis {
                        Axis::Horizontal => (b.min_x + b.max_x - x, y),
                        Axis::Vertical => (x, b.min_y + b.max_y - y),
                    };
                    let (x, y) = mx(p.x, p.y);
                    p.x = x.round();
                    p.y = y.round();
                    for h in [p.h_in.as_mut(), p.h_out.as_mut()].into_iter().flatten() {
                        let (hx, hy) = mx(h[0], h[1]);
                        *h = [hx.round(), hy.round()];
                    }
                }
            }
        })
    }

    /// Like [`Self::apply_to_targets`] but each target keeps its index.
    fn apply_to_targets_in_place(&mut self, f: impl FnOnce(&mut [Contour])) -> bool {
        let Some(cp) = self.cp else { return false };
        let idxs = self.target_idxs();
        if idxs.is_empty() {
            return false;
        }
        self.editor.edit(Scope::Glyph(cp), |font| {
            let Some(g) = font.glyphs.get_mut(&cp.to_string()) else { return };
            let mut targets: Vec<Contour> = idxs.iter().filter_map(|i| g.contours.get(*i).cloned()).collect();
            f(&mut targets);
            for (i, c) in idxs.iter().zip(targets) {
                if let Some(slot) = g.contours.get_mut(*i) {
                    *slot = c;
                }
            }
        });
        true
    }

    /// Reverses the winding of the target contours.
    pub fn reverse(&mut self) -> bool {
        self.apply_to_targets_in_place(|targets| {
            for c in targets.iter_mut() {
                *c = reverse_contour(c);
            }
        })
    }

    /// Rotates the target contours a quarter turn around the centre of their bounds (`clockwise` or not).
    pub fn rotate(&mut self, clockwise: bool) -> bool {
        self.apply_to_targets(|targets| {
            let Some(b) = contours_bounds(&targets) else { return targets };
            let (cx, cy) = ((b.min_x + b.max_x) / 2.0, (b.min_y + b.max_y) / 2.0);
            let rot = |x: f64, y: f64| {
                if clockwise {
                    ((cx + (y - cy)).round(), (cy - (x - cx)).round())
                } else {
                    ((cx - (y - cy)).round(), (cy + (x - cx)).round())
                }
            };
            targets
                .into_iter()
                .map(|c| {
                    c.into_iter()
                        .map(|mut p| {
                            let (x, y) = rot(p.x, p.y);
                            p.x = x;
                            p.y = y;
                            p.h_in = p.h_in.map(|h| {
                                let (a, b) = rot(h[0], h[1]);
                                [a, b]
                            });
                            p.h_out = p.h_out.map(|h| {
                                let (a, b) = rot(h[0], h[1]);
                                [a, b]
                            });
                            p
                        })
                        .collect()
                })
                .collect()
        })
    }

    /// Simplifies the target contours (fewer corner points).
    pub fn simplify(&mut self) -> bool {
        let eps = (self.font().units_per_em / 250.0).max(1.0);
        self.apply_to_targets(|t| t.iter().map(|c| simplify_contour(c, eps)).collect())
    }

    /// Smooths the target contours (automatic handles).
    pub fn smooth(&mut self) -> bool {
        self.apply_to_targets(|t| t.iter().map(|c| smooth_contour(c)).collect())
    }

    /// Fattens (`d > 0`) or thins (`d < 0`) the target contours.
    pub fn offset(&mut self, d: f64) -> bool {
        self.apply_to_targets(|t| offset_contours(&t, d))
    }

    // ── Metrics ────────────────────────────────────────────────────────────────

    /// The glyph's left side bearing (the left of its bounds).
    pub fn lsb(&self) -> f64 {
        self.glyph().and_then(|g| contours_bounds(&g.contours)).map_or(0.0, |b| b.min_x.round())
    }

    /// The glyph's right side bearing (advance minus the right of its bounds).
    pub fn rsb(&self) -> f64 {
        match self.glyph().and_then(|g| contours_bounds(&g.contours)) {
            Some(b) => (self.advance() - b.max_x).round(),
            None => self.advance(),
        }
    }

    pub fn set_advance(&mut self, v: f64) -> bool {
        let Some(cp) = self.cp else { return false };
        self.editor.edit(Scope::Glyph(cp), |f| FontEditor::ensure_glyph(f, cp).advance = v.max(0.0).round());
        true
    }

    /// Moves the glyph so that its left bearing is `v`.
    pub fn set_lsb(&mut self, v: f64) -> bool {
        let Some(cp) = self.cp else { return false };
        let delta = v.round() - self.lsb();
        if delta == 0.0 || self.glyph().is_none() {
            return false;
        }
        self.editor.edit(Scope::Glyph(cp), |f| {
            if let Some(g) = f.glyphs.get_mut(&cp.to_string()) {
                g.contours.iter_mut().flatten().for_each(|p| move_point(p, delta, 0.0));
            }
        });
        true
    }

    /// Changes the advance so that the right bearing is `v`.
    pub fn set_rsb(&mut self, v: f64) -> bool {
        let Some(cp) = self.cp else { return false };
        let delta = v.round() - self.rsb();
        if delta == 0.0 {
            return false;
        }
        self.editor.edit(Scope::Glyph(cp), |f| {
            let g = FontEditor::ensure_glyph(f, cp);
            g.advance = (g.advance + delta).max(0.0);
        });
        true
    }

    // ── Kerning ────────────────────────────────────────────────────────────────

    /// Sets the pair `(left, right)`: the existing pair is replaced, a zero value removes it.
    pub fn set_kern(&mut self, left: u32, right: u32, value: f64) {
        self.editor.edit(Scope::Kerning, |f| {
            f.kerning.retain(|k| !(k.left == left && k.right == right));
            if value != 0.0 {
                f.kerning.push(FontKernPair::new(left, right, value));
            }
        });
    }

    pub fn remove_kern(&mut self, index: usize) {
        self.editor.edit(Scope::Kerning, |f| {
            if index < f.kerning.len() {
                f.kerning.remove(index);
            }
        });
    }

    pub fn adjust_kern(&mut self, index: usize, delta: f64) {
        self.editor.edit(Scope::Kerning, |f| {
            if let Some(k) = f.kerning.get_mut(index) {
                k.value += delta;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Mods = Mods { shift: false, ctrl: false, alt: false };
    const SHIFT: Mods = Mods { shift: true, ctrl: false, alt: false };
    const CTRL: Mods = Mods { shift: false, ctrl: true, alt: false };

    /// A session with glyph 65 open on an 800 x 600 canvas at 1 px per unit, origin at (100, 400).
    fn session() -> FontSession {
        let mut s = FontSession::new(FontData::empty("T"));
        s.open_glyph(65);
        s.view = View { zoom: 1.0, pan_x: 100.0, pan_y: 400.0 };
        s
    }

    fn click(s: &mut FontSession, fx: f64, fy: f64, mods: Mods) {
        let (sx, sy) = s.view.to_screen(fx, fy);
        s.pointer_down(sx, sy, Button::Left, mods, false);
        s.pointer_up();
    }

    fn drag(s: &mut FontSession, from: (f64, f64), to: (f64, f64), mods: Mods) {
        let (sx, sy) = s.view.to_screen(from.0, from.1);
        let (ex, ey) = s.view.to_screen(to.0, to.1);
        s.pointer_down(sx, sy, Button::Left, mods, false);
        s.pointer_move((sx + ex) / 2.0, (sy + ey) / 2.0, mods, true);
        s.pointer_move(ex, ey, mods, true);
        s.pointer_up();
    }

    fn with_square(s: &mut FontSession) {
        s.editor.edit(Scope::Glyph(65), |f| FontEditor::ensure_glyph(f, 65).contours.push(rect_contour(100.0, 100.0, 300.0, 300.0)));
    }

    #[test]
    fn the_pen_draws_a_closed_contour_with_handles_and_selects_it() {
        let mut s = session();
        s.snap = false;
        s.set_tool(Tool::Pen);
        click(&mut s, 100.0, 100.0, NONE);
        click(&mut s, 300.0, 100.0, NONE);
        // Pressing then dragging makes handles symmetric around the point.
        drag(&mut s, (300.0, 300.0), (350.0, 300.0), NONE);
        assert_eq!(s.pen.as_ref().map(Vec::len), Some(3));
        let p = &s.pen.as_ref().expect("pen")[2];
        assert_eq!(p.h_out, Some([350.0, 300.0]));
        assert_eq!(p.h_in, Some([250.0, 300.0]));
        // A click on the first point closes the contour.
        click(&mut s, 100.0, 100.0, NONE);
        assert!(s.pen.is_none());
        assert_eq!(s.glyph().map(|g| g.contours.len()), Some(1));
        assert_eq!(s.selected_contours, BTreeSet::from([0]));
        assert!(s.undo());
        assert!(s.glyph().is_none());
    }

    #[test]
    fn enter_closes_the_pen_and_escape_cancels_it() {
        let mut s = session();
        s.snap = false;
        s.set_tool(Tool::Pen);
        click(&mut s, 0.0, 0.0, NONE);
        click(&mut s, 50.0, 0.0, NONE);
        assert!(s.key(Key::Escape, NONE));
        assert!(s.pen.is_none());
        click(&mut s, 0.0, 0.0, NONE);
        click(&mut s, 50.0, 0.0, NONE);
        assert!(s.key(Key::Enter, NONE));
        assert_eq!(s.glyph().map(|g| g.contours[0].len()), Some(2));
    }

    #[test]
    fn dragging_a_contour_moves_it_in_one_undo_step() {
        let mut s = session();
        with_square(&mut s);
        s.set_tool(Tool::Select);
        drag(&mut s, (200.0, 200.0), (260.0, 230.0), NONE);
        let g = s.glyph().expect("glyph");
        assert_eq!((g.contours[0][0].x, g.contours[0][0].y), (160.0, 130.0));
        assert!(s.undo());
        assert_eq!(s.glyph().map(|g| g.contours[0][0].x), Some(100.0));
    }

    #[test]
    fn the_node_tool_moves_points_with_their_handles_and_selects_with_shift() {
        let mut s = session();
        s.editor.edit(Scope::Glyph(65), |f| {
            let g = FontEditor::ensure_glyph(f, 65);
            let mut c = rect_contour(100.0, 100.0, 300.0, 300.0);
            c[1].h_out = Some([320.0, 100.0]);
            g.contours.push(c);
        });
        s.set_tool(Tool::Node);
        click(&mut s, 100.0, 100.0, NONE);
        click(&mut s, 300.0, 100.0, SHIFT);
        assert_eq!(s.selected_points, BTreeSet::from([(0, 0), (0, 1)]));
        drag(&mut s, (300.0, 100.0), (310.0, 120.0), NONE);
        let c = &s.glyph().expect("g").contours[0];
        assert_eq!((c[0].x, c[0].y), (110.0, 120.0));
        assert_eq!((c[1].x, c[1].y), (310.0, 120.0));
        assert_eq!(c[1].h_out, Some([330.0, 120.0]));
        assert_eq!((c[2].x, c[2].y), (300.0, 300.0));
    }

    #[test]
    fn a_handle_drag_mirrors_the_other_one_unless_alt_is_held() {
        let mut s = session();
        s.editor.edit(Scope::Glyph(65), |f| {
            let g = FontEditor::ensure_glyph(f, 65);
            let mut c = rect_contour(100.0, 100.0, 300.0, 300.0);
            c[0].h_out = Some([150.0, 100.0]);
            c[0].h_in = Some([50.0, 100.0]);
            g.contours.push(c);
        });
        s.set_tool(Tool::Node);
        s.selected_contours = BTreeSet::from([0]);
        s.snap = false;
        drag(&mut s, (150.0, 100.0), (150.0, 160.0), NONE);
        let p = s.glyph().expect("g").contours[0][0].clone();
        assert_eq!(p.h_out, Some([150.0, 160.0]));
        assert_eq!(p.h_in, Some([50.0, 40.0]), "mirrored around the point");
        s.selected_contours = BTreeSet::from([0]);
        drag(&mut s, (50.0, 40.0), (40.0, 40.0), Mods { alt: true, ..NONE });
        let p = s.glyph().expect("g").contours[0][0].clone();
        assert_eq!((p.h_in, p.h_out), (Some([40.0, 40.0]), Some([150.0, 160.0])));
    }

    #[test]
    fn the_advance_and_metric_guides_are_draggable_and_clamped() {
        let mut s = session();
        with_square(&mut s);
        s.snap = false;
        let adv = s.advance();
        drag(&mut s, (adv, 500.0), (adv + 40.0, 500.0), NONE);
        assert_eq!(s.advance(), adv + 40.0);
        let x = s.font().x_height;
        drag(&mut s, (-50.0, x), (-50.0, 5000.0), NONE);
        assert_eq!(s.font().x_height, s.font().cap_height - 10.0, "the x-height stops under the cap height");
        assert!(s.undo());
        assert_eq!(s.font().x_height, x);
        assert!(s.undo());
        assert_eq!(s.advance(), adv);
    }

    #[test]
    fn a_marquee_selects_whole_contours_or_points() {
        let mut s = session();
        with_square(&mut s);
        s.editor.edit(Scope::Glyph(65), |f| FontEditor::ensure_glyph(f, 65).contours.push(rect_contour(400.0, 100.0, 500.0, 200.0)));
        drag(&mut s, (50.0, 50.0), (350.0, 350.0), NONE);
        assert_eq!(s.selected_contours, BTreeSet::from([0]));
        s.set_tool(Tool::Node);
        s.clear_selection();
        drag(&mut s, (350.0, 50.0), (550.0, 250.0), NONE);
        assert_eq!(s.selected_points.len(), 4);
    }

    #[test]
    fn rect_and_ellipse_tools_add_a_shape_and_tiny_drags_add_none() {
        let mut s = session();
        s.snap = false;
        s.set_tool(Tool::Rect);
        drag(&mut s, (100.0, 100.0), (101.0, 101.0), NONE);
        assert!(s.glyph().is_none_or(|g| g.contours.is_empty()));
        drag(&mut s, (100.0, 100.0), (300.0, 200.0), NONE);
        s.set_tool(Tool::Ellipse);
        drag(&mut s, (400.0, 100.0), (500.0, 200.0), NONE);
        let g = s.glyph().expect("g");
        assert_eq!((g.contours[0].len(), g.contours[1].len()), (4, 4));
        assert!(g.contours[1][0].has_handles());
    }

    #[test]
    fn the_pencil_fits_a_smooth_contour() {
        let mut s = session();
        s.set_tool(Tool::Pencil);
        let (sx, sy) = s.view.to_screen(100.0, 100.0);
        s.pointer_down(sx, sy, Button::Left, NONE, false);
        for (x, y) in [(200.0, 100.0), (300.0, 100.0), (300.0, 200.0), (300.0, 300.0), (200.0, 300.0), (100.0, 300.0), (100.0, 200.0)] {
            let (px, py) = s.view.to_screen(x, y);
            s.pointer_move(px, py, NONE, true);
        }
        s.pointer_up();
        let g = s.glyph().expect("g");
        assert_eq!(g.contours.len(), 1);
        assert!(g.contours[0].iter().all(FontPoint::has_handles));
    }

    #[test]
    fn double_click_toggles_smooth_and_inserts_points_on_segments() {
        let mut s = session();
        with_square(&mut s);
        s.set_tool(Tool::Node);
        let (sx, sy) = s.view.to_screen(100.0, 100.0);
        assert!(s.double_click(sx, sy));
        assert!(s.glyph().expect("g").contours[0][0].has_handles());
        assert!(s.double_click(sx, sy));
        assert!(!s.glyph().expect("g").contours[0][0].has_handles());
        let (mx, my) = s.view.to_screen(200.0, 300.0);
        // The top edge is the segment from point 2 to point 3 (y = 300).
        assert!(s.double_click(mx, my));
        assert_eq!(s.glyph().expect("g").contours[0].len(), 5);
        assert_eq!(s.glyph().expect("g").contours[0][3].x, 200.0);
    }

    #[test]
    fn delete_removes_points_or_contours_and_a_contour_under_three_points_goes() {
        let mut s = session();
        with_square(&mut s);
        s.set_tool(Tool::Node);
        s.selected_points = BTreeSet::from([(0, 0)]);
        assert!(s.delete_selection());
        assert_eq!(s.glyph().expect("g").contours[0].len(), 3);
        s.selected_points = BTreeSet::from([(0, 0)]);
        s.delete_selection();
        assert!(s.glyph().expect("g").contours.is_empty(), "two points are no contour");
        s.undo();
        s.undo();
        s.selected_contours = BTreeSet::from([0]);
        assert!(s.delete_selection());
        assert!(s.glyph().expect("g").contours.is_empty());
        assert!(!s.delete_selection());
    }

    #[test]
    fn arrows_nudge_and_shift_moves_ten() {
        let mut s = session();
        with_square(&mut s);
        s.selected_contours = BTreeSet::from([0]);
        s.key(Key::Right, NONE);
        s.key(Key::Up, SHIFT);
        let p = &s.glyph().expect("g").contours[0][0];
        assert_eq!((p.x, p.y), (101.0, 110.0));
    }

    #[test]
    fn copy_paste_cut_duplicate_and_the_clipboard_between_glyphs() {
        let mut s = session();
        with_square(&mut s);
        s.select_all();
        assert!(s.key(Key::Char('c'), CTRL));
        assert!(s.key(Key::Char('v'), CTRL));
        assert_eq!(s.glyph().expect("g").contours.len(), 2);
        assert_eq!(s.selected_contours, BTreeSet::from([1]));
        assert!(s.key(Key::Char('d'), CTRL));
        assert_eq!(s.glyph().expect("g").contours.len(), 3);
        let p = &s.glyph().expect("g").contours[2][0];
        assert_eq!((p.x, p.y), (125.0, 75.0));
        assert!(s.key(Key::Char('x'), CTRL));
        assert_eq!(s.glyph().expect("g").contours.len(), 2);
        assert!(s.paste_into(66));
        assert_eq!(s.font().glyph(66).map(|g| g.contours.len()), Some(1));
        assert!(s.clear_glyph(66));
        assert!(!s.clear_glyph(66));
    }

    #[test]
    fn flip_reverse_and_rotate_keep_the_shape_in_its_box() {
        let mut s = session();
        s.editor.edit(Scope::Glyph(65), |f| FontEditor::ensure_glyph(f, 65).contours.push(rect_contour(0.0, 0.0, 200.0, 100.0)));
        assert!(s.flip(Axis::Horizontal));
        let c = &s.glyph().expect("g").contours[0];
        assert_eq!((c[0].x, c[1].x), (200.0, 0.0), "mirrored left to right");
        assert!(s.flip(Axis::Vertical));
        assert_eq!(s.glyph().expect("g").contours[0][0].y, 100.0);
        assert!(s.reverse());
        assert!(s.rotate(true));
        let b = contours_bounds(&s.glyph().expect("g").contours).expect("b");
        assert_eq!((b.max_x - b.min_x, b.max_y - b.min_y), (100.0, 200.0), "a quarter turn swaps the box");
    }

    #[test]
    fn flipping_twice_restores_the_handles() {
        let mut s = session();
        s.editor.edit(Scope::Glyph(65), |f| {
            let mut c = rect_contour(0.0, 0.0, 200.0, 100.0);
            c[1].h_out = Some([250.0, 0.0]);
            c[2].h_in = Some([250.0, 100.0]);
            FontEditor::ensure_glyph(f, 65).contours.push(c);
        });
        let before = s.glyph().expect("g").contours.clone();
        s.flip(Axis::Horizontal);
        assert_ne!(s.glyph().expect("g").contours, before);
        s.flip(Axis::Horizontal);
        // The box of a curve is measured on its flattened outline, so a double flip may be off by a rounded unit.
        let after = &s.glyph().expect("g").contours[0];
        for (a, b) in after.iter().zip(&before[0]) {
            assert!((a.x - b.x).abs() <= 1.0 && (a.y - b.y).abs() <= 1.0, "{a:?} vs {b:?}");
            assert_eq!(a.h_in.is_some(), b.h_in.is_some());
        }
    }

    #[test]
    fn side_bearings_move_the_glyph_or_the_advance() {
        let mut s = session();
        with_square(&mut s);
        assert_eq!(s.lsb(), 100.0);
        assert_eq!(s.rsb(), 250.0);
        s.set_lsb(150.0);
        assert_eq!(s.lsb(), 150.0);
        assert_eq!(s.advance(), 550.0, "the advance does not move with the left bearing");
        s.set_rsb(10.0);
        assert_eq!(s.rsb(), 10.0);
        assert_eq!(s.advance(), 360.0);
        s.set_advance(500.0);
        assert_eq!(s.advance(), 500.0);
    }

    #[test]
    fn kerning_pairs_replace_and_zero_removes() {
        let mut s = session();
        s.set_kern(65, 86, -40.0);
        s.set_kern(65, 86, -60.0);
        assert_eq!(s.font().kerning.len(), 1);
        assert_eq!(s.font().kerning[0].value, -60.0);
        s.adjust_kern(0, 10.0);
        assert_eq!(s.font().kerning[0].value, -50.0);
        s.set_kern(65, 86, 0.0);
        assert!(s.font().kerning.is_empty());
        s.undo();
        assert_eq!(s.font().kerning.len(), 1);
        s.remove_kern(0);
        assert!(s.font().kerning.is_empty());
    }

    #[test]
    fn tool_letters_switch_tools_and_the_hot_guide_follows_the_hover() {
        let mut s = session();
        assert!(s.key(Key::Char('p'), NONE));
        assert_eq!(s.tool, Tool::Pen);
        assert!(s.key(Key::Char('v'), NONE));
        let (sx, sy) = s.view.to_screen(-30.0, s.font().cap_height);
        s.pointer_move(sx, sy, NONE, false);
        assert_eq!(s.hot_guide, Some(Guide::Metric(MetricKey::CapHeight)));
        s.pointer_move(sx, sy + 50.0, NONE, false);
        assert_eq!(s.hot_guide, None);
    }

    #[test]
    fn the_space_pan_and_the_wheel_zoom_move_the_view() {
        let mut s = session();
        let before = s.view;
        s.pointer_down(300.0, 300.0, Button::Left, NONE, true);
        s.pointer_move(330.0, 310.0, NONE, true);
        s.pointer_up();
        assert_eq!((s.view.pan_x, s.view.pan_y), (before.pan_x + 30.0, before.pan_y + 10.0));
        s.set_tool(Tool::Zoom);
        s.pointer_down(300.0, 300.0, Button::Left, NONE, false);
        assert!(s.view.zoom > before.zoom);
    }
}
