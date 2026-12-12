//! The account's Layer documents: what the start page lists and what the editor opens, over the shared
//! session ([`kubuno_paintsharp_desktop_shared`]).

use kubuno_paintsharp_desktop_shared::docs::LayerDocs;
use kubuno_paintsharp_desktop_shared::{ApiResult, DocKind, Kind};

use kubuno_paintsharp_layer_core::{LayerDoc, LayerStructureItem, LayerStructureSave};

pub use kubuno_paintsharp_desktop_shared::{Created, DocRow, Error, Session};

/// The documents of the account: `kubuno_paintsharp_desktop_shared::Library` of this editor's kind.
pub type Library = kubuno_paintsharp_desktop_shared::Library<LayerDocs>;

/// The kind of document this editor opens.
pub const KIND: Kind = Kind::Layer;

/// What the editor needs to put a document on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    pub id: String,
    pub title: String,
    /// A one-line description of the content (size, counts...).
    pub description: String,
    /// The document as the server returned it: the editor builds its session from it.
    pub doc: LayerDoc,
}

/// The library of `session`.
pub fn library(session: &Session) -> Library {
    session.library::<LayerDocs>()
}

/// The session as the account the Kubuno shell shows ([`Error::NotSignedIn`] without one).
pub fn session() -> ApiResult<Session> {
    Session::for_current_account()
}

/// Reads document `id` from the server and describes it.
pub fn open(session: &Session, id: &str) -> ApiResult<Opened> {
    let doc = library(session).get(id)?;
    Ok(Opened { id: id.to_string(), title: LayerDocs::title_of(&doc), description: LayerDocs::describe(&doc), doc })
}

/// Saves the layer tree of document `id` (`PUT /layer-docs/:id/structure`, what the web editor's autosave sends).
/// When the document was cropped, `size` (its new width and height) is sent first (`PATCH /layer-docs/:id`) so the
/// row keeps agreeing with the pixels.
pub fn save(session: &Session, id: &str, structure: Vec<LayerStructureItem>, size: Option<(u32, u32)>) -> ApiResult<()> {
    let lib = library(session);
    if let Some((w, h)) = size {
        lib.patch(id, serde_json::json!({ "width": w, "height": h }))?;
    }
    let count = structure.len() as u32;
    lib.save(id, &LayerStructureSave { layers_structure: structure, layer_count: Some(count) })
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
        assert_eq!(KIND.id(), "layer");
        assert_eq!(<LayerDocs as DocKind>::KIND, KIND);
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
    fn a_missing_document_does_not_open() {
        let s = session_answering(|_, _| Response::json(404, &json!({ "error": "NOT_FOUND", "message": "x" })));
        assert_eq!(open(&s, "nope"), Err(Error::NotFound));
    }
}
