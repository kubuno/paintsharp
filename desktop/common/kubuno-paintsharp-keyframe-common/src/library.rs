//! The account's Keyframe documents: what the start page lists and what the editor opens, over the shared
//! session ([`kubuno_paintsharp_desktop_shared`]).

use kubuno_paintsharp_desktop_shared::docs::KeyframeAnimations;
use kubuno_paintsharp_desktop_shared::{ApiResult, DocKind, Kind};
use kubuno_paintsharp_keyframe_core::{AnimData, Keyframe};

pub use kubuno_paintsharp_desktop_shared::{Created, DocRow, Error, Session};

/// The documents of the account: `kubuno_paintsharp_desktop_shared::Library` of this editor's kind.
pub type Library = kubuno_paintsharp_desktop_shared::Library<KeyframeAnimations>;

/// The kind of document this editor opens.
pub const KIND: Kind = Kind::Keyframe;

/// What the editor needs to put a document on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Opened {
    pub id: String,
    pub title: String,
    /// A one-line description of the content (size, counts…), until the editing surface exists.
    pub description: String,
}

/// The library of `session`.
pub fn library(session: &Session) -> Library {
    session.library::<KeyframeAnimations>()
}

/// The session as the account the Kubuno shell shows ([`Error::NotSignedIn`] without one).
pub fn session() -> ApiResult<Session> {
    Session::for_current_account()
}

/// Reads document `id` from the server and describes it.
pub fn open(session: &Session, id: &str) -> ApiResult<Opened> {
    let doc = library(session).get(id)?;
    Ok(Opened { id: id.to_string(), title: KeyframeAnimations::title_of(&doc), description: KeyframeAnimations::describe(&doc) })
}

/// Reads the whole animation `id` from the server (composition, layers, assets), for the editing surface.
pub fn open_full(session: &Session, id: &str) -> ApiResult<Keyframe> {
    library(session).get(id)
}

/// Saves the animation data of `id` to the server (`PUT /animations/:id/data`, the same body as the web editor).
pub fn save_data(session: &Session, id: &str, data: &AnimData) -> ApiResult<()> {
    library(session).save(id, data)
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
        assert_eq!(KIND.id(), "keyframe");
        assert_eq!(<KeyframeAnimations as DocKind>::KIND, KIND);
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
