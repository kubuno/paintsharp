//! Kubuno Motion, the portable app (`desktop/common`).
//!
//! Everything the Motion desktop editor does that no operating system does differently: the launch options
//! ([`app`]), the account's document library ([`library`]: list, create, rename, trash the video projects of
//! the server through the shared session) and the platform extension points ([`platform`]). The documents
//! themselves - their model, and later the editing engine - are the module's shared core,
//! `kubuno-paintsharp-motion-core` (`common/motion-core`).
//!
//! What only an OS can do goes through the extension points of [`platform`], which have portable defaults: the
//! app builds and runs anywhere with nothing registered ([`app::run`] with [`platform::Platform::portable`] and
//! [`app::TextUi`]).
//!
//! A project opens from the server or from a local `.kbmot` file ([`project`]) into the engine's editing session
//! (`kubuno_paintsharp_motion_core::Editor`); the native window ([`app::Options::file`]) edits it.

pub mod app;
pub mod library;
pub mod platform;
pub mod project;
