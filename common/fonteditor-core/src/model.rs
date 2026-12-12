//! The font project as the server stores it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One row of `GET /fonts` (`projects[]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontProjectSummary {
    pub id: String,
    #[serde(default)]
    pub owner_id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub thumbnail_path: Option<String>,
    #[serde(default)]
    pub glyph_count: u32,
    #[serde(default)]
    pub is_starred: bool,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub created_at: String,
}

/// One on-curve point of a glyph contour, in font units, y up. The optional cubic handles are absolute
/// coordinates (the Apex path model).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontPoint {
    pub x: f64,
    pub y: f64,
    #[serde(rename = "hIn", default, skip_serializing_if = "Option::is_none")]
    pub h_in: Option<[f64; 2]>,
    #[serde(rename = "hOut", default, skip_serializing_if = "Option::is_none")]
    pub h_out: Option<[f64; 2]>,
}

/// A glyph: its code point, its advance width and its closed contours (the last point joins the first).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontGlyph {
    pub unicode: u32,
    #[serde(default)]
    pub advance: f64,
    #[serde(default)]
    pub contours: Vec<Vec<FontPoint>>,
}

/// A kerning pair, by code points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontKernPair {
    pub left: u32,
    pub right: u32,
    pub value: f64,
}

/// The whole font definition (`FontData` of `web/src/api.ts`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontData {
    #[serde(rename = "familyName", default)]
    pub family_name: String,
    #[serde(rename = "styleName", default)]
    pub style_name: String,
    #[serde(rename = "unitsPerEm", default = "units_per_em")]
    pub units_per_em: f64,
    #[serde(default)]
    pub ascender: f64,
    /// Negative: below the baseline.
    #[serde(default)]
    pub descender: f64,
    #[serde(rename = "capHeight", default)]
    pub cap_height: f64,
    #[serde(rename = "xHeight", default)]
    pub x_height: f64,
    /// Keyed by the decimal code point (`"65"` for A).
    #[serde(default)]
    pub glyphs: BTreeMap<String, FontGlyph>,
    #[serde(default)]
    pub kerning: Vec<FontKernPair>,
}

fn units_per_em() -> f64 {
    1000.0
}

impl FontData {
    /// A font with no glyph and the usual 1000-unit metrics.
    pub fn empty(family_name: impl Into<String>) -> Self {
        Self {
            family_name: family_name.into(),
            style_name: "Regular".into(),
            units_per_em: 1000.0,
            ascender: 800.0,
            descender: -200.0,
            cap_height: 700.0,
            x_height: 500.0,
            glyphs: BTreeMap::new(),
            kerning: Vec::new(),
        }
    }

    /// The number of glyphs, what the list shows and what a save reports (`glyph_count`).
    pub fn glyph_count(&self) -> u32 {
        u32::try_from(self.glyphs.len()).unwrap_or(u32::MAX)
    }

    /// The glyph of code point `unicode`.
    pub fn glyph(&self, unicode: u32) -> Option<&FontGlyph> {
        self.glyphs.get(&unicode.to_string())
    }
}

/// `GET /fonts/:id`: the row plus the `.kbfnt` file's font definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontProject {
    #[serde(flatten)]
    pub summary: FontProjectSummary,
    #[serde(default)]
    pub file_id: Option<String>,
    #[serde(default)]
    pub is_trashed: bool,
    pub data: FontData,
}

/// `POST /fonts`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewFontProject {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// `PUT /fonts/:id/data`: the whole definition plus the glyph count the list shows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontDataSave {
    pub data: FontData,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glyph_count: Option<u32>,
}

impl FontDataSave {
    /// A save of `data` that reports its glyph count.
    pub fn of(data: FontData) -> Self {
        let glyph_count = Some(data.glyph_count());
        Self { data, glyph_count }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_project_reads_the_font_with_its_camel_case_metrics() {
        let p: FontProject = serde_json::from_value(json!({
            "id": "f", "owner_id": "u", "title": "Sans", "glyph_count": 1, "is_starred": false, "updated_at": "x", "created_at": "y",
            "data": {
                "familyName": "Sans", "styleName": "Regular", "unitsPerEm": 1000, "ascender": 800, "descender": -200,
                "capHeight": 700, "xHeight": 500,
                "glyphs": { "65": { "unicode": 65, "advance": 640, "contours": [ [ { "x": 0, "y": 0 }, { "x": 320, "y": 700, "hOut": [350, 700] } ] ] } },
                "kerning": [ { "left": 65, "right": 86, "value": -40 } ]
            }
        }))
        .expect("project");
        assert_eq!(p.data.units_per_em, 1000.0);
        assert_eq!(p.data.glyph(65).map(|g| g.advance), Some(640.0));
        assert_eq!(p.data.glyph(65).and_then(|g| g.contours[0][1].h_out), Some([350.0, 700.0]));
        assert_eq!(p.data.glyph_count(), 1);
    }

    #[test]
    fn the_definition_round_trips_under_the_web_keys() {
        let mut d = FontData::empty("Mono");
        d.glyphs.insert("32".into(), FontGlyph { unicode: 32, advance: 600.0, contours: vec![] });
        let v = serde_json::to_value(&d).expect("v");
        assert_eq!(v["familyName"], "Mono");
        assert_eq!(v["xHeight"], json!(500.0));
        assert!(v.get("family_name").is_none());
        assert_eq!(serde_json::from_value::<FontData>(v).expect("back"), d);
    }

    #[test]
    fn a_save_reports_the_glyph_count() {
        let mut d = FontData::empty("A");
        d.glyphs.insert("65".into(), FontGlyph { unicode: 65, advance: 1.0, contours: vec![] });
        let v = serde_json::to_value(FontDataSave::of(d)).expect("v");
        assert_eq!(v["glyph_count"], 1);
        assert_eq!(serde_json::to_value(NewFontProject::default()).expect("v"), json!({}));
    }
}
