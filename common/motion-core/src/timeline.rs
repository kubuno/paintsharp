//! The typed timeline of a video project: tracks, clips and markers, as the web editor stores them
//! (`VideoTrack`, `VideoClip`, `TimelineMarker` of `web/src/api.ts`).
//!
//! Every struct carries the JSON fields it does not know in `extra`, so a project edited here keeps whatever a
//! newer web editor added, and the other way round. Frames are `f64` (written back as integers when whole, see
//! [`crate::num`]) because the web does not promise integers.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::model::TimelineData;
use crate::num;

fn one() -> f64 {
    1.0
}
fn hundred() -> f64 {
    100.0
}
fn track_height() -> f64 {
    48.0
}
fn video() -> String {
    "video".to_string()
}
fn source_over() -> String {
    "source-over".to_string()
}

/// The kind of a track (`TrackType`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Video,
    Audio,
    Subtitle,
    Fx,
    /// A kind a later version adds.
    Other,
}

impl TrackKind {
    pub fn parse(s: &str) -> TrackKind {
        match s {
            "video" => TrackKind::Video,
            "audio" => TrackKind::Audio,
            "subtitle" => TrackKind::Subtitle,
            "fx" => TrackKind::Fx,
            _ => TrackKind::Other,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TrackKind::Video => "video",
            TrackKind::Audio => "audio",
            TrackKind::Subtitle => "subtitle",
            TrackKind::Fx => "fx",
            TrackKind::Other => "other",
        }
    }

    /// Whether a clip of a track of kind `self` may be dropped on a track of kind `to`: the same kind, and video
    /// and subtitle (both are drawn) are interchangeable.
    pub fn accepts_from(self, from: TrackKind) -> bool {
        self == from || matches!((self, from), (TrackKind::Video, TrackKind::Subtitle) | (TrackKind::Subtitle, TrackKind::Video))
    }
}

/// An effect applied to a clip (`ClipEffect`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub params: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// A clip's transform (`ClipTransform`); `opacity` is 0..=100.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default, with = "num")]
    pub x: f64,
    #[serde(default, with = "num")]
    pub y: f64,
    #[serde(default = "one", with = "num")]
    pub scale: f64,
    #[serde(default, with = "num")]
    pub rotation: f64,
    #[serde(default = "hundred", with = "num")]
    pub opacity: f64,
    #[serde(default = "source_over")]
    pub blend: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Transform {
    fn default() -> Self {
        Transform { x: 0.0, y: 0.0, scale: 1.0, rotation: 0.0, opacity: 100.0, blend: source_over(), extra: Map::new() }
    }
}

impl Transform {
    /// Whether this is the identity transform (what « reset » restores).
    pub fn is_identity(&self) -> bool {
        self.x == 0.0 && self.y == 0.0 && self.scale == 1.0 && self.rotation == 0.0 && self.opacity == 100.0 && self.blend == "source-over"
    }
}

/// The text of a title clip (`ClipText`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClipText {
    #[serde(default)]
    pub content: String,
    #[serde(rename = "fontSize", default = "default_font_size", with = "num")]
    pub font_size: f64,
    #[serde(rename = "fontFamily", default)]
    pub font_family: String,
    #[serde(default)]
    pub color: String,
    /// `left | center | right`.
    #[serde(default)]
    pub align: String,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    /// Offset from the composition centre, in composition pixels.
    #[serde(default, with = "num")]
    pub x: f64,
    #[serde(default, with = "num")]
    pub y: f64,
    #[serde(rename = "strokeColor", default, skip_serializing_if = "Option::is_none")]
    pub stroke_color: Option<String>,
    /// 0 = no outline.
    #[serde(rename = "strokeWidth", default, skip_serializing_if = "Option::is_none", with = "num::opt")]
    pub stroke_width: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn default_font_size() -> f64 {
    48.0
}

impl ClipText {
    /// What the web's « add text » creates: 72 px, white, bold, centred, with a 5 px black outline.
    pub fn titled(content: &str) -> ClipText {
        ClipText {
            content: content.to_string(),
            font_size: 72.0,
            font_family: "sans-serif".to_string(),
            color: "#ffffff".to_string(),
            align: "center".to_string(),
            bold: true,
            italic: false,
            x: 0.0,
            y: 0.0,
            stroke_color: Some("#000000".to_string()),
            stroke_width: Some(5.0),
            background: None,
            extra: Map::new(),
        }
    }
}

/// A clip on a track (`VideoClip`): a piece of a media (`media_id`) or, when `text` is set, a title overlay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub id: String,
    #[serde(rename = "mediaId", default)]
    pub media_id: String,
    #[serde(rename = "trackId", default)]
    pub track_id: String,
    /// First frame of the clip on the timeline.
    #[serde(rename = "startFrame", default, with = "num")]
    pub start_frame: f64,
    /// One past the last frame on the timeline.
    #[serde(rename = "endFrame", default, with = "num")]
    pub end_frame: f64,
    /// Offset within the source media, in frames.
    #[serde(rename = "inPoint", default, with = "num")]
    pub in_point: f64,
    #[serde(rename = "outPoint", default, with = "num")]
    pub out_point: f64,
    #[serde(default = "one", with = "num")]
    pub speed: f64,
    #[serde(default = "one", with = "num")]
    pub volume: f64,
    #[serde(default)]
    pub effects: Vec<Effect>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<Transform>,
    /// Fade durations in frames (opacity ramps at the clip edges).
    #[serde(rename = "fadeIn", default, skip_serializing_if = "Option::is_none", with = "num::opt")]
    pub fade_in: Option<f64>,
    #[serde(rename = "fadeOut", default, skip_serializing_if = "Option::is_none", with = "num::opt")]
    pub fade_out: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<ClipText>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Clip {
    /// A media clip of `len` frames at `start`.
    pub fn media(id: &str, media_id: &str, track_id: &str, start: f64, len: f64) -> Clip {
        Clip {
            id: id.to_string(),
            media_id: media_id.to_string(),
            track_id: track_id.to_string(),
            start_frame: start,
            end_frame: start + len,
            in_point: 0.0,
            out_point: len,
            speed: 1.0,
            volume: 1.0,
            effects: Vec::new(),
            transform: None,
            fade_in: None,
            fade_out: None,
            text: None,
            extra: Map::new(),
        }
    }

    /// Length on the timeline, in frames.
    pub fn len(&self) -> f64 {
        self.end_frame - self.start_frame
    }

    /// Whether the clip is empty.
    pub fn is_empty(&self) -> bool {
        self.len() <= 0.0
    }

    /// Whether the clip is on screen at `frame` (`start <= frame < end`).
    pub fn covers(&self, frame: f64) -> bool {
        frame >= self.start_frame && frame < self.end_frame
    }
}

/// A track (`VideoTrack`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub id: String,
    #[serde(rename = "type", default = "video")]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "track_height", with = "num")]
    pub height: f64,
    #[serde(default)]
    pub clips: Vec<Clip>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Track {
    pub fn new(id: &str, kind: TrackKind, name: &str) -> Track {
        Track {
            id: id.to_string(),
            kind: kind.as_str().to_string(),
            name: name.to_string(),
            muted: false,
            locked: false,
            height: 48.0,
            clips: Vec::new(),
            extra: Map::new(),
        }
    }

    pub fn track_kind(&self) -> TrackKind {
        TrackKind::parse(&self.kind)
    }
}

/// A marker on the ruler (`TimelineMarker`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Marker {
    #[serde(default)]
    pub id: String,
    #[serde(default, with = "num")]
    pub frame: f64,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub color: String,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// The timeline of a video project (`TimelineData`), typed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub markers: Vec<Marker>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Timeline {
    /// Reads the timeline the server returns (the opaque [`TimelineData`]).
    pub fn from_data(data: &TimelineData) -> Result<Timeline, serde_json::Error> {
        let mut object = data.extra.clone();
        object.insert("tracks".to_string(), Value::Array(data.tracks.clone()));
        object.insert("markers".to_string(), Value::Array(data.markers.clone()));
        serde_json::from_value(Value::Object(object))
    }

    /// The opaque form the server stores (`PUT /video-projects/:id/timeline` sends exactly this).
    pub fn to_data(&self) -> TimelineData {
        let tracks = self.tracks.iter().filter_map(|t| serde_json::to_value(t).ok()).collect();
        let markers = self.markers.iter().filter_map(|m| serde_json::to_value(m).ok()).collect();
        TimelineData { tracks, markers, extra: self.extra.clone() }
    }

    /// The clip `id` with its track index and clip index.
    pub fn locate(&self, id: &str) -> Option<(usize, usize)> {
        self.tracks.iter().enumerate().find_map(|(ti, t)| t.clips.iter().position(|c| c.id == id).map(|ci| (ti, ci)))
    }

    pub fn clip(&self, id: &str) -> Option<&Clip> {
        self.locate(id).map(|(t, c)| &self.tracks[t].clips[c])
    }

    pub fn clip_mut(&mut self, id: &str) -> Option<&mut Clip> {
        let (t, c) = self.locate(id)?;
        Some(&mut self.tracks[t].clips[c])
    }

    /// The track holding clip `id`.
    pub fn track_of(&self, id: &str) -> Option<&Track> {
        self.locate(id).map(|(t, _)| &self.tracks[t])
    }

    /// Every clip over every track.
    pub fn clips(&self) -> impl Iterator<Item = &Clip> {
        self.tracks.iter().flat_map(|t| t.clips.iter())
    }

    pub fn clip_count(&self) -> usize {
        self.clips().count()
    }

    /// The frame where the last clip ends (0 for an empty timeline).
    pub fn end_frame(&self) -> f64 {
        self.clips().map(|c| c.end_frame).fold(0.0, f64::max)
    }

    /// Every media id the clips refer to, without repeats, in order of appearance.
    pub fn media_ids(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for c in self.clips() {
            if c.text.is_none() && !c.media_id.is_empty() && !out.contains(&c.media_id) {
                out.push(c.media_id.clone());
            }
        }
        out
    }
}
