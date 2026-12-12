//! `kubuno-paintsharp-vertex-core` - the engine of **Vertex**, Paintsharp's 3D editor, shared by every client.
//!
//! Role (today and later):
//!
//! - today: the serde document model of what the server stores and returns for a 3D scene
//!   (`/api/v1/paintsharp/scenes`, `paintsharp/server/src/models/scene.rs`, `web/src/api.ts`): the list row,
//!   the scene with its Three.js scene JSON (the `.kbscn` file), and the request bodies;
//! - later (desktop phase 2): the 3D engine - the scene graph, meshes and materials, transforms, picking and
//!   the glTF / OBJ import-export - ported from the web editor (`VertexEditorPage.tsx`).
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.
//! The scene itself is Three.js' `Object3D.toJSON()` format and is carried as a [`serde_json::Value`] until
//! the engine models it.

pub mod model;

pub use model::{empty_scene_json, NewVertexScene, VertexScene, VertexSceneSave, VertexSceneSummary};
