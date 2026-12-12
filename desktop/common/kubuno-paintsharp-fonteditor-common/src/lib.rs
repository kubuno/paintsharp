//! Kubuno FontEditor, the portable app (`desktop/common`).
//!
//! Everything the FontEditor desktop editor does that no operating system does differently: the launch options
//! ([`app`]), the account's document library ([`library`]: list, create, rename, trash and open the font projects of
//! the server through the shared session) and the platform extension points ([`platform`]). The documents
//! themselves - their model, and later the editing engine - are the module's shared core,
//! `kubuno-paintsharp-fonteditor-core` (`common/fonteditor-core`).
//!
//! What only an OS can do goes through the extension points of [`platform`], which have portable defaults: the
//! app builds and runs anywhere with nothing registered ([`app::run`] with [`platform::Platform::portable`] and
//! [`app::TextUi`]).
//!
//! The editing surface itself is not here yet: the native window opens a document and shows its description in
//! an empty editor area (phase 2 fills it).

pub mod app;
pub mod library;
pub mod platform;
