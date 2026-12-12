//! The editing session of a raster document: the document, its flattened image kept up to date by dirty
//! rectangles, the selection, the history, and every operation the editors offer (strokes, bucket, selections,
//! layer commands, undo and redo). No UI, no clock: the desktop window drives it with pointer positions.

use crate::bitmap::{Bitmap, Rect};
use crate::brush::{BrushParams, Stroke};
use crate::codec::{self, CodecError};
use crate::compose;
use crate::doc::{fresh_id, DocError, Document, LayerFile, Node, RowInfo, Slot};
use crate::fill;
use crate::history::{Cmd, History, Snapshot, Touched};
use crate::model::{LayerKind, LayerStructureItem};
use crate::selection::{SelShape, Selection};

struct ActiveStroke {
    stroke: Stroke,
    layer: String,
    /// The layer as it was when the stroke began (the history's "before").
    before: Bitmap,
}

struct MoveDrag {
    layer: String,
    original: Bitmap,
    start: (f32, f32),
    offset: (i32, i32),
}

/// An editing session.
pub struct Editor {
    doc: Document,
    history: History,
    selection: Option<Selection>,
    active: Option<String>,
    flat: Bitmap,
    flat_dirty: Option<Rect>,
    stroke: Option<ActiveStroke>,
    drag: Option<MoveDrag>,
    revision: u64,
}

impl Editor {
    pub fn new(doc: Document) -> Editor {
        let flat = Bitmap::new(doc.width, doc.height);
        let active = doc.first_raster().map(|n| n.meta.id.clone()).or_else(|| doc.nodes.first().map(|n| n.meta.id.clone()));
        let full = flat.bounds();
        Editor { doc, history: History::new(), selection: None, active, flat, flat_dirty: Some(full), stroke: None, drag: None, revision: 1 }
    }

    /// A new document with one background layer (transparent when `background[3]` is 0).
    pub fn new_blank(width: u32, height: u32, background: [u8; 4]) -> Result<Editor, DocError> {
        if width == 0 || height == 0 || width > codec::MAX_SIDE || height > codec::MAX_SIDE || width as u64 * height as u64 > codec::MAX_PIXELS {
            return Err(DocError::Size(width, height));
        }
        Ok(Editor::new(Document::blank(width, height, background)))
    }

    pub fn open_file(text: &str, size: Option<(u32, u32)>) -> Result<Editor, DocError> {
        Ok(Editor::new(Document::from_file(LayerFile::from_json(text)?, size)?))
    }

    pub fn doc(&self) -> &Document {
        &self.doc
    }

    pub fn width(&self) -> u32 {
        self.doc.width
    }

    pub fn height(&self) -> u32 {
        self.doc.height
    }

    /// Changes whenever the flattened image or the layer list changes.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    pub fn active(&self) -> Option<&str> {
        self.active.as_deref()
    }

    pub fn set_active(&mut self, id: &str) {
        if self.doc.find(id).is_some() && self.active.as_deref() != Some(id) {
            self.active = Some(id.to_string());
            self.revision += 1;
        }
    }

    pub fn rows(&self) -> Vec<RowInfo> {
        self.doc.rows()
    }

    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    pub fn is_dirty(&self) -> bool {
        self.history.is_dirty()
    }

    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    // -- The flattened image ---------------------------------------------------------

    /// The flattened document, with the pending dirty rectangle recomposited.
    pub fn flat(&mut self) -> &Bitmap {
        if let Some(r) = self.flat_dirty.take() {
            compose::composite_rect(&self.doc, &r, &mut self.flat);
        }
        &self.flat
    }

    fn dirty(&mut self, r: Rect) {
        self.flat_dirty = Some(self.flat_dirty.map_or(r, |d| d.union(&r)));
        self.revision += 1;
    }

    fn dirty_all(&mut self) {
        let b = self.flat.bounds();
        self.dirty(b);
    }

    /// The flattened image as PNG (transparency kept).
    pub fn export_png(&mut self) -> Result<Vec<u8>, CodecError> {
        codec::encode_png(self.flat())
    }

    /// The colour under (`x`, `y`): of the flattened image, or of the active layer alone.
    pub fn sample(&mut self, x: i32, y: i32, all_layers: bool) -> Option<[u8; 4]> {
        if all_layers {
            self.flat().get(x, y)
        } else {
            let id = self.active.clone()?;
            self.doc.find(&id)?.pixels.as_ref()?.get(x, y)
        }
    }

    // -- Saving -----------------------------------------------------------------------

    /// The `.kblay` content (pixels re-encoded only where they changed).
    pub fn to_file(&mut self) -> Result<LayerFile, DocError> {
        self.doc.to_file()
    }

    pub fn to_structure(&mut self) -> Result<Vec<LayerStructureItem>, DocError> {
        self.doc.to_structure()
    }

    // -- Helpers -------------------------------------------------------------------------

    /// The active layer if it can be painted on: a raster, unlocked.
    fn paint_target(&self) -> Option<String> {
        let id = self.active.as_ref()?;
        let n = self.doc.find(id)?;
        (n.is_raster() && !n.meta.locked).then(|| id.clone())
    }

    /// Whether the active layer accepts painting.
    pub fn can_paint(&self) -> bool {
        self.paint_target().is_some()
    }

    /// Runs `f` on the layer's pixels and records the change of `rect` (clipped) as one history entry.
    fn edit_pixels(&mut self, id: &str, rect: Rect, f: impl FnOnce(&mut Bitmap)) -> bool {
        let Some(node) = self.doc.find_mut(id) else { return false };
        let Some(px) = node.pixels.as_mut() else { return false };
        let rect = rect.clamp_to(px.w, px.h);
        if rect.is_empty() {
            return false;
        }
        let before = px.read_rect(&rect);
        f(px);
        let after = px.read_rect(&rect);
        node.touch();
        if before == after {
            return false;
        }
        self.history.push(Cmd::Pixels { layer: id.to_string(), mask: false, rect, before, after });
        self.dirty(rect);
        true
    }

    // -- Strokes ---------------------------------------------------------------------------

    /// Starts a brush or eraser stroke at (`x`, `y`) on the active layer.
    pub fn begin_stroke(&mut self, params: BrushParams, erase: bool, x: f32, y: f32) -> bool {
        let Some(id) = self.paint_target() else { return false };
        let Some(node) = self.doc.find_mut(&id) else { return false };
        let lock = node.meta.lock_alpha == Some(true);
        let Some(px) = node.pixels.as_mut() else { return false };
        let before = px.clone();
        let mut stroke = Stroke::new(params, erase, px.w, px.h, self.selection, lock);
        stroke.to(px, x, y);
        let d = stroke.take_dirty();
        self.stroke = Some(ActiveStroke { stroke, layer: id, before });
        if !d.is_empty() {
            self.dirty(d);
        }
        true
    }

    pub fn stroke_to(&mut self, x: f32, y: f32) {
        let Some(s) = self.stroke.as_mut() else { return };
        let Some(px) = self.doc.find_mut(&s.layer).and_then(|n| n.pixels.as_mut()) else { return };
        s.stroke.to(px, x, y);
        let d = s.stroke.take_dirty();
        if !d.is_empty() {
            self.dirty(d);
        }
    }

    pub fn stroke_active(&self) -> bool {
        self.stroke.is_some()
    }

    /// Ends the stroke and records it.
    pub fn end_stroke(&mut self) {
        let Some(mut s) = self.stroke.take() else { return };
        let Some(node) = self.doc.find_mut(&s.layer) else { return };
        let Some(px) = node.pixels.as_mut() else { return };
        s.stroke.finish(px);
        let d = s.stroke.take_dirty();
        let bbox = s.stroke.bbox();
        let after = (!bbox.is_empty()).then(|| px.read_rect(&bbox));
        node.touch();
        if let Some(after) = after {
            let before = s.before.read_rect(&bbox);
            self.history.push(Cmd::Pixels { layer: s.layer, mask: false, rect: bbox, before, after });
        }
        if !d.is_empty() {
            self.dirty(d);
        }
    }

    // -- Bucket, fills ---------------------------------------------------------------------

    /// Paint bucket at (`x`, `y`) on the active layer.
    pub fn bucket(&mut self, x: i32, y: i32, tolerance: f32, color: [u8; 4]) -> bool {
        let Some(id) = self.paint_target() else { return false };
        let Some(mut work) = self.doc.find(&id).and_then(|n| n.pixels.clone()) else { return false };
        let sel = self.selection;
        let changed = fill::bucket(&mut work, x, y, tolerance, color, sel.as_ref());
        if changed.is_empty() {
            return false;
        }
        let patch = work.read_rect(&changed);
        self.edit_pixels(&id, changed, |px| px.write_rect(&changed, &patch))
    }

    /// Fills the selection (the whole layer without one) with `color`.
    pub fn fill_selection(&mut self, color: [u8; 4]) -> bool {
        let Some(id) = self.paint_target() else { return false };
        let sel = self.selection;
        let rect = sel.map_or(self.flat.bounds(), |s| s.rect);
        self.edit_pixels(&id, rect, |px| {
            let r = rect.clamp_to(px.w, px.h);
            for y in r.y0..r.y1 {
                for x in r.x0..r.x1 {
                    let a = sel.map_or(255, |s| s.coverage(x, y)) as f32 / 255.0;
                    if a > 0.0 {
                        fill::paint_over(px, x, y, color, a);
                    }
                }
            }
        })
    }

    /// Clears the selected pixels of the active layer to transparent.
    pub fn clear_selection(&mut self) -> bool {
        let Some(id) = self.paint_target() else { return false };
        let Some(sel) = self.selection else { return false };
        self.edit_pixels(&id, sel.rect, |px| {
            let r = sel.rect.clamp_to(px.w, px.h);
            for y in r.y0..r.y1 {
                for x in r.x0..r.x1 {
                    let a = sel.coverage(x, y) as f32 / 255.0;
                    if a > 0.0 {
                        let i = px.idx(x as u32, y as u32) + 3;
                        px.px[i] = (px.px[i] as f32 * (1.0 - a) + 0.5) as u8;
                    }
                }
            }
        })
    }

    // -- Selection ------------------------------------------------------------------------------

    fn set_selection(&mut self, sel: Option<Selection>) {
        if self.selection != sel {
            let before = self.selection;
            self.selection = sel;
            self.history.push(Cmd::Select { before, after: sel });
            self.revision += 1;
        }
    }

    /// Selects `rect` (clipped to the document) with `shape`; an empty rectangle deselects.
    pub fn select(&mut self, shape: SelShape, rect: Rect) {
        let r = rect.clamp_to(self.doc.width, self.doc.height);
        self.set_selection((!r.is_empty()).then(|| Selection::new(shape, r)));
    }

    pub fn select_all(&mut self) {
        let b = self.flat.bounds();
        self.select(SelShape::Rect, b);
    }

    pub fn deselect(&mut self) {
        self.set_selection(None);
    }

    /// Crops the document to the selection's bounds.
    pub fn crop_to_selection(&mut self) -> bool {
        let Some(sel) = self.selection else { return false };
        let r = sel.rect.clamp_to(self.doc.width, self.doc.height);
        if r.is_empty() || (r.width() as u32 == self.doc.width && r.height() as u32 == self.doc.height) {
            return false;
        }
        let before = Snapshot::of(&self.doc);
        let after = Snapshot {
            w: r.width() as u32,
            h: r.height() as u32,
            layers: before.layers.iter().map(|(id, p, m)| (id.clone(), p.as_ref().map(|b| b.crop(&r)), m.as_ref().map(|b| b.crop(&r)))).collect(),
        };
        after.restore(&mut self.doc);
        self.history.push(Cmd::Resized { before: Box::new(before), after: Box::new(after) });
        self.selection = None;
        self.flat = Bitmap::new(self.doc.width, self.doc.height);
        self.dirty_all();
        true
    }

    // -- Move ------------------------------------------------------------------------------------

    /// Starts dragging the active layer's pixels.
    pub fn begin_move(&mut self, x: f32, y: f32) -> bool {
        let Some(id) = self.paint_target() else { return false };
        if self.doc.find(&id).is_some_and(|n| n.meta.lock_position == Some(true)) {
            return false;
        }
        let Some(original) = self.doc.find(&id).and_then(|n| n.pixels.clone()) else { return false };
        self.drag = Some(MoveDrag { layer: id, original, start: (x, y), offset: (0, 0) });
        true
    }

    pub fn move_to(&mut self, x: f32, y: f32) {
        let Some(d) = self.drag.as_mut() else { return };
        let off = ((x - d.start.0).round() as i32, (y - d.start.1).round() as i32);
        if off == d.offset {
            return;
        }
        d.offset = off;
        let moved = d.original.translated(off.0, off.1);
        let id = d.layer.clone();
        if let Some(n) = self.doc.find_mut(&id) {
            n.pixels = Some(moved);
            n.touch();
        }
        self.dirty_all();
    }

    pub fn end_move(&mut self) {
        let Some(d) = self.drag.take() else { return };
        if d.offset == (0, 0) {
            return;
        }
        let Some(n) = self.doc.find(&d.layer) else { return };
        let Some(px) = n.pixels.as_ref() else { return };
        let rect = px.bounds();
        self.history.push(Cmd::Pixels { layer: d.layer, mask: false, rect, before: d.original.px, after: px.px.clone() });
    }

    // -- Layers ------------------------------------------------------------------------------------

    /// Changes one layer's properties; consecutive changes of the same `key` merge into one history entry.
    pub fn update_layer(&mut self, id: &str, key: &'static str, f: impl FnOnce(&mut LayerStructureItem)) -> bool {
        let Some(n) = self.doc.find_mut(id) else { return false };
        let before = n.meta.clone();
        f(&mut n.meta);
        if n.meta == before {
            return false;
        }
        let after = n.meta.clone();
        self.history.push(Cmd::Meta { layer: id.to_string(), before: Box::new(before), after: Box::new(after), key });
        self.dirty_all();
        true
    }

    pub fn set_visible(&mut self, id: &str, v: bool) -> bool {
        self.update_layer(id, "visible", |m| m.visible = v)
    }

    pub fn set_locked(&mut self, id: &str, v: bool) -> bool {
        self.update_layer(id, "locked", |m| m.locked = v)
    }

    pub fn set_opacity(&mut self, id: &str, v: f64) -> bool {
        let v = v.clamp(0.0, 100.0);
        self.update_layer(id, "opacity", |m| m.opacity = v)
    }

    pub fn set_blend(&mut self, id: &str, key: &str) -> bool {
        let key = crate::blend::BlendMode::from_key(key).key().to_string();
        self.update_layer(id, "blend", |m| m.blend_mode = key)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        let name = name.trim().to_string();
        if name.is_empty() {
            return false;
        }
        self.update_layer(id, "name", |m| m.name = name)
    }

    /// Adds an empty raster layer above the active one and makes it active.
    pub fn add_layer(&mut self, name: &str) -> String {
        let id = fresh_id();
        let slot: Slot = self.active.as_deref().and_then(|a| self.doc.slot(a)).unwrap_or_default();
        let node = Node::new_raster(id.clone(), name, self.doc.width, self.doc.height);
        if self.doc.insert(node, &slot) {
            self.history.push(Cmd::Added { node: None, slot });
            self.active = Some(id.clone());
            self.dirty_all();
        }
        id
    }

    /// Deletes a layer (the last one stays). Returns whether it was deleted.
    pub fn delete_layer(&mut self, id: &str) -> bool {
        if self.doc.all_nodes().iter().filter(|n| !n.is_group()).count() <= 1 && self.doc.find(id).is_some_and(|n| !n.is_group()) {
            return false;
        }
        let Some((node, slot)) = self.doc.remove(id) else { return false };
        self.history.push(Cmd::Removed { node: Some(node), slot: slot.clone() });
        if self.active.as_deref() == Some(id) || self.active.as_deref().is_some_and(|a| self.doc.find(a).is_none()) {
            self.active = self
                .doc
                .list(&slot.0)
                .and_then(|l| l.get(slot.1).or_else(|| l.last()))
                .map(|n| n.meta.id.clone())
                .or_else(|| self.doc.first_raster().map(|n| n.meta.id.clone()));
        }
        self.dirty_all();
        true
    }

    fn reid(node: &mut Node) {
        node.meta.id = fresh_id();
        if let Some(m) = node.meta.mask.as_mut() {
            m.layer_id = node.meta.id.clone();
        }
        if let Some(c) = node.children.as_mut() {
            c.iter_mut().for_each(Self::reid);
        }
    }

    /// Duplicates a layer (with its pixels) just above it and makes the copy active.
    pub fn duplicate_layer(&mut self, id: &str, copy_suffix: &str) -> Option<String> {
        let mut copy = self.doc.find(id)?.clone();
        Self::reid(&mut copy);
        copy.meta.name = format!("{}{}", copy.meta.name, copy_suffix);
        copy.touch();
        let new_id = copy.meta.id.clone();
        let slot = self.doc.slot(id)?;
        self.doc.insert(copy, &slot);
        self.history.push(Cmd::Added { node: None, slot });
        self.active = Some(new_id.clone());
        self.dirty_all();
        Some(new_id)
    }

    /// Moves a layer one step towards the top (`up`) or the bottom of its list.
    pub fn move_layer(&mut self, id: &str, up: bool) -> bool {
        let Some(from) = self.doc.slot(id) else { return false };
        let len = self.doc.list(&from.0).map_or(0, Vec::len);
        let to_idx = if up {
            if from.1 == 0 {
                return false;
            }
            from.1 - 1
        } else {
            if from.1 + 1 >= len {
                return false;
            }
            from.1 + 1
        };
        let to: Slot = (from.0.clone(), to_idx);
        if let Some((n, _)) = self.doc.remove(id) {
            self.doc.insert(n, &to);
        }
        self.history.push(Cmd::Moved { id: id.to_string(), from, to });
        self.dirty_all();
        true
    }

    // -- Undo, redo --------------------------------------------------------------------------------------

    fn after_history(&mut self, t: Touched) {
        match t {
            Touched::Rect(r) => self.dirty(r),
            Touched::Everything => {
                if self.flat.w != self.doc.width || self.flat.h != self.doc.height {
                    self.flat = Bitmap::new(self.doc.width, self.doc.height);
                }
                self.dirty_all();
            }
            Touched::Selection => self.revision += 1,
        }
        if self.active.as_deref().is_none_or(|a| self.doc.find(a).is_none()) {
            self.active = self.doc.first_raster().map(|n| n.meta.id.clone());
        }
    }

    pub fn undo(&mut self) -> bool {
        if self.stroke.is_some() || self.drag.is_some() {
            return false;
        }
        match self.history.undo(&mut self.doc, &mut self.selection) {
            Some(t) => {
                self.after_history(t);
                true
            }
            None => false,
        }
    }

    pub fn redo(&mut self) -> bool {
        if self.stroke.is_some() || self.drag.is_some() {
            return false;
        }
        match self.history.redo(&mut self.doc, &mut self.selection) {
            Some(t) => {
                self.after_history(t);
                true
            }
            None => false,
        }
    }

    pub fn kind_of(&self, id: &str) -> Option<LayerKind> {
        self.doc.find(id).map(|n| n.meta.kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> Editor {
        Editor::new_blank(40, 30, [255, 255, 255, 255]).expect("editor")
    }

    fn red(size: f32) -> BrushParams {
        BrushParams { size, hardness: 100.0, opacity: 100.0, flow: 100.0, color: [255, 0, 0, 255] }
    }

    #[test]
    fn a_stroke_paints_shows_in_the_flat_image_and_undoes() {
        let mut e = editor();
        assert!(e.begin_stroke(red(8.0), false, 10.0, 10.0));
        e.stroke_to(30.0, 10.0);
        e.end_stroke();
        assert_eq!(e.flat().get(20, 10), Some([255, 0, 0, 255]));
        assert_eq!(e.flat().get(20, 25), Some([255, 255, 255, 255]));
        assert!(e.is_dirty() && e.can_undo());
        assert!(e.undo());
        assert_eq!(e.flat().get(20, 10), Some([255, 255, 255, 255]));
        assert!(!e.is_dirty());
        assert!(e.redo());
        assert_eq!(e.flat().get(20, 10), Some([255, 0, 0, 255]));
    }

    #[test]
    fn the_eraser_makes_a_layer_transparent() {
        let mut e = editor();
        e.begin_stroke(red(10.0), true, 20.0, 15.0);
        e.end_stroke();
        assert_eq!(e.flat().get(20, 15).map(|p| p[3]), Some(0));
        e.undo();
        assert_eq!(e.flat().get(20, 15), Some([255, 255, 255, 255]));
    }

    #[test]
    fn layers_can_be_added_duplicated_reordered_and_deleted_with_undo() {
        let mut e = editor();
        let a = e.add_layer("Layer 2");
        assert_eq!(e.rows().len(), 2);
        assert_eq!(e.active(), Some(a.as_str()));
        // Paint on the new layer: the background still shows around it.
        e.begin_stroke(red(6.0), false, 5.0, 5.0);
        e.end_stroke();
        let b = e.duplicate_layer(&a, " copy").expect("copy");
        assert_eq!(e.rows().len(), 3);
        assert!(e.rows().iter().any(|r| r.name == "Layer 2 copy"));
        assert!(e.move_layer(&b, false));
        assert_eq!(e.rows()[1].id, b);
        assert!(e.delete_layer(&b));
        assert_eq!(e.rows().len(), 2);
        // Undo everything back to the single background.
        while e.undo() {}
        assert_eq!(e.rows().len(), 1);
        while e.redo() {}
        assert_eq!(e.rows().len(), 2);
        assert!(e.flat().get(5, 5) == Some([255, 0, 0, 255]));
    }

    #[test]
    fn the_last_layer_is_never_deleted() {
        let mut e = editor();
        let id = e.rows()[0].id.clone();
        assert!(!e.delete_layer(&id));
    }

    #[test]
    fn properties_merge_while_dragging_and_undo_in_one_step() {
        let mut e = editor();
        let id = e.add_layer("L");
        e.set_opacity(&id, 90.0);
        e.set_opacity(&id, 60.0);
        e.set_opacity(&id, 30.0);
        assert!(e.set_blend(&id, "multiply"));
        assert!(e.undo()); // the blend
        assert_eq!(e.doc().find(&id).map(|n| n.meta.blend_mode.clone()).as_deref(), Some("normal"));
        assert!(e.undo()); // the three opacity changes at once
        assert_eq!(e.doc().find(&id).map(|n| n.meta.opacity), Some(100.0));
        assert!(e.set_visible(&id, false));
        assert_eq!(e.flat().get(0, 0), Some([255, 255, 255, 255]));
    }

    #[test]
    fn a_layer_blend_shows_in_the_flat_image() {
        let mut e = editor();
        e.fill_selection([200, 100, 50, 255]);
        let top = e.add_layer("Top");
        e.fill_selection([128, 128, 128, 255]);
        e.set_blend(&top, "multiply");
        let p = e.flat().get(1, 1).expect("px");
        assert_eq!(p[0], 100);
        assert_eq!(p[3], 255);
    }

    #[test]
    fn bucket_selection_fill_clear_and_crop() {
        let mut e = editor();
        e.select(SelShape::Rect, Rect::new(10, 10, 20, 20));
        assert!(e.fill_selection([0, 0, 255, 255]));
        assert_eq!(e.flat().get(12, 12), Some([0, 0, 255, 255]));
        assert_eq!(e.flat().get(5, 5), Some([255, 255, 255, 255]));
        assert!(e.clear_selection());
        assert_eq!(e.flat().get(12, 12).map(|p| p[3]), Some(0));
        e.deselect();
        assert!(e.bucket(0, 0, 0.0, [0, 255, 0, 255]));
        assert_eq!(e.flat().get(5, 5), Some([0, 255, 0, 255]));
        // The cleared hole is a different area: untouched by a bucket at (0, 0).
        assert_eq!(e.flat().get(12, 12).map(|p| p[3]), Some(0));
        e.select(SelShape::Ellipse, Rect::new(0, 0, 20, 10));
        assert!(e.crop_to_selection());
        assert_eq!((e.width(), e.height()), (20, 10));
        assert_eq!(e.flat().get(1, 1), Some([0, 255, 0, 255]));
        assert!(e.undo());
        assert_eq!((e.width(), e.height()), (40, 30));
        assert_eq!(e.flat().bounds(), Rect::new(0, 0, 40, 30));
    }

    #[test]
    fn selection_changes_are_in_the_history() {
        let mut e = editor();
        e.select(SelShape::Rect, Rect::new(1, 1, 5, 5));
        assert!(e.selection().is_some());
        e.deselect();
        assert!(e.selection().is_none());
        e.undo();
        assert!(e.selection().is_some());
        e.undo();
        assert!(e.selection().is_none());
    }

    #[test]
    fn moving_a_layer_shifts_its_pixels_and_undoes() {
        let mut e = editor();
        e.add_layer("L");
        e.begin_stroke(red(6.0), false, 5.0, 5.0);
        e.end_stroke();
        assert!(e.begin_move(5.0, 5.0));
        e.move_to(15.0, 12.0);
        e.end_move();
        assert_eq!(e.flat().get(15, 12), Some([255, 0, 0, 255]));
        assert_eq!(e.flat().get(5, 5), Some([255, 255, 255, 255]));
        e.undo();
        assert_eq!(e.flat().get(5, 5), Some([255, 0, 0, 255]));
    }

    #[test]
    fn locked_state_guards_painting() {
        let mut e = editor();
        let id = e.rows()[0].id.clone();
        e.set_locked(&id, true);
        assert!(!e.begin_stroke(red(4.0), false, 3.0, 3.0));
        assert!(!e.bucket(1, 1, 0.0, [1, 2, 3, 255]));
    }

    #[test]
    fn save_and_reopen_keeps_the_pixels_and_the_structure() {
        let mut e = editor();
        let id = e.add_layer("Paint");
        e.begin_stroke(red(10.0), false, 20.0, 15.0);
        e.end_stroke();
        e.set_opacity(&id, 70.0);
        e.set_blend(&id, "screen");
        let text = e.to_file().expect("file").to_json().expect("json");
        let mut again = Editor::open_file(&text, None).expect("reopen");
        assert_eq!((again.width(), again.height()), (40, 30));
        let rows = again.rows();
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].name.as_str(), rows[0].opacity, rows[0].blend.as_str()), ("Paint", 70.0, "screen"));
        assert_eq!(again.flat().get(20, 15), e.flat().get(20, 15));
    }

    #[test]
    fn export_is_a_png_of_the_flat_image() {
        let mut e = editor();
        e.fill_selection([10, 20, 30, 255]);
        let png = e.export_png().expect("png");
        let back = codec::decode_png(&png).expect("decode");
        assert_eq!((back.w, back.h, back.get(3, 3)), (40, 30, Some([10, 20, 30, 255])));
    }

    #[test]
    fn a_2000_square_stroke_stays_interactive_through_dirty_rectangles() {
        let mut e = Editor::new_blank(2000, 2000, [255, 255, 255, 255]).expect("big");
        e.add_layer("Paint");
        let _ = e.flat();
        let t = std::time::Instant::now();
        e.begin_stroke(red(40.0), false, 100.0, 100.0);
        for i in 0..50 {
            e.stroke_to(100.0 + i as f32 * 8.0, 100.0 + i as f32 * 4.0);
            let _ = e.flat();
        }
        e.end_stroke();
        // Generous bound (debug build): the point is that a stroke does not recomposite 4 Mpx per move.
        assert!(t.elapsed().as_secs_f32() < 8.0, "{:?}", t.elapsed());
        assert_eq!(e.flat().get(100, 100), Some([255, 0, 0, 255]));
    }
}
