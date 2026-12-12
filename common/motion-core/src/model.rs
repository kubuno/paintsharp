//! The video project as the server stores it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The composition settings (`VideoComposition` of `web/src/api.ts`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionComposition {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_frames: u32,
    #[serde(default)]
    pub sample_rate: u32,
    #[serde(default)]
    pub channels: u32,
    #[serde(default)]
    pub color_space: String,
}

impl MotionComposition {
    /// The length of the project in seconds.
    pub fn duration_seconds(&self) -> f64 {
        if self.fps > 0.0 {
            f64::from(self.duration_frames) / self.fps
        } else {
            0.0
        }
    }
}

/// One row of `GET /video-projects` (`projects[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionSummary {
    pub id: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub title: String,
    pub composition: MotionComposition,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    #[serde(default)]
    pub thumbnail_dirty: bool,
    #[serde(default)]
    pub is_trashed: bool,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub created_at: String,
}

/// The timeline of the `.kbmot` file (`PUT /video-projects/:id/timeline` sends exactly this).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TimelineData {
    /// `video | audio | subtitle | fx` tracks with their clips, kept opaque.
    #[serde(default)]
    pub tracks: Vec<Value>,
    #[serde(default)]
    pub markers: Vec<Value>,
    /// Any other field of the timeline object, kept so a save sends back what the server stored.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

impl TimelineData {
    /// The number of clips over every track.
    pub fn clip_count(&self) -> usize {
        self.tracks.iter().filter_map(|t| t.get("clips").and_then(Value::as_array)).map(Vec::len).sum()
    }
}

/// `GET /video-projects/:id`: the row, the timeline and the render settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MotionProject {
    #[serde(flatten)]
    pub summary: MotionSummary,
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub last_edited_by: Option<String>,
    #[serde(default)]
    pub timeline_data: TimelineData,
    /// Output format, bitrate, codec… (kept opaque).
    #[serde(default)]
    pub render_settings: Value,
}

/// `POST /video-projects`: the composition is optional (the server fills 1920 x 1080 defaults).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewMotionProject {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composition: Option<MotionComposition>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row() -> Value {
        json!({
            "id": "m1", "owner_id": "u", "title": "Trailer",
            "composition": { "width": 1920, "height": 1080, "fps": 30, "duration_frames": 300, "sample_rate": 48000, "channels": 2, "color_space": "srgb" },
            "thumbnail_path": null, "thumbnail_dirty": false, "is_trashed": false, "updated_at": "x", "created_at": "y"
        })
    }

    #[test]
    fn a_row_reads_the_composition() {
        let s: MotionSummary = serde_json::from_value(row()).expect("row");
        assert_eq!((s.composition.width, s.composition.sample_rate), (1920, 48000));
        assert_eq!(s.composition.duration_seconds(), 10.0);
    }

    #[test]
    fn a_project_counts_the_clips_of_its_tracks() {
        let mut v = row();
        v["timeline_data"] = json!({ "tracks": [ { "type": "video", "clips": [ {}, {} ] }, { "type": "audio", "clips": [ {} ] }, { "type": "fx" } ], "markers": [] });
        v["render_settings"] = json!({ "format": "mp4" });
        let p: MotionProject = serde_json::from_value(v).expect("project");
        assert_eq!(p.timeline_data.clip_count(), 3);
        assert_eq!(p.render_settings["format"], "mp4");
    }

    #[test]
    fn the_empty_timeline_is_the_servers() {
        assert_eq!(serde_json::to_value(TimelineData::default()).expect("v"), json!({ "tracks": [], "markers": [] }));
        assert_eq!(serde_json::to_value(NewMotionProject::default()).expect("v"), json!({}));
    }
}
