//! Opening and saving a PDF document of the account.
//!
//! The server keeps the page list in its database and the annotations in the document's `.kbpdf` file, so a
//! document is read with two calls (`GET /pdf-docs/:id`, `GET /pdf-docs/:id/pages`) and saved with a short script of
//! page routes (delete, add, reorder, then `PUT` every page), planned by
//! [`kubuno_paintsharp_pdfwriter_core::sync`].

use kubuno_paintsharp_desktop_shared::{routes, ApiResult, Error, Session};
use kubuno_paintsharp_pdfwriter_core::sync::{plan_pages, reorder_body};
use kubuno_paintsharp_pdfwriter_core::{Document, PdfDoc, PdfPage, PdfPageSave};
use serde_json::{json, Value};

use crate::library::{library, KIND};

/// A document of the server, with the page ids the server holds (in its order) so a save knows what changed.
#[derive(Debug, Clone, PartialEq)]
pub struct ServerDocument {
    pub id: String,
    pub document: Document,
    /// The ids of the pages on the server, in the server's order.
    pub loaded: Vec<String>,
}

/// Reads document `id` and all its pages.
pub fn open_document(session: &Session, id: &str) -> ApiResult<ServerDocument> {
    let lib = library(session);
    let doc: PdfDoc = lib.get(id)?;
    let v = lib.get_json(&routes::item(KIND, id, "/pages"))?;
    let rows = v.get("pages").and_then(Value::as_array).ok_or_else(|| Error::Malformed("no `pages` array".into()))?;
    let pages: Vec<PdfPage> = rows
        .iter()
        .filter_map(|r| match serde_json::from_value::<PdfPage>(r.clone()) {
            Ok(p) => Some(p),
            Err(e) => {
                tracing::warn!("[pdfwriter] a page row was skipped: {e}");
                None
            }
        })
        .collect();
    let document = Document::from_server(&doc, &pages);
    let loaded = document.pages.iter().map(|p| p.id.clone()).collect();
    Ok(ServerDocument { id: id.to_string(), document, loaded })
}

/// Writes the document back: the page list first, then every page's annotations, form data and rotation. On error
/// `server.loaded` still describes what the server holds, so saving again resumes where it stopped.
pub fn save_document(session: &Session, server: &mut ServerDocument) -> ApiResult<()> {
    let lib = library(session);
    let id = server.id.clone();
    let plan = plan_pages(&server.loaded, &server.document);

    for n in &plan.delete_numbers {
        lib.request("DELETE", &routes::item(KIND, &id, &format!("/pages/{n}")), None)?;
        // The page at that number is gone (the numbers go highest first, so the lower ones are still valid).
        let index = *n as usize - 1;
        if index < server.loaded.len() {
            server.loaded.remove(index);
        }
    }

    for new_id in &plan.new_ids {
        let Some(index) = server.document.page_index(new_id) else { continue };
        let (w, h) = {
            let p = &server.document.pages[index];
            (p.width, p.height)
        };
        let v = lib.request("POST", &routes::item(KIND, &id, "/pages/add"), Some(json!({ "width": w, "height": h, "after": server.loaded.len() })))?;
        let server_id = v.get("id").and_then(Value::as_str).ok_or_else(|| Error::Malformed("no `id` in the add-page answer".into()))?;
        server.document.pages[index].id = server_id.to_string();
        server.loaded.push(server_id.to_string());
    }

    let desired: Vec<String> = server.document.pages.iter().map(|p| p.id.clone()).collect();
    if let Some(order) = reorder_body(&server.loaded, &desired) {
        lib.request("POST", &routes::item(KIND, &id, "/pages/reorder"), Some(json!({ "order": order })))?;
        server.loaded = desired;
    }

    for (i, page) in server.document.pages.iter().enumerate() {
        let save = PdfPageSave {
            annotations: page.annotations.iter().map(|a| a.to_value()).chain(page.stray.iter().cloned()).collect(),
            form_data: Some(page.form_data.clone()),
            rotation: Some(page.rotation),
        };
        let body = serde_json::to_value(&save).map_err(|e| Error::Malformed(e.to_string()))?;
        lib.request("PUT", &routes::pdf_page(&id, i as u32 + 1), Some(body))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_desktop_shared::{Response, Wire};
    use kubuno_paintsharp_pdfwriter_core::Annotation;
    use std::sync::{Arc, Mutex};

    /// A page of the simulated server.
    #[derive(Debug, Clone)]
    struct Row {
        id: String,
        rotation: i64,
        annotations: Vec<Value>,
    }

    /// A tiny in-memory Paintsharp server: the page routes of `server/src/handlers/pdf.rs`.
    #[derive(Default)]
    struct Fake {
        rows: Mutex<Vec<Row>>,
        calls: Mutex<Vec<String>>,
        next: Mutex<u32>,
    }

    impl Fake {
        fn with_pages(ids: &[&str]) -> Arc<Fake> {
            let f = Fake::default();
            *f.rows.lock().expect("lock") = ids.iter().map(|i| Row { id: i.to_string(), rotation: 0, annotations: vec![] }).collect();
            Arc::new(f)
        }
        fn ids(&self) -> Vec<String> {
            self.rows.lock().expect("lock").iter().map(|r| r.id.clone()).collect()
        }
    }

    impl Wire for Fake {
        fn send(&self, method: &str, path: &str, body: Option<&Value>) -> ApiResult<Response> {
            self.calls.lock().expect("lock").push(format!("{method} {path}"));
            let tail = path.strip_prefix("/api/v1/paintsharp/pdf-docs/d").unwrap_or("");
            let mut rows = self.rows.lock().expect("lock");
            let page_json = |i: usize, r: &Row| json!({ "id": r.id, "document_id": "d", "page_number": i + 1, "width": 595.0, "height": 842.0, "rotation": r.rotation, "source_index": null, "annotations": r.annotations, "form_data": {} });
            let ok = |v: Value| Ok(Response::json(200, &v));
            match (method, tail) {
                ("GET", "") => ok(json!({ "id": "d", "owner_id": "u", "title": "Doc", "page_count": rows.len(), "is_starred": false, "updated_at": "", "created_at": "", "settings": {}, "is_trashed": false, "pages": [] })),
                ("GET", "/pages") => ok(json!({ "pages": rows.iter().enumerate().map(|(i, r)| page_json(i, r)).collect::<Vec<_>>() })),
                ("POST", "/pages/add") => {
                    let mut n = self.next.lock().expect("lock");
                    *n += 1;
                    let id = format!("srv{n}");
                    rows.push(Row { id: id.clone(), rotation: 0, annotations: vec![] });
                    ok(json!({ "id": id, "page_number": rows.len() }))
                }
                ("POST", "/pages/reorder") => {
                    let order: Vec<usize> = body.and_then(|b| b["order"].as_array()).map(|a| a.iter().filter_map(|v| v.as_u64().map(|n| n as usize)).collect()).unwrap_or_default();
                    let old = rows.clone();
                    *rows = order.iter().map(|n| old[n - 1].clone()).collect();
                    ok(json!({ "ok": true }))
                }
                (m, t) if t.starts_with("/pages/") => {
                    let n: usize = t["/pages/".len()..].parse().unwrap_or(0);
                    if n == 0 || n > rows.len() {
                        return Ok(Response::json(404, &json!({ "error": "NOT_FOUND", "message": "page" })));
                    }
                    match m {
                        "DELETE" => {
                            if rows.len() <= 1 {
                                return Ok(Response::json(400, &json!({ "error": "VALIDATION", "message": "last page" })));
                            }
                            rows.remove(n - 1);
                        }
                        "PUT" => {
                            let b = body.cloned().unwrap_or(Value::Null);
                            rows[n - 1].annotations = b["annotations"].as_array().cloned().unwrap_or_default();
                            if let Some(r) = b["rotation"].as_i64() {
                                rows[n - 1].rotation = r;
                            }
                        }
                        _ => return Ok(Response::json(405, &json!({ "error": "METHOD", "message": m }))),
                    }
                    ok(json!({ "ok": true }))
                }
                _ => Ok(Response::json(404, &json!({ "error": "NOT_FOUND", "message": path }))),
            }
        }
    }

    fn session(f: &Arc<Fake>) -> Session {
        Session::with_wire(f.clone())
    }

    #[test]
    fn a_document_opens_with_its_pages_in_order() {
        let f = Fake::with_pages(&["a", "b", "c"]);
        let s = open_document(&session(&f), "d").expect("opens");
        assert_eq!(s.loaded, vec!["a", "b", "c"]);
        assert_eq!(s.document.title, "Doc");
        assert_eq!(s.document.pages.len(), 3);
    }

    #[test]
    fn a_save_replays_deletions_additions_order_and_content() {
        let f = Fake::with_pages(&["a", "b", "c", "d"]);
        let sess = session(&f);
        let mut s = open_document(&sess, "d").expect("opens");
        // Delete b and d, add a new page, put c first, rotate a, annotate the new page.
        s.document.pages.retain(|p| p.id != "b" && p.id != "d");
        s.document.pages.push(kubuno_paintsharp_pdfwriter_core::Page::blank("local-new", 300.0, 400.0));
        s.document.pages.swap(0, 1);
        let last = s.document.pages.len() - 1;
        s.document.pages[last].annotations.push(Annotation::new_shape("r", "rect", 3, 1.0, 2.0, 3.0, 4.0, "#000000", ""));
        s.document.pages[1].rotation = 90;
        save_document(&sess, &mut s).expect("saves");

        assert_eq!(f.ids(), vec!["c", "a", "srv1"], "the server holds the document's order, the new page under the server's id");
        assert_eq!(s.document.pages[2].id, "srv1", "the local id is replaced");
        assert_eq!(s.loaded, vec!["c", "a", "srv1"]);
        let rows = f.rows.lock().expect("lock").clone();
        assert_eq!(rows[1].rotation, 90);
        assert_eq!(rows[2].annotations[0]["type"], json!("rect"));
        let calls = f.calls.lock().expect("lock").clone();
        let deletes: Vec<&String> = calls.iter().filter(|c| c.starts_with("DELETE")).collect();
        assert!(deletes[0].ends_with("/pages/4") && deletes[1].ends_with("/pages/2"), "highest number first: {deletes:?}");
        // Saving again with no change sends no structural call.
        f.calls.lock().expect("lock").clear();
        save_document(&sess, &mut s).expect("saves again");
        assert!(f.calls.lock().expect("lock").iter().all(|c| c.starts_with("PUT")));
    }

    #[test]
    fn a_failed_call_is_an_error_and_keeps_the_loaded_list_coherent() {
        let f = Fake::with_pages(&["a", "b"]);
        let sess = session(&f);
        let mut s = open_document(&sess, "d").expect("opens");
        // The server loses page "b" behind our back: the delete of number 2 then fails with 404.
        f.rows.lock().expect("lock").truncate(1);
        s.document.pages.retain(|p| p.id != "b");
        assert!(save_document(&sess, &mut s).is_err());
        assert_eq!(s.loaded, vec!["a", "b"], "nothing was assumed deleted");
    }
}
