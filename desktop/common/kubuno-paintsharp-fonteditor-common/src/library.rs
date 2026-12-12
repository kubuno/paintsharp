//! The account's FontEditor documents: what the start page lists and what the editor opens, over the shared
//! session ([`kubuno_paintsharp_desktop_shared`]).

use kubuno_paintsharp_desktop_shared::docs::FontProjects;
use kubuno_paintsharp_desktop_shared::{ApiResult, DocKind, Kind};

use kubuno_paintsharp_fonteditor_core::geometry::count_drawn_glyphs;
use kubuno_paintsharp_fonteditor_core::{FontData, FontDataSave};

pub use kubuno_paintsharp_desktop_shared::{Created, DocRow, Error, Session};

/// The documents of the account: `kubuno_paintsharp_desktop_shared::Library` of this editor's kind.
pub type Library = kubuno_paintsharp_desktop_shared::Library<FontProjects>;

/// The kind of document this editor opens.
pub const KIND: Kind = Kind::FontEditor;

/// What the editor needs to put a document on screen.
#[derive(Debug, Clone, PartialEq)]
pub struct Opened {
    pub id: String,
    pub title: String,
    /// A one-line description of the content (family, style, counts).
    pub description: String,
    /// The font definition the server returned.
    pub data: FontData,
}

/// The library of `session`.
pub fn library(session: &Session) -> Library {
    session.library::<FontProjects>()
}

/// The session as the account the Kubuno shell shows ([`Error::NotSignedIn`] without one).
pub fn session() -> ApiResult<Session> {
    Session::for_current_account()
}

/// Reads document `id` from the server and describes it.
pub fn open(session: &Session, id: &str) -> ApiResult<Opened> {
    let doc = library(session).get(id)?;
    Ok(Opened { id: id.to_string(), title: FontProjects::title_of(&doc), description: FontProjects::describe(&doc), data: doc.data })
}

/// The body of a save: the whole definition plus the number of drawn glyphs the list shows (the web's
/// `countDrawnGlyphs`).
pub fn save_body(font: &FontData) -> FontDataSave {
    FontDataSave { data: font.clone(), glyph_count: Some(count_drawn_glyphs(font)) }
}

/// Writes the font of document `id` to the server (`PUT /fonts/:id/data`).
pub fn save(session: &Session, id: &str, font: &FontData) -> ApiResult<()> {
    library(session).save(id, &save_body(font))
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
        assert_eq!(KIND.id(), "fonteditor");
        assert_eq!(<FontProjects as DocKind>::KIND, KIND);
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
    fn a_document_opens_with_its_font_and_saves_with_the_drawn_count() {
        let s = session_answering(|method, path| {
            if method == "GET" && path.ends_with("/f1") {
                Response::json(200, &json!({
                    "id": "f1", "title": "Sans", "data": { "familyName": "Sans", "styleName": "Regular", "unitsPerEm": 1000, "ascender": 800, "descender": -200,
                        "capHeight": 700, "xHeight": 500, "glyphs": { "65": { "unicode": 65, "advance": 600, "contours": [[{ "x": 0, "y": 0 }]] }, "66": { "unicode": 66, "advance": 600, "contours": [] } }, "kerning": [] }
                }))
            } else if method == "PUT" && path.ends_with("/f1/data") {
                Response::json(200, &json!({ "ok": true }))
            } else {
                Response::json(404, &json!({ "error": "NOT_FOUND", "message": path }))
            }
        });
        let o = open(&s, "f1").expect("open");
        assert_eq!(o.data.glyphs.len(), 2);
        assert_eq!(save_body(&o.data).glyph_count, Some(1), "only the drawn glyphs are counted");
        assert_eq!(save(&s, "f1", &o.data), Ok(()));
    }

    #[test]
    fn a_missing_document_does_not_open() {
        let s = session_answering(|_, _| Response::json(404, &json!({ "error": "NOT_FOUND", "message": "x" })));
        assert_eq!(open(&s, "nope"), Err(Error::NotFound));
    }
}
