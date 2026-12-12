//! Kubuno Layer, the portable app (`desktop/common`).
//!
//! Everything the Layer desktop editor does that no operating system does differently: the launch options
//! ([`app`]), the account's document library ([`library`]: list, create, rename, trash and open the raster images of
//! the server through the shared session) and the platform extension points ([`platform`]). The documents
//! themselves - their model, and later the editing engine - are the module's shared core,
//! `kubuno-paintsharp-layer-core` (`common/layer-core`).
//!
//! What only an OS can do goes through the extension points of [`platform`], which have portable defaults: the
//! app builds and runs anywhere with nothing registered ([`app::run`] with [`platform::Platform::portable`] and
//! [`app::TextUi`]).
//!
//! [`local`] reads and writes local `.kblay` files (`--file <path>`), so the editor runs without an account.

pub mod app;
pub mod library;
pub mod local;
pub mod platform;
