//! `kubuno-paintsharp-apex-core` - the engine of **Apex**, Paintsharp's vector editor, shared by every client.
//!
//! Role:
//!
//! - the serde document model of what the server stores and returns for a vector project
//!   (`/api/v1/paintsharp/vectors`, `paintsharp/server/src/models/vector.rs`, `web/src/api.ts`): the list row,
//!   the project with its page list, a page with its artboards / elements / guides (the `.kbvec` file's page
//!   data), and the request bodies ([`model`]);
//! - the vector engine, ported from the web editor (`web/src/apex/`): the typed element model that keeps every
//!   unknown JSON field ([`element`], [`doc`]), geometry and Bezier paths ([`geom`], [`ops`], [`pathedit`],
//!   [`shapes`]), the layer tree ([`tree`]), the editor with undo / redo and its pointer gestures ([`editor`],
//!   [`gesture`], [`snap`]), painting through the [`render::Surface`] trait ([`render`], [`overlay`]) and SVG
//!   export ([`svg`]).
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.
//! Identifiers and timestamps are kept as the strings the server sends (UUIDs, RFC 3339).

pub mod doc;
pub mod editor;
pub mod element;
pub mod geom;
pub mod gesture;
pub mod inspect;
pub mod ops;
pub mod overlay;
pub mod pathedit;
pub mod render;
pub mod shapes;
pub mod snap;
pub mod svg;
pub mod tree;
pub mod model;

pub use model::{
    element_type, ApexPage, ApexPageData, ApexPageSummary, ApexProject, ApexProjectSummary, Artboard, NewApexPage,
    NewApexProject,
};
