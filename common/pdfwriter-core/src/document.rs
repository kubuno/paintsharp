//! The PDF document being edited and its storage.
//!
//! The server stores a PDF document in two places: the database holds the title, the settings and one row per
//! page (id, size, rotation, source page index, order); the `.kbpdf` file holds, per page id, the annotations and
//! the form data: `{ "version": 1, "pages": { "<page id>": { "annotations": [..], "form_data": {..} } } }`.
//!
//! A document file on disk (`kubuno-paintsharp-pdfwriter --file x.kbpdf`) is that same `.kbpdf` content plus a
//! `paintsharp` block holding what the database holds (title, settings, the ordered page rows):
//!
//! ```json
//! { "version": 1,
//!   "pages": { "<page id>": { "annotations": [..], "form_data": {} } },
//!   "paintsharp": { "title": "..", "settings": {}, "pages": [ { "id": "..", "width": 595.28, "height": 841.89,
//!                                                              "rotation": 0, "source_index": null } ] } }
//! ```
//!
//! A reader that only knows the server's content (the web editor) ignores the extra block; a bare server `.kbpdf`
//! (no `paintsharp` block) opens here with A4 pages in key order. Every field this crate does not know, at every
//! level, is kept and written back.

use serde_json::{json, Map, Value};

use crate::annotation::Annotation;
use crate::model::{PdfDoc, PdfPage};

/// A4 in PDF points, the size of a new page.
pub const A4: (f64, f64) = (595.28, 841.89);

/// One page: its size (before rotation), its rotation and what is drawn over it.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub id: String,
    /// The unrotated width in points.
    pub width: f64,
    pub height: f64,
    /// 0, 90, 180 or 270 degrees clockwise.
    pub rotation: i32,
    /// The index of the page in the imported source binary (`None`: a blank page).
    pub source_index: Option<i32>,
    pub annotations: Vec<Annotation>,
    pub form_data: Map<String, Value>,
    /// Other keys of the page's content object, kept as read.
    pub content_extra: Map<String, Value>,
    /// Other keys of the page's row in the `paintsharp` block, kept as read.
    pub layout_extra: Map<String, Value>,
    /// Annotation entries that are not objects, kept as read.
    pub stray: Vec<Value>,
}

impl Page {
    /// A blank page.
    pub fn blank(id: &str, width: f64, height: f64) -> Page {
        Page {
            id: id.to_string(),
            width,
            height,
            rotation: 0,
            source_index: None,
            annotations: Vec::new(),
            form_data: Map::new(),
            content_extra: Map::new(),
            layout_extra: Map::new(),
            stray: Vec::new(),
        }
    }

    /// The size as displayed (a quarter turn swaps width and height).
    pub fn display_size(&self) -> (f64, f64) {
        if self.rotation.rem_euclid(180) != 0 {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    fn content_value(&self) -> Value {
        let mut o = self.content_extra.clone();
        let mut anns: Vec<Value> = self.annotations.iter().map(Annotation::to_value).collect();
        anns.extend(self.stray.iter().cloned());
        o.insert("annotations".into(), Value::Array(anns));
        o.insert("form_data".into(), Value::Object(self.form_data.clone()));
        Value::Object(o)
    }

    fn set_content(&mut self, content: &Value) {
        let mut extra = content.as_object().cloned().unwrap_or_default();
        self.annotations.clear();
        self.stray.clear();
        if let Some(Value::Array(list)) = extra.remove("annotations") {
            for v in list {
                match Annotation::from_value(v.clone()) {
                    Some(a) => self.annotations.push(a),
                    None => self.stray.push(v),
                }
            }
        }
        self.form_data = match extra.remove("form_data") {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        self.content_extra = extra;
    }
}

/// A document file that cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatError(pub String);

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FormatError {}

/// The document: a title and its ordered pages.
#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub title: String,
    /// The document's `settings` (the web stores `editMode`, `extractedPages`...), kept as read.
    pub settings: Value,
    /// The imported source PDF's path on the server, if the document was imported from one.
    pub source_path: Option<String>,
    pub pages: Vec<Page>,
    /// The `version` of the content (1).
    pub version: Value,
    /// Other keys of the file's top level, kept as read.
    pub file_extra: Map<String, Value>,
    /// Other keys of the `paintsharp` block, kept as read.
    pub meta_extra: Map<String, Value>,
}

impl Document {
    /// A document of `page_count` blank A4 pages (`page_ids` names them; missing ids are not invented here).
    pub fn new(title: &str, page_ids: &[String]) -> Document {
        Document {
            title: title.to_string(),
            settings: json!({}),
            source_path: None,
            pages: page_ids.iter().map(|id| Page::blank(id, A4.0, A4.1)).collect(),
            version: json!(1),
            file_extra: Map::new(),
            meta_extra: Map::new(),
        }
    }

    pub fn page_index(&self, id: &str) -> Option<usize> {
        self.pages.iter().position(|p| p.id == id)
    }

    // -- The server's shapes ------------------------------------------------------------------------------------

    /// The document as the server returns it: `GET /pdf-docs/:id` (`doc`, the page rows) and `GET .../pages` (`pages`,
    /// the rows with their annotations), in page order.
    pub fn from_server(doc: &PdfDoc, pages: &[PdfPage]) -> Document {
        let mut ordered: Vec<&PdfPage> = pages.iter().collect();
        ordered.sort_by_key(|p| p.summary.page_number);
        let mut out = Document {
            title: doc.summary.title.clone(),
            settings: if doc.settings.is_null() { json!({}) } else { doc.settings.clone() },
            source_path: doc.source_path.clone(),
            pages: Vec::new(),
            version: json!(1),
            file_extra: Map::new(),
            meta_extra: Map::new(),
        };
        for p in ordered {
            let mut page = Page::blank(&p.summary.id, p.summary.width, p.summary.height);
            page.rotation = p.summary.rotation;
            page.source_index = p.summary.source_index;
            page.annotations = p.annotations.iter().filter_map(|v| Annotation::from_value(v.clone())).collect();
            page.stray = p.annotations.iter().filter(|v| Annotation::from_value((*v).clone()).is_none()).cloned().collect();
            page.form_data = p.form_data.clone();
            out.pages.push(page);
        }
        out
    }

    /// What the server keeps in the `.kbpdf` file for this document (`pages` keyed by page id).
    pub fn to_server_content(&self) -> Value {
        let mut pages = Map::new();
        for p in &self.pages {
            pages.insert(p.id.clone(), p.content_value());
        }
        let mut o = self.file_extra.clone();
        o.insert("version".into(), self.version.clone());
        o.insert("pages".into(), Value::Object(pages));
        Value::Object(o)
    }

    // -- The document file ----------------------------------------------------------------------------------------

    /// The `.kbpdf` content plus the `paintsharp` block.
    pub fn to_kbpdf_value(&self) -> Value {
        let mut v = self.to_server_content();
        let mut meta = self.meta_extra.clone();
        meta.insert("title".into(), json!(self.title));
        meta.insert("settings".into(), self.settings.clone());
        if let Some(src) = &self.source_path {
            meta.insert("source_path".into(), json!(src));
        }
        let rows: Vec<Value> = self
            .pages
            .iter()
            .map(|p| {
                let mut row = p.layout_extra.clone();
                row.insert("id".into(), json!(p.id));
                row.insert("width".into(), json!(p.width));
                row.insert("height".into(), json!(p.height));
                row.insert("rotation".into(), json!(p.rotation));
                row.insert("source_index".into(), p.source_index.map_or(Value::Null, |i| json!(i)));
                Value::Object(row)
            })
            .collect();
        meta.insert("pages".into(), Value::Array(rows));
        if let Value::Object(o) = &mut v {
            o.insert("paintsharp".into(), Value::Object(meta));
        }
        v
    }

    pub fn to_kbpdf(&self) -> String {
        serde_json::to_string_pretty(&self.to_kbpdf_value()).unwrap_or_default()
    }

    pub fn from_kbpdf(text: &str) -> Result<Document, FormatError> {
        let v: Value = serde_json::from_str(text).map_err(|e| FormatError(format!("not a PDF document file: {e}")))?;
        Document::from_kbpdf_value(v)
    }

    pub fn from_kbpdf_value(v: Value) -> Result<Document, FormatError> {
        let Value::Object(mut top) = v else {
            return Err(FormatError("not a PDF document file: the root is not an object".into()));
        };
        let version = top.remove("version").unwrap_or_else(|| json!(1));
        let contents = match top.remove("pages") {
            Some(Value::Object(m)) => m,
            Some(_) => return Err(FormatError("`pages` is not an object".into())),
            None => Map::new(),
        };
        let mut meta = match top.remove("paintsharp") {
            Some(Value::Object(m)) => m,
            _ => Map::new(),
        };
        let title = meta.remove("title").and_then(|t| t.as_str().map(str::to_string)).unwrap_or_default();
        let settings = meta.remove("settings").unwrap_or_else(|| json!({}));
        let source_path = meta.remove("source_path").and_then(|t| t.as_str().map(str::to_string));
        let rows = match meta.remove("pages") {
            Some(Value::Array(rows)) => rows,
            _ => Vec::new(),
        };
        let mut doc = Document { title, settings, source_path, pages: Vec::new(), version, file_extra: top, meta_extra: meta };
        let mut seen: Vec<String> = Vec::new();
        for row in rows {
            let Value::Object(mut row) = row else { continue };
            let Some(id) = row.remove("id").and_then(|v| v.as_str().map(str::to_string)) else { continue };
            let width = row.remove("width").and_then(|v| v.as_f64()).filter(|w| *w > 0.0).unwrap_or(A4.0);
            let height = row.remove("height").and_then(|v| v.as_f64()).filter(|h| *h > 0.0).unwrap_or(A4.1);
            let mut page = Page::blank(&id, width, height);
            page.rotation = row.remove("rotation").and_then(|v| v.as_f64()).map_or(0, |r| (r.round() as i32).rem_euclid(360));
            page.source_index = row.remove("source_index").and_then(|v| v.as_i64()).map(|i| i as i32);
            page.layout_extra = row;
            if let Some(c) = contents.get(&id) {
                page.set_content(c);
            }
            seen.push(id);
            doc.pages.push(page);
        }
        // Content of pages the layout does not list (a bare server `.kbpdf`): A4 pages in key order.
        for (id, c) in &contents {
            if !seen.contains(id) {
                let mut page = Page::blank(id, A4.0, A4.1);
                page.set_content(c);
                doc.pages.push(page);
            }
        }
        Ok(doc)
    }

    // -- Page operations (no history: the editor wraps them) ------------------------------------------------------

    /// Inserts `page` so it ends up at `index` (clamped).
    pub fn insert_page(&mut self, index: usize, page: Page) {
        let i = index.min(self.pages.len());
        self.pages.insert(i, page);
    }

    /// Removes the page at `index`; the last page cannot be removed.
    pub fn remove_page(&mut self, index: usize) -> Option<Page> {
        if self.pages.len() <= 1 || index >= self.pages.len() {
            return None;
        }
        Some(self.pages.remove(index))
    }

    /// Moves the page at `from` so it ends up at `to`.
    pub fn move_page(&mut self, from: usize, to: usize) -> bool {
        if from >= self.pages.len() || to >= self.pages.len() || from == to {
            return false;
        }
        let p = self.pages.remove(from);
        self.pages.insert(to, p);
        true
    }

    /// Turns the page a quarter turn clockwise; its annotations follow the content.
    pub fn rotate_page_90(&mut self, index: usize) -> bool {
        let Some(p) = self.pages.get_mut(index) else { return false };
        let old_h = p.display_size().1;
        for a in &mut p.annotations {
            a.remap_page_rotation(old_h);
        }
        p.rotation = (p.rotation + 90).rem_euclid(360);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{PdfDocSummary, PdfPageSummary};

    fn sample() -> Document {
        let mut d = Document::new("Contract", &["p1".to_string(), "p2".to_string()]);
        d.pages[0].annotations.push(Annotation::new_text("t1", 1, 50.0, 60.0, "Hello", 14.0, "Helvetica", "#000000", "2026-01-01T00:00:00.000Z"));
        d.pages[1].rotation = 90;
        d.pages[1].source_index = Some(1);
        d
    }

    #[test]
    fn the_kbpdf_file_round_trips() {
        let d = sample();
        let text = d.to_kbpdf();
        let back = Document::from_kbpdf(&text).expect("reads");
        assert_eq!(back, d);
        assert_eq!(back.pages[1].display_size(), (back.pages[1].height, back.pages[1].width));
    }

    #[test]
    fn unknown_fields_are_kept_at_every_level() {
        let src = json!({
            "version": 1, "futureTop": [1, 2],
            "pages": {
                "p1": { "annotations": [ { "id": "a", "type": "rect", "page": 1, "x": 1, "y": 2, "width": 3, "height": 4, "newField": true }, 7 ],
                        "form_data": { "f": "v" }, "pageNote": "keep" }
            },
            "paintsharp": { "title": "T", "settings": { "editMode": true }, "extraMeta": 5,
                            "pages": [ { "id": "p1", "width": 100, "height": 200, "rotation": 270, "source_index": 0, "rowExtra": "x" } ] }
        });
        let d = Document::from_kbpdf_value(src.clone()).expect("reads");
        assert_eq!(d.title, "T");
        assert_eq!(d.pages[0].rotation, 270);
        assert_eq!(d.pages[0].annotations.len(), 1);
        assert_eq!(d.pages[0].stray, vec![json!(7)]);
        let out = d.to_kbpdf_value();
        assert_eq!(out["futureTop"], json!([1, 2]));
        assert_eq!(out["pages"]["p1"]["pageNote"], json!("keep"));
        assert_eq!(out["pages"]["p1"]["form_data"]["f"], json!("v"));
        assert_eq!(out["pages"]["p1"]["annotations"][0]["newField"], json!(true));
        assert_eq!(out["pages"]["p1"]["annotations"][1], json!(7));
        assert_eq!(out["paintsharp"]["extraMeta"], json!(5));
        assert_eq!(out["paintsharp"]["pages"][0]["rowExtra"], json!("x"));
        assert_eq!(out["paintsharp"]["settings"], json!({ "editMode": true }));
    }

    #[test]
    fn a_bare_server_content_file_opens_with_a4_pages() {
        let d = Document::from_kbpdf(r#"{ "version": 1, "pages": { "b": { "annotations": [] }, "a": { "annotations": [] } } }"#).expect("reads");
        assert_eq!(d.pages.len(), 2);
        assert_eq!((d.pages[0].width, d.pages[0].height), A4);
        assert_eq!(d.pages[0].id, "a", "key order");
    }

    #[test]
    fn the_server_content_is_what_the_web_reads() {
        let d = sample();
        let c = d.to_server_content();
        assert_eq!(c["version"], json!(1));
        assert_eq!(c["pages"]["p1"]["annotations"][0]["content"], json!("Hello"));
        assert_eq!(c["pages"]["p2"]["annotations"], json!([]));
        assert!(c.get("paintsharp").is_none(), "the server's own content has no extra block");
    }

    #[test]
    fn a_server_document_and_its_pages_become_a_document() {
        let doc = PdfDoc {
            summary: PdfDocSummary { id: "d".into(), owner_id: "u".into(), title: "Imported".into(), page_count: 2, thumbnail_path: None, is_starred: false, updated_at: String::new(), created_at: String::new() },
            source_path: Some("pdf/d.pdf".into()),
            file_id: None,
            is_trashed: false,
            settings: json!({ "editMode": true }),
            pages: Vec::new(),
        };
        let row = |id: &str, n: u32, rot: i32| PdfPage {
            summary: PdfPageSummary { id: id.into(), page_number: n, width: 595.0, height: 842.0, rotation: rot, source_index: Some(n as i32 - 1) },
            document_id: "d".into(),
            annotations: vec![json!({ "id": format!("a{n}"), "type": "highlight", "page": n, "x": 1, "y": 2, "width": 3, "height": 4, "color": "#ff0", "opacity": 0.4 })],
            form_data: Map::new(),
            updated_at: String::new(),
        };
        let d = Document::from_server(&doc, &[row("p2", 2, 90), row("p1", 1, 0)]);
        assert_eq!(d.title, "Imported");
        assert_eq!(d.pages[0].id, "p1");
        assert_eq!(d.pages[1].rotation, 90);
        assert_eq!(d.source_path.as_deref(), Some("pdf/d.pdf"));
        assert_eq!(d.pages[1].annotations[0].id(), "a2");
        assert_eq!(Document::from_kbpdf(&d.to_kbpdf()).expect("reads"), d);
    }

    #[test]
    fn page_operations() {
        let mut d = sample();
        assert!(d.move_page(0, 1));
        assert_eq!(d.pages[1].id, "p1");
        assert!(!d.move_page(0, 0));
        assert!(d.remove_page(0).is_some());
        assert!(d.remove_page(0).is_none(), "the last page stays");
        d.insert_page(9, Page::blank("n", 100.0, 200.0));
        assert_eq!(d.pages[1].id, "n");
        // A quarter turn swaps the displayed size and carries the annotations.
        let i = d.page_index("p1").expect("p1");
        let (w, h) = (d.pages[i].width, d.pages[i].height);
        assert!(d.rotate_page_90(i));
        assert_eq!(d.pages[i].rotation, 90);
        assert_eq!(d.pages[i].display_size(), (h, w));
        let a = &d.pages[i].annotations[0];
        assert_eq!(a.rotation(), 90.0);
        for _ in 0..3 {
            d.rotate_page_90(i);
        }
        assert_eq!(d.pages[i].rotation, 0);
        let a = &d.pages[i].annotations[0];
        assert!((a.base.x - 50.0).abs() < 1e-9 && (a.base.y - 60.0).abs() < 1e-9, "four quarter turns restore the position");
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        assert!(Document::from_kbpdf("nope").is_err());
        assert!(Document::from_kbpdf("[1]").is_err());
        assert!(Document::from_kbpdf(r#"{"pages": 3}"#).is_err());
    }
}
