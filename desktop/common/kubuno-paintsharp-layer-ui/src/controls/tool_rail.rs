//! `ToolRail` - the column of tools at the left of the canvas (the web's `ToolRail.tsx`): one icon per tool, the
//! active one highlighted, a tooltip with the name and the shortcut. Clicking a tool raises `ToolSelected`.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{AccessiblePart, Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_drive_desktop_app_controls::Color;

use crate::Resources;

/// A tool of the rail: its id (as the canvas knows it), its Lucide icon and its shortcut letter.
pub const TOOLS: [(&str, &str, char); 9] = [
    ("brush", "Brush", 'B'),
    ("eraser", "Eraser", 'E'),
    ("bucket", "PaintBucket", 'G'),
    ("eyedropper", "Pipette", 'I'),
    ("rect_select", "SquareDashed", 'M'),
    ("ellipse_select", "Circle", 'M'),
    ("move", "Move", 'V'),
    ("hand", "Hand", 'H'),
    ("zoom", "ZoomIn", 'Z'),
];

/// The localised name of a tool.
pub fn tool_name(id: &str) -> String {
    match id {
        "brush" => Resources::tool_brush(),
        "eraser" => Resources::tool_eraser(),
        "bucket" => Resources::tool_bucket(),
        "eyedropper" => Resources::tool_eyedropper(),
        "rect_select" => Resources::tool_rect_select(),
        "ellipse_select" => Resources::tool_ellipse_select(),
        "move" => Resources::tool_move(),
        "hand" => Resources::tool_hand(),
        "zoom" => Resources::tool_zoom(),
        _ => "",
    }
    .to_string()
}

/// The user picked a tool.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct ToolSelectedEventArgs {
    pub tool: String,
}

const BUTTON: f32 = 36.0;
const PAD: f32 = 6.0;
const GAP: f32 = 2.0;

fn button_rect(i: usize) -> Rect {
    let top = PAD + i as f32 * (BUTTON + GAP);
    Rect::new(PAD, top, PAD + BUTTON, top + BUTTON)
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// The tool rail (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Layer")]
#[toolbox(icon = "brush")]
#[default_event("ToolSelected")]
pub struct ToolRail {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub tool_selected: Event<ToolSelectedEventArgs>,
    active: String,
    hot: Option<usize>,
}

impl Default for ToolRail {
    fn default() -> Self {
        Self { base: ControlCore::default(), tool_selected: Event::default(), active: "brush".into(), hot: None }
    }
}

impl ToolRail {
    /// Highlights `tool`.
    pub fn set_active(&mut self, tool: &str) {
        if self.active != tool {
            self.active = tool.to_string();
            self.invalidate();
        }
    }

    fn at(&self, x: f32, y: f32) -> Option<usize> {
        (0..TOOLS.len()).find(|&i| button_rect(i).contains(x, y))
    }
}

impl Control for ToolRail {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: BUTTON + 2.0 * PAD, height: PAD * 2.0 + TOOLS.len() as f32 * (BUTTON + GAP) }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        let b = e.clip_rectangle;
        let c: &dyn Canvas = e.graphics;
        let t = c.theme();
        let at = |r: Rect| Rect::new(b.left + r.left, b.top + r.top, b.left + r.right, b.top + r.bottom);
        c.fill_rounded(&b, 0.0, &t.card_background);
        c.fill_rounded(&Rect::new(b.right - 1.0, b.top, b.right, b.bottom), 0.0, &t.divider);
        for (i, (id, icon, _)) in TOOLS.iter().enumerate() {
            let r = at(button_rect(i));
            if *id == self.active {
                c.fill_rounded(&r, 6.0, &with_alpha(t.accent, 0.16));
            } else if self.hot == Some(i) {
                c.fill_rounded(&r, 6.0, &t.row_hover);
            }
            let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
            let ink = if *id == self.active { t.accent } else { t.text_primary };
            c.vector_icon(icon, &Rect::new(cx - 9.0, cy - 9.0, cx + 9.0, cy + 9.0), 18.0, &ink);
        }
        e.raise(self, "OnPaint");
    }

    fn tool_tip_at(&self, x: f32, y: f32) -> Option<String> {
        let (id, _, key) = TOOLS.get(self.at(x, y)?)?;
        Some(format!("{} ({key})", tool_name(id)))
    }

    fn accessible_parts(&self) -> Vec<AccessiblePart> {
        use kubuno_desktop::controls::host::access::AccessRole;
        TOOLS.iter().enumerate().map(|(i, (id, _, _))| AccessiblePart { name: tool_name(id), role: AccessRole::Button, bounds: button_rect(i) }).collect()
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if e.args().button == MouseButton::Left {
            if let Some(i) = self.at(e.args().x, e.args().y) {
                let tool = TOOLS[i].0.to_string();
                self.set_active(&tool);
                self.raise_tool_selected(ToolSelectedEventArgs { tool });
            }
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let h = self.at(e.args().x, e.args().y);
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
    fn every_button_is_hit_in_its_own_rectangle() {
        let rail = ToolRail::default();
        for i in 0..TOOLS.len() {
            let r = button_rect(i);
            assert_eq!(rail.at((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0), Some(i));
        }
        assert_eq!(rail.at(1.0, 1.0), None);
    }

    #[test]
    fn the_tool_ids_are_unique() {
        let mut ids: Vec<&str> = TOOLS.iter().map(|t| t.0).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), TOOLS.len());
    }
}
