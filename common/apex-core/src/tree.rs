//! The layer tree: elements point to their container with `parentId`, siblings are ordered by `zIndex`.
//! Ported from `web/src/apex/editor/tree.ts`.

use std::collections::{HashMap, HashSet};

use crate::element::Element;

/// The key of the top level.
pub const ROOT: &str = "__root__";

pub fn pkey(el: &Element) -> &str {
    el.parent_id.as_deref().unwrap_or(ROOT)
}

/// The direct children of `parent` (`ROOT` for the top level), back to front.
pub fn children_of<'a>(els: &'a [Element], parent: &str) -> Vec<&'a Element> {
    let mut v: Vec<&Element> = els.iter().filter(|e| pkey(e) == parent).collect();
    v.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));
    v
}

/// Every descendant id of a container (containers and leaves), the container excluded.
pub fn descendant_ids(els: &[Element], group: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut stack = vec![group.to_string()];
    while let Some(pid) = stack.pop() {
        for e in els.iter().filter(|e| pkey(e) == pid) {
            if out.insert(e.id.clone()) && e.is_container() {
                stack.push(e.id.clone());
            }
        }
    }
    out
}

/// The leaves (non-containers) under a container.
pub fn descendant_leaves<'a>(els: &'a [Element], group: &str) -> Vec<&'a Element> {
    let ids = descendant_ids(els, group);
    els.iter().filter(|e| ids.contains(&e.id) && !e.is_container()).collect()
}

/// The ids a selection stands for when it is moved, rotated or scaled as one unit: every selected id, and for
/// each container its whole subtree (symmetry clones excluded: they are derived).
pub fn expand_unit(els: &[Element], ids: &[String]) -> Vec<String> {
    let mut out: Vec<String> = ids.to_vec();
    for id in ids {
        if els.iter().any(|e| &e.id == id && e.is_container()) {
            for d in descendant_ids(els, id) {
                if !out.contains(&d) && els.iter().any(|e| e.id == d && e.sym_of.is_none()) {
                    out.push(d);
                }
            }
        }
    }
    out
}

/// The leaves a selection covers (a container stands for its leaves), each once.
pub fn selection_leaves<'a>(els: &'a [Element], ids: &[String]) -> Vec<&'a Element> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for id in ids {
        let Some(e) = els.iter().find(|e| &e.id == id) else { continue };
        if e.is_container() {
            for l in descendant_leaves(els, id) {
                if seen.insert(l.id.as_str()) {
                    out.push(l);
                }
            }
        } else if seen.insert(e.id.as_str()) {
            out.push(e);
        }
    }
    out
}

fn ancestor_flag(els: &[Element], el: &Element, hidden: bool) -> bool {
    let mut cur = Some(el);
    let mut seen = HashSet::new();
    while let Some(c) = cur {
        if if hidden { !c.visible } else { c.locked } {
            return true;
        }
        let Some(pid) = c.parent_id.as_deref() else { break };
        if !seen.insert(pid.to_string()) {
            break;
        }
        cur = els.iter().find(|e| e.id == pid);
    }
    false
}

/// `el` or any ancestor is hidden.
pub fn eff_hidden(els: &[Element], el: &Element) -> bool {
    ancestor_flag(els, el, true)
}

/// `el` or any ancestor is locked.
pub fn eff_locked(els: &[Element], el: &Element) -> bool {
    ancestor_flag(els, el, false)
}

/// One entry of the paint order.
#[derive(Debug, Clone, PartialEq)]
pub enum RenderEntry<'a> {
    /// A leaf to paint with its cascaded opacity (0..1).
    Leaf { el: &'a Element, alpha: f64 },
    /// Starts a clipping scope: the mask's leaf shapes.
    ClipEnter(Vec<&'a Element>),
    ClipExit,
}

/// The leaves in depth-first paint order, with cascaded opacity and the clipping scopes of masked groups
/// (the topmost child of a `clipped` group is its mask).
pub fn render_order(els: &[Element]) -> Vec<RenderEntry<'_>> {
    let mut by_parent: HashMap<&str, Vec<&Element>> = HashMap::new();
    for e in els {
        by_parent.entry(pkey(e)).or_default().push(e);
    }
    for v in by_parent.values_mut() {
        v.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));
    }
    let mut out = Vec::new();
    walk(&by_parent, ROOT, true, 1.0, &mut out, 0);
    out
}

fn mask_leaves<'a>(by_parent: &HashMap<&str, Vec<&'a Element>>, el: &'a Element, depth: usize) -> Vec<&'a Element> {
    if depth > 64 {
        return Vec::new();
    }
    if !el.is_container() {
        return if el.visible { vec![el] } else { Vec::new() };
    }
    by_parent.get(el.id.as_str()).map(|k| k.iter().flat_map(|c| mask_leaves(by_parent, c, depth + 1)).collect()).unwrap_or_default()
}

fn walk<'a>(by_parent: &HashMap<&str, Vec<&'a Element>>, parent: &str, vis: bool, alpha: f64, out: &mut Vec<RenderEntry<'a>>, depth: usize) {
    if depth > 64 {
        return;
    }
    let Some(kids) = by_parent.get(parent) else { return };
    for el in kids {
        let v = vis && el.visible;
        let a = alpha * (el.opacity / 100.0);
        if el.ty == "group" && el.clipped == Some(true) {
            let members = by_parent.get(el.id.as_str()).cloned().unwrap_or_default();
            if !v || members.len() < 2 {
                continue;
            }
            let Some(mask) = members.last() else { continue };
            let shapes = mask_leaves(by_parent, mask, 0);
            if shapes.is_empty() {
                continue;
            }
            out.push(RenderEntry::ClipEnter(shapes));
            for kid in &members[..members.len() - 1] {
                let kv = v && kid.visible;
                let ka = a * (kid.opacity / 100.0);
                if kid.is_container() {
                    walk(by_parent, &kid.id, kv, ka, out, depth + 1);
                } else if kv {
                    out.push(RenderEntry::Leaf { el: kid, alpha: ka });
                }
            }
            out.push(RenderEntry::ClipExit);
        } else if el.is_container() {
            walk(by_parent, &el.id, v, a, out, depth + 1);
        } else if v {
            out.push(RenderEntry::Leaf { el, alpha: a });
        }
    }
}

/// Only the paintable leaves, back to front (hit testing).
pub fn render_leaves(els: &[Element]) -> Vec<(&Element, f64)> {
    render_order(els)
        .into_iter()
        .filter_map(|e| match e {
            RenderEntry::Leaf { el, alpha } => Some((el, alpha)),
            _ => None,
        })
        .collect()
}

/// Removes containers left with no children (after a delete or an ungroup).
pub fn prune_empty_groups(els: &mut Vec<Element>) {
    loop {
        let empty: HashSet<String> = els
            .iter()
            .filter(|e| e.is_container() && !els.iter().any(|c| c.parent_id.as_deref() == Some(e.id.as_str()) && c.sym_of.is_none()))
            .map(|e| e.id.clone())
            .collect();
        if empty.is_empty() {
            return;
        }
        els.retain(|e| !empty.contains(&e.id));
    }
}

/// Where `move_element` drops an element relative to its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropZone {
    /// Last child (front-most) of the target container.
    Inside,
    /// A sibling drawn above (in front of) the target.
    Before,
    /// A sibling drawn below the target.
    After,
}

/// Moves `drag` next to or into `target` in the layer tree, renumbering the siblings' z-order. No-op on cycles.
pub fn move_element(els: &mut [Element], drag_id: &str, target_id: &str, zone: DropZone) -> bool {
    if drag_id == target_id {
        return false;
    }
    let Some(drag) = els.iter().find(|e| e.id == drag_id).cloned() else { return false };
    let Some(target) = els.iter().find(|e| e.id == target_id).cloned() else { return false };
    if drag.sym_of.is_some() {
        return false;
    }
    let new_parent: Option<String> = if zone == DropZone::Inside && target.is_container() { Some(target.id.clone()) } else { target.parent_id.clone() };
    if drag.is_container() {
        if new_parent.as_deref() == Some(drag.id.as_str()) {
            return false;
        }
        if let Some(np) = &new_parent {
            if descendant_ids(els, &drag.id).contains(np) {
                return false;
            }
        }
    }
    // Visual order: front (highest z) first.
    let mut sibs: Vec<String> = {
        let mut v: Vec<&Element> = els.iter().filter(|e| e.parent_id == new_parent && e.id != drag_id).collect();
        v.sort_by(|a, b| b.z_index.total_cmp(&a.z_index));
        v.iter().map(|e| e.id.clone()).collect()
    };
    let at = match zone {
        DropZone::Inside => 0,
        DropZone::Before | DropZone::After => match sibs.iter().position(|s| s == target_id) {
            None => sibs.len(),
            Some(i) => {
                if zone == DropZone::After {
                    i + 1
                } else {
                    i
                }
            }
        },
    };
    sibs.insert(at, drag_id.to_string());
    let n = sibs.len();
    for (i, id) in sibs.iter().enumerate() {
        if let Some(e) = els.iter_mut().find(|e| &e.id == id) {
            e.z_index = (n - 1 - i) as f64;
            if id == drag_id {
                e.parent_id = new_parent.clone();
            }
        }
    }
    true
}

/// Legacy flat `groupId` grouping becomes one `group` element per id (the web does the same on load).
pub fn migrate_groups(els: &mut Vec<Element>) {
    if !els.iter().any(|e| e.group_id.is_some()) {
        return;
    }
    let mut z = els.len() as f64;
    let mut groups: Vec<Element> = Vec::new();
    for e in els.iter_mut() {
        if let Some(gid) = e.group_id.take() {
            if !groups.iter().any(|g| g.id == gid) {
                let mut g = Element::with_type(&gid, "group", "Group");
                g.z_index = z;
                z += 1.0;
                groups.push(g);
            }
            e.parent_id = Some(gid);
        }
    }
    els.extend(groups);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn el(id: &str, ty: &str, z: f64, parent: Option<&str>) -> Element {
        let mut e = Element::with_type(id, ty, id);
        e.z_index = z;
        e.parent_id = parent.map(str::to_string);
        e
    }

    fn sample() -> Vec<Element> {
        vec![el("a", "rect", 0.0, None), el("g", "group", 1.0, None), el("b", "rect", 0.0, Some("g")), el("c", "ellipse", 1.0, Some("g")), el("d", "rect", 2.0, None)]
    }

    #[test]
    fn paint_order_is_depth_first_back_to_front_with_cascaded_opacity() {
        let mut els = sample();
        els[1].opacity = 50.0;
        els[3].opacity = 50.0;
        let order: Vec<(String, f64)> = render_leaves(&els).iter().map(|(e, a)| (e.id.clone(), *a)).collect();
        assert_eq!(order.iter().map(|o| o.0.as_str()).collect::<Vec<_>>(), ["a", "b", "c", "d"]);
        assert!((order[2].1 - 0.25).abs() < 1e-9);
    }

    #[test]
    fn a_hidden_container_hides_its_subtree_and_a_locked_one_locks_it() {
        let mut els = sample();
        els[1].visible = false;
        assert_eq!(render_leaves(&els).len(), 2);
        assert!(eff_hidden(&els, &els[2]));
        els[1].visible = true;
        els[1].locked = true;
        assert!(eff_locked(&els, &els[3]) && !eff_locked(&els, &els[0]));
    }

    #[test]
    fn a_clipped_group_masks_with_its_topmost_child() {
        let mut els = sample();
        els[1].clipped = Some(true);
        let order = render_order(&els);
        assert!(matches!(order[1], RenderEntry::ClipEnter(ref m) if m.len() == 1 && m[0].id == "c"));
        assert!(matches!(order[2], RenderEntry::Leaf { el, .. } if el.id == "b"));
        assert!(matches!(order[3], RenderEntry::ClipExit));
    }

    #[test]
    fn moving_an_element_inside_a_group_renumbers_the_siblings() {
        let mut els = sample();
        assert!(move_element(&mut els, "d", "g", DropZone::Inside));
        let d = els.iter().find(|e| e.id == "d").map(|e| (e.parent_id.clone(), e.z_index));
        assert_eq!(d, Some((Some("g".into()), 2.0)), "dropped on top (front) of the group");
        assert!(!move_element(&mut els, "g", "b", DropZone::Inside), "a group cannot enter itself");
    }

    #[test]
    fn selection_leaves_expand_containers_once() {
        let els = sample();
        let ids: Vec<String> = ["g", "b", "a"].map(String::from).to_vec();
        let leaves: Vec<&str> = selection_leaves(&els, &ids).iter().map(|e| e.id.as_str()).collect();
        assert_eq!(leaves, ["b", "c", "a"]);
    }

    #[test]
    fn pruning_removes_emptied_groups() {
        let mut els = vec![el("g", "group", 0.0, None), el("h", "group", 0.0, Some("g"))];
        prune_empty_groups(&mut els);
        assert!(els.is_empty());
    }

    #[test]
    fn legacy_group_ids_become_group_elements() {
        let mut els = vec![el("a", "rect", 0.0, None), el("b", "rect", 1.0, None)];
        els[0].group_id = Some("G".into());
        els[1].group_id = Some("G".into());
        migrate_groups(&mut els);
        assert_eq!(els.iter().filter(|e| e.ty == "group").count(), 1);
        assert!(els.iter().filter(|e| e.ty == "rect").all(|e| e.parent_id.as_deref() == Some("G") && e.group_id.is_none()));
    }
}
