//! `GlyphGrid` - the overview of the character set (the web's `OverviewGrid` / `GlyphCell`): the sections
//! (capitals, lowercase, digits, punctuation, accents) as a grid of cells. A drawn glyph shows its outline, an
//! empty one its template character greyed. A click opens the glyph in the editor; the open one is outlined.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect as UiRect, Size};
use kubuno_desktop::views::component::{Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_paintsharp_fonteditor_core::charset::{self, Section};
use kubuno_paintsharp_fonteditor_core::render::{render_cell, Palette, Path, Rgba, Surface};

use crate::platform::canvas_surface::CanvasSurface;
use crate::shared;
use crate::Resources;

/// The cell the user chose.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct GlyphChosenEventArgs {
    pub cp: u32,
}

const CELL: f64 = 46.0;
const GAP: f64 = 4.0;
const PAD: f64 = 8.0;
const TITLE_H: f64 = 26.0;

enum Item {
    Title(&'static str, f64),
    Cell(u32, f64, f64),
}

/// Lays the sections out for a grid `width` DIPs wide; returns the items and the total height.
fn layout(sections: &[Section], width: f64) -> (Vec<Item>, f64) {
    let cols = (((width - 2.0 * PAD + GAP) / (CELL + GAP)).floor() as usize).max(1);
    let mut items = Vec::new();
    let mut y = PAD;
    for s in sections {
        items.push(Item::Title(s.key, y));
        y += TITLE_H;
        for (i, cp) in s.cps.iter().enumerate() {
            let (col, row) = (i % cols, i / cols);
            items.push(Item::Cell(*cp, PAD + col as f64 * (CELL + GAP), y + row as f64 * (CELL + GAP)));
        }
        y += (s.cps.len().div_ceil(cols)) as f64 * (CELL + GAP) + 6.0;
    }
    (items, y + PAD)
}

fn section_title(key: &str) -> String {
    match key {
        "upper" => Resources::sec_upper(),
        "lower" => Resources::sec_lower(),
        "digits" => Resources::sec_digits(),
        "punct" => Resources::sec_punct(),
        _ => Resources::sec_accents(),
    }
    .to_string()
}

/// The overview grid (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("FontEditor")]
#[toolbox(icon = "grid-3x3")]
#[default_event("GlyphChosen")]
pub struct GlyphGrid {
    base: ControlCore,
    /// Occurs when the user clicks a cell.
    #[event]
    #[category("Action")]
    pub glyph_chosen: Event<GlyphChosenEventArgs>,
    bounds: UiRect,
    sections: Vec<Section>,
    /// The scroll offset, in DIPs.
    scroll: f64,
}

impl Default for GlyphGrid {
    fn default() -> Self {
        Self { base: ControlCore::default(), glyph_chosen: Event::default(), bounds: UiRect::new(0.0, 0.0, 300.0, 600.0), sections: charset::sections(), scroll: 0.0 }
    }
}

impl GlyphGrid {
    /// Repaints after the font or the open glyph changed.
    pub fn refresh(&mut self) {
        self.invalidate();
        kubuno_desktop::controls::host::request_repaint_after(0);
    }

    fn width(&self) -> f64 {
        f64::from((self.bounds.right - self.bounds.left).max(1.0))
    }

    fn height(&self) -> f64 {
        f64::from((self.bounds.bottom - self.bounds.top).max(1.0))
    }

    fn clamp_scroll(&mut self) {
        let (_, total) = layout(&self.sections, self.width());
        self.scroll = self.scroll.clamp(0.0, (total - self.height()).max(0.0));
    }
}

impl Control for GlyphGrid {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 300.0, height: 600.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        self.clamp_scroll();
        let (w, h) = (self.width(), self.height());
        let pal = Palette::dark();
        let (items, _) = layout(&self.sections, w);
        let scroll = self.scroll;
        let mut surface = CanvasSurface::begin(e.canvas(), self.bounds);
        let mut bg = Path::new();
        bg.rect(0.0, 0.0, w, h);
        surface.fill_path(&bg, pal.background, false);
        let current = shared::with(|s| s.cp);
        shared::with(|s| {
            let font = s.font();
            for item in &items {
                match item {
                    Item::Title(key, y) => {
                        let y = y - scroll;
                        if y > -TITLE_H && y < h {
                            surface.text(&section_title(key), PAD, y + 16.0, 12.0, pal.text_dim, false);
                        }
                    }
                    Item::Cell(cp, x, y) => {
                        let y = y - scroll;
                        if y < -CELL || y > h {
                            continue;
                        }
                        let mut cell = Path::new();
                        cell.rect(*x, y, CELL, CELL);
                        let open = current == Some(*cp);
                        surface.fill_path(&cell, if open { pal.accent.with_alpha(60) } else { Rgba::new(255, 255, 255, 10) }, false);
                        surface.stroke_path(&cell, if open { pal.accent } else { Rgba::new(255, 255, 255, 28) }, if open { 1.5 } else { 1.0 }, &[]);
                        render_cell(&mut surface, font, *cp, *x, y, CELL, &pal);
                    }
                }
            }
        });
        surface.end();
        e.raise(self, "OnPaint");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.focus();
        if e.args().button == MouseButton::Left {
            let (x, y) = (f64::from(e.args().x - self.bounds.left), f64::from(e.args().y - self.bounds.top) + self.scroll);
            let (items, _) = layout(&self.sections, self.width());
            let hit = items.iter().find_map(|i| match i {
                Item::Cell(cp, cx, cy) if x >= *cx && x < cx + CELL && y >= *cy && y < cy + CELL => Some(*cp),
                _ => None,
            });
            if let Some(cp) = hit {
                self.raise_glyph_chosen(GlyphChosenEventArgs { cp });
            }
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_wheel(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.scroll -= f64::from(e.args().delta) * 60.0;
        self.clamp_scroll();
        self.refresh();
        e.raise(&*self, "OnMouseWheel");
    }
}
