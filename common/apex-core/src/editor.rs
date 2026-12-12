//! The editing engine of Apex: the document, the selection, the undo / redo history and every command the
//! window's ribbon, panels and keyboard call (create, delete, duplicate, copy / paste, group, reorder, style,
//! geometry, align). Pointer gestures live in [`crate::gesture`], the selection chrome in [`crate::overlay`].
//!
//! No clock, no I/O: ids come from a seeded generator the window seeds once (UUID-shaped strings, like the web's
//! `uid()`), so everything here is unit-testable.

use std::collections::{HashMap, HashSet};

use crate::doc::Doc;
use crate::element::{Element, Fill, Kind, PathPoint, Stroke};
use crate::geom::{Pt, Rect};
use crate::gesture::{Gesture, PenState};
use crate::ops::{self, elem_bbox, union_bounds};
use crate::shapes::{regen_shape_points, to_path};
use crate::tree::{descendant_ids, expand_unit, prune_empty_groups, selection_leaves};

/// The tools of the tools column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Select,
    Node,
    Rect,
    Ellipse,
    Line,
    Polygon,
    Star,
    Pen,
    Text,
    Hand,
    Zoom,
}

/// The names given to new layers (the window localises them).
#[derive(Debug, Clone, PartialEq)]
pub struct Names {
    pub rect: String,
    pub ellipse: String,
    pub line: String,
    pub path: String,
    pub text: String,
    pub text_default: String,
    pub group: String,
    pub polygon: String,
    pub star: String,
}

impl Default for Names {
    fn default() -> Self {
        Self {
            rect: "Rectangle".into(),
            ellipse: "Ellipse".into(),
            line: "Line".into(),
            path: "Path".into(),
            text: "Text".into(),
            text_default: "Text".into(),
            group: "Group".into(),
            polygon: "Polygon".into(),
            star: "Star".into(),
        }
    }
}

/// Where an element goes in its stack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reorder {
    Front,
    Forward,
    Backward,
    Back,
}

/// How the selection is aligned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    HCenter,
    Right,
    Top,
    VCenter,
    Bottom,
}

/// The editor (see the module doc).
#[derive(Debug)]
pub struct Editor {
    pub doc: Doc,
    pub selection: Vec<String>,
    /// Selected anchors of the path being node-edited.
    pub node_sel: Vec<usize>,
    pub tool: Tool,
    pub names: Names,
    /// Fill and stroke colours new shapes get.
    pub cur_fill: String,
    pub cur_stroke: String,
    pub cur_stroke_width: f64,
    /// Sides of the polygon tool, spikes of the star tool.
    pub polygon_sides: u32,
    pub star_spikes: u32,
    pub(crate) gesture: Gesture,
    pub(crate) pen: Option<PenState>,
    /// Snap guides of the move in progress (for the overlay).
    pub snap_lines: Vec<crate::snap::SnapLine>,
    pub snapping: bool,
    clipboard: Vec<Element>,
    undo: Vec<Doc>,
    redo: Vec<Doc>,
    dirty: bool,
    seed: u64,
}

const HISTORY_LIMIT: usize = 100;

impl Editor {
    pub fn new(doc: Doc, seed: u64) -> Editor {
        Editor {
            doc,
            selection: Vec::new(),
            node_sel: Vec::new(),
            tool: Tool::Select,
            names: Names::default(),
            cur_fill: "#4a90d9".into(),
            cur_stroke: "#1a1a1a".into(),
            cur_stroke_width: 2.0,
            polygon_sides: 6,
            star_spikes: 5,
            gesture: Gesture::None,
            pen: None,
            snap_lines: Vec::new(),
            snapping: true,
            clipboard: Vec::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            dirty: false,
            seed: seed | 1,
        }
    }

    /// A new UUID-shaped id (xorshift: not cryptographic, only unique enough for ids inside a document).
    pub fn new_id(&mut self) -> String {
        let mut next = || {
            let mut x = self.seed;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.seed = x;
            x
        };
        let (a, b) = (next(), next());
        format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}", (a >> 32) as u32, (a >> 16) as u16, (a & 0xfff) as u16, 0x8000 | ((b >> 48) as u16 & 0x3fff), b & 0xffff_ffff_ffff)
    }

    // -- History ---------------------------------------------------------------------------------------

    /// Records the document as it is, before an edit.
    pub fn checkpoint(&mut self) {
        self.undo.push(self.doc.clone());
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
    }

    /// Drops the last checkpoint (a gesture that ended up changing nothing).
    pub fn discard_checkpoint(&mut self) {
        self.undo.pop();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.doc, prev));
            self.after_history();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.doc, next));
            self.after_history();
        }
    }

    fn after_history(&mut self) {
        self.dirty = true;
        self.gesture = Gesture::None;
        self.pen = None;
        let ids: HashSet<&str> = self.doc.elements.iter().map(|e| e.id.as_str()).collect();
        self.selection.retain(|s| ids.contains(s.as_str()));
        self.node_sel.clear();
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }
    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }
    /// Marks the document modified without a history entry.
    pub fn touch(&mut self) {
        self.dirty = true;
    }

    // -- Queries ---------------------------------------------------------------------------------------

    pub fn get(&self, id: &str) -> Option<&Element> {
        self.doc.element(id)
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selection.iter().any(|s| s == id)
    }

    /// The selected elements as they are in the document.
    pub fn selected(&self) -> Vec<&Element> {
        self.selection.iter().filter_map(|id| self.doc.element(id)).collect()
    }

    /// The leaves the selection covers (a selected group stands for its content).
    pub fn selected_leaves(&self) -> Vec<&Element> {
        selection_leaves(&self.doc.elements, &self.selection)
    }

    /// The ids a transform of the selection touches (containers expand to their subtree).
    pub fn unit_ids(&self) -> Vec<String> {
        expand_unit(&self.doc.elements, &self.selection)
    }

    /// The world box of the selection.
    pub fn selection_bounds(&self) -> Option<Rect> {
        union_bounds(self.selected_leaves())
    }

    /// A single selected leaf, if the selection is exactly that.
    pub fn single_leaf(&self) -> Option<&Element> {
        if self.selection.len() == 1 {
            self.get(&self.selection[0]).filter(|e| !e.is_container())
        } else {
            None
        }
    }

    /// The topmost selectable leaf under `p`: visible, not locked (nor in a locked group), not a symmetry clone.
    pub fn pick(&self, p: Pt, zoom: f64) -> Option<String> {
        let els = &self.doc.elements;
        crate::tree::render_leaves(els)
            .into_iter()
            .rev()
            .map(|(e, _)| e)
            .find(|e| !crate::tree::eff_locked(els, e) && e.sym_of.is_none() && ops::hit_test(e, p, zoom))
            .map(|e| e.id.clone())
    }

    /// The leaves whose box touches `r` (marquee selection).
    pub fn leaves_in_rect(&self, r: &Rect) -> Vec<String> {
        let els = &self.doc.elements;
        els.iter()
            .filter(|e| !e.is_container() && e.sym_of.is_none() && !crate::tree::eff_hidden(els, e) && !crate::tree::eff_locked(els, e) && ops::world_bounds(e).intersects(r))
            .map(|e| e.id.clone())
            .collect()
    }

    // -- Selection ---------------------------------------------------------------------------------------

    pub fn select(&mut self, ids: Vec<String>) {
        if self.selection != ids {
            self.node_sel.clear();
        }
        self.selection = ids;
    }

    pub fn select_only(&mut self, id: &str) {
        self.select(vec![id.to_string()]);
    }

    pub fn toggle_selected(&mut self, id: &str) {
        if let Some(i) = self.selection.iter().position(|s| s == id) {
            self.selection.remove(i);
        } else {
            self.selection.push(id.to_string());
        }
        self.node_sel.clear();
    }

    pub fn clear_selection(&mut self) {
        self.select(Vec::new());
    }

    /// Selects every selectable top-level element.
    pub fn select_all(&mut self) {
        let ids = self.doc.elements.iter().filter(|e| e.parent_id.is_none() && !e.locked && e.visible).map(|e| e.id.clone()).collect();
        self.select(ids);
    }

    pub fn set_tool(&mut self, tool: Tool) {
        if self.tool != tool {
            self.pen = None;
            self.gesture = Gesture::None;
            self.node_sel.clear();
        }
        self.tool = tool;
    }

    // -- Creating ----------------------------------------------------------------------------------------

    fn next_z(&self, parent: Option<&str>) -> f64 {
        self.doc.elements.iter().filter(|e| e.parent_id.as_deref() == parent).map(|e| e.z_index).fold(-1.0, f64::max) + 1.0
    }

    /// The paint new shapes get.
    pub fn style_new(&self, e: &mut Element, filled: bool) {
        e.fill = if filled { Fill::solid(&self.cur_fill) } else { Fill::None };
        e.stroke = Some(Stroke::new(&self.cur_stroke, self.cur_stroke_width));
    }

    /// Adds `el` on top of its level and returns its id. The caller checkpoints.
    pub fn add_element(&mut self, mut el: Element) -> String {
        if el.id.is_empty() {
            el.id = self.new_id();
        }
        el.z_index = self.next_z(el.parent_id.as_deref());
        let id = el.id.clone();
        self.doc.elements.push(el);
        self.dirty = true;
        id
    }

    /// A rectangle of the current style.
    pub fn make_rect(&mut self, r: Rect) -> Element {
        let (id, name) = (self.new_id(), self.names.rect.clone());
        let mut e = Element::with_type(&id, "rect", &name);
        (e.x, e.y, e.w, e.h) = (r.x, r.y, r.w, r.h);
        e.corner_radius = Some(0.0);
        self.style_new(&mut e, true);
        e
    }

    pub fn make_ellipse(&mut self, r: Rect) -> Element {
        let (id, name) = (self.new_id(), self.names.ellipse.clone());
        let mut e = Element::with_type(&id, "ellipse", &name);
        (e.x, e.y, e.w, e.h) = (r.x, r.y, r.w, r.h);
        self.style_new(&mut e, true);
        e
    }

    /// An open two-anchor path.
    pub fn make_line(&mut self, a: Pt, b: Pt) -> Element {
        let (id, name) = (self.new_id(), self.names.line.clone());
        let mut e = Element::with_type(&id, "path", &name);
        e.points = Some(vec![PathPoint::at(a.x, a.y), PathPoint::at(b.x, b.y)]);
        e.closed = Some(false);
        self.style_new(&mut e, false);
        ops::refresh_box(&mut e);
        e
    }

    /// A parametric polygon (`sides`) or star (`spikes`) fitted to `r`.
    pub fn make_polygon(&mut self, r: Rect, star: bool) -> Element {
        let name = if star { self.names.star.clone() } else { self.names.polygon.clone() };
        let id = self.new_id();
        let mut e = Element::with_type(&id, "path", &name);
        (e.x, e.y, e.w, e.h) = (r.x, r.y, r.w, r.h);
        e.closed = Some(true);
        if star {
            e.shape = Some("star".into());
            e.spikes = Some(self.star_spikes.max(3) as f64);
            e.inner_ratio = Some(0.45);
        } else {
            e.shape = Some("polygon".into());
            e.sides = Some(self.polygon_sides.max(3) as f64);
        }
        self.style_new(&mut e, true);
        e.points = Some(regen_shape_points(&e));
        e
    }

    /// A single-line text of the current stroke colour (dark by default).
    pub fn make_text(&mut self, at: Pt, text: &str) -> Element {
        let (id, name) = (self.new_id(), self.names.text.clone());
        let mut e = Element::with_type(&id, "text", &name);
        e.text = Some(text.to_string());
        e.font_size = Some(32.0);
        e.font_family = Some("Inter".into());
        e.font_weight = Some(400.0);
        e.italic = Some(false);
        e.align = Some("left".into());
        e.fill = Fill::solid(&self.cur_stroke);
        let (w, h) = crate::render::estimate_text_size(text, 32.0);
        (e.x, e.y, e.w, e.h) = (at.x, at.y, w, h);
        e
    }

    /// An open or closed path through `points` (the pen tool's result).
    pub fn make_path(&mut self, points: Vec<PathPoint>, closed: bool) -> Element {
        let (id, name) = (self.new_id(), self.names.path.clone());
        let mut e = Element::with_type(&id, "path", &name);
        e.points = Some(points);
        e.closed = Some(closed);
        self.style_new(&mut e, closed);
        ops::refresh_box(&mut e);
        e
    }

    /// Adds the default text at `at` as a new selected element (checkpointed).
    pub fn add_text(&mut self, at: Pt) -> String {
        self.checkpoint();
        let text = self.names.text_default.clone();
        let e = self.make_text(at, &text);
        let id = self.add_element(e);
        self.select_only(&id);
        id
    }

    // -- Deleting, copying ---------------------------------------------------------------------------------

    /// Removes the selection (and the content of selected groups) and the groups it empties.
    pub fn delete_selection(&mut self) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        self.checkpoint();
        let mut gone: HashSet<String> = self.selection.iter().cloned().collect();
        for id in self.selection.clone() {
            gone.extend(descendant_ids(&self.doc.elements, &id));
        }
        self.doc.elements.retain(|e| !gone.contains(&e.id));
        prune_empty_groups(&mut self.doc.elements);
        self.selection.clear();
        self.node_sel.clear();
        true
    }

    /// Deep copies of `roots` (subtrees included) from `source` with fresh ids and remapped parents, offset by
    /// `(dx, dy)`. The roots of the copies keep their original parent id.
    fn clone_subtrees(&mut self, source: &[Element], roots: &[String], dx: f64, dy: f64) -> Vec<Element> {
        let mut take: Vec<&Element> = Vec::new();
        let mut seen: HashSet<&str> = HashSet::new();
        for id in roots {
            if let Some(e) = source.iter().find(|e| &e.id == id) {
                if seen.insert(e.id.as_str()) {
                    take.push(e);
                }
                let ds = descendant_ids(source, id);
                for d in source.iter().filter(|e| ds.contains(&e.id)) {
                    if seen.insert(d.id.as_str()) {
                        take.push(d);
                    }
                }
            }
        }
        let mut remap: HashMap<String, String> = HashMap::new();
        for e in &take {
            let nid = self.new_id();
            remap.insert(e.id.clone(), nid);
        }
        take.iter()
            .map(|e| {
                let mut c = ops::translated(e, dx, dy);
                c.id = remap.get(&e.id).cloned().unwrap_or_default();
                if let Some(p) = e.parent_id.as_ref().and_then(|p| remap.get(p)) {
                    c.parent_id = Some(p.clone());
                }
                c
            })
            .collect()
    }

    /// The roots of the selection: selected elements none of whose ancestors is selected.
    fn selection_roots(&self) -> Vec<String> {
        let sel: HashSet<&str> = self.selection.iter().map(String::as_str).collect();
        self.selection
            .iter()
            .filter(|id| {
                let mut cur = self.get(id).and_then(|e| e.parent_id.clone());
                while let Some(p) = cur {
                    if sel.contains(p.as_str()) {
                        return false;
                    }
                    cur = self.get(&p).and_then(|e| e.parent_id.clone());
                }
                true
            })
            .cloned()
            .collect()
    }

    /// Duplicates the selection offset by `(dx, dy)` and selects the copies.
    pub fn duplicate_selection(&mut self, dx: f64, dy: f64) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        self.checkpoint();
        let roots = self.selection_roots();
        let src = self.doc.elements.clone();
        let copies = self.clone_subtrees(&src, &roots, dx, dy);
        self.insert_copies(copies);
        true
    }

    /// Adds copies to the document; the roots go on top of their siblings and become the selection.
    fn insert_copies(&mut self, copies: Vec<Element>) {
        let copy_ids: HashSet<String> = copies.iter().map(|c| c.id.clone()).collect();
        let mut new_roots = Vec::new();
        for mut c in copies {
            let is_root = c.parent_id.as_ref().is_none_or(|p| !copy_ids.contains(p));
            if is_root {
                c.z_index = self.next_z(c.parent_id.as_deref());
                new_roots.push(c.id.clone());
            }
            self.doc.elements.push(c);
        }
        self.selection = new_roots;
        self.node_sel.clear();
    }

    pub fn copy_selection(&mut self) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        let roots = self.selection_roots();
        let src = self.doc.elements.clone();
        self.clipboard = self.clone_subtrees(&src, &roots, 0.0, 0.0);
        true
    }

    pub fn has_clipboard(&self) -> bool {
        !self.clipboard.is_empty()
    }

    /// Pastes the clipboard offset by `(dx, dy)` (at the top level) and selects it.
    pub fn paste(&mut self, dx: f64, dy: f64) -> bool {
        if self.clipboard.is_empty() {
            return false;
        }
        self.checkpoint();
        let clip = self.clipboard.clone();
        let clip_ids: HashSet<&str> = clip.iter().map(|e| e.id.as_str()).collect();
        let roots: Vec<String> = clip.iter().filter(|e| e.parent_id.as_deref().is_none_or(|p| !clip_ids.contains(p))).map(|e| e.id.clone()).collect();
        let mut copies = self.clone_subtrees(&clip, &roots, dx, dy);
        // Pasted roots land at the top level.
        let copy_ids: HashSet<String> = copies.iter().map(|c| c.id.clone()).collect();
        for c in copies.iter_mut() {
            if c.parent_id.as_ref().is_some_and(|p| !copy_ids.contains(p)) {
                c.parent_id = None;
            }
        }
        self.insert_copies(copies);
        true
    }

    pub fn cut_selection(&mut self) -> bool {
        if !self.copy_selection() {
            return false;
        }
        self.delete_selection()
    }

    // -- Structure -----------------------------------------------------------------------------------------

    /// Groups the selected roots into a new group at the topmost one's place.
    pub fn group_selection(&mut self) -> Option<String> {
        let roots = self.selection_roots();
        if roots.len() < 2 {
            return None;
        }
        // Only roots that share a parent can be grouped together: use the parent of the topmost root.
        let parent = roots.iter().filter_map(|id| self.get(id)).max_by(|a, b| a.z_index.total_cmp(&b.z_index)).and_then(|e| e.parent_id.clone());
        let members: Vec<String> = roots.into_iter().filter(|id| self.get(id).is_some_and(|e| e.parent_id == parent)).collect();
        if members.len() < 2 {
            return None;
        }
        self.checkpoint();
        let gid = self.new_id();
        let top = members.iter().filter_map(|id| self.get(id)).map(|e| e.z_index).fold(f64::MIN, f64::max);
        let mut g = Element::with_type(&gid, "group", &self.names.group.clone());
        g.parent_id = parent.clone();
        g.z_index = top;
        g.collapsed = Some(false);
        // The members keep their relative order inside the group.
        let mut ordered: Vec<(String, f64)> = members.iter().filter_map(|id| self.get(id).map(|e| (e.id.clone(), e.z_index))).collect();
        ordered.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (i, (id, _)) in ordered.iter().enumerate() {
            if let Some(e) = self.doc.element_mut(id) {
                e.parent_id = Some(gid.clone());
                e.z_index = i as f64;
            }
        }
        self.doc.elements.push(g);
        self.renumber_siblings(parent.as_deref());
        self.selection = vec![gid.clone()];
        Some(gid)
    }

    /// Renumbers the z-indices of the children of `parent` as 0..n in their current order.
    pub fn renumber_siblings(&mut self, parent: Option<&str>) {
        let mut sibs: Vec<(String, f64)> = self.doc.elements.iter().filter(|e| e.parent_id.as_deref() == parent).map(|e| (e.id.clone(), e.z_index)).collect();
        sibs.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (i, (id, _)) in sibs.iter().enumerate() {
            if let Some(e) = self.doc.element_mut(id) {
                e.z_index = i as f64;
            }
        }
    }

    /// Dissolves the selected groups: their children join the group's parent in the group's place.
    pub fn ungroup_selection(&mut self) -> bool {
        let groups: Vec<String> = self.selection.iter().filter(|id| self.get(id).is_some_and(|e| e.ty == "group")).cloned().collect();
        if groups.is_empty() {
            return false;
        }
        self.checkpoint();
        let mut freed = Vec::new();
        for gid in &groups {
            let Some(g) = self.get(gid).cloned() else { continue };
            let kids: Vec<String> = self.doc.elements.iter().filter(|e| e.parent_id.as_deref() == Some(gid.as_str())).map(|e| e.id.clone()).collect();
            let n = kids.len().max(1) as f64;
            for id in &kids {
                if let Some(e) = self.doc.element_mut(id) {
                    // Squeezed into the slot of the group, keeping their order.
                    e.z_index = g.z_index + (e.z_index + 1.0) / (n + 1.0) - 0.5;
                    e.parent_id = g.parent_id.clone();
                }
            }
            freed.extend(kids);
            self.doc.elements.retain(|e| &e.id != gid);
            self.renumber_siblings(g.parent_id.as_deref());
        }
        self.selection = freed;
        true
    }

    /// Moves the selected roots in their stack.
    pub fn reorder(&mut self, how: Reorder) -> bool {
        let roots = self.selection_roots();
        if roots.is_empty() {
            return false;
        }
        self.checkpoint();
        let parents: HashSet<Option<String>> = roots.iter().filter_map(|id| self.get(id)).map(|e| e.parent_id.clone()).collect();
        for parent in parents {
            let mut sibs: Vec<(String, f64)> = self.doc.elements.iter().filter(|e| e.parent_id == parent).map(|e| (e.id.clone(), e.z_index)).collect();
            sibs.sort_by(|a, b| a.1.total_cmp(&b.1));
            let mut order: Vec<String> = sibs.into_iter().map(|s| s.0).collect();
            let picked: Vec<String> = order.iter().filter(|id| roots.contains(id)).cloned().collect();
            match how {
                Reorder::Front => {
                    order.retain(|id| !picked.contains(id));
                    order.extend(picked.clone());
                }
                Reorder::Back => {
                    order.retain(|id| !picked.contains(id));
                    let mut o = picked.clone();
                    o.extend(order);
                    order = o;
                }
                Reorder::Forward => {
                    for id in picked.iter().rev() {
                        if let Some(i) = order.iter().position(|o| o == id) {
                            if i + 1 < order.len() && !picked.contains(&order[i + 1]) {
                                order.swap(i, i + 1);
                            }
                        }
                    }
                }
                Reorder::Backward => {
                    for id in &picked {
                        if let Some(i) = order.iter().position(|o| o == id) {
                            if i > 0 && !picked.contains(&order[i - 1]) {
                                order.swap(i, i - 1);
                            }
                        }
                    }
                }
            }
            for (i, id) in order.iter().enumerate() {
                if let Some(e) = self.doc.element_mut(id) {
                    e.z_index = i as f64;
                }
            }
        }
        true
    }

    /// Moves `drag` next to or into `target` (the layers panel's drag and drop).
    pub fn move_in_tree(&mut self, drag: &str, target: &str, zone: crate::tree::DropZone) -> bool {
        self.checkpoint();
        if crate::tree::move_element(&mut self.doc.elements, drag, target, zone) {
            true
        } else {
            self.discard_checkpoint();
            false
        }
    }

    pub fn set_visible(&mut self, id: &str, v: bool) {
        if self.get(id).is_some_and(|e| e.visible != v) {
            self.checkpoint();
            if let Some(e) = self.doc.element_mut(id) {
                e.visible = v;
            }
        }
    }

    pub fn set_locked(&mut self, id: &str, v: bool) {
        if self.get(id).is_some_and(|e| e.locked != v) {
            self.checkpoint();
            if let Some(e) = self.doc.element_mut(id) {
                e.locked = v;
            }
            if v {
                self.selection.retain(|s| s != id);
            }
        }
    }

    pub fn set_collapsed(&mut self, id: &str, v: bool) {
        if let Some(e) = self.doc.element_mut(id) {
            e.collapsed = Some(v);
        }
    }

    pub fn rename(&mut self, id: &str, name: &str) {
        if self.get(id).is_some_and(|e| e.name != name) {
            self.checkpoint();
            if let Some(e) = self.doc.element_mut(id) {
                e.name = name.to_string();
            }
        }
    }

    // -- Style of the selection ----------------------------------------------------------------------------

    fn edit_leaves(&mut self, f: impl Fn(&mut Element)) -> bool {
        let ids: Vec<String> = self.selected_leaves().iter().map(|e| e.id.clone()).collect();
        if ids.is_empty() {
            return false;
        }
        self.checkpoint();
        for id in ids {
            if let Some(e) = self.doc.element_mut(&id) {
                f(e);
            }
        }
        true
    }

    /// Sets the fill of the selection (and the colour new shapes get when it is solid).
    pub fn set_fill(&mut self, fill: Fill) -> bool {
        if let Fill::Solid { color, .. } = &fill {
            self.cur_fill = color.clone();
        }
        self.edit_leaves(|e| e.fill = fill.clone())
    }

    pub fn set_fill_color(&mut self, color: &str) -> bool {
        self.cur_fill = color.to_string();
        let c = color.to_string();
        self.edit_leaves(move |e| {
            let opacity = if let Fill::Solid { opacity, .. } = &e.fill { *opacity } else { 100.0 };
            e.fill = Fill::Solid { color: c.clone(), opacity };
        })
    }

    pub fn set_fill_opacity(&mut self, opacity: f64) -> bool {
        self.edit_leaves(move |e| {
            if let Fill::Solid { opacity: o, .. } = &mut e.fill {
                *o = opacity.clamp(0.0, 100.0);
            }
        })
    }

    pub fn set_stroke_color(&mut self, color: &str) -> bool {
        self.cur_stroke = color.to_string();
        let (c, w) = (color.to_string(), self.cur_stroke_width);
        self.edit_leaves(move |e| match e.stroke.as_mut() {
            Some(s) => {
                s.color = c.clone();
                if s.width <= 0.0 {
                    s.width = w.max(1.0);
                }
            }
            None => e.stroke = Some(Stroke::new(&c, w.max(1.0))),
        })
    }

    pub fn set_stroke_none(&mut self) -> bool {
        self.edit_leaves(|e| e.stroke = None)
    }

    pub fn set_stroke_width(&mut self, width: f64) -> bool {
        let (w, color) = (width.max(0.0), self.cur_stroke.clone());
        self.cur_stroke_width = w.max(0.5);
        self.edit_leaves(move |e| match e.stroke.as_mut() {
            Some(s) => s.width = w,
            None if w > 0.0 => e.stroke = Some(Stroke::new(&color, w)),
            None => {}
        })
    }

    pub fn set_stroke_opacity(&mut self, opacity: f64) -> bool {
        self.edit_leaves(move |e| {
            if let Some(s) = e.stroke.as_mut() {
                s.opacity = opacity.clamp(0.0, 100.0);
            }
        })
    }

    pub fn set_stroke_cap(&mut self, cap: &str) -> bool {
        let cap = if cap == "butt" { None } else { Some(cap.to_string()) };
        self.edit_leaves(move |e| {
            if let Some(s) = e.stroke.as_mut() {
                s.cap = cap.clone();
            }
        })
    }

    pub fn set_stroke_join(&mut self, join: &str) -> bool {
        let join = if join == "miter" { None } else { Some(join.to_string()) };
        self.edit_leaves(move |e| {
            if let Some(s) = e.stroke.as_mut() {
                s.join = join.clone();
            }
        })
    }

    pub fn set_stroke_dashed(&mut self, dashed: bool) -> bool {
        self.edit_leaves(move |e| {
            if let Some(s) = e.stroke.as_mut() {
                s.dash_array = if dashed { vec![(s.width * 3.0).max(4.0), (s.width * 2.0).max(3.0)] } else { Vec::new() };
            }
        })
    }

    /// The element opacity, 0..100.
    pub fn set_opacity(&mut self, opacity: f64) -> bool {
        self.edit_leaves(move |e| e.opacity = opacity.clamp(0.0, 100.0))
    }

    pub fn set_corner_radius(&mut self, r: f64) -> bool {
        self.edit_leaves(move |e| {
            if e.kind() == Kind::Rect {
                e.corner_radius = Some(r.max(0.0));
                e.corners = None;
            }
        })
    }

    /// Text content / font of the selected text elements.
    pub fn set_text(&mut self, text: &str) -> bool {
        let t = text.to_string();
        self.edit_leaves(move |e| {
            if e.kind() == Kind::Text {
                e.text = Some(t.clone());
                let (w, h) = crate::render::estimate_text_size(&t, e.font_size.unwrap_or(16.0));
                e.w = w;
                e.h = h;
            }
        })
    }

    pub fn set_font_size(&mut self, size: f64) -> bool {
        self.edit_leaves(move |e| {
            if e.kind() == Kind::Text {
                e.font_size = Some(size.max(1.0));
                let (w, h) = crate::render::estimate_text_size(e.text.as_deref().unwrap_or(""), size.max(1.0));
                e.w = w;
                e.h = h;
            }
        })
    }

    pub fn set_font_family(&mut self, family: &str) -> bool {
        let f = family.to_string();
        self.edit_leaves(move |e| {
            if e.kind() == Kind::Text {
                e.font_family = Some(f.clone());
            }
        })
    }

    pub fn set_font_style(&mut self, bold: bool, italic: bool) -> bool {
        self.edit_leaves(move |e| {
            if e.kind() == Kind::Text {
                e.font_weight = Some(if bold { 700.0 } else { 400.0 });
                e.italic = Some(italic);
            }
        })
    }

    pub fn set_text_align(&mut self, align: &str) -> bool {
        let a = align.to_string();
        self.edit_leaves(move |e| {
            if e.kind() == Kind::Text {
                e.align = Some(a.clone());
            }
        })
    }

    pub fn set_polygon_sides(&mut self, sides: u32) -> bool {
        self.polygon_sides = sides.clamp(3, 64);
        let n = self.polygon_sides as f64;
        self.edit_leaves(move |e| {
            if e.shape.as_deref() == Some("polygon") {
                e.sides = Some(n);
                e.points = Some(regen_shape_points(e));
            }
        })
    }

    pub fn set_star_spikes(&mut self, spikes: u32) -> bool {
        self.star_spikes = spikes.clamp(3, 64);
        let n = self.star_spikes as f64;
        self.edit_leaves(move |e| {
            if e.shape.as_deref() == Some("star") {
                e.spikes = Some(n);
                e.points = Some(regen_shape_points(e));
            }
        })
    }

    // -- Geometry of the selection ------------------------------------------------------------------------

    /// The `x, y, w, h` the properties panel shows: the box of a single leaf, else the world box of the
    /// selection.
    pub fn geometry(&self) -> Option<Rect> {
        match self.single_leaf() {
            Some(e) => Some(elem_bbox(e)),
            None => self.selection_bounds(),
        }
    }

    pub fn rotation(&self) -> Option<f64> {
        self.single_leaf().map(|e| e.rotation)
    }

    /// Moves the selection so its box starts at `(x, y)` (either may be `None`).
    pub fn set_position(&mut self, x: Option<f64>, y: Option<f64>) -> bool {
        let Some(b) = self.geometry() else { return false };
        let (dx, dy) = (x.map_or(0.0, |v| v - b.x), y.map_or(0.0, |v| v - b.y));
        if dx.abs() < 1e-9 && dy.abs() < 1e-9 {
            return false;
        }
        self.translate_selection(dx, dy)
    }

    pub fn translate_selection(&mut self, dx: f64, dy: f64) -> bool {
        let ids = self.unit_ids();
        if ids.is_empty() {
            return false;
        }
        self.checkpoint();
        for id in ids {
            if let Some(e) = self.doc.element_mut(&id) {
                ops::translate(e, dx, dy);
            }
        }
        true
    }

    /// Resizes the selection's box to `w` x `h` (either may be `None`), anchored at its top-left.
    pub fn set_size(&mut self, w: Option<f64>, h: Option<f64>) -> bool {
        let Some(b) = self.geometry() else { return false };
        let (nw, nh) = (w.unwrap_or(b.w).max(0.01), h.unwrap_or(b.h).max(0.01));
        if (nw - b.w).abs() < 1e-9 && (nh - b.h).abs() < 1e-9 {
            return false;
        }
        if let Some(e) = self.single_leaf().cloned() {
            self.checkpoint();
            let resized = ops::resize_single(&e, Rect::new(b.x, b.y, nw, nh));
            if let Some(slot) = self.doc.element_mut(&e.id) {
                *slot = resized;
            }
            return true;
        }
        let (sx, sy) = (nw / b.w.max(1e-9), nh / b.h.max(1e-9));
        let ids = self.unit_ids();
        self.checkpoint();
        for id in ids {
            if let Some(slot) = self.doc.element_mut(&id) {
                *slot = ops::scale_in_frame(slot, 0.0, 0.0, 0.0, b.x, b.y, sx, sy);
            }
        }
        true
    }

    /// Sets the rotation (degrees) of a single selected leaf about its centre.
    pub fn set_rotation(&mut self, deg: f64) -> bool {
        let Some(e) = self.single_leaf().map(|e| e.id.clone()) else { return false };
        self.checkpoint();
        if let Some(el) = self.doc.element_mut(&e) {
            el.rotation = ((deg % 360.0) + 360.0) % 360.0;
        }
        true
    }

    /// Aligns the selection: several elements to their common box, one element to the first artboard.
    pub fn align(&mut self, how: Align) -> bool {
        let roots = self.selection_roots();
        if roots.is_empty() {
            return false;
        }
        let target = if roots.len() > 1 {
            match self.selection_bounds() {
                Some(b) => b,
                None => return false,
            }
        } else {
            match self.doc.artboards.first() {
                Some(a) => Rect::new(a.x, a.y, a.width, a.height),
                None => return false,
            }
        };
        self.checkpoint();
        for root in roots {
            let ids = expand_unit(&self.doc.elements, std::slice::from_ref(&root));
            let leaves: Vec<&Element> = ids.iter().filter_map(|id| self.doc.element(id)).filter(|e| !e.is_container()).collect();
            let Some(b) = union_bounds(leaves) else { continue };
            let (dx, dy) = match how {
                Align::Left => (target.x - b.x, 0.0),
                Align::HCenter => (target.center().x - b.center().x, 0.0),
                Align::Right => (target.right() - b.right(), 0.0),
                Align::Top => (0.0, target.y - b.y),
                Align::VCenter => (0.0, target.center().y - b.center().y),
                Align::Bottom => (0.0, target.bottom() - b.bottom()),
            };
            for id in ids {
                if let Some(e) = self.doc.element_mut(&id) {
                    ops::translate(e, dx, dy);
                }
            }
        }
        true
    }

    /// Converts the selected rects / ellipses to editable paths.
    pub fn convert_to_paths(&mut self) -> bool {
        self.edit_leaves(|e| {
            if matches!(e.kind(), Kind::Rect | Kind::Ellipse) {
                *e = to_path(e);
            }
        })
    }

    /// The first artboard's box: what the exports frame.
    pub fn artboard_rect(&self) -> Option<Rect> {
        self.doc.artboards.first().map(|a| Rect::new(a.x, a.y, a.width, a.height))
    }

    /// The box of everything on the page (artboards and elements), for "fit all".
    pub fn content_bounds(&self) -> Option<Rect> {
        let mut r = self.doc.artboards.iter().map(|a| Rect::new(a.x, a.y, a.width, a.height)).reduce(|a, b| a.union(&b));
        if let Some(b) = union_bounds(self.doc.elements.iter().filter(|e| !e.is_container())) {
            r = Some(r.map_or(b, |x| x.union(&b)));
        }
        r
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn editor() -> Editor {
        Editor::new(Doc::blank("ab"), 0x1234_5678_9abc_def0)
    }

    pub fn add_rect(ed: &mut Editor, x: f64, y: f64, w: f64, h: f64) -> String {
        ed.checkpoint();
        let r = ed.make_rect(Rect::new(x, y, w, h));
        ed.add_element(r)
    }

    #[test]
    fn ids_are_uuid_shaped_and_unique() {
        let mut ed = editor();
        let a = ed.new_id();
        let b = ed.new_id();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(a.matches('-').count(), 4);
        assert_eq!(&a[14..15], "4");
    }

    #[test]
    fn undo_and_redo_restore_the_document_and_prune_the_selection() {
        let mut ed = editor();
        let id = add_rect(&mut ed, 0.0, 0.0, 10.0, 10.0);
        ed.select_only(&id);
        assert!(ed.can_undo() && ed.is_dirty());
        ed.undo();
        assert!(ed.doc.elements.is_empty() && ed.selection.is_empty());
        assert!(ed.can_redo());
        ed.redo();
        assert_eq!(ed.doc.elements.len(), 1);
    }

    #[test]
    fn delete_removes_groups_content_and_empty_groups() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 0.0, 0.0, 10.0, 10.0);
        let b = add_rect(&mut ed, 20.0, 0.0, 10.0, 10.0);
        ed.select(vec![a, b]);
        let g = ed.group_selection().expect("group");
        assert_eq!(ed.doc.elements.len(), 3);
        ed.select_only(&g);
        assert!(ed.delete_selection());
        assert!(ed.doc.elements.is_empty());
    }

    #[test]
    fn grouping_and_ungrouping_keep_members_and_their_order() {
        let mut ed = editor();
        let ids: Vec<String> = (0..3).map(|i| add_rect(&mut ed, i as f64 * 20.0, 0.0, 10.0, 10.0)).collect();
        ed.select(vec![ids[0].clone(), ids[2].clone()]);
        let g = ed.group_selection().expect("group");
        assert_eq!(ed.get(&ids[0]).and_then(|e| e.parent_id.clone()), Some(g.clone()));
        assert!(ed.get(&ids[1]).is_some_and(|e| e.parent_id.is_none()));
        ed.select_only(&g);
        assert!(ed.ungroup_selection());
        assert!(ed.doc.elements.iter().all(|e| e.ty != "group" && e.parent_id.is_none()));
        let mut order: Vec<&Element> = ed.doc.elements.iter().collect();
        order.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));
        assert_eq!(order.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), [ids[1].as_str(), ids[0].as_str(), ids[2].as_str()]);
        assert_eq!(ed.selection.len(), 2);
    }

    #[test]
    fn duplicate_copies_a_group_with_a_remapped_subtree() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 0.0, 0.0, 10.0, 10.0);
        let b = add_rect(&mut ed, 20.0, 0.0, 10.0, 10.0);
        ed.select(vec![a, b]);
        let g = ed.group_selection().expect("group");
        ed.select_only(&g);
        assert!(ed.duplicate_selection(10.0, 10.0));
        assert_eq!(ed.doc.elements.len(), 6);
        let ng = ed.selection[0].clone();
        assert_ne!(ng, g);
        let kids: Vec<&Element> = ed.doc.elements.iter().filter(|e| e.parent_id.as_deref() == Some(ng.as_str())).collect();
        assert_eq!(kids.len(), 2);
        assert!(kids.iter().all(|k| k.x == 10.0 || k.x == 30.0), "offset applied");
    }

    #[test]
    fn copy_and_paste_work_and_undo_removes_the_paste() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 5.0, 5.0, 10.0, 10.0);
        ed.select_only(&a);
        assert!(ed.copy_selection());
        assert!(ed.paste(20.0, 20.0));
        assert_eq!(ed.doc.elements.len(), 2);
        let pasted = ed.selected()[0].clone();
        assert_eq!((pasted.x, pasted.y), (25.0, 25.0));
        assert!(pasted.z_index > ed.get(&a).map_or(0.0, |e| e.z_index));
        ed.undo();
        assert_eq!(ed.doc.elements.len(), 1);
    }

    #[test]
    fn reorder_moves_among_siblings() {
        let mut ed = editor();
        let ids: Vec<String> = (0..3).map(|i| add_rect(&mut ed, i as f64, 0.0, 5.0, 5.0)).collect();
        ed.select_only(&ids[0]);
        ed.reorder(Reorder::Front);
        assert_eq!(ed.get(&ids[0]).map(|e| e.z_index), Some(2.0));
        ed.reorder(Reorder::Backward);
        assert_eq!(ed.get(&ids[0]).map(|e| e.z_index), Some(1.0));
        ed.reorder(Reorder::Back);
        assert_eq!(ed.get(&ids[0]).map(|e| e.z_index), Some(0.0));
    }

    #[test]
    fn style_edits_apply_to_the_selected_leaves_and_to_new_shapes() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 0.0, 0.0, 10.0, 10.0);
        ed.select_only(&a);
        ed.set_fill_color("#00ff00");
        ed.set_fill_opacity(40.0);
        ed.set_stroke_width(6.0);
        ed.set_stroke_cap("round");
        ed.set_opacity(70.0);
        let e = ed.get(&a).cloned().expect("rect");
        assert_eq!(e.fill, Fill::Solid { color: "#00ff00".into(), opacity: 40.0 });
        assert_eq!((e.stroke.as_ref().map(|s| s.width), e.stroke.as_ref().and_then(|s| s.cap.clone()), e.opacity), (Some(6.0), Some("round".into()), 70.0));
        let r = ed.make_rect(Rect::new(0.0, 0.0, 1.0, 1.0));
        assert_eq!(r.fill, Fill::solid("#00ff00"), "new shapes inherit the fill colour");
        ed.set_stroke_none();
        assert!(ed.get(&a).is_some_and(|e| e.stroke.is_none()));
    }

    #[test]
    fn position_size_and_rotation_edits() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 10.0, 10.0, 100.0, 50.0);
        ed.select_only(&a);
        ed.set_position(Some(0.0), None);
        ed.set_size(Some(200.0), None);
        ed.set_rotation(45.0);
        let e = ed.get(&a).cloned().expect("rect");
        assert_eq!((e.x, e.y, e.w, e.h, e.rotation), (0.0, 10.0, 200.0, 50.0, 45.0));
        assert_eq!(ed.geometry(), Some(Rect::new(0.0, 10.0, 200.0, 50.0)));
    }

    #[test]
    fn aligning_two_shapes_uses_their_common_box_and_one_uses_the_artboard() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 0.0, 0.0, 10.0, 10.0);
        let b = add_rect(&mut ed, 100.0, 40.0, 30.0, 30.0);
        ed.select(vec![a.clone(), b.clone()]);
        ed.align(Align::Right);
        assert_eq!(ed.get(&a).map(|e| e.x), Some(120.0));
        ed.select_only(&b);
        ed.align(Align::Left);
        assert_eq!(ed.get(&b).map(|e| e.x), Some(80.0), "the artboard starts at x = 80");
    }

    #[test]
    fn pick_returns_the_topmost_unlocked_leaf() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 0.0, 0.0, 100.0, 100.0);
        let b = add_rect(&mut ed, 50.0, 50.0, 100.0, 100.0);
        assert_eq!(ed.pick(Pt::new(60.0, 60.0), 1.0), Some(b.clone()));
        ed.set_locked(&b, true);
        assert_eq!(ed.pick(Pt::new(60.0, 60.0), 1.0), Some(a));
        assert_eq!(ed.pick(Pt::new(500.0, 500.0), 1.0), None);
    }

    #[test]
    fn a_new_polygon_and_star_are_parametric_paths() {
        let mut ed = editor();
        let p = ed.make_polygon(Rect::new(0.0, 0.0, 100.0, 100.0), false);
        assert_eq!((p.shape.as_deref(), p.pts().len()), (Some("polygon"), 6));
        let s = ed.make_polygon(Rect::new(0.0, 0.0, 100.0, 100.0), true);
        assert_eq!(s.pts().len(), 10);
        ed.checkpoint();
        let id = ed.add_element(p);
        ed.select_only(&id);
        ed.set_polygon_sides(8);
        assert_eq!(ed.get(&id).map(|e| e.pts().len()), Some(8));
    }
}
