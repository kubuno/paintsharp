//! The properties of the selected clip the inspector edits, by name (the web's inspector fields): timing,
//! opacity and fades, speed and volume, the transform and, for a title clip, its text.
//!
//! The values arrive as the text of a field (`"12"`, `"#ff0000"`, `"center"`, `"true"`); a value that does not
//! parse, or that does not apply to the clip (text properties of a media clip), changes nothing.

use crate::editor::Editor;
use crate::timeline::{Clip, ClipText, Transform};

fn transform(c: &mut Clip) -> &mut Transform {
    c.transform.get_or_insert_with(Transform::default)
}

fn title(c: &mut Clip) -> Option<&mut ClipText> {
    c.text.as_mut()
}

/// A fade length: whole frames, at most the clip's length; 0 removes the fade.
fn fade(v: f64, len: f64) -> Option<f64> {
    let f = v.round().clamp(0.0, len.max(0.0));
    (f > 0.0).then_some(f)
}

impl Editor {
    /// Sets property `name` of the selected clip from the text `value`; returns whether the clip changed.
    pub fn set_clip_property(&mut self, name: &str, value: &str) -> bool {
        let number = value.trim().replace(',', ".").parse::<f64>().ok().filter(|v| v.is_finite());
        let flag = value.trim().eq_ignore_ascii_case("true");
        let text = value.to_string();
        match (name, number) {
            ("start", Some(v)) => self.set_selected_start(v),
            ("duration", Some(v)) => self.set_selected_length(v),
            ("in", Some(v)) => self.update_selected("in", |c| {
                let len = c.len();
                c.in_point = v.round().max(0.0);
                c.out_point = c.in_point + len;
            }),
            ("opacity", Some(v)) => self.update_selected("opacity", |c| transform(c).opacity = v.clamp(0.0, 100.0)),
            ("fade_in", Some(v)) => self.update_selected("fade_in", |c| c.fade_in = fade(v, c.len())),
            ("fade_out", Some(v)) => self.update_selected("fade_out", |c| c.fade_out = fade(v, c.len())),
            ("speed", Some(v)) => self.update_selected("speed", |c| c.speed = v.clamp(0.1, 8.0)),
            ("volume", Some(v)) => self.update_selected("volume", |c| c.volume = (v / 100.0).clamp(0.0, 1.0)),
            ("tf_x", Some(v)) => self.update_selected("tf_x", |c| transform(c).x = v.round()),
            ("tf_y", Some(v)) => self.update_selected("tf_y", |c| transform(c).y = v.round()),
            ("tf_scale", Some(v)) => self.update_selected("tf_scale", |c| transform(c).scale = (v / 100.0).max(0.05)),
            ("tf_rotation", Some(v)) => self.update_selected("tf_rotation", |c| transform(c).rotation = v.round()),
            ("tf_reset", _) => self.reset_transform_selected(),
            ("text_content", _) => self.update_selected("text_content", |c| {
                if let Some(t) = title(c) {
                    t.content = text;
                }
            }),
            ("text_size", Some(v)) => self.update_selected("text_size", |c| {
                if let Some(t) = title(c) {
                    t.font_size = v.round().clamp(4.0, 400.0);
                }
            }),
            ("text_color", _) => self.update_selected("text_color", |c| {
                if let Some(t) = title(c) {
                    t.color = text;
                }
            }),
            ("text_align", _) => self.update_selected("text_align", |c| {
                if let Some(t) = title(c) {
                    if matches!(text.as_str(), "left" | "center" | "right") {
                        t.align = text;
                    }
                }
            }),
            ("text_bold", _) => self.update_selected("text_bold", |c| {
                if let Some(t) = title(c) {
                    t.bold = flag;
                }
            }),
            ("text_italic", _) => self.update_selected("text_italic", |c| {
                if let Some(t) = title(c) {
                    t.italic = flag;
                }
            }),
            ("text_stroke", Some(v)) => self.update_selected("text_stroke", |c| {
                if let Some(t) = title(c) {
                    t.stroke_width = Some(v.round().clamp(0.0, 40.0));
                }
            }),
            ("text_stroke_color", _) => self.update_selected("text_stroke_color", |c| {
                if let Some(t) = title(c) {
                    t.stroke_color = Some(text);
                }
            }),
            ("text_x", Some(v)) => self.update_selected("text_x", |c| {
                if let Some(t) = title(c) {
                    t.x = v.round();
                }
            }),
            ("text_y", Some(v)) => self.update_selected("text_y", |c| {
                if let Some(t) = title(c) {
                    t.y = v.round();
                }
            }),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::default_composition;
    use crate::timeline::{Clip, Timeline, Track, TrackKind};
    use serde_json::Value;

    fn editor() -> Editor {
        let mut tl = Timeline::default();
        let mut v = Track::new("v", TrackKind::Video, "Video");
        v.clips.push(Clip::media("a", "m", "v", 10.0, 100.0));
        let mut t = Track::new("s", TrackKind::Subtitle, "Titles");
        let mut c = Clip::media("t", "", "s", 0.0, 50.0);
        c.text = Some(ClipText::titled("Hi"));
        t.clips.push(c);
        tl.tracks = vec![v, t];
        let mut e = Editor::new("T", default_composition(), Value::Null, tl, vec![], 1);
        e.select(Some("a"));
        e
    }

    #[test]
    fn timing_properties() {
        let mut e = editor();
        assert!(e.set_clip_property("start", "20"));
        assert!(e.set_clip_property("duration", "40"));
        assert!(e.set_clip_property("in", "15"));
        let c = e.selected_clip().unwrap();
        assert_eq!((c.start_frame, c.end_frame, c.in_point, c.out_point), (20.0, 60.0, 15.0, 55.0));
        assert!(!e.set_clip_property("start", "abc"), "an unreadable number changes nothing");
        assert!(!e.set_clip_property("start", "20"), "the same value changes nothing");
        assert!(e.set_clip_property("start", "21,0"), "a decimal comma reads");
    }

    #[test]
    fn opacity_fades_speed_volume_and_transform() {
        let mut e = editor();
        assert!(e.set_clip_property("opacity", "150"));
        assert_eq!(e.selected_clip().unwrap().transform.as_ref().unwrap().opacity, 100.0, "clamped");
        assert!(e.set_clip_property("opacity", "40"));
        assert!(e.set_clip_property("fade_in", "30"));
        assert!(e.set_clip_property("fade_out", "500"));
        assert!(e.set_clip_property("speed", "0.01"));
        assert!(e.set_clip_property("volume", "50"));
        assert!(e.set_clip_property("tf_scale", "150"));
        assert!(e.set_clip_property("tf_x", "-12.4"));
        assert!(e.set_clip_property("tf_rotation", "90"));
        let c = e.selected_clip().unwrap();
        assert_eq!((c.fade_in, c.fade_out), (Some(30.0), Some(100.0)));
        assert_eq!((c.speed, c.volume), (0.1, 0.5));
        let t = c.transform.as_ref().unwrap();
        assert_eq!((t.opacity, t.scale, t.x, t.rotation), (40.0, 1.5, -12.0, 90.0));
        assert!(e.set_clip_property("fade_in", "0"));
        assert_eq!(e.selected_clip().unwrap().fade_in, None, "no fade removes the key");
        assert!(e.set_clip_property("tf_reset", ""));
        assert!(e.selected_clip().unwrap().transform.as_ref().unwrap().is_identity());
    }

    #[test]
    fn text_properties_only_apply_to_titles() {
        let mut e = editor();
        assert!(!e.set_clip_property("text_content", "nope"), "a media clip has no text");
        assert!(!e.set_clip_property("text_size", "20"));
        e.select(Some("t"));
        assert!(e.set_clip_property("text_content", "Bonjour"));
        assert!(e.set_clip_property("text_size", "120"));
        assert!(e.set_clip_property("text_color", "#ff0000"));
        assert!(e.set_clip_property("text_align", "left"));
        assert!(!e.set_clip_property("text_align", "diagonal"));
        assert!(e.set_clip_property("text_bold", "false"));
        assert!(e.set_clip_property("text_italic", "true"));
        assert!(e.set_clip_property("text_stroke", "0"));
        assert!(e.set_clip_property("text_stroke_color", "#00ff00"));
        assert!(e.set_clip_property("text_x", "10"));
        assert!(e.set_clip_property("text_y", "-40"));
        let t = e.selected_clip().unwrap().text.clone().unwrap();
        assert_eq!((t.content.as_str(), t.font_size, t.color.as_str(), t.align.as_str()), ("Bonjour", 120.0, "#ff0000", "left"));
        assert_eq!((t.bold, t.italic, t.stroke_width, t.stroke_color.as_deref()), (false, true, Some(0.0), Some("#00ff00")));
        assert_eq!((t.x, t.y), (10.0, -40.0));
    }

    #[test]
    fn typing_in_a_field_is_one_undo_step() {
        let mut e = editor();
        e.select(Some("t"));
        for s in ["B", "Bo", "Bon", "Bonj"] {
            assert!(e.set_clip_property("text_content", s));
        }
        assert!(e.undo());
        assert_eq!(e.selected_clip().unwrap().text.as_ref().unwrap().content, "Hi");
        assert!(!e.can_undo());
    }

    #[test]
    fn unknown_properties_do_nothing() {
        let mut e = editor();
        assert!(!e.set_clip_property("nonsense", "1"));
        e.select(None);
        assert!(!e.set_clip_property("start", "5"));
    }
}
