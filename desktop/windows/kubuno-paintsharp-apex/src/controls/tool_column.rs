//! `ToolColumn` - the tools column at the left of the canvas: one icon button per tool, the active one
//! highlighted, the web editor's toolbox. Clicking a tool raises `ToolSelected` with its id; the window sets
//! the tool on the canvas and calls [`ToolColumn::set_active`] back.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{AccessiblePart, Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::{EmptyEventArgs, Event};

use crate::Resources;

/// A tool picked in the column.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct ToolSelectedEventArgs {
    pub tool: String,
}

/// The tools, top to bottom: id and icon (a separator after the ids in [`SEPARATORS`]).
pub const TOOLS: [(&str, &str); 11] = [
    ("select", "MousePointer2"),
    ("node", "MousePointer"),
    ("rect", "Square"),
    ("ellipse", "Circle"),
    ("line", "Slash"),
    ("polygon", "Hexagon"),
    ("star", "Star"),
    ("pen", "PenTool"),
    ("text", "Type"),
    ("hand", "Hand"),
    ("zoom", "ZoomIn"),
];

const SEPARATORS: [&str; 2] = ["node", "text"];
const BUTTON: f32 = 36.0;
const GAP: f32 = 2.0;
const PAD: f32 = 4.0;

/// The localised name (and shortcut) of a tool.
pub fn tool_label(id: &str) -> String {
    match id {
        "select" => Resources::tool_select(),
        "node" => Resources::tool_node(),
        "rect" => Resources::tool_rect(),
        "ellipse" => Resources::tool_ellipse(),
        "line" => Resources::tool_line(),
        "polygon" => Resources::tool_polygon(),
        "star" => Resources::tool_star(),
        "pen" => Resources::tool_pen(),
        "text" => Resources::tool_text(),
        "hand" => Resources::tool_hand(),
        "zoom" => Resources::tool_zoom(),
        _ => "",
    }
    .to_string()
}

fn button_rect(i: usize) -> Rect {
    let seps = TOOLS[..i].iter().filter(|(id, _)| SEPARATORS.contains(id)).count() as f32;
    let top = PAD + i as f32 * (BUTTON + GAP) + seps * 8.0;
    Rect::new(PAD, top, PAD + BUTTON, top + BUTTON)
}

/// The tools column (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Apex")]
#[toolbox(icon = "wrench")]
#[default_event("ToolSelected")]
pub struct ToolColumn {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub tool_selected: Event<ToolSelectedEventArgs>,
    active: String,
    hot: Option<usize>,
}

impl Default for ToolColumn {
    fn default() -> Self {
        Self { base: ControlCore::default(), tool_selected: Event::default(), active: "select".into(), hot: None }
    }
}

impl ToolColumn {
    pub fn set_active(&mut self, tool: &str) {
        if self.active != tool {
            self.active = tool.to_string();
            self.invalidate();
        }
    }

    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        (0..TOOLS.len()).find(|i| button_rect(*i).contains(x, y))
    }
}

impl Control for ToolColumn {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: BUTTON + 2.0 * PAD, height: button_rect(TOOLS.len() - 1).bottom + PAD }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        let b = e.clip_rectangle;
        let c: &dyn Canvas = e.graphics;
        let t = c.theme();
        let at = |r: Rect| Rect::new(b.left + r.left, b.top + r.top, b.left + r.right, b.top + r.bottom);
        c.fill_rounded(&b, 0.0, &t.card_background);
        c.fill_rounded(&Rect::new(b.right - 1.0, b.top, b.right, b.bottom), 0.0, &t.divider);
        for (i, (id, icon)) in TOOLS.iter().enumerate() {
            let r = at(button_rect(i));
            let active = *id == self.active;
            if active {
                c.fill_rounded(&r, 6.0, &t.accent);
            } else if self.hot == Some(i) {
                c.fill_rounded(&r, 6.0, &t.row_hover);
            }
            let ink = if active { kubuno_drive_desktop_app_controls::Color::WHITE } else { t.text_primary };
            let (cx, cy) = ((r.left + r.right) / 2.0, (r.top + r.bottom) / 2.0);
            c.vector_icon(icon, &Rect::new(cx - 9.0, cy - 9.0, cx + 9.0, cy + 9.0), 18.0, &ink);
        }
        e.raise(self, "OnPaint");
    }

    fn tool_tip_at(&self, x: f32, y: f32) -> Option<String> {
        self.hit(x, y).map(|i| tool_label(TOOLS[i].0))
    }

    fn accessible_parts(&self) -> Vec<AccessiblePart> {
        use kubuno_desktop::controls::host::access::AccessRole;
        TOOLS.iter().enumerate().map(|(i, (id, _))| AccessiblePart { name: tool_label(id), role: AccessRole::Button, bounds: button_rect(i) }).collect()
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let h = self.hit(e.args().x, e.args().y);
        if h != self.hot {
            self.hot = h;
            self.invalidate();
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_leave(&mut self, e: &mut EventCx<'_, EmptyEventArgs>) {
        if self.hot.take().is_some() {
            self.invalidate();
        }
        e.raise(&*self, "OnMouseLeave");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if e.args().button == MouseButton::Left {
            if let Some(i) = self.hit(e.args().x, e.args().y) {
                let tool = TOOLS[i].0.to_string();
                self.set_active(&tool);
                self.raise_tool_selected(ToolSelectedEventArgs { tool });
            }
        }
        e.raise(&*self, "OnMouseDown");
    }
}
