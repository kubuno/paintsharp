//! `LayerList` - the layers of the document, top first (the web's `LayersPanel.tsx`): each row has its visibility
//! and lock toggles and its name (indented inside groups); a click makes the layer active, a double click asks to
//! rename it. The window turns the commands into the editor's operations.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{AccessiblePart, Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_drive_desktop_app_controls::Color;

/// A layer as the list shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayerRow {
    pub id: String,
    pub name: String,
    pub visible: bool,
    pub locked: bool,
    pub depth: usize,
    pub is_group: bool,
}

/// What the user asked of a layer: `activate`, `visible`, `lock`, `rename`.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct LayersCommandEventArgs {
    pub command: String,
    pub id: String,
    pub name: String,
    /// A number or a key the command carries (opacity, blend mode).
    pub value: String,
}

const ROW_H: f32 = 30.0;
const PAD: f32 = 8.0;
const ICON_W: f32 = 18.0;
const GAP: f32 = 4.0;
const INDENT: f32 = 14.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Visible,
    Lock,
    Name,
}

fn row_rect(i: usize, w: f32) -> Rect {
    let top = i as f32 * ROW_H;
    Rect::new(0.0, top, w, top + ROW_H)
}

fn parts(row: Rect, depth: usize) -> [(Part, Rect); 3] {
    let left = row.left + PAD;
    let r = |l: f32| Rect::new(l, row.top, l + ICON_W, row.bottom);
    let name_l = left + 2.0 * (ICON_W + GAP) + depth as f32 * INDENT;
    [(Part::Visible, r(left)), (Part::Lock, r(left + ICON_W + GAP)), (Part::Name, Rect::new(name_l, row.top, (row.right - PAD).max(name_l), row.bottom))]
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// The layers list (see the module doc).
#[derive(kubuno_desktop::views::component::Component, Default)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Layer")]
#[toolbox(icon = "layers")]
#[default_event("LayersCommand")]
pub struct LayerList {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub layers_command: Event<LayersCommandEventArgs>,
    layers: Vec<LayerRow>,
    active: String,
    hot: Option<(usize, Part)>,
}

impl LayerList {
    pub fn set_layers(&mut self, layers: Vec<LayerRow>, active: String) {
        if self.layers != layers || self.active != active {
            self.layers = layers;
            self.active = active;
            self.invalidate();
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<(usize, Part)> {
        let w = self.size().width;
        (0..self.layers.len()).find_map(|i| {
            let row = row_rect(i, w);
            row.contains(x, y).then(|| {
                let part = parts(row, self.layers[i].depth).into_iter().find(|(_, r)| r.contains(x, y)).map_or(Part::Name, |(p, _)| p);
                (i, part)
            })
        })
    }

    fn command(&mut self, command: &str, i: usize) {
        let Some(l) = self.layers.get(i) else { return };
        let args = LayersCommandEventArgs { command: command.to_string(), id: l.id.clone(), name: l.name.clone(), value: String::new() };
        self.raise_layers_command(args);
    }
}

impl Control for LayerList {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 240.0, height: self.layers.len().max(1) as f32 * ROW_H }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        let b = e.clip_rectangle;
        let c: &dyn Canvas = e.graphics;
        let t = c.theme();
        let w = b.right - b.left;
        let at = |r: Rect| Rect::new(b.left + r.left, b.top + r.top, b.left + r.right, b.top + r.bottom);
        c.fill_rounded(&b, 0.0, &t.card_background);
        for (i, l) in self.layers.iter().enumerate() {
            let row = row_rect(i, w);
            if l.id == self.active {
                c.fill_rounded(&at(row), 0.0, &with_alpha(t.accent, 0.14));
            } else if self.hot.is_some_and(|(j, _)| j == i) {
                c.fill_rounded(&at(row), 0.0, &t.row_hover);
            }
            c.fill_rounded(&at(Rect::new(0.0, row.bottom - 1.0, w, row.bottom)), 0.0, &t.divider);
            for (part, r) in parts(row, l.depth) {
                let r = at(r);
                let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
                let hot = self.hot == Some((i, part));
                let ink = if hot { t.text_primary } else { t.text_secondary };
                let icon = |name: &'static str, ink: &Color| c.vector_icon(name, &Rect::new(cx - 7.0, cy - 7.0, cx + 7.0, cy + 7.0), 14.0, ink);
                match part {
                    Part::Visible => icon(if l.visible { "Eye" } else { "EyeOff" }, &if l.visible { ink } else { t.text_tertiary }),
                    Part::Lock => {
                        if l.locked || hot {
                            icon(if l.locked { "Lock" } else { "LockOpen" }, &if l.locked { ink } else { t.text_tertiary });
                        }
                    }
                    Part::Name => {
                        let ink = if l.visible { t.text_primary } else { t.text_tertiary };
                        let r = if l.is_group { Rect::new(r.left + ICON_W, r.top, r.right, r.bottom) } else { r };
                        if l.is_group {
                            c.vector_icon("Folder", &Rect::new(r.left - ICON_W + 2.0, cy - 7.0, r.left - ICON_W + 16.0, cy + 7.0), 14.0, &t.text_secondary);
                        }
                        c.text_ellipsis(&l.name, &r, &c.formats().caption, &ink);
                    }
                }
            }
        }
        e.raise(self, "OnPaint");
    }

    fn accessible_parts(&self) -> Vec<AccessiblePart> {
        use kubuno_desktop::controls::host::access::AccessRole;
        let w = self.size().width;
        let mut out = Vec::new();
        for (i, l) in self.layers.iter().enumerate() {
            for (part, r) in parts(row_rect(i, w), l.depth) {
                let (name, role) = match part {
                    Part::Visible => (format!("{} - {}", l.name, if l.visible { "visible" } else { "hidden" }), AccessRole::Button),
                    Part::Lock => (format!("{} - {}", l.name, if l.locked { "locked" } else { "unlocked" }), AccessRole::Button),
                    Part::Name => (l.name.clone(), AccessRole::ListItem),
                };
                out.push(AccessiblePart { name, role, bounds: r });
            }
        }
        out
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if e.args().button == MouseButton::Left {
            if let Some((i, part)) = self.hit(e.args().x, e.args().y) {
                match part {
                    Part::Visible => self.command("visible", i),
                    Part::Lock => self.command("lock", i),
                    Part::Name if e.args().clicks >= 2 => self.command("rename", i),
                    Part::Name => self.command("activate", i),
                }
            }
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let h = self.hit(e.args().x, e.args().y);
        if h != self.hot {
            self.hot = h;
            self.invalidate();
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_leave(&mut self, e: &mut EventCx<'_, kubuno_desktop::views::events::EmptyEventArgs>) {
        if self.hot.take().is_some() {
            self.invalidate();
        }
        e.raise(&*self, "OnMouseLeave");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_of_a_row_do_not_overlap_and_follow_each_other() {
        let row = row_rect(1, 240.0);
        let p = parts(row, 0);
        assert!(p[0].1.right <= p[1].1.left && p[1].1.right <= p[2].1.left);
        for (_, r) in p {
            assert!(r.top == row.top && r.bottom == row.bottom);
        }
    }

    #[test]
    fn groups_indent_their_children() {
        let row = row_rect(0, 240.0);
        assert!(parts(row, 2)[2].1.left > parts(row, 0)[2].1.left);
    }
}
