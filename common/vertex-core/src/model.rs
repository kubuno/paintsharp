//! The 3D scene as the server stores it.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// One row of `GET /scenes` (`scenes[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VertexSceneSummary {
    pub id: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub is_starred: bool,
    #[serde(default)]
    pub vertex_count: u64,
    #[serde(default)]
    pub face_count: u64,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub created_at: String,
}

/// `GET /scenes/:id`: the row plus the `.kbscn` file's scene (`scene_json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VertexScene {
    #[serde(flatten)]
    pub summary: VertexSceneSummary,
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub is_trashed: bool,
    /// Three.js' scene JSON (`metadata`, `object`, `geometries`, `materials`…), kept opaque.
    #[serde(default = "empty_scene_json")]
    pub scene_json: Value,
}

/// The scene a new `.kbscn` file starts with (`empty_scene_json` of the server).
pub fn empty_scene_json() -> Value {
    json!({ "metadata": { "version": 4.6, "type": "Scene" }, "object": { "type": "Scene", "children": [] } })
}

impl VertexScene {
    /// The direct children of a Three.js-style `object` of the stored scene (empty for the editors' own format;
    /// see [`crate::scene::Scene`] for its `objects`).
    pub fn root_children(&self) -> &[Value] {
        self.scene_json.pointer("/object/children").and_then(Value::as_array).map_or(&[], Vec::as_slice)
    }
}

/// `POST /scenes`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewVertexScene {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// `PATCH /scenes/:id`: a scene is saved by patching, every field optional (the save sets `scene_json` and the
/// counts; a rename sets `title`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct VertexSceneSave {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_json: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_starred: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertex_count: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_count: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scene_reads_the_row_and_its_threejs_json() {
        let s: VertexScene = serde_json::from_value(json!({
            "id": "s1", "owner_id": "u", "title": "Room", "description": null, "thumbnail_url": null,
            "is_starred": false, "vertex_count": 8, "face_count": 12,
            "updated_at": "2026-12-01T10:00:00Z", "created_at": "2026-12-01T09:00:00Z", "is_trashed": false,
            "scene_json": { "metadata": { "version": 4.6 }, "object": { "type": "Scene", "children": [ { "type": "Mesh" } ] } }
        }))
        .expect("scene");
        assert_eq!((s.summary.vertex_count, s.summary.face_count), (8, 12));
        assert_eq!(s.root_children().len(), 1);
    }

    #[test]
    fn a_missing_scene_is_the_empty_scene() {
        let s: VertexScene = serde_json::from_value(json!({ "id": "s", "title": "T" })).expect("scene");
        assert_eq!(s.scene_json, empty_scene_json());
        assert!(s.root_children().is_empty());
    }

    #[test]
    fn a_save_sends_only_what_it_sets() {
        let save = VertexSceneSave { scene_json: Some(empty_scene_json()), vertex_count: Some(0), ..Default::default() };
        let v = serde_json::to_value(save).expect("v");
        assert!(v.get("title").is_none() && v.get("scene_json").is_some());
        assert_eq!(serde_json::to_value(NewVertexScene { title: Some("A".into()), description: None }).expect("v"), json!({ "title": "A" }));
    }
}
