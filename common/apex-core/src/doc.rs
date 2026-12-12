//! The document the editor works on: the artboards, the typed elements and the guides of ONE page, and the
//! `.kbvec` file around it.
//!
//! The server keeps a page as `{ artboards, elements, guides }` (`PUT /vectors/:id/pages/:pid/data`), and the
//! `.kbvec` file of a project as `{ "version": 1, "pages": { "<pageId>": <page data> } }`
//! (`server/src/services/content_files.rs`). [`Doc`] reads and writes the former; [`ApexFile`] opens a local
//! file of either shape and writes it back with everything else it held (the other pages, unknown fields).

use serde_json::{json, Map, Value};

use crate::element::{normalize_numbers, Element};
use crate::model::{ApexPageData, Artboard};
use crate::tree::migrate_groups;

/// One page of a vector project.
#[derive(Debug, Clone, PartialEq)]
pub struct Doc {
    pub artboards: Vec<Artboard>,
    pub elements: Vec<Element>,
    pub guides: Vec<Value>,
    /// Page-level fields this version does not model.
    pub extra: Map<String, Value>,
}

impl Doc {
    /// A page with the server's empty artboard (1920 x 1080 at 80, 80, white).
    pub fn blank(artboard_id: &str) -> Doc {
        Doc::from_page_data(&ApexPageData::with_artboard(artboard_id)).unwrap_or(Doc { artboards: Vec::new(), elements: Vec::new(), guides: Vec::new(), extra: Map::new() })
    }

    /// Reads the page content the server returned. An unreadable element fails the whole page (it would be
    /// lost on the next save otherwise).
    pub fn from_page_data(pd: &ApexPageData) -> Result<Doc, String> {
        let mut elements = Vec::with_capacity(pd.elements.len());
        for v in &pd.elements {
            elements.push(Element::from_json(v)?);
        }
        migrate_groups(&mut elements);
        Ok(Doc { artboards: pd.artboards.clone(), elements, guides: pd.guides.clone(), extra: pd.extra.clone() })
    }

    /// The content to save (`PUT .../data`).
    pub fn to_page_data(&self) -> ApexPageData {
        ApexPageData { artboards: self.artboards.clone(), elements: self.elements.iter().map(Element::to_json).collect(), guides: self.guides.clone(), extra: self.extra.clone() }
    }

    /// The page as JSON, whole numbers written as integers.
    pub fn to_json(&self) -> Value {
        let mut v = serde_json::to_value(self.to_page_data()).unwrap_or(Value::Null);
        normalize_numbers(&mut v);
        v
    }

    pub fn from_json(v: &Value) -> Result<Doc, String> {
        let pd: ApexPageData = serde_json::from_value(v.clone()).map_err(|e| format!("the page is unreadable: {e}"))?;
        Doc::from_page_data(&pd)
    }

    pub fn element(&self, id: &str) -> Option<&Element> {
        self.elements.iter().find(|e| e.id == id)
    }

    pub fn element_mut(&mut self, id: &str) -> Option<&mut Element> {
        self.elements.iter_mut().find(|e| e.id == id)
    }
}

/// How a local file holds its page.
#[derive(Debug, Clone, PartialEq)]
enum Shape {
    /// The page content alone.
    Page,
    /// A `.kbvec`: `{ version, pages }`; the page being edited is `page_id`.
    Project { page_id: String },
}

/// A local vector file: the page being edited and, around it, everything else the file held.
#[derive(Debug, Clone, PartialEq)]
pub struct ApexFile {
    raw: Value,
    shape: Shape,
}

impl ApexFile {
    /// Opens the text of a `.kbvec` (or of a bare page content) and its first page.
    pub fn parse(text: &str) -> Result<(ApexFile, Doc), String> {
        let raw: Value = serde_json::from_str(text).map_err(|e| format!("the file is not JSON: {e}"))?;
        if let Some(pages) = raw.get("pages").and_then(Value::as_object) {
            let (page_id, data) = pages.iter().next().ok_or("the project has no page")?;
            let doc = Doc::from_json(data)?;
            let shape = Shape::Project { page_id: page_id.clone() };
            return Ok((ApexFile { raw: raw.clone(), shape }, doc));
        }
        // A page response (`GET .../pages/:pid`) wraps the content in `data`.
        let content = raw.get("data").filter(|d| d.get("elements").is_some()).unwrap_or(&raw);
        let doc = Doc::from_json(content)?;
        Ok((ApexFile { raw: raw.clone(), shape: Shape::Page }, doc))
    }

    /// A new file around a blank page.
    pub fn blank(page_id: &str, doc: &Doc) -> ApexFile {
        let raw = json!({ "version": 1, "pages": { page_id: doc.to_json() } });
        ApexFile { raw, shape: Shape::Project { page_id: page_id.to_string() } }
    }

    /// The text to write for `doc`.
    pub fn render(&self, doc: &Doc) -> String {
        let mut raw = self.raw.clone();
        match &self.shape {
            Shape::Project { page_id } => {
                if let Some(pages) = raw.get_mut("pages").and_then(Value::as_object_mut) {
                    pages.insert(page_id.clone(), doc.to_json());
                }
            }
            Shape::Page => {
                let content = doc.to_json();
                match raw.get_mut("data").filter(|d| d.get("elements").is_some()) {
                    Some(d) => *d = content,
                    None => raw = content,
                }
            }
        }
        serde_json::to_string_pretty(&raw).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page as the web editor writes it: a few shapes, a group, a path with handles, a text.
    pub(crate) fn web_page() -> Value {
        json!({
            "artboards": [{ "id": "ab1", "name": "Artboard 1", "x": 80, "y": 80, "width": 1920, "height": 1080, "background": "white" }],
            "elements": [
                { "id": "r1", "type": "rect", "name": "Rectangle", "x": 100, "y": 100, "w": 300, "h": 200, "rotation": 0, "visible": true, "locked": false,
                  "opacity": 100, "zIndex": 0, "fill": { "type": "solid", "color": "#4a90d9", "opacity": 100 },
                  "stroke": { "color": "#1a1a1a", "opacity": 100, "width": 2, "dashArray": [] }, "cornerRadius": 12 },
                { "id": "g1", "type": "group", "name": "Group", "x": 0, "y": 0, "w": 0, "h": 0, "rotation": 0, "visible": true, "locked": false,
                  "opacity": 100, "zIndex": 1, "fill": { "type": "none" }, "stroke": null, "collapsed": false },
                { "id": "e1", "type": "ellipse", "name": "Ellipse", "x": 500, "y": 150, "w": 160, "h": 160, "rotation": 15, "visible": true, "locked": false,
                  "opacity": 80, "zIndex": 0, "fill": { "type": "linear-gradient", "angle": 90, "stops": [
                      { "color": "#ff0000", "opacity": 100, "position": 0 }, { "color": "#0000ff", "opacity": 100, "position": 1 } ] },
                  "stroke": null, "parentId": "g1" },
                { "id": "p1", "type": "path", "name": "Path", "x": 200, "y": 400, "w": 200, "h": 120, "rotation": 0, "visible": true, "locked": false,
                  "opacity": 100, "zIndex": 2, "fill": { "type": "none" },
                  "stroke": { "color": "#d6249f", "opacity": 100, "width": 4, "dashArray": [8, 4], "cap": "round", "join": "round" },
                  "points": [ { "x": 200, "y": 520, "hOut": [40, -100] }, { "x": 400, "y": 520, "hIn": [-40, -100] } ], "closed": false },
                { "id": "t1", "type": "text", "name": "Text", "x": 450, "y": 420, "w": 300, "h": 40, "rotation": 0, "visible": true, "locked": false,
                  "opacity": 100, "zIndex": 3, "fill": { "type": "solid", "color": "#1a1a1a", "opacity": 100 }, "stroke": null,
                  "text": "Hello Apex", "fontSize": 32, "fontFamily": "Inter", "fontWeight": 400, "italic": false, "align": "left" }
            ],
            "guides": [{ "id": "gd1", "type": "v", "position": 960 }]
        })
    }

    #[test]
    fn a_web_page_round_trips_without_loss() {
        let page = web_page();
        let doc = Doc::from_json(&page).expect("page");
        assert_eq!(doc.elements.len(), 5);
        assert_eq!(doc.to_json(), page);
    }

    #[test]
    fn a_kbvec_keeps_its_other_pages_and_unknown_fields() {
        let file = json!({ "version": 1, "extraRoot": true, "pages": { "pg1": web_page(), "pg2": { "artboards": [], "elements": [], "guides": [] } } });
        let (f, mut doc) = ApexFile::parse(&file.to_string()).expect("kbvec");
        doc.elements.retain(|e| e.id != "t1");
        let out: Value = serde_json::from_str(&f.render(&doc)).expect("json");
        assert_eq!(out["extraRoot"], json!(true));
        assert_eq!(out["pages"]["pg2"], file["pages"]["pg2"]);
        assert_eq!(out["pages"]["pg1"]["elements"].as_array().map(Vec::len), Some(4));
    }

    #[test]
    fn a_bare_page_and_a_page_response_open_too() {
        let (f, doc) = ApexFile::parse(&web_page().to_string()).expect("bare");
        assert_eq!(doc.elements.len(), 5);
        assert_eq!(serde_json::from_str::<Value>(&f.render(&doc)).expect("json"), web_page());
        let resp = json!({ "id": "pg", "name": "Page 1", "position": 0, "data": web_page() });
        let (f, doc) = ApexFile::parse(&resp.to_string()).expect("response");
        let out: Value = serde_json::from_str(&f.render(&doc)).expect("json");
        assert_eq!(out["data"], web_page());
        assert_eq!(out["name"], json!("Page 1"));
    }

    #[test]
    fn an_unreadable_element_fails_the_page_instead_of_being_dropped() {
        let bad = json!({ "artboards": [], "elements": [ { "id": "x", "type": "rect", "x": "oops" } ], "guides": [] });
        assert!(Doc::from_json(&bad).is_err());
    }

    #[test]
    fn a_blank_page_has_the_servers_artboard() {
        let doc = Doc::blank("ab");
        assert_eq!((doc.artboards[0].width, doc.artboards[0].height, doc.artboards[0].background.as_str()), (1920.0, 1080.0, "white"));
        assert_eq!(doc.to_json()["artboards"][0]["x"], json!(80));
    }
}
