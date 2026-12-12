//! The geometry of the timeline control, in the control's own coordinates (DIP): where the track headers, the
//! ruler, the tracks and the clips are, and what a point hits. Pure, so it is unit-tested.

use kubuno_paintsharp_motion_core::time::TimeView;
use kubuno_paintsharp_motion_core::{DragMode, Timeline};

/// Width of the track headers on the left.
pub const HEADER_W: f32 = 176.0;
/// Height of the time ruler on top.
pub const RULER_H: f32 = 28.0;
/// Width of the grab zone of a clip's edge (trim).
pub const EDGE_W: f32 = 8.0;
/// Size of the lock and mute buttons of a track header.
pub const BUTTON: f32 = 20.0;

/// The on-screen height of a track.
pub fn track_height(stored: f64) -> f32 {
    (stored as f32).clamp(40.0, 72.0)
}

/// The top of track `index` in the tracks area (below the ruler), before the vertical scroll.
pub fn track_top(tl: &Timeline, index: usize) -> f32 {
    tl.tracks.iter().take(index).map(|t| track_height(t.height)).sum()
}

/// The height of all the tracks.
pub fn content_height(tl: &Timeline) -> f32 {
    track_top(tl, tl.tracks.len())
}

/// The track under `y` (control coordinates), if any.
pub fn track_at(tl: &Timeline, scroll_y: f32, y: f32) -> Option<usize> {
    let cy = y - RULER_H + scroll_y;
    if cy < 0.0 {
        return None;
    }
    (0..tl.tracks.len()).find(|&i| cy >= track_top(tl, i) && cy < track_top(tl, i + 1))
}

/// The rectangle `(left, top, right, bottom)` of clip `id` in control coordinates, with its track index.
pub fn clip_rect(tl: &Timeline, view: &TimeView, scroll_y: f32, id: &str) -> Option<(usize, [f32; 4])> {
    let (ti, ci) = tl.locate(id)?;
    let c = &tl.tracks[ti].clips[ci];
    let top = RULER_H - scroll_y + track_top(tl, ti) + 3.0;
    let h = track_height(tl.tracks[ti].height) - 6.0;
    let left = HEADER_W + view.frame_to_x(c.start_frame) as f32;
    let right = HEADER_W + view.frame_to_x(c.end_frame) as f32;
    Some((ti, [left, top, right.max(left + 2.0), top + h]))
}

/// A part of a track header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderPart {
    Lock,
    Mute,
    Body,
}

/// The rectangle of a header button in a header of width [`HEADER_W`] and height `h`: `(left, top, right, bottom)`.
pub fn header_button(part: HeaderPart, h: f32) -> [f32; 4] {
    let top = (h - BUTTON) / 2.0;
    let left = match part {
        HeaderPart::Lock => HEADER_W - BUTTON - 8.0,
        HeaderPart::Mute => HEADER_W - 2.0 * BUTTON - 12.0,
        HeaderPart::Body => 0.0,
    };
    [left, top, left + BUTTON, top + BUTTON]
}

/// What a point of the control hits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    /// The time ruler (scrubbing).
    Ruler,
    /// A track header, and which part.
    Header(usize, HeaderPart),
    /// A clip, with the gesture its position starts: an edge trims, the middle moves.
    Clip(String, DragMode),
    /// An empty spot of a track.
    Track(usize),
    /// Nothing (below the tracks, or the corner).
    Nothing,
}

/// What `(x, y)` hits.
pub fn hit(tl: &Timeline, view: &TimeView, scroll_y: f32, x: f32, y: f32) -> Hit {
    if y < RULER_H {
        return if x >= HEADER_W { Hit::Ruler } else { Hit::Nothing };
    }
    let Some(ti) = track_at(tl, scroll_y, y) else { return Hit::Nothing };
    if x < HEADER_W {
        let h = track_height(tl.tracks[ti].height);
        let local_y = y - RULER_H + scroll_y - track_top(tl, ti);
        for part in [HeaderPart::Lock, HeaderPart::Mute] {
            let [l, t, r, b] = header_button(part, h);
            if x >= l && x < r && local_y >= t && local_y < b {
                return Hit::Header(ti, part);
            }
        }
        return Hit::Header(ti, HeaderPart::Body);
    }
    // The last clip drawn is on top: look from the end.
    for c in tl.tracks[ti].clips.iter().rev() {
        let Some((_, [l, t, r, b])) = clip_rect(tl, view, scroll_y, &c.id) else { continue };
        if x >= l && x <= r && y >= t && y <= b {
            let edge = EDGE_W.min((r - l) / 3.0);
            let mode = if x < l + edge {
                DragMode::TrimLeft
            } else if x > r - edge {
                DragMode::TrimRight
            } else {
                DragMode::Move
            };
            return Hit::Clip(c.id.clone(), mode);
        }
    }
    Hit::Track(ti)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_motion_core::{Clip, Track, TrackKind};

    fn timeline() -> Timeline {
        let mut tl = Timeline::default();
        let mut v = Track::new("v", TrackKind::Video, "Video");
        v.clips.push(Clip::media("a", "m", "v", 10.0, 50.0));
        tl.tracks.push(v);
        let mut t2 = Track::new("w", TrackKind::Audio, "Audio");
        t2.height = 60.0;
        t2.clips.push(Clip::media("b", "m", "w", 0.0, 100.0));
        tl.tracks.push(t2);
        tl
    }

    fn view() -> TimeView {
        TimeView { px_per_frame: 2.0, scroll_x: 0.0 }
    }

    #[test]
    fn tracks_stack_below_the_ruler() {
        let tl = timeline();
        assert_eq!(track_top(&tl, 0), 0.0);
        assert_eq!(track_top(&tl, 1), 48.0);
        assert_eq!(content_height(&tl), 108.0);
        assert_eq!(track_at(&tl, 0.0, RULER_H + 10.0), Some(0));
        assert_eq!(track_at(&tl, 0.0, RULER_H + 60.0), Some(1));
        assert_eq!(track_at(&tl, 0.0, RULER_H + 200.0), None);
        assert_eq!(track_at(&tl, 0.0, 5.0), None, "the ruler is not a track");
        assert_eq!(track_at(&tl, 48.0, RULER_H + 5.0), Some(1), "scrolled down by one track");
    }

    #[test]
    fn a_clip_is_where_its_frames_are() {
        let tl = timeline();
        let (ti, [l, t, r, b]) = clip_rect(&tl, &view(), 0.0, "a").unwrap();
        assert_eq!(ti, 0);
        assert_eq!((l, r), (HEADER_W + 20.0, HEADER_W + 120.0));
        assert_eq!((t, b), (RULER_H + 3.0, RULER_H + 45.0));
        let mut v = view();
        v.scroll_x = 10.0;
        assert_eq!(clip_rect(&tl, &v, 0.0, "a").unwrap().1[0], HEADER_W + 10.0);
    }

    #[test]
    fn the_edges_trim_and_the_middle_moves() {
        let tl = timeline();
        let y = RULER_H + 20.0;
        assert_eq!(hit(&tl, &view(), 0.0, HEADER_W + 22.0, y), Hit::Clip("a".into(), DragMode::TrimLeft));
        assert_eq!(hit(&tl, &view(), 0.0, HEADER_W + 70.0, y), Hit::Clip("a".into(), DragMode::Move));
        assert_eq!(hit(&tl, &view(), 0.0, HEADER_W + 118.0, y), Hit::Clip("a".into(), DragMode::TrimRight));
        assert_eq!(hit(&tl, &view(), 0.0, HEADER_W + 400.0, y), Hit::Track(0));
        assert_eq!(hit(&tl, &view(), 0.0, HEADER_W + 70.0, RULER_H + 300.0), Hit::Nothing);
    }

    #[test]
    fn a_tiny_clip_keeps_a_grabbable_middle() {
        let mut tl = timeline();
        tl.clip_mut("a").unwrap().end_frame = 11.0; // 1 frame = 2 px
        let y = RULER_H + 20.0;
        let Hit::Clip(id, _) = hit(&tl, &view(), 0.0, HEADER_W + 21.0, y) else { panic!("a clip") };
        assert_eq!(id, "a");
    }

    #[test]
    fn the_ruler_and_the_headers() {
        let tl = timeline();
        assert_eq!(hit(&tl, &view(), 0.0, HEADER_W + 50.0, 10.0), Hit::Ruler);
        assert_eq!(hit(&tl, &view(), 0.0, 20.0, 10.0), Hit::Nothing);
        assert_eq!(hit(&tl, &view(), 0.0, 20.0, RULER_H + 10.0), Hit::Header(0, HeaderPart::Body));
        let [l, t, _, _] = header_button(HeaderPart::Lock, 48.0);
        assert_eq!(hit(&tl, &view(), 0.0, l + 3.0, RULER_H + t + 3.0), Hit::Header(0, HeaderPart::Lock));
        let [l, t, _, _] = header_button(HeaderPart::Mute, 48.0);
        assert_eq!(hit(&tl, &view(), 0.0, l + 3.0, RULER_H + t + 3.0), Hit::Header(0, HeaderPart::Mute));
    }
}
