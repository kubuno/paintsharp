//! `kubuno-paintsharp-pdfwriter-core` - the engine of **PdfWriter**, Paintsharp's PDF editor, shared by every
//! client.
//!
//! Role (today and later):
//!
//! - today: the serde document model of what the server stores and returns for a PDF document
//!   (`/api/v1/paintsharp/pdf-docs`, `paintsharp/server/src/models/pdf.rs`, `web/src/api.ts`): the list row, the
//!   document with its page list, a page with its annotations and form data (the `.kbpdf` file), the saved
//!   signatures, and the request bodies;
//! - later (desktop phase 2): the PDF engine - page rendering, text extraction and OCR, annotations (text,
//!   markup, ink, shapes, stamps, signatures, form fields), page operations and the PDF export - ported from
//!   the web editor (`PdfWriterEditorPage.tsx`, `pdfExport.ts`, `pdfExtract.ts`).
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.
//! Annotations are carried as JSON values until the engine models them (their `type` is readable with
//! [`annotation_type`]).

pub mod model;

pub use model::{
    annotation_type, NewPdfDoc, NewPdfSignature, PdfDoc, PdfDocSummary, PdfPage, PdfPageSave, PdfPageSummary, PdfSignature,
};
