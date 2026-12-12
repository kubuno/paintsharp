//! What the window shares with its custom controls: the editing session. Everything runs on the window thread,
//! so a single-threaded shared cell is enough; the window creates it when a project opens and hands a clone to
//! the timeline, the monitor, the media bin and the inspector.

use std::cell::RefCell;
use std::rc::Rc;

use kubuno_paintsharp_motion_core::render::Rgba;
use kubuno_paintsharp_motion_core::{Editor, TrackKind};

/// The editing session, shared.
pub type Shared = Rc<RefCell<Editor>>;

/// The colour of a track kind and of its clips (the web's `TRACK_COLORS`).
pub fn track_color(kind: TrackKind) -> Rgba {
    match kind {
        TrackKind::Video => Rgba::new(0x3b, 0x82, 0xf6, 1.0),
        TrackKind::Audio => Rgba::new(0x22, 0xc5, 0x5e, 1.0),
        TrackKind::Fx => Rgba::new(0xa8, 0x55, 0xf7, 1.0),
        TrackKind::Subtitle => Rgba::new(0xf5, 0x9e, 0x0b, 1.0),
        TrackKind::Other => Rgba::new(0x6b, 0x72, 0x80, 1.0),
    }
}
