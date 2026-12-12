//! `SceneTree` - the scene's outliner (the web's object list): every object with its type icon, its name and an
//! eye to show / hide it; the selected ones are highlighted. A click selects (Ctrl or Shift adds), the eye toggles
//! the visibility. The window fills the rows from the viewport's editor with [`SceneTree::set_rows`].

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{AccessiblePart, Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_desktop_gfx::Color;

use crate::Resources;

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// One object as the outliner shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TreeRow {
    pub id: String,
    pub name: String,
    /// The `primType` (for the icon).
    pub kind: String,
    pub visible: bool,
    pub locked: bool,
    pub selected: bool,
}

fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "sphere" | "icosphere" => "Circle",
        "cylinder" | "capsule" => "Cylinder",
        "cone" => "Cone",
        "plane" => "Square",
        "torus" | "torusknot" => "Orbit",
        "container" => "Boxes",
        _ => "Box",
    }
}

/// A row was clicked (`toggle_visible`: its eye; otherwise a selection, `additive` with Ctrl or Shift).
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct TreeClickEventArgs {
    pub id: String,
    pub toggle_visible: bool,
    pub additive: bool,
}

const HEADER_H: f32 = 30.0;
const ROW_H: f32 = 28.0;
const PAD: f32 = 8.0;
const ICON_W: f32 = 17.0;
const GAP: f32 = 6.0;
const EYE_W: f32 = 26.0;

fn row_rect(i: usize, w: f32) -> Rect {
    let top = HEADER_H + 1.0 + i as f32 * ROW_H;
    Rect::new(0.0, top, w, top + ROW_H)
}

fn eye_rect(i: usize, w: f32) -> Rect {
    let r = row_rect(i, w);
    Rect::new(w - PAD - EYE_W, r.top, w - PAD, r.bottom)
}

/// The outliner (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Vertex")]
#[toolbox(icon = "layers")]
#[default_event("RowClicked")]
pub struct SceneTree {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub row_clicked: Event<TreeClickEventArgs>,
    rows: Vec<TreeRow>,
    hot: Option<usize>,
}

#[allow(clippy::derivable_impls)]
impl Default for SceneTree {
    fn default() -> Self {
        Self { base: ControlCore::default(), row_clicked: Event::default(), rows: Vec::new(), hot: None }
    }
}

impl SceneTree {
    /// Replaces the rows (scene order, the newest last).
    pub fn set_rows(&mut self, rows: Vec<TreeRow>) {
        if self.rows != rows {
            self.rows = rows;
            self.invalidate();
        }
    }

    fn row_at(&self, x: f32, y: f32) -> Option<usize> {
        let w = self.size().width;
        (0..self.rows.len()).find(|&i| row_rect(i, w).contains(x, y))
    }
}

impl Control for SceneTree {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 240.0, height: HEADER_H + 1.0 + self.rows.len().max(1) as f32 * ROW_H }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        let b = e.clip_rectangle;
        let c: &dyn Canvas = e.graphics;
        let t = c.theme();
        let w = b.right - b.left;
        let at = |r: Rect| Rect::new(b.left + r.left, b.top + r.top, b.left + r.right, b.top + r.bottom);
        c.fill_rounded(&b, 0.0, &t.card_background);
        c.text(Resources::panel_scene(), &at(Rect::new(PAD, 0.0, w - PAD, HEADER_H)), &c.formats().caption_strong, &t.text_secondary, false);
        c.fill_rounded(&at(Rect::new(0.0, HEADER_H, w, HEADER_H + 1.0)), 0.0, &t.divider);
        if self.rows.is_empty() {
            c.text(Resources::panel_scene_empty(), &at(Rect::new(PAD, HEADER_H + 10.0, w - PAD, HEADER_H + 10.0 + ROW_H * 2.0)), &c.formats().caption_wrap, &t.text_tertiary, false);
            e.raise(self, "OnPaint");
            return;
        }
        for (i, row) in self.rows.iter().enumerate() {
            let rr = row_rect(i, w);
            if row.selected {
                c.fill_rounded(&at(rr), 0.0, &with_alpha(t.accent, 0.12));
            } else if self.hot == Some(i) {
                c.fill_rounded(&at(rr), 0.0, &t.row_hover);
            }
            let dim = if row.visible { 1.0 } else { 0.45 };
            let (icx, icy) = (b.left + PAD + ICON_W / 2.0, b.top + rr.top + ROW_H / 2.0);
            c.vector_icon(kind_icon(&row.kind), &Rect::new(icx - 6.5, icy - 6.5, icx + 6.5, icy + 6.5), 13.0, &with_alpha(t.text_secondary, dim));
            let name_r = Rect::new(b.left + PAD + ICON_W + GAP, b.top + rr.top, b.left + w - PAD - EYE_W - GAP, b.top + rr.bottom);
            let name_color = if row.selected { t.accent } else { with_alpha(t.text_primary, dim) };
            c.text_ellipsis(&row.name, &name_r, &c.formats().caption, &name_color);
            let er = eye_rect(i, w);
            let (ecx, ecy) = (b.left + (er.left + er.right) / 2.0, b.top + (er.top + er.bottom) / 2.0);
            let icon = if row.locked { "Lock" } else if row.visible { "Eye" } else { "EyeOff" };
            c.vector_icon(icon, &Rect::new(ecx - 7.0, ecy - 7.0, ecx + 7.0, ecy + 7.0), 14.0, &with_alpha(t.text_secondary, if row.visible || row.locked { 0.9 } else { 0.5 }));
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
            let (x, y) = (e.args().x, e.args().y);
            if let Some(i) = self.row_at(x, y) {
                let w = self.size().width;
                let id = self.rows[i].id.clone();
                let on_eye = eye_rect(i, w).contains(x, y);
                let mods = e.args().mods;
                self.raise_row_clicked(TreeClickEventArgs { id, toggle_visible: on_eye, additive: mods.ctrl || mods.shift });
            }
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let h = self.row_at(e.args().x, e.args().y);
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
