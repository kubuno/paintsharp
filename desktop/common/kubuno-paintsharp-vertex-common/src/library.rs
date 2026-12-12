//! The account's Vertex documents: what the start page lists and what the editor opens, over the shared
//! session ([`kubuno_paintsharp_desktop_shared`]).

use kubuno_paintsharp_desktop_shared::docs::VertexScenes;
use kubuno_paintsharp_vertex_core::{Scene, VertexSceneSave};
use kubuno_paintsharp_desktop_shared::{ApiResult, DocKind, Kind};

pub use kubuno_paintsharp_desktop_shared::{Created, DocRow, Error, Session};

/// The documents of the account: `kubuno_paintsharp_desktop_shared::Library` of this editor's kind.
pub type Library = kubuno_paintsharp_desktop_shared::Library<VertexScenes>;

/// The kind of document this editor opens.
pub const KIND: Kind = Kind::Vertex;

/// What the editor needs to put a document on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    pub id: String,
    pub title: String,
    /// A one-line description of the content (counts).
    pub description: String,
    /// The scene the server stores (the web editor's `{ objects: [...] }`, unknown fields kept).
    pub scene: Scene,
}

/// The library of `session`.
pub fn library(session: &Session) -> Library {
    session.library::<VertexScenes>()
}

/// The session as the account the Kubuno shell shows ([`Error::NotSignedIn`] without one).
pub fn session() -> ApiResult<Session> {
    Session::for_current_account()
}

/// Reads document `id` from the server and describes it.
pub fn open(session: &Session, id: &str) -> ApiResult<Opened> {
    let doc = library(session).get(id)?;
    let scene = Scene::from_json(&doc.scene_json).map_err(|e| Error::Malformed(format!("the scene is unreadable: {e}")))?;
    let (vertices, faces) = scene.stats();
    let description = format!("{} objects, {vertices} vertices, {faces} faces", scene.objects.len());
    Ok(Opened { id: id.to_string(), title: VertexScenes::title_of(&doc), description, scene })
}

/// Saves `scene` into document `id` (`PATCH /scenes/:id` with the scene JSON and its vertex / face counts, as the
/// web editor does).
pub fn save(session: &Session, id: &str, scene: &Scene) -> ApiResult<()> {
    let (vertices, faces) = scene.stats();
    let body = VertexSceneSave { scene_json: Some(scene.to_json()), vertex_count: Some(vertices as i64), face_count: Some(faces as i64), ..Default::default() };
    library(session).save(id, &body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_desktop_shared::{Response, Wire};
    use serde_json::{json, Value};
    use std::sync::Arc;

    type Answer = Box<dyn Fn(&str, &str) -> Response + Send + Sync>;

    struct Canned(Answer);

    impl Wire for Canned {
        fn send(&self, method: &str, path: &str, _body: Option<&Value>) -> ApiResult<Response> {
            Ok((self.0)(method, path))
        }
    }

    fn session_answering(answer: impl Fn(&str, &str) -> Response + Send + Sync + 'static) -> Session {
        Session::with_wire(Arc::new(Canned(Box::new(answer))))
    }

    #[test]
    fn this_editor_opens_its_own_kind() {
        assert_eq!(KIND.id(), "vertex");
        assert_eq!(<VertexScenes as DocKind>::KIND, KIND);
    }

    #[test]
    fn the_library_reads_the_list_of_its_collection() {
        let want = kubuno_paintsharp_desktop_shared::routes::list(KIND);
        let s = session_answering(move |method, path| {
            if method == "GET" && path == want {
                Response::json(200, &json!({ KIND.list_key(): [] }))
            } else {
                Response::json(404, &json!({ "error": "NOT_FOUND", "message": path }))
            }
        });
        assert_eq!(library(&s).rows(), Ok(Vec::new()));
    }

    #[test]
    fn a_scene_opens_with_its_objects_and_saves_back_whole() {
        let stored = json!({ "objects": [{ "id": "o1", "name": "Cube", "primType": "box", "visible": true, "position": [0, 0.5, 0], "futureField": 7 }], "extra": true });
        let want_get = kubuno_paintsharp_desktop_shared::routes::item(KIND, "s1", "");
        let patched = Arc::new(std::sync::Mutex::new(None::<Value>));
        let seen = patched.clone();
        struct Recording(Arc<std::sync::Mutex<Option<Value>>>, Value, String);
        impl Wire for Recording {
            fn send(&self, method: &str, path: &str, body: Option<&Value>) -> ApiResult<Response> {
                if method == "PATCH" {
                    *self.0.lock().expect("lock") = body.cloned();
                    return Ok(Response::json(200, &json!({})));
                }
                assert_eq!((method, path), ("GET", self.2.as_str()));
                Ok(Response::json(200, &json!({ "id": "s1", "title": "Room", "scene_json": self.1.clone() })))
            }
        }
        let s = Session::with_wire(Arc::new(Recording(seen, stored, want_get)));
        let opened = open(&s, "s1").expect("open");
        assert_eq!((opened.title.as_str(), opened.scene.objects.len()), ("Room", 1));
        save(&s, "s1", &opened.scene).expect("save");
        let sent = patched.lock().expect("lock").clone().expect("a PATCH body");
        assert_eq!(sent["scene_json"]["objects"][0]["futureField"], json!(7));
        assert_eq!(sent["scene_json"]["extra"], json!(true));
        assert_eq!((sent["vertex_count"].as_i64(), sent["face_count"].as_i64()), (Some(1014), Some(1728)));
    }

    #[test]
    fn a_missing_document_does_not_open() {
        let s = session_answering(|_, _| Response::json(404, &json!({ "error": "NOT_FOUND", "message": "x" })));
        assert_eq!(open(&s, "nope"), Err(Error::NotFound));
    }
}
