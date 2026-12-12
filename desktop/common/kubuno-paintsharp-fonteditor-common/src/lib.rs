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
//! The editing engine is `kubuno-paintsharp-fonteditor-core`; the window that drives it lives in
//! `desktop/windows/kubuno-paintsharp-fonteditor`. [`local`] reads and writes a `.kbfnt` file on disk
//! (`--file <path>`), so the editor can run without a signed-in Kubuno Desktop shell.

pub mod app;
pub mod library;
pub mod local;
pub mod platform;
