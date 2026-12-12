//! The open document: the layer tree with its decoded pixels, and the `.kblay` file it is read from and written to.
//!
//! Storage is the web editor's (`web/src/layer/editor/glCore.ts`): the file is
//! `{ version, layers_structure, view_settings, command_history }`; a raster layer's pixels are a PNG data URL
//! (`data`), a document-sized bitmap, or a tight rectangle placed at the layer's `x` / `y`; a layer named `Fond`
//! without pixels is white. Whatever the engine does not know (fields of the file, of a layer) is kept and written
//! back; a layer whose pixels were not touched keeps its original `data` string byte for byte.

use std::fmt;

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::bitmap::Bitmap;
use crate::codec::{self, CodecError};
use crate::model::{LayerDoc, LayerKind, LayerStructureItem, DEFAULT_HEIGHT, DEFAULT_WIDTH};

/// The `.kblay` file content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerFile {
    #[serde(default = "one")]
    pub version: u32,
    #[serde(default)]
    pub layers_structure: Vec<LayerStructureItem>,
    #[serde(default)]
    pub view_settings: Map<String, Value>,
    #[serde(default)]
    pub command_history: Vec<Value>,
    /// Everything else: the size of a local file (`width`, `height`), the row fields of a server answer...
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn one() -> u32 {
    1
}

impl LayerFile {
    pub fn from_json(text: &str) -> Result<LayerFile, DocError> {
        serde_json::from_str(text).map_err(|e| DocError::Json(e.to_string()))
    }

    pub fn to_json(&self) -> Result<String, DocError> {
        serde_json::to_string(self).map_err(|e| DocError::Json(e.to_string()))
    }
}

/// What can go wrong opening or saving a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DocError {
    Json(String),
    Codec(CodecError),
    /// A size outside what the engine opens.
    Size(u32, u32),
}

impl fmt::Display for DocError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DocError::Json(e) => write!(f, "invalid document: {e}"),
            DocError::Codec(e) => write!(f, "{e}"),
            DocError::Size(w, h) => write!(f, "unsupported document size {w}x{h}"),
        }
    }
}

impl std::error::Error for DocError {}

impl From<CodecError> for DocError {
    fn from(e: CodecError) -> Self {
        DocError::Codec(e)
    }
}

/// One node of the open layer tree.
#[derive(Debug, Clone)]
pub struct Node {
    /// The stored node without its pixels and children.
    pub meta: LayerStructureItem,
    /// A raster layer's pixels, document-sized.
    pub pixels: Option<Bitmap>,
    /// The layer mask (the red channel: white shows, black hides), document-sized.
    pub mask: Option<Bitmap>,
    /// A group's children, top first.
    pub children: Option<Vec<Node>>,
    kept_data: Option<String>,
    kept_mask: Option<String>,
    pixels_dirty: bool,
    mask_dirty: bool,
}

impl Node {
    /// A new, empty raster layer.
    pub fn new_raster(id: String, name: &str, w: u32, h: u32) -> Node {
        let mut meta = LayerStructureItem::raster(id, name);
        meta.x = Some(0.0);
        meta.y = Some(0.0);
        Node { meta, pixels: Some(Bitmap::new(w, h)), mask: None, children: None, kept_data: None, kept_mask: None, pixels_dirty: true, mask_dirty: false }
    }

    pub fn id(&self) -> &str {
        &self.meta.id
    }

    pub fn is_group(&self) -> bool {
        self.children.is_some()
    }

    pub fn is_raster(&self) -> bool {
        self.children.is_none() && self.meta.kind == LayerKind::Raster && self.pixels.is_some()
    }

    /// The pixels were changed: they must be re-encoded on the next save.
    pub fn touch(&mut self) {
        self.pixels_dirty = true;
    }

    /// The mask was changed.
    pub fn touch_mask(&mut self) {
        self.mask_dirty = true;
    }

    /// Whether the pixels differ from the stored encoding.
    pub fn is_dirty(&self) -> bool {
        self.pixels_dirty || self.mask_dirty
    }
}

/// One row of the layers panel.
#[derive(Debug, Clone, PartialEq)]
pub struct RowInfo {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    /// Nesting depth (0 at the root).
    pub depth: usize,
    pub kind: LayerKind,
    pub is_group: bool,
    pub opacity: f64,
    pub blend: String,
}

/// Where a node sits: its parent group (`None` at the root) and its index in that list.
pub type Slot = (Option<String>, usize);

/// The open document.
#[derive(Debug, Clone)]
pub struct Document {
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    /// Top layer first.
    pub nodes: Vec<Node>,
    pub view_settings: Map<String, Value>,
    version: u32,
    command_history: Vec<Value>,
    extra: Map<String, Value>,
}

/// A fresh layer id (random, UUID-v4 shaped).
pub fn fresh_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0x9e37_79b9_7f4a_7c15);
    let mut state = COUNTER.fetch_add(0x9e37_79b9_7f4a_7c15, Ordering::Relaxed);
    // Mix in the clock where there is one, so two sessions do not mint the same ids.
    #[cfg(not(target_arch = "wasm32"))]
    if let Ok(d) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        state ^= d.as_nanos() as u64;
    }
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let (a, b) = (next(), next());
    let mut bytes = [0u8; 16];
    bytes[..8].copy_from_slice(&a.to_le_bytes());
    bytes[8..].copy_from_slice(&b.to_le_bytes());
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let h: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// The size of a PNG data URL, read from its header without decoding the image.
pub fn png_size(url: &str) -> Option<(u32, u32)> {
    let body = url.strip_prefix("data:")?.split_once(',')?.1;
    // 44 base64 characters = 33 bytes: the signature (8), the IHDR chunk header (8) and the width and height.
    let head = STANDARD.decode(body.get(..44)?).ok().or_else(|| {
        // 44 is not a multiple of 4 for padding purposes: retry on a whole number of groups.
        STANDARD.decode(body.get(..40)?).ok()
    })?;
    if head.len() < 24 || &head[1..4] != b"PNG" {
        return None;
    }
    let w = u32::from_be_bytes([head[16], head[17], head[18], head[19]]);
    let h = u32::from_be_bytes([head[20], head[21], head[22], head[23]]);
    Some((w, h))
}

fn place(url: &str, at: Option<(i32, i32)>, w: u32, h: u32) -> Result<Bitmap, CodecError> {
    let bm = codec::decode_data_url(url)?;
    Ok(match at {
        // A tight rectangle at its own origin, at its natural size.
        Some((x, y)) => Bitmap::placed(&bm, w, h, x, y),
        // Legacy: a document-sized bitmap, stretched to the document if it was resized since.
        None => Bitmap::stretched(&bm, w, h),
    })
}

fn build(items: &[LayerStructureItem], w: u32, h: u32) -> Result<Vec<Node>, CodecError> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let mut meta = item.clone();
        let data = meta.data.take();
        let mask_data = meta.mask_data.take();
        let kids = meta.children.take();
        let at = match (meta.x, meta.y) {
            (Some(x), Some(y)) => Some((x.round() as i32, y.round() as i32)),
            _ => None,
        };
        let children = match kids {
            Some(k) => Some(build(&k, w, h)?),
            None => None,
        };
        let mut pixels = None;
        let mut kept_data = None;
        if children.is_none() && meta.kind == LayerKind::Raster {
            pixels = Some(match &data {
                Some(url) => {
                    kept_data = Some(url.clone());
                    place(url, at, w, h)?
                }
                // The web gives an untouched background its white.
                None if meta.name == "Fond" => Bitmap::filled(w, h, [255, 255, 255, 255]),
                None => Bitmap::new(w, h),
            });
        }
        let mut mask = None;
        let mut kept_mask = None;
        if let Some(url) = mask_data.as_ref().filter(|_| meta.mask.as_ref().is_some_and(|m| m.enabled)) {
            kept_mask = Some(url.clone());
            mask = Some(place(url, at, w, h)?);
        } else if meta.mask.as_ref().is_some_and(|m| m.enabled) {
            // An enabled mask without pixels shows everything.
            mask = Some(Bitmap::filled(w, h, [255, 255, 255, 255]));
        }
        out.push(Node { meta, pixels, mask, children, kept_data, kept_mask, pixels_dirty: false, mask_dirty: false });
    }
    Ok(out)
}

/// The size a file's layers imply when the file does not state one.
fn implied_size(items: &[LayerStructureItem]) -> Option<(u32, u32)> {
    let mut size: Option<(u32, u32)> = None;
    for it in items {
        if let Some((w, h)) = it.data.as_deref().and_then(png_size) {
            let (ox, oy) = match (it.x, it.y) {
                (Some(x), Some(y)) => (x.max(0.0) as u32, y.max(0.0) as u32),
                _ => (0, 0),
            };
            let (w, h) = (w + ox, h + oy);
            size = Some(size.map_or((w, h), |(a, b)| (a.max(w), b.max(h))));
        }
        if let Some(kids) = &it.children {
            if let Some((w, h)) = implied_size(kids) {
                size = Some(size.map_or((w, h), |(a, b)| (a.max(w), b.max(h))));
            }
        }
    }
    size
}

fn walk<'a>(nodes: &'a [Node], f: &mut impl FnMut(&'a Node)) {
    for n in nodes {
        f(n);
        if let Some(c) = &n.children {
            walk(c, f);
        }
    }
}

fn walk_mut(nodes: &mut [Node], f: &mut impl FnMut(&mut Node)) {
    for n in nodes {
        f(n);
        if let Some(c) = &mut n.children {
            walk_mut(c, f);
        }
    }
}

fn find_in<'a>(nodes: &'a [Node], id: &str) -> Option<&'a Node> {
    for n in nodes {
        if n.meta.id == id {
            return Some(n);
        }
        if let Some(f) = n.children.as_deref().and_then(|c| find_in(c, id)) {
            return Some(f);
        }
    }
    None
}

fn find_in_mut<'a>(nodes: &'a mut [Node], id: &str) -> Option<&'a mut Node> {
    for n in nodes {
        if n.meta.id == id {
            return Some(n);
        }
        if let Some(f) = n.children.as_deref_mut().and_then(|c| find_in_mut(c, id)) {
            return Some(f);
        }
    }
    None
}

fn slot_in(nodes: &[Node], id: &str, parent: &Option<String>) -> Option<Slot> {
    for (i, n) in nodes.iter().enumerate() {
        if n.meta.id == id {
            return Some((parent.clone(), i));
        }
        if let Some(c) = &n.children {
            if let Some(s) = slot_in(c, id, &Some(n.meta.id.clone())) {
                return Some(s);
            }
        }
    }
    None
}

fn rows_in(nodes: &[Node], depth: usize, out: &mut Vec<RowInfo>) {
    for n in nodes {
        out.push(RowInfo {
            id: n.meta.id.clone(),
            name: n.meta.name.clone(),
            visible: n.meta.visible,
            locked: n.meta.locked,
            depth,
            kind: n.meta.kind,
            is_group: n.is_group(),
            opacity: n.meta.opacity,
            blend: n.meta.blend_mode.clone(),
        });
        if let Some(c) = &n.children {
            rows_in(c, depth + 1, out);
        }
    }
}

impl Document {
    /// A new document: one `Fond` layer filled with `background` (transparent allowed).
    pub fn blank(width: u32, height: u32, background: [u8; 4]) -> Document {
        let mut bg = Node::new_raster(fresh_id(), "Fond", width, height);
        bg.pixels = Some(Bitmap::filled(width, height, background));
        Document {
            width,
            height,
            dpi: crate::model::DEFAULT_DPI,
            nodes: vec![bg],
            view_settings: json!({ "zoom": 1.0, "panX": 0, "panY": 0, "showGuides": true, "showGrid": false, "gridSize": 32 })
                .as_object()
                .cloned()
                .unwrap_or_default(),
            version: 1,
            command_history: Vec::new(),
            extra: Map::new(),
        }
    }

    /// Opens a `.kblay` file. `size` is the document size when the file does not state it (the server row's).
    pub fn from_file(file: LayerFile, size: Option<(u32, u32)>) -> Result<Document, DocError> {
        let stated = {
            let g = |k: &str| file.extra.get(k).and_then(Value::as_u64).map(|v| v.min(u32::MAX as u64) as u32);
            g("width").zip(g("height"))
        };
        let (w, h) = stated
            .or(size)
            .or_else(|| implied_size(&file.layers_structure))
            .unwrap_or((DEFAULT_WIDTH, DEFAULT_HEIGHT));
        if w == 0 || h == 0 || w > codec::MAX_SIDE || h > codec::MAX_SIDE || w as u64 * h as u64 > codec::MAX_PIXELS {
            return Err(DocError::Size(w, h));
        }
        let mut nodes = build(&file.layers_structure, w, h)?;
        if nodes.is_empty() {
            // A document with no layer gets the web's default white background.
            nodes.push(Node::new_raster(fresh_id(), "Fond", w, h));
            if let Some(p) = nodes[0].pixels.as_mut() {
                *p = Bitmap::filled(w, h, [255, 255, 255, 255]);
            }
        }
        let dpi = file.extra.get("dpi").and_then(Value::as_u64).map_or(crate::model::DEFAULT_DPI, |v| v as u32);
        Ok(Document { width: w, height: h, dpi, nodes, view_settings: file.view_settings, version: file.version, command_history: file.command_history, extra: file.extra })
    }

    /// Opens what `GET /layer-docs/:id` returns.
    pub fn from_doc(doc: &LayerDoc) -> Result<Document, DocError> {
        let mut extra = Map::new();
        extra.insert("width".into(), json!(doc.summary.width));
        extra.insert("height".into(), json!(doc.summary.height));
        let size = (doc.summary.width > 0 && doc.summary.height > 0).then_some((doc.summary.width, doc.summary.height));
        let file = LayerFile {
            version: 1,
            layers_structure: doc.layers_structure.clone(),
            view_settings: doc.view_settings.clone(),
            command_history: Vec::new(),
            extra,
        };
        let mut d = Document::from_file(file, size)?;
        if doc.dpi > 0 {
            d.dpi = doc.dpi;
        }
        // The row's own fields are not part of the file.
        d.extra.clear();
        Ok(d)
    }

    // -- Lookup ---------------------------------------------------------------------

    pub fn find(&self, id: &str) -> Option<&Node> {
        find_in(&self.nodes, id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut Node> {
        find_in_mut(&mut self.nodes, id)
    }

    /// Where `id` sits.
    pub fn slot(&self, id: &str) -> Option<Slot> {
        slot_in(&self.nodes, id, &None)
    }

    /// The list `parent` holds (the root list for `None`).
    pub fn list_mut(&mut self, parent: &Option<String>) -> Option<&mut Vec<Node>> {
        match parent {
            None => Some(&mut self.nodes),
            Some(id) => find_in_mut(&mut self.nodes, id).and_then(|n| n.children.as_mut()),
        }
    }

    pub fn list(&self, parent: &Option<String>) -> Option<&Vec<Node>> {
        match parent {
            None => Some(&self.nodes),
            Some(id) => find_in(&self.nodes, id).and_then(|n| n.children.as_ref()),
        }
    }

    /// Takes node `id` out of the tree.
    pub fn remove(&mut self, id: &str) -> Option<(Node, Slot)> {
        let slot = self.slot(id)?;
        let list = self.list_mut(&slot.0)?;
        let node = list.remove(slot.1);
        Some((node, slot))
    }

    /// Puts `node` at `slot` (the index is clamped).
    pub fn insert(&mut self, node: Node, slot: &Slot) -> bool {
        match self.list_mut(&slot.0) {
            Some(list) => {
                let i = slot.1.min(list.len());
                list.insert(i, node);
                true
            }
            None => false,
        }
    }

    /// Every node, depth first.
    pub fn all_nodes(&self) -> Vec<&Node> {
        let mut v = Vec::new();
        walk(&self.nodes, &mut |n| v.push(n));
        v
    }

    pub fn for_each_mut(&mut self, mut f: impl FnMut(&mut Node)) {
        walk_mut(&mut self.nodes, &mut f);
    }

    /// The rows of the layers panel, top first, groups followed by their children.
    pub fn rows(&self) -> Vec<RowInfo> {
        let mut out = Vec::new();
        rows_in(&self.nodes, 0, &mut out);
        out
    }

    /// The first raster layer, the default target of painting.
    pub fn first_raster(&self) -> Option<&Node> {
        self.all_nodes().into_iter().find(|n| n.is_raster())
    }

    // -- Saving ---------------------------------------------------------------------

    fn export(nodes: &mut [Node]) -> Result<Vec<LayerStructureItem>, CodecError> {
        let mut out = Vec::with_capacity(nodes.len());
        for n in nodes.iter_mut() {
            let mut item = n.meta.clone();
            if let Some(c) = n.children.as_mut() {
                item.children = Some(Self::export(c)?);
            } else if let Some(px) = n.pixels.as_ref().filter(|_| n.meta.kind == LayerKind::Raster) {
                if n.pixels_dirty || n.kept_data.is_none() {
                    n.kept_data = Some(codec::encode_data_url(px)?);
                    n.pixels_dirty = false;
                    // The encoding is document-sized: its origin is the document's.
                    n.meta.x = Some(0.0);
                    n.meta.y = Some(0.0);
                    item.x = Some(0.0);
                    item.y = Some(0.0);
                }
                item.data = n.kept_data.clone();
            }
            if n.meta.mask.as_ref().is_some_and(|m| m.enabled) {
                if let Some(mk) = n.mask.as_ref() {
                    if n.mask_dirty || n.kept_mask.is_none() {
                        n.kept_mask = Some(codec::encode_data_url(mk)?);
                        n.mask_dirty = false;
                        n.meta.x = Some(0.0);
                        n.meta.y = Some(0.0);
                        item.x = Some(0.0);
                        item.y = Some(0.0);
                    }
                    item.mask_data = n.kept_mask.clone();
                }
            }
            out.push(item);
        }
        Ok(out)
    }

    /// The layer tree as the file stores it (pixels re-encoded only where they changed).
    pub fn to_structure(&mut self) -> Result<Vec<LayerStructureItem>, DocError> {
        Ok(Self::export(&mut self.nodes)?)
    }

    /// The `.kblay` content. A local file also records the document size (`width`, `height`, `dpi`), which the
    /// server keeps in the document row instead.
    pub fn to_file(&mut self) -> Result<LayerFile, DocError> {
        let layers_structure = self.to_structure()?;
        let mut extra = self.extra.clone();
        extra.insert("width".into(), json!(self.width));
        extra.insert("height".into(), json!(self.height));
        extra.insert("dpi".into(), json!(self.dpi));
        Ok(LayerFile { version: self.version, layers_structure, view_settings: self.view_settings.clone(), command_history: self.command_history.clone(), extra })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_json() -> String {
        // A realistic web document: a white background without pixels (as the server creates it), a painted layer
        // with a tight rectangle at an origin, an unknown field on a layer and on the file.
        let mut tight = Bitmap::new(2, 2);
        tight.set(0, 0, [255, 0, 0, 255]);
        tight.set(1, 1, [0, 0, 255, 128]);
        let url = codec::encode_data_url(&tight).expect("png");
        json!({
            "version": 1,
            "layers_structure": [
                { "id": "top", "type": "raster", "name": "Paint", "visible": true, "locked": false, "opacity": 80,
                  "blendMode": "multiply", "x": 3, "y": 1, "mask": null, "effects": [], "data": url, "futureField": { "k": [1, 2] } },
                { "id": "bg", "type": "raster", "name": "Fond", "visible": true, "locked": false, "opacity": 100,
                  "blendMode": "normal", "x": 0, "y": 0, "mask": null, "effects": [] }
            ],
            "view_settings": { "zoom": 1.0, "panX": 0, "panY": 0, "showGuides": true, "showGrid": false, "gridSize": 32 },
            "command_history": [],
            "fileFuture": 7
        })
        .to_string()
    }

    #[test]
    fn opens_a_web_document_and_places_the_tight_rectangle() {
        let file = LayerFile::from_json(&sample_json()).expect("file");
        let doc = Document::from_file(file, Some((8, 4))).expect("doc");
        assert_eq!((doc.width, doc.height), (8, 4));
        let paint = doc.find("top").expect("top");
        let px = paint.pixels.as_ref().expect("pixels");
        assert_eq!(px.get(3, 1), Some([255, 0, 0, 255]));
        assert_eq!(px.get(4, 2), Some([0, 0, 255, 128]));
        assert_eq!(px.get(0, 0), Some([0, 0, 0, 0]));
        // The untouched background is white.
        assert_eq!(doc.find("bg").and_then(|n| n.pixels.as_ref()).and_then(|p| p.get(5, 3)), Some([255, 255, 255, 255]));
    }

    #[test]
    fn an_untouched_document_is_saved_without_loss() {
        let file = LayerFile::from_json(&sample_json()).expect("file");
        let original = file.layers_structure[0].data.clone();
        let mut doc = Document::from_file(file, Some((8, 4))).expect("doc");
        let out = doc.to_file().expect("save");
        // The untouched layer keeps its stored pixels and origin, byte for byte.
        assert_eq!(out.layers_structure[0].data, original);
        assert_eq!(out.layers_structure[0].x, Some(3.0));
        assert_eq!(out.layers_structure[0].blend_mode, "multiply");
        assert_eq!(out.layers_structure[0].extra.get("futureField"), Some(&json!({ "k": [1, 2] })));
        assert_eq!(out.extra.get("fileFuture"), Some(&json!(7)));
        // The background had no pixels: it is encoded now, white.
        let bg = out.layers_structure[1].data.as_deref().expect("bg data");
        assert_eq!(codec::decode_data_url(bg).expect("png").get(0, 0), Some([255, 255, 255, 255]));
    }

    #[test]
    fn a_touched_layer_is_saved_document_sized_at_the_origin() {
        let file = LayerFile::from_json(&sample_json()).expect("file");
        let mut doc = Document::from_file(file, Some((8, 4))).expect("doc");
        if let Some(n) = doc.find_mut("top") {
            if let Some(p) = n.pixels.as_mut() {
                p.set(0, 0, [1, 2, 3, 255]);
            }
            n.touch();
        }
        let out = doc.to_file().expect("save");
        let layer = &out.layers_structure[0];
        assert_eq!((layer.x, layer.y), (Some(0.0), Some(0.0)));
        let back = codec::decode_data_url(layer.data.as_deref().expect("data")).expect("png");
        assert_eq!((back.w, back.h), (8, 4));
        assert_eq!(back.get(0, 0), Some([1, 2, 3, 255]));
        assert_eq!(back.get(3, 1), Some([255, 0, 0, 255]));
        // And it reads back the same through the file text.
        let again = Document::from_file(LayerFile::from_json(&out.to_json().expect("json")).expect("file"), None).expect("doc");
        assert_eq!((again.width, again.height), (8, 4));
        assert_eq!(again.find("top").and_then(|n| n.pixels.as_ref()).and_then(|p| p.get(0, 0)), Some([1, 2, 3, 255]));
    }

    #[test]
    fn the_size_comes_from_the_file_then_the_pixels() {
        let tight = Bitmap::filled(6, 5, [9, 9, 9, 255]);
        let url = codec::encode_data_url(&tight).expect("png");
        let text = json!({ "layers_structure": [ { "id": "a", "type": "raster", "name": "A", "data": url } ] }).to_string();
        let doc = Document::from_file(LayerFile::from_json(&text).expect("file"), None).expect("doc");
        assert_eq!((doc.width, doc.height), (6, 5));
        assert_eq!(png_size(&url), Some((6, 5)));
    }

    #[test]
    fn groups_nest_and_slots_are_found() {
        let text = json!({ "layers_structure": [
            { "id": "g", "type": "group", "name": "G", "children": [
                { "id": "c1", "type": "raster", "name": "C1" }, { "id": "c2", "type": "raster", "name": "C2" } ] },
            { "id": "r", "type": "raster", "name": "R" } ] })
        .to_string();
        let mut doc = Document::from_file(LayerFile::from_json(&text).expect("file"), Some((4, 4))).expect("doc");
        assert_eq!(doc.slot("c2"), Some((Some("g".into()), 1)));
        assert_eq!(doc.rows().iter().map(|r| (r.id.as_str(), r.depth)).collect::<Vec<_>>(), [("g", 0), ("c1", 1), ("c2", 1), ("r", 0)]);
        let (n, slot) = doc.remove("c1").expect("remove");
        assert!(doc.find("c1").is_none());
        assert!(doc.insert(n, &slot));
        assert_eq!(doc.slot("c1"), Some((Some("g".into()), 0)));
        let out = doc.to_file().expect("save");
        assert_eq!(out.layers_structure[0].children.as_ref().map(Vec::len), Some(2));
    }

    #[test]
    fn fresh_ids_are_distinct_and_uuid_shaped() {
        let (a, b) = (fresh_id(), fresh_id());
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert_eq!(&a[14..15], "4");
    }
}
