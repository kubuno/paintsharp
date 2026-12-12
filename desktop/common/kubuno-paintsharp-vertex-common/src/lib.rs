//! Kubuno Vertex, the portable app (`desktop/common`).
//!
//! Everything the Vertex desktop editor does that no operating system does differently: the launch options
//! ([`app`]), the account's document library ([`library`]: list, create, rename, trash and open the 3D scenes of
//! the server through the shared session) and the platform extension points ([`platform`]). The documents
//! themselves - their model, and later the editing engine - are the module's shared core,
//! `kubuno-paintsharp-vertex-core` (`common/vertex-core`).
//!
//! What only an OS can do goes through the extension points of [`platform`], which have portable defaults: the
//! app builds and runs anywhere with nothing registered ([`app::run`] with [`platform::Platform::portable`] and
//! [`app::TextUi`]).
//!
//! A scene opens from the account (`--doc <id>`, [`library::open`] / [`library::save`]) or from a local `.kbscn`
//! file (`--file <path>`, [`local`]): the same storage format as the web editor either way.

pub mod app;
pub mod library;
pub mod local;
pub mod platform;
pub mod props;
