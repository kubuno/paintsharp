//! The editing session of a video project: the document, the selection, the playhead and the undo history.
//!
//! The window owns one [`Editor`] and every control (timeline, monitor, media bin, inspector) reads and edits it.
//! Discrete commands take one undo step each. A drag (move, trim) is a gesture: [`Editor::begin_drag`] snapshots
//! the timeline, [`Editor::drag_to`] recomputes it from that snapshot (so the result never accumulates rounding
//! or snapping), and [`Editor::end_drag`] makes the whole gesture one undo step - or none if nothing changed.
//! Edits of one field of the inspector made one after the other are one step too (the web debounces its history
//! the same way).

use serde_json::Value;

use crate::edit;
use crate::ids::IdGen;
use crate::media::{MediaItem, MediaKind};
use crate::model::MotionComposition;
use crate::timeline::{Clip, Timeline, TrackKind, Transform};

/// How many undo steps are kept.
const HISTORY_LIMIT: usize = 100;

/// What a drag does to the clip it grabbed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragMode {
    Move,
    TrimLeft,
    TrimRight,
}

struct Drag {
    clip_id: String,
    mode: DragMode,
    base: Timeline,
    start: f64,
    end: f64,
    base_version: u64,
}

/// A state of the timeline in the history, with its version number.
#[derive(Clone)]
struct Snapshot {
    timeline: Timeline,
    version: u64,
}

/// The default composition of a project that has none (the server's: 1920 x 1080, 25 fps, 30 s).
pub fn default_composition() -> MotionComposition {
    MotionComposition { width: 1920, height: 1080, fps: 25.0, duration_frames: 750, sample_rate: 48000, channels: 2, color_space: "rec709".to_string() }
}

/// An editing session (see the module doc).
pub struct Editor {
    pub title: String,
    pub composition: MotionComposition,
    pub render_settings: Value,
    pub timeline: Timeline,
    pub media: Vec<MediaItem>,
    /// The keys of a `.kbmot` file this engine does not know (kept so a local save writes them back).
    pub file_extra: serde_json::Map<String, Value>,
    selection: Option<String>,
    playhead: f64,
    /// Whether dragged edges snap to the playhead, markers and other clips.
    pub snapping: bool,
    /// The frame the last drag snapped to (the timeline draws a guide there).
    pub snap_guide: Option<f64>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    version: u64,
    next_version: u64,
    saved_version: u64,
    drag: Option<Drag>,
    last_edit: Option<(String, &'static str)>,
    ids: IdGen,
}

impl Editor {
    /// A session over `timeline`. `seed` seeds the id generator (any number, the time for instance); a media
    /// that clips use but `media` does not list gets a placeholder entry so the bin shows every clip's source.
    pub fn new(title: &str, composition: MotionComposition, render_settings: Value, timeline: Timeline, mut media: Vec<MediaItem>, seed: u64) -> Editor {
        for id in timeline.media_ids() {
            if !media.iter().any(|m| m.id == id) {
                let audio = timeline.tracks.iter().any(|t| t.track_kind() == TrackKind::Audio && t.clips.iter().any(|c| c.media_id == id));
                media.push(MediaItem::placeholder(&id, if audio { MediaKind::Audio } else { MediaKind::Video }));
            }
        }
        Editor {
            title: title.to_string(),
            composition,
            render_settings,
            timeline,
            media,
            file_extra: serde_json::Map::new(),
            selection: None,
            playhead: 0.0,
            snapping: true,
            snap_guide: None,
            undo: Vec::new(),
            redo: Vec::new(),
            version: 0,
            next_version: 1,
            saved_version: 0,
            drag: None,
            last_edit: None,
            ids: IdGen::new(seed),
        }
    }

    // -- State -------------------------------------------------------------------------------------------------

    pub fn fps(&self) -> f64 {
        if self.composition.fps > 0.0 {
            self.composition.fps
        } else {
            25.0
        }
    }

    /// The length of the project in frames: the composition's, or the end of the last clip if it is later.
    pub fn duration_frames(&self) -> f64 {
        f64::from(self.composition.duration_frames).max(self.timeline.end_frame())
    }

    /// The version number of the current state (changes with every edit, and back with undo).
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Marks the state of version `version` as the saved one (a save that ran while the user kept editing).
    pub fn mark_saved_at(&mut self, version: u64) {
        self.saved_version = version;
    }

    pub fn is_dirty(&self) -> bool {
        self.version != self.saved_version
    }

    /// Marks the current state as saved.
    pub fn mark_saved(&mut self) {
        self.saved_version = self.version;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn selection(&self) -> Option<&str> {
        self.selection.as_deref()
    }

    pub fn selected_clip(&self) -> Option<&Clip> {
        self.selection.as_deref().and_then(|id| self.timeline.clip(id))
    }

    pub fn select(&mut self, id: Option<&str>) {
        self.selection = id.filter(|id| self.timeline.clip(id).is_some()).map(str::to_string);
    }

    /// The playhead, in (fractional) frames.
    pub fn playhead(&self) -> f64 {
        self.playhead
    }

    /// The frame under the playhead.
    pub fn frame(&self) -> f64 {
        self.playhead.floor()
    }

    pub fn set_playhead(&mut self, frame: f64) {
        self.playhead = frame.clamp(0.0, self.duration_frames());
    }

    pub fn step(&mut self, frames: f64) {
        self.set_playhead(self.frame() + frames);
    }

    /// The media `id` of the bin.
    pub fn media_item(&self, id: &str) -> Option<&MediaItem> {
        self.media.iter().find(|m| m.id == id)
    }

    // -- History -----------------------------------------------------------------------------------------------

    fn push_history(&mut self, before: Snapshot) {
        self.undo.push(before);
        if self.undo.len() > HISTORY_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Runs `f` on the timeline as ONE undo step when it reports a change.
    fn edit<R>(&mut self, f: impl FnOnce(&mut Timeline, &mut IdGen) -> (bool, R)) -> R {
        self.last_edit = None;
        let before = Snapshot { timeline: self.timeline.clone(), version: self.version };
        let (changed, r) = f(&mut self.timeline, &mut self.ids);
        if changed {
            self.push_history(before);
            self.version = self.next_version;
            self.next_version += 1;
        }
        r
    }

    pub fn undo(&mut self) -> bool {
        self.cancel_drag();
        self.last_edit = None;
        let Some(prev) = self.undo.pop() else { return false };
        self.redo.push(Snapshot { timeline: std::mem::replace(&mut self.timeline, prev.timeline), version: self.version });
        self.version = prev.version;
        self.reselect();
        true
    }

    pub fn redo(&mut self) -> bool {
        self.cancel_drag();
        self.last_edit = None;
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(Snapshot { timeline: std::mem::replace(&mut self.timeline, next.timeline), version: self.version });
        self.version = next.version;
        self.reselect();
        true
    }

    fn reselect(&mut self) {
        if self.selection.as_deref().is_some_and(|id| self.timeline.clip(id).is_none()) {
            self.selection = None;
        }
        self.playhead = self.playhead.min(self.duration_frames());
    }

    // -- Commands ----------------------------------------------------------------------------------------------

    /// Splits the selected clip at the playhead; the right half becomes the selection.
    pub fn split_at_playhead(&mut self) -> bool {
        let Some(id) = self.selection.clone() else { return false };
        let at = self.playhead.round();
        let right = self.edit(|tl, ids| {
            let new_id = ids.uuid();
            let r = edit::split_at(tl, &id, at, &new_id);
            (r.is_some(), r)
        });
        match right {
            Some(r) => {
                self.selection = Some(r);
                true
            }
            None => false,
        }
    }

    /// Deletes the selected clip (and closes the gap with `ripple`).
    pub fn delete_selected(&mut self, ripple: bool) -> bool {
        let Some(id) = self.selection.clone() else { return false };
        let done = self.edit(|tl, _| {
            let d = if ripple { edit::ripple_delete(tl, &id) } else { edit::delete_clip(tl, &id) };
            (d, d)
        });
        if done {
            self.selection = None;
        }
        done
    }

    pub fn duplicate_selected(&mut self) -> bool {
        let Some(id) = self.selection.clone() else { return false };
        let copy = self.edit(|tl, ids| {
            let new_id = ids.uuid();
            let r = edit::duplicate_clip(tl, &id, &new_id);
            (r.is_some(), r)
        });
        match copy {
            Some(c) => {
                self.selection = Some(c);
                true
            }
            None => false,
        }
    }

    pub fn crossfade_selected(&mut self) -> bool {
        let Some(id) = self.selection.clone() else { return false };
        let fps = self.fps();
        self.edit(|tl, _| {
            let d = edit::add_crossfade(tl, &id, fps);
            (d, d)
        })
    }

    /// Adds a title clip of 3 s at the playhead and selects it.
    pub fn add_text(&mut self, content: &str, track_name: &str) -> String {
        let (start, len) = (self.playhead.round(), (self.fps() * 3.0).round());
        let id = self.edit(|tl, ids| {
            let id = edit::add_text_clip(tl, start, len, content, track_name, ids);
            (true, id)
        });
        self.selection = Some(id.clone());
        id
    }

    pub fn add_track(&mut self, kind: TrackKind, name: &str) {
        self.edit(|tl, ids| {
            edit::add_track(tl, kind, name, ids);
            (true, ())
        });
    }

    /// Adds clip of bin media `media_id` at the playhead (5 s when the media's length is unknown) and selects it.
    pub fn add_media(&mut self, media_id: &str, track_names: (&str, &str)) -> Option<String> {
        let item = self.media_item(media_id)?;
        let audio = item.kind() == MediaKind::Audio;
        let len = item.duration_seconds().map_or(self.fps() * 5.0, |s| crate::time::seconds_to_frames(s, self.fps())).max(1.0);
        let start = self.playhead.round();
        let name = if audio { track_names.1 } else { track_names.0 };
        let id = self.edit(|tl, ids| {
            let id = edit::add_media_clip(tl, media_id, audio, start, len, name, ids);
            (true, id)
        });
        self.selection = Some(id.clone());
        Some(id)
    }

    pub fn set_track_flag(&mut self, track: usize, muted: Option<bool>, locked: Option<bool>) -> bool {
        self.edit(|tl, _| {
            let Some(t) = tl.tracks.get_mut(track) else { return (false, false) };
            let before = (t.muted, t.locked);
            if let Some(m) = muted {
                t.muted = m;
            }
            if let Some(l) = locked {
                t.locked = l;
            }
            let changed = before != (t.muted, t.locked);
            (changed, changed)
        })
    }

    pub fn reset_transform_selected(&mut self) -> bool {
        self.update_selected("transform-reset", |c| {
            if c.transform.is_some() {
                c.transform = Some(Transform::default());
            }
        })
    }

    /// Edits the selected clip with `f` (the inspector). Consecutive edits of the same `field` of the same clip
    /// are one undo step. Locked tracks refuse. Returns whether the clip changed.
    pub fn update_selected(&mut self, field: &'static str, f: impl FnOnce(&mut Clip)) -> bool {
        let Some(id) = self.selection.clone() else { return false };
        let Some(track) = self.timeline.track_of(&id) else { return false };
        if track.locked {
            return false;
        }
        let Some(current) = self.timeline.clip(&id) else { return false };
        let mut candidate = current.clone();
        f(&mut candidate);
        if &candidate == current {
            return false;
        }
        let same = self.last_edit.as_ref().is_some_and(|(i, fld)| *i == id && *fld == field);
        if !same {
            let before = Snapshot { timeline: self.timeline.clone(), version: self.version };
            self.push_history(before);
            self.version = self.next_version;
            self.next_version += 1;
        } else {
            // Still the same step: the document is new, so it is dirty relative to the save point.
            self.redo.clear();
            if self.version == self.saved_version {
                self.version = self.next_version;
                self.next_version += 1;
            }
        }
        if let Some(c) = self.timeline.clip_mut(&id) {
            *c = candidate;
        }
        self.last_edit = Some((id, field));
        true
    }

    /// The inspector's « Start »: moves the selected clip, keeping its length.
    pub fn set_selected_start(&mut self, start: f64) -> bool {
        self.update_selected("start", |c| {
            let len = c.len();
            c.start_frame = start.round().max(0.0);
            c.end_frame = c.start_frame + len;
        })
    }

    /// The inspector's « Duration »: changes the end of the selected clip (and its out-point with it).
    pub fn set_selected_length(&mut self, len: f64) -> bool {
        self.update_selected("length", |c| {
            let end = c.start_frame + len.round().max(1.0);
            c.out_point += end - c.end_frame;
            c.end_frame = end;
        })
    }

    // -- Drag gestures -----------------------------------------------------------------------------------------

    /// Starts dragging clip `id` (selecting it). A clip of a locked track cannot be dragged.
    pub fn begin_drag(&mut self, id: &str, mode: DragMode) -> bool {
        self.cancel_drag();
        let Some(clip) = self.timeline.clip(id) else { return false };
        if self.timeline.track_of(id).is_none_or(|t| t.locked) {
            return false;
        }
        self.drag = Some(Drag { clip_id: id.to_string(), mode, base: self.timeline.clone(), start: clip.start_frame, end: clip.end_frame, base_version: self.version });
        self.selection = Some(id.to_string());
        true
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Applies the drag `delta` frames from where it began; a move may also go to track `target_track`.
    /// `threshold` is the snapping distance in frames.
    pub fn drag_to(&mut self, delta: f64, target_track: Option<usize>, threshold: f64) {
        let Some(d) = &self.drag else { return };
        let mut tl = d.base.clone();
        let targets = if self.snapping { edit::snap_targets(&tl, self.playhead, Some(&d.clip_id)) } else { Vec::new() };
        let mut guide = None;
        let delta = delta.round();
        match d.mode {
            DragMode::Move => {
                let mut start = d.start + delta;
                let len = d.end - d.start;
                let near_start = edit::snap_to(start, &targets, threshold);
                let near_end = edit::snap_to(start + len, &targets, threshold);
                match (near_start, near_end) {
                    (Some(s), Some(e)) if (e - (start + len)).abs() < (s - start).abs() => {
                        start = e - len;
                        guide = Some(e);
                    }
                    (Some(s), _) => {
                        start = s;
                        guide = Some(s);
                    }
                    (None, Some(e)) => {
                        start = e - len;
                        guide = Some(e);
                    }
                    (None, None) => {}
                }
                edit::move_clip(&mut tl, &d.clip_id, start, target_track);
            }
            DragMode::TrimLeft => {
                let mut s = d.start + delta;
                if let Some(t) = edit::snap_to(s, &targets, threshold) {
                    s = t;
                    guide = Some(t);
                }
                edit::trim_left(&mut tl, &d.clip_id, s);
            }
            DragMode::TrimRight => {
                let mut e = d.end + delta;
                if let Some(t) = edit::snap_to(e, &targets, threshold) {
                    e = t;
                    guide = Some(t);
                }
                edit::trim_right(&mut tl, &d.clip_id, e);
            }
        }
        self.timeline = tl;
        self.snap_guide = guide;
    }

    /// Ends the drag: one undo step when the timeline changed. Returns whether it did.
    pub fn end_drag(&mut self) -> bool {
        self.snap_guide = None;
        let Some(d) = self.drag.take() else { return false };
        if self.timeline == d.base {
            return false;
        }
        self.last_edit = None;
        self.push_history(Snapshot { timeline: d.base, version: d.base_version });
        self.version = self.next_version;
        self.next_version += 1;
        true
    }

    /// Abandons the drag, restoring the timeline.
    pub fn cancel_drag(&mut self) {
        self.snap_guide = None;
        if let Some(d) = self.drag.take() {
            self.timeline = d.base;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline::Track;

    fn editor() -> Editor {
        let mut tl = Timeline::default();
        let mut v = Track::new("v1", TrackKind::Video, "Video");
        v.clips.push(Clip::media("a", "m1", "v1", 10.0, 50.0));
        v.clips.push(Clip::media("b", "m1", "v1", 100.0, 40.0));
        tl.tracks.push(v);
        tl.tracks.push(Track::new("v2", TrackKind::Video, "Video 2"));
        let media = vec![MediaItem { original_name: "intro.mp4".into(), probe_data: serde_json::json!({ "duration": 4.0 }), ..MediaItem::placeholder("m1", MediaKind::Video) }];
        Editor::new("Test", default_composition(), Value::Null, tl, media, 5)
    }

    #[test]
    fn undo_redo_and_the_dirty_marker() {
        let mut e = editor();
        assert!(!e.is_dirty() && !e.can_undo());
        e.select(Some("a"));
        e.set_playhead(30.0);
        assert!(e.split_at_playhead());
        assert!(e.is_dirty() && e.can_undo());
        assert_eq!(e.timeline.clip_count(), 3);
        assert!(e.undo());
        assert_eq!(e.timeline.clip_count(), 2);
        assert!(!e.is_dirty(), "undone back to the saved state");
        assert!(e.can_redo());
        assert!(e.redo());
        assert_eq!(e.timeline.clip_count(), 3);
        assert!(e.is_dirty());
        e.mark_saved();
        assert!(!e.is_dirty());
        assert!(e.undo());
        assert!(e.is_dirty(), "undoing past the save point is a change");
        assert!(!e.can_undo());
    }

    #[test]
    fn a_new_edit_clears_the_redo_stack() {
        let mut e = editor();
        e.select(Some("b"));
        assert!(e.delete_selected(false));
        assert!(e.undo());
        assert!(e.can_redo());
        e.select(Some("b"));
        assert!(e.duplicate_selected());
        assert!(!e.can_redo());
    }

    #[test]
    fn a_drag_is_one_undo_step() {
        let mut e = editor();
        assert!(e.begin_drag("a", DragMode::Move));
        for d in [5.0, 12.0, 20.0, 31.0] {
            e.drag_to(d, None, 0.0);
        }
        assert_eq!(e.timeline.clip("a").unwrap().start_frame, 41.0);
        assert!(e.end_drag());
        assert!(e.undo());
        assert_eq!(e.timeline.clip("a").unwrap().start_frame, 10.0);
        assert!(!e.can_undo());
    }

    #[test]
    fn a_drag_that_goes_nowhere_leaves_no_step() {
        let mut e = editor();
        e.begin_drag("a", DragMode::Move);
        e.drag_to(7.0, None, 0.0);
        e.drag_to(0.0, None, 0.0);
        assert!(!e.end_drag());
        assert!(!e.can_undo() && !e.is_dirty());
        assert_eq!(e.selection(), Some("a"), "the grab selects the clip");
    }

    #[test]
    fn dragging_snaps_to_the_playhead_and_to_clip_edges() {
        let mut e = editor();
        e.set_playhead(80.0);
        e.begin_drag("a", DragMode::Move);
        // a spans 10..60: moving by 18 puts its start at 28 and its end at 78: the end is within 3 of the playhead 80.
        e.drag_to(18.0, None, 3.0);
        assert_eq!(e.timeline.clip("a").unwrap().end_frame, 80.0);
        assert_eq!(e.snap_guide, Some(80.0));
        // Snapping off: the plain position.
        e.snapping = false;
        e.drag_to(18.0, None, 3.0);
        assert_eq!(e.timeline.clip("a").unwrap().start_frame, 28.0);
        assert_eq!(e.snap_guide, None);
        e.end_drag();
        // The trimmed edge snaps to the next clip's start (100).
        e.snapping = true;
        e.begin_drag("a", DragMode::TrimRight);
        let end = e.timeline.clip("a").unwrap().end_frame;
        e.drag_to(100.0 - end - 2.0, None, 3.0);
        assert_eq!(e.timeline.clip("a").unwrap().end_frame, 100.0);
        e.end_drag();
    }

    #[test]
    fn a_trim_drag_recomputes_from_the_start_of_the_gesture() {
        let mut e = editor();
        e.snapping = false;
        e.begin_drag("a", DragMode::TrimLeft);
        e.drag_to(30.0, None, 0.0);
        let c = e.timeline.clip("a").unwrap();
        assert_eq!((c.start_frame, c.in_point), (40.0, 30.0));
        e.drag_to(-30.0, None, 0.0);
        assert_eq!(e.timeline.clip("a").unwrap().start_frame, 10.0, "cannot start before the source: in-point is 0");
        assert!(!e.end_drag(), "back where it began: no step");
        let mut e = editor();
        e.snapping = false;
        e.begin_drag("b", DragMode::TrimRight);
        e.drag_to(-10.0, None, 0.0);
        e.drag_to(-5.0, None, 0.0);
        assert_eq!(e.timeline.clip("b").unwrap().end_frame, 135.0);
        e.cancel_drag();
        assert_eq!(e.timeline.clip("b").unwrap().end_frame, 140.0);
    }

    #[test]
    fn a_drag_can_change_track() {
        let mut e = editor();
        e.snapping = false;
        e.begin_drag("a", DragMode::Move);
        e.drag_to(0.0, Some(1), 0.0);
        assert!(e.end_drag());
        assert_eq!(e.timeline.track_of("a").unwrap().id, "v2");
        assert!(e.undo());
        assert_eq!(e.timeline.track_of("a").unwrap().id, "v1");
    }

    #[test]
    fn locked_tracks_refuse_edits() {
        let mut e = editor();
        assert!(e.set_track_flag(0, None, Some(true)));
        assert!(!e.begin_drag("a", DragMode::Move));
        e.select(Some("a"));
        assert!(!e.delete_selected(false));
        assert!(!e.update_selected("start", |c| c.start_frame = 1.0));
        assert!(!e.set_track_flag(0, None, Some(true)), "no change, no step");
    }

    #[test]
    fn inspector_edits_of_one_field_make_one_step() {
        let mut e = editor();
        e.select(Some("a"));
        assert!(e.set_selected_start(12.0));
        assert!(e.set_selected_start(13.0));
        assert!(e.set_selected_start(14.0));
        assert_eq!(e.timeline.clip("a").unwrap().start_frame, 14.0);
        assert_eq!(e.timeline.clip("a").unwrap().end_frame, 64.0, "the length is kept");
        assert!(e.set_selected_length(20.0));
        assert_eq!(e.timeline.clip("a").unwrap().end_frame, 34.0);
        assert_eq!(e.timeline.clip("a").unwrap().out_point, 20.0);
        assert!(e.undo());
        assert_eq!(e.timeline.clip("a").unwrap().end_frame, 64.0);
        assert!(e.undo());
        assert_eq!(e.timeline.clip("a").unwrap().start_frame, 10.0);
        assert!(!e.can_undo());
        assert!(!e.set_selected_start(10.0), "no change");
    }

    #[test]
    fn editing_after_a_save_marks_the_session_dirty_even_within_one_step() {
        let mut e = editor();
        e.select(Some("a"));
        e.set_selected_start(12.0);
        e.mark_saved();
        e.set_selected_start(13.0);
        assert!(e.is_dirty());
    }

    #[test]
    fn adding_media_uses_its_duration_and_the_playhead() {
        let mut e = editor();
        e.set_playhead(200.0);
        let id = e.add_media("m1", ("Video", "Audio")).unwrap();
        let c = e.timeline.clip(&id).unwrap();
        assert_eq!((c.start_frame, c.end_frame), (200.0, 300.0), "4 s at 25 fps");
        assert_eq!(e.selection(), Some(id.as_str()));
        assert!(e.add_media("nope", ("Video", "Audio")).is_none());
        e.undo();
        assert!(e.timeline.clip(&id).is_none());
    }

    #[test]
    fn unlisted_media_get_a_bin_entry() {
        let mut tl = Timeline::default();
        let mut t = Track::new("t", TrackKind::Audio, "A");
        t.clips.push(Clip::media("c", "a1b2c3d4-0000", "t", 0.0, 10.0));
        tl.tracks.push(t);
        let e = Editor::new("T", default_composition(), Value::Null, tl, vec![], 1);
        assert_eq!(e.media.len(), 1);
        assert_eq!(e.media[0].kind(), MediaKind::Audio);
        assert_eq!(e.media[0].original_name, "a1b2c3d4");
    }

    #[test]
    fn the_playhead_stays_inside_the_project() {
        let mut e = editor();
        e.set_playhead(-5.0);
        assert_eq!(e.playhead(), 0.0);
        e.set_playhead(1e9);
        assert_eq!(e.playhead(), e.duration_frames());
        e.step(-1.0);
        assert_eq!(e.frame(), e.duration_frames() - 1.0);
    }

    #[test]
    fn adding_text_selects_it_and_undo_removes_the_track() {
        let mut e = editor();
        e.set_playhead(40.0);
        let id = e.add_text("Title", "Titles");
        assert_eq!(e.timeline.tracks.len(), 3);
        assert_eq!(e.selected_clip().unwrap().id, id);
        assert_eq!(e.selected_clip().unwrap().len(), 75.0);
        assert!(e.undo());
        assert_eq!(e.timeline.tracks.len(), 2);
        assert!(e.selection().is_none());
    }
}
