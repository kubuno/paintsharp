//! Code-behind of the user control `InspectorPanel` (`inspector_panel.kbcontrol`): the Inspector of the selected
//! clip (the web's `inspector` panel of `MotionEditorPage.tsx`).
//!
//! The window hands the panel the selection ([`InspectorPanel::set_state`]); what the user changes leaves as ONE
//! event, `ClipEdited` ([`ClipEditEventArgs`]: the engine's property name and the new value as text), which the
//! window gives to `Editor::set_clip_property`. A value written by the window (`ChangeSource::Binding`) never
//! comes back as an edit.

use kubuno_desktop::views::events::ChangeSource;
use kubuno_desktop::views::prelude::*;
use kubuno_paintsharp_motion_core::time::frame_to_time;
use kubuno_paintsharp_motion_core::Clip;

/// What the inspector shows of a clip (pure: unit-tested).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClipView {
    pub id: String,
    pub name: String,
    /// « Video track: Video 1 ».
    pub track: String,
    pub is_text: bool,
    pub start: f32,
    pub duration: f32,
    pub in_point: f32,
    pub out_point: f32,
    pub end_time: String,
    pub opacity: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub speed: f32,
    pub volume: f32,
    pub tf_x: f32,
    pub tf_y: f32,
    pub tf_scale: f32,
    pub tf_rotation: f32,
    pub text_content: String,
    pub text_size: f32,
    pub text_color: String,
    pub text_align: String,
    pub text_bold: bool,
    pub text_italic: bool,
    pub text_stroke: f32,
    pub text_stroke_color: String,
    pub text_x: f32,
    pub text_y: f32,
}

/// A `#rrggbb` string a colour field accepts: `fallback` for anything else (`rgba(...)`, a name, nothing).
fn swatch(c: &str, fallback: &str) -> String {
    let ok = c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|ch| ch.is_ascii_hexdigit());
    if ok {
        c.to_string()
    } else {
        fallback.to_string()
    }
}

impl ClipView {
    /// The view of `clip` (on a track named `track`, drawn at `fps`).
    pub fn of(clip: &Clip, name: &str, track: &str, fps: f64) -> ClipView {
        let tf = clip.transform.clone().unwrap_or_default();
        let t = clip.text.clone().unwrap_or_else(|| kubuno_paintsharp_motion_core::ClipText::titled(""));
        ClipView {
            id: clip.id.clone(),
            name: name.to_string(),
            track: track.to_string(),
            is_text: clip.text.is_some(),
            start: clip.start_frame as f32,
            duration: clip.len() as f32,
            in_point: clip.in_point as f32,
            out_point: clip.out_point as f32,
            end_time: frame_to_time(clip.end_frame, fps),
            opacity: tf.opacity as f32,
            fade_in: clip.fade_in.unwrap_or(0.0) as f32,
            fade_out: clip.fade_out.unwrap_or(0.0) as f32,
            speed: clip.speed as f32,
            volume: (clip.volume * 100.0).round() as f32,
            tf_x: tf.x as f32,
            tf_y: tf.y as f32,
            tf_scale: (tf.scale * 100.0).round() as f32,
            tf_rotation: tf.rotation as f32,
            text_content: t.content,
            text_size: t.font_size as f32,
            text_color: swatch(&t.color, "#ffffff"),
            text_align: if t.align.is_empty() { "center".into() } else { t.align },
            text_bold: t.bold,
            text_italic: t.italic,
            text_stroke: t.stroke_width.unwrap_or(0.0) as f32,
            text_stroke_color: swatch(t.stroke_color.as_deref().unwrap_or(""), "#000000"),
            text_x: t.x as f32,
            text_y: t.y as f32,
        }
    }
}

/// An edit of the panel: the engine's property name and the new value as text.
#[derive(kubuno_desktop::views::events::EventArgs, Debug, Clone, Default, PartialEq)]
pub struct ClipEditEventArgs {
    pub property: String,
    pub value: String,
}

/// The Inspector (see the module doc).
#[derive(UserControl)]
#[user_control(view = "inspector_panel.kbcontrol")]
#[category("Motion")]
#[default_event("ClipEdited")]
pub struct InspectorPanel {
    base: UserControlCore,
    /// Occurs when the user changes a property of the selected clip.
    #[event]
    #[category("Action")]
    pub clip_edited: Event<ClipEditEventArgs>,
    #[property(bindable)]
    #[browsable(false)]
    pub show_hint: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub show_clip: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub show_media: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub show_text: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub clip_name: String,
    #[property(bindable)]
    #[browsable(false)]
    pub clip_track: String,
    #[property(bindable)]
    #[browsable(false)]
    pub start: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub duration: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub in_point: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub out_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub end_text: String,
    #[property(bindable)]
    #[browsable(false)]
    pub opacity: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub fade_in: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub fade_out: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub speed: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub volume: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub tf_x: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub tf_y: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub tf_scale: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub tf_rotation: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub text_content: String,
    #[property(bindable)]
    #[browsable(false)]
    pub text_size: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub text_color: String,
    #[property(bindable)]
    #[browsable(false)]
    pub text_align: String,
    #[property(bindable)]
    #[browsable(false)]
    pub text_bold: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub text_italic: bool,
    #[property(bindable)]
    #[browsable(false)]
    pub text_stroke: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub text_stroke_color: String,
    #[property(bindable)]
    #[browsable(false)]
    pub text_x: f32,
    #[property(bindable)]
    #[browsable(false)]
    pub text_y: f32,
    shown: Option<ClipView>,
}

impl Default for InspectorPanel {
    fn default() -> Self {
        Self {
            base: UserControlCore::default(),
            clip_edited: Event::default(),
            show_hint: true,
            show_clip: false,
            show_media: false,
            show_text: false,
            clip_name: String::new(),
            clip_track: String::new(),
            start: 0.0,
            duration: 1.0,
            in_point: 0.0,
            out_text: String::new(),
            end_text: String::new(),
            opacity: 100.0,
            fade_in: 0.0,
            fade_out: 0.0,
            speed: 1.0,
            volume: 100.0,
            tf_x: 0.0,
            tf_y: 0.0,
            tf_scale: 100.0,
            tf_rotation: 0.0,
            text_content: String::new(),
            text_size: 72.0,
            text_color: "#ffffff".into(),
            text_align: "center".into(),
            text_bold: false,
            text_italic: false,
            text_stroke: 0.0,
            text_stroke_color: "#000000".into(),
            text_x: 0.0,
            text_y: 0.0,
            shown: None,
        }
    }
}

/// Writes `value` into `field` only when it differs, so a refresh never disturbs a field being typed in.
fn put<T: PartialEq>(field: &mut T, value: T) {
    if *field != value {
        *field = value;
    }
}

impl InspectorPanel {
    /// Shows `view` (the selected clip), or the hint for `None`.
    pub fn set_state(&mut self, view: Option<ClipView>) {
        if self.shown == view {
            return;
        }
        self.show_hint = view.is_none();
        self.show_clip = view.is_some();
        if let Some(v) = &view {
            self.show_text = v.is_text;
            self.show_media = !v.is_text;
            put(&mut self.clip_name, v.name.clone());
            put(&mut self.clip_track, v.track.clone());
            put(&mut self.start, v.start);
            put(&mut self.duration, v.duration);
            put(&mut self.in_point, v.in_point);
            put(&mut self.out_text, format!("{}", v.out_point));
            put(&mut self.end_text, v.end_time.clone());
            put(&mut self.opacity, v.opacity);
            put(&mut self.fade_in, v.fade_in);
            put(&mut self.fade_out, v.fade_out);
            put(&mut self.speed, v.speed);
            put(&mut self.volume, v.volume);
            put(&mut self.tf_x, v.tf_x);
            put(&mut self.tf_y, v.tf_y);
            put(&mut self.tf_scale, v.tf_scale);
            put(&mut self.tf_rotation, v.tf_rotation);
            put(&mut self.text_content, v.text_content.clone());
            put(&mut self.text_size, v.text_size);
            put(&mut self.text_color, v.text_color.clone());
            put(&mut self.text_align, v.text_align.clone());
            put(&mut self.text_bold, v.text_bold);
            put(&mut self.text_italic, v.text_italic);
            put(&mut self.text_stroke, v.text_stroke);
            put(&mut self.text_stroke_color, v.text_stroke_color.clone());
            put(&mut self.text_x, v.text_x);
            put(&mut self.text_y, v.text_y);
        } else {
            self.show_text = false;
            self.show_media = false;
        }
        self.shown = view;
    }

    fn emit(&mut self, property: &str, value: impl ToString) {
        self.raise_clip_edited(ClipEditEventArgs { property: property.to_string(), value: value.to_string() });
    }

    fn by_user(source: ChangeSource) -> bool {
        source == ChangeSource::User
    }

    fn number(&mut self, property: &str, e: &NumericValueChangedEventArgs) {
        if Self::by_user(e.source) {
            // A field holds an `f32`: write the number the way it is typed (`2.3`, not `2.299999952`).
            let v: f64 = format!("{}", e.new).parse().unwrap_or(f64::from(e.new));
            self.emit(property, v);
        }
    }

    fn text(&mut self, property: &str, e: &TextChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit(property, &e.new);
        }
    }
}

#[kubuno_desktop::views::event_handlers]
impl InspectorPanel {
    fn start_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("start", e);
    }
    fn duration_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("duration", e);
    }
    fn in_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("in", e);
    }
    fn opacity_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("opacity", e);
    }
    fn fade_in_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("fade_in", e);
    }
    fn fade_out_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("fade_out", e);
    }
    fn speed_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("speed", e);
    }
    fn volume_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("volume", e);
    }
    fn tf_x_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("tf_x", e);
    }
    fn tf_y_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("tf_y", e);
    }
    fn tf_scale_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("tf_scale", e);
    }
    fn tf_rotation_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("tf_rotation", e);
    }
    fn tf_reset_click(&mut self) {
        self.emit("tf_reset", "");
    }
    fn text_content_changed(&mut self, e: &TextChangedEventArgs) {
        self.text("text_content", e);
    }
    fn text_size_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("text_size", e);
    }
    fn text_color_changed(&mut self, e: &TextChangedEventArgs) {
        if !e.new.is_empty() {
            self.text("text_color", e);
        }
    }
    fn text_align_changed(&mut self, e: &TextChangedEventArgs) {
        if !e.new.is_empty() {
            self.text("text_align", e);
        }
    }
    fn bold_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("text_bold", e.new);
        }
    }
    fn italic_changed(&mut self, e: &CheckedChangedEventArgs) {
        if Self::by_user(e.source) {
            self.emit("text_italic", e.new);
        }
    }
    fn stroke_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("text_stroke", e);
    }
    fn stroke_color_changed(&mut self, e: &TextChangedEventArgs) {
        if !e.new.is_empty() {
            self.text("text_stroke_color", e);
        }
    }
    fn text_x_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("text_x", e);
    }
    fn text_y_changed(&mut self, e: &NumericValueChangedEventArgs) {
        self.number("text_y", e);
    }
    fn delete_click(&mut self) {
        self.emit("delete", "");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kubuno_paintsharp_motion_core::{ClipText, Transform};

    #[test]
    fn a_media_clip_is_shown_with_its_timing_and_defaults() {
        let mut c = Clip::media("c", "m", "t", 25.0, 100.0);
        c.in_point = 10.0;
        c.out_point = 110.0;
        c.volume = 0.8;
        c.fade_in = Some(5.0);
        let v = ClipView::of(&c, "intro.mp4", "Video", 25.0);
        assert!(!v.is_text);
        assert_eq!((v.start, v.duration, v.in_point, v.out_point), (25.0, 100.0, 10.0, 110.0));
        assert_eq!((v.opacity, v.volume, v.tf_scale, v.fade_in, v.fade_out), (100.0, 80.0, 100.0, 5.0, 0.0));
        assert_eq!(v.end_time, "00:05:00");
    }

    #[test]
    fn a_title_clip_shows_its_text_and_a_css_colour_falls_back() {
        let mut c = Clip::media("c", "", "t", 0.0, 75.0);
        let mut t = ClipText::titled("Hello");
        t.color = "rgba(255,0,0,0.5)".into();
        t.stroke_width = None;
        c.text = Some(t);
        c.transform = Some(Transform { opacity: 60.0, scale: 1.5, ..Default::default() });
        let v = ClipView::of(&c, "Hello", "Titles", 25.0);
        assert!(v.is_text);
        assert_eq!((v.text_content.as_str(), v.text_size, v.text_color.as_str(), v.text_stroke), ("Hello", 72.0, "#ffffff", 0.0));
        assert_eq!((v.opacity, v.tf_scale), (60.0, 150.0));
        assert_eq!(swatch("#12ab34", "#000000"), "#12ab34");
        assert_eq!(swatch("#12ab3", "#000000"), "#000000");
    }
}
