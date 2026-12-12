//! `LayerTree` - the layers panel: the objects of the page as a tree, front-most first, each row with its
//! collapse chevron (groups), a kind icon, its name and the visibility and lock toggles. A click selects (Ctrl
//! adds to the selection), a double click renames, and a row can be dragged before, after or into another one
//! (the web's layers panel). The window gives it the rows ([`LayerTree::set_rows`]) and turns the commands it
//! raises into editor calls.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{AccessiblePart, Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::{EmptyEventArgs, Event};
use kubuno_drive_desktop_app_controls::Color;
use kubuno_paintsharp_apex_core::inspect::LayerRow;

use crate::Resources;

/// What the user asked of the tree: `select` (with `extend` for Ctrl), `visible`, `lock`, `collapse`,
/// `rename`, or `move` (`id` dropped on `target` at `zone`: `before`, `after` or `inside`).
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct LayerCommandEventArgs {
    pub command: String,
    pub id: String,
    pub target: String,
    pub zone: String,
    pub extend: bool,
}

const ROW_H: f32 = 26.0;
const PAD: f32 = 6.0;
const ICON: f32 = 16.0;
const INDENT: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Chevron,
    Name,
    Visible,
    Lock,
}

fn row_rect(i: usize, w: f32) -> Rect {
    Rect::new(0.0, i as f32 * ROW_H, w, (i + 1) as f32 * ROW_H)
}

/// The visibility and lock buttons, at the right end of a row.
fn toggles(row: Rect) -> (Rect, Rect) {
    let lock = Rect::new(row.right - PAD - ICON, row.top, row.right - PAD, row.bottom);
    let vis = Rect::new(lock.left - ICON - 2.0, row.top, lock.left - 2.0, row.bottom);
    (vis, lock)
}

fn chevron_rect(row: Rect, depth: usize) -> Rect {
    let l = row.left + PAD + depth as f32 * INDENT;
    Rect::new(l, row.top, l + ICON, row.bottom)
}

fn name_rect(row: Rect, depth: usize) -> Rect {
    let l = chevron_rect(row, depth).right + ICON + 4.0;
    Rect::new(l, row.top, toggles(row).0.left - 4.0, row.bottom)
}

fn kind_icon(kind: &str, group_open: bool) -> &'static str {
    match kind {
        "rect" => "Square",
        "ellipse" => "Circle",
        "path" => "PenTool",
        "text" => "Type",
        "image" => "Image",
        "group" if group_open => "FolderOpen",
        "group" => "Folder",
        _ => "Square",
    }
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// The layers tree (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Apex")]
#[toolbox(icon = "layers")]
#[default_event("LayerCommand")]
pub struct LayerTree {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub layer_command: Event<LayerCommandEventArgs>,
    rows: Vec<LayerRow>,
    hot: Option<(usize, Part)>,
    pressed: Option<(usize, Part)>,
    /// The drop target while a row is dragged: the row and the zone.
    drop: Option<(usize, &'static str)>,
    dragging: bool,
}

#[allow(clippy::derivable_impls)]
impl Default for LayerTree {
    fn default() -> Self {
        Self { base: ControlCore::default(), layer_command: Event::default(), rows: Vec::new(), hot: None, pressed: None, drop: None, dragging: false }
    }
}

impl LayerTree {
    pub fn set_rows(&mut self, rows: Vec<LayerRow>) {
        if self.rows != rows {
            self.rows = rows;
            self.invalidate();
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<(usize, Part)> {
        if y < 0.0 {
            return None;
        }
        let i = (y / ROW_H) as usize;
        let l = self.rows.get(i)?;
        let w = self.size().width;
        let row = row_rect(i, w);
        let (vis, lock) = toggles(row);
        let part = if vis.contains(x, y) {
            Part::Visible
        } else if lock.contains(x, y) {
            Part::Lock
        } else if l.is_group && chevron_rect(row, l.depth).contains(x, y) {
            Part::Chevron
        } else {
            Part::Name
        };
        Some((i, part))
    }

    fn command(&mut self, command: &str, i: usize, extend: bool) {
        let id = self.rows.get(i).map(|r| r.id.clone()).unwrap_or_default();
        self.raise_layer_command(LayerCommandEventArgs { command: command.to_string(), id, extend, ..Default::default() });
    }

    /// The zone of a drop at height `y` inside row `i`: the top quarter above it, the bottom quarter below it,
    /// the middle into it when it is a group.
    fn zone_at(&self, i: usize, y: f32) -> &'static str {
        let frac = (y - i as f32 * ROW_H) / ROW_H;
        if frac < 0.3 {
            "before"
        } else if frac > 0.7 || !self.rows.get(i).is_some_and(|r| r.is_group) {
            "after"
        } else {
            "inside"
        }
    }
}

impl Control for LayerTree {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 240.0, height: (self.rows.len().max(1) as f32 * ROW_H).max(ROW_H * 3.0) }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        let b = e.clip_rectangle;
        let c: &dyn Canvas = e.graphics;
        let t = c.theme();
        let w = b.right - b.left;
        let at = |r: Rect| Rect::new(b.left + r.left, b.top + r.top, b.left + r.right, b.top + r.bottom);
        let icon = |name: &'static str, r: Rect, ink: &Color| {
            let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
            c.vector_icon(name, &Rect::new(cx - 6.5, cy - 6.5, cx + 6.5, cy + 6.5), 13.0, ink);
        };
        c.fill_rounded(&b, 0.0, &t.card_background);
        if self.rows.is_empty() {
            c.text(Resources::layers_empty(), &Rect::new(b.left + PAD * 2.0, b.top + 10.0, b.right - PAD * 2.0, b.top + 60.0), &c.formats().caption_wrap, &t.text_tertiary, false);
        }
        for (i, l) in self.rows.iter().enumerate() {
            let row = row_rect(i, w);
            let hot_row = matches!(self.hot, Some((j, _)) if j == i);
            if l.selected {
                c.fill_rounded(&at(row), 0.0, &with_alpha(t.accent, 0.12));
            } else if hot_row {
                c.fill_rounded(&at(row), 0.0, &t.row_hover);
            }
            let dim = !l.visible || l.inherited_hidden;
            let ink = if dim { t.text_tertiary } else { t.text_primary };
            if l.is_group {
                icon(if l.collapsed { "ChevronRight" } else { "ChevronDown" }, at(chevron_rect(row, l.depth)), &t.text_secondary);
            }
            let kind_r = Rect::new(chevron_rect(row, l.depth).right, row.top, chevron_rect(row, l.depth).right + ICON, row.bottom);
            icon(kind_icon(l.kind, l.is_group && !l.collapsed), at(kind_r), &ink);
            c.text_ellipsis(&l.name, &at(name_rect(row, l.depth)), &c.formats().caption, &ink);
            let (vis, lock) = toggles(row);
            let eye_ink = if hot_row { t.text_secondary } else { with_alpha(t.text_tertiary, if l.visible { 0.6 } else { 1.0 }) };
            icon(if l.visible { "Eye" } else { "EyeOff" }, at(vis), &eye_ink);
            if l.locked || l.inherited_locked || hot_row {
                icon(if l.locked { "Lock" } else { "LockOpen" }, at(lock), &if l.locked { t.text_primary } else { with_alpha(t.text_tertiary, 0.6) });
            }
        }
        // The drop marker.
        if let (true, Some((i, zone))) = (self.dragging, self.drop) {
            let row = at(row_rect(i, w));
            match zone {
                "before" => c.fill_rounded(&Rect::new(row.left, row.top - 1.0, row.right, row.top + 1.0), 0.0, &t.accent),
                "after" => c.fill_rounded(&Rect::new(row.left, row.bottom - 1.0, row.right, row.bottom + 1.0), 0.0, &t.accent),
                _ => c.stroke_rounded(&row, 2.0, &t.accent),
            }
        }
        e.raise(self, "OnPaint");
    }

    fn accessible_parts(&self) -> Vec<AccessiblePart> {
        use kubuno_desktop::controls::host::access::AccessRole;
        let w = self.size().width;
        self.rows.iter().enumerate().map(|(i, r)| AccessiblePart { name: r.name.clone(), role: AccessRole::ListItem, bounds: row_rect(i, w) }).collect()
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if e.args().button == MouseButton::Left {
            let a = *e.args();
            let h = self.hit(a.x, a.y);
            if a.clicks >= 2 {
                self.pressed = None;
                if let Some((i, Part::Name)) = h {
                    self.command("rename", i, false);
                }
            } else {
                self.pressed = h;
                self.dragging = false;
                self.drop = None;
            }
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = *e.args();
        let h = self.hit(a.x, a.y);
        if h != self.hot {
            self.hot = h;
            self.invalidate();
        }
        if a.button == MouseButton::Left {
            if let Some((from, Part::Name)) = self.pressed {
                if let Some((i, _)) = h {
                    if i != from || self.dragging {
                        self.dragging = i != from || self.dragging;
                        self.drop = (i != from).then(|| (i, self.zone_at(i, a.y)));
                        self.invalidate();
                    }
                }
            }
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = *e.args();
        let h = self.hit(a.x, a.y);
        let pressed = self.pressed.take();
        if self.dragging {
            if let (Some((from, _)), Some((to, zone))) = (pressed, self.drop) {
                let (id, target) = (self.rows[from].id.clone(), self.rows[to].id.clone());
                self.raise_layer_command(LayerCommandEventArgs { command: "move".into(), id, target, zone: zone.into(), extend: false });
            }
        } else if let Some((i, part)) = pressed.filter(|p| Some(*p) == h) {
            match part {
                Part::Chevron => self.command("collapse", i, false),
                Part::Name => self.command("select", i, a.mods.ctrl || a.mods.shift),
                Part::Visible => self.command("visible", i, false),
                Part::Lock => self.command("lock", i, false),
            }
        }
        self.dragging = false;
        self.drop = None;
        self.invalidate();
        e.raise(&*self, "OnMouseUp");
    }

    fn on_mouse_leave(&mut self, e: &mut EventCx<'_, EmptyEventArgs>) {
        if self.hot.take().is_some() {
            self.invalidate();
        }
        e.raise(&*self, "OnMouseLeave");
    }
}
