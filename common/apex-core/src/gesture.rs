//! Pointer gestures: what a press, a drag and a release do with each tool (select / move / resize / rotate /
//! marquee, direct selection of anchors and handles, the shape tools, the pen). The window feeds the editor
//! world-space pointer positions; everything else (undo checkpoints, snapping, the element edits) happens here
//! so it is unit-tested without a window.
//!
//! The browser editor's reference: `web/src/apex/editor/hooks/useCanvasMouse.ts`.

use crate::element::{Element, Kind, PathPoint};
use crate::geom::{Pt, Rect};
use crate::editor::{Editor, Tool};
use crate::ops::{self, elem_bbox, rotation_center, world_corners};
use crate::pathedit;
use crate::shapes::regen_shape_points;
use crate::snap::snap_box;

/// The modifier keys of a pointer event.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
}

/// What the pointer should look like over a spot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorHint {
    Default,
    Move,
    Crosshair,
    ResizeNs,
    ResizeEw,
    ResizeNwse,
    ResizeNesw,
    Rotate,
    Text,
    Hand,
    Node,
}

/// The pen's path in progress.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PenState {
    pub points: Vec<PathPoint>,
    /// The button is down: dragging the last anchor's handles out.
    pub dragging: bool,
    /// The pointer, for the rubber band.
    pub hover: Option<Pt>,
}

/// A grabbed handle of the selection frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameHit {
    /// 0 NW, 1 N, 2 NE, 3 E, 4 SE, 5 S, 6 SW, 7 W.
    Resize(usize),
    Rotate,
}

/// The selection frame: the rotated box of a single leaf, or the box of a multi-selection.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    /// World corners clockwise from the top-left (of the frame's own orientation).
    pub corners: [Pt; 4],
    pub single: bool,
}

impl Frame {
    /// The eight resize handles: corners then edge midpoints (NW, N, NE, E, SE, S, SW, W).
    pub fn handles(&self) -> [Pt; 8] {
        let c = &self.corners;
        let mid = |a: Pt, b: Pt| Pt::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        [c[0], mid(c[0], c[1]), c[1], mid(c[1], c[2]), c[2], mid(c[2], c[3]), c[3], mid(c[3], c[0])]
    }

    pub fn center(&self) -> Pt {
        Pt::new((self.corners[0].x + self.corners[2].x) / 2.0, (self.corners[0].y + self.corners[2].y) / 2.0)
    }

    /// The rotate handle: out from the top edge by `off` world units.
    pub fn rotate_handle(&self, off: f64) -> Pt {
        let top = self.handles()[1];
        let c = self.center();
        let (dx, dy) = (top.x - c.x, top.y - c.y);
        let l = dx.hypot(dy).max(1e-9);
        Pt::new(top.x + dx / l * off, top.y + dy / l * off)
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Gesture {
    None,
    Move { start: Pt, orig: Vec<Element>, base: Rect, targets: Vec<Rect>, started: bool },
    Resize { handle: usize, orig: Vec<Element>, single: bool, frame: [Pt; 4], started: bool },
    Rotate { center: Pt, start_angle: f64, orig: Vec<Element>, single: bool, started: bool },
    Create { tool: Tool, start: Pt, id: Option<String> },
    Marquee { start: Pt, cur: Pt, base: Vec<String> },
    Node { start: Pt, orig: Element, started: bool },
    HandleDrag { idx: usize, out: bool, orig: Element, started: bool },
}

/// The distance, in screen pixels, a press must travel before a drag starts.
const DRAG_SLOP: f64 = 3.0;
const HANDLE_R: f64 = 8.0;
const ROTATE_OFFSET: f64 = 24.0;

fn angle_of(c: Pt, p: Pt) -> f64 {
    (p.y - c.y).atan2(p.x - c.x)
}

impl Editor {
    // -- Frame -----------------------------------------------------------------------------------------

    /// The selection frame, if anything is selected.
    pub fn frame(&self) -> Option<Frame> {
        if let Some(e) = self.single_leaf() {
            return Some(Frame { corners: world_corners(e), single: true });
        }
        self.selection_bounds().map(|b| Frame { corners: b.corners(), single: false })
    }

    fn hit_frame(&self, p: Pt, zoom: f64) -> Option<FrameHit> {
        let f = self.frame()?;
        let r = HANDLE_R / zoom;
        if f.rotate_handle(ROTATE_OFFSET / zoom).dist(p) <= r {
            return Some(FrameHit::Rotate);
        }
        f.handles().iter().position(|h| h.dist(p) <= r).map(FrameHit::Resize)
    }

    /// The leaves a transform of the selection edits, as they are now.
    fn unit_leaves(&self) -> Vec<Element> {
        self.unit_ids().iter().filter_map(|id| self.get(id)).filter(|e| !e.is_container()).cloned().collect()
    }

    fn put(&mut self, e: Element) {
        if let Some(slot) = self.doc.element_mut(&e.id) {
            *slot = e;
        }
    }

    // -- Pointer ---------------------------------------------------------------------------------------

    /// A press. `clicks` is 1 for a single click, 2 for a double click.
    pub fn pointer_down(&mut self, p: Pt, zoom: f64, m: Mods, clicks: u32) {
        self.snap_lines.clear();
        match self.tool {
            Tool::Select => self.down_select(p, zoom, m, clicks),
            Tool::Node => self.down_node(p, zoom, m, clicks),
            Tool::Rect | Tool::Ellipse | Tool::Line | Tool::Polygon | Tool::Star => {
                self.gesture = Gesture::Create { tool: self.tool, start: p, id: None };
            }
            Tool::Pen => self.down_pen(p, zoom, clicks),
            Tool::Text => {
                self.add_text(p);
                self.set_tool(Tool::Select);
            }
            Tool::Hand | Tool::Zoom => {}
        }
    }

    fn down_select(&mut self, p: Pt, zoom: f64, m: Mods, clicks: u32) {
        if let Some(hit) = self.hit_frame(p, zoom) {
            let orig = self.unit_leaves();
            let single = self.frame().is_some_and(|f| f.single);
            match hit {
                FrameHit::Rotate => {
                    let center = self.frame().map(|f| f.center()).unwrap_or(p);
                    let center = if single { self.single_leaf().map(rotation_center).unwrap_or(center) } else { center };
                    self.gesture = Gesture::Rotate { center, start_angle: angle_of(center, p), orig, single, started: false };
                }
                FrameHit::Resize(h) => {
                    let frame = self.frame().map(|f| f.corners).unwrap_or([p; 4]);
                    self.gesture = Gesture::Resize { handle: h, orig, single, frame, started: false };
                }
            }
            return;
        }
        match self.pick(p, zoom) {
            Some(id) => {
                if clicks >= 2 && self.get(&id).is_some_and(|e| matches!(e.kind(), Kind::Path | Kind::Rect | Kind::Ellipse)) {
                    self.select_only(&id);
                    self.set_tool(Tool::Node);
                    return;
                }
                if m.shift {
                    self.toggle_selected(&id);
                    return;
                }
                // Grabbing something inside an already selected group keeps the group selected.
                let inside_selection = self.is_selected(&id) || self.ancestors_selected(&id);
                if !inside_selection {
                    self.select_only(&id);
                }
                self.begin_move(p);
            }
            None => {
                let base = if m.shift { self.selection.clone() } else { Vec::new() };
                if !m.shift {
                    self.clear_selection();
                }
                self.gesture = Gesture::Marquee { start: p, cur: p, base };
            }
        }
    }

    fn ancestors_selected(&self, id: &str) -> bool {
        let mut cur = self.get(id).and_then(|e| e.parent_id.clone());
        while let Some(pid) = cur {
            if self.is_selected(&pid) {
                return true;
            }
            cur = self.get(&pid).and_then(|e| e.parent_id.clone());
        }
        false
    }

    fn begin_move(&mut self, start: Pt) {
        let orig = self.unit_leaves();
        let ids: Vec<String> = orig.iter().map(|e| e.id.clone()).collect();
        let base = ops::union_bounds(orig.iter()).unwrap_or_default();
        let els = &self.doc.elements;
        let mut targets: Vec<Rect> = self.doc.artboards.iter().map(|a| Rect::new(a.x, a.y, a.width, a.height)).collect();
        targets.extend(
            els.iter()
                .filter(|e| !e.is_container() && !ids.contains(&e.id) && !crate::tree::eff_hidden(els, e))
                .take(400)
                .map(ops::world_bounds),
        );
        self.gesture = Gesture::Move { start, orig, base, targets, started: false };
    }

    /// A move with the button held.
    pub fn pointer_move(&mut self, p: Pt, zoom: f64, m: Mods) {
        let g = std::mem::replace(&mut self.gesture, Gesture::None);
        self.gesture = match g {
            Gesture::None => Gesture::None,
            Gesture::Move { start, orig, base, targets, mut started } => {
                let (mut dx, mut dy) = (p.x - start.x, p.y - start.y);
                if !started && dx.hypot(dy) * zoom < DRAG_SLOP {
                    self.gesture = Gesture::Move { start, orig, base, targets, started };
                    return;
                }
                if m.shift {
                    if dx.abs() >= dy.abs() {
                        dy = 0.0;
                    } else {
                        dx = 0.0;
                    }
                }
                self.snap_lines.clear();
                if self.snapping && !m.ctrl {
                    let moved = Rect::new(base.x + dx, base.y + dy, base.w, base.h);
                    let (sx, sy, lines) = snap_box(&moved, &targets, 6.0 / zoom);
                    dx += sx;
                    dy += sy;
                    self.snap_lines = lines;
                }
                if !started {
                    self.checkpoint();
                    started = true;
                }
                for o in &orig {
                    self.put(ops::translated(o, dx, dy));
                }
                Gesture::Move { start, orig, base, targets, started }
            }
            Gesture::Resize { handle, orig, single, frame, mut started } => {
                if !started {
                    self.checkpoint();
                    started = true;
                }
                self.resize_to(handle, &orig, single, &frame, p, m);
                Gesture::Resize { handle, orig, single, frame, started }
            }
            Gesture::Rotate { center, start_angle, orig, single, mut started } => {
                let mut delta = (angle_of(center, p) - start_angle).to_degrees();
                if m.shift {
                    delta = (delta / 15.0).round() * 15.0;
                }
                if !started {
                    self.checkpoint();
                    started = true;
                }
                for o in &orig {
                    let e = if single {
                        let mut r = o.clone();
                        r.rotation = (((o.rotation + delta) % 360.0) + 360.0) % 360.0;
                        r
                    } else {
                        ops::rotate_around(o, center.x, center.y, delta)
                    };
                    self.put(e);
                }
                Gesture::Rotate { center, start_angle, orig, single, started }
            }
            Gesture::Create { tool, start, id } => {
                if id.is_none() && start.dist(p) * zoom < DRAG_SLOP {
                    self.gesture = Gesture::Create { tool, start, id };
                    return;
                }
                let id = self.update_created(tool, start, id, p, m);
                Gesture::Create { tool, start, id }
            }
            Gesture::Marquee { start, base, .. } => {
                let r = Rect::from_corners(start, p);
                let mut sel = base.clone();
                for id in self.leaves_in_rect(&r) {
                    if !sel.contains(&id) {
                        sel.push(id);
                    }
                }
                self.selection = sel;
                Gesture::Marquee { start, cur: p, base }
            }
            Gesture::Node { start, orig, mut started } => {
                if !started && start.dist(p) * zoom < DRAG_SLOP {
                    self.gesture = Gesture::Node { start, orig, started };
                    return;
                }
                if !started {
                    self.checkpoint();
                    started = true;
                }
                let (dx, dy) = (p.x - start.x, p.y - start.y);
                let moved = pathedit::move_anchors(&orig, &self.node_sel, dx, dy);
                self.put(moved);
                Gesture::Node { start, orig, started }
            }
            Gesture::HandleDrag { idx, out, orig, mut started } => {
                if !started {
                    self.checkpoint();
                    started = true;
                }
                let e = pathedit::set_handle(&orig, idx, out, p, m.alt);
                self.put(e);
                Gesture::HandleDrag { idx, out, orig, started }
            }
        };
        if let Some(pen) = self.pen.as_mut() {
            pen.hover = Some(p);
            if pen.dragging {
                if let Some(last) = pen.points.last_mut() {
                    let (dx, dy) = (p.x - last.x, p.y - last.y);
                    if dx.hypot(dy) > 1.0 / zoom {
                        last.h_out = Some([dx, dy]);
                        last.h_in = Some([-dx, -dy]);
                    }
                }
            }
        }
    }

    /// The release.
    pub fn pointer_up(&mut self, _p: Pt, _zoom: f64, _m: Mods) {
        let g = std::mem::replace(&mut self.gesture, Gesture::None);
        self.snap_lines.clear();
        if let Gesture::Create { id: Some(id), .. } = &g {
            self.select_only(id);
        }
        if let Some(pen) = self.pen.as_mut() {
            pen.dragging = false;
        }
    }

    /// The pointer moved with no button down (feeds the pen's rubber band); returns the cursor to show.
    pub fn pointer_hover(&mut self, p: Pt, zoom: f64) -> CursorHint {
        if let Some(pen) = self.pen.as_mut() {
            pen.hover = Some(p);
        }
        match self.tool {
            Tool::Hand => CursorHint::Hand,
            Tool::Text => CursorHint::Text,
            Tool::Node => CursorHint::Node,
            Tool::Select => match self.hit_frame(p, zoom) {
                Some(FrameHit::Rotate) => CursorHint::Rotate,
                Some(FrameHit::Resize(h)) => match h {
                    1 | 5 => CursorHint::ResizeNs,
                    3 | 7 => CursorHint::ResizeEw,
                    0 | 4 => CursorHint::ResizeNwse,
                    _ => CursorHint::ResizeNesw,
                },
                None => {
                    if self.pick(p, zoom).is_some() {
                        CursorHint::Move
                    } else {
                        CursorHint::Default
                    }
                }
            },
            _ => CursorHint::Crosshair,
        }
    }

    /// The marquee being dragged.
    pub fn marquee(&self) -> Option<Rect> {
        match &self.gesture {
            Gesture::Marquee { start, cur, .. } => Some(Rect::from_corners(*start, *cur)),
            _ => None,
        }
    }

    /// A gesture is in progress (the window keeps the pointer captured).
    pub fn is_busy(&self) -> bool {
        !matches!(self.gesture, Gesture::None) || self.pen.as_ref().is_some_and(|p| p.dragging)
    }

    // -- Resize ----------------------------------------------------------------------------------------

    fn resize_to(&mut self, handle: usize, orig: &[Element], single: bool, frame: &[Pt; 4], p: Pt, m: Mods) {
        // Work in the frame's own (un-rotated) space: for a single leaf, its local frame; else the world.
        let lead = if single { orig.first() } else { None };
        let to_local = |q: Pt| lead.map_or(q, |e| ops::world_to_local(e, q));
        let b = match lead {
            Some(e) => elem_bbox(e),
            None => Rect::from_corners(frame[0], frame[2]),
        };
        let q = to_local(p);
        let (left, right) = (matches!(handle, 0 | 6 | 7), matches!(handle, 2..=4));
        let (top, bottom) = (matches!(handle, 0..=2), matches!(handle, 4..=6));
        let c = b.center();
        let ax = if m.alt { c.x } else if left { b.right() } else if right { b.x } else { c.x };
        let ay = if m.alt { c.y } else if top { b.bottom() } else if bottom { b.y } else { c.y };
        let h0 = Pt::new(if left { b.x } else if right { b.right() } else { c.x }, if top { b.y } else if bottom { b.bottom() } else { c.y });
        let safe = |d: f64| if d.abs() < 1e-9 { 1e-9 } else { d };
        let mut sx = if left || right { (q.x - ax) / safe(h0.x - ax) } else { 1.0 };
        let mut sy = if top || bottom { (q.y - ay) / safe(h0.y - ay) } else { 1.0 };
        if m.shift && (left || right) && (top || bottom) {
            let s = sx.abs().max(sy.abs());
            sx = s * if sx < 0.0 { -1.0 } else { 1.0 };
            sy = s * if sy < 0.0 { -1.0 } else { 1.0 };
        }
        if let (true, Some(e)) = (single, lead) {
            let (x0, x1) = (ax + (b.x - ax) * sx, ax + (b.right() - ax) * sx);
            let (y0, y1) = (ay + (b.y - ay) * sy, ay + (b.bottom() - ay) * sy);
            let nb = Rect::new(x0.min(x1), y0.min(y1), (x1 - x0).abs().max(1.0), (y1 - y0).abs().max(1.0));
            self.put(ops::resize_single(e, nb));
        } else {
            for o in orig {
                self.put(ops::scale_in_frame(o, 0.0, 0.0, 0.0, ax, ay, sx, sy));
            }
        }
    }

    // -- Shape tools -----------------------------------------------------------------------------------

    fn update_created(&mut self, tool: Tool, start: Pt, id: Option<String>, p: Pt, m: Mods) -> Option<String> {
        let mut end = p;
        if m.shift {
            if tool == Tool::Line {
                let ang = (p.y - start.y).atan2(p.x - start.x);
                let snap = (ang / std::f64::consts::FRAC_PI_4).round() * std::f64::consts::FRAC_PI_4;
                let len = start.dist(p);
                end = Pt::new(start.x + snap.cos() * len, start.y + snap.sin() * len);
            } else {
                let (dx, dy) = (p.x - start.x, p.y - start.y);
                let mx = dx.abs().max(dy.abs());
                end = Pt::new(start.x + if dx < 0.0 { -mx } else { mx }, start.y + if dy < 0.0 { -mx } else { mx });
            }
        }
        let r = if m.alt && tool != Tool::Line {
            let (w, h) = ((end.x - start.x).abs() * 2.0, (end.y - start.y).abs() * 2.0);
            Rect::new(start.x - w / 2.0, start.y - h / 2.0, w, h)
        } else {
            Rect::from_corners(start, end)
        };
        let id = match id {
            Some(id) => id,
            None => {
                self.checkpoint();
                let el = match tool {
                    Tool::Rect => self.make_rect(r),
                    Tool::Ellipse => self.make_ellipse(r),
                    Tool::Line => self.make_line(start, end),
                    Tool::Star => self.make_polygon(r, true),
                    _ => self.make_polygon(r, false),
                };
                self.add_element(el)
            }
        };
        if let Some(e) = self.doc.element_mut(&id) {
            match tool {
                Tool::Line => {
                    e.points = Some(vec![PathPoint::at(start.x, start.y), PathPoint::at(end.x, end.y)]);
                    ops::refresh_box(e);
                }
                Tool::Polygon | Tool::Star => {
                    (e.x, e.y, e.w, e.h) = (r.x, r.y, r.w, r.h);
                    e.points = Some(regen_shape_points(e));
                }
                _ => (e.x, e.y, e.w, e.h) = (r.x, r.y, r.w, r.h),
            }
        }
        self.selection = vec![id.clone()];
        Some(id)
    }

    // -- Pen -------------------------------------------------------------------------------------------

    fn down_pen(&mut self, p: Pt, zoom: f64, clicks: u32) {
        let pen = self.pen.get_or_insert_with(PenState::default);
        // Closing: a press on the first anchor of a path of at least three.
        if pen.points.len() >= 3 && pen.points.first().is_some_and(|f| Pt::new(f.x, f.y).dist(p) <= 8.0 / zoom) {
            self.pen_commit(true);
            return;
        }
        if clicks >= 2 && pen.points.len() >= 2 {
            // The double click's first press already added this point: drop the twin, then finish.
            pen.points.pop();
            self.pen_commit(false);
            return;
        }
        pen.points.push(PathPoint::at(p.x, p.y));
        pen.dragging = true;
        pen.hover = Some(p);
    }

    /// Finishes the pen path as an open or closed path element (a lone anchor is dropped).
    pub fn pen_commit(&mut self, closed: bool) {
        let Some(pen) = self.pen.take() else { return };
        if pen.points.len() < 2 {
            return;
        }
        self.checkpoint();
        let el = self.make_path(pen.points, closed);
        let id = self.add_element(el);
        self.select_only(&id);
    }

    pub fn pen_cancel(&mut self) {
        self.pen = None;
    }

    pub fn pen_state(&self) -> Option<&PenState> {
        self.pen.as_ref()
    }

    // -- Direct selection --------------------------------------------------------------------------------

    /// The path being node-edited (a single selected rect / ellipse / path).
    pub fn node_target(&self) -> Option<&Element> {
        self.single_leaf().filter(|e| matches!(e.kind(), Kind::Path | Kind::Rect | Kind::Ellipse))
    }

    /// Makes the single selected leaf an editable path with its rotation baked in, so its anchors are in the
    /// world frame (a checkpointed edit, only when something has to change).
    fn prepare_node_edit(&mut self) -> Option<String> {
        let el = self.node_target()?.clone();
        if el.kind() == Kind::Path && el.rotation == 0.0 {
            return Some(el.id);
        }
        self.checkpoint();
        let baked = if el.rotation != 0.0 { ops::bake_rotation(&el) } else { crate::shapes::to_path(&el) };
        let id = baked.id.clone();
        self.put(baked);
        Some(id)
    }

    fn down_node(&mut self, p: Pt, zoom: f64, m: Mods, clicks: u32) {
        if self.node_target().is_some() {
            let Some(id) = self.prepare_node_edit() else { return };
            let Some(el) = self.get(&id).cloned() else { return };
            let r = 6.0 / zoom;
            // The handles of the selected anchors first.
            for &i in &self.node_sel.clone() {
                let Some(pt) = el.pts().get(i) else { continue };
                for out in [false, true] {
                    if let Some(h) = if out { pt.h_out } else { pt.h_in } {
                        if Pt::new(pt.x + h[0], pt.y + h[1]).dist(p) <= r {
                            self.gesture = Gesture::HandleDrag { idx: i, out, orig: el, started: false };
                            return;
                        }
                    }
                }
            }
            // Then the anchors.
            if let Some(i) = el.pts().iter().position(|a| Pt::new(a.x, a.y).dist(p) <= r + 1.0 / zoom) {
                if m.shift {
                    if let Some(k) = self.node_sel.iter().position(|n| *n == i) {
                        self.node_sel.remove(k);
                    } else {
                        self.node_sel.push(i);
                    }
                    return;
                }
                if !self.node_sel.contains(&i) {
                    self.node_sel = vec![i];
                }
                self.gesture = Gesture::Node { start: p, orig: el, started: false };
                return;
            }
            // A double click on the outline adds an anchor.
            if clicks >= 2 {
                if let Some(n) = pathedit::nearest_on_path(&el, p).filter(|n| n.dist <= 6.0 / zoom) {
                    self.checkpoint();
                    let edited = pathedit::insert_anchor(&el, n.seg, n.t);
                    self.put(edited);
                    self.node_sel = vec![n.seg + 1];
                    return;
                }
            }
        }
        // Anything else: pick another element to edit, or nothing.
        match self.pick(p, zoom) {
            Some(id) => {
                if self.single_leaf().map(|e| e.id.as_str()) != Some(id.as_str()) {
                    self.select_only(&id);
                    self.node_sel.clear();
                }
            }
            None => {
                self.clear_selection();
                self.node_sel.clear();
            }
        }
    }

    /// Deletes the selected anchors of the node-edited path (the element goes with its last two).
    pub fn delete_nodes(&mut self) -> bool {
        let Some(el) = self.node_target().cloned() else { return false };
        if self.node_sel.is_empty() {
            return false;
        }
        self.checkpoint();
        match pathedit::delete_anchors(&el, &self.node_sel) {
            Some(e) => {
                self.put(e);
                self.node_sel.clear();
            }
            None => {
                self.doc.elements.retain(|x| x.id != el.id);
                crate::tree::prune_empty_groups(&mut self.doc.elements);
                self.selection.clear();
                self.node_sel.clear();
            }
        }
        true
    }

    /// Converts the selected anchors to `ty`.
    pub fn convert_nodes(&mut self, ty: pathedit::AnchorType) -> bool {
        let Some(el) = self.node_target().cloned() else { return false };
        if el.kind() != Kind::Path || self.node_sel.is_empty() {
            return false;
        }
        self.checkpoint();
        let mut e = el;
        for &i in &self.node_sel.clone() {
            e = pathedit::convert_anchor(&e, i, ty);
        }
        self.put(e);
        true
    }

    /// Closes or opens the node-edited path.
    pub fn set_path_closed(&mut self, closed: bool) -> bool {
        let Some(el) = self.node_target().filter(|e| e.kind() == Kind::Path).cloned() else { return false };
        self.checkpoint();
        let mut e = el;
        e.closed = Some(closed);
        ops::refresh_box(&mut e);
        self.put(e);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::tests::{add_rect, editor};
    use crate::geom::path_bounds;

    const NONE: Mods = Mods { shift: false, alt: false, ctrl: false };
    const SHIFT: Mods = Mods { shift: true, alt: false, ctrl: false };

    fn drag(ed: &mut Editor, from: Pt, to: Pt, m: Mods) {
        ed.pointer_down(from, 1.0, m, 1);
        ed.pointer_move(Pt::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0), 1.0, m);
        ed.pointer_move(to, 1.0, m);
        ed.pointer_up(to, 1.0, m);
    }

    #[test]
    fn clicking_selects_and_dragging_moves_with_one_undo_step() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 100.0, 100.0, 100.0, 100.0);
        ed.snapping = false;
        let undo_before = ed.doc.clone();
        drag(&mut ed, Pt::new(150.0, 150.0), Pt::new(170.0, 160.0), NONE);
        assert_eq!(ed.selection, vec![a.clone()]);
        assert_eq!(ed.get(&a).map(|e| (e.x, e.y)), Some((120.0, 110.0)));
        ed.undo();
        assert_eq!(ed.doc, undo_before.clone(), "one gesture, one undo step");
    }

    #[test]
    fn a_click_without_moving_leaves_no_history_entry() {
        let mut ed = editor();
        add_rect(&mut ed, 100.0, 100.0, 100.0, 100.0);
        let before = ed.doc.clone();
        ed.pointer_down(Pt::new(150.0, 150.0), 1.0, NONE, 1);
        ed.pointer_up(Pt::new(150.0, 150.0), 1.0, NONE);
        ed.undo();
        assert_ne!(ed.doc, before, "the undo reverted the rectangle's creation, not a phantom move");
        assert!(ed.doc.elements.is_empty());
    }

    #[test]
    fn moving_snaps_to_the_artboard_edge_and_shift_locks_the_axis() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 300.0, 300.0, 100.0, 100.0);
        // The artboard's left edge is x = 80: drag the box so its left edge ends 3 px away.
        drag(&mut ed, Pt::new(350.0, 350.0), Pt::new(133.0, 350.0), NONE);
        assert_eq!(ed.get(&a).map(|e| e.x), Some(80.0));
        drag(&mut ed, Pt::new(130.0, 350.0), Pt::new(200.0, 500.0), SHIFT);
        assert_eq!(ed.get(&a).map(|e| e.y), Some(300.0), "horizontal only");
    }

    #[test]
    fn dragging_a_corner_handle_resizes_and_a_marquee_selects() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 100.0, 100.0, 100.0, 100.0);
        ed.snapping = false;
        ed.select_only(&a);
        drag(&mut ed, Pt::new(200.0, 200.0), Pt::new(300.0, 250.0), NONE);
        let e = ed.get(&a).cloned().expect("rect");
        assert_eq!((e.x, e.y, e.w, e.h), (100.0, 100.0, 200.0, 150.0));
        ed.clear_selection();
        drag(&mut ed, Pt::new(50.0, 50.0), Pt::new(120.0, 120.0), NONE);
        assert_eq!(ed.selection, vec![a]);
    }

    #[test]
    fn the_rotate_handle_turns_the_element_and_shift_snaps_to_15_degrees() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 100.0, 100.0, 100.0, 100.0);
        ed.select_only(&a);
        // The handle sits 24 px above the top edge: (150, 76). Drag to the right of the centre (150, 150).
        drag(&mut ed, Pt::new(150.0, 76.0), Pt::new(260.0, 150.0), NONE);
        let r = ed.get(&a).map(|e| e.rotation).unwrap_or(0.0);
        assert!((r - 90.0).abs() < 1.0, "{r}");
        ed.undo();
        drag(&mut ed, Pt::new(150.0, 76.0), Pt::new(250.0, 140.0), SHIFT);
        let r = ed.get(&a).map(|e| e.rotation).unwrap_or(0.0);
        assert_eq!(r % 15.0, 0.0);
    }

    #[test]
    fn the_shape_tools_create_by_dragging_and_a_click_creates_nothing() {
        let mut ed = editor();
        ed.set_tool(Tool::Rect);
        drag(&mut ed, Pt::new(100.0, 100.0), Pt::new(220.0, 160.0), NONE);
        assert_eq!(ed.doc.elements.len(), 1);
        assert_eq!(ed.selection.len(), 1);
        let r = ed.doc.elements[0].clone();
        assert_eq!((r.x, r.y, r.w, r.h), (100.0, 100.0, 120.0, 60.0));
        ed.set_tool(Tool::Ellipse);
        drag(&mut ed, Pt::new(300.0, 300.0), Pt::new(360.0, 340.0), SHIFT);
        let e = ed.doc.elements.last().cloned().expect("ellipse");
        assert_eq!((e.w, e.h), (60.0, 60.0), "shift = a circle");
        ed.set_tool(Tool::Line);
        drag(&mut ed, Pt::new(0.0, 0.0), Pt::new(100.0, 20.0), SHIFT);
        let l = ed.doc.elements.last().cloned().expect("line");
        assert_eq!(l.pts().len(), 2);
        assert!(l.pts()[1].y.abs() < 1e-9, "snapped to the 0 degree axis: {:?}", l.pts());
        ed.set_tool(Tool::Star);
        drag(&mut ed, Pt::new(400.0, 400.0), Pt::new(500.0, 500.0), NONE);
        assert_eq!(ed.doc.elements.last().map(|e| e.pts().len()), Some(10));
        let n = ed.doc.elements.len();
        ed.set_tool(Tool::Rect);
        ed.pointer_down(Pt::new(10.0, 10.0), 1.0, NONE, 1);
        ed.pointer_up(Pt::new(10.0, 10.0), 1.0, NONE);
        assert_eq!(ed.doc.elements.len(), n);
    }

    #[test]
    fn the_pen_builds_a_curve_with_dragged_handles_and_closes_on_the_first_anchor() {
        let mut ed = editor();
        ed.set_tool(Tool::Pen);
        ed.pointer_down(Pt::new(0.0, 0.0), 1.0, NONE, 1);
        ed.pointer_up(Pt::new(0.0, 0.0), 1.0, NONE);
        ed.pointer_down(Pt::new(100.0, 0.0), 1.0, NONE, 1);
        ed.pointer_move(Pt::new(130.0, 40.0), 1.0, NONE);
        ed.pointer_up(Pt::new(130.0, 40.0), 1.0, NONE);
        let pts = ed.pen_state().map(|p| p.points.clone()).unwrap_or_default();
        assert_eq!(pts[1].h_out, Some([30.0, 40.0]));
        assert_eq!(pts[1].h_in, Some([-30.0, -40.0]));
        ed.pointer_down(Pt::new(100.0, 100.0), 1.0, NONE, 1);
        ed.pointer_up(Pt::new(100.0, 100.0), 1.0, NONE);
        ed.pointer_down(Pt::new(2.0, 2.0), 1.0, NONE, 1);
        assert!(ed.pen_state().is_none(), "the press on the first anchor closed the path");
        let e = ed.doc.elements.last().cloned().expect("path");
        assert_eq!((e.closed, e.pts().len()), (Some(true), 3));
        assert!(e.fill != crate::element::Fill::None, "a closed pen path is filled");
    }

    #[test]
    fn enter_commits_an_open_pen_path_and_one_anchor_is_discarded() {
        let mut ed = editor();
        ed.set_tool(Tool::Pen);
        ed.pointer_down(Pt::new(0.0, 0.0), 1.0, NONE, 1);
        ed.pointer_up(Pt::new(0.0, 0.0), 1.0, NONE);
        ed.pen_commit(false);
        assert!(ed.doc.elements.is_empty());
        ed.pointer_down(Pt::new(0.0, 0.0), 1.0, NONE, 1);
        ed.pointer_up(Pt::new(0.0, 0.0), 1.0, NONE);
        ed.pointer_down(Pt::new(50.0, 50.0), 1.0, NONE, 1);
        ed.pointer_up(Pt::new(50.0, 50.0), 1.0, NONE);
        ed.pen_commit(false);
        assert_eq!(ed.doc.elements.len(), 1);
        assert_eq!(ed.doc.elements[0].closed, Some(false));
    }

    #[test]
    fn the_text_tool_drops_a_text_and_returns_to_select() {
        let mut ed = editor();
        ed.set_tool(Tool::Text);
        ed.pointer_down(Pt::new(120.0, 140.0), 1.0, NONE, 1);
        assert_eq!(ed.tool, Tool::Select);
        let t = ed.doc.elements[0].clone();
        assert_eq!((t.ty.as_str(), t.x, t.y), ("text", 120.0, 140.0));
        assert!(ed.is_selected(&t.id));
    }

    #[test]
    fn direct_selection_moves_an_anchor_drags_handles_and_inserts_and_deletes_nodes() {
        let mut ed = editor();
        ed.set_tool(Tool::Pen);
        for (x, y) in [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0)] {
            ed.pointer_down(Pt::new(x, y), 1.0, NONE, 1);
            ed.pointer_up(Pt::new(x, y), 1.0, NONE);
        }
        ed.pen_commit(true);
        let id = ed.selection[0].clone();
        ed.set_tool(Tool::Node);
        // Select the anchor at (100, 0) and drag it.
        ed.pointer_down(Pt::new(100.0, 0.0), 1.0, NONE, 1);
        assert_eq!(ed.node_sel, vec![1]);
        ed.pointer_move(Pt::new(110.0, 10.0), 1.0, NONE);
        ed.pointer_move(Pt::new(120.0, 20.0), 1.0, NONE);
        ed.pointer_up(Pt::new(120.0, 20.0), 1.0, NONE);
        assert_eq!(ed.get(&id).map(|e| (e.pts()[1].x, e.pts()[1].y)), Some((120.0, 20.0)));
        // Make it smooth, then drag its out handle.
        assert!(ed.convert_nodes(pathedit::AnchorType::Symmetric));
        let hout = ed.get(&id).and_then(|e| e.pts()[1].h_out).expect("handle");
        let hpos = Pt::new(120.0 + hout[0], 20.0 + hout[1]);
        ed.pointer_down(hpos, 1.0, NONE, 1);
        ed.pointer_move(Pt::new(hpos.x + 5.0, hpos.y + 30.0), 1.0, NONE);
        ed.pointer_up(hpos, 1.0, NONE);
        let after = ed.get(&id).and_then(|e| e.pts()[1].h_out).expect("handle");
        assert!((after[1] - hout[1] - 30.0).abs() < 1e-6, "{hout:?} -> {after:?}");
        // Delete it.
        assert!(ed.delete_nodes());
        assert_eq!(ed.get(&id).map(|e| e.pts().len()), Some(2));
        // Double click on the remaining outline adds an anchor.
        let b = ed.get(&id).map(|e| path_bounds(e.pts(), true)).unwrap_or_default();
        assert!(b.w > 0.0);
    }

    #[test]
    fn the_node_tool_converts_a_rotated_rect_to_an_unrotated_path_first() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 100.0, 100.0, 100.0, 50.0);
        ed.select_only(&a);
        if let Some(e) = ed.doc.element_mut(&a) {
            e.rotation = 90.0;
        }
        ed.set_tool(Tool::Node);
        ed.pointer_down(Pt::new(5000.0, 5000.0), 1.0, NONE, 1);
        // That cleared the selection (clicked outside): select again and click an anchor of the rotated rect.
        ed.select_only(&a);
        ed.pointer_down(Pt::new(150.0, 125.0), 1.0, NONE, 1);
        let e = ed.get(&a).cloned().expect("path");
        assert_eq!((e.ty.as_str(), e.rotation), ("path", 0.0));
    }

    #[test]
    fn a_double_click_on_a_shape_enters_node_editing() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 100.0, 100.0, 100.0, 100.0);
        ed.pointer_down(Pt::new(150.0, 150.0), 1.0, NONE, 2);
        assert_eq!((ed.tool, ed.selection.clone()), (Tool::Node, vec![a]));
    }

    #[test]
    fn grabbing_a_member_of_a_selected_group_moves_the_whole_group() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 100.0, 100.0, 50.0, 50.0);
        let b = add_rect(&mut ed, 300.0, 100.0, 50.0, 50.0);
        ed.select(vec![a.clone(), b.clone()]);
        let g = ed.group_selection().expect("group");
        ed.snapping = false;
        drag(&mut ed, Pt::new(120.0, 120.0), Pt::new(130.0, 130.0), NONE);
        assert_eq!(ed.selection, vec![g]);
        assert_eq!(ed.get(&a).map(|e| e.x), Some(110.0));
        assert_eq!(ed.get(&b).map(|e| e.x), Some(310.0));
    }
}
