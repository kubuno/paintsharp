//! The session of an account and the document libraries it opens.

use std::marker::PhantomData;
use std::sync::Arc;

use serde_json::{json, Value};

use crate::docs::{DocKind, DocRow};
use crate::kind::Kind;
use crate::routes;
use crate::wire::{ApiResult, Error, SyncWire, Wire};

/// What a create answers (`{ "id", "title" }`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub id: String,
    pub title: String,
}

/// An account's connection to the Paintsharp server: cheap to clone, shared by the threads of a window.
#[derive(Clone)]
pub struct Session {
    wire: Arc<dyn Wire>,
}

impl Session {
    /// A session over any wire (tests, other transports).
    pub fn with_wire(wire: Arc<dyn Wire>) -> Self {
        Self { wire }
    }

    /// A session as `account`, the access token borrowed from the Kubuno shell's token broker.
    pub fn for_account(account: kubuno_desktop_sync::AccountRef) -> Self {
        Self::with_wire(Arc::new(SyncWire::new(account)))
    }

    /// A session as the account the Kubuno shell shows, or [`Error::NotSignedIn`] when it has none (or when the
    /// broker is not installed: the app was started without the shell).
    pub fn for_current_account() -> ApiResult<Self> {
        match kubuno_desktop_sync::current_account() {
            Ok(Some(account)) => Ok(Self::for_account(account)),
            Ok(None) => Err(Error::NotSignedIn),
            Err(e) => {
                tracing::warn!("[paintsharp] no current account: {e}");
                Err(Error::NotSignedIn)
            }
        }
    }

    /// The documents of kind `K`.
    pub fn library<K: DocKind>(&self) -> Library<K> {
        Library { wire: self.wire.clone(), kind: PhantomData }
    }
}

/// The documents of one kind: what the start page lists and what the editor opens and saves.
pub struct Library<K: DocKind> {
    wire: Arc<dyn Wire>,
    kind: PhantomData<fn() -> K>,
}

impl<K: DocKind> Clone for Library<K> {
    fn clone(&self) -> Self {
        Self { wire: self.wire.clone(), kind: PhantomData }
    }
}

impl<K: DocKind> Library<K> {
    /// The kind of document this library holds.
    pub fn kind(&self) -> Kind {
        K::KIND
    }

    fn call(&self, method: &str, path: &str, body: Option<Value>) -> ApiResult<Value> {
        let r = self.wire.send(method, path, body.as_ref())?;
        if r.ok() {
            r.parse()
        } else {
            Err(Error::from_response(r.status, &r.body))
        }
    }

    /// `GET /<collection>?limit=200`: the live documents, latest first. A row that does not parse is skipped
    /// (and logged), so one odd row never hides the others.
    pub fn list(&self) -> ApiResult<Vec<K::Summary>> {
        self.rows_at(&routes::list(K::KIND))
    }

    /// `GET /<collection>?trashed=true`: the documents in the trash.
    pub fn list_trashed(&self) -> ApiResult<Vec<K::Summary>> {
        self.rows_at(&routes::list_trashed(K::KIND))
    }

    fn rows_at(&self, path: &str) -> ApiResult<Vec<K::Summary>> {
        let v = self.call("GET", path, None)?;
        let items = v.get(K::KIND.list_key()).and_then(Value::as_array).ok_or_else(|| Error::Malformed(format!("no `{}` array", K::KIND.list_key())))?;
        Ok(items
            .iter()
            .filter_map(|item| match serde_json::from_value::<K::Summary>(item.clone()) {
                Ok(s) => Some(s),
                Err(e) => {
                    tracing::warn!("[paintsharp] a {} row was skipped: {e}", K::KIND.id());
                    None
                }
            })
            .collect())
    }

    /// The list as display rows.
    pub fn rows(&self) -> ApiResult<Vec<DocRow>> {
        Ok(self.list()?.iter().map(K::row).collect())
    }

    /// `POST /<collection>`.
    pub fn create(&self, new: &K::New) -> ApiResult<Created> {
        let body = serde_json::to_value(new).map_err(|e| Error::Malformed(e.to_string()))?;
        let v = self.call("POST", &routes::collection(K::KIND, ""), Some(body))?;
        let id = v.get("id").and_then(Value::as_str).ok_or_else(|| Error::Malformed("no `id` in the create answer".into()))?;
        Ok(Created { id: id.to_string(), title: v.get("title").and_then(Value::as_str).unwrap_or_default().to_string() })
    }

    /// Creates a document that only has a title (the server fills in the rest).
    pub fn create_titled(&self, title: &str) -> ApiResult<Created> {
        self.create(&K::new_titled(title))
    }

    /// `GET /<collection>/:id`: the document with its content.
    pub fn get(&self, id: &str) -> ApiResult<K::Document> {
        let v = self.call("GET", &routes::item(K::KIND, id, ""), None)?;
        serde_json::from_value(v).map_err(|e| Error::Malformed(format!("the {} document is unreadable: {e}", K::KIND.id())))
    }

    /// `GET <path>` for a sub-resource of the collection that has no typed accessor (an Apex page, say).
    pub fn get_json(&self, path: &str) -> ApiResult<Value> {
        self.call("GET", path, None)
    }

    /// Sends `method` `path` with an optional JSON body, for a route of the collection that has no typed accessor
    /// (PdfWriter's page routes: add, delete, reorder).
    pub fn request(&self, method: &str, path: &str, body: Option<Value>) -> ApiResult<Value> {
        self.call(method, path, body)
    }

    /// `PATCH /<collection>/:id { title }`. The server renames the Drive file with it.
    pub fn rename(&self, id: &str, title: &str) -> ApiResult<()> {
        self.call("PATCH", &routes::item(K::KIND, id, ""), Some(json!({ "title": title }))).map(drop)
    }

    /// `PATCH /<collection>/:id` with `body` (the fields of the row to change: the size of a cropped image...).
    pub fn patch(&self, id: &str, body: Value) -> ApiResult<()> {
        self.call("PATCH", &routes::item(K::KIND, id, ""), Some(body)).map(drop)
    }

    /// `POST /<collection>/:id/trash`: the reversible delete.
    pub fn trash(&self, id: &str) -> ApiResult<()> {
        self.call("POST", &routes::trash(K::KIND, id), None).map(drop)
    }

    /// `POST /<collection>/:id/restore`.
    pub fn restore(&self, id: &str) -> ApiResult<()> {
        self.call("POST", &routes::restore(K::KIND, id), None).map(drop)
    }

    /// `DELETE /<collection>/:id/delete`: for good; the server only deletes a trashed document.
    pub fn delete(&self, id: &str) -> ApiResult<()> {
        self.call("DELETE", &routes::delete(K::KIND, id), None).map(drop)
    }

    /// `POST /<collection>/:id/duplicate` -> the copy's id.
    pub fn duplicate(&self, id: &str) -> ApiResult<String> {
        let v = self.call("POST", &routes::duplicate(K::KIND, id), None)?;
        v.get("id").and_then(Value::as_str).map(str::to_string).ok_or_else(|| Error::Malformed("no `id` in the duplicate answer".into()))
    }

    /// `POST /<collection>/open-by-file { file_id }` -> the id of the document of a Drive file.
    pub fn open_by_file(&self, file_id: &str) -> ApiResult<String> {
        let v = self.call("POST", &routes::open_by_file(K::KIND), Some(json!({ "file_id": file_id })))?;
        v.get("id").and_then(Value::as_str).map(str::to_string).ok_or_else(|| Error::Malformed("no `id` in the open answer".into()))
    }

    /// Saves `save` into document `id` (the route and the unit saved depend on the kind: [`DocKind::save_request`]).
    pub fn save(&self, id: &str, save: &K::Save) -> ApiResult<()> {
        let r = K::save_request(id, save)?;
        self.call(r.method, &r.path, Some(r.body)).map(drop)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::docs::{ApexProjects, FontProjects, LayerDocs, MotionProjects};
    use crate::wire::Response;
    use std::sync::Mutex;

    pub type Answer = Box<dyn Fn(&str, &str) -> Response + Send + Sync>;
    pub type Seen = Arc<Mutex<Vec<(String, String, Option<Value>)>>>;

    /// A wire that records the requests and answers each from `answer(method, path)`.
    pub struct Fake {
        pub seen: Seen,
        pub answer: Answer,
    }

    impl Wire for Fake {
        fn send(&self, method: &str, path: &str, body: Option<&Value>) -> ApiResult<Response> {
            self.seen.lock().unwrap_or_else(|p| p.into_inner()).push((method.to_string(), path.to_string(), body.cloned()));
            Ok((self.answer)(method, path))
        }
    }

    fn session(answer: impl Fn(&str, &str) -> Response + Send + Sync + 'static) -> (Session, Seen) {
        let seen: Seen = Arc::default();
        (Session::with_wire(Arc::new(Fake { seen: seen.clone(), answer: Box::new(answer) })), seen)
    }

    fn requests(seen: &Seen) -> Vec<(String, String, Option<Value>)> {
        seen.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    #[test]
    fn the_list_reads_the_key_of_its_kind_and_skips_odd_rows() {
        let (s, seen) = session(|_, _| {
            Response::json(200, &json!({ "projects": [
                { "id": "p1", "title": "Logo", "updated_at": "2026-12-01T10:00:00Z" },
                { "title": "no id" },
                { "id": "p2", "title": "Icon", "updated_at": "2026-12-02T10:00:00Z" } ] }))
        });
        let rows = s.library::<ApexProjects>().rows().expect("rows");
        assert_eq!(rows.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["Logo", "Icon"]);
        assert_eq!(requests(&seen)[0].1, "/api/v1/paintsharp/vectors?limit=200");
    }

    #[test]
    fn a_list_without_its_key_is_malformed() {
        let (s, _) = session(|_, _| Response::json(200, &json!({ "documents": [] })));
        assert!(matches!(s.library::<ApexProjects>().list(), Err(Error::Malformed(_))));
        assert_eq!(s.library::<LayerDocs>().list().map(|l| l.len()), Ok(0));
    }

    #[test]
    fn create_sends_the_title_and_reads_the_id() {
        let (s, seen) = session(|_, _| Response::json(200, &json!({ "id": "f1", "title": "Sans" })));
        let c = s.library::<FontProjects>().create_titled("Sans").expect("create");
        assert_eq!(c, Created { id: "f1".into(), title: "Sans".into() });
        let r = &requests(&seen)[0];
        assert_eq!((r.0.as_str(), r.1.as_str(), r.2.clone()), ("POST", "/api/v1/paintsharp/fonts", Some(json!({ "title": "Sans" }))));
    }

    #[test]
    fn a_create_without_an_id_is_malformed() {
        let (s, _) = session(|_, _| Response::json(200, &json!({ "ok": true })));
        assert!(matches!(s.library::<MotionProjects>().create_titled("A"), Err(Error::Malformed(_))));
    }

    #[test]
    fn rename_trash_delete_and_duplicate_use_the_servers_routes() {
        let (s, seen) = session(|_, path| if path.ends_with("/duplicate") { Response::json(200, &json!({ "id": "copy" })) } else { Response::json(200, &json!({ "ok": true })) });
        let lib = s.library::<LayerDocs>();
        lib.rename("d/1", "New name").expect("rename");
        lib.trash("d1").expect("trash");
        lib.restore("d1").expect("restore");
        lib.delete("d1").expect("delete");
        assert_eq!(lib.duplicate("d1").as_deref(), Ok("copy"));
        let r = requests(&seen);
        assert_eq!((r[0].0.as_str(), r[0].1.as_str(), r[0].2.clone()), ("PATCH", "/api/v1/paintsharp/layer-docs/d%2F1", Some(json!({ "title": "New name" }))));
        assert_eq!((r[1].0.as_str(), r[1].1.as_str(), r[1].2.clone()), ("POST", "/api/v1/paintsharp/layer-docs/d1/trash", None));
        assert_eq!((r[2].0.as_str(), r[2].1.as_str()), ("POST", "/api/v1/paintsharp/layer-docs/d1/restore"));
        assert_eq!((r[3].0.as_str(), r[3].1.as_str()), ("DELETE", "/api/v1/paintsharp/layer-docs/d1/delete"));
        assert_eq!(r[4].1, "/api/v1/paintsharp/layer-docs/d1/duplicate");
    }

    #[test]
    fn get_parses_the_typed_document() {
        let (s, _) = session(|_, _| {
            Response::json(200, &json!({ "id": "d", "title": "Poster", "width": 10, "height": 20, "bit_depth": 8, "dpi": 72,
                "layers_structure": [ { "id": "l", "type": "raster", "name": "Fond" } ], "view_settings": {} }))
        });
        let d = s.library::<LayerDocs>().get("d").expect("get");
        assert_eq!((d.summary.title.as_str(), d.layer_total()), ("Poster", 1));
        let (s, _) = session(|_, _| Response::json(200, &json!([1, 2])));
        assert!(matches!(s.library::<LayerDocs>().get("d"), Err(Error::Malformed(_))));
    }

    #[test]
    fn the_server_errors_come_back_typed() {
        let (s, _) = session(|_, _| Response::json(404, &json!({ "error": "NOT_FOUND", "message": "x" })));
        assert_eq!(s.library::<LayerDocs>().get("d").map(drop), Err(Error::NotFound));
        assert_eq!(s.library::<LayerDocs>().delete("d"), Err(Error::NotFound));
        let (s, _) = session(|_, _| Response { status: 413, body: Vec::new() });
        assert_eq!(s.library::<LayerDocs>().trash("d"), Err(Error::TooLarge));
    }

    #[test]
    fn save_goes_where_the_kind_says() {
        use kubuno_paintsharp_layer_core::LayerStructureSave;
        let (s, seen) = session(|_, _| Response::json(200, &json!({ "ok": true })));
        s.library::<LayerDocs>().save("d", &LayerStructureSave { layers_structure: vec![], layer_count: Some(0) }).expect("save");
        let r = &requests(&seen)[0];
        assert_eq!((r.0.as_str(), r.1.as_str()), ("PUT", "/api/v1/paintsharp/layer-docs/d/structure"));
    }
}
