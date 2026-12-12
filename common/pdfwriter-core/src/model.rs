//! The PDF document as the server stores it.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// One row of `GET /pdf-docs` (`documents[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfDocSummary {
    pub id: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub page_count: u32,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    #[serde(default)]
    pub is_starred: bool,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub created_at: String,
}

/// A page as the document lists it (`pages[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfPageSummary {
    pub id: String,
    /// 1-based, the number the page routes take.
    pub page_number: u32,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub rotation: i32,
    /// The index of the page in the imported source binary (`null`: a page with no source).
    #[serde(default)]
    pub source_index: Option<i32>,
}

/// `GET /pdf-docs/:id`: the row, the settings and the page list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfDoc {
    #[serde(flatten)]
    pub summary: PdfDocSummary,
    #[serde(default)]
    pub source_path: Option<String>,
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub is_trashed: bool,
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub pages: Vec<PdfPageSummary>,
}

impl PdfDoc {
    /// Whether the document was imported from a PDF (its pages draw over a source binary).
    pub fn has_source(&self) -> bool {
        self.source_path.is_some()
    }
}

/// `GET /pdf-docs/:id/pages/:n`: the page row and its annotations and form data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfPage {
    #[serde(flatten)]
    pub summary: PdfPageSummary,
    #[serde(default)]
    pub document_id: String,
    #[serde(default)]
    pub annotations: Vec<Value>,
    #[serde(default)]
    pub form_data: Map<String, Value>,
    #[serde(default)]
    pub updated_at: String,
}

/// `PUT /pdf-docs/:id/pages/:n`: an autosave carries the annotations only and must not reset the rotation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfPageSave {
    pub annotations: Vec<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub form_data: Option<Map<String, Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<i32>,
}

/// `POST /pdf-docs`: a blank document (every field optional).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewPdfDoc {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
}

/// A saved signature (`GET /pdf-signatures`, `signatures[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PdfSignature {
    pub id: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub name: String,
    /// `draw | text | image`.
    #[serde(default)]
    pub sig_type: String,
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub created_at: String,
}

/// `POST /pdf-signatures`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewPdfSignature {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sig_type: Option<String>,
    pub data: String,
}

/// The `type` of an annotation (`text`, `highlight`, `sticky`, `freehand`, `shape`, `stamp`, `signature`,
/// `image`, `form-field`…), if it has one.
pub fn annotation_type(annotation: &Value) -> Option<&str> {
    annotation.get("type").and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_document_reads_its_pages() {
        let d: PdfDoc = serde_json::from_value(json!({
            "id": "d", "owner_id": "u", "title": "Contract", "page_count": 2, "thumbnail_path": null, "is_starred": false,
            "updated_at": "x", "created_at": "y", "source_path": "pdf/d.pdf", "settings": {}, "is_trashed": false,
            "pages": [ { "id": "p1", "page_number": 1, "width": 595.0, "height": 842.0, "rotation": 0, "source_index": 0 },
                       { "id": "p2", "page_number": 2, "width": 595.0, "height": 842.0, "rotation": 90, "source_index": null } ]
        }))
        .expect("doc");
        assert!(d.has_source());
        assert_eq!((d.pages[1].rotation, d.pages[1].source_index), (90, None));
        assert_eq!(d.summary.page_count, 2);
    }

    #[test]
    fn a_page_reads_annotations_and_form_data() {
        let p: PdfPage = serde_json::from_value(json!({
            "id": "p1", "page_number": 1, "width": 595, "height": 842, "rotation": 0, "document_id": "d",
            "annotations": [ { "id": "a", "type": "text", "x": 10, "y": 20 } ], "form_data": { "name": "Ada" }, "updated_at": "x"
        }))
        .expect("page");
        assert_eq!(annotation_type(&p.annotations[0]), Some("text"));
        assert_eq!(p.form_data.get("name"), Some(&json!("Ada")));
    }

    #[test]
    fn an_autosave_body_carries_only_the_annotations() {
        let save = PdfPageSave { annotations: vec![json!({ "id": "a" })], form_data: None, rotation: None };
        assert_eq!(serde_json::to_value(save).expect("v"), json!({ "annotations": [ { "id": "a" } ] }));
        let new = NewPdfDoc { title: Some("A".into()), page_count: Some(3), width: Some(595.0), height: None };
        assert_eq!(serde_json::to_value(new).expect("v"), json!({ "title": "A", "page_count": 3, "width": 595.0 }));
    }
}
