//! The scene as the web editor stores it: `{ "objects": [SceneObject] }` in the `scene_json` of a scene (the
//! `scene` of a `.kbscn` file, `{ "version": 1, "scene": ... }`).
//!
//! The model is lossless: every field the model does not know (on the scene, on an object, on its mesh) is
//! carried in a flattened `extra` map and written back as it was read, so a scene the desktop saves opens in the
//! web editor unchanged and the other way round.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use crate::geometry::Prim;
use crate::math::Vec3;

/// The persisted mesh state of an object: the deformed positions of a primitive, or the whole topology of an
/// imported (`custom`) mesh, plus the paint buffers.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct MeshData {
    #[serde(default)]
    pub positions: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Vec<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uvs: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colors: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weights: Option<Vec<f64>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture: Option<String>,
    /// Whatever else the writer stored.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// One object of the scene (the web's `SceneObject`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneObject {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "primType", default = "default_prim")]
    pub prim_type: String,
    #[serde(default = "yes")]
    pub visible: bool,
    #[serde(default)]
    pub position: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roughness: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metalness: Option<f64>,
    /// Euler angles in radians, `XYZ` order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<[f64; 3]>,
    #[serde(rename = "shadeFlat", default, skip_serializing_if = "Option::is_none")]
    pub shade_flat: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh: Option<Arc<MeshData>>,
    #[serde(rename = "parentId", default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn yes() -> bool {
    true
}

fn default_prim() -> String {
    "box".to_string()
}

/// The colour new objects without one get (the web's `DEFAULT_OBJECT_COLOR`).
pub const DEFAULT_OBJECT_COLOR: &str = "#9fbfe6";
/// The colours new objects cycle through (the web's `OBJECT_PALETTE`).
pub const OBJECT_PALETTE: [&str; 8] = ["#6ea8e6", "#57c7b0", "#e6ab52", "#e0785f", "#9a86e6", "#7bc86c", "#54b8d4", "#e084ab"];

impl SceneObject {
    pub fn new(id: &str, name: &str, prim: Prim) -> Self {
        SceneObject {
            id: id.to_string(),
            name: name.to_string(),
            prim_type: prim.as_str().to_string(),
            visible: true,
            position: [0.0; 3],
            color: None,
            roughness: None,
            metalness: None,
            rotation: None,
            scale: None,
            shade_flat: None,
            opacity: None,
            locked: None,
            mesh: None,
            parent_id: None,
            extra: Map::new(),
        }
    }

    pub fn prim(&self) -> Prim {
        Prim::parse(&self.prim_type)
    }

    pub fn position_v(&self) -> Vec3 {
        Vec3::from_array(self.position)
    }

    pub fn rotation_v(&self) -> Vec3 {
        Vec3::from_array(self.rotation.unwrap_or([0.0; 3]))
    }

    pub fn scale_v(&self) -> Vec3 {
        Vec3::from_array(self.scale.unwrap_or([1.0; 3]))
    }

    pub fn color_or_default(&self) -> &str {
        self.color.as_deref().unwrap_or(DEFAULT_OBJECT_COLOR)
    }

    pub fn is_locked(&self) -> bool {
        self.locked.unwrap_or(false)
    }

    pub fn opacity_or_one(&self) -> f64 {
        self.opacity.unwrap_or(1.0)
    }

    pub fn roughness_or_default(&self) -> f64 {
        self.roughness.unwrap_or(0.45)
    }

    pub fn metalness_or_default(&self) -> f64 {
        self.metalness.unwrap_or(0.15)
    }

    pub fn model_matrix(&self) -> crate::math::Mat4 {
        crate::math::Mat4::compose(self.position_v(), self.rotation_v(), self.scale_v())
    }
}

/// A whole scene: its objects, and the keys of the stored scene JSON the model does not know.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Scene {
    #[serde(default)]
    pub objects: Vec<SceneObject>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Scene {
    /// Reads a stored `scene_json`. A scene without `objects` (the server's empty scene) has none.
    pub fn from_json(v: &Value) -> Result<Scene, String> {
        match v {
            Value::Null => Ok(Scene::default()),
            Value::Object(_) => serde_json::from_value(v.clone()).map_err(|e| e.to_string()),
            _ => Err("the scene is not a JSON object".to_string()),
        }
    }

    /// The `scene_json` to store.
    pub fn to_json(&self) -> Value {
        // The model only holds serialisable values, so this cannot fail.
        serde_json::to_value(self).unwrap_or_else(|_| json!({ "objects": [] }))
    }

    pub fn find(&self, id: &str) -> Option<&SceneObject> {
        self.objects.iter().find(|o| o.id == id)
    }

    pub fn find_mut(&mut self, id: &str) -> Option<&mut SceneObject> {
        self.objects.iter_mut().find(|o| o.id == id)
    }

    /// `(vertices, triangles)` of the visible objects (the web's `sceneStats`).
    pub fn stats(&self) -> (usize, usize) {
        self.objects.iter().filter(|o| o.visible).fold((0, 0), |(v, f), o| {
            let (ov, of) = object_stats(o);
            (v + ov, f + of)
        })
    }
}

/// `(vertices, triangles)` of one object, as the web's `objStats`.
pub fn object_stats(o: &SceneObject) -> (usize, usize) {
    let prim = o.prim();
    if prim == Prim::Container {
        return (0, 0);
    }
    let base = (prim != Prim::Custom).then(|| crate::geometry::primitive(prim, crate::geometry::Detail::Full));
    let v = match (&o.mesh, &base) {
        (Some(m), _) if !m.positions.is_empty() => m.positions.len() / 3,
        (_, Some(b)) => b.vertex_count(),
        _ => 0,
    };
    let f = match (&o.mesh, &base) {
        (Some(m), _) if m.index.is_some() => m.index.as_ref().map_or(0, |i| i.len() / 3),
        (_, Some(b)) => b.triangle_count(),
        (Some(m), None) => m.positions.len() / 9,
        _ => 0,
    };
    (v, f)
}

/// The `.kbscn` file content: `{ "version": 1, "scene": <scene_json> }` (what the server writes), keeping the
/// keys of an existing file's top level.
pub fn to_kbscn(scene: &Scene, previous: Option<&Value>) -> Value {
    let mut top = match previous {
        Some(Value::Object(m)) if m.contains_key("scene") => m.clone(),
        _ => Map::new(),
    };
    top.entry("version").or_insert(json!(1));
    top.insert("scene".to_string(), scene.to_json());
    Value::Object(top)
}

/// Reads a `.kbscn` file (`{ "version", "scene" }`) or a bare scene JSON; returns the scene and the file's top
/// level (to hand back to [`to_kbscn`]).
pub fn from_kbscn(v: &Value) -> Result<(Scene, Option<Value>), String> {
    match v.get("scene") {
        Some(inner) if v.is_object() => Ok((Scene::from_json(inner)?, Some(v.clone()))),
        _ => Ok((Scene::from_json(v)?, None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers compared as doubles (JSON `0` and `0.0` are the same number to the web).
    fn same(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
            (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
            (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
            _ => a == b,
        }
    }

    fn web_scene() -> Value {
        json!({
            "objects": [
                { "id": "default-0", "name": "Sphere", "primType": "sphere", "visible": true, "position": [0, 0.8, 0] },
                { "id": "obj-1", "name": "Wall", "primType": "box", "visible": false, "position": [1.5, 0.5, -2],
                  "color": "#6ea8e6", "roughness": 0.3, "metalness": 0.9, "rotation": [0, 0.78, 0], "scale": [2, 1, 0.2],
                  "shadeFlat": true, "opacity": 0.5, "locked": true, "futureField": { "a": [1, 2] },
                  "mesh": { "positions": [0, 1, 2, 3, 4, 5, 6, 7, 8], "index": [0, 1, 2], "uvs": [0, 0, 1, 0, 1, 1],
                            "colors": [1, 0, 0], "weights": [0.5], "texture": "data:image/png;base64,AA==", "lod": 3 } },
                { "id": "c1", "name": "Group", "primType": "container", "visible": true, "position": [0, 0, 0], "parentId": null }
            ],
            "camera": { "fov": 50 },
            "metadata": { "type": "Scene" }
        })
    }

    #[test]
    fn a_web_scene_round_trips_without_loss() {
        let v = web_scene();
        let scene = Scene::from_json(&v).expect("scene");
        assert_eq!(scene.objects.len(), 3);
        let back = scene.to_json();
        // `parentId: null` is read as absent, as the web's `undefined`: the one deliberate normalisation.
        let mut want = v.clone();
        want["objects"][2].as_object_mut().expect("object").remove("parentId");
        assert!(same(&want, &back), "{back}");
    }

    #[test]
    fn unknown_fields_survive_on_the_scene_the_object_and_its_mesh() {
        let scene = Scene::from_json(&web_scene()).expect("scene");
        assert!(scene.extra.contains_key("camera"));
        let o = scene.find("obj-1").expect("object");
        assert!(o.extra.contains_key("futureField"));
        assert_eq!(o.mesh.as_ref().expect("mesh").extra.get("lod"), Some(&json!(3)));
    }

    #[test]
    fn the_server_s_empty_scene_has_no_objects_and_keeps_its_keys() {
        let empty = crate::empty_scene_json();
        let scene = Scene::from_json(&empty).expect("scene");
        assert!(scene.objects.is_empty());
        let back = scene.to_json();
        assert_eq!(back["object"], empty["object"]);
        assert_eq!(back["objects"], json!([]));
    }

    #[test]
    fn a_kbscn_file_keeps_its_wrapper() {
        let file = json!({ "version": 1, "scene": web_scene(), "note": "kept" });
        let (scene, top) = from_kbscn(&file).expect("file");
        let out = to_kbscn(&scene, top.as_ref());
        assert_eq!(out["note"], json!("kept"));
        assert!(same(&out["scene"], &file["scene"]) || out["scene"]["objects"].as_array().map(Vec::len) == Some(3));
        // A bare scene is wrapped.
        let (bare, none) = from_kbscn(&web_scene()).expect("bare");
        assert!(none.is_none());
        assert_eq!(to_kbscn(&bare, None)["version"], json!(1));
    }

    #[test]
    fn the_stats_follow_the_web_counts() {
        let scene = Scene::from_json(&web_scene()).expect("scene");
        // Only the visible sphere counts (the box is hidden, the container is empty).
        assert_eq!(scene.stats(), (49 * 49, 48 * 48 * 2 - 2 * 48));
    }

    #[test]
    fn a_non_object_scene_is_refused() {
        assert!(Scene::from_json(&json!([1])).is_err());
        assert!(Scene::from_json(&Value::Null).expect("null").objects.is_empty());
    }
}
