//! `kubuno-paintsharp-keyframe-core` - the engine of **Keyframe**, Paintsharp's 2D animation editor, shared by
//! every client.
//!
//! - [`model`] / [`layer`]: the document exactly as the server stores it (`/api/v1/paintsharp/animations`, the
//!   `.kbanm` file): the composition settings, the layers with their animated properties and keyframes. Every
//!   struct keeps the fields it does not know, so a document read and written back loses nothing (the Apex /
//!   Layer scenes embedded in `paint` layers, future fields...).
//! - [`engine`]: the interpolation engine ported from the web editor (`web/src/keyframe/editor/engine.ts`):
//!   linear / hold / cubic-bezier easing and the value of a property at a frame.
//! - [`scene`]: the stage geometry - layer size, transforms, hit-testing and the selection handles.
//! - [`render`]: draws a frame (layers, onion skin, selection) on a portable [`render::Surface`].
//! - [`editor`]: the editing session - selection, playhead, layer and keyframe operations, the stage gestures
//!   (move, scale, rotate) and the undo / redo stack.
//! - [`file`]: reading and writing the document as JSON text, and the new-document template.
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.

pub mod color;
pub mod editor;
pub mod engine;
pub mod file;
pub mod layer;
pub mod model;
pub mod render;
pub mod scene;

pub use editor::{Editor, NewLayer};
pub use layer::{ColorKey, Easing, Extra, Key, Layer, NumKey, Prop, Properties, TrackKey};
pub use model::{AnimData, Keyframe, KeyframeComposition, KeyframeSummary, NewKeyframe};
