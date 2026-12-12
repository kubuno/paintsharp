//! `TimelineCanvas` - the timeline of the web editor (`MotionEditorPage.tsx`, `timelineParts.tsx`): the track
//! headers on the left (name, lock, mute), the zoomable time ruler with its markers and playhead, and the tracks
//! with their clips. Clips move and trim by dragging (with snapping), the ruler scrubs the playhead, the wheel
//! scrolls and Ctrl+wheel zooms. The engine (`Editor`) does every edit; this control draws it, turns the pointer
//! into engine calls, and tells the window what changed.

use kubuno_desktop::prelude::*;
use kubuno_desktop::ui::{Canvas, Rect, Size};
use kubuno_desktop::views::component::{Control, ControlCore, EventCx, Keys, PaintEventCx};
use kubuno_desktop::views::events::{EmptyEventArgs, Event};
use kubuno_drive_desktop_app_controls::Color;
use kubuno_paintsharp_motion_core::render::{clip_label, waveform_placeholder, Labels, Rgba};
use kubuno_paintsharp_motion_core::time::{ruler_label, ruler_step, TimeView};
use kubuno_paintsharp_motion_core::{Clip, DragMode, Track, TrackKind};

use super::timeline_layout::{self as geo, Hit, HeaderPart, HEADER_W, RULER_H};
use crate::shared::{track_color, Shared};
use crate::Resources;

fn col(c: Rgba) -> Color {
    crate::platform::canvas_surface::color(c)
}

const BG: Rgba = Rgba::new(0x0e, 0x10, 0x14, 1.0);
const ROW_A: Rgba = Rgba::new(0x12, 0x15, 0x1b, 1.0);
const ROW_B: Rgba = Rgba::new(0x0f, 0x12, 0x17, 1.0);
const HEADER_BG: Rgba = Rgba::new(0x17, 0x1a, 0x21, 1.0);
const RULER_BG: Rgba = Rgba::new(0x14, 0x17, 0x1d, 1.0);
const LINE: Rgba = Rgba::new(0x2a, 0x2f, 0x3a, 1.0);
const TEXT: Rgba = Rgba::new(0xe5, 0xe7, 0xeb, 1.0);
const TEXT_DIM: Rgba = Rgba::new(0x9c, 0xa3, 0xaf, 1.0);
const TEXT_FAINT: Rgba = Rgba::new(0x6b, 0x72, 0x80, 1.0);
const PLAYHEAD: Rgba = Rgba::new(0xef, 0x44, 0x44, 1.0);
const GUIDE: Rgba = Rgba::new(0xfa, 0xcc, 0x15, 1.0);

/// A command the keyboard asks of the window (the window owns playback and the dialogs).
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq, Eq)]
pub struct TimelineKeyEventArgs {
    /// `play | split | delete | ripple_delete | start | end`.
    pub command: String,
}

/// A pointer gesture in progress.
#[derive(Debug, Clone, PartialEq)]
enum Gesture {
    None,
    /// Dragging a clip (the engine holds the gesture); the pointer's x where it began.
    Clip { start_x: f32 },
    /// Scrubbing the playhead on the ruler.
    Scrub,
    /// Panning the view with the middle button: the pointer where it was last.
    Pan { x: f32, y: f32 },
}

/// The timeline control (see the module doc).
#[derive(kubuno_desktop::views::component::Component)]
#[kubuno(extends = Control, overrides(Control))]
#[category("Motion")]
#[toolbox(icon = "film")]
#[default_event("TimelineChanged")]
pub struct TimelineCanvas {
    base: ControlCore,
    /// The session changed (an edit, a selection, the playhead): the window refreshes its panels.
    #[event]
    #[category("Action")]
    pub timeline_changed: Event<EmptyEventArgs>,
    /// A keyboard command for the window.
    #[event]
    #[category("Action")]
    pub key_command: Event<TimelineKeyEventArgs>,
    editor: Option<Shared>,
    view: TimeView,
    scroll_y: f32,
    gesture: Gesture,
    /// The pointer over a clip or a header button, for the cursor.
    hover: Option<Hit>,
    bounds: Rect,
    /// The clip that was under the pointer at the last click (a drag starts on mouse move, not on press).
    pressed: Option<Hit>,
    /// The project was just attached: fit it to the view at the first paint (the real width is only known then).
    needs_fit: bool,
}

impl Default for TimelineCanvas {
    fn default() -> Self {
        Self {
            base: ControlCore::default(),
            timeline_changed: Event::default(),
            key_command: Event::default(),
            editor: None,
            view: TimeView::new(),
            scroll_y: 0.0,
            gesture: Gesture::None,
            hover: None,
            bounds: Rect::new(0.0, 0.0, 800.0, 300.0),
            pressed: None,
            needs_fit: false,
        }
    }
}

impl TimelineCanvas {
    /// Shows `editor` (the project just opened).
    pub fn attach(&mut self, editor: Shared) {
        let frames = editor.borrow().duration_frames();
        self.editor = Some(editor);
        let width = f64::from((self.size().width - HEADER_W).max(200.0));
        self.view.fit(frames * 1.05, width);
        self.view.px_per_frame = self.view.px_per_frame.clamp(0.4, 8.0);
        self.scroll_y = 0.0;
        self.gesture = Gesture::None;
        self.needs_fit = true;
        self.invalidate();
    }

    /// The zoom as a percentage (100 % = 2 px a frame).
    pub fn zoom_percent(&self) -> f32 {
        (self.view.px_per_frame / 2.0 * 100.0) as f32
    }

    pub fn set_zoom_percent(&mut self, percent: f32) {
        let anchor = f64::from((self.size().width - HEADER_W) / 2.0);
        let target = (f64::from(percent) / 100.0 * 2.0).clamp(TimeView::MIN_PX_PER_FRAME, TimeView::MAX_PX_PER_FRAME);
        self.view.zoom_at(target / self.view.px_per_frame, anchor);
        self.invalidate();
    }

    pub fn zoom_in(&mut self) {
        self.zoom_by(1.25);
    }

    pub fn zoom_out(&mut self) {
        self.zoom_by(1.0 / 1.25);
    }

    fn zoom_by(&mut self, factor: f64) {
        let anchor = f64::from((self.size().width - HEADER_W) / 2.0);
        self.view.zoom_at(factor, anchor);
        self.invalidate();
    }

    /// Fits the whole project in the view.
    pub fn zoom_fit(&mut self) {
        if let Some(e) = &self.editor {
            let frames = e.borrow().duration_frames();
            self.view.fit(frames * 1.02, f64::from((self.size().width - HEADER_W).max(100.0)));
        }
        self.invalidate();
    }

    /// Scrolls so that the playhead is visible (while playing, or after a jump).
    pub fn reveal_playhead(&mut self) {
        if let Some(e) = &self.editor {
            let at = e.borrow().playhead();
            self.view.reveal(at, f64::from(self.size().width - HEADER_W));
        }
    }

    fn changed(&mut self) {
        self.invalidate();
        self.raise_timeline_changed(EmptyEventArgs);
    }

    fn frame_at(&self, x: f32) -> f64 {
        self.view.x_to_frame(f64::from(x - HEADER_W)).max(0.0)
    }

    fn keys_command(&mut self, name: &str) {
        self.raise_key_command(TimelineKeyEventArgs { command: name.to_string() });
    }
}

impl TimelineCanvas {
    fn paint_all(&mut self, c: &dyn Canvas, b: Rect) {
        let Some(shared) = self.editor.clone() else { return };
        let ed = shared.borrow();
        let (w, h) = (b.right - b.left, b.bottom - b.top);
        let at = |x: f32, y: f32, ww: f32, hh: f32| Rect::new(b.left + x, b.top + y, b.left + x + ww, b.top + y + hh);
        let fill = |x: f32, y: f32, ww: f32, hh: f32, color: Rgba| {
            if ww > 0.0 && hh > 0.0 {
                c.fill_rounded(&at(x, y, ww, hh), 0.0, &col(color));
            }
        };
        let fps = ed.fps();
        let tl = &ed.timeline;
        let ppf = self.view.px_per_frame;
        let labels = Labels { no_preview: "", empty_text: Resources::clip_text_default() };
        fill(0.0, 0.0, w, h, BG);

        // -- The tracks and their clips --------------------------------------------------------------
        c.push_clip(&at(HEADER_W, RULER_H, w - HEADER_W, h - RULER_H));
        for (i, track) in tl.tracks.iter().enumerate() {
            let top = RULER_H - self.scroll_y + geo::track_top(tl, i);
            let th = geo::track_height(track.height);
            if top > h || top + th < RULER_H {
                continue;
            }
            fill(HEADER_W, top, w - HEADER_W, th, if i % 2 == 0 { ROW_A } else { ROW_B });
            fill(HEADER_W, top + th - 1.0, w - HEADER_W, 1.0, LINE);
            let kind = track.track_kind();
            for clip in &track.clips {
                let Some((_, [l, t, r, bt])) = geo::clip_rect(tl, &self.view, self.scroll_y, &clip.id) else { continue };
                if r < HEADER_W || l > w {
                    continue;
                }
                let selected = ed.selection() == Some(clip.id.as_str());
                let item = ed.media_item(&clip.media_id);
                let label = clip_label(clip, item, &labels);
                self.paint_clip(c, b, clip, track, kind, [l, t, r, bt], selected, &label, ppf);
            }
        }
        c.pop_clip();

        // -- The track headers -------------------------------------------------------------------------
        c.push_clip(&at(0.0, RULER_H, HEADER_W, h - RULER_H));
        for (i, track) in tl.tracks.iter().enumerate() {
            let top = RULER_H - self.scroll_y + geo::track_top(tl, i);
            let th = geo::track_height(track.height);
            if top > h || top + th < RULER_H {
                continue;
            }
            self.paint_header(c, b, (i, track), top, th);
        }
        if tl.tracks.is_empty() {
            c.text_ellipsis(
                Resources::timeline_empty(),
                &at(12.0, RULER_H + 10.0, w - 24.0, 40.0),
                &c.formats().caption,
                &col(TEXT_FAINT),
            );
        }
        c.pop_clip();

        // -- The ruler -------------------------------------------------------------------------------------
        fill(0.0, 0.0, w, RULER_H, RULER_BG);
        fill(0.0, RULER_H - 1.0, w, 1.0, LINE);
        fill(0.0, 0.0, HEADER_W, RULER_H, HEADER_BG);
        c.text(Resources::timeline_tracks(), &at(12.0, 0.0, HEADER_W - 24.0, RULER_H), &c.formats().caption_strong, &col(TEXT_DIM), false);
        fill(HEADER_W - 1.0, 0.0, 1.0, h, LINE);
        c.push_clip(&at(HEADER_W, 0.0, w - HEADER_W, RULER_H));
        let step = ruler_step(ppf, fps, 72.0);
        let first = (self.view.scroll_x / ppf / step).floor() * step;
        let last = self.view.x_to_frame(f64::from(w - HEADER_W)) + step;
        let mut f = first.max(0.0);
        while f <= last {
            let x = HEADER_W + self.view.frame_to_x(f) as f32;
            fill(x, RULER_H - 8.0, 1.0, 8.0, Rgba::new(0x6b, 0x72, 0x80, 1.0));
            c.text(&ruler_label(f, fps, step), &at(x + 3.0, 0.0, 80.0, RULER_H - 6.0), &c.formats().micro, &col(TEXT_DIM), false);
            // Minor ticks.
            let minor = step / 5.0;
            if minor * ppf >= 6.0 {
                for k in 1..5 {
                    let mx = HEADER_W + self.view.frame_to_x(f + minor * f64::from(k)) as f32;
                    fill(mx, RULER_H - 4.0, 1.0, 4.0, LINE);
                }
            }
            f += step;
        }
        for m in &tl.markers {
            let x = HEADER_W + self.view.frame_to_x(m.frame) as f32;
            let color = Rgba::parse(&m.color).unwrap_or(PLAYHEAD);
            c.fill_triangle((b.left + x - 5.0, b.top + RULER_H - 11.0), (b.left + x + 5.0, b.top + RULER_H - 11.0), (b.left + x, b.top + RULER_H - 2.0), &col(color));
        }
        c.pop_clip();

        // -- The guide of a snap and the playhead --------------------------------------------------------
        c.push_clip(&at(HEADER_W, 0.0, w - HEADER_W, h));
        if let Some(g) = ed.snap_guide {
            let x = HEADER_W + self.view.frame_to_x(g) as f32;
            fill(x, RULER_H, 1.0, h - RULER_H, GUIDE);
        }
        let px = HEADER_W + self.view.frame_to_x(ed.frame()) as f32;
        fill(px - 0.5, 0.0, 2.0, h, PLAYHEAD);
        c.fill_triangle((b.left + px - 7.0, b.top + 2.0), (b.left + px + 8.0, b.top + 2.0), (b.left + px + 0.5, b.top + 14.0), &col(PLAYHEAD));
        c.pop_clip();

        // -- The scrollbar of the time axis ----------------------------------------------------------------
        let total = ed.duration_frames() * ppf;
        let view_w = f64::from(w - HEADER_W);
        if total > view_w {
            let thumb_w = ((view_w / total) * view_w).max(24.0) as f32;
            let x = HEADER_W + ((self.view.scroll_x / total) * view_w) as f32;
            c.fill_rounded(&at(x, h - 5.0, thumb_w, 3.0), 1.5, &col(Rgba::new(0x6b, 0x72, 0x80, 0.7)));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_clip(&self, c: &dyn Canvas, b: Rect, clip: &Clip, track: &Track, kind: TrackKind, rect: [f32; 4], selected: bool, label: &str, ppf: f64) {
        let [l, t, r, bt] = rect;
        let color = track_color(kind);
        let at = |x: f32, y: f32, x2: f32, y2: f32| Rect::new(b.left + x, b.top + y, b.left + x2, b.top + y2);
        let muted = track.muted;
        let alpha = if muted { 0.35 } else if selected { 0.95 } else { 0.72 };
        let body = at(l, t, r, bt);
        c.fill_rounded(&body, 4.0, &col(Rgba { a: alpha, ..color }));
        // Fades: the darkened triangle of the ramp.
        let dark = col(Rgba::new(0, 0, 0, 0.35));
        if let Some(fi) = clip.fade_in.filter(|f| *f > 0.0) {
            let fw = ((fi * ppf) as f32).min(r - l);
            c.fill_triangle((b.left + l, b.top + t), (b.left + l + fw, b.top + t), (b.left + l, b.top + bt), &dark);
        }
        if let Some(fo) = clip.fade_out.filter(|f| *f > 0.0) {
            let fw = ((fo * ppf) as f32).min(r - l);
            c.fill_triangle((b.left + r, b.top + t), (b.left + r - fw, b.top + t), (b.left + r, b.top + bt), &dark);
        }
        c.push_clip(&at(l + 1.0, t, r - 1.0, bt));
        // The picture of the clip: stand-in waveform for audio, a film strip hint for video.
        match kind {
            TrackKind::Audio => {
                let mid = (t + bt) / 2.0;
                let half = (bt - t) / 2.0 - 4.0;
                let step = 3.0_f32;
                let visible_from = (HEADER_W - l).max(0.0);
                let bars = (((r - l) / step) as usize).min(2400);
                let wave = waveform_placeholder(&clip.id, bars.max(1));
                let first = (visible_from / step) as usize;
                for (i, v) in wave.iter().enumerate().skip(first) {
                    let x = l + i as f32 * step;
                    if x > b.right - b.left {
                        break;
                    }
                    let hh = (half * v).max(1.0);
                    c.fill_rounded(&at(x, mid - hh, x + 2.0, mid + hh), 0.0, &col(Rgba::new(255, 255, 255, if muted { 0.2 } else { 0.5 })));
                }
            }
            TrackKind::Video | TrackKind::Subtitle | TrackKind::Fx | TrackKind::Other => {
                if clip.text.is_none() {
                    // Sprocket holes along the bottom edge: the poster of a clip nothing decodes.
                    let mut x = l + 6.0;
                    let right = r.min(b.right - b.left + 12.0);
                    while x < right {
                        if x > HEADER_W - 12.0 {
                            c.fill_rounded(&at(x, bt - 6.0, x + 5.0, bt - 3.0), 1.0, &col(Rgba::new(0, 0, 0, 0.28)));
                        }
                        x += 11.0;
                    }
                }
            }
        }
        // The name, after the icon of a title clip.
        let mut text_left = l + 6.0;
        if clip.text.is_some() {
            c.vector_icon("Type", &at(l + 5.0, t + 4.0, l + 19.0, t + 18.0), 13.0, &col(Rgba::WHITE));
            text_left = l + 22.0;
        }
        if r - text_left > 12.0 {
            c.text_ellipsis(label, &at(text_left, t + 1.0, r - 4.0, t + 22.0), &c.formats().caption_strong, &col(Rgba::WHITE));
        }
        c.pop_clip();
        if selected {
            c.stroke_rounded_w(&body, 4.0, &col(Rgba::WHITE), 2.0);
            // The grips of the trim handles.
            let g = col(Rgba::new(255, 255, 255, 0.9));
            let mid = (t + bt) / 2.0;
            c.fill_rounded(&at(l + 2.5, mid - 7.0, l + 4.5, mid + 7.0), 1.0, &g);
            c.fill_rounded(&at(r - 4.5, mid - 7.0, r - 2.5, mid + 7.0), 1.0, &g);
        } else {
            c.stroke_rounded_w(&body, 4.0, &col(Rgba { a: 0.9, ..color }), 1.0);
        }
    }

    fn paint_header(&self, c: &dyn Canvas, b: Rect, (index, track): (usize, &Track), top: f32, th: f32) {
        let at = |x: f32, y: f32, ww: f32, hh: f32| Rect::new(b.left + x, b.top + y, b.left + x + ww, b.top + y + hh);
        let kind = track.track_kind();
        c.fill_rounded(&at(0.0, top, HEADER_W - 1.0, th), 0.0, &col(HEADER_BG));
        c.fill_rounded(&at(0.0, top + th - 1.0, HEADER_W - 1.0, 1.0), 0.0, &col(LINE));
        // The colour tag and the icon of the kind.
        c.fill_rounded(&at(0.0, top, 4.0, th - 1.0), 0.0, &col(track_color(kind)));
        let icon = match kind {
            TrackKind::Audio => "AudioLines",
            TrackKind::Subtitle => "Captions",
            TrackKind::Fx => "Blend",
            _ => "Video",
        };
        c.vector_icon(icon, &at(12.0, top + th / 2.0 - 8.0, 16.0, 16.0), 15.0, &col(TEXT_DIM));
        let name = if track.name.is_empty() { kind.as_str() } else { track.name.as_str() };
        c.text_ellipsis(name, &at(34.0, top, HEADER_W - 34.0 - 2.0 * geo::BUTTON - 20.0, th), &c.formats().caption_strong, &col(TEXT));
        for part in [HeaderPart::Lock, HeaderPart::Mute] {
            let [l, t, r, bt] = geo::header_button(part, th);
            let on = if part == HeaderPart::Lock { track.locked } else { track.muted };
            let hot = matches!(self.hover, Some(Hit::Header(i, p)) if i == index && p == part);
            let icon = match (part, on) {
                (HeaderPart::Lock, true) => "Lock",
                (HeaderPart::Lock, false) => "LockOpen",
                (_, true) => "VolumeX",
                _ => "Volume2",
            };
            let rect = at(l, top + t, r - l, bt - t);
            if on {
                c.fill_rounded(&rect, 4.0, &col(Rgba::new(0xef, 0x44, 0x44, 0.25)));
            } else if hot {
                c.fill_rounded(&rect, 4.0, &col(Rgba::new(255, 255, 255, 0.08)));
            }
            let tint = if on { col(Rgba::new(0xfc, 0xa5, 0xa5, 1.0)) } else { col(TEXT_FAINT) };
            c.vector_icon(icon, &at(l + 3.0, top + t + 3.0, 14.0, 14.0), 14.0, &tint);
        }
    }
}

impl Control for TimelineCanvas {
    fn get_preferred_size(&self, _canvas: &dyn Canvas, _proposed: Size) -> Size {
        Size { width: 900.0, height: 260.0 }
    }

    fn on_paint(&mut self, e: &mut PaintEventCx<'_>) {
        self.bounds = e.clip_rectangle;
        if self.needs_fit && e.clip_rectangle.right - e.clip_rectangle.left > HEADER_W + 100.0 {
            self.needs_fit = false;
            self.zoom_fit();
        }
        let c: &dyn Canvas = e.graphics;
        let b = e.clip_rectangle;
        self.paint_all(c, b);
        e.raise(self, "OnPaint");
    }

    fn on_mouse_wheel(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let (x, notches, mods) = (e.args().x, f64::from(e.args().delta), e.args().mods);
        if mods.ctrl {
            self.view.zoom_at(1.2f64.powf(notches), f64::from(x - HEADER_W));
        } else if mods.shift || self.editor.as_ref().is_none_or(|ed| geo::content_height(&ed.borrow().timeline) <= self.size().height - RULER_H) {
            self.view.scroll_x = (self.view.scroll_x - notches * 90.0).max(0.0);
        } else {
            let max = self.editor.as_ref().map_or(0.0, |ed| (geo::content_height(&ed.borrow().timeline) - (self.size().height - RULER_H)).max(0.0));
            self.scroll_y = (self.scroll_y - notches as f32 * 40.0).clamp(0.0, max);
        }
        self.invalidate();
        e.raise(&*self, "OnMouseWheel");
    }

    fn on_mouse_down(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        self.focus();
        let (x, y, button) = (e.args().x, e.args().y, e.args().button);
        if button == MouseButton::Middle {
            self.gesture = Gesture::Pan { x, y };
            e.raise(&*self, "OnMouseDown");
            return;
        }
        let Some(shared) = self.editor.clone() else { return };
        if button != MouseButton::Left {
            e.raise(&*self, "OnMouseDown");
            return;
        }
        let hit = geo::hit(&shared.borrow().timeline, &self.view, self.scroll_y, x, y);
        match hit {
            Hit::Ruler => {
                self.gesture = Gesture::Scrub;
                let f = self.frame_at(x);
                shared.borrow_mut().set_playhead(f.round());
                self.changed();
            }
            Hit::Header(ti, part) => {
                let mut ed = shared.borrow_mut();
                match part {
                    HeaderPart::Lock => {
                        let locked = ed.timeline.tracks.get(ti).is_some_and(|t| t.locked);
                        ed.set_track_flag(ti, None, Some(!locked));
                    }
                    HeaderPart::Mute => {
                        let muted = ed.timeline.tracks.get(ti).is_some_and(|t| t.muted);
                        ed.set_track_flag(ti, Some(!muted), None);
                    }
                    HeaderPart::Body => {}
                }
                drop(ed);
                self.changed();
            }
            Hit::Clip(id, mode) => {
                // The gesture starts at once: the clip is selected, a drag moves it.
                let started = shared.borrow_mut().begin_drag(&id, mode);
                if started {
                    self.gesture = Gesture::Clip { start_x: x };
                } else {
                    // A clip of a locked track: selectable, not draggable.
                    shared.borrow_mut().select(Some(&id));
                }
                self.pressed = Some(Hit::Clip(id, mode));
                self.changed();
            }
            Hit::Track(_) | Hit::Nothing => {
                shared.borrow_mut().select(None);
                self.changed();
            }
        }
        e.raise(&*self, "OnMouseDown");
    }

    fn on_mouse_move(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let (x, y, button) = (e.args().x, e.args().y, e.args().button);
        let Some(shared) = self.editor.clone() else { return };
        let pressed = button == MouseButton::Left || button == MouseButton::Middle;
        if !pressed {
            // A drag whose release was missed (the pointer left the window): finish it.
            if self.gesture != Gesture::None {
                shared.borrow_mut().end_drag();
                self.gesture = Gesture::None;
                self.changed();
            }
            let hit = geo::hit(&shared.borrow().timeline, &self.view, self.scroll_y, x, y);
            if self.hover.as_ref() != Some(&hit) {
                self.hover = Some(hit);
            }
            e.raise(&*self, "OnMouseMove");
            return;
        }
        match self.gesture.clone() {
            Gesture::Scrub => {
                let f = self.frame_at(x).round();
                // Scrubbing past the edge of the view scrolls it.
                let right = self.size().width;
                if x > right - 8.0 {
                    self.view.scroll_x += 24.0;
                } else if x < HEADER_W + 8.0 {
                    self.view.scroll_x = (self.view.scroll_x - 24.0).max(0.0);
                }
                shared.borrow_mut().set_playhead(f);
                self.changed();
            }
            Gesture::Clip { start_x } => {
                let ppf = self.view.px_per_frame;
                let delta = f64::from(x - start_x) / ppf;
                let threshold = 8.0 / ppf;
                let target = {
                    let ed = shared.borrow();
                    geo::track_at(&ed.timeline, self.scroll_y, y)
                };
                shared.borrow_mut().drag_to(delta, target, threshold);
                self.changed();
            }
            Gesture::Pan { x: lx, y: ly } => {
                self.view.scroll_x = (self.view.scroll_x - f64::from(x - lx)).max(0.0);
                self.scroll_y = (self.scroll_y - (y - ly)).max(0.0);
                self.gesture = Gesture::Pan { x, y };
                self.invalidate();
            }
            Gesture::None => {}
        }
        e.raise(&*self, "OnMouseMove");
    }

    fn on_mouse_up(&mut self, e: &mut EventCx<'_, MouseEventArgs>) {
        let gesture = std::mem::replace(&mut self.gesture, Gesture::None);
        self.pressed = None;
        if let (Gesture::Clip { .. }, Some(shared)) = (&gesture, self.editor.clone()) {
            shared.borrow_mut().end_drag();
            self.changed();
        }
        e.raise(&*self, "OnMouseUp");
    }

    fn on_mouse_leave(&mut self, e: &mut EventCx<'_, EmptyEventArgs>) {
        self.hover = None;
        e.raise(&*self, "OnMouseLeave");
    }

    fn cursor_at(&self, _x: f32, _y: f32) -> Option<kubuno_desktop::controls::host::Cursor> {
        use kubuno_desktop::controls::host::Cursor as C;
        Some(match (&self.gesture, &self.hover) {
            (Gesture::Pan { .. }, _) => C::Move,
            (Gesture::Clip { .. }, _) => match self.pressed {
                Some(Hit::Clip(_, DragMode::Move)) => C::Move,
                _ => C::ResizeEW,
            },
            (_, Some(Hit::Clip(_, DragMode::Move))) => C::Move,
            (_, Some(Hit::Clip(_, _))) => C::ResizeEW,
            (_, Some(Hit::Header(_, HeaderPart::Lock | HeaderPart::Mute))) => C::Hand,
            (_, Some(Hit::Ruler)) => C::ResizeEW,
            _ => C::Arrow,
        })
    }

    fn is_input_key(&self, key: Keys) -> bool {
        use kubuno_desktop::controls::host::vk;
        [vk::LEFT, vk::RIGHT, vk::HOME, vk::END, vk::SPACE, vk::DELETE].contains(&key.key.0)
    }

    fn on_key_down(&mut self, e: &mut EventCx<'_, KeyEventArgs>) {
        use kubuno_desktop::controls::host::vk;
        let (key, mods) = (e.args().key.0, e.args().mods);
        let Some(shared) = self.editor.clone() else { return };
        let mut handled = true;
        if key == vk::SPACE {
            self.keys_command("play");
        } else if key == vk::DELETE {
            self.keys_command(if mods.shift { "ripple_delete" } else { "delete" });
        } else if key == vk::letter('S') && mods.is_none() {
            self.keys_command("split");
        } else if key == vk::LEFT || key == vk::RIGHT {
            let sign = if key == vk::LEFT { -1.0 } else { 1.0 };
            let frames = if mods.shift { shared.borrow().fps().round() } else { 1.0 };
            shared.borrow_mut().step(sign * frames);
            self.reveal_playhead();
            self.changed();
        } else if key == vk::HOME {
            self.keys_command("start");
        } else if key == vk::END {
            self.keys_command("end");
        } else {
            handled = false;
        }
        if handled {
            e.args_mut().suppress();
        }
        e.raise(&*self, "OnKeyDown");
    }
}
