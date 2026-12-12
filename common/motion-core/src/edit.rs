//! The edit operations of the timeline: move, trim, split, delete, duplicate, add, crossfade and snapping.
//!
//! Every operation is a pure function on a [`Timeline`]; it returns whether anything changed. Clips of a locked
//! track are never touched. The rules are the web editor's (`MotionEditorPage.tsx`): a move keeps the length and
//! never goes before frame 0, a left trim shifts the in-point by the trimmed frames, a right trim shifts the
//! out-point, a split divides the source offsets, a crossfade overlaps a clip with the next one and ramps their
//! fades. Where the web is loose (a trim past the start of the source) this port is strict.

use crate::ids::IdGen;
use crate::timeline::{Clip, ClipText, Timeline, Track, TrackKind};

/// Rounds to a whole frame.
fn frame(v: f64) -> f64 {
    v.round()
}

fn unlocked(tl: &Timeline, track: usize) -> bool {
    tl.tracks.get(track).is_some_and(|t| !t.locked)
}

// -- Snapping ------------------------------------------------------------------------------------------------

/// The frames a dragged edge snaps to: the start of the timeline, the playhead, the markers and every clip edge
/// except the clip `exclude`'s own.
pub fn snap_targets(tl: &Timeline, playhead: f64, exclude: Option<&str>) -> Vec<f64> {
    let mut v = vec![0.0, playhead.round()];
    v.extend(tl.markers.iter().map(|m| m.frame));
    for c in tl.clips() {
        if Some(c.id.as_str()) != exclude {
            v.push(c.start_frame);
            v.push(c.end_frame);
        }
    }
    v
}

/// The target nearest to `value` within `threshold` frames.
pub fn snap_to(value: f64, targets: &[f64], threshold: f64) -> Option<f64> {
    targets.iter().copied().filter(|t| (t - value).abs() <= threshold).min_by(|a, b| (a - value).abs().total_cmp(&(b - value).abs()))
}

// -- Move and trim -------------------------------------------------------------------------------------------

/// Moves clip `id` so that it starts at `new_start` (never before 0), keeping its length, onto `target_track`
/// (an index; `None` keeps its track). A move to another track needs a compatible, unlocked track.
pub fn move_clip(tl: &mut Timeline, id: &str, new_start: f64, target_track: Option<usize>) -> bool {
    let Some((ti, ci)) = tl.locate(id) else { return false };
    if !unlocked(tl, ti) {
        return false;
    }
    let new_start = frame(new_start).max(0.0);
    let len = tl.tracks[ti].clips[ci].len();
    let dest = match target_track {
        Some(t) if t != ti => {
            if !unlocked(tl, t) || !tl.tracks[t].track_kind().accepts_from(tl.tracks[ti].track_kind()) {
                None
            } else {
                Some(t)
            }
        }
        _ => None,
    };
    let old_start = tl.tracks[ti].clips[ci].start_frame;
    let mut clip = if dest.is_some() { tl.tracks[ti].clips.remove(ci) } else { tl.tracks[ti].clips[ci].clone() };
    clip.start_frame = new_start;
    clip.end_frame = new_start + len;
    match dest {
        Some(t) => {
            clip.track_id = tl.tracks[t].id.clone();
            tl.tracks[t].clips.push(clip);
            true
        }
        None => {
            let changed = old_start != new_start;
            tl.tracks[ti].clips[ci] = clip;
            changed
        }
    }
}

/// Trims the left edge of clip `id` to `new_start`: the clip keeps at least one frame, and the in-point moves with
/// the edge. A media clip cannot start before its source does.
pub fn trim_left(tl: &mut Timeline, id: &str, new_start: f64) -> bool {
    let Some((ti, ci)) = tl.locate(id) else { return false };
    if !unlocked(tl, ti) {
        return false;
    }
    let c = &mut tl.tracks[ti].clips[ci];
    let lower = if c.text.is_some() { 0.0 } else { (c.start_frame - c.in_point).max(0.0) };
    let ns = frame(new_start).clamp(lower, c.end_frame - 1.0);
    if ns == c.start_frame {
        return false;
    }
    c.in_point = (c.in_point + (ns - c.start_frame)).max(0.0);
    c.start_frame = ns;
    true
}

/// Trims the right edge of clip `id` to `new_end` (at least one frame after the start); the out-point moves with it.
pub fn trim_right(tl: &mut Timeline, id: &str, new_end: f64) -> bool {
    let Some((ti, ci)) = tl.locate(id) else { return false };
    if !unlocked(tl, ti) {
        return false;
    }
    let c = &mut tl.tracks[ti].clips[ci];
    let ne = frame(new_end).max(c.start_frame + 1.0);
    if ne == c.end_frame {
        return false;
    }
    c.out_point += ne - c.end_frame;
    c.end_frame = ne;
    true
}

/// Sets the start of clip `id`, keeping its length (the inspector's « Start »).
pub fn set_start(tl: &mut Timeline, id: &str, start: f64) -> bool {
    match tl.locate(id) {
        Some((ti, _)) if unlocked(tl, ti) => move_clip(tl, id, start, None),
        _ => false,
    }
}

/// Sets the length of clip `id` (the inspector's « Duration »): the end moves, the out-point with it.
pub fn set_length(tl: &mut Timeline, id: &str, len: f64) -> bool {
    let Some(c) = tl.clip(id) else { return false };
    let end = c.start_frame + frame(len).max(1.0);
    trim_right(tl, id, end)
}

// -- Split, delete, duplicate ------------------------------------------------------------------------------

/// Splits clip `id` at timeline frame `at` (strictly inside it). The left half keeps the id; the right half gets
/// `new_id`. The left half loses its fade-out and the right half its fade-in (they now meet at the cut).
/// Returns the right half's id.
pub fn split_at(tl: &mut Timeline, id: &str, at: f64, new_id: &str) -> Option<String> {
    let (ti, ci) = tl.locate(id)?;
    if !unlocked(tl, ti) {
        return None;
    }
    let at = frame(at);
    let c = &tl.tracks[ti].clips[ci];
    if at <= c.start_frame || at >= c.end_frame {
        return None;
    }
    let off = c.in_point + (at - c.start_frame);
    let mut left = c.clone();
    let mut right = c.clone();
    left.end_frame = at;
    left.out_point = off;
    left.fade_out = None;
    right.id = new_id.to_string();
    right.start_frame = at;
    right.in_point = off;
    right.fade_in = None;
    tl.tracks[ti].clips[ci] = left;
    tl.tracks[ti].clips.insert(ci + 1, right);
    Some(new_id.to_string())
}

/// Deletes clip `id`; `true` when it existed (and its track is unlocked).
pub fn delete_clip(tl: &mut Timeline, id: &str) -> bool {
    match tl.locate(id) {
        Some((ti, ci)) if unlocked(tl, ti) => {
            tl.tracks[ti].clips.remove(ci);
            true
        }
        _ => false,
    }
}

/// Deletes clip `id` and closes the gap: the clips of its track that start at or after its end move left by its
/// length.
pub fn ripple_delete(tl: &mut Timeline, id: &str) -> bool {
    let Some((ti, ci)) = tl.locate(id) else { return false };
    if !unlocked(tl, ti) {
        return false;
    }
    let gone = tl.tracks[ti].clips.remove(ci);
    let len = gone.len();
    for c in tl.tracks[ti].clips.iter_mut().filter(|c| c.start_frame >= gone.end_frame) {
        c.start_frame -= len;
        c.end_frame -= len;
    }
    true
}

/// Duplicates clip `id` right after itself on its track; returns the copy's id.
pub fn duplicate_clip(tl: &mut Timeline, id: &str, new_id: &str) -> Option<String> {
    let (ti, ci) = tl.locate(id)?;
    if !unlocked(tl, ti) {
        return None;
    }
    let mut copy = tl.tracks[ti].clips[ci].clone();
    let len = copy.len();
    copy.id = new_id.to_string();
    copy.start_frame = copy.end_frame;
    copy.end_frame += len;
    tl.tracks[ti].clips.push(copy);
    Some(new_id.to_string())
}

// -- Adding --------------------------------------------------------------------------------------------------

/// Appends a track of `kind` named `name`; returns its id.
pub fn add_track(tl: &mut Timeline, kind: TrackKind, name: &str, ids: &mut IdGen) -> String {
    let id = ids.uuid();
    tl.tracks.push(Track::new(&id, kind, name));
    id
}

/// The first frame at or after `start` where a clip of `len` frames fits on `track` without overlapping.
pub fn first_free_start(track: &Track, start: f64, len: f64) -> f64 {
    let mut s = start.max(0.0);
    loop {
        match track.clips.iter().find(|c| c.start_frame < s + len && c.end_frame > s) {
            Some(c) => s = c.end_frame,
            None => return s,
        }
    }
}

/// Adds a title clip of `len` frames at `start` on the last subtitle track (created, appended on top, when there
/// is none). Returns the clip's id.
pub fn add_text_clip(tl: &mut Timeline, start: f64, len: f64, content: &str, track_name: &str, ids: &mut IdGen) -> String {
    let ti = match tl.tracks.iter().rposition(|t| t.track_kind() == TrackKind::Subtitle && !t.locked) {
        Some(i) => i,
        None => {
            add_track(tl, TrackKind::Subtitle, track_name, ids);
            tl.tracks.len() - 1
        }
    };
    let id = ids.uuid();
    let len = frame(len).max(1.0);
    let mut clip = Clip::media(&id, "", &tl.tracks[ti].id, frame(start).max(0.0), len);
    clip.text = Some(ClipText::titled(content));
    tl.tracks[ti].clips.push(clip);
    id
}

/// Adds a clip of media `media_id` (`len` frames of it) at `start` on the first unlocked track of the media's
/// kind (`audio` or video), after any clip already there; creates the track when there is none. Returns the id.
pub fn add_media_clip(tl: &mut Timeline, media_id: &str, audio: bool, start: f64, len: f64, track_name: &str, ids: &mut IdGen) -> String {
    let kind = if audio { TrackKind::Audio } else { TrackKind::Video };
    let ti = match tl.tracks.iter().position(|t| t.track_kind() == kind && !t.locked) {
        Some(i) => i,
        None => {
            add_track(tl, kind, track_name, ids);
            tl.tracks.len() - 1
        }
    };
    let id = ids.uuid();
    let len = frame(len).max(1.0);
    let s = first_free_start(&tl.tracks[ti], frame(start), len);
    let track_id = tl.tracks[ti].id.clone();
    tl.tracks[ti].clips.push(Clip::media(&id, media_id, &track_id, s, len));
    id
}

// -- Transitions ---------------------------------------------------------------------------------------------

/// Crossfades clip `id` into the next clip of its track (the one that starts after it): the next clip moves left
/// to overlap by up to 0.6 s, the outgoing clip fades out and the incoming one fades in over the overlap.
pub fn add_crossfade(tl: &mut Timeline, id: &str, fps: f64) -> bool {
    let Some((ti, _)) = tl.locate(id) else { return false };
    if !unlocked(tl, ti) {
        return false;
    }
    let track = &mut tl.tracks[ti];
    let mut order: Vec<usize> = (0..track.clips.len()).collect();
    order.sort_by(|a, b| track.clips[*a].start_frame.total_cmp(&track.clips[*b].start_frame));
    let Some(pos) = order.iter().position(|i| track.clips[*i].id == id) else { return false };
    let Some(&next_i) = order.get(pos + 1) else { return false };
    let cur_i = order[pos];
    let (cur_len, next_len) = (track.clips[cur_i].len(), track.clips[next_i].len());
    let dur = frame(fps * 0.6).min(cur_len).min(next_len).max(2.0);
    let shift = track.clips[next_i].start_frame - (track.clips[cur_i].end_frame - dur);
    track.clips[cur_i].fade_out = Some(dur);
    let next = &mut track.clips[next_i];
    next.start_frame -= shift;
    next.end_frame -= shift;
    next.fade_in = Some(dur);
    true
}

/// The opacity multiplier (0..=1) of clip `c` at `frame` from its fade-in and fade-out ramps.
pub fn fade_multiplier(c: &Clip, frame: f64) -> f64 {
    let mut m = 1.0;
    let fi = c.fade_in.unwrap_or(0.0);
    let fo = c.fade_out.unwrap_or(0.0);
    if fi > 0.0 && frame < c.start_frame + fi {
        m *= ((frame - c.start_frame) / fi).max(0.0);
    }
    if fo > 0.0 && frame > c.end_frame - fo {
        m *= ((c.end_frame - frame) / fo).max(0.0);
    }
    m.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_tracks() -> Timeline {
        let mut tl = Timeline::default();
        let mut v = Track::new("v1", TrackKind::Video, "Video");
        v.clips.push(Clip::media("a", "m1", "v1", 10.0, 50.0));
        v.clips.push(Clip::media("b", "m1", "v1", 100.0, 40.0));
        let mut v2 = Track::new("v2", TrackKind::Video, "Video 2");
        v2.clips.push(Clip::media("c", "m2", "v2", 0.0, 20.0));
        let a = Track::new("a1", TrackKind::Audio, "Audio");
        tl.tracks = vec![v, v2, a];
        tl
    }

    #[test]
    fn a_move_keeps_the_length_and_stops_at_zero() {
        let mut tl = two_tracks();
        assert!(move_clip(&mut tl, "a", 30.0, None));
        let c = tl.clip("a").unwrap();
        assert_eq!((c.start_frame, c.end_frame), (30.0, 80.0));
        assert!(move_clip(&mut tl, "a", -500.0, None));
        let c = tl.clip("a").unwrap();
        assert_eq!((c.start_frame, c.end_frame), (0.0, 50.0));
        assert!(!move_clip(&mut tl, "a", 0.0, None), "no change, no edit");
        assert!(!move_clip(&mut tl, "nope", 0.0, None));
    }

    #[test]
    fn a_move_changes_track_only_to_a_compatible_unlocked_one() {
        let mut tl = two_tracks();
        assert!(move_clip(&mut tl, "a", 10.0, Some(1)));
        assert_eq!(tl.track_of("a").unwrap().id, "v2");
        assert_eq!(tl.clip("a").unwrap().track_id, "v2");
        // Not onto an audio track.
        move_clip(&mut tl, "a", 20.0, Some(2));
        assert_eq!(tl.track_of("a").unwrap().id, "v2");
        // Not onto a locked one.
        tl.tracks[0].locked = true;
        move_clip(&mut tl, "a", 20.0, Some(0));
        assert_eq!(tl.track_of("a").unwrap().id, "v2");
        // A clip of a locked track does not move.
        assert!(!move_clip(&mut tl, "b", 5.0, None));
    }

    #[test]
    fn trimming_the_left_edge_moves_the_in_point() {
        let mut tl = two_tracks();
        tl.clip_mut("a").unwrap().in_point = 20.0;
        tl.clip_mut("a").unwrap().out_point = 70.0;
        assert!(trim_left(&mut tl, "a", 20.0));
        let c = tl.clip("a").unwrap();
        assert_eq!((c.start_frame, c.end_frame, c.in_point, c.out_point), (20.0, 60.0, 30.0, 70.0));
        // The edge can go back to frame 0 while there is source before it (in-point 30 at start 20).
        assert!(trim_left(&mut tl, "a", 0.0));
        let c = tl.clip("a").unwrap();
        assert_eq!((c.start_frame, c.in_point), (0.0, 10.0));
        // A media clip cannot start before its source does: `b` has in-point 0 and starts at 100.
        assert!(!trim_left(&mut tl, "b", 50.0));
        assert_eq!(tl.clip("b").unwrap().start_frame, 100.0);
        // At least one frame stays.
        assert!(trim_left(&mut tl, "a", 1000.0));
        let c = tl.clip("a").unwrap();
        assert_eq!(c.end_frame - c.start_frame, 1.0);
    }

    #[test]
    fn trimming_the_right_edge_moves_the_out_point() {
        let mut tl = two_tracks();
        assert!(trim_right(&mut tl, "a", 40.0));
        let c = tl.clip("a").unwrap();
        assert_eq!((c.end_frame, c.out_point), (40.0, 30.0));
        assert!(trim_right(&mut tl, "a", 0.0));
        assert_eq!(tl.clip("a").unwrap().end_frame, 11.0);
        assert!(!trim_right(&mut tl, "a", 11.0));
        assert!(set_length(&mut tl, "b", 10.0));
        assert_eq!(tl.clip("b").unwrap().end_frame, 110.0);
    }

    #[test]
    fn a_split_divides_the_source_offsets() {
        let mut tl = two_tracks();
        tl.clip_mut("a").unwrap().in_point = 5.0;
        tl.clip_mut("a").unwrap().out_point = 55.0;
        tl.clip_mut("a").unwrap().fade_in = Some(4.0);
        tl.clip_mut("a").unwrap().fade_out = Some(6.0);
        assert_eq!(split_at(&mut tl, "a", 30.0, "a2").as_deref(), Some("a2"));
        let (l, r) = (tl.clip("a").unwrap(), tl.clip("a2").unwrap());
        assert_eq!((l.start_frame, l.end_frame, l.in_point, l.out_point), (10.0, 30.0, 5.0, 25.0));
        assert_eq!((r.start_frame, r.end_frame, r.in_point, r.out_point), (30.0, 60.0, 25.0, 55.0));
        assert_eq!((l.fade_in, l.fade_out, r.fade_in, r.fade_out), (Some(4.0), None, None, Some(6.0)));
        // The halves stay in order on the track.
        assert_eq!(tl.tracks[0].clips.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["a", "a2", "b"]);
        // Splitting on an edge or outside does nothing.
        assert!(split_at(&mut tl, "a", 10.0, "x").is_none());
        assert!(split_at(&mut tl, "a", 30.0, "x").is_none());
        assert!(split_at(&mut tl, "a2", 500.0, "x").is_none());
    }

    #[test]
    fn delete_and_ripple_delete() {
        let mut tl = two_tracks();
        assert!(delete_clip(&mut tl, "a"));
        assert!(tl.clip("a").is_none());
        assert_eq!(tl.clip("b").unwrap().start_frame, 100.0);
        let mut tl = two_tracks();
        assert!(ripple_delete(&mut tl, "a"));
        let b = tl.clip("b").unwrap();
        assert_eq!((b.start_frame, b.end_frame), (50.0, 90.0));
        // Other tracks do not move.
        assert_eq!(tl.clip("c").unwrap().start_frame, 0.0);
        assert!(!delete_clip(&mut tl, "a"));
    }

    #[test]
    fn duplicate_puts_the_copy_after_the_original() {
        let mut tl = two_tracks();
        assert_eq!(duplicate_clip(&mut tl, "a", "a-copy").as_deref(), Some("a-copy"));
        let c = tl.clip("a-copy").unwrap();
        assert_eq!((c.start_frame, c.end_frame, c.media_id.as_str()), (60.0, 110.0, "m1"));
    }

    #[test]
    fn text_clips_go_on_the_last_subtitle_track() {
        let mut tl = two_tracks();
        let mut ids = IdGen::new(1);
        let t1 = add_text_clip(&mut tl, 5.0, 75.0, "Hello", "Titles", &mut ids);
        assert_eq!(tl.tracks.len(), 4);
        assert_eq!(tl.tracks[3].track_kind(), TrackKind::Subtitle);
        let t2 = add_text_clip(&mut tl, 90.0, 75.0, "World", "Titles", &mut ids);
        assert_eq!(tl.tracks.len(), 4, "the subtitle track is reused");
        assert_ne!(t1, t2);
        let c = tl.clip(&t1).unwrap();
        assert_eq!((c.start_frame, c.end_frame, c.text.as_ref().unwrap().content.as_str()), (5.0, 80.0, "Hello"));
        assert_eq!(c.track_id, tl.tracks[3].id);
    }

    #[test]
    fn media_clips_find_a_free_slot_and_create_the_track() {
        let mut tl = Timeline::default();
        let mut ids = IdGen::new(7);
        let a = add_media_clip(&mut tl, "m1", false, 0.0, 100.0, "Video", &mut ids);
        let b = add_media_clip(&mut tl, "m2", false, 50.0, 100.0, "Video", &mut ids);
        assert_eq!(tl.tracks.len(), 1);
        assert_eq!(tl.clip(&a).unwrap().start_frame, 0.0);
        assert_eq!(tl.clip(&b).unwrap().start_frame, 100.0, "pushed after the overlapping clip");
        add_media_clip(&mut tl, "m3", true, 0.0, 10.0, "Audio", &mut ids);
        assert_eq!(tl.tracks.len(), 2);
        assert_eq!(tl.tracks[1].track_kind(), TrackKind::Audio);
    }

    #[test]
    fn a_crossfade_overlaps_the_next_clip() {
        let mut tl = two_tracks();
        assert!(add_crossfade(&mut tl, "a", 25.0));
        // 0.6 s at 25 fps = 15 frames; a ends at 60, b started at 100: b moves left by 100 - 45 = 55.
        let (a, b) = (tl.clip("a").unwrap().clone(), tl.clip("b").unwrap().clone());
        assert_eq!(a.fade_out, Some(15.0));
        assert_eq!((b.start_frame, b.end_frame, b.fade_in), (45.0, 85.0, Some(15.0)));
        // The last clip has no next one.
        assert!(!add_crossfade(&mut tl, "b", 25.0));
        // Mid-overlap the two fades sum to one.
        let f = 52.0;
        assert!((fade_multiplier(&a, f) + fade_multiplier(&b, f) - 1.0).abs() < 1e-9);
    }

    #[test]
    fn fades_ramp_at_the_edges() {
        let mut c = Clip::media("c", "m", "t", 100.0, 100.0);
        c.fade_in = Some(10.0);
        c.fade_out = Some(20.0);
        assert_eq!(fade_multiplier(&c, 100.0), 0.0);
        assert_eq!(fade_multiplier(&c, 105.0), 0.5);
        assert_eq!(fade_multiplier(&c, 150.0), 1.0);
        assert_eq!(fade_multiplier(&c, 190.0), 0.5);
    }

    #[test]
    fn snapping_picks_the_nearest_target_within_the_threshold() {
        let tl = two_tracks();
        let targets = snap_targets(&tl, 75.0, Some("a"));
        assert!(targets.contains(&75.0) && targets.contains(&100.0) && targets.contains(&0.0));
        assert!(!targets.contains(&60.0), "the dragged clip's own edges are not targets");
        assert_eq!(snap_to(98.0, &targets, 4.0), Some(100.0));
        assert_eq!(snap_to(90.0, &targets, 4.0), None);
        assert_eq!(snap_to(74.0, &targets, 4.0), Some(75.0));
    }
}
