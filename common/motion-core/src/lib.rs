//! `kubuno-paintsharp-motion-core` - the engine of **Motion**, Paintsharp's video editor, shared by every
//! client.
//!
//! - [`model`]: the serde model of what the server stores and returns for a video project
//!   (`/api/v1/paintsharp/video-projects`, `paintsharp/server/src/models/video.rs`, `web/src/api.ts`): the list
//!   row with its composition, the project with its timeline (`tracks` + `markers`, the `.kbmot` file) and render
//!   settings, and the request bodies;
//! - [`timeline`]: the typed timeline (tracks, clips, text, transform, markers); every struct keeps the fields it
//!   does not know, so a project edited here keeps what a newer web editor wrote;
//! - [`edit`]: the edit operations - move, trim, split, delete, ripple delete, duplicate, add, crossfade,
//!   snapping - ported from the web editor (`MotionEditorPage.tsx`);
//! - [`editor`]: the editing session - selection, playhead, undo/redo, drag gestures, commands;
//! - [`props`]: the clip properties the inspector edits, by name;
//! - [`render`]: the program monitor's frame composer over a [`render::Surface`] (title clips, poster frames,
//!   fades), and the stand-in waveform;
//! - [`time`]: timecodes, the zoomable ruler and the horizontal view of the timeline;
//! - [`media`] and [`file`]: the media bin, and the `.kbmot` container.
//!
//! The engine decodes no video and no audio (no process, no codec, no network): a video clip shows a poster
//! frame, an audio clip a stand-in waveform. No UI, no Windows API, no clock, no I/O: platform-neutral for
//! `wasm32-unknown-unknown`, Linux and macOS.

pub mod edit;
pub mod editor;
pub mod file;
pub mod ids;
pub mod media;
pub mod model;
mod num;
pub mod props;
pub mod render;
pub mod time;
pub mod timeline;

pub use editor::{DragMode, Editor};
pub use file::MotionFile;
pub use media::{MediaItem, MediaKind};
pub use model::{MotionComposition, MotionProject, MotionSummary, NewMotionProject, TimelineData};
pub use timeline::{Clip, ClipText, Marker, Timeline, Track, TrackKind, Transform};
