//! Kubuno PdfWriter, the portable app (`desktop/common`).
//!
//! Everything the PdfWriter desktop editor does that no operating system does differently: the launch options
//! ([`app`]), the account's document library ([`library`]: list, create, rename, trash and open the PDF documents of
//! the server through the shared session) and the platform extension points ([`platform`]). The documents
//! themselves - their model, and later the editing engine - are the module's shared core,
//! `kubuno-paintsharp-pdfwriter-core` (`common/pdfwriter-core`).
//!
//! What only an OS can do goes through the extension points of [`platform`], which have portable defaults: the
//! app builds and runs anywhere with nothing registered ([`app::run`] with [`platform::Platform::portable`] and
//! [`app::TextUi`]).
//!
//! Also here, for every window: [`files`] (the `.kbpdf` document files read and written from the command line's
//! `--file`, and the exported PDF), [`server`] (opening and saving a document of the account: the page routes and
//! the per-page annotations) and [`ids`] (fresh ids and timestamps).

pub mod app;
pub mod files;
pub mod ids;
pub mod library;
pub mod platform;
pub mod server;
