//! The command history: every operation is a [`Cmd`] that knows how to undo and redo itself. Pixel edits keep
//! only the rectangle they touched (before and after), so a stroke costs as much as the stroke.

use crate::bitmap::{Bitmap, Rect};
use crate::doc::{Document, Node, Slot};
use crate::model::LayerStructureItem;
use crate::selection::Selection;

/// The pixels of every layer and the size of the document (what a crop changes).
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub w: u32,
    pub h: u32,
    pub layers: Vec<(String, Option<Bitmap>, Option<Bitmap>)>,
}

impl Snapshot {
    pub fn of(doc: &Document) -> Snapshot {
        Snapshot {
            w: doc.width,
            h: doc.height,
            layers: doc.all_nodes().into_iter().filter(|n| n.pixels.is_some() || n.mask.is_some()).map(|n| (n.meta.id.clone(), n.pixels.clone(), n.mask.clone())).collect(),
        }
    }

    pub fn restore(&self, doc: &mut Document) {
        doc.width = self.w;
        doc.height = self.h;
        doc.for_each_mut(|n| {
            if let Some((_, p, m)) = self.layers.iter().find(|(id, _, _)| *id == n.meta.id) {
                n.pixels = p.clone();
                n.mask = m.clone();
                n.touch();
                n.touch_mask();
            }
        });
    }

    fn bytes(&self) -> usize {
        self.layers.iter().map(|(_, p, m)| p.as_ref().map_or(0, |b| b.px.len()) + m.as_ref().map_or(0, |b| b.px.len())).sum()
    }
}

/// One undoable operation.
#[derive(Debug)]
pub enum Cmd {
    /// A rectangle of a layer's pixels (or mask) changed.
    Pixels { layer: String, mask: bool, rect: Rect, before: Vec<u8>, after: Vec<u8> },
    /// A layer's properties changed (`key` names which, so a slider drag becomes one entry).
    Meta { layer: String, before: Box<LayerStructureItem>, after: Box<LayerStructureItem>, key: &'static str },
    /// A node was added (`node` is `None` while it is in the tree).
    Added { node: Option<Node>, slot: Slot },
    /// A node was removed (`node` is `None` while it is in the tree).
    Removed { node: Option<Node>, slot: Slot },
    /// A node moved to another place of the tree.
    Moved { id: String, from: Slot, to: Slot },
    /// The document was cropped or resized.
    Resized { before: Box<Snapshot>, after: Box<Snapshot> },
    /// The selection changed.
    Select { before: Option<Selection>, after: Option<Selection> },
}

/// What undoing or redoing a command touched, for the editor to refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touched {
    /// Only this rectangle of the flattened image.
    Rect(Rect),
    /// The tree or the size: everything.
    Everything,
    /// Only the selection.
    Selection,
}

fn set_pixels(doc: &mut Document, layer: &str, mask: bool, rect: &Rect, data: &[u8]) {
    if let Some(n) = doc.find_mut(layer) {
        let target = if mask { n.mask.as_mut() } else { n.pixels.as_mut() };
        if let Some(bm) = target {
            bm.write_rect(rect, data);
        }
        if mask {
            n.touch_mask();
        } else {
            n.touch();
        }
    }
}

fn set_meta(doc: &mut Document, layer: &str, meta: &LayerStructureItem) {
    if let Some(n) = doc.find_mut(layer) {
        n.meta = meta.clone();
    }
}

impl Cmd {
    pub fn undo(&mut self, doc: &mut Document, sel: &mut Option<Selection>) -> Touched {
        match self {
            Cmd::Pixels { layer, mask, rect, before, .. } => {
                set_pixels(doc, layer, *mask, rect, before);
                Touched::Rect(*rect)
            }
            Cmd::Meta { layer, before, .. } => {
                set_meta(doc, layer, before);
                Touched::Everything
            }
            Cmd::Added { node, slot } => {
                if let Some(id) = doc.list(&slot.0).and_then(|l| l.get(slot.1)).map(|n| n.meta.id.clone()) {
                    *node = doc.remove(&id).map(|(n, _)| n);
                }
                Touched::Everything
            }
            Cmd::Removed { node, slot } => {
                if let Some(n) = node.take() {
                    doc.insert(n, slot);
                }
                Touched::Everything
            }
            Cmd::Moved { id, from, to } => {
                if let Some((n, _)) = doc.remove(id) {
                    doc.insert(n, from);
                }
                let _ = to;
                Touched::Everything
            }
            Cmd::Resized { before, .. } => {
                before.restore(doc);
                Touched::Everything
            }
            Cmd::Select { before, .. } => {
                *sel = *before;
                Touched::Selection
            }
        }
    }

    pub fn redo(&mut self, doc: &mut Document, sel: &mut Option<Selection>) -> Touched {
        match self {
            Cmd::Pixels { layer, mask, rect, after, .. } => {
                set_pixels(doc, layer, *mask, rect, after);
                Touched::Rect(*rect)
            }
            Cmd::Meta { layer, after, .. } => {
                set_meta(doc, layer, after);
                Touched::Everything
            }
            Cmd::Added { node, slot } => {
                if let Some(n) = node.take() {
                    doc.insert(n, slot);
                }
                Touched::Everything
            }
            Cmd::Removed { node, slot } => {
                if let Some(id) = doc.list(&slot.0).and_then(|l| l.get(slot.1)).map(|n| n.meta.id.clone()) {
                    *node = doc.remove(&id).map(|(n, _)| n);
                }
                Touched::Everything
            }
            Cmd::Moved { id, to, .. } => {
                if let Some((n, _)) = doc.remove(id) {
                    doc.insert(n, to);
                }
                Touched::Everything
            }
            Cmd::Resized { after, .. } => {
                after.restore(doc);
                Touched::Everything
            }
            Cmd::Select { after, .. } => {
                *sel = *after;
                Touched::Selection
            }
        }
    }

    /// Roughly how much memory the command holds.
    fn bytes(&self) -> usize {
        match self {
            Cmd::Pixels { before, after, .. } => before.len() + after.len(),
            Cmd::Added { node: Some(n), .. } | Cmd::Removed { node: Some(n), .. } => n.pixels.as_ref().map_or(0, |b| b.px.len()) + n.mask.as_ref().map_or(0, |b| b.px.len()),
            Cmd::Resized { before, after } => before.bytes() + after.bytes(),
            _ => 256,
        }
    }
}

/// The undo and redo stacks.
#[derive(Debug, Default)]
pub struct History {
    undo: Vec<Cmd>,
    redo: Vec<Cmd>,
    /// The depth of the undo stack when the document was last saved (`None`: it can no longer be reached).
    clean: Option<usize>,
    merge_ok: bool,
}

/// The memory the history may hold; the oldest commands are forgotten beyond it.
pub const BUDGET_BYTES: usize = 400 * 1024 * 1024;

impl History {
    pub fn new() -> Self {
        Self { clean: Some(0), ..Self::default() }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.clean != Some(self.undo.len())
    }

    /// The document was saved here.
    pub fn mark_saved(&mut self) {
        self.clean = Some(self.undo.len());
        self.merge_ok = false;
    }

    pub fn len(&self) -> usize {
        self.undo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }

    /// Records a command that has just been applied.
    pub fn push(&mut self, cmd: Cmd) {
        if !self.redo.is_empty() {
            self.redo.clear();
            if self.clean.is_some_and(|c| c > self.undo.len()) {
                self.clean = None;
            }
        }
        if let (Cmd::Meta { layer, after, key, .. }, true) = (&cmd, self.merge_ok) {
            if let Some(Cmd::Meta { layer: l0, after: a0, key: k0, .. }) = self.undo.last_mut() {
                if l0 == layer && k0 == key {
                    *a0 = after.clone();
                    return;
                }
            }
        }
        self.merge_ok = matches!(cmd, Cmd::Meta { .. });
        self.undo.push(cmd);
        self.trim();
    }

    fn trim(&mut self) {
        let mut total: usize = self.undo.iter().map(Cmd::bytes).sum();
        while total > BUDGET_BYTES && self.undo.len() > 1 {
            let c = self.undo.remove(0);
            total -= c.bytes();
            self.clean = match self.clean {
                Some(0) | None => None,
                Some(n) => Some(n - 1),
            };
        }
    }

    pub fn undo(&mut self, doc: &mut Document, sel: &mut Option<Selection>) -> Option<Touched> {
        let mut cmd = self.undo.pop()?;
        let t = cmd.undo(doc, sel);
        self.redo.push(cmd);
        self.merge_ok = false;
        Some(t)
    }

    pub fn redo(&mut self, doc: &mut Document, sel: &mut Option<Selection>) -> Option<Touched> {
        let mut cmd = self.redo.pop()?;
        let t = cmd.redo(doc, sel);
        self.undo.push(cmd);
        self.merge_ok = false;
        Some(t)
    }
}
