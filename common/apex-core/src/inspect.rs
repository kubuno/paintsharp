//! What the side panels show of the editor: the layers tree rows and the properties of the selection. Both are
//! plain data, so the window only has to draw / bind them.

use crate::editor::Editor;
use crate::element::{Element, Fill, Kind};
use crate::tree::{children_of, eff_hidden, eff_locked, ROOT};

/// One row of the layers panel.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerRow {
    pub id: String,
    pub name: String,
    /// Nesting level (0 = top level).
    pub depth: usize,
    /// `rect`, `ellipse`, `path`, `text`, `group`, `image` or `other`.
    pub kind: &'static str,
    pub is_group: bool,
    pub collapsed: bool,
    pub visible: bool,
    pub locked: bool,
    pub selected: bool,
    /// Hidden or locked through a container.
    pub inherited_hidden: bool,
    pub inherited_locked: bool,
}

fn kind_name(el: &Element) -> &'static str {
    match el.kind() {
        Kind::Rect => "rect",
        Kind::Ellipse => "ellipse",
        Kind::Path => "path",
        Kind::Text => "text",
        Kind::Group | Kind::Symmetry => "group",
        Kind::Image => "image",
        Kind::Unknown => "other",
    }
}

/// The rows of the layers tree, front-most first (the top of the panel is the top of the stack); the content
/// of a collapsed group is left out. Symmetry clones are derived, so they are not listed.
pub fn layer_rows(ed: &Editor) -> Vec<LayerRow> {
    fn walk(ed: &Editor, parent: &str, depth: usize, out: &mut Vec<LayerRow>) {
        let els = &ed.doc.elements;
        for el in children_of(els, parent).into_iter().rev() {
            if el.sym_of.is_some() {
                continue;
            }
            let is_group = el.is_container();
            let collapsed = is_group && el.collapsed == Some(true);
            out.push(LayerRow {
                id: el.id.clone(),
                name: el.name.clone(),
                depth,
                kind: kind_name(el),
                is_group,
                collapsed,
                visible: el.visible,
                locked: el.locked,
                selected: ed.is_selected(&el.id),
                inherited_hidden: el.visible && eff_hidden(els, el),
                inherited_locked: !el.locked && eff_locked(els, el),
            });
            if is_group && !collapsed {
                walk(ed, &el.id, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(ed, ROOT, 0, &mut out);
    out
}

/// The properties of the selection, as the properties panel shows them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Inspect {
    pub count: usize,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rotation: f64,
    /// Rotation applies to a single leaf only.
    pub can_rotate: bool,
    pub has_fill: bool,
    pub fill_color: String,
    pub fill_opacity: f64,
    pub has_stroke: bool,
    pub stroke_color: String,
    pub stroke_width: f64,
    pub stroke_opacity: f64,
    pub cap: String,
    pub join: String,
    pub dashed: bool,
    pub opacity: f64,
    pub is_rect: bool,
    pub radius: f64,
    pub is_text: bool,
    pub text: String,
    pub font_size: f64,
    pub bold: bool,
    pub italic: bool,
    pub text_align: String,
    pub can_group: bool,
    pub can_ungroup: bool,
}

/// The properties of the selection, `None` when nothing is selected. The paint is the one of the first leaf
/// (the web's inspector does the same for a mixed selection).
pub fn inspect(ed: &Editor) -> Option<Inspect> {
    if ed.selection.is_empty() {
        return None;
    }
    let leaves = ed.selected_leaves();
    let first = leaves.first().copied();
    let geo = ed.geometry().unwrap_or_default();
    let single = ed.single_leaf();
    let mut i = Inspect {
        count: ed.selection.len(),
        x: geo.x,
        y: geo.y,
        w: geo.w,
        h: geo.h,
        rotation: single.map_or(0.0, |e| e.rotation),
        can_rotate: single.is_some(),
        fill_color: "#4a90d9".into(),
        fill_opacity: 100.0,
        stroke_color: "#1a1a1a".into(),
        stroke_width: 2.0,
        stroke_opacity: 100.0,
        cap: "butt".into(),
        join: "miter".into(),
        opacity: first.map_or(100.0, |e| e.opacity),
        font_size: 32.0,
        text_align: "left".into(),
        can_group: ed.selection.len() >= 2,
        can_ungroup: ed.selected().iter().any(|e| e.ty == "group"),
        ..Inspect::default()
    };
    if let Some(e) = first {
        if let Fill::Solid { color, opacity } = &e.fill {
            i.has_fill = true;
            i.fill_color = color.clone();
            i.fill_opacity = *opacity;
        }
        if let Some(s) = e.stroke.as_ref().filter(|s| s.width > 0.0) {
            i.has_stroke = true;
            i.stroke_color = s.color.clone();
            i.stroke_width = s.width;
            i.stroke_opacity = s.opacity;
            i.cap = s.cap.clone().unwrap_or_else(|| "butt".into());
            i.join = s.join.clone().unwrap_or_else(|| "miter".into());
            i.dashed = !s.dash_array.is_empty();
        }
        i.is_rect = e.kind() == Kind::Rect;
        i.radius = e.corner_radius.unwrap_or(0.0);
        if e.kind() == Kind::Text {
            i.is_text = true;
            i.text = e.text.clone().unwrap_or_default();
            i.font_size = e.font_size.unwrap_or(16.0);
            i.bold = e.font_weight.unwrap_or(400.0) >= 600.0;
            i.italic = e.italic == Some(true);
            i.text_align = e.align.clone().unwrap_or_else(|| "left".into());
        }
    }
    Some(i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::tests::{add_rect, editor};

    #[test]
    fn rows_list_the_tree_front_first_and_hide_collapsed_content() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 0.0, 0.0, 10.0, 10.0);
        let b = add_rect(&mut ed, 20.0, 0.0, 10.0, 10.0);
        let c = add_rect(&mut ed, 40.0, 0.0, 10.0, 10.0);
        ed.select(vec![a.clone(), b.clone()]);
        let g = ed.group_selection().expect("group");
        let rows = layer_rows(&ed);
        let got: Vec<(&str, usize)> = rows.iter().map(|r| (r.id.as_str(), r.depth)).collect();
        assert_eq!(got, vec![(c.as_str(), 0), (g.as_str(), 0), (b.as_str(), 1), (a.as_str(), 1)]);
        assert!(rows[1].is_group && rows[1].selected);
        ed.set_collapsed(&g, true);
        assert_eq!(layer_rows(&ed).len(), 2);
    }

    #[test]
    fn the_inspector_reads_the_first_leaf_and_nothing_when_empty() {
        let mut ed = editor();
        assert!(inspect(&ed).is_none());
        let a = add_rect(&mut ed, 5.0, 6.0, 70.0, 80.0);
        ed.select_only(&a);
        ed.set_stroke_width(4.0);
        let i = inspect(&ed).expect("inspect");
        assert_eq!((i.x, i.y, i.w, i.h), (5.0, 6.0, 70.0, 80.0));
        assert!(i.has_fill && i.has_stroke && i.can_rotate && i.is_rect && !i.can_group);
        assert_eq!((i.stroke_width, i.fill_color.as_str()), (4.0, "#4a90d9"));
        ed.set_stroke_none();
        assert!(inspect(&ed).is_some_and(|i| !i.has_stroke));
    }
}
