//! The media of a video project (`VideoMedia`): what the media bin lists.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// What a media is, from its MIME type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Audio,
    Image,
    Other,
}

/// One media of the project, as the server lists it (`GET /video-projects/:id/media`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaItem {
    pub id: String,
    #[serde(default)]
    pub original_name: String,
    #[serde(default)]
    pub mime_type: String,
    #[serde(default)]
    pub size_bytes: u64,
    /// What the probe found (`duration` in seconds, size, codecs...): opaque.
    #[serde(default)]
    pub probe_data: Value,
    #[serde(default)]
    pub status: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl MediaItem {
    /// A media only known by its id (a clip refers to it but the bin does not list it).
    pub fn placeholder(id: &str, kind: MediaKind) -> MediaItem {
        let mime = match kind {
            MediaKind::Audio => "audio/*",
            MediaKind::Image => "image/*",
            _ => "video/*",
        };
        MediaItem {
            id: id.to_string(),
            original_name: id.chars().take(8).collect(),
            mime_type: mime.to_string(),
            size_bytes: 0,
            probe_data: Value::Null,
            status: String::new(),
            extra: Map::new(),
        }
    }

    pub fn kind(&self) -> MediaKind {
        let m = self.mime_type.as_str();
        if m.starts_with("video/") {
            MediaKind::Video
        } else if m.starts_with("audio/") {
            MediaKind::Audio
        } else if m.starts_with("image/") {
            MediaKind::Image
        } else {
            MediaKind::Other
        }
    }

    /// The duration in seconds from the probe data, if it has one: `duration`, ffprobe's `format.duration`
    /// (a string) or the longest stream's.
    pub fn duration_seconds(&self) -> Option<f64> {
        fn num(v: &Value) -> Option<f64> {
            v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).filter(|d| d.is_finite() && *d > 0.0)
        }
        let p = &self.probe_data;
        p.get("duration")
            .and_then(num)
            .or_else(|| p.get("format").and_then(|f| f.get("duration")).and_then(num))
            .or_else(|| p.get("streams").and_then(Value::as_array).and_then(|s| s.iter().filter_map(|st| st.get("duration").and_then(num)).fold(None, |a: Option<f64>, d| Some(a.map_or(d, |a| a.max(d))))))
    }
}

/// Reads the list of the server's answer (`{ "media": [...] }`), skipping rows that do not parse.
pub fn media_from_answer(answer: &Value) -> Vec<MediaItem> {
    answer.get("media").and_then(Value::as_array).map(|rows| rows.iter().filter_map(|r| serde_json::from_value(r.clone()).ok()).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_duration_is_found_where_the_probe_put_it() {
        let item = |probe: Value| MediaItem { probe_data: probe, ..MediaItem::placeholder("m", MediaKind::Video) };
        assert_eq!(item(json!({ "duration": 12.5 })).duration_seconds(), Some(12.5));
        assert_eq!(item(json!({ "format": { "duration": "3.25" } })).duration_seconds(), Some(3.25));
        assert_eq!(item(json!({ "streams": [ { "duration": "2" }, { "duration": "7.5" } ] })).duration_seconds(), Some(7.5));
        assert_eq!(item(json!({})).duration_seconds(), None);
        assert_eq!(item(Value::Null).duration_seconds(), None);
    }

    #[test]
    fn the_kind_comes_from_the_mime_type() {
        let mut m = MediaItem::placeholder("m", MediaKind::Video);
        assert_eq!(m.kind(), MediaKind::Video);
        m.mime_type = "audio/mpeg".into();
        assert_eq!(m.kind(), MediaKind::Audio);
        m.mime_type = "image/png".into();
        assert_eq!(m.kind(), MediaKind::Image);
        m.mime_type = "application/pdf".into();
        assert_eq!(m.kind(), MediaKind::Other);
    }

    #[test]
    fn the_answer_skips_odd_rows() {
        let answer = json!({ "media": [ { "id": "a", "original_name": "a.mp4", "mime_type": "video/mp4", "size_bytes": 10, "extra_field": 1 }, 5, { "no": "id" } ] });
        let list = media_from_answer(&answer);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].extra["extra_field"], 1);
        assert!(media_from_answer(&json!({})).is_empty());
    }
}
