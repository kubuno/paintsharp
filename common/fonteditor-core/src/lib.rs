//! `kubuno-paintsharp-fonteditor-core` - the engine of **FontEditor**, Paintsharp's font editor, shared by every
//! client.
//!
//! - [`model`]: the serde document model of what the server stores and returns for a font project
//!   (`/api/v1/paintsharp/fonts`): the list row, the project with its font definition (metrics, glyph contours,
//!   kerning) and the request bodies. Unknown fields are preserved on every level.
//! - [`charset`]: the template cells of the overview grid (capitals, lowercase, digits, punctuation, accents).
//! - [`file`]: the `.kbfnt` file (`{"version": 1, "font": ...}`) read and written losslessly.
//! - [`geometry`]: contours, Bezier segments, windings, bounds, split, simplify / smooth / offset.
//! - [`history`]: the font with its bounded undo / redo stack ([`history::FontEditor`]).
//! - [`interaction`]: the editing session ([`interaction::FontSession`]): tools, selection, pointer gestures,
//!   hit testing, the glyph commands, side bearings and kerning.
//! - [`render`]: drawing through a portable [`render::Surface`]: the glyph canvas, overview cells and the text
//!   preview.
//! - [`ttf`]: the TrueType writer (`cmap`, `glyf`, `head`, `hhea`, `hmtx`, `loca`, `maxp`, `name`, `OS/2`,
//!   `post`, `kern`).
//!
//! Ported from the web editor (`web/src/fonteditor/`). No UI, no Windows API, no clock, no I/O: platform-neutral
//! for `wasm32-unknown-unknown`, Linux and macOS. Coordinates are in font units with y pointing up (the baseline
//! is 0). Not ported yet: the boolean pathfinder (union / subtract / intersect / exclude) and the OTF, WOFF, EOT
//! and SVG import / export of `fontFormats.ts`.

pub mod charset;
pub mod file;
pub mod geometry;
pub mod history;
pub mod interaction;
pub mod model;
pub mod render;
pub mod ttf;

pub use file::KbfntFile;
pub use history::{FontEditor, Scope};
pub use interaction::{FontSession, Tool};
pub use model::{FontData, FontDataSave, FontGlyph, FontKernPair, FontPoint, FontProject, FontProjectSummary, NewFontProject};
