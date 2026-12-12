//! The vector project as the server stores it.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// One row of `GET /vectors` (`projects[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApexProjectSummary {
    pub id: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    #[serde(default)]
    pub is_starred: bool,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub created_at: String,
}

/// A page as the project lists it (`pages[]` of `GET /vectors/:id`, `GET /vectors/:id/pages`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApexPageSummary {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub position: i32,
}

/// `GET /vectors/:id`: the row, the project settings and the page list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApexProject {
    #[serde(flatten)]
    pub summary: ApexProjectSummary,
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub is_trashed: bool,
    /// The project settings (units, grid, colour profile…), kept opaque.
    #[serde(default)]
    pub settings: Value,
    #[serde(default)]
    pub pages: Vec<ApexPageSummary>,
}

impl ApexProject {
    /// The page to open first: the lowest position.
    pub fn first_page(&self) -> Option<&ApexPageSummary> {
        self.pages.iter().min_by_key(|p| p.position)
    }
}

/// An artboard of a page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Artboard {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub height: f64,
    #[serde(default)]
    pub background: String,
    /// Fields this version does not model, written back as they came.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The content of a page (`data` of `GET /vectors/:id/pages/:pid`, the body of `PUT .../data`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ApexPageData {
    #[serde(default)]
    pub artboards: Vec<Artboard>,
    /// Rectangles, ellipses, paths, text, groups, images, symmetry: one JSON object each, with a `type`.
    #[serde(default)]
    pub elements: Vec<Value>,
    #[serde(default)]
    pub guides: Vec<Value>,
    /// Page-level fields this version does not model, written back as they came.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl ApexPageData {
    /// A page with one artboard, like the server's empty page (1920 x 1080 at 80, 80, white).
    pub fn with_artboard(id: impl Into<String>) -> Self {
        Self {
            artboards: vec![Artboard { id: id.into(), name: "Artboard 1".into(), x: 80.0, y: 80.0, width: 1920.0, height: 1080.0, background: "white".into(), extra: Map::new() }],
            elements: Vec::new(),
            guides: Vec::new(),
            extra: Map::new(),
        }
    }
}

/// `GET /vectors/:id/pages/:pid`: the page row and its content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ApexPage {
    #[serde(flatten)]
    pub summary: ApexPageSummary,
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub data: ApexPageData,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub created_at: String,
}

/// `POST /vectors`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewApexProject {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// `POST /vectors/:id/pages`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewApexPage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// The `type` of a page element (`rect`, `ellipse`, `path`, `text`, `group`, `image`, `symmetry`), if it has one.
pub fn element_type(element: &Value) -> Option<&str> {
    element.get("type").and_then(Value::as_str)
}

/// Every top-level key of `settings`, for diagnostics.
pub fn settings_keys(settings: &Value) -> Vec<&str> {
    settings.as_object().map(|m: &Map<String, Value>| m.keys().map(String::as_str).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_project_reads_its_pages_and_picks_the_first() {
        let p: ApexProject = serde_json::from_value(json!({
            "id": "p1", "owner_id": "u", "title": "Logo", "thumbnail_path": null, "is_starred": false,
            "updated_at": "2026-12-01T10:00:00Z", "created_at": "2026-12-01T09:00:00Z",
            "settings": { "unit": "px" }, "is_trashed": false,
            "pages": [ { "id": "b", "name": "Two", "position": 1 }, { "id": "a", "name": "One", "position": 0 } ]
        }))
        .expect("project");
        assert_eq!(p.summary.title, "Logo");
        assert_eq!(p.first_page().map(|g| g.name.as_str()), Some("One"));
        assert_eq!(settings_keys(&p.settings), vec!["unit"]);
    }

    #[test]
    fn a_page_keeps_its_elements_as_json() {
        let page: ApexPage = serde_json::from_value(json!({
            "id": "pg", "name": "Page 1", "position": 0, "project_id": "p1",
            "data": {
                "artboards": [ { "id": "ab", "name": "Artboard 1", "x": 80, "y": 80, "width": 1920, "height": 1080, "background": "white" } ],
                "elements": [ { "id": "e1", "type": "rect", "x": 1.5, "y": 2, "width": 10, "height": 20 } ],
                "guides": []
            },
            "updated_at": "", "created_at": ""
        }))
        .expect("page");
        assert_eq!(page.data.artboards[0].width, 1920.0);
        assert_eq!(element_type(&page.data.elements[0]), Some("rect"));
        // The save body is the data object alone.
        let body = serde_json::to_value(&page.data).expect("body");
        assert_eq!(body["elements"][0]["x"], json!(1.5));
    }

    #[test]
    fn an_empty_page_has_the_servers_artboard() {
        let d = ApexPageData::with_artboard("ab");
        assert_eq!(serde_json::to_value(&d).expect("v")["artboards"][0]["name"], "Artboard 1");
        assert_eq!(serde_json::to_value(NewApexProject::default()).expect("v"), json!({}));
    }
}
