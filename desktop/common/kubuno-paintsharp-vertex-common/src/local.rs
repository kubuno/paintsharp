//! Local `.kbscn` scene files: what `--file <path>` opens and Ctrl+S writes back. The format is the one the server
//! stores in Drive - `{ "version": 1, "scene": { "objects": [...] } }` - and a bare scene JSON is read too.

use std::path::{Path, PathBuf};

use kubuno_paintsharp_vertex_core::{from_kbscn, to_kbscn, Scene};
use serde_json::Value;

/// A scene file: the scene and the file's own top level (kept on write).
#[derive(Debug, Clone, PartialEq)]
pub struct LocalScene {
    pub path: PathBuf,
    pub scene: Scene,
    top: Option<Value>,
}

impl LocalScene {
    /// A file name without its extension, the document's title.
    pub fn title(&self) -> String {
        self.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Reads `path`; a missing file is a new, empty scene that [`LocalScene::write`] will create.
    pub fn read(path: &Path) -> Result<LocalScene, String> {
        if !path.exists() {
            return Ok(LocalScene { path: path.to_path_buf(), scene: Scene::default(), top: None });
        }
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let v: Value = serde_json::from_str(&text).map_err(|e| format!("{}: not a scene file ({e})", path.display()))?;
        let (scene, top) = from_kbscn(&v).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(LocalScene { path: path.to_path_buf(), scene, top })
    }

    /// Writes `scene` to the file (replacing it atomically through a temporary sibling).
    pub fn write(&mut self, scene: &Scene) -> Result<(), String> {
        let content = to_kbscn(scene, self.top.as_ref());
        let text = serde_json::to_string(&content).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("kbscn.tmp");
        std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path).map_err(|e| format!("{}: {e}", self.path.display()))?;
        self.scene = scene.clone();
        self.top = Some(content);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kubuno-vertex-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        dir.join(name)
    }

    #[test]
    fn a_file_round_trips_with_its_unknown_fields() {
        let path = temp("room.kbscn");
        let file = json!({ "version": 1, "note": "kept", "scene": { "objects": [
            { "id": "a", "name": "A", "primType": "sphere", "visible": true, "position": [1, 2, 3], "mesh": { "positions": [0, 1, 2], "lod": 2 }, "tag": "x" }
        ], "camera": { "fov": 50 } } });
        std::fs::write(&path, file.to_string()).expect("write");
        let mut local = LocalScene::read(&path).expect("read");
        assert_eq!((local.title().as_str(), local.scene.objects.len()), ("room", 1));
        let scene = local.scene.clone();
        local.write(&scene).expect("save");
        let back: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read back")).expect("json");
        assert_eq!(back["note"], json!("kept"));
        assert_eq!(back["scene"]["camera"], json!({ "fov": 50 }));
        assert_eq!(back["scene"]["objects"][0]["tag"], json!("x"));
        assert_eq!(back["scene"]["objects"][0]["mesh"]["lod"], json!(2));
        assert_eq!(back["scene"]["objects"][0]["position"], json!([1.0, 2.0, 3.0]));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_missing_file_is_a_new_scene_and_a_bad_one_is_an_error() {
        let path = temp("new.kbscn");
        let _ = std::fs::remove_file(&path);
        let mut local = LocalScene::read(&path).expect("new");
        assert!(local.scene.objects.is_empty());
        let scene = local.scene.clone();
        local.write(&scene).expect("create");
        assert!(path.exists());
        std::fs::write(&path, "not json").expect("write");
        assert!(LocalScene::read(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_bare_scene_json_is_read_and_written_wrapped() {
        let path = temp("bare.kbscn");
        std::fs::write(&path, json!({ "objects": [{ "id": "a", "name": "A", "primType": "box", "visible": true, "position": [0, 0, 0] }] }).to_string()).expect("write");
        let mut local = LocalScene::read(&path).expect("read");
        let scene = local.scene.clone();
        local.write(&scene).expect("save");
        let back: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read back")).expect("json");
        assert_eq!(back["version"], json!(1));
        assert_eq!(back["scene"]["objects"].as_array().map(Vec::len), Some(1));
        let _ = std::fs::remove_file(&path);
    }
}
