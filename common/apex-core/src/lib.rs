//! `kubuno-paintsharp-apex-core` - the engine of **Apex**, Paintsharp's vector editor, shared by every client.
//!
//! Role (today and later):
//!
//! - today: the serde document model of what the server stores and returns for a vector project
//!   (`/api/v1/paintsharp/vectors`, `paintsharp/server/src/models/vector.rs`, `web/src/api.ts`): the list row,
//!   the project with its page list, a page with its artboards / elements / guides (the `.kbvec` file's page
//!   data), and the request bodies;
//! - later (desktop phase 2): the vector engine - paths and Bezier editing, boolean operations, strokes and
//!   gradients, SVG import/export, tracing - ported from the web editor (`ApexEditorPage.tsx`, `apexSvg*.ts`,
//!   `apexFreehand.ts`, `apexSimplify.ts`).
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.
//! Identifiers and timestamps are kept as the strings the server sends (UUIDs, RFC 3339). The elements of a
//! page are carried as JSON values until the engine models them (their `type` is readable with
//! [`element_type`]).

pub mod model;

pub use model::{
    element_type, ApexPage, ApexPageData, ApexPageSummary, ApexProject, ApexProjectSummary, Artboard, NewApexPage,
    NewApexProject,
};
