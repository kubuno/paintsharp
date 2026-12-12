//! `kubuno-paintsharp-pdfwriter-core` - the engine of **PdfWriter**, Paintsharp's PDF editor, shared by every
//! client.
//!
//! - [`model`]: the serde shapes of what the server stores and returns for a PDF document
//!   (`/api/v1/paintsharp/pdf-docs`, `paintsharp/server/src/models/pdf.rs`, `web/src/api.ts`): the list row, the
//!   document with its page list, a page with its annotations and form data, the saved signatures, the request bodies;
//! - [`annotation`]: the annotations (text, markup, ink, shapes, stamps, signatures, images, form fields) exactly as
//!   the web editor stores them, unknown fields preserved, with their geometry: bounding box, hit testing, resize
//!   handles, page-rotation remapping;
//! - [`document`]: the document being edited (title, ordered pages) and its storage: the server's `.kbpdf` content
//!   and the document file of the desktop apps (the same content plus a `paintsharp` block);
//! - [`editor`]: the editing state (current page, selection, undo / redo) and every editor operation;
//! - [`render`]: the painters, a port of the web's annotation renderers onto a [`render::Surface`];
//! - [`export`]: « Export PDF », the document flattened into a PDF 1.4 file written from scratch;
//! - [`sync`]: how a save is planned against the server (deleted, added and reordered pages).
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.

pub mod annotation;
pub mod color;
pub mod document;
pub mod editor;
pub mod export;
pub mod model;
pub mod render;
pub mod sync;

pub use annotation::{Annotation, Base, Handle, Kind, Rect};
pub use color::Rgba;
pub use document::{Document, FormatError, Page, A4};
pub use editor::{Editor, Order};
pub use model::{annotation_type, NewPdfDoc, NewPdfSignature, PdfDoc, PdfDocSummary, PdfPage, PdfPageSave, PdfPageSummary, PdfSignature};
