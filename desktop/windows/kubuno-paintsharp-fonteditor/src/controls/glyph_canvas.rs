//! `GlyphCanvas` - the glyph editor: the em square, the metric guides, the contours with their points and
//! handles, and the tools (select, node, pen, pencil, rectangle, ellipse, hand, zoom). It is the web editor's
//! `<canvas>` (`useCanvasRender.ts`, `useHitTesting.ts`), driven by the engine's session
//! (`FontSession::pointer_*`) and painted by its renderer over the Canvas v2 surface.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect as UiRect, Size};
use kubuno_desktop::views::component::{Control, ControlCore, EventCx, Keys, PaintEventCx};
use kubuno_desktop::views::events::{EmptyEventArgs, Event};
use kubuno_paintsharp_fonteditor_core::interaction::{Button, Key, Mods};
use kubuno_paintsharp_fonteditor_core::render::{render_canvas, Palette};

use crate::platform::canvas_surface::CanvasSurface;
use crate::shared;
use crate::Resources;

/// The glyph editor canvas (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("FontEditor")]
#[toolbox(icon = "pen-tool")]
#[default_event("Changed")]
pub struct GlyphCanvas {
    base: ControlCore,
    /// Occurs when an edit, a selection or the view changed (the window refreshes its panels).
    #[event]
    #[category("Action")]
    pub changed: Event<EmptyEventArgs>,
    bounds: UiRect,
    /// The glyph the view was last fitted for (a new glyph is fitted once the canvas has its size).
    fitted_for: Option<u32>,
    last_size: (f64, f64),
    /// The pointer is down (a drag is in progress).
    down: bool,
}

impl Default for GlyphCanvas {
    fn default() -> Self {
        Self { base: ControlCore::default(), changed: Event::default(), bounds: UiRect::new(0.0, 0.0, 800.0, 600.0), fitted_for: None, last_size: (0.0, 0.0), down: false }
    }
}

impl GlyphCanvas {
    /// Repaints after the session changed from outside (a panel edit, undo, another glyph).
    pub fn refresh(&mut self) {
        self.invalidate();
        kubuno_desktop::controls::host::request_repaint_after(0);
    }

    /// The pointer position in the canvas' own coordinates.
    fn local(&self, x: f32, y: f32) -> (f64, f64) {
        (f64::from(x - self.bounds.left), f64::from(y - self.bounds.top))
    }

    fn mods(m: &kubuno_desktop::controls::host::Modifiers) -> Mods {
        Mods { shift: m.shift, ctrl: m.ctrl, alt: m.alt }
    }

    /// An edit happened: repaint and tell the window.
    fn edited(&mut self) {
        self.refresh();
        self.raise_changed(EmptyEventArgs);
    }
}

impl Control for GlyphCanvas {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 800.0, height: 600.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        let (w, h) = (f64::from((self.bounds.right - self.bounds.left).max(1.0)), f64::from((self.bounds.bottom - self.bounds.top).max(1.0)));
        let c = e.canvas();
        let pal = Palette::dark();
        let hint = Resources::canvas_hint().to_string();
        let mut refit = false;
        let mut surface = CanvasSurface::begin(c, self.bounds);
        shared::with(|s| {
            // The canvas size drives the fit: a new glyph, or a resized canvas before the user moved the view.
            let resized = (w - self.last_size.0).abs() > 0.5 || (h - self.last_size.1).abs() > 0.5;
            s.size = (w, h);
            if s.cp != self.fitted_for || resized && self.fitted_for.is_none() {
                s.fit();
                self.fitted_for = s.cp;
                refit = true;
            }
            self.last_size = (w, h);
            match s.scene() {
                Some(scene) => render_canvas(&mut surface, &scene, &pal),
                None => {
                    use kubuno_paintsharp_fonteditor_core::render::{Path, Surface};
                    let mut bg = Path::new();
                    bg.rect(0.0, 0.0, w, h);
                    surface.fill_path(&bg, pal.background, false);
                    surface.text(&hint, w / 2.0 - 90.0, h / 2.0, 14.0, pal.text_dim, false);
                }
            }
        });
        surface.end();
        if refit {
            kubuno_desktop::controls::host::request_repaint_after(0);
        }
        e.raise(self, "OnPaint");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.focus();
        let a = e.args();
        let button = match a.button {
            MouseButton::Left => Button::Left,
            MouseButton::Middle => Button::Middle,
            _ => {
                e.raise(&*self, "OnMouseDown");
                return;
            }
        };
        let (sx, sy) = self.local(a.x, a.y);
        let mods = Self::mods(&a.mods);
        let clicks = a.clicks;
        let changed = shared::with(|s| if clicks >= 2 && button == Button::Left { s.double_click(sx, sy) } else { s.pointer_down(sx, sy, button, mods, false) });
        self.down = true;
        let _ = changed;
        self.edited();
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = e.args();
        let (sx, sy) = self.local(a.x, a.y);
        let down = self.down && matches!(a.button, MouseButton::Left | MouseButton::Middle);
        if self.down && !down {
            // The button was released outside the control.
            self.down = false;
            shared::with(|s| s.pointer_up());
        }
        let mods = Self::mods(&a.mods);
        let dirty = shared::with(|s| s.pointer_move(sx, sy, mods, down));
        if dirty || down {
            self.edited();
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.down = false;
        shared::with(|s| s.pointer_up());
        self.edited();
        e.raise(&*self, "OnMouseUp");
    }

    fn on_mouse_wheel(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = e.args();
        let (sx, sy) = self.local(a.x, a.y);
        let factor = 1.1f64.powf(f64::from(a.delta));
        shared::with(|s| s.view.zoom_at(sx, sy, factor));
        self.edited();
        e.raise(&*self, "OnMouseWheel");
    }

    fn cursor_at(&self, _x: f32, _y: f32) -> Option<kubuno_desktop::controls::host::Cursor> {
        use kubuno_desktop::controls::host::Cursor as C;
        use kubuno_paintsharp_fonteditor_core::Tool;
        Some(match shared::with(|s| s.tool) {
            Tool::Hand => C::Hand,
            Tool::Select | Tool::Node => C::Arrow,
            _ => C::Crosshair,
        })
    }

    fn is_input_key(&self, key: Keys) -> bool {
        use kubuno_desktop::controls::host::vk;
        let k = key.key.0;
        [vk::DELETE, vk::ESCAPE, vk::ENTER, vk::LEFT, vk::RIGHT, vk::UP, vk::DOWN].contains(&k) || (0x41..=0x5A).contains(&k)
    }

    fn on_key_down(&mut self, e: &mut EventCx<'_, KeyEventArgs>) {
        use kubuno_desktop::controls::host::vk;
        let (code, m) = (e.args().key.0, e.args().mods);
        let mods = Self::mods(&m);
        let key = match code {
            vk::ESCAPE => Some(Key::Escape),
            vk::ENTER => Some(Key::Enter),
            vk::DELETE => Some(Key::Delete),
            vk::LEFT => Some(Key::Left),
            vk::RIGHT => Some(Key::Right),
            vk::UP => Some(Key::Up),
            vk::DOWN => Some(Key::Down),
            0x41..=0x5A => {
                let c = char::from(code as u8).to_ascii_lowercase();
                // Undo, redo and save are the window's commands (their shortcuts); the rest of Ctrl+letter is
                // the canvas'.
                if mods.ctrl && matches!(c, 'z' | 'y' | 's') {
                    None
                } else {
                    Some(Key::Char(c))
                }
            }
            _ => None,
        };
        if let Some(key) = key {
            let used = shared::with(|s| s.key(key, mods));
            if used {
                e.args_mut().handled = true;
                e.args_mut().suppress_key_press = true;
                self.edited();
            }
        }
        e.raise(&*self, "OnKeyDown");
    }
}
