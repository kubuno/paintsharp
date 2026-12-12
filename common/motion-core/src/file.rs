//! The `.kbmot` file and the project container.
//!
//! The server keeps a video project in two places: the **content** is a `.kbmot` file in Drive,
//! `{ "version": 1, "timeline_data": { "tracks": [...], "markers": [...] } }` (`content_files.rs`:
//! `motion_content_from`), and the **metadata** - composition, render settings, media - are database rows. A local
//! `.kbmot` file (`--file`) has only the content, so this container also accepts, next to `timeline_data`,
//! optional `composition`, `render_settings` and `media` keys (what a Drive-less session needs to show the project
//! at the right size and name its sources). Every other key is preserved.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::editor::{default_composition, Editor};
use crate::media::MediaItem;
use crate::model::{MotionComposition, TimelineData};
use crate::timeline::Timeline;

/// The `.kbmot` envelope version the web and the server write.
pub const FILE_VERSION: u32 = 1;

/// The content of a `.kbmot` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionFile {
    #[serde(default = "version_one")]
    pub version: u32,
    #[serde(default)]
    pub timeline_data: Timeline,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composition: Option<MotionComposition>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render_settings: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<Vec<MediaItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn version_one() -> u32 {
    FILE_VERSION
}

/// Why a file could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileError(pub String);

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FileError {}

impl MotionFile {
    /// Reads the text of a `.kbmot` file. Also accepts a bare `{ "tracks": [...], "markers": [...] }` timeline.
    pub fn parse(text: &str) -> Result<MotionFile, FileError> {
        let value: Value = serde_json::from_str(text).map_err(|e| FileError(format!("not JSON: {e}")))?;
        let object = value.as_object().ok_or_else(|| FileError("the file is not a JSON object".into()))?;
        if !object.contains_key("timeline_data") && (object.contains_key("tracks") || object.contains_key("markers")) {
            let timeline: Timeline = serde_json::from_value(value).map_err(|e| FileError(format!("unreadable timeline: {e}")))?;
            return Ok(MotionFile { version: FILE_VERSION, timeline_data: timeline, composition: None, render_settings: None, media: None, title: None, extra: Map::new() });
        }
        serde_json::from_value(value).map_err(|e| FileError(format!("unreadable project: {e}")))
    }

    /// The text of the file (indented, for a local file one can read).
    pub fn to_text(&self) -> Result<String, FileError> {
        serde_json::to_string_pretty(self).map_err(|e| FileError(e.to_string()))
    }

    /// The editing session over this file; `fallback_title` names a file without a title (its file name).
    pub fn into_editor(self, fallback_title: &str, seed: u64) -> Editor {
        let mut composition = self.composition.unwrap_or_else(default_composition);
        let end = self.timeline_data.end_frame().ceil();
        if end > f64::from(composition.duration_frames) {
            composition.duration_frames = end as u32;
        }
        let mut editor = Editor::new(
            self.title.as_deref().unwrap_or(fallback_title),
            composition,
            self.render_settings.unwrap_or(Value::Null),
            self.timeline_data,
            self.media.unwrap_or_default(),
            seed,
        );
        editor.file_extra = self.extra;
        editor
    }

    /// The file of a session: its timeline, composition, render settings and the bin.
    pub fn of_editor(editor: &Editor) -> MotionFile {
        MotionFile {
            version: FILE_VERSION,
            timeline_data: editor.timeline.clone(),
            composition: Some(editor.composition.clone()),
            render_settings: if editor.render_settings.is_null() { None } else { Some(editor.render_settings.clone()) },
            media: Some(editor.media.clone()),
            title: Some(editor.title.clone()),
            extra: editor.file_extra.clone(),
        }
    }
}

/// The body of `PUT /video-projects/:id/timeline` for a session.
pub fn server_timeline(editor: &Editor) -> TimelineData {
    editor.timeline.to_data()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A timeline as the web editor writes it: a video track with a clip carrying a transform, effects, fades and
    /// an unknown field, a subtitle track with a title clip, an audio track, markers, and a field only a newer
    /// editor knows (`futureThing`).
    fn web_timeline() -> Value {
        json!({
            "tracks": [
                { "id": "t-video", "type": "video", "name": "Video", "muted": false, "locked": false, "height": 48,
                  "colorLabel": "blue",
                  "clips": [
                    { "id": "c1", "mediaId": "m1", "trackId": "t-video", "startFrame": 0, "endFrame": 125, "inPoint": 0, "outPoint": 125,
                      "speed": 1, "volume": 0.8, "effects": [ { "type": "blur", "params": { "value": 4 } }, { "type": "hue", "params": { "value": 90 }, "enabled": true } ],
                      "transform": { "x": -12, "y": 3.5, "scale": 1.25, "rotation": 15, "opacity": 90, "blend": "screen", "anchor": "center" },
                      "fadeIn": 10, "fadeOut": 12, "keyframes": [ { "frame": 0, "value": 1 } ] },
                    { "id": "c2", "mediaId": "m1", "trackId": "t-video", "startFrame": 125, "endFrame": 200, "inPoint": 125, "outPoint": 200,
                      "speed": 0.5, "volume": 1, "effects": [] }
                  ] },
                { "id": "t-sub", "type": "subtitle", "name": "Titles", "muted": false, "locked": true, "height": 36,
                  "clips": [
                    { "id": "c3", "mediaId": "", "trackId": "t-sub", "startFrame": 25, "endFrame": 100, "inPoint": 0, "outPoint": 75, "speed": 1, "volume": 1, "effects": [],
                      "text": { "content": "Bonjour\nle monde", "fontSize": 72, "fontFamily": "sans-serif", "color": "#ffffff", "align": "center", "bold": true, "italic": false,
                                "x": 0, "y": -120.5, "strokeColor": "#000000", "strokeWidth": 5, "background": "rgba(0,0,0,0.4)", "shadow": { "blur": 4 } } }
                  ] },
                { "id": "t-audio", "type": "audio", "name": "Audio", "muted": true, "locked": false, "height": 48,
                  "clips": [ { "id": "c4", "mediaId": "m2", "trackId": "t-audio", "startFrame": 0, "endFrame": 200, "inPoint": 30, "outPoint": 230, "speed": 1, "volume": 0.5, "effects": [] } ] },
                { "id": "t-fx", "type": "fx", "name": "FX", "muted": false, "locked": false, "height": 48, "clips": [] }
            ],
            "markers": [ { "id": "k1", "frame": 50, "label": "Cut here", "color": "#ef4444", "note": "from review" } ],
            "futureThing": { "a": [1, 2, 3] }
        })
    }

    #[test]
    fn a_web_timeline_survives_a_round_trip_unchanged() {
        let original = web_timeline();
        let typed: Timeline = serde_json::from_value(original.clone()).expect("typed");
        assert_eq!(typed.clip_count(), 4);
        assert_eq!(typed.tracks[1].clips[0].text.as_ref().map(|t| t.content.as_str()), Some("Bonjour\nle monde"));
        let back = serde_json::to_value(&typed).expect("value");
        assert_eq!(back, original, "no field lost, numbers keep their form");
    }

    #[test]
    fn the_server_form_round_trips_too() {
        let original = web_timeline();
        let data: TimelineData = serde_json::from_value(original.clone()).expect("data");
        let typed = Timeline::from_data(&data).expect("typed");
        assert_eq!(serde_json::to_value(typed.to_data()).expect("value"), original);
    }

    #[test]
    fn a_kbmot_file_round_trips_and_keeps_unknown_keys() {
        let text = json!({ "version": 1, "timeline_data": web_timeline(), "thumbnail": "x.png" }).to_string();
        let file = MotionFile::parse(&text).expect("parse");
        assert_eq!(file.extra["thumbnail"], "x.png");
        let again = MotionFile::parse(&file.to_text().expect("text")).expect("again");
        assert_eq!(again, file);
        let v: Value = serde_json::from_str(&file.to_text().unwrap()).unwrap();
        assert_eq!(v["timeline_data"], web_timeline());
        assert!(v.get("composition").is_none(), "what was not there is not invented");
    }

    #[test]
    fn a_bare_timeline_is_accepted() {
        let file = MotionFile::parse(&web_timeline().to_string()).expect("bare");
        assert_eq!(file.timeline_data.clip_count(), 4);
        assert_eq!(file.version, 1);
    }

    #[test]
    fn bad_files_say_why() {
        assert!(MotionFile::parse("nope").unwrap_err().0.contains("not JSON"));
        assert!(MotionFile::parse("[1]").unwrap_err().0.contains("object"));
        assert!(MotionFile::parse(r#"{"timeline_data":{"tracks":[{"clips":3}]}}"#).is_err());
        // An empty object is an empty project.
        assert_eq!(MotionFile::parse("{}").expect("empty").timeline_data.clip_count(), 0);
    }

    #[test]
    fn a_session_saves_and_reopens_as_the_same_project() {
        let text = json!({ "version": 1, "timeline_data": web_timeline(), "thumbnail": "t.png" }).to_string();
        let mut editor = MotionFile::parse(&text).expect("parse").into_editor("sample.kbmot", 9);
        assert_eq!(editor.title, "sample.kbmot");
        assert_eq!(editor.composition.duration_frames, 750);
        assert_eq!(editor.media.len(), 2, "the bin lists the media the clips use");
        editor.select(Some("c2"));
        editor.set_playhead(150.0);
        assert!(editor.split_at_playhead());
        let saved = MotionFile::of_editor(&editor).to_text().expect("text");
        let reopened = MotionFile::parse(&saved).expect("reparse").into_editor("x", 1);
        assert_eq!(reopened.timeline, editor.timeline);
        assert_eq!(reopened.title, "sample.kbmot");
        assert_eq!(reopened.media.len(), 2);
        // The edit left the rest of the document alone.
        let v: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(v["thumbnail"], "t.png", "unknown top-level keys are written back");
        assert_eq!(v["timeline_data"]["futureThing"], web_timeline()["futureThing"]);
        assert_eq!(v["timeline_data"]["markers"], web_timeline()["markers"]);
        assert_eq!(v["timeline_data"]["tracks"][0]["colorLabel"], "blue");
        assert_eq!(v["timeline_data"]["tracks"][0]["clips"][0], web_timeline()["tracks"][0]["clips"][0]);
    }

    #[test]
    fn a_long_timeline_grows_the_composition() {
        let mut v = web_timeline();
        v["tracks"][0]["clips"][1]["endFrame"] = json!(2000);
        let file = MotionFile::parse(&json!({ "timeline_data": v }).to_string()).expect("parse");
        assert_eq!(file.into_editor("t", 1).composition.duration_frames, 2000);
    }

    #[test]
    fn the_server_body_is_what_the_web_sends() {
        let text = json!({ "timeline_data": web_timeline() }).to_string();
        let editor = MotionFile::parse(&text).expect("parse").into_editor("t", 1);
        let body = serde_json::to_value(server_timeline(&editor)).expect("body");
        assert_eq!(body, web_timeline());
    }
}
