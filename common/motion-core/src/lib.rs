//! `kubuno-paintsharp-motion-core` - the engine of **Motion**, Paintsharp's video editor, shared by every
//! client.
//!
//! Role (today and later):
//!
//! - today: the serde document model of what the server stores and returns for a video project
//!   (`/api/v1/paintsharp/video-projects`, `paintsharp/server/src/models/video.rs`, `web/src/api.ts`): the list
//!   row with its composition, the project with its timeline (`tracks` + `markers`, the `.kbmot` file) and
//!   render settings, and the request bodies;
//! - later (desktop phase 2): the video engine - the timeline model, clip trimming and transforms, effects,
//!   the frame compositor and the render-job client - ported from the web editor (`MotionEditorPage.tsx`).
//!
//! No UI, no Windows API, no clock, no I/O: platform-neutral for `wasm32-unknown-unknown`, Linux and macOS.
//! Tracks, clips and markers are carried as JSON values until the engine models them.

pub mod model;

pub use model::{MotionComposition, MotionProject, MotionSummary, NewMotionProject, TimelineData};
