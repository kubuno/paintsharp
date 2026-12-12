//! `MediaList` - the media bin (the web's « Média » panel): the project's media, each a type icon, its name and
//! a line saying what it is (type, duration, size) and how many clips use it. A click selects, a double click
//! asks to add the media to the timeline at the playhead.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{AccessiblePart, Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_drive_desktop_app_controls::Color;

use crate::Resources;

fn with_alpha(c: Color, a: f32) -> Color {
    Color { a: c.a * a, ..c }
}

/// One media as the bin shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaRow {
    pub id: String,
    /// `video | audio | image | other`, for the icon.
    pub kind: String,
    pub name: String,
    /// « Video · 0:04 · 1.0 MB · 2 clips ».
    pub detail: String,
}

fn kind_icon(kind: &str) -> &'static str {
    match kind {
        "audio" => "Music",
        "image" => "Image",
        "video" => "Film",
        _ => "Film",
    }
}

/// The user clicked or double-clicked a row.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct MediaEventArgs {
    pub id: String,
}

const HEADER_H: f32 = 32.0;
const ROW_H: f32 = 48.0;
const PAD: f32 = 10.0;
const ICON_W: f32 = 28.0;

fn row_rect(i: usize, w: f32) -> Rect {
    let top = HEADER_H + 1.0 + i as f32 * ROW_H;
    Rect::new(0.0, top, w, top + ROW_H)
}

/// The media bin (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Motion")]
#[toolbox(icon = "film")]
#[default_event("MediaSelected")]
pub struct MediaList {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub media_selected: Event<MediaEventArgs>,
    #[event]
    #[category("Action")]
    pub media_activated: Event<MediaEventArgs>,
    rows: Vec<MediaRow>,
    selected: String,
    hot: Option<usize>,
}

#[allow(clippy::derivable_impls)]
impl Default for MediaList {
    fn default() -> Self {
        Self { base: ControlCore::default(), media_selected: Event::default(), media_activated: Event::default(), rows: Vec::new(), selected: String::new(), hot: None }
    }
}

impl MediaList {
    /// Replaces the list.
    pub fn set_rows(&mut self, rows: Vec<MediaRow>) {
        if self.rows != rows {
            self.rows = rows;
            if !self.rows.iter().any(|r| r.id == self.selected) {
                self.selected.clear();
            }
            self.invalidate();
        }
    }

    /// The selected media's id (empty when none).
    pub fn selected(&self) -> &str {
        &self.selected
    }

    fn row_at(&self, x: f32, y: f32) -> Option<usize> {
        let w = self.size().width;
        (0..self.rows.len()).find(|&i| row_rect(i, w).contains(x, y))
    }
}

impl Control for MediaList {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 260.0, height: HEADER_H + 1.0 + self.rows.len().max(1) as f32 * ROW_H }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        let b = e.clip_rectangle;
        let c: &dyn Canvas = e.graphics;
        let t = c.theme();
        let w = b.right - b.left;
        let at = |r: Rect| Rect::new(b.left + r.left, b.top + r.top, b.left + r.right, b.top + r.bottom);
        c.fill_rounded(&b, 0.0, &t.card_background);
        c.text(&Resources::media_header().replace("{n}", &self.rows.len().to_string()), &at(Rect::new(PAD, 0.0, w - PAD, HEADER_H)), &c.formats().caption_strong, &t.text_secondary, false);
        c.fill_rounded(&at(Rect::new(0.0, HEADER_H, w, HEADER_H + 1.0)), 0.0, &t.divider);
        if self.rows.is_empty() {
            c.text(Resources::media_empty(), &at(Rect::new(PAD, HEADER_H + 10.0, w - PAD, HEADER_H + 70.0)), &c.formats().caption_wrap, &t.text_tertiary, false);
            e.raise(self, "OnPaint");
            return;
        }
        for (i, row) in self.rows.iter().enumerate() {
            let rr = row_rect(i, w);
            if rr.top > b.bottom - b.top {
                break;
            }
            let selected = row.id == self.selected;
            if selected {
                c.fill_rounded(&at(rr), 0.0, &with_alpha(t.accent, 0.12));
            } else if self.hot == Some(i) {
                c.fill_rounded(&at(rr), 0.0, &t.row_hover);
            }
            let (icx, icy) = (b.left + PAD + ICON_W / 2.0, b.top + rr.top + ROW_H / 2.0);
            c.fill_rounded(&Rect::new(icx - ICON_W / 2.0, icy - 14.0, icx + ICON_W / 2.0, icy + 14.0), 4.0, &with_alpha(t.text_primary, 0.08));
            c.vector_icon(kind_icon(&row.kind), &Rect::new(icx - 7.5, icy - 7.5, icx + 7.5, icy + 7.5), 15.0, &t.text_secondary);
            let left = b.left + PAD + ICON_W + 8.0;
            let name_r = Rect::new(left, b.top + rr.top + 6.0, b.right - PAD, b.top + rr.top + 25.0);
            c.text_ellipsis(&row.name, &name_r, &c.formats().body, if selected { &t.accent } else { &t.text_primary });
            let detail_r = Rect::new(left, b.top + rr.top + 25.0, b.right - PAD, b.top + rr.top + 43.0);
            c.text_ellipsis(&row.detail, &detail_r, &c.formats().caption, &t.text_tertiary);
        }
        e.raise(self, "OnPaint");
    }

    fn accessible_parts(&self) -> Vec<AccessiblePart> {
        use kubuno_desktop::controls::host::access::AccessRole;
        let w = self.size().width;
        self.rows.iter().enumerate().map(|(i, r)| AccessiblePart { name: format!("{}, {}", r.name, r.detail), role: AccessRole::ListItem, bounds: row_rect(i, w) }).collect()
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if e.args().button == MouseButton::Left {
            if let Some(i) = self.row_at(e.args().x, e.args().y) {
                let id = self.rows[i].id.clone();
                self.selected = id.clone();
                self.invalidate();
                if e.args().clicks >= 2 {
                    self.raise_media_activated(MediaEventArgs { id });
                } else {
                    self.raise_media_selected(MediaEventArgs { id });
                }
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
