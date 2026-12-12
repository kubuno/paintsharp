//! The animation as the server stores it.

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use crate::layer::{Easing, Extra, Key, Layer, Prop, Properties};

/// The composition settings (`AnimationComposition` of `web/src/api.ts`; the server's default is 720 x 480,
/// 24 fps, 120 frames, `#1a1a2e`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyframeComposition {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_frames: u32,
    #[serde(default)]
    pub background: String,
    #[serde(rename = "pixelRatio", default = "one")]
    pub pixel_ratio: f64,
}

fn one() -> f64 {
    1.0
}

impl Default for KeyframeComposition {
    fn default() -> Self {
        Self { width: 720, height: 480, fps: 24.0, duration_frames: 120, background: "#1a1a2e".into(), pixel_ratio: 1.0 }
    }
}

impl KeyframeComposition {
    /// The length of the animation in seconds.
    pub fn duration_seconds(&self) -> f64 {
        if self.fps > 0.0 {
            f64::from(self.duration_frames) / self.fps
        } else {
            0.0
        }
    }
}

/// One row of `GET /animations` (`animations[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyframeSummary {
    pub id: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub composition: KeyframeComposition,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    #[serde(default)]
    pub thumbnail_dirty: bool,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub created_at: String,
}

/// The animation data of the `.kbanm` file (`PUT /animations/:id/data` sends exactly this).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimData {
    /// The layers, topmost first (the web's `AnimLayer[]`).
    #[serde(default)]
    pub layers: Vec<Layer>,
    /// Skeleton data, kept opaque (not edited by the desktop yet).
    #[serde(default)]
    pub bones: Vec<Value>,
    /// Any other field of the file, preserved.
    #[serde(flatten)]
    pub extra: Extra,
}

/// `GET /animations/:id`: the row plus the file's animation data and assets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    #[serde(flatten)]
    pub summary: KeyframeSummary,
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub is_trashed: bool,
    #[serde(default)]
    pub anim_data: AnimData,
    #[serde(default)]
    pub assets: Vec<Value>,
    /// Any other field of the server's answer, preserved.
    #[serde(flatten)]
    pub extra: Extra,
}

/// `POST /animations`: the composition is optional (the server fills the defaults and a demo layer).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewKeyframe {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composition: Option<KeyframeComposition>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_row_reads_the_composition_with_its_camel_case_key() {
        let s: KeyframeSummary = serde_json::from_value(json!({
            "id": "a1", "owner_id": "u", "title": "Logo spin",
            "composition": { "width": 720, "height": 480, "fps": 24, "duration_frames": 120, "background": "#1a1a2e", "pixelRatio": 2 },
            "thumbnail_path": null, "thumbnail_dirty": true, "updated_at": "x", "created_at": "y"
        }))
        .expect("row");
        assert_eq!(s.composition.pixel_ratio, 2.0);
        assert_eq!(s.composition.duration_seconds(), 5.0);
        let back = serde_json::to_value(&s.composition).expect("v");
        assert_eq!(back["pixelRatio"], json!(2.0));
        assert!(back.get("pixel_ratio").is_none());
    }

    #[test]
    fn an_animation_reads_its_layers_and_assets() {
        let a: Keyframe = serde_json::from_value(json!({
            "id": "a", "title": "T", "anim_data": { "layers": [ { "id": "l", "props": { "x": { "staticValue": 1, "keyframes": [] } } } ], "bones": [] },
            "assets": [ { "id": "img" } ]
        }))
        .expect("anim");
        assert_eq!((a.anim_data.layers.len(), a.assets.len()), (1, 1));
        assert_eq!(a.summary.composition, KeyframeComposition::default());
    }

    #[test]
    fn the_default_composition_is_the_servers() {
        let v = serde_json::to_value(NewKeyframe { title: Some("A".into()), composition: Some(KeyframeComposition::default()) }).expect("v");
        assert_eq!(v["composition"]["duration_frames"], 120);
        assert_eq!(serde_json::to_value(AnimData::default()).expect("v"), json!({ "layers": [], "bones": [] }));
    }
}
