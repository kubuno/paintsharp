//! Loading and saving the document the editor shows: a page of a vector project of the server (through the
//! shared session) or a local `.kbvec` file (`--file <path>`). Both go through `kubuno_paintsharp_apex_core::Doc`,
//! which keeps every field the engine does not model, so a save never drops what the web editor wrote.

use std::path::{Path, PathBuf};

use kubuno_paintsharp_apex_core::doc::{ApexFile, Doc};
use kubuno_paintsharp_apex_core::{ApexPage, ApexPageData};
use kubuno_paintsharp_desktop_shared::docs::ApexPageSaveRequest;
use kubuno_paintsharp_desktop_shared::routes;

use crate::library::{self, Session};

/// Where a document lives, and so where Ctrl+S writes it.
#[derive(Debug, Clone, PartialEq)]
pub enum Origin {
    /// A page of a project of the server.
    Server { project_id: String, page_id: String },
    /// A local file.
    File { path: PathBuf },
    /// A document nobody saved yet.
    Unsaved,
}

/// A document opened in the editor.
#[derive(Debug)]
pub struct Loaded {
    pub title: String,
    pub origin: Origin,
    pub doc: Doc,
    /// The file as it was read, so a save keeps the other pages and unknown fields (local files only).
    pub file: Option<ApexFile>,
}

/// The extension of Apex files.
pub const EXTENSION: &str = "kbvec";

fn title_of_path(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

/// A new, empty document (one white artboard).
pub fn blank(title: &str) -> Loaded {
    Loaded { title: title.to_string(), origin: Origin::Unsaved, doc: Doc::blank("artboard-1"), file: None }
}

/// Reads the local file at `path`.
pub fn load_file(path: &Path) -> Result<Loaded, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let (file, doc) = ApexFile::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(Loaded { title: title_of_path(path), origin: Origin::File { path: path.to_path_buf() }, doc, file: Some(file) })
}

/// Writes `doc` to `path` (a temporary file first, then a rename, so a crash never leaves half a file) and
/// returns the file as written, for the next save.
pub fn save_file(path: &Path, doc: &Doc, previous: Option<&ApexFile>) -> Result<ApexFile, String> {
    let file = match previous {
        Some(f) => f.clone(),
        None => ApexFile::blank("page-1", doc),
    };
    let text = file.render(doc);
    let tmp = path.with_extension(format!("{EXTENSION}.tmp"));
    std::fs::write(&tmp, text.as_bytes()).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })?;
    Ok(file)
}

/// Reads the first page of project `id` from the server.
pub fn load_server(session: &Session, id: &str) -> Result<Loaded, String> {
    let lib = library::library(session);
    let project = lib.get(id).map_err(|e| e.to_string())?;
    let page = project.first_page().ok_or_else(|| "the project has no page".to_string())?;
    let raw = lib.get_json(&routes::apex_page(id, &page.id)).map_err(|e| e.to_string())?;
    let page: ApexPage = serde_json::from_value(raw).map_err(|e| e.to_string())?;
    let doc = Doc::from_page_data(&page.data)?;
    Ok(Loaded { title: project.summary.title.clone(), origin: Origin::Server { project_id: id.to_string(), page_id: page.summary.id }, doc, file: None })
}

/// Saves the page of a server project.
pub fn save_server(session: &Session, project_id: &str, page_id: &str, doc: &Doc) -> Result<(), String> {
    let data: ApexPageData = doc.to_page_data();
    library::library(session).save(project_id, &ApexPageSaveRequest { page_id: page_id.to_string(), data }).map_err(|e| e.to_string())
}

/// Saves `loaded` where it came from. [`Origin::Unsaved`] needs a destination: use [`save_file`].
pub fn save(session: Option<&Session>, loaded: &mut Loaded) -> Result<(), String> {
    match loaded.origin.clone() {
        Origin::File { path } => {
            loaded.file = Some(save_file(&path, &loaded.doc, loaded.file.as_ref())?);
            Ok(())
        }
        Origin::Server { project_id, page_id } => {
            let s = session.ok_or_else(|| "not signed in".to_string())?;
            save_server(s, &project_id, &page_id, &loaded.doc)
        }
        Origin::Unsaved => Err("no destination".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("apex-doc-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join(name)
    }

    /// A page as the web editor writes it, with fields this engine does not model.
    fn web_file() -> Value {
        json!({
            "version": 1,
            "futureTopLevel": { "a": [1, 2, 3] },
            "pages": {
                "pg1": {
                    "artboards": [{ "id": "ab1", "name": "Home", "x": 80, "y": 80, "width": 1920, "height": 1080, "background": "white", "bleed": 3 }],
                    "elements": [
                        { "id": "e1", "type": "rect", "name": "Card", "x": 100, "y": 100, "w": 200, "h": 120, "rotation": 15, "visible": true, "locked": false,
                          "opacity": 100, "zIndex": 0, "fill": { "type": "solid", "color": "#4a90d9", "opacity": 100 },
                          "stroke": { "color": "#1a1a1a", "opacity": 100, "width": 2, "dashArray": [] }, "cornerRadius": 12, "webOnly": { "k": 1.5 } },
                        { "id": "e2", "type": "path", "name": "Curve", "x": 0, "y": 0, "w": 50, "h": 50, "rotation": 0, "visible": true, "locked": false,
                          "opacity": 80, "zIndex": 1, "fill": { "type": "none" }, "stroke": null, "closed": false,
                          "points": [{ "x": 0, "y": 0, "hOut": [10, 0] }, { "x": 50, "y": 50, "hIn": [-10, 0], "extraPt": true }] }
                    ],
                    "guides": [{ "id": "g1", "axis": "x", "pos": 400 }],
                    "view": { "zoom": 0.5 }
                },
                "pg2": { "artboards": [], "elements": [], "guides": [] }
            }
        })
    }

    #[test]
    fn a_web_file_round_trips_through_open_edit_save_without_losing_anything() {
        let path = temp("web.kbvec");
        let original = web_file();
        std::fs::write(&path, serde_json::to_string_pretty(&original).expect("json")).expect("write");
        let mut loaded = load_file(&path).expect("load");
        assert_eq!(loaded.title, "web");
        // Saving untouched keeps every field, the unknown ones included, and the other page.
        save(None, &mut loaded).expect("save");
        let back: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        assert_eq!(back, original);
        // An edit changes only what it touches.
        loaded.doc.element_mut("e1").map(|e| e.x = 150.0).expect("e1");
        save(None, &mut loaded).expect("save");
        let edited: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("json");
        assert_eq!(edited["pages"]["pg1"]["elements"][0]["x"], json!(150));
        assert_eq!(edited["pages"]["pg1"]["elements"][0]["webOnly"], json!({ "k": 1.5 }));
        assert_eq!(edited["pages"]["pg1"]["elements"][1], original["pages"]["pg1"]["elements"][1]);
        assert_eq!(edited["futureTopLevel"], original["futureTopLevel"]);
        assert_eq!(edited["pages"]["pg2"], original["pages"]["pg2"]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_new_document_saves_as_a_kbvec_the_loader_reads_back() {
        let path = temp("new.kbvec");
        let loaded = blank("Untitled");
        let file = save_file(&path, &loaded.doc, None).expect("save");
        let again = load_file(&path).expect("load");
        assert_eq!(again.doc, loaded.doc);
        assert_eq!(file.render(&again.doc), std::fs::read_to_string(&path).expect("read"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn an_unreadable_file_is_an_error_not_a_panic() {
        let path = temp("broken.kbvec");
        std::fs::write(&path, "{ not json").expect("write");
        assert!(load_file(&path).is_err());
        assert!(load_file(&temp("missing.kbvec")).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn unsaved_documents_have_no_destination() {
        let mut l = blank("x");
        assert!(save(None, &mut l).is_err());
    }
}
