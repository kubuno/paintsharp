//! The document files of the desktop app: `.kbpdf` (the server's content plus a `paintsharp` block, see
//! [`kubuno_paintsharp_pdfwriter_core::document`]) and the exported `.pdf`.

use std::path::Path;

use kubuno_paintsharp_pdfwriter_core::export::export_pdf;
use kubuno_paintsharp_pdfwriter_core::Document;

use crate::ids::fresh_id;

/// A new document of one blank A4 page.
pub fn new_document(title: &str) -> Document {
    Document::new(title, &[fresh_id()])
}

/// The title a file name stands for (`contract.kbpdf` -> `contract`).
pub fn title_of_path(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().into_owned()).filter(|s| !s.is_empty()).unwrap_or_else(|| "PDF".into())
}

/// Reads a `.kbpdf` file.
pub fn read(path: &Path) -> Result<Document, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut doc = Document::from_kbpdf(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    if doc.pages.is_empty() {
        doc.pages.push(kubuno_paintsharp_pdfwriter_core::Page::blank(&fresh_id(), kubuno_paintsharp_pdfwriter_core::A4.0, kubuno_paintsharp_pdfwriter_core::A4.1));
    }
    if doc.title.is_empty() {
        doc.title = title_of_path(path);
    }
    Ok(doc)
}

/// Opens `path`, or starts a new document there when the file does not exist (the editor writes it on save).
pub fn open_or_new(path: &Path) -> Result<Document, String> {
    if path.exists() {
        read(path)
    } else {
        Ok(new_document(&title_of_path(path)))
    }
}

/// Writes bytes to `path` through a temporary file, so a failed write never leaves a half-written document.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

/// Writes the document as a `.kbpdf` file.
pub fn write(path: &Path, doc: &Document) -> Result<(), String> {
    write_atomic(path, doc.to_kbpdf().as_bytes())
}

/// Writes the document flattened as a PDF.
pub fn write_pdf(path: &Path, doc: &Document) -> Result<(), String> {
    write_atomic(path, &export_pdf(doc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_pdfwriter_core::Annotation;

    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("kb-pdfwriter-{}-{name}", fresh_id()))
    }

    #[test]
    fn a_document_survives_a_write_and_a_read() {
        let path = temp("a.kbpdf");
        let mut doc = new_document("Contract");
        doc.pages[0].annotations.push(Annotation::new_shape("r", "rect", 1, 1.0, 2.0, 30.0, 40.0, "#ff0000", "2026-01-01T00:00:00.000Z"));
        write(&path, &doc).expect("writes");
        assert_eq!(read(&path).expect("reads"), doc);
        assert!(!path.with_extension("kbpdf.tmp").exists());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_missing_file_starts_a_new_document_named_after_it() {
        let path = temp("missing.kbpdf");
        let doc = open_or_new(&path).expect("new");
        assert!(doc.title.ends_with("missing"));
        assert_eq!(doc.pages.len(), 1);
    }

    #[test]
    fn a_broken_file_is_an_error_with_its_path() {
        let path = temp("bad.kbpdf");
        std::fs::write(&path, "not json").expect("writes");
        let e = read(&path).expect_err("fails");
        assert!(e.contains("bad.kbpdf"), "{e}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_export_is_written_as_a_pdf() {
        let path = temp("x.pdf");
        write_pdf(&path, &new_document("X")).expect("writes");
        assert!(std::fs::read(&path).expect("reads").starts_with(b"%PDF-1.4"));
        let _ = std::fs::remove_file(&path);
    }
}
