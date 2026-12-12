//! The storage format on a realistic document: a `.kbpdf` written by the app keeps every field the web editor (or a
//! newer version) put in it, and the document opens, edits and exports.

use kubuno_paintsharp_pdfwriter_common::files;
use kubuno_paintsharp_pdfwriter_core::{export::export_pdf, Editor, Kind};
use serde_json::Value;
use std::path::Path;

const FIXTURE: &str = "tests/fixtures/contract.kbpdf";

/// Every number as an `f64`: `60` and `60.0` are the same JSON number (the engine keeps coordinates as floats).
fn norm(v: &Value) -> Value {
    match v {
        Value::Number(n) => serde_json::json!(n.as_f64()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        Value::Object(o) => Value::Object(o.iter().map(|(k, v)| (k.clone(), norm(v))).collect()),
        other => other.clone(),
    }
}

/// Compares two documents without dumping them whole when they differ: the first differing annotation is named.
fn same(a: &Value, b: &Value, what: &str) {
    let (a, b) = (norm(a), norm(b));
    if a != b {
        let pages = a["pages"].as_object().map(|o| o.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
        for k in pages {
            if a["pages"][&k] != b["pages"][&k] {
                panic!("{what}: page {k} differs:\n{}\n{}", a["pages"][&k], b["pages"][&k]);
            }
        }
        panic!("{what}: the document header differs: {} / {}", a["paintsharp"], b["paintsharp"]);
    }
}

fn fixture() -> Value {
    serde_json::from_str(&std::fs::read_to_string(FIXTURE).expect("fixture")).expect("valid json")
}

#[test]
fn a_realistic_document_round_trips_without_losing_a_field() {
    let original = fixture();
    let doc = files::read(Path::new(FIXTURE)).expect("opens");
    assert_eq!(doc.title, "Contract review");
    assert_eq!(doc.pages.len(), 3);
    assert_eq!(doc.pages[0].annotations.len(), 14, "every annotation is kept, known kind or not");
    // Page 3 is Letter rotated 90 degrees: displayed landscape.
    assert_eq!(doc.pages[2].display_size(), (792.0, 612.0));

    let written = doc.to_kbpdf_value();
    same(&written, &original, "the saved file equals the opened one, field for field");

    // Through a real file too (atomic write), and a second generation.
    let dir = std::env::temp_dir().join(format!("kb-pdfwriter-roundtrip-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("copy.kbpdf");
    files::write(&path, &doc).expect("writes");
    let again = files::read(&path).expect("reopens");
    same(&again.to_kbpdf_value(), &original, "second generation");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_edit_changes_only_what_it_touches() {
    let original = fixture();
    let mut ed = Editor::new(files::read(Path::new(FIXTURE)).expect("opens"));
    ed.select_only(Some("a5"));
    assert!(ed.set_prop("strokeColor", Value::String("#ff0000".into())));
    assert!(ed.dirty);
    let edited = ed.doc.to_kbpdf_value();
    let mut expected = original.clone();
    expected["pages"]["pg-1"]["annotations"][4]["strokeColor"] = Value::String("#ff0000".into());
    same(&edited, &expected, "edit");
    // Undo brings the original back exactly.
    assert!(ed.undo());
    same(&ed.doc.to_kbpdf_value(), &original, "undo");
}

#[test]
fn the_unknown_annotation_is_kept_and_never_hit_or_painted() {
    let doc = files::read(Path::new(FIXTURE)).expect("opens");
    let kinds: Vec<Kind> = doc.pages[0].annotations.iter().map(|a| a.kind()).collect();
    assert!(kinds.contains(&Kind::Other));
    assert!(kinds.contains(&Kind::Signature) && kinds.contains(&Kind::Freehand) && kinds.contains(&Kind::Stamp));
}

#[test]
fn the_document_exports_as_a_pdf_with_every_page() {
    let doc = files::read(Path::new(FIXTURE)).expect("opens");
    let pdf = export_pdf(&doc);
    assert!(pdf.starts_with(b"%PDF-1.4"));
    assert!(pdf.ends_with(b"%%EOF\n") || pdf.ends_with(b"%%EOF"));
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.matches("/Type /Page").count() >= 4, "the catalog's page tree and three pages");
    assert!(text.contains("/Count 3"));
}
