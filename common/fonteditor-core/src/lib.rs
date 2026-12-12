//! `kubuno-paintsharp-fonteditor-core` - the engine of **FontEditor**, Paintsharp's font editor, shared by every
//! client.
//!
//! Role (today and later):
//!
//! - today: the serde document model of what the server stores and returns for a font project
//!   (`/api/v1/paintsharp/fonts`, `paintsharp/server/src/models/font.rs`, `web/src/api.ts`): the list row, the
//!   project with its font definition (metrics, glyph contours, kerning: the `.kbfnt` file), and the request
//!   bodies;
//! - later (desktop phase 2): the font engine - contour and Bezier editing, metrics and kerning, and the
//!   TTF / OTF / WOFF import-export - ported from the web editor (`FontEditorPage.tsx`, `fontTtf.ts`,
//!   `fontFormats.ts`, `fontGeometry.ts`, `fontExport.ts`).
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.
//! Coordinates are in font units with y pointing up (the baseline is 0).

pub mod model;

pub use model::{FontData, FontDataSave, FontGlyph, FontKernPair, FontPoint, FontProject, FontProjectSummary, NewFontProject};
