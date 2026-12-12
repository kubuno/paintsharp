//! The editing state of a scene: the objects, the selection and the undo / redo history, and the operations of the
//! web editor's object mode (add a primitive, delete, duplicate, transform, rename, show / hide, material).
//!
//! History follows the web (`VertexEditorPage.tsx`): a snapshot of the object list is taken before each edit
//! (capped at [`HISTORY_CAP`]); the snapshots share their mesh payloads (`Arc`), so a snapshot is cheap. Rapid
//! successive edits of the same property (typing in a field, dragging a slider) coalesce into one step.

use serde_json::Value;

use crate::geometry::{primitive, Detail, Prim};
use crate::math::Vec3;
use crate::scene::{Scene, SceneObject, DEFAULT_OBJECT_COLOR, OBJECT_PALETTE};

/// How many undo steps are kept (the web's `HIST_CAP`).
pub const HISTORY_CAP: usize = 50;

/// The editable state of an open scene.
#[derive(Debug, Clone)]
pub struct Editor {
    scene: Scene,
    selection: Vec<String>,
    past: Vec<Vec<SceneObject>>,
    future: Vec<Vec<SceneObject>>,
    /// The key of the last coalescable edit, until something else is recorded.
    last_key: Option<String>,
    /// Bumped by every change of the objects (undo and redo included).
    revision: u64,
    saved_revision: u64,
    next_id: u64,
}

impl Editor {
    /// An editor over `scene`; `id_seed` (a millisecond timestamp, in the app) numbers the objects it creates.
    pub fn new(scene: Scene, id_seed: u64) -> Self {
        Editor { scene, selection: Vec::new(), past: Vec::new(), future: Vec::new(), last_key: None, revision: 0, saved_revision: 0, next_id: id_seed }
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn objects(&self) -> &[SceneObject] {
        &self.scene.objects
    }

    pub fn object(&self, id: &str) -> Option<&SceneObject> {
        self.scene.find(id)
    }

    /// The selected ids, the last one being the active object.
    pub fn selection(&self) -> &[String] {
        &self.selection
    }

    pub fn active_id(&self) -> Option<&str> {
        self.selection.last().map(String::as_str)
    }

    pub fn active(&self) -> Option<&SceneObject> {
        self.active_id().and_then(|id| self.scene.find(id))
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selection.iter().any(|s| s == id)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Whether the scene differs from what was last saved.
    pub fn is_dirty(&self) -> bool {
        self.revision != self.saved_revision
    }

    pub fn mark_saved(&mut self) {
        self.saved_revision = self.revision;
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }

    // -- History ---------------------------------------------------------------------------------------------

    /// Starts an edit: records an undo step, unless `key` names the same property as the previous edit (then the
    /// two coalesce). Call it BEFORE changing anything; `None` always records.
    pub fn begin_edit(&mut self, key: Option<&str>) {
        if key.is_some() && self.last_key.as_deref() == key {
            self.revision += 1;
            return;
        }
        self.past.push(self.scene.objects.clone());
        if self.past.len() > HISTORY_CAP {
            self.past.remove(0);
        }
        self.future.clear();
        self.last_key = key.map(str::to_string);
        self.revision += 1;
    }

    /// Ends the current coalescing run (the next edit of the same property starts a new step).
    pub fn break_coalescing(&mut self) {
        self.last_key = None;
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.past.pop() else { return false };
        self.future.push(std::mem::replace(&mut self.scene.objects, prev));
        self.after_history();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.future.pop() else { return false };
        self.past.push(std::mem::replace(&mut self.scene.objects, next));
        self.after_history();
        true
    }

    fn after_history(&mut self) {
        self.last_key = None;
        self.revision += 1;
        let alive: Vec<String> = self.selection.iter().filter(|s| self.scene.find(s).is_some()).cloned().collect();
        self.selection = alive;
    }

    // -- Selection -------------------------------------------------------------------------------------------

    /// Selects `id`; `additive` toggles it in the selection (a re-selected object becomes the active one).
    pub fn select(&mut self, id: &str, additive: bool) {
        if self.scene.find(id).is_none() {
            return;
        }
        if !additive {
            self.selection = vec![id.to_string()];
        } else if let Some(i) = self.selection.iter().position(|s| s == id) {
            self.selection.remove(i);
        } else {
            self.selection.push(id.to_string());
        }
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    pub fn select_all(&mut self) {
        self.selection = self.scene.objects.iter().filter(|o| o.visible && !o.is_locked()).map(|o| o.id.clone()).collect();
    }

    // -- Operations ------------------------------------------------------------------------------------------

    fn fresh_id(&mut self) -> String {
        loop {
            let id = format!("obj-{}", self.next_id);
            self.next_id += 1;
            if self.scene.find(&id).is_none() {
                return id;
            }
        }
    }

    /// Adds a primitive named `name`, resting on the grid, spread so successive objects do not overlap; selects it.
    pub fn add_primitive(&mut self, prim: Prim, name: &str) -> String {
        self.begin_edit(None);
        let id = self.fresh_id();
        let n = self.scene.objects.len();
        let mut o = SceneObject::new(&id, name, prim);
        o.color = Some(OBJECT_PALETTE[n % OBJECT_PALETTE.len()].to_string());
        let lift = primitive(prim, Detail::Display).bounds().map_or(0.8, |(lo, _)| -lo.y);
        // A square spiral around the origin: 0, then 1.6 units apart.
        let (gx, gz) = spiral(n);
        o.position = [gx as f64 * 1.8, lift, gz as f64 * 1.8];
        self.scene.objects.push(o);
        self.selection = vec![id.clone()];
        id
    }

    /// Deletes `ids` (the whole selection when empty).
    pub fn delete(&mut self, ids: &[String]) {
        let ids = self.targets(ids);
        if ids.is_empty() {
            return;
        }
        self.begin_edit(None);
        self.scene.objects.retain(|o| !ids.contains(&o.id));
        self.selection.retain(|s| !ids.contains(s));
    }

    /// Duplicates `ids` (the whole selection when empty), offset like the web's, and selects the copies.
    pub fn duplicate(&mut self, ids: &[String]) -> Vec<String> {
        let ids = self.targets(ids);
        if ids.is_empty() {
            return Vec::new();
        }
        self.begin_edit(None);
        let mut copies = Vec::new();
        for id in &ids {
            let Some(src) = self.scene.find(id).cloned() else { continue };
            let new_id = self.fresh_id();
            let mut c = src;
            c.id = new_id.clone();
            c.name = format!("{} copy", c.name);
            c.position[0] += 0.6;
            c.position[2] += 0.6;
            self.scene.objects.push(c);
            copies.push(new_id);
        }
        self.selection = copies.clone();
        copies
    }

    fn targets(&self, ids: &[String]) -> Vec<String> {
        if ids.is_empty() {
            self.selection.clone()
        } else {
            ids.to_vec()
        }
    }

    /// Applies `f` to object `id` after recording an undo step (coalesced by `key`).
    pub fn edit(&mut self, id: &str, key: Option<&str>, f: impl FnOnce(&mut SceneObject)) -> bool {
        if self.scene.find(id).is_none() {
            return false;
        }
        self.begin_edit(key);
        if let Some(o) = self.scene.find_mut(id) {
            f(o);
        }
        true
    }

    /// Mutates object `id` WITHOUT recording (inside an edit begun with [`Editor::begin_edit`], e.g. a gizmo drag).
    pub fn object_mut(&mut self, id: &str) -> Option<&mut SceneObject> {
        self.revision += 1;
        self.scene.find_mut(id)
    }

    pub fn set_position(&mut self, id: &str, p: Vec3) {
        let key = format!("{id}:position");
        self.edit(id, Some(&key), |o| o.position = p.to_array());
    }

    pub fn set_rotation(&mut self, id: &str, r: Vec3) {
        let key = format!("{id}:rotation");
        self.edit(id, Some(&key), |o| o.rotation = Some(r.to_array()));
    }

    pub fn set_scale(&mut self, id: &str, s: Vec3) {
        let key = format!("{id}:scale");
        self.edit(id, Some(&key), |o| o.scale = Some(s.to_array()));
    }

    pub fn rename(&mut self, id: &str, name: &str) {
        let key = format!("{id}:name");
        self.edit(id, Some(&key), |o| o.name = name.to_string());
    }

    pub fn set_color(&mut self, id: &str, color: &str) {
        let key = format!("{id}:color");
        self.edit(id, Some(&key), |o| o.color = Some(color.to_string()));
    }

    pub fn set_roughness(&mut self, id: &str, v: f64) {
        let key = format!("{id}:roughness");
        self.edit(id, Some(&key), |o| o.roughness = Some(v.clamp(0.0, 1.0)));
    }

    pub fn set_metalness(&mut self, id: &str, v: f64) {
        let key = format!("{id}:metalness");
        self.edit(id, Some(&key), |o| o.metalness = Some(v.clamp(0.0, 1.0)));
    }

    pub fn set_opacity(&mut self, id: &str, v: f64) {
        let key = format!("{id}:opacity");
        self.edit(id, Some(&key), |o| o.opacity = Some(v.clamp(0.0, 1.0)));
    }

    pub fn set_shade_flat(&mut self, id: &str, flat: bool) {
        self.edit(id, None, |o| o.shade_flat = Some(flat));
    }

    pub fn set_visible(&mut self, id: &str, visible: bool) {
        self.edit(id, None, |o| o.visible = visible);
        if !visible {
            self.selection.retain(|s| s != id);
        }
    }

    pub fn set_locked(&mut self, id: &str, locked: bool) {
        self.edit(id, None, |o| o.locked = Some(locked));
    }

    /// Hides the selection (the web's `H`).
    pub fn hide_selected(&mut self) {
        let ids = self.selection.clone();
        if ids.is_empty() {
            return;
        }
        self.begin_edit(None);
        for o in &mut self.scene.objects {
            if ids.contains(&o.id) {
                o.visible = false;
            }
        }
        self.selection.clear();
    }

    /// Shows every hidden object (the web's `Alt+H`).
    pub fn show_all(&mut self) {
        if self.scene.objects.iter().all(|o| o.visible) {
            return;
        }
        self.begin_edit(None);
        for o in &mut self.scene.objects {
            o.visible = true;
        }
    }

    /// The scene JSON to store, with the counts the server keeps next to it.
    pub fn snapshot_json(&self) -> (Value, usize, usize) {
        let (v, f) = self.scene.stats();
        (self.scene.to_json(), v, f)
    }

    /// A fresh colour for an object created from outside (an import).
    pub fn default_color(&self) -> &'static str {
        OBJECT_PALETTE.get(self.scene.objects.len() % OBJECT_PALETTE.len()).copied().unwrap_or(DEFAULT_OBJECT_COLOR)
    }
}

/// The `n`-th cell of a square spiral around `(0, 0)`.
fn spiral(n: usize) -> (i32, i32) {
    let (mut x, mut z, mut dx, mut dz) = (0i32, 0i32, 1i32, 0i32);
    let (mut seg_len, mut seg_pass, mut seg_done) = (1, 0, 0);
    for _ in 0..n {
        x += dx;
        z += dz;
        seg_pass += 1;
        if seg_pass == seg_len {
            seg_pass = 0;
            let t = dx;
            dx = -dz;
            dz = t;
            seg_done += 1;
            if seg_done % 2 == 0 {
                seg_len += 1;
            }
        }
    }
    (x, z)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> Editor {
        Editor::new(Scene::default(), 1000)
    }

    #[test]
    fn adding_a_primitive_selects_it_and_rests_it_on_the_grid() {
        let mut e = editor();
        let id = e.add_primitive(Prim::Box, "Cube");
        assert_eq!(e.selection(), [id.clone()]);
        let o = e.object(&id).expect("object");
        assert!((o.position[1] - 0.5).abs() < 1e-6, "{:?}", o.position);
        assert_eq!(o.color.as_deref(), Some("#6ea8e6"));
    }

    #[test]
    fn successive_primitives_do_not_overlap() {
        let mut e = editor();
        let ids: Vec<_> = (0..9).map(|_| e.add_primitive(Prim::Sphere, "S")).collect();
        let mut spots: Vec<(i64, i64)> = ids.iter().map(|i| {
            let p = e.object(i).expect("o").position;
            ((p[0] * 10.0).round() as i64, (p[2] * 10.0).round() as i64)
        }).collect();
        spots.sort_unstable();
        spots.dedup();
        assert_eq!(spots.len(), 9);
    }

    #[test]
    fn undo_and_redo_walk_the_history() {
        let mut e = editor();
        let a = e.add_primitive(Prim::Box, "A");
        e.add_primitive(Prim::Cone, "B");
        assert_eq!(e.objects().len(), 2);
        assert!(e.undo());
        assert_eq!(e.objects().len(), 1);
        // The undone object leaves the selection.
        assert!(e.selection().is_empty() && e.object(&a).is_some());
        assert!(e.undo());
        assert!(e.objects().is_empty() && e.selection().is_empty());
        assert!(!e.undo());
        assert!(e.redo() && e.redo());
        assert_eq!(e.objects().len(), 2);
        assert!(!e.redo());
    }

    #[test]
    fn a_new_edit_clears_the_redo_stack() {
        let mut e = editor();
        e.add_primitive(Prim::Box, "A");
        e.undo();
        assert!(e.can_redo());
        e.add_primitive(Prim::Box, "B");
        assert!(!e.can_redo());
    }

    #[test]
    fn rapid_edits_of_one_property_are_one_undo_step() {
        let mut e = editor();
        let id = e.add_primitive(Prim::Box, "A");
        let start = e.object(&id).expect("o").position;
        for x in [1.0, 2.0, 3.0] {
            e.set_position(&id, Vec3::new(x, 0.5, 0.0));
        }
        assert_eq!(e.object(&id).expect("o").position[0], 3.0);
        e.undo();
        assert_eq!(e.object(&id).expect("o").position, start);
        // Another property starts its own step.
        e.set_position(&id, Vec3::new(5.0, 0.5, 0.0));
        e.set_rotation(&id, Vec3::new(0.0, 1.0, 0.0));
        e.undo();
        assert_eq!(e.object(&id).expect("o").rotation, None);
        assert_eq!(e.object(&id).expect("o").position[0], 5.0);
    }

    #[test]
    fn delete_and_duplicate_target_the_selection() {
        let mut e = editor();
        let a = e.add_primitive(Prim::Box, "A");
        let copies = e.duplicate(&[]);
        assert_eq!(copies.len(), 1);
        let c = e.object(&copies[0]).expect("copy");
        assert_eq!(c.name, "A copy");
        assert!((c.position[0] - e.object(&a).expect("a").position[0] - 0.6).abs() < 1e-9);
        assert_eq!(e.selection(), copies.as_slice());
        e.delete(&[]);
        assert_eq!(e.objects().len(), 1);
        assert!(e.selection().is_empty());
        e.undo();
        assert_eq!(e.objects().len(), 2);
    }

    #[test]
    fn hiding_an_object_deselects_it_and_show_all_brings_it_back() {
        let mut e = editor();
        let a = e.add_primitive(Prim::Box, "A");
        e.set_visible(&a, false);
        assert!(e.selection().is_empty());
        assert_eq!(e.scene().stats(), (0, 0));
        e.show_all();
        assert!(e.object(&a).expect("a").visible);
    }

    #[test]
    fn additive_selection_toggles_and_the_last_is_active() {
        let mut e = editor();
        let a = e.add_primitive(Prim::Box, "A");
        let b = e.add_primitive(Prim::Box, "B");
        e.select(&a, false);
        e.select(&b, true);
        assert_eq!(e.active_id(), Some(b.as_str()));
        e.select(&b, true);
        assert_eq!(e.selection(), [a]);
        e.select_all();
        assert_eq!(e.selection().len(), 2);
    }

    #[test]
    fn the_dirty_marker_follows_the_edits_and_the_save() {
        let mut e = editor();
        assert!(!e.is_dirty());
        let id = e.add_primitive(Prim::Box, "A");
        assert!(e.is_dirty());
        e.mark_saved();
        assert!(!e.is_dirty());
        e.set_color(&id, "#ff0000");
        assert!(e.is_dirty());
    }

    #[test]
    fn the_history_is_capped() {
        let mut e = editor();
        for _ in 0..HISTORY_CAP + 10 {
            e.add_primitive(Prim::Plane, "P");
        }
        let mut n = 0;
        while e.undo() {
            n += 1;
        }
        assert_eq!(n, HISTORY_CAP);
    }

    #[test]
    fn the_snapshot_carries_the_counts() {
        let mut e = editor();
        e.add_primitive(Prim::Plane, "P");
        let (json, v, f) = e.snapshot_json();
        assert_eq!(json["objects"].as_array().map(Vec::len), Some(1));
        assert_eq!((v, f), (29 * 29, 28 * 28 * 2));
    }
}
