//! `kubuno-paintsharp-keyframe-core` - the engine of **Keyframe**, Paintsharp's 2D animation editor, shared by
//! every client.
//!
//! Role (today and later):
//!
//! - today: the serde document model of what the server stores and returns for an animation
//!   (`/api/v1/paintsharp/animations`, `paintsharp/server/src/models/animation.rs`, `web/src/api.ts`): the list
//!   row with its composition settings, the animation with its `anim_data` (layers + bones) and assets (the
//!   `.kbanm` file), and the request bodies;
//! - later (desktop phase 2): the animation engine - the timeline, keyframes and easing, bezier/spring
//!   interpolation, bones, the frame renderer and the Lottie export - ported from the web editor
//!   (`KeyframeEditorPage.tsx`, `web/src/anim/**`).
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.
//! Layers and assets are carried as JSON values until the engine models them.

pub mod model;

pub use model::{AnimData, Keyframe, KeyframeComposition, KeyframeSummary, NewKeyframe};
