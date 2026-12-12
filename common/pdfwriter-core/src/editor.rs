//! The editing state of a document: the current page, the selection and the undo / redo history, and every
//! operation of the editor (annotations and pages). The window drives it; it knows nothing of the screen.
//!
//! History works as in the web editor: a snapshot of the pages is taken BEFORE a change ([`Editor::checkpoint`]);
//! a gesture (a drag, a resize) takes one checkpoint at its first movement and then mutates freely.

use serde_json::Value;

use crate::annotation::{Annotation, Handle, Rect};
use crate::document::{Document, Page};

/// How many steps of history are kept.
const HISTORY: usize = 100;

#[derive(Debug, Clone)]
struct Snapshot {
    pages: Vec<Page>,
    page: usize,
}

/// Where an element goes in the stacking order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Front,
    Back,
    Forward,
    Backward,
}

/// The editor of one document.
#[derive(Debug, Clone)]
pub struct Editor {
    pub doc: Document,
    /// The index of the page shown.
    pub page: usize,
    /// The ids of the selected annotations (of the current page).
    pub selection: Vec<String>,
    /// Whether the document changed since it was opened or saved.
    pub dirty: bool,
    /// Counts every change (and undo / redo): a save that finishes later knows whether the document moved on.
    pub revision: u64,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    clipboard: Vec<Annotation>,
}

impl Editor {
    pub fn new(doc: Document) -> Editor {
        Editor { doc, page: 0, selection: Vec::new(), dirty: false, revision: 0, undo: Vec::new(), redo: Vec::new(), clipboard: Vec::new() }
    }

    pub fn current_page(&self) -> &Page {
        &self.doc.pages[self.page.min(self.doc.pages.len().saturating_sub(1))]
    }

    fn current_page_mut(&mut self) -> &mut Page {
        let i = self.page.min(self.doc.pages.len().saturating_sub(1));
        &mut self.doc.pages[i]
    }

    /// The 1-based number of the current page.
    pub fn page_number(&self) -> u32 {
        self.page as u32 + 1
    }

    pub fn set_page(&mut self, index: usize) {
        let i = index.min(self.doc.pages.len().saturating_sub(1));
        if i != self.page {
            self.page = i;
            self.selection.clear();
        }
    }

    // -- History ------------------------------------------------------------------------------------------------

    fn snapshot(&self) -> Snapshot {
        Snapshot { pages: self.doc.pages.clone(), page: self.page }
    }

    /// Records the state before a change: call it once before mutating.
    pub fn checkpoint(&mut self) {
        let s = self.snapshot();
        self.undo.push(s);
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.dirty = true;
        self.revision += 1;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        let now = self.snapshot();
        self.redo.push(now);
        self.restore(prev);
        true
    }

    /// Takes the last history step back without keeping it for redo (an abandoned creation leaves no trace).
    pub fn discard_last_step(&mut self) -> bool {
        let Some(prev) = self.undo.pop() else { return false };
        self.restore(prev);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        let now = self.snapshot();
        self.undo.push(now);
        self.restore(next);
        true
    }

    fn restore(&mut self, s: Snapshot) {
        self.doc.pages = s.pages;
        self.page = s.page.min(self.doc.pages.len().saturating_sub(1));
        self.dirty = true;
        self.revision += 1;
        self.prune_selection();
    }

    /// Marks the document as saved.
    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    fn prune_selection(&mut self) {
        let ids: Vec<String> = self.current_page().annotations.iter().map(|a| a.id().to_string()).collect();
        self.selection.retain(|s| ids.contains(s));
    }

    // -- Selection ----------------------------------------------------------------------------------------------

    pub fn annotation(&self, id: &str) -> Option<&Annotation> {
        self.current_page().annotations.iter().find(|a| a.id() == id)
    }

    pub fn annotation_mut(&mut self, id: &str) -> Option<&mut Annotation> {
        self.current_page_mut().annotations.iter_mut().find(|a| a.id() == id)
    }

    pub fn selected(&self) -> Vec<&Annotation> {
        self.selection.iter().filter_map(|id| self.annotation(id)).collect()
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selection.iter().any(|s| s == id)
    }

    /// The topmost annotation under `p` (page points).
    pub fn hit_test(&self, p: (f64, f64), tolerance: f64) -> Option<String> {
        self.current_page().annotations.iter().rev().find(|a| a.hit(p, tolerance)).map(|a| a.id().to_string())
    }

    pub fn select_only(&mut self, id: Option<&str>) {
        self.selection = id.map(|i| vec![i.to_string()]).unwrap_or_default();
    }

    pub fn toggle_selection(&mut self, id: &str) {
        if let Some(i) = self.selection.iter().position(|s| s == id) {
            self.selection.remove(i);
        } else {
            self.selection.push(id.to_string());
        }
    }

    pub fn select_all(&mut self) {
        self.selection = self.current_page().annotations.iter().map(|a| a.id().to_string()).collect();
    }

    /// Selects what the rectangle touches (adds to the selection when `additive`).
    pub fn select_in_rect(&mut self, r: Rect, additive: bool) {
        let hit: Vec<String> = self.current_page().annotations.iter().filter(|a| a.bbox().intersects(&r)).map(|a| a.id().to_string()).collect();
        if additive {
            for id in hit {
                if !self.is_selected(&id) {
                    self.selection.push(id);
                }
            }
        } else {
            self.selection = hit;
        }
    }

    /// The union of the selected boxes.
    pub fn selection_bounds(&self) -> Option<Rect> {
        self.selected().iter().map(|a| a.bbox()).reduce(|a, b| a.union(&b))
    }

    // -- Annotations ------------------------------------------------------------------------------------------

    /// Adds `a` on top of the current page and selects it.
    pub fn add_annotation(&mut self, a: Annotation) {
        self.checkpoint();
        let id = a.id().to_string();
        self.current_page_mut().annotations.push(a);
        self.selection = vec![id];
    }

    pub fn delete_selected(&mut self) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        self.checkpoint();
        let sel = std::mem::take(&mut self.selection);
        self.current_page_mut().annotations.retain(|a| !sel.iter().any(|s| s == a.id()));
        true
    }

    /// Moves the selection by `(dx, dy)` without a checkpoint (a drag took it).
    pub fn translate_selected(&mut self, dx: f64, dy: f64) {
        let sel = self.selection.clone();
        for a in self.current_page_mut().annotations.iter_mut().filter(|a| sel.iter().any(|s| s == a.id())) {
            a.translate(dx, dy);
        }
    }

    /// Moves the selection with the keyboard.
    pub fn nudge(&mut self, dx: f64, dy: f64) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        self.checkpoint();
        self.translate_selected(dx, dy);
        true
    }

    /// Replaces an annotation by `new` (same id) without a checkpoint: what a resize drag does.
    pub fn replace(&mut self, new: Annotation) {
        let id = new.id().to_string();
        if let Some(a) = self.annotation_mut(&id) {
            *a = new;
        }
    }

    /// Applies `f` to every selected annotation, as one history step.
    pub fn edit_selected(&mut self, mut f: impl FnMut(&mut Annotation)) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        self.checkpoint();
        let sel = self.selection.clone();
        for a in self.current_page_mut().annotations.iter_mut().filter(|a| sel.iter().any(|s| s == a.id())) {
            f(a);
        }
        true
    }

    /// Sets a field of every selected annotation (`null` removes it), one history step.
    pub fn set_prop(&mut self, key: &str, value: Value) -> bool {
        self.edit_selected(|a| {
            if value.is_null() {
                a.remove(key);
            } else {
                a.set(key, value.clone());
            }
        })
    }

    /// Sets the position, size or rotation of the single selected annotation (`x`, `y`, `w`, `h`, `rotation`).
    pub fn set_geometry(&mut self, field: &str, v: f64) -> bool {
        let [id] = self.selection.as_slice() else { return false };
        let id = id.clone();
        let Some(a) = self.annotation(&id) else { return false };
        let b = a.bbox();
        let mut a2 = a.clone();
        match field {
            "x" => a2.move_to(v, b.y),
            "y" => a2.move_to(b.x, v),
            "w" if a2.kind().is_boxed() || a2.kind().is_segment() => a2.set_bbox(Rect::new(b.x, b.y, v.max(1.0), b.h)),
            "h" if a2.kind().is_boxed() || a2.kind().is_segment() => a2.set_bbox(Rect::new(b.x, b.y, b.w, v.max(1.0))),
            "rotation" => a2.set_rotation(v),
            _ => return false,
        }
        self.checkpoint();
        self.replace(a2);
        true
    }

    /// Changes the stacking order of the selection.
    pub fn reorder_selected(&mut self, mode: Order) -> bool {
        if self.selection.is_empty() {
            return false;
        }
        self.checkpoint();
        let sel = self.selection.clone();
        let list = &mut self.current_page_mut().annotations;
        match mode {
            Order::Front | Order::Back => {
                let (picked, rest): (Vec<Annotation>, Vec<Annotation>) = std::mem::take(list).into_iter().partition(|a| sel.iter().any(|s| s == a.id()));
                *list = if mode == Order::Front { rest.into_iter().chain(picked).collect() } else { picked.into_iter().chain(rest).collect() };
            }
            Order::Forward => {
                for i in (0..list.len().saturating_sub(1)).rev() {
                    if sel.iter().any(|s| s == list[i].id()) && !sel.iter().any(|s| s == list[i + 1].id()) {
                        list.swap(i, i + 1);
                    }
                }
            }
            Order::Backward => {
                for i in 1..list.len() {
                    if sel.iter().any(|s| s == list[i].id()) && !sel.iter().any(|s| s == list[i - 1].id()) {
                        list.swap(i, i - 1);
                    }
                }
            }
        }
        true
    }

    /// Copies the selection to the editor's clipboard.
    pub fn copy_selection(&mut self) -> bool {
        let copied: Vec<Annotation> = self.selected().into_iter().cloned().collect();
        let any = !copied.is_empty();
        if any {
            self.clipboard = copied;
        }
        any
    }

    /// Pastes the clipboard, offset by 12 points, with ids from `fresh`.
    pub fn paste(&mut self, mut fresh: impl FnMut() -> String) -> bool {
        if self.clipboard.is_empty() {
            return false;
        }
        self.checkpoint();
        let page = self.page_number();
        let mut ids = Vec::new();
        for mut a in self.clipboard.clone() {
            a.base.id = fresh();
            a.base.page = page;
            a.translate(12.0, 12.0);
            ids.push(a.base.id.clone());
            self.current_page_mut().annotations.push(a);
        }
        self.selection = ids;
        true
    }

    /// Copies then removes the selection.
    pub fn cut_selection(&mut self) -> bool {
        self.copy_selection() && self.delete_selected()
    }

    /// Duplicates the selection in place (offset by 12 points).
    pub fn duplicate_selected(&mut self, fresh: impl FnMut() -> String) -> bool {
        let saved = std::mem::take(&mut self.clipboard);
        let ok = self.copy_selection() && self.paste(fresh);
        if !ok {
            self.clipboard = saved;
        }
        ok
    }

    /// Resizes `id` as a drag of `handle` to `p` does, from `original` (the element as the drag began).
    pub fn resize_from(&mut self, original: &Annotation, handle: Handle, p: (f64, f64), keep_ratio: bool) {
        let resized = original.resized(handle, p, keep_ratio);
        self.replace(resized);
    }

    // -- Pages ------------------------------------------------------------------------------------------------

    /// Adds a blank page after `after` (an index; `None`: at the end) with the size of the current page, and shows it.
    pub fn add_page(&mut self, after: Option<usize>, id: &str) {
        self.checkpoint();
        let (w, h) = self.current_page().display_size();
        let at = after.map_or(self.doc.pages.len(), |i| (i + 1).min(self.doc.pages.len()));
        self.doc.insert_page(at, Page::blank(id, w, h));
        self.page = at;
        self.selection.clear();
    }

    /// Deletes a page (never the last one).
    pub fn delete_page(&mut self, index: usize) -> bool {
        if self.doc.pages.len() <= 1 || index >= self.doc.pages.len() {
            return false;
        }
        self.checkpoint();
        self.doc.remove_page(index);
        if self.page > index || self.page >= self.doc.pages.len() {
            self.page = self.page.saturating_sub(1).min(self.doc.pages.len() - 1);
        }
        self.selection.clear();
        true
    }

    /// Turns a page a quarter turn clockwise.
    pub fn rotate_page(&mut self, index: usize) -> bool {
        if index >= self.doc.pages.len() {
            return false;
        }
        self.checkpoint();
        self.doc.rotate_page_90(index);
        true
    }

    /// Moves a page; the current page follows the page it was.
    pub fn move_page(&mut self, from: usize, to: usize) -> bool {
        if from >= self.doc.pages.len() || to >= self.doc.pages.len() || from == to {
            return false;
        }
        self.checkpoint();
        let current_id = self.current_page().id.clone();
        self.doc.move_page(from, to);
        self.page = self.doc.page_index(&current_id).unwrap_or(0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> Editor {
        let mut e = Editor::new(Document::new("T", &["p1".to_string(), "p2".to_string()]));
        for (i, x) in [10.0, 60.0, 110.0].iter().enumerate() {
            e.add_annotation(Annotation::new_shape(&format!("r{i}"), "rect", 1, *x, 10.0, 40.0, 40.0, "#000000", ""));
        }
        e
    }

    fn ids(e: &Editor) -> Vec<String> {
        e.current_page().annotations.iter().map(|a| a.id().to_string()).collect()
    }

    #[test]
    fn adding_selects_and_undo_redo_restore() {
        let mut e = editor();
        assert_eq!(e.selection, vec!["r2"]);
        assert!(e.dirty);
        assert!(e.undo());
        assert_eq!(ids(&e), vec!["r0", "r1"]);
        assert!(e.selection.is_empty(), "the selection follows what still exists");
        assert!(e.redo());
        assert_eq!(ids(&e), vec!["r0", "r1", "r2"]);
        assert!(!e.redo());
        // A new change clears the redo stack.
        e.undo();
        e.delete_selected();
        e.select_only(Some("r0"));
        e.delete_selected();
        assert!(!e.can_redo());
        while e.undo() {}
        assert!(ids(&e).is_empty());
    }

    #[test]
    fn hit_testing_finds_the_topmost_and_rubber_band_selects() {
        let mut e = editor();
        e.add_annotation(Annotation::new_shape("over", "rect", 1, 20.0, 20.0, 40.0, 40.0, "#000", ""));
        assert_eq!(e.hit_test((30.0, 30.0), 0.0).as_deref(), Some("over"));
        assert_eq!(e.hit_test((12.0, 12.0), 0.0).as_deref(), Some("r0"));
        assert_eq!(e.hit_test((300.0, 300.0), 0.0), None);
        e.select_in_rect(Rect::new(0.0, 0.0, 70.0, 30.0), false);
        assert_eq!(e.selection, vec!["r0", "r1", "over"]);
        e.select_in_rect(Rect::new(100.0, 0.0, 100.0, 30.0), true);
        assert_eq!(e.selection.len(), 4);
        e.toggle_selection("r0");
        assert!(!e.is_selected("r0"));
        e.select_all();
        assert_eq!(e.selection.len(), 4);
        assert!(e.selection_bounds().is_some());
    }

    #[test]
    fn moving_nudging_and_deleting() {
        let mut e = editor();
        e.select_only(Some("r0"));
        assert!(e.nudge(5.0, 0.0));
        assert_eq!(e.annotation("r0").map(|a| a.base.x), Some(15.0));
        e.checkpoint();
        e.translate_selected(10.0, 10.0);
        assert_eq!(e.annotation("r0").map(|a| (a.base.x, a.base.y)), Some((25.0, 20.0)));
        e.undo();
        assert_eq!(e.annotation("r0").map(|a| a.base.x), Some(15.0));
        assert!(e.delete_selected());
        assert!(!e.delete_selected());
        assert_eq!(ids(&e), vec!["r1", "r2"]);
    }

    #[test]
    fn properties_geometry_and_rotation_of_the_selection() {
        let mut e = editor();
        e.select_only(Some("r1"));
        assert!(e.set_prop("strokeColor", Value::String("#00ff00".into())));
        assert_eq!(e.annotation("r1").and_then(|a| a.string("strokeColor")).map(str::to_string).as_deref(), Some("#00ff00"));
        assert!(e.set_prop("fillColor", Value::Null));
        assert!(e.set_geometry("w", 100.0));
        assert!(e.set_geometry("x", 5.0));
        assert!(e.set_geometry("rotation", 450.0));
        let a = e.annotation("r1").expect("r1");
        assert_eq!((a.base.x, a.width(), a.rotation()), (5.0, 100.0, 90.0));
        assert!(!e.set_geometry("bogus", 1.0));
        e.select_all();
        assert!(!e.set_geometry("x", 1.0), "geometry applies to a single selection");
    }

    #[test]
    fn discarding_the_last_step_is_not_redoable() {
        let mut e = editor();
        let before = e.current_page().annotations.len();
        e.add_annotation(Annotation::new_shape("x", "rect", 1, 0.0, 0.0, 5.0, 5.0, "#000", ""));
        assert!(e.discard_last_step());
        assert_eq!(e.current_page().annotations.len(), before);
        assert!(!e.can_redo());
    }

    #[test]
    fn edit_selected_is_one_history_step_over_the_whole_selection() {
        let mut e = editor();
        e.select_all();
        let before = e.revision;
        assert!(e.edit_selected(|a| a.set("strokeColor", "#123456")));
        assert_eq!(e.revision, before + 1);
        assert!(e.current_page().annotations.iter().all(|a| a.string("strokeColor") == Some("#123456")));
        e.undo();
        assert!(e.current_page().annotations.iter().all(|a| a.string("strokeColor") == Some("#000000")));
        e.selection.clear();
        assert!(!e.edit_selected(|_| {}));
    }

    #[test]
    fn stacking_order() {
        let mut e = editor();
        e.select_only(Some("r0"));
        e.reorder_selected(Order::Front);
        assert_eq!(ids(&e), vec!["r1", "r2", "r0"]);
        e.reorder_selected(Order::Backward);
        assert_eq!(ids(&e), vec!["r1", "r0", "r2"]);
        e.reorder_selected(Order::Back);
        assert_eq!(ids(&e), vec!["r0", "r1", "r2"]);
        e.reorder_selected(Order::Forward);
        assert_eq!(ids(&e), vec!["r1", "r0", "r2"]);
    }

    #[test]
    fn copy_paste_and_duplicate_use_fresh_ids() {
        let mut e = editor();
        e.select_only(Some("r0"));
        assert!(e.copy_selection());
        let mut n = 0;
        assert!(e.paste(|| {
            n += 1;
            format!("c{n}")
        }));
        assert_eq!(e.selection, vec!["c1"]);
        assert_eq!(e.annotation("c1").map(|a| a.base.x), Some(22.0));
        assert!(e.duplicate_selected(|| "d1".into()));
        assert_eq!(e.selection, vec!["d1"]);
        assert!(e.cut_selection());
        assert!(e.annotation("d1").is_none());
        assert!(e.paste(|| "z".into()), "the cut element is on the clipboard");
    }

    #[test]
    fn page_operations_keep_the_current_page_coherent() {
        let mut e = editor();
        e.add_page(None, "p3");
        assert_eq!((e.doc.pages.len(), e.page), (3, 2));
        e.add_page(Some(0), "p4");
        assert_eq!((e.doc.pages[1].id.as_str(), e.page), ("p4", 1));
        assert!(e.move_page(1, 3));
        assert_eq!(e.current_page().id, "p4", "the current page follows");
        assert_eq!(e.page, 3);
        assert!(e.delete_page(3));
        assert_eq!(e.page, 2);
        assert!(e.rotate_page(0));
        assert_eq!(e.doc.pages[0].rotation, 90);
        e.undo();
        assert_eq!(e.doc.pages[0].rotation, 0);
        e.set_page(9);
        assert_eq!(e.page, 2);
        // The last page is never deleted.
        while e.doc.pages.len() > 1 {
            let n = e.doc.pages.len() - 1;
            assert!(e.delete_page(n));
        }
        assert!(!e.delete_page(0));
    }

    #[test]
    fn a_resize_drag_is_one_history_step() {
        let mut e = editor();
        e.select_only(Some("r0"));
        let original = e.annotation("r0").cloned().expect("r0");
        e.checkpoint();
        e.resize_from(&original, Handle::Se, (100.0, 100.0), false);
        e.resize_from(&original, Handle::Se, (120.0, 130.0), false);
        let a = e.annotation("r0").expect("r0");
        assert_eq!((a.width(), a.height()), (110.0, 120.0));
        e.undo();
        assert_eq!(e.annotation("r0").map(|a| a.width()), Some(40.0));
    }

    #[test]
    fn mark_saved_clears_the_flag_until_the_next_change() {
        let mut e = editor();
        e.mark_saved();
        assert!(!e.dirty);
        e.select_all();
        e.nudge(1.0, 1.0);
        assert!(e.dirty);
    }
}
