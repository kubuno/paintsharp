//! `kubuno-paintsharp-layer-core` - the engine of **Layer**, Paintsharp's raster editor, shared by every client.
//!
//! Role (today and later):
//!
//! - today: the serde document model of what the server stores and returns for a raster document
//!   (`/api/v1/paintsharp/layer-docs`, `paintsharp/server/src/models/layer_doc.rs`, `web/src/api.ts`): the
//!   list row, the full document with its layer tree (the `.kblay` file's `layers_structure` and
//!   `view_settings`), and the request bodies;
//! - later (desktop phase 2): the raster engine itself - layer compositing, blend modes, masks, selections,
//!   brushes, filters and the command history - ported from the web editor (`web/src/layer/**`), so the
//!   desktop, mobile and web (WASM) editors paint the same pixels.
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.
//! Identifiers and timestamps are kept as the strings the server sends (UUIDs, RFC 3339).

#![allow(clippy::chunks_exact_to_as_chunks)]

pub mod bitmap;
pub mod blend;
pub mod brush;
pub mod codec;
pub mod compose;
pub mod doc;
pub mod editor;
pub mod fill;
pub mod history;
pub mod model;
pub mod selection;
pub mod view;

pub use model::{
    LayerDoc, LayerDocSummary, LayerKind, LayerMask, LayerStructureItem, LayerStructureSave, NewLayerDoc, DEFAULT_DPI,
    DEFAULT_HEIGHT, DEFAULT_WIDTH,
};
