//! `PageList` - the thumbnails panel (the web's `PageThumbnails`): one live thumbnail per page drawn by the shared
//! painters at the panel's width, its number below; a click selects the page, dragging a thumbnail reorders, a right
//! click asks for the page menu, and the footer button adds a blank page after the current one.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::graphics::{Color, Font, FontStyle, Pen, PointF};
use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{Control, ControlCore, EventCx, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_paintsharp_pdfwriter_core::render::{render_annotations, render_page_base, RenderOptions};

use super::surface::GfxSurface;
use super::Shared;
use crate::Resources;

const PAD: f32 = 10.0;
const GAP: f32 = 6.0;
const NUMBER_H: f32 = 18.0;
const FOOTER_H: f32 = 44.0;
const ACCENT: Color = Color::rgb(0x1a, 0x73, 0xe8);

/// A change the panel made to the document (page chosen, page moved) or asks the window for.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct PageListEventArgs {
    /// `select`, `reorder`, `new`, `menu`.
    pub action: String,
    /// The page the action is about (0-based); for `reorder` the destination.
    pub index: usize,
    /// For `menu`: where (control DIP).
    pub x: f32,
    pub y: f32,
}

/// The thumbnails panel (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("PdfWriter")]
#[toolbox(icon = "gallery-vertical")]
#[default_event("PanelChanged")]
pub struct PageList {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub panel_changed: Event<PageListEventArgs>,
    editor: Option<Shared>,
    bounds: Rect,
    scroll: f32,
    hover: Option<usize>,
    footer_hot: bool,
    /// The thumbnail pressed and where (local).
    press: Option<(usize, f32, f32)>,
    dragging: Option<usize>,
    drop_at: Option<usize>,
}

impl Default for PageList {
    fn default() -> Self {
        Self {
            base: ControlCore::default(),
            panel_changed: Event::default(),
            editor: None,
            bounds: Rect::new(0.0, 0.0, 180.0, 600.0),
            scroll: 0.0,
            hover: None,
            footer_hot: false,
            press: None,
            dragging: None,
            drop_at: None,
        }
    }
}

impl PageList {
    /// Shows `editor`'s pages.
    pub fn set_editor(&mut self, editor: Shared) {
        self.editor = Some(editor);
        self.scroll = 0.0;
        self.invalidate();
    }

    /// Repaints after the document changed.
    pub fn refresh(&mut self) {
        self.invalidate();
    }

    fn width(&self) -> f32 {
        (self.bounds.right - self.bounds.left).max(1.0)
    }

    fn height(&self) -> f32 {
        (self.bounds.bottom - self.bounds.top).max(1.0)
    }

    /// The pages' sizes (displayed, so rotated pages are landscape).
    fn sizes(&self) -> Vec<(f64, f64)> {
        self.editor.as_ref().and_then(|e| e.try_borrow().ok()).map(|e| e.doc.pages.iter().map(|p| p.display_size()).collect()).unwrap_or_default()
    }

    /// The thumbnail rectangles in the list's own space (before the scroll).
    fn layout(&self) -> Vec<Rect> {
        let tw = (self.width() - 2.0 * PAD).max(40.0);
        let mut y = PAD;
        self.sizes()
            .into_iter()
            .map(|(w, h)| {
                let th = (tw as f64 * h / w).clamp(20.0, 600.0) as f32;
                let r = Rect::new(PAD, y, PAD + tw, y + th);
                y += th + NUMBER_H + GAP;
                r
            })
            .collect()
    }

    fn content_height(&self) -> f32 {
        self.layout().last().map_or(0.0, |r| r.bottom + NUMBER_H + PAD)
    }

    fn list_height(&self) -> f32 {
        self.height() - FOOTER_H
    }

    fn clamp_scroll(&mut self) {
        let max = (self.content_height() - self.list_height()).max(0.0);
        self.scroll = self.scroll.clamp(0.0, max);
    }

    fn footer(&self) -> Rect {
        Rect::new(PAD, self.height() - FOOTER_H + 8.0, self.width() - PAD, self.height() - 8.0)
    }

    fn in_rect(r: Rect, x: f32, y: f32) -> bool {
        x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
    }

    /// The page under a local point.
    fn index_at(&self, x: f32, y: f32) -> Option<usize> {
        if y >= self.list_height() {
            return None;
        }
        self.layout().iter().position(|r| Self::in_rect(Rect::new(r.left, r.top - self.scroll, r.right, r.bottom + NUMBER_H - self.scroll), x, y))
    }

    /// The slot a drag would drop at: the page whose vertical middle is nearest.
    fn slot_at(&self, y: f32) -> usize {
        let layout = self.layout();
        layout.iter().position(|r| y < r.top - self.scroll + (r.bottom - r.top) / 2.0).unwrap_or(layout.len().saturating_sub(1))
    }
}

impl Control for PageList {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 180.0, height: 600.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        {
            let c = e.canvas();
            let t = c.theme();
            c.fill_rounded(&self.bounds, 0.0, &t.surface_2);
        }
        self.clamp_scroll();
        let Some(ed) = self.editor.clone() else { return };
        let Ok(editor) = ed.try_borrow() else { return };
        let g = e.graphics();
        let (ox, oy) = (self.bounds.left, self.bounds.top);
        let layout = self.layout();
        let label = Font::with_dip("Segoe UI", 11.0, FontStyle::REGULAR);
        let list_h = self.list_height();
        let state = g.save();
        g.intersect_clip(Rect::new(self.bounds.left, self.bounds.top, self.bounds.right, self.bounds.top + list_h));
        for (i, r) in layout.iter().enumerate() {
            let rect = Rect::new(ox + r.left, oy + r.top - self.scroll, ox + r.right, oy + r.bottom - self.scroll);
            if rect.bottom < self.bounds.top || rect.top > self.bounds.top + list_h {
                continue;
            }
            let Some(page) = editor.doc.pages.get(i) else { continue };
            let current = i == editor.page;
            if current {
                g.fill_rectangle(Color::argb(40, 0x1a, 0x73, 0xe8), Rect::new(rect.left - 5.0, rect.top - 5.0, rect.right + 5.0, rect.bottom + NUMBER_H + 3.0));
            } else if self.hover == Some(i) {
                g.fill_rectangle(Color::argb(18, 255, 255, 255), Rect::new(rect.left - 5.0, rect.top - 5.0, rect.right + 5.0, rect.bottom + NUMBER_H + 3.0));
            }
            let (pw, _) = page.display_size();
            let zoom = (rect.right - rect.left) / pw as f32;
            let st = g.save();
            g.intersect_clip(rect);
            {
                let mut s = GfxSurface::new(g, rect.left, rect.top, zoom);
                let opts = RenderOptions { hide: None, source_note: "" };
                render_page_base(&mut s, page, &opts);
                render_annotations(&mut s, page, &opts);
            }
            g.restore(st);
            g.draw_rectangle(&Pen::new(if current { ACCENT } else { Color::argb(70, 255, 255, 255) }, if current { 2.0 } else { 1.0 }), rect);
            let number = (i + 1).to_string();
            let nx = (rect.left + rect.right) / 2.0 - 4.0 * number.len() as f32;
            g.draw_string_at(&number, &label, Color::argb(220, 200, 200, 200), PointF::new(nx, rect.bottom + 2.0));
        }
        // The drop mark of a drag.
        if let (Some(from), Some(to)) = (self.dragging, self.drop_at) {
            if from != to {
                if let Some(r) = layout.get(to) {
                    let y = if to > from { oy + r.bottom - self.scroll + NUMBER_H + 1.0 } else { oy + r.top - self.scroll - 4.0 };
                    g.fill_rectangle(ACCENT, Rect::new(ox + PAD, y, ox + self.width() - PAD, y + 3.0));
                }
            }
        }
        g.restore(state);
        // The footer: "+ Add a page".
        let f = self.footer();
        let fr = Rect::new(ox + f.left, oy + f.top, ox + f.right, oy + f.bottom);
        g.fill_rounded_rectangle(if self.footer_hot { Color::argb(30, 0x1a, 0x73, 0xe8) } else { Color::argb(14, 255, 255, 255) }, fr, 6.0);
        let text = format!("+  {}", Resources::pages_add());
        g.draw_string_at(&text, &Font::with_dip("Segoe UI", 12.0, FontStyle::REGULAR), ACCENT, PointF::new(fr.left + 14.0, fr.top + 9.0));
        e.raise(self, "OnPaint");
    }

    fn on_mouse_wheel(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.scroll -= e.args().delta * 60.0;
        self.clamp_scroll();
        self.invalidate();
        e.raise(&*self, "OnMouseWheel");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let (x, y) = (e.args().x, e.args().y);
        let button = e.args().button;
        if button == MouseButton::Left && Self::in_rect(self.footer(), x, y) {
            self.raise_panel_changed(PageListEventArgs { action: "new".into(), ..Default::default() });
        } else if let Some(i) = self.index_at(x, y) {
            let selected = self.editor.as_ref().and_then(|ed| ed.try_borrow_mut().ok().map(|mut ed| ed.set_page(i))).is_some();
            if selected {
                self.raise_panel_changed(PageListEventArgs { action: "select".into(), index: i, ..Default::default() });
            }
            match button {
                MouseButton::Left => self.press = Some((i, x, y)),
                MouseButton::Right => self.raise_panel_changed(PageListEventArgs { action: "menu".into(), index: i, x, y }),
                _ => {}
            }
        }
        self.invalidate();
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let (x, y) = (e.args().x, e.args().y);
        let hover = self.index_at(x, y);
        let hot = Self::in_rect(self.footer(), x, y);
        if hover != self.hover || hot != self.footer_hot {
            self.hover = hover;
            self.footer_hot = hot;
            self.invalidate();
        }
        if let Some((i, px, py)) = self.press {
            if self.dragging.is_none() && ((x - px).abs() > 5.0 || (y - py).abs() > 5.0) {
                self.dragging = Some(i);
            }
            if self.dragging.is_some() {
                self.drop_at = Some(self.slot_at(y));
                self.invalidate();
            }
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if let (Some(from), Some(to), Some(ed)) = (self.dragging, self.drop_at, self.editor.clone()) {
            if from != to && ed.try_borrow_mut().is_ok_and(|mut ed| ed.move_page(from, to)) {
                self.raise_panel_changed(PageListEventArgs { action: "reorder".into(), index: to, ..Default::default() });
            }
        }
        self.press = None;
        self.dragging = None;
        self.drop_at = None;
        self.invalidate();
        e.raise(&*self, "OnMouseUp");
    }

    fn on_mouse_leave(&mut self, e: &mut EventCx<'_, kubuno_desktop::views::events::EmptyEventArgs>) {
        if self.hover.take().is_some() || std::mem::take(&mut self.footer_hot) {
            self.invalidate();
        }
        e.raise(&*self, "OnMouseLeave");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_pdfwriter_common::files::new_document;
    use kubuno_paintsharp_pdfwriter_core::Editor;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn list(pages: usize) -> PageList {
        let mut ed = Editor::new(new_document("T"));
        for i in 1..pages {
            ed.add_page(Some(i - 1), &format!("p{i}"));
        }
        let mut l = PageList::default();
        l.set_editor(Rc::new(RefCell::new(ed)));
        l
    }

    #[test]
    fn thumbnails_stack_in_page_order_with_the_page_aspect() {
        let l = list(3);
        let r = l.layout();
        assert_eq!(r.len(), 3);
        assert!(r[1].top > r[0].bottom && r[2].top > r[1].bottom);
        let (w, h) = (r[0].right - r[0].left, r[0].bottom - r[0].top);
        assert!((h / w - 841.89 / 595.28).abs() < 0.01);
    }

    #[test]
    fn hit_testing_and_drop_slots_follow_the_scroll() {
        let mut l = list(4);
        let r = l.layout();
        let mid = |i: usize| ((r[i].left + r[i].right) / 2.0, (r[i].top + r[i].bottom) / 2.0);
        let (x, y) = mid(1);
        assert_eq!(l.index_at(x, y), Some(1));
        assert_eq!(l.slot_at(y - 20.0), 1);
        l.scroll = 40.0;
        assert_eq!(l.index_at(x, y - 40.0), Some(1));
        // The footer is not a page.
        assert_eq!(l.index_at(x, l.height() - 4.0), None);
    }
}
