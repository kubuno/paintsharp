//! `TimelineView` - the timeline of the web editor: the layers (visibility, lock, name) on the left, a frame
//! ruler on top, and on the right the keyframes of the layers; the selected layer opens its property tracks
//! (position, rotation, scale, opacity, fill colour). Drag a diamond to move a keyframe, click the ruler to
//! put the playhead there, double-click a track to add a keyframe, Ctrl + wheel to zoom the frames.
//!
//! It reads and edits the shared session (`crate::state`) and tells the window with [`ChangedEventArgs`].

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::graphics::{Color, Graphics, Pen, PointF};
use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{Control, ControlCore, EventCx, Keys, PaintEventCx};
use kubuno_desktop::views::events::Event;
use kubuno_paintsharp_keyframe_core::{ColorKey, Editor, Layer, NumKey, TrackKey};

use super::timeline_layout::{self as lay, on_diamond, RowKind, View, KEY_R, NAME_W, RULER_H};
use super::ChangedEventArgs;
use crate::state;
use crate::Resources;

/// A gesture in progress.
enum Drag {
    None,
    /// Moving the playhead.
    Scrub,
    /// Moving a keyframe: its id and the offset between the pointer and the key's frame.
    Key { id: String, grab: f64 },
}

/// A keyframe as the track shows it.
struct KeyView {
    id: String,
    frame: f64,
    hold: bool,
}

/// The keyframes of a track.
fn track_keys(layer: &Layer, track: TrackKey) -> Vec<KeyView> {
    let view = |id: &str, frame: f64, interp: &str| KeyView { id: id.to_string(), frame, hold: interp == "hold" };
    match track {
        TrackKey::Num(k) => layer.properties.num(k).map(|p| p.keyframes.iter().map(|x| view(&x.id, x.frame, &x.interpolation)).collect()).unwrap_or_default(),
        TrackKey::Color(k) => layer.properties.color(k).map(|p| p.keyframes.iter().map(|x| view(&x.id, x.frame, &x.interpolation)).collect()).unwrap_or_default(),
    }
}

/// The frames where any track of the layer has a keyframe (the layer row's summary).
fn summary_frames(layer: &Layer) -> Vec<f64> {
    let mut frames: Vec<f64> = TrackKey::TIMELINE.iter().flat_map(|t| track_keys(layer, *t)).map(|k| k.frame).collect();
    frames.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    frames.dedup();
    frames
}

/// The localised name of a track.
pub fn track_name(t: TrackKey) -> &'static str {
    match t {
        TrackKey::Num(NumKey::PositionX) => Resources::prop_position_x(),
        TrackKey::Num(NumKey::PositionY) => Resources::prop_position_y(),
        TrackKey::Num(NumKey::Rotation) => Resources::prop_rotation(),
        TrackKey::Num(NumKey::ScaleX) => Resources::prop_scale_x(),
        TrackKey::Num(NumKey::ScaleY) => Resources::prop_scale_y(),
        TrackKey::Num(NumKey::Opacity) => Resources::prop_opacity(),
        TrackKey::Color(ColorKey::Fill) => Resources::prop_fill(),
        _ => "",
    }
}

/// The timeline (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Keyframe")]
#[toolbox(icon = "gantt-chart")]
#[default_event("Changed")]
pub struct TimelineView {
    base: ControlCore,
    #[event]
    #[category("Action")]
    pub changed: Event<ChangedEventArgs>,
    bounds: Rect,
    view: View,
    drag: Drag,
    /// The playhead frame the view last scrolled to.
    followed: f64,
}

impl Default for TimelineView {
    fn default() -> Self {
        Self { base: ControlCore::default(), changed: Event::default(), bounds: Rect::new(0.0, 0.0, 900.0, 260.0), view: View::default(), drag: Drag::None, followed: -1.0 }
    }
}

impl TimelineView {
    /// Repaints after the window changed the document.
    pub fn refresh(&mut self) {
        self.redraw();
    }

    fn redraw(&mut self) {
        self.invalidate();
        kubuno_desktop::controls::host::request_repaint_after(0);
    }

    fn notify(&mut self, command: &str) {
        self.raise_changed(ChangedEventArgs { command: command.to_string() });
    }

    fn width(&self) -> f32 {
        (self.bounds.right - self.bounds.left).max(1.0)
    }

    fn height(&self) -> f32 {
        (self.bounds.bottom - self.bounds.top).max(1.0)
    }

    /// A pointer position relative to the control.
    fn local(&self, x: f32, y: f32) -> (f32, f32) {
        (x - self.bounds.left, y - self.bounds.top)
    }

    /// Keeps the playhead visible while playing.
    fn follow_playhead(&mut self, frame: f64) {
        let x = self.view.frame_x(frame);
        let w = self.width();
        if x > w - 20.0 {
            self.view.scroll_x += x - (w - 60.0);
        } else if x < NAME_W {
            self.view.scroll_x -= NAME_W - x + 40.0;
        }
    }

    fn clamp_view(&mut self, ed: &Editor) {
        let content = lay::content_height(&lay::rows(ed.layers(), ed.selected.as_deref()));
        let (w, h) = (self.width(), self.height());
        self.view.clamp(ed.duration(), content, w, h);
    }

    // -- Painting -----------------------------------------------------------------

    fn paint_timeline(&mut self, c: &dyn Canvas) {
        let b = self.bounds;
        let Some(()) = state::with_mut(|ed| {
            let f = ed.frame;
            if f != self.followed {
                self.followed = f;
                self.follow_playhead(f);
            }
            self.clamp_view(ed);
        }) else {
            c.push_clip(&b);
            c.fill_rounded(&b, 0.0, &c.theme().card_background);
            c.text(Resources::timeline_empty(), &b, &c.formats().body, &c.theme().text_tertiary, true);
            c.pop_clip();
            return;
        };
        let g = Graphics::new(c);
        let t = c.theme().clone();
        let at = |x: f32, y: f32, w: f32, h: f32| Rect::new(b.left + x, b.top + y, b.left + x + w, b.top + y + h);
        let (card, ruler_bg, divider) = (Color::from(t.card_background), Color::from(t.surface_2), Color::from(t.divider));
        let accent = Color::from(t.accent);
        let (w, h) = (self.width(), self.height());
        let view = self.view;
        c.push_clip(&b);
        state::with(|ed| {
            let rows = lay::rows(ed.layers(), ed.selected.as_deref());
            let dur = ed.duration();
            g.fill_rectangle(card, b);
            // The area past the end of the animation.
            let end_x = view.frame_x(dur).clamp(NAME_W, w);
            g.fill_rectangle(Color::rgb(0, 0, 0).with_alpha(0.12), at(end_x, RULER_H, w - end_x, h - RULER_H));
            // Rows.
            c.push_clip(&at(0.0, RULER_H, w, h - RULER_H));
            for (n, r) in rows.iter().enumerate() {
                let top = view.row_top(r);
                if top + r.height < RULER_H || top > h {
                    continue;
                }
                let layer_idx = match r.kind {
                    RowKind::Layer(i) | RowKind::Track(i, _) => i,
                };
                let layer = &ed.layers()[layer_idx];
                let selected = ed.selected.as_deref() == Some(layer.id.as_str());
                let is_layer_row = matches!(r.kind, RowKind::Layer(_));
                if selected && is_layer_row {
                    g.fill_rectangle(accent.with_alpha(0.16), at(0.0, top, w, r.height));
                } else if n % 2 == 1 {
                    g.fill_rectangle(Color::rgb(128, 128, 128).with_alpha(0.06), at(0.0, top, w, r.height));
                }
                g.fill_rectangle(divider, at(0.0, top + r.height - 1.0, w, 1.0));
                let dim = if layer.visible { 1.0 } else { 0.45 };
                match r.kind {
                    RowKind::Layer(_) => {
                        let eye = if layer.visible { "Eye" } else { "EyeOff" };
                        c.vector_icon(eye, &at(8.0, top + 5.0, 18.0, 18.0), 14.0, &t.text_secondary);
                        let lock = if layer.locked { "Lock" } else { "LockOpen" };
                        let lock_color = if layer.locked { t.text_primary } else { t.text_tertiary };
                        c.vector_icon(lock, &at(32.0, top + 5.0, 18.0, 18.0), 14.0, &lock_color);
                        let icon = match layer.data_str("type") {
                            Some("text") => "Type",
                            Some("shape") if layer.data_str("shape") == Some("ellipse") => "Circle",
                            Some("shape") => "Square",
                            Some("paint") => "Brush",
                            Some("image" | "vector") => "Image",
                            Some("solid") => "RectangleHorizontal",
                            _ => "Layers",
                        };
                        c.vector_icon(icon, &at(56.0, top + 5.0, 18.0, 18.0), 14.0, &t.text_secondary);
                        let mut tc = t.text_primary;
                        tc.a *= dim;
                        c.text_ellipsis(&layer.name, &at(80.0, top, NAME_W - 88.0, r.height), &c.formats().body, &tc);
                        // The summary of its keyframes.
                        for f in summary_frames(layer) {
                            let x = view.frame_x(f);
                            if x >= NAME_W - KEY_R && x <= w + KEY_R {
                                diamond(&g, b.left, b.top, x, top + r.height / 2.0, KEY_R - 1.0, Color::from(t.text_tertiary), None);
                            }
                        }
                        // The layer's active range as a bar.
                        let (x0, x1) = (view.frame_x(layer.in_point).max(NAME_W), view.frame_x(layer.out_point.min(dur)).min(w));
                        if x1 > x0 {
                            g.fill_rectangle(accent.with_alpha(0.22 * dim), at(x0, top + r.height - 6.0, x1 - x0, 3.0));
                        }
                    }
                    RowKind::Track(_, track) => {
                        c.text_ellipsis(track_name(track), &at(56.0, top, NAME_W - 96.0, r.height), &c.formats().caption, &t.text_secondary);
                        // The add / remove keyframe button at the playhead.
                        let has_key_here = track_keys(layer, track).iter().any(|k| k.frame == ed.frame);
                        let (bx, by) = (NAME_W - 22.0, top + r.height / 2.0);
                        diamond(&g, b.left, b.top, bx, by, KEY_R, if has_key_here { accent } else { Color::from(t.text_tertiary) }, if has_key_here { None } else { Some(Color::from(t.text_tertiary)) });
                        for k in track_keys(layer, track) {
                            let x = view.frame_x(k.frame);
                            if x < NAME_W - KEY_R || x > w + KEY_R {
                                continue;
                            }
                            let sel = ed.selected_keys.contains(&k.id);
                            let fill = if sel { Color::rgb(0xff, 0xc1, 0x07) } else { accent };
                            if k.hold {
                                let r2 = KEY_R - 0.5;
                                g.fill_rectangle(fill, Rect::new(b.left + x - r2, b.top + top + r.height / 2.0 - r2, b.left + x + r2, b.top + top + r.height / 2.0 + r2));
                            } else {
                                diamond(&g, b.left, b.top, x, top + r.height / 2.0, KEY_R, fill, Some(Color::rgb(0, 0, 0).with_alpha(0.5)));
                            }
                        }
                    }
                }
            }
            c.pop_clip();
            // The names column's edge.
            g.fill_rectangle(divider, at(NAME_W - 1.0, RULER_H, 1.0, h - RULER_H));
            // The ruler.
            g.fill_rectangle(ruler_bg, at(0.0, 0.0, w, RULER_H));
            g.fill_rectangle(divider, at(0.0, RULER_H - 1.0, w, 1.0));
            c.text(Resources::timeline_layers(), &at(10.0, 0.0, NAME_W - 20.0, RULER_H), &c.formats().caption_strong, &t.text_secondary, false);
            c.push_clip(&at(NAME_W, 0.0, w - NAME_W, RULER_H));
            let step = view.label_step();
            let first = ((view.scroll_x / view.ppf).floor().max(0.0) as u32 / step) * step;
            let mut f = first;
            while f as f64 <= dur {
                let x = view.frame_x(f64::from(f));
                if x > w {
                    break;
                }
                g.fill_rectangle(Color::from(t.text_tertiary), at(x, RULER_H - 8.0, 1.0, 8.0));
                c.text(&f.to_string(), &at(x + 3.0, 0.0, 40.0, RULER_H - 6.0), &c.formats().micro, &t.text_secondary, false);
                f += step;
            }
            c.pop_clip();
            // The playhead.
            let px = view.frame_x(ed.frame);
            if px >= NAME_W && px <= w {
                let red = Color::rgb(0xe5, 0x39, 0x35);
                g.fill_rectangle(red, at(px - 0.5, 0.0, 1.5, h));
                g.fill_polygon(red, &[PointF { x: b.left + px - 6.0, y: b.top }, PointF { x: b.left + px + 6.0, y: b.top }, PointF { x: b.left + px, y: b.top + 11.0 }]);
            }
        });
        c.pop_clip();
    }
}

/// A diamond (rotated square) of half-size `r` centred at control `(x, y)`; `(ox, oy)` is the control's top-left in
/// window coordinates, which the graphics use.
#[allow(clippy::too_many_arguments)]
fn diamond(g: &Graphics<'_>, ox: f32, oy: f32, x: f32, y: f32, r: f32, fill: Color, outline: Option<Color>) {
    let pts = [PointF { x: ox + x, y: oy + y - r }, PointF { x: ox + x + r, y: oy + y }, PointF { x: ox + x, y: oy + y + r }, PointF { x: ox + x - r, y: oy + y }];
    g.fill_polygon(fill, &pts);
    if let Some(o) = outline {
        g.draw_polygon(&Pen::new(o, 1.0), &pts);
    }
}

impl Control for TimelineView {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 900.0, height: 260.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        let c: &dyn Canvas = e.graphics;
        self.paint_timeline(c);
        e.raise(self, "OnPaint");
    }

    fn on_mouse_wheel(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = *e.args();
        if a.mods.ctrl {
            let (lx, _) = self.local(a.x, a.y);
            let frame_under = f64::from((lx - NAME_W + self.view.scroll_x) / self.view.ppf);
            self.view.ppf = (self.view.ppf * 1.15f32.powf(a.delta)).clamp(lay::MIN_PPF, lay::MAX_PPF);
            self.view.scroll_x = frame_under as f32 * self.view.ppf - (lx - NAME_W);
        } else if a.mods.shift {
            self.view.scroll_x -= a.delta * 60.0;
        } else {
            self.view.scroll_y -= a.delta * 40.0;
        }
        self.redraw();
        e.raise(&*self, "OnMouseWheel");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.focus();
        let a = *e.args();
        if a.button != MouseButton::Left || !state::is_open() {
            e.raise(&*self, "OnMouseDown");
            return;
        }
        let (x, y) = self.local(a.x, a.y);
        let view = self.view;
        let mut drag = Drag::None;
        state::with_mut(|ed| {
            if y < RULER_H {
                if x >= NAME_W {
                    ed.set_frame(view.x_frame(x));
                    drag = Drag::Scrub;
                }
                return;
            }
            let rows = lay::rows(ed.layers(), ed.selected.as_deref());
            let Some(row) = view.row_at(&rows, y).copied() else {
                ed.select_layer(None);
                return;
            };
            let top = view.row_top(&row);
            let (li, track) = match row.kind {
                RowKind::Layer(i) => (i, None),
                RowKind::Track(i, t) => (i, Some(t)),
            };
            let Some(layer) = ed.layers().get(li) else { return };
            let id = layer.id.clone();
            match track {
                None => {
                    if x < NAME_W {
                        if x < 28.0 {
                            ed.toggle_visible(&id);
                        } else if x < 52.0 {
                            ed.toggle_locked(&id);
                        }
                    }
                    if ed.selected.as_deref() != Some(id.as_str()) {
                        ed.select_layer(Some(&id));
                    }
                }
                Some(track) => {
                    let cy = top + row.height / 2.0;
                    if x < NAME_W {
                        if (x - (NAME_W - 22.0)).abs() <= KEY_R + 3.0 {
                            let f = ed.frame;
                            ed.toggle_key(&id, track, f);
                        }
                    } else {
                        let hit = track_keys(layer, track).into_iter().find(|k| on_diamond(view.frame_x(k.frame), cy, x, y));
                        match hit {
                            Some(k) => {
                                ed.select_key(&k.id, a.mods.shift || a.mods.ctrl);
                                ed.begin_gesture();
                                drag = Drag::Key { grab: view.x_frame(x) - k.frame, id: k.id };
                            }
                            None if a.clicks >= 2 => {
                                let f = view.x_frame(x).clamp(0.0, ed.duration());
                                // Only add: a double click on a cell with a key never removes it.
                                if !track_keys(layer, track).iter().any(|k| k.frame == f) {
                                    ed.toggle_key(&id, track, f);
                                }
                            }
                            None => {
                                ed.selected_keys.clear();
                            }
                        }
                    }
                }
            }
        });
        self.drag = drag;
        self.notify("");
        self.redraw();
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let a = *e.args();
        let (x, _) = self.local(a.x, a.y);
        let view = self.view;
        let moved = match &self.drag {
            Drag::None => false,
            Drag::Scrub => state::with_mut(|ed| ed.set_frame(view.x_frame(x))).is_some(),
            Drag::Key { id, grab } => {
                let (id, grab) = (id.clone(), *grab);
                state::with_mut(|ed| ed.move_key(&id, view.x_frame(x) - grab)).is_some()
            }
        };
        if moved {
            self.notify("");
            self.redraw();
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        if matches!(std::mem::replace(&mut self.drag, Drag::None), Drag::Key { .. }) {
            state::with_mut(|ed| ed.end_gesture());
            self.notify("");
            self.redraw();
        }
        e.raise(&*self, "OnMouseUp");
    }

    fn is_input_key(&self, key: Keys) -> bool {
        use kubuno_desktop::controls::host::vk;
        [vk::LEFT, vk::RIGHT, vk::HOME, vk::END, vk::SPACE].contains(&key.key.0)
    }

    fn on_key_down(&mut self, e: &mut EventCx<'_, KeyEventArgs>) {
        let (key, mods) = (e.args().key.0, e.args().mods);
        if let Some(c) = super::key_command(key, mods.ctrl || mods.alt) {
            self.notify(c);
            e.args_mut().handled = true;
        }
        e.raise(&*self, "OnKeyDown");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_keyframe_core::file::new_document;

    #[test]
    fn a_layer_summarises_its_keyframe_frames() {
        let doc = new_document("T", 1);
        assert_eq!(summary_frames(&doc.anim_data.layers[0]), vec![0.0, 60.0, 120.0]);
        assert!(summary_frames(&doc.anim_data.layers[1]).is_empty());
        let keys = track_keys(&doc.anim_data.layers[0], TrackKey::Num(NumKey::PositionX));
        assert_eq!(keys.len(), 3);
        assert!(!keys[0].hold);
    }

    #[test]
    fn every_timeline_track_has_a_name() {
        for t in TrackKey::TIMELINE {
            assert!(!track_name(t).is_empty());
        }
    }
}
