//! Kubuno Apex, the portable app (`desktop/common`).
//!
//! Everything the Apex desktop editor does that no operating system does differently: the launch options
//! ([`app`]), the account's document library ([`library`]: list, create, rename, trash and open the vector projects of
//! the server through the shared session) and the platform extension points ([`platform`]). The documents
//! themselves - their model, and later the editing engine - are the module's shared core,
//! `kubuno-paintsharp-apex-core` (`common/apex-core`).
//!
//! What only an OS can do goes through the extension points of [`platform`], which have portable defaults: the
//! app builds and runs anywhere with nothing registered ([`app::run`] with [`platform::Platform::portable`] and
//! [`app::TextUi`]).
//!
//! The documents the editor works on, from the server or from a local `.kbvec` file, are loaded and saved by
//! [`document`]; the editing engine is `kubuno-paintsharp-apex-core`, the editing surface the native window's.

pub mod app;
pub mod document;
pub mod library;
pub mod platform;
