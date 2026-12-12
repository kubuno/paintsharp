//! The editing session of an animation: the document, the selection, the playhead, every operation of the
//! web editor (layers, keyframes, the stage gestures) and the undo / redo stack.
//!
//! No I/O and no clock: ids are derived from a caller-supplied seed.

use std::collections::BTreeSet;

use serde_json::json;

use crate::engine::{interpolate_num, interpolate_str};
use crate::layer::{ColorKey, Easing, Key, Layer, NumKey, Prop, Properties, TrackKey};
use crate::model::{AnimData, Keyframe};
use crate::scene::{handle_locals, layer_size, local_to_world, num_at, Pt, OPPOSITE};

/// How many undo steps are kept.
pub const UNDO_LIMIT: usize = 100;

/// What a new layer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewLayer {
    Rectangle,
    Ellipse,
    Text,
}

/// The state of a resize drag, captured on mouse down.
#[derive(Debug, Clone, PartialEq)]
pub struct ResizeStart {
    pub id: String,
    pub handle: usize,
    w: f64,
    h: f64,
    ax: f64,
    ay: f64,
    rot: f64,
    sx0: f64,
    sy0: f64,
    owx: f64,
    owy: f64,
}

/// The state of a rotation drag.
#[derive(Debug, Clone, PartialEq)]
pub struct RotateStart {
    pub id: String,
    centre: Pt,
    angle0: f64,
    rot0: f64,
}

/// The state of a move drag.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveStart {
    pub id: String,
    ox: f64,
    oy: f64,
}

/// An editing session (see the module doc).
#[derive(Debug, Clone)]
pub struct Editor {
    pub doc: Keyframe,
    /// The playhead.
    pub frame: f64,
    /// The selected layer.
    pub selected: Option<String>,
    /// The selected keyframes (ids).
    pub selected_keys: BTreeSet<String>,
    /// Record a keyframe on every change of a property.
    pub auto_key: bool,
    undo: Vec<AnimData>,
    redo: Vec<AnimData>,
    gesture: Option<AnimData>,
    dirty: bool,
    seed: u64,
    counter: u64,
}

impl Editor {
    pub fn new(doc: Keyframe, seed: u64) -> Self {
        Self {
            doc,
            frame: 0.0,
            selected: None,
            selected_keys: BTreeSet::new(),
            auto_key: false,
            undo: Vec::new(),
            redo: Vec::new(),
            gesture: None,
            dirty: false,
            seed,
            counter: 0,
        }
    }

    // -- Document ----------------------------------------------------------------

    pub fn anim(&self) -> &AnimData {
        &self.doc.anim_data
    }

    pub fn layers(&self) -> &[Layer] {
        &self.doc.anim_data.layers
    }

    pub fn layer(&self, id: &str) -> Option<&Layer> {
        self.layers().iter().find(|l| l.id == id)
    }

    pub fn selected_layer(&self) -> Option<&Layer> {
        self.selected.as_deref().and_then(|id| self.layer(id))
    }

    pub fn fps(&self) -> f64 {
        self.doc.summary.composition.fps.max(1.0)
    }

    /// The number of frames of the animation.
    pub fn duration(&self) -> f64 {
        f64::from(self.doc.summary.composition.duration_frames.max(1))
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// The document was saved.
    pub fn mark_saved(&mut self) {
        self.dirty = false;
    }

    fn next_id(&mut self, prefix: &str) -> String {
        self.counter += 1;
        format!("{prefix}-{:x}-{:x}", self.seed, self.counter)
    }

    // -- Undo / redo -------------------------------------------------------------

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn push_undo(&mut self, snap: AnimData) {
        self.undo.push(snap);
        if self.undo.len() > UNDO_LIMIT {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    /// Records the state before a one-shot edit (no-op during a gesture, which records once).
    fn checkpoint(&mut self) {
        if self.gesture.is_none() {
            let snap = self.doc.anim_data.clone();
            self.push_undo(snap);
        }
        self.dirty = true;
    }

    /// Starts a drag: every edit until [`Editor::end_gesture`] is one undo step.
    pub fn begin_gesture(&mut self) {
        if self.gesture.is_none() {
            self.gesture = Some(self.doc.anim_data.clone());
        }
    }

    /// Ends the drag; nothing is recorded if nothing changed.
    pub fn end_gesture(&mut self) {
        if let Some(before) = self.gesture.take() {
            if before != self.doc.anim_data {
                self.push_undo(before);
                self.dirty = true;
            }
        }
    }

    pub fn undo(&mut self) -> bool {
        self.end_gesture();
        let Some(prev) = self.undo.pop() else { return false };
        let now = std::mem::replace(&mut self.doc.anim_data, prev);
        self.redo.push(now);
        self.dirty = true;
        self.fix_selection();
        true
    }

    pub fn redo(&mut self) -> bool {
        self.end_gesture();
        let Some(next) = self.redo.pop() else { return false };
        let now = std::mem::replace(&mut self.doc.anim_data, next);
        self.undo.push(now);
        self.dirty = true;
        self.fix_selection();
        true
    }

    /// Drops a selection that no longer exists.
    fn fix_selection(&mut self) {
        if let Some(id) = self.selected.clone() {
            if self.layer(&id).is_none() {
                self.selected = None;
            }
        }
        let live: BTreeSet<String> = self.all_key_ids();
        self.selected_keys.retain(|k| live.contains(k));
    }

    fn all_key_ids(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for l in self.layers() {
            for_each_track(&l.properties, |_, ids| out.extend(ids));
        }
        out
    }

    fn layer_mut(&mut self, id: &str) -> Option<&mut Layer> {
        self.doc.anim_data.layers.iter_mut().find(|l| l.id == id)
    }

    // -- Playhead ----------------------------------------------------------------

    pub fn set_frame(&mut self, frame: f64) {
        self.frame = frame.round().clamp(0.0, self.duration() - 1.0);
    }

    /// Advances the playhead by `n` frames; at the end it wraps when `looping`, else stays on the last frame.
    /// Returns whether it is still running.
    pub fn advance(&mut self, n: i64, looping: bool) -> bool {
        let next = self.frame + n as f64;
        if next >= self.duration() {
            if looping {
                self.frame = 0.0;
                return true;
            }
            self.frame = self.duration() - 1.0;
            return false;
        }
        self.frame = next.max(0.0);
        true
    }

    // -- Selection ---------------------------------------------------------------

    pub fn select_layer(&mut self, id: Option<&str>) {
        self.selected = id.filter(|i| self.layer(i).is_some()).map(str::to_string);
        self.selected_keys.clear();
    }

    pub fn select_key(&mut self, id: &str, multi: bool) {
        if multi {
            if !self.selected_keys.remove(id) {
                self.selected_keys.insert(id.to_string());
            }
        } else {
            self.selected_keys = BTreeSet::from([id.to_string()]);
        }
    }

    // -- Layers ------------------------------------------------------------------

    /// Adds a layer at the top, centred on the stage point `(x, y)`, and selects it.
    pub fn add_layer(&mut self, kind: NewLayer, x: f64, y: f64, text: &str, name: &str) -> String {
        self.checkpoint();
        let id = self.next_id("layer");
        let out = self.duration();
        let mut p = Properties::default();
        let (ltype, data) = match kind {
            NewLayer::Rectangle | NewLayer::Ellipse => {
                p.position_x = Prop::constant(x - 60.0);
                p.position_y = Prop::constant(y - 60.0);
                p.fill_color = Some(Prop::constant("#4a90e8".into()));
                p.stroke_width = Some(Prop::constant(0.0));
                p.stroke_color = Some(Prop::constant("transparent".into()));
                let shape = if kind == NewLayer::Ellipse { "ellipse" } else { "rect" };
                ("shape", json!({ "type": "shape", "shape": shape, "width": 120, "height": 120, "cornerRadius": 0 }))
            }
            NewLayer::Text => {
                p.position_x = Prop::constant(x);
                p.position_y = Prop::constant(y);
                p.fill_color = Some(Prop::constant("#ffffff".into()));
                p.font_size = Some(Prop::constant(48.0));
                ("text", json!({ "type": "text", "content": text, "fontSize": 48, "fontFamily": "Inter", "fontWeight": 700, "textAlign": "left" }))
            }
        };
        self.doc.anim_data.layers.insert(
            0,
            Layer {
                id: id.clone(),
                kind: ltype.into(),
                name: name.into(),
                parent_id: None,
                in_point: 0.0,
                out_point: out,
                solo: false,
                locked: false,
                visible: true,
                blend_mode: "normal".into(),
                data,
                effects: vec![],
                properties: p,
                extra: Default::default(),
            },
        );
        self.select_layer(Some(&id));
        id
    }

    pub fn delete_layer(&mut self, id: &str) {
        if self.layer(id).is_none() {
            return;
        }
        self.checkpoint();
        self.doc.anim_data.layers.retain(|l| l.id != id);
        self.fix_selection();
    }

    pub fn duplicate_layer(&mut self, id: &str) -> Option<String> {
        let idx = self.layers().iter().position(|l| l.id == id)?;
        self.checkpoint();
        let new_id = self.next_id("layer");
        let mut copy = self.doc.anim_data.layers[idx].clone();
        copy.id = new_id.clone();
        copy.name = format!("{} copy", copy.name);
        // Fresh keyframe ids, so selecting a key of the copy never selects the original's.
        let (seed, base) = (self.seed, self.counter);
        let mut n = 0_u64;
        for_each_key_mut(&mut copy.properties, |k| {
            n += 1;
            k.0 = format!("kf-{seed:x}-{base:x}-{n:x}");
        });
        self.counter += 1;
        self.doc.anim_data.layers.insert(idx, copy);
        self.select_layer(Some(&new_id));
        Some(new_id)
    }

    /// Moves a layer one step up (`-1`, towards the front) or down (`1`).
    pub fn move_layer(&mut self, id: &str, dir: i32) {
        let Some(i) = self.layers().iter().position(|l| l.id == id) else { return };
        let j = i as i64 + i64::from(dir);
        if j < 0 || j as usize >= self.layers().len() {
            return;
        }
        self.checkpoint();
        self.doc.anim_data.layers.swap(i, j as usize);
    }

    pub fn toggle_visible(&mut self, id: &str) {
        if self.layer(id).is_some() {
            self.checkpoint();
            if let Some(l) = self.layer_mut(id) {
                l.visible = !l.visible;
            }
        }
    }

    pub fn toggle_locked(&mut self, id: &str) {
        if self.layer(id).is_some() {
            self.checkpoint();
            if let Some(l) = self.layer_mut(id) {
                l.locked = !l.locked;
            }
        }
    }

    pub fn rename_layer(&mut self, id: &str, name: &str) {
        if self.layer(id).is_some_and(|l| l.name != name) {
            self.checkpoint();
            if let Some(l) = self.layer_mut(id) {
                l.name = name.to_string();
            }
        }
    }

    // -- Properties --------------------------------------------------------------

    /// Writes a numeric property at the playhead: a keyframe when the property is animated or auto-key is on,
    /// else its static value (the web's drag semantics).
    pub fn set_num(&mut self, id: &str, key: NumKey, value: f64) {
        self.set_nums(id, &[(key, value)]);
    }

    /// Writes several numeric properties as one step.
    pub fn set_nums(&mut self, id: &str, values: &[(NumKey, f64)]) {
        if self.layer(id).is_none() {
            return;
        }
        let frame = self.frame;
        let auto = self.auto_key;
        let ids: Vec<String> = values.iter().map(|_| self.next_id("kf")).collect();
        self.checkpoint();
        if let Some(l) = self.layer_mut(id) {
            for ((key, v), kid) in values.iter().zip(ids) {
                write_num(&mut l.properties, *key, *v, frame, auto, kid);
            }
        }
    }

    /// Writes a colour property (same semantics as [`Editor::set_num`]).
    pub fn set_color(&mut self, id: &str, key: ColorKey, value: &str) {
        if self.layer(id).is_none() {
            return;
        }
        let frame = self.frame;
        let auto = self.auto_key;
        let kid = self.next_id("kf");
        self.checkpoint();
        if let Some(l) = self.layer_mut(id) {
            let slot = match key {
                ColorKey::Fill => &mut l.properties.fill_color,
                ColorKey::Stroke => &mut l.properties.stroke_color,
            };
            let prop = slot.get_or_insert_with(|| Prop::constant(value.to_string()));
            if prop.is_animated() || auto {
                match prop.keyframes.iter_mut().find(|k| k.frame == frame) {
                    Some(k) => k.value = value.to_string(),
                    None => {
                        prop.keyframes.push(Key::new(kid, frame, value.to_string()));
                        prop.sort();
                    }
                }
            } else {
                prop.static_value = value.to_string();
            }
        }
    }

    /// Sets a number of the layer's content (`width`, `height`, `cornerRadius`, `fontSize`...).
    pub fn set_data_num(&mut self, id: &str, key: &str, value: f64) {
        if self.layer(id).is_some_and(|l| l.data_num(key) != Some(value)) {
            self.checkpoint();
            if let Some(l) = self.layer_mut(id) {
                l.set_data(key, json!(value));
            }
        }
    }

    /// Sets a text of the layer's content (`content`).
    pub fn set_data_str(&mut self, id: &str, key: &str, value: &str) {
        if self.layer(id).is_some_and(|l| l.data_str(key) != Some(value)) {
            self.checkpoint();
            if let Some(l) = self.layer_mut(id) {
                l.set_data(key, json!(value));
            }
        }
    }

    // -- Keyframes ---------------------------------------------------------------

    /// Adds a keyframe holding the current value at `frame`, or removes the one there.
    pub fn toggle_key(&mut self, id: &str, track: TrackKey, frame: f64) {
        if self.layer(id).is_none() {
            return;
        }
        let kid = self.next_id("kf");
        self.checkpoint();
        let Some(l) = self.layer_mut(id) else { return };
        match track {
            TrackKey::Num(k) => {
                let Some(p) = l.properties.num_mut(k) else { return };
                if let Some(i) = p.keyframes.iter().position(|x| x.frame == frame) {
                    p.keyframes.remove(i);
                } else {
                    let v = interpolate_num(p, frame);
                    p.keyframes.push(Key::new(kid, frame, v));
                    p.sort();
                }
            }
            TrackKey::Color(k) => {
                let Some(p) = l.properties.color_mut(k) else { return };
                if let Some(i) = p.keyframes.iter().position(|x| x.frame == frame) {
                    p.keyframes.remove(i);
                } else {
                    let v = interpolate_str(p, frame);
                    p.keyframes.push(Key::new(kid, frame, v));
                    p.sort();
                }
            }
        }
    }

    /// Records a keyframe of every transform property of the layer at the playhead.
    pub fn key_transform(&mut self, id: &str) {
        let Some(l) = self.layer(id) else { return };
        let frame = self.frame;
        let values: Vec<(NumKey, f64)> =
            [NumKey::PositionX, NumKey::PositionY, NumKey::Rotation, NumKey::ScaleX, NumKey::ScaleY, NumKey::Opacity].iter().map(|k| (*k, num_at(l, *k, frame))).collect();
        let was = self.auto_key;
        self.auto_key = true;
        self.set_nums(id, &values);
        self.auto_key = was;
    }

    /// Moves a keyframe to another frame (clamped to the animation), keeping the keys sorted.
    pub fn move_key(&mut self, key_id: &str, frame: f64) {
        let frame = frame.round().clamp(0.0, self.duration());
        if !self.all_key_ids().contains(key_id) {
            return;
        }
        self.checkpoint();
        for l in &mut self.doc.anim_data.layers {
            for_each_key_mut(&mut l.properties, |(id, f)| {
                if id == key_id {
                    *f = frame;
                }
            });
            sort_all(&mut l.properties);
        }
    }

    /// Deletes the selected keyframes.
    pub fn delete_selected_keys(&mut self) {
        if self.selected_keys.is_empty() {
            return;
        }
        self.checkpoint();
        let sel = self.selected_keys.clone();
        for l in &mut self.doc.anim_data.layers {
            retain_keys(&mut l.properties, |id| !sel.contains(id));
        }
        self.selected_keys.clear();
    }

    /// Applies an easing to the selected keyframes (`bezier` interpolation, or `hold` for [`Easing::Hold`]).
    pub fn set_easing_selected(&mut self, easing: &Easing) {
        if self.selected_keys.is_empty() {
            return;
        }
        self.checkpoint();
        let sel = self.selected_keys.clone();
        for l in &mut self.doc.anim_data.layers {
            map_keys(&mut l.properties, |id, interp, e| {
                if sel.contains(id) {
                    *e = easing.clone();
                    *interp = if *easing == Easing::Hold { "hold".into() } else { "bezier".into() };
                }
            });
        }
    }

    /// The easing of the first selected keyframe.
    pub fn selected_easing(&self) -> Option<Easing> {
        let mut out = None;
        for l in self.layers() {
            let mut p = l.properties.clone();
            map_keys(&mut p, |id, _, e| {
                if out.is_none() && self.selected_keys.contains(id) {
                    out = Some(e.clone());
                }
            });
            if out.is_some() {
                break;
            }
        }
        out
    }

    // -- Stage gestures ----------------------------------------------------------

    pub fn begin_move(&self, id: &str) -> Option<MoveStart> {
        let l = self.layer(id)?;
        Some(MoveStart { id: id.into(), ox: num_at(l, NumKey::PositionX, self.frame), oy: num_at(l, NumKey::PositionY, self.frame) })
    }

    /// Moves the layer by `(dx, dy)` from where the drag began.
    pub fn drag_move(&mut self, start: &MoveStart, dx: f64, dy: f64) {
        self.set_nums(&start.id, &[(NumKey::PositionX, start.ox + dx), (NumKey::PositionY, start.oy + dy)]);
    }

    pub fn begin_resize(&self, id: &str, handle: usize) -> Option<ResizeStart> {
        let l = self.layer(id)?;
        if handle >= 8 {
            return None;
        }
        let f = self.frame;
        let (w, h) = layer_size(l, f);
        let ol = handle_locals(w, h)[OPPOSITE[handle]];
        let ow = local_to_world(l, f, ol.0, ol.1);
        Some(ResizeStart {
            id: id.into(),
            handle,
            w,
            h,
            ax: num_at(l, NumKey::AnchorX, f),
            ay: num_at(l, NumKey::AnchorY, f),
            rot: num_at(l, NumKey::Rotation, f).to_radians(),
            sx0: num_at(l, NumKey::ScaleX, f),
            sy0: num_at(l, NumKey::ScaleY, f),
            owx: ow.x,
            owy: ow.y,
        })
    }

    /// Resizes (scales) the layer with the dragged handle at the world point; `keep_ratio` (Shift) scales evenly.
    pub fn drag_resize(&mut self, rs: &ResizeStart, wx: f64, wy: f64, keep_ratio: bool) {
        let (cos_i, sin_i) = ((-rs.rot).cos(), (-rs.rot).sin());
        let (dx, dy) = (wx - rs.owx, wy - rs.owy);
        let (lx, ly) = (cos_i * dx - sin_i * dy, sin_i * dx + cos_i * dy);
        let locals = handle_locals(rs.w, rs.h);
        let (hl, ol) = (locals[rs.handle], locals[OPPOSITE[rs.handle]]);
        let mut nsx = if hl.0 != ol.0 { lx / (hl.0 - ol.0) } else { rs.sx0 };
        let mut nsy = if hl.1 != ol.1 { ly / (hl.1 - ol.1) } else { rs.sy0 };
        if keep_ratio && hl.0 != ol.0 && hl.1 != ol.1 {
            let f = nsx.abs().max(nsy.abs());
            nsx = f;
            nsy = f;
        }
        nsx = nsx.max(0.02);
        nsy = nsy.max(0.02);
        let (c, s) = (rs.rot.cos(), rs.rot.sin());
        let (ox, oy) = (nsx * (ol.0 - rs.ax), nsy * (ol.1 - rs.ay));
        self.set_nums(
            &rs.id,
            &[(NumKey::ScaleX, nsx), (NumKey::ScaleY, nsy), (NumKey::PositionX, rs.owx - (c * ox - s * oy)), (NumKey::PositionY, rs.owy - (s * ox + c * oy))],
        );
    }

    pub fn begin_rotate(&self, id: &str, wx: f64, wy: f64) -> Option<RotateStart> {
        let l = self.layer(id)?;
        let f = self.frame;
        let (w, h) = layer_size(l, f);
        let centre = local_to_world(l, f, w / 2.0, h / 2.0);
        Some(RotateStart { id: id.into(), centre, angle0: (wy - centre.y).atan2(wx - centre.x), rot0: num_at(l, NumKey::Rotation, f) })
    }

    /// Rotates the layer so it follows the pointer around its centre (Shift snaps to 15 degrees).
    pub fn drag_rotate(&mut self, rs: &RotateStart, wx: f64, wy: f64, snap: bool) {
        let a = (wy - rs.centre.y).atan2(wx - rs.centre.x);
        let mut rot = rs.rot0 + (a - rs.angle0).to_degrees();
        if snap {
            rot = (rot / 15.0).round() * 15.0;
        }
        self.set_num(&rs.id, NumKey::Rotation, rot);
    }
}

// -- Helpers over every keyframe of a layer ------------------------------------------

const NUM_KEYS: [NumKey; 10] = [
    NumKey::PositionX,
    NumKey::PositionY,
    NumKey::Rotation,
    NumKey::ScaleX,
    NumKey::ScaleY,
    NumKey::Opacity,
    NumKey::AnchorX,
    NumKey::AnchorY,
    NumKey::StrokeWidth,
    NumKey::FontSize,
];

/// Calls `f(track, key ids)` for every track of the properties.
fn for_each_track(p: &Properties, mut f: impl FnMut(TrackKey, Vec<String>)) {
    for k in NUM_KEYS {
        if let Some(pr) = p.num(k) {
            f(TrackKey::Num(k), pr.keyframes.iter().map(|x| x.id.clone()).collect());
        }
    }
    for k in [ColorKey::Fill, ColorKey::Stroke] {
        if let Some(pr) = p.color(k) {
            f(TrackKey::Color(k), pr.keyframes.iter().map(|x| x.id.clone()).collect());
        }
    }
}

/// Calls `f((id, frame))` for every keyframe, letting it change the id and the frame.
fn for_each_key_mut(p: &mut Properties, mut f: impl FnMut(&mut (String, f64))) {
    macro_rules! walk {
        ($pr:expr) => {
            for k in &mut $pr.keyframes {
                let mut pair = (std::mem::take(&mut k.id), k.frame);
                f(&mut pair);
                k.id = pair.0;
                k.frame = pair.1;
            }
        };
    }
    walk!(p.position_x);
    walk!(p.position_y);
    walk!(p.rotation);
    walk!(p.scale_x);
    walk!(p.scale_y);
    walk!(p.opacity);
    walk!(p.anchor_x);
    walk!(p.anchor_y);
    if let Some(pr) = p.stroke_width.as_mut() {
        walk!(pr);
    }
    if let Some(pr) = p.font_size.as_mut() {
        walk!(pr);
    }
    if let Some(pr) = p.fill_color.as_mut() {
        walk!(pr);
    }
    if let Some(pr) = p.stroke_color.as_mut() {
        walk!(pr);
    }
}

fn sort_all(p: &mut Properties) {
    for k in NUM_KEYS {
        if let Some(pr) = p.num_mut(k) {
            pr.sort();
        }
    }
    for k in [ColorKey::Fill, ColorKey::Stroke] {
        if let Some(pr) = p.color_mut(k) {
            pr.sort();
        }
    }
}

fn retain_keys(p: &mut Properties, keep: impl Fn(&str) -> bool) {
    for k in NUM_KEYS {
        if let Some(pr) = p.num_mut(k) {
            pr.keyframes.retain(|x| keep(&x.id));
        }
    }
    for k in [ColorKey::Fill, ColorKey::Stroke] {
        if let Some(pr) = p.color_mut(k) {
            pr.keyframes.retain(|x| keep(&x.id));
        }
    }
}

/// Calls `f(id, interpolation, easing)` for every keyframe.
fn map_keys(p: &mut Properties, mut f: impl FnMut(&str, &mut String, &mut Easing)) {
    for k in NUM_KEYS {
        if let Some(pr) = p.num_mut(k) {
            for x in &mut pr.keyframes {
                f(&x.id, &mut x.interpolation, &mut x.easing);
            }
        }
    }
    for k in [ColorKey::Fill, ColorKey::Stroke] {
        if let Some(pr) = p.color_mut(k) {
            for x in &mut pr.keyframes {
                f(&x.id, &mut x.interpolation, &mut x.easing);
            }
        }
    }
}

fn write_num(p: &mut Properties, key: NumKey, value: f64, frame: f64, auto: bool, kid: String) {
    match key {
        NumKey::StrokeWidth => put(p.stroke_width.get_or_insert_with(|| Prop::constant(value)), value, frame, auto, kid),
        NumKey::FontSize => put(p.font_size.get_or_insert_with(|| Prop::constant(value)), value, frame, auto, kid),
        _ => {
            if let Some(pr) = p.num_mut(key) {
                put(pr, value, frame, auto, kid);
            }
        }
    }
}

fn put(pr: &mut Prop<f64>, value: f64, frame: f64, auto: bool, kid: String) {
    if pr.is_animated() || auto {
        match pr.keyframes.iter_mut().find(|k| k.frame == frame) {
            Some(k) => k.value = value,
            None => {
                pr.keyframes.push(Key::new(kid, frame, value));
                pr.sort();
            }
        }
    } else {
        pr.static_value = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::new_document;

    fn ed() -> Editor {
        Editor::new(new_document("T", 1), 7)
    }

    #[test]
    fn adding_a_layer_selects_it_and_undo_removes_it() {
        let mut e = ed();
        let n = e.layers().len();
        let id = e.add_layer(NewLayer::Ellipse, 300.0, 200.0, "", "Ellipse");
        assert_eq!(e.layers().len(), n + 1);
        assert_eq!(e.selected.as_deref(), Some(id.as_str()));
        assert_eq!(e.layers()[0].data_str("shape"), Some("ellipse"));
        assert_eq!(e.layers()[0].properties.position_x.static_value, 240.0);
        assert!(e.is_dirty());
        assert!(e.undo());
        assert_eq!(e.layers().len(), n);
        assert_eq!(e.selected, None, "the removed layer is no longer selected");
        assert!(e.redo());
        assert_eq!(e.layers().len(), n + 1);
        assert!(!e.redo());
    }

    #[test]
    fn a_new_edit_clears_the_redo_stack() {
        let mut e = ed();
        let id = e.add_layer(NewLayer::Rectangle, 0.0, 0.0, "", "R");
        e.undo();
        assert!(e.can_redo());
        e.add_layer(NewLayer::Text, 0.0, 0.0, "Hi", "T");
        assert!(!e.can_redo());
        assert!(e.layer(&id).is_none());
    }

    #[test]
    fn setting_a_static_property_creates_no_keyframe() {
        let mut e = ed();
        let id = e.layers()[1].id.clone();
        e.set_num(&id, NumKey::Rotation, 45.0);
        let l = e.layer(&id).expect("layer");
        assert_eq!(l.properties.rotation.static_value, 45.0);
        assert!(l.properties.rotation.keyframes.is_empty());
    }

    #[test]
    fn an_animated_property_gets_a_keyframe_at_the_playhead() {
        let mut e = ed();
        let id = e.layers()[0].id.clone();
        e.set_frame(30.0);
        e.set_num(&id, NumKey::PositionX, 123.0);
        let p = &e.layer(&id).expect("layer").properties.position_x;
        assert_eq!(p.keyframes.len(), 4);
        assert_eq!(p.keyframes[1].frame, 30.0);
        assert_eq!(p.keyframes[1].value, 123.0);
        // Writing again on the same frame updates it.
        e.set_num(&id, NumKey::PositionX, 130.0);
        assert_eq!(e.layer(&id).expect("layer").properties.position_x.keyframes.len(), 4);
    }

    #[test]
    fn auto_key_keys_a_static_property() {
        let mut e = ed();
        let id = e.layers()[1].id.clone();
        e.auto_key = true;
        e.set_frame(10.0);
        e.set_num(&id, NumKey::Opacity, 50.0);
        assert_eq!(e.layer(&id).expect("layer").properties.opacity.keyframes.len(), 1);
    }

    #[test]
    fn toggling_a_key_adds_the_current_value_then_removes_it() {
        let mut e = ed();
        let id = e.layers()[0].id.clone();
        e.toggle_key(&id, TrackKey::Num(NumKey::Rotation), 12.0);
        let p = &e.layer(&id).expect("layer").properties.rotation;
        assert_eq!((p.keyframes.len(), p.keyframes[0].value), (1, 0.0));
        e.toggle_key(&id, TrackKey::Num(NumKey::Rotation), 12.0);
        assert!(e.layer(&id).expect("layer").properties.rotation.keyframes.is_empty());
        e.toggle_key(&id, TrackKey::Color(ColorKey::Fill), 5.0);
        assert_eq!(e.layer(&id).expect("layer").properties.fill_color.as_ref().map(|p| p.keyframes[0].value.as_str()), Some("#e8824a"));
    }

    #[test]
    fn moving_a_key_keeps_the_order_and_clamps() {
        let mut e = ed();
        let id = e.layers()[0].id.clone();
        let kid = e.layer(&id).expect("layer").properties.position_x.keyframes[0].id.clone();
        e.move_key(&kid, 90.0);
        let frames: Vec<f64> = e.layer(&id).expect("layer").properties.position_x.keyframes.iter().map(|k| k.frame).collect();
        assert_eq!(frames, vec![60.0, 90.0, 120.0]);
        e.move_key(&kid, 9999.0);
        let last = e.layer(&id).expect("layer").properties.position_x.keyframes.last().map(|k| k.frame);
        assert_eq!(last, Some(120.0));
    }

    #[test]
    fn deleting_and_easing_act_on_the_selected_keys() {
        let mut e = ed();
        let id = e.layers()[0].id.clone();
        let keys: Vec<String> = e.layer(&id).expect("layer").properties.position_x.keyframes.iter().map(|k| k.id.clone()).collect();
        e.select_key(&keys[0], false);
        e.select_key(&keys[1], true);
        let preset = Easing::presets().into_iter().find(|(i, _)| *i == "ease_in").expect("preset").1;
        e.set_easing_selected(&preset);
        assert_eq!(e.selected_easing(), Some(preset.clone()));
        let p = &e.layer(&id).expect("layer").properties.position_x;
        assert_eq!(p.keyframes[0].easing, preset);
        assert_eq!(p.keyframes[2].easing, Easing::Linear, "the unselected key is unchanged");
        e.set_easing_selected(&Easing::Hold);
        assert_eq!(e.layer(&id).expect("layer").properties.position_x.keyframes[0].interpolation, "hold");
        e.delete_selected_keys();
        assert_eq!(e.layer(&id).expect("layer").properties.position_x.keyframes.len(), 1);
        assert!(e.undo());
        assert_eq!(e.layer(&id).expect("layer").properties.position_x.keyframes.len(), 3);
    }

    #[test]
    fn a_drag_is_one_undo_step() {
        let mut e = ed();
        let id = e.layers()[1].id.clone();
        let start = e.begin_move(&id).expect("start");
        e.begin_gesture();
        for i in 1..=10 {
            e.drag_move(&start, f64::from(i), 0.0);
        }
        e.end_gesture();
        assert_eq!(e.layer(&id).expect("layer").properties.position_x.static_value, start.ox + 10.0);
        assert!(e.undo());
        assert_eq!(e.layer(&id).expect("layer").properties.position_x.static_value, start.ox);
        assert!(!e.can_undo(), "ten moves were one step");
        // A click without a change records nothing.
        e.begin_gesture();
        e.end_gesture();
        assert!(!e.can_undo());
    }

    #[test]
    fn resizing_with_the_se_handle_keeps_the_opposite_corner_fixed() {
        let mut e = ed();
        let id = e.layers()[1].id.clone();
        let l = e.layer(&id).expect("layer").clone();
        let (w, h) = layer_size(&l, 0.0);
        let rs = e.begin_resize(&id, 4).expect("start");
        e.begin_gesture();
        e.drag_resize(&rs, w * 0.5, h * 0.5, false);
        e.end_gesture();
        let l2 = e.layer(&id).expect("layer");
        assert!((num_at(l2, NumKey::ScaleX, 0.0) - 0.5).abs() < 1e-9);
        let nw = local_to_world(l2, 0.0, 0.0, 0.0);
        assert!(nw.x.abs() < 1e-9 && nw.y.abs() < 1e-9, "the north-west corner did not move");
    }

    #[test]
    fn rotating_follows_the_pointer_around_the_centre() {
        let mut e = ed();
        // The demo rectangle is 120 x 80 at (80, 200) at frame 0: centre (140, 240).
        let id = e.layers()[0].id.clone();
        let rs = e.begin_rotate(&id, 140.0, 100.0).expect("start"); // straight above the centre
        e.begin_gesture();
        e.drag_rotate(&rs, 300.0, 240.0, false); // to the right: 90 degrees clockwise
        e.end_gesture();
        let r = num_at(e.layer(&id).expect("layer"), NumKey::Rotation, 0.0);
        assert!((r - 90.0).abs() < 1e-6, "{r}");
    }

    #[test]
    fn layer_order_visibility_and_duplicates() {
        let mut e = ed();
        let a = e.layers()[0].id.clone();
        e.move_layer(&a, 1);
        assert_eq!(e.layers()[1].id, a);
        e.move_layer(&a, 1);
        assert_eq!(e.layers()[1].id, a, "already last");
        e.toggle_visible(&a);
        assert!(!e.layer(&a).expect("layer").visible);
        let dup = e.duplicate_layer(&a).expect("dup");
        assert_eq!(e.layers().len(), 3);
        assert_eq!(e.layer(&dup).expect("layer").name, "Rectangle copy");
        // Duplicated keyframes have fresh ids.
        let orig: Vec<_> = e.layer(&a).expect("layer").properties.position_x.keyframes.iter().map(|k| k.id.clone()).collect();
        let copy: Vec<_> = e.layer(&dup).expect("layer").properties.position_x.keyframes.iter().map(|k| k.id.clone()).collect();
        assert!(orig.iter().all(|i| !copy.contains(i)));
        e.delete_layer(&dup);
        assert_eq!(e.layers().len(), 2);
    }

    #[test]
    fn the_playhead_advances_wraps_and_stops() {
        let mut e = ed();
        e.set_frame(118.0);
        assert!(e.advance(1, false));
        assert_eq!(e.frame, 119.0);
        assert!(!e.advance(1, false));
        assert_eq!(e.frame, 119.0);
        assert!(e.advance(1, true));
        assert_eq!(e.frame, 0.0);
        e.set_frame(-5.0);
        assert_eq!(e.frame, 0.0);
    }

    #[test]
    fn undo_is_bounded() {
        let mut e = ed();
        for i in 0..(UNDO_LIMIT + 20) {
            e.add_layer(NewLayer::Rectangle, i as f64, 0.0, "", "R");
        }
        let mut n = 0;
        while e.undo() {
            n += 1;
        }
        assert_eq!(n, UNDO_LIMIT);
    }

    #[test]
    fn content_edits_round_trip() {
        let mut e = ed();
        let id = e.add_layer(NewLayer::Text, 10.0, 10.0, "Hello", "Text");
        e.set_data_str(&id, "content", "World");
        e.set_data_num(&id, "fontSize", 20.0);
        e.set_color(&id, ColorKey::Fill, "#ff0000");
        let l = e.layer(&id).expect("layer");
        assert_eq!((l.data_str("content"), l.data_num("fontSize")), (Some("World"), Some(20.0)));
        assert_eq!(l.properties.fill_color.as_ref().map(|p| p.static_value.as_str()), Some("#ff0000"));
    }
}
