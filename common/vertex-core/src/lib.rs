//! `kubuno-paintsharp-vertex-core` - the engine of **Vertex**, Paintsharp's 3D editor, shared by every client.
//!
//! - the document model of what the server stores for a 3D scene (`/api/v1/paintsharp/scenes`): the list row, the
//!   scene and the request bodies ([`model`]), and the scene itself - the web editor's `{ "objects": [...] }`
//!   ([`scene`]), lossless: what the model does not know is carried through unchanged;
//! - the editing engine: operations and undo / redo ([`editor`]), the orbit camera ([`camera`]), the primitive
//!   generators ported from Three.js with the same vertex order ([`geometry`]), 3D math ([`math`]), the axis
//!   drags of the transform tools ([`transform`]) and OBJ export ([`obj`]);
//! - a portable software renderer ([`render`]): z-buffered triangles with Lambert shading, a grid, selection
//!   boxes and the transform gizmo, into an RGBA frame - no GPU, no platform type - plus picking.
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.

pub mod camera;
pub mod editor;
pub mod geometry;
pub mod math;
pub mod model;
pub mod obj;
pub mod render;
pub mod scene;
pub mod transform;

pub use camera::{Camera, ViewPreset};
pub use editor::Editor;
pub use geometry::{Detail, Mesh, Prim};
pub use math::{Mat4, Vec3};
pub use model::{empty_scene_json, NewVertexScene, VertexScene, VertexSceneSave, VertexSceneSummary};
pub use render::{Axis, Frame, GizmoMode, GizmoView, RenderOptions, Renderer};
pub use scene::{from_kbscn, to_kbscn, MeshData, Scene, SceneObject};
pub use transform::GizmoDrag;
