//! The URLs of the Paintsharp server, built and parsed by pure functions.
//!
//! The core nests the module router under `/api/v1`, strips `/api/v1`, then the module proxy strips
//! `/paintsharp`: a route written `/layer-docs/:id` in `paintsharp/server/src/router/mod.rs` is reached at
//! `/api/v1/paintsharp/layer-docs/<id>`. Ids are escaped into their path segment.

use crate::kind::Kind;
use crate::wire::{urldecode, urlencode};

/// Client-visible prefix of every Paintsharp route.
pub const PREFIX: &str = "/api/v1/paintsharp";

/// The page size of a document list: the server caps `limit` at 200.
pub const LIST_LIMIT: u32 = 200;

/// The collection segments that are actions, not ids (`/scenes/open-by-file`, `/pdf-docs/import`,
/// `/vectors/trace`).
const RESERVED: [&str; 3] = ["open-by-file", "import", "trace"];

/// `/api/v1/paintsharp/<collection><suffix>` (`suffix` starts with `/` or `?`, or is empty).
pub fn collection(kind: Kind, suffix: &str) -> String {
    format!("{PREFIX}/{}{suffix}", kind.collection())
}

/// `GET`: the live (not trashed) documents, latest first.
pub fn list(kind: Kind) -> String {
    collection(kind, &format!("?limit={LIST_LIMIT}"))
}

/// `GET`: the trashed documents.
pub fn list_trashed(kind: Kind) -> String {
    collection(kind, &format!("?trashed=true&limit={LIST_LIMIT}"))
}

/// `/api/v1/paintsharp/<collection>/<id><suffix>`, the id escaped.
pub fn item(kind: Kind, id: &str, suffix: &str) -> String {
    format!("{PREFIX}/{}/{}{suffix}", kind.collection(), urlencode(id))
}

/// `POST`: the document of a Drive file (`{ "file_id" }` -> `{ "id" }`).
pub fn open_by_file(kind: Kind) -> String {
    collection(kind, "/open-by-file")
}

/// `POST`: moves a document to the trash.
pub fn trash(kind: Kind, id: &str) -> String {
    item(kind, id, "/trash")
}

/// `POST`: takes a document out of the trash.
pub fn restore(kind: Kind, id: &str) -> String {
    item(kind, id, "/restore")
}

/// `DELETE`: deletes a trashed document for good (the server answers 404 for a live one).
pub fn delete(kind: Kind, id: &str) -> String {
    item(kind, id, "/delete")
}

/// `POST`: a copy of the document (`{ "id" }`).
pub fn duplicate(kind: Kind, id: &str) -> String {
    item(kind, id, "/duplicate")
}

/// `PUT /layer-docs/:id/structure`.
pub fn layer_structure(id: &str) -> String {
    item(Kind::Layer, id, "/structure")
}

/// `PUT /vectors/:id/pages/:pid/data`.
pub fn apex_page_data(project_id: &str, page_id: &str) -> String {
    item(Kind::Apex, project_id, &format!("/pages/{}/data", urlencode(page_id)))
}

/// `GET /vectors/:id/pages/:pid`.
pub fn apex_page(project_id: &str, page_id: &str) -> String {
    item(Kind::Apex, project_id, &format!("/pages/{}", urlencode(page_id)))
}

/// `PATCH /scenes/:id`: a scene is saved by patching its row (`scene_json`).
pub fn vertex_scene(id: &str) -> String {
    item(Kind::Vertex, id, "")
}

/// `PUT /animations/:id/data`.
pub fn keyframe_data(id: &str) -> String {
    item(Kind::Keyframe, id, "/data")
}

/// `PUT /video-projects/:id/timeline`.
pub fn motion_timeline(id: &str) -> String {
    item(Kind::Motion, id, "/timeline")
}

/// `GET` / `PUT /pdf-docs/:id/pages/:n` (`n` is the 1-based page number).
pub fn pdf_page(id: &str, page_number: u32) -> String {
    item(Kind::PdfWriter, id, &format!("/pages/{page_number}"))
}

/// `PUT /fonts/:id/data`.
pub fn font_data(id: &str) -> String {
    item(Kind::FontEditor, id, "/data")
}

/// A Paintsharp URL taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub kind: Kind,
    /// The document id, unescaped; `None` for the collection itself and for its actions (`open-by-file`…).
    pub id: Option<String>,
    /// What follows the id (or the collection) - `"/trash"`, `"/pages/3"`, `"/open-by-file"` - without the query.
    pub suffix: String,
    /// The query string, without the `?`.
    pub query: Option<String>,
}

/// The inverse of the builders above; `None` for anything that is not a Paintsharp document URL.
pub fn parse(path: &str) -> Option<Parsed> {
    let (path, query) = match path.split_once('?') {
        Some((p, q)) => (p, Some(q.to_string())),
        None => (path, None),
    };
    let rest = path.strip_prefix(PREFIX)?.strip_prefix('/')?;
    let (collection, after) = match rest.split_once('/') {
        Some((c, a)) => (c, Some(a)),
        None => (rest, None),
    };
    let kind = Kind::from_collection(collection)?;
    let Some(after) = after else {
        return Some(Parsed { kind, id: None, suffix: String::new(), query });
    };
    let (segment, tail) = match after.split_once('/') {
        Some((s, t)) => (s, format!("/{t}")),
        None => (after, String::new()),
    };
    if segment.is_empty() {
        return None;
    }
    if RESERVED.contains(&segment) {
        return Some(Parsed { kind, id: None, suffix: format!("/{segment}{tail}"), query });
    }
    Some(Parsed { kind, id: Some(urldecode(segment)?), suffix: tail, query })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_collections_are_reached_under_the_module_prefix() {
        assert_eq!(list(Kind::Layer), "/api/v1/paintsharp/layer-docs?limit=200");
        assert_eq!(collection(Kind::Apex, ""), "/api/v1/paintsharp/vectors");
        assert_eq!(list_trashed(Kind::Motion), "/api/v1/paintsharp/video-projects?trashed=true&limit=200");
        assert_eq!(open_by_file(Kind::PdfWriter), "/api/v1/paintsharp/pdf-docs/open-by-file");
    }

    #[test]
    fn the_item_routes_match_the_server_router() {
        assert_eq!(item(Kind::Vertex, "s1", ""), "/api/v1/paintsharp/scenes/s1");
        assert_eq!(trash(Kind::Keyframe, "a1"), "/api/v1/paintsharp/animations/a1/trash");
        assert_eq!(restore(Kind::FontEditor, "f1"), "/api/v1/paintsharp/fonts/f1/restore");
        assert_eq!(delete(Kind::Layer, "d1"), "/api/v1/paintsharp/layer-docs/d1/delete");
        assert_eq!(duplicate(Kind::PdfWriter, "p1"), "/api/v1/paintsharp/pdf-docs/p1/duplicate");
    }

    #[test]
    fn each_kind_saves_where_the_server_router_says() {
        assert_eq!(layer_structure("d"), "/api/v1/paintsharp/layer-docs/d/structure");
        assert_eq!(apex_page_data("p", "g"), "/api/v1/paintsharp/vectors/p/pages/g/data");
        assert_eq!(vertex_scene("s"), "/api/v1/paintsharp/scenes/s");
        assert_eq!(keyframe_data("a"), "/api/v1/paintsharp/animations/a/data");
        assert_eq!(motion_timeline("m"), "/api/v1/paintsharp/video-projects/m/timeline");
        assert_eq!(pdf_page("p", 3), "/api/v1/paintsharp/pdf-docs/p/pages/3");
        assert_eq!(font_data("f"), "/api/v1/paintsharp/fonts/f/data");
    }

    #[test]
    fn an_id_is_escaped_into_its_segment() {
        assert_eq!(item(Kind::Layer, "a/b?c", "/trash"), "/api/v1/paintsharp/layer-docs/a%2Fb%3Fc/trash");
    }

    #[test]
    fn every_built_url_parses_back() {
        for kind in Kind::ALL {
            let p = parse(&item(kind, "id 1/2", "/trash")).expect("item");
            assert_eq!((p.kind, p.id.as_deref(), p.suffix.as_str()), (kind, Some("id 1/2"), "/trash"));
            let p = parse(&list(kind)).expect("list");
            assert_eq!((p.kind, p.id, p.suffix, p.query.as_deref()), (kind, None, String::new(), Some("limit=200")));
            let p = parse(&open_by_file(kind)).expect("action");
            assert_eq!((p.id, p.suffix.as_str()), (None, "/open-by-file"));
        }
        let p = parse(&apex_page_data("p", "g")).expect("page");
        assert_eq!((p.id.as_deref(), p.suffix.as_str()), (Some("p"), "/pages/g/data"));
    }

    #[test]
    fn foreign_urls_do_not_parse() {
        assert_eq!(parse("/api/v1/office/documents/1"), None);
        assert_eq!(parse("/api/v1/paintsharp/settings"), None);
        assert_eq!(parse("/api/v1/paintsharp/layer-docs//trash"), None);
        assert_eq!(parse("/api/v1/paintsharp/layer-docs/%zz"), None);
        assert_eq!(parse("/api/v1/paintsharp"), None);
    }
}
