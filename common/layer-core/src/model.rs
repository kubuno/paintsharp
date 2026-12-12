//! The raster document as the server stores it.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The width of a new document when the request names none (`create_doc`).
pub const DEFAULT_WIDTH: u32 = 1920;
/// The height of a new document when the request names none.
pub const DEFAULT_HEIGHT: u32 = 1080;
/// The resolution of a new document when the request names none.
pub const DEFAULT_DPI: u32 = 72;

/// One row of `GET /layer-docs` (`documents[]`): what a document list shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerDocSummary {
    pub id: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    /// `rgba`, `rgb`, `gray`… (the server stores the text it was given).
    #[serde(default)]
    pub color_mode: String,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    #[serde(default)]
    pub is_starred: bool,
    #[serde(default)]
    pub layer_count: u32,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub created_at: String,
}

/// The blend-mode-less kind of a layer (`type` of the layer tree).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayerKind {
    #[default]
    Raster,
    Adjustment,
    Text,
    Group,
}

/// A layer's mask (`mask` of the layer tree; `null` when the layer has none).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerMask {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub inverted: bool,
    #[serde(default)]
    pub layer_id: String,
}

fn yes() -> bool {
    true
}

fn full() -> f64 {
    100.0
}

fn normal() -> String {
    "normal".to_string()
}

/// One node of the layer tree (`LayerStructureItem` of `web/src/api.ts`), with the pixels (`data`, a PNG data
/// URL) when the layer is raster. Whatever this model does not know is kept in [`LayerStructureItem::extra`],
/// so a tree read and written back loses nothing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerStructureItem {
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: LayerKind,
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub visible: bool,
    /// Lock-all.
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "full")]
    pub opacity: f64,
    /// The separate fill opacity (x opacity); 100 when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<f64>,
    #[serde(rename = "blendMode", default = "normal")]
    pub blend_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
    #[serde(default)]
    pub mask: Option<LayerMask>,
    #[serde(default)]
    pub effects: Vec<Value>,
    /// Lock the transparent pixels.
    #[serde(rename = "lockAlpha", default, skip_serializing_if = "Option::is_none")]
    pub lock_alpha: Option<bool>,
    /// Lock the position (no move / transform).
    #[serde(rename = "lockPosition", default, skip_serializing_if = "Option::is_none")]
    pub lock_position: Option<bool>,
    /// The adjustment of an adjustment layer (kept opaque).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adjustment: Option<Value>,
    /// Clip to the layer below.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clipping: Option<bool>,
    #[serde(rename = "colorLabel", default, skip_serializing_if = "Option::is_none")]
    pub color_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expanded: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub children: Option<Vec<LayerStructureItem>>,
    /// The layer's pixels, a PNG data URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_data: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl LayerStructureItem {
    /// A new, visible, fully opaque raster layer.
    pub fn raster(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: LayerKind::Raster,
            name: name.into(),
            visible: true,
            locked: false,
            opacity: 100.0,
            fill: None,
            blend_mode: normal(),
            x: Some(0.0),
            y: Some(0.0),
            mask: None,
            effects: Vec::new(),
            lock_alpha: None,
            lock_position: None,
            adjustment: None,
            clipping: None,
            color_label: None,
            expanded: None,
            children: None,
            data: None,
            mask_data: None,
            extra: Map::new(),
        }
    }

    /// This node and every node below it (groups nest).
    pub fn count(&self) -> usize {
        1 + self.children.as_ref().map_or(0, |c| c.iter().map(LayerStructureItem::count).sum())
    }
}

/// `GET /layer-docs/:id`: the row plus the `.kblay` file's layer tree and view settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerDoc {
    #[serde(flatten)]
    pub summary: LayerDocSummary,
    #[serde(default)]
    pub bit_depth: u32,
    #[serde(default)]
    pub dpi: u32,
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub is_trashed: bool,
    #[serde(default)]
    pub layers_structure: Vec<LayerStructureItem>,
    /// `zoom`, `panX`, `panY`, `showGuides`, `showGrid`, `gridSize`… (kept opaque).
    #[serde(default)]
    pub view_settings: Map<String, Value>,
}

impl LayerDoc {
    /// The number of layers in the tree, groups included.
    pub fn layer_total(&self) -> usize {
        self.layers_structure.iter().map(LayerStructureItem::count).sum()
    }
}

/// `POST /layer-docs`: every field is optional, the server fills the defaults.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewLayerDoc {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dpi: Option<u32>,
}

impl NewLayerDoc {
    /// A document with the server's defaults (1920 x 1080, RGBA, 8 bits, 72 dpi) under `title`.
    pub fn titled(title: impl Into<String>) -> Self {
        Self { title: Some(title.into()), ..Self::default() }
    }
}

/// `PUT /layer-docs/:id/structure`: the whole layer tree (the save of the editor).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayerStructureSave {
    pub layers_structure: Vec<LayerStructureItem>,
    /// The server counts the top-level nodes when this is absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer_count: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_list_row_reads_what_the_server_sends() {
        let row: LayerDocSummary = serde_json::from_value(json!({
            "id": "d1", "owner_id": "u1", "title": "Poster", "width": 800, "height": 600, "color_mode": "rgba",
            "thumbnail_path": null, "is_starred": true, "layer_count": 3,
            "updated_at": "2026-12-01T10:00:00Z", "created_at": "2026-11-30T09:00:00Z"
        }))
        .expect("row");
        assert_eq!((row.title.as_str(), row.width, row.layer_count, row.is_starred), ("Poster", 800, 3, true));
    }

    #[test]
    fn the_default_background_layer_round_trips_losslessly() {
        let stored = json!({
            "id": "l1", "type": "raster", "name": "Fond", "visible": true, "locked": false, "opacity": 100,
            "blendMode": "normal", "x": 0, "y": 0, "mask": null, "effects": [], "futureField": { "a": [1, 2] }
        });
        let item: LayerStructureItem = serde_json::from_value(stored).expect("item");
        assert_eq!(item.kind, LayerKind::Raster);
        assert_eq!(item.extra.get("futureField"), Some(&json!({ "a": [1, 2] })));
        let back = serde_json::to_value(&item).expect("back");
        assert_eq!(back["futureField"], json!({ "a": [1, 2] }));
        assert_eq!(back["blendMode"], "normal");
        assert_eq!(back["mask"], Value::Null);
    }

    #[test]
    fn a_document_counts_the_layers_of_its_groups() {
        let doc: LayerDoc = serde_json::from_value(json!({
            "id": "d1", "title": "T", "bit_depth": 8, "dpi": 72,
            "layers_structure": [
                { "id": "g", "type": "group", "name": "G", "children": [
                    { "id": "a", "type": "raster", "name": "A" }, { "id": "b", "type": "text", "name": "B" } ] },
                { "id": "c", "type": "adjustment", "name": "C", "adjustment": { "kind": "levels" } }
            ],
            "view_settings": { "zoom": 1.0, "showGrid": false }
        }))
        .expect("doc");
        assert_eq!(doc.layer_total(), 4);
        assert_eq!(doc.summary.id, "d1");
        assert_eq!(doc.view_settings.get("zoom"), Some(&json!(1.0)));
    }

    #[test]
    fn the_create_and_save_bodies_omit_what_is_not_set() {
        assert_eq!(serde_json::to_value(NewLayerDoc::titled("A")).expect("new"), json!({ "title": "A" }));
        let save = LayerStructureSave { layers_structure: vec![LayerStructureItem::raster("l", "Fond")], layer_count: None };
        let v = serde_json::to_value(&save).expect("save");
        assert!(v.get("layer_count").is_none());
        assert_eq!(v["layers_structure"][0]["type"], "raster");
    }
}
