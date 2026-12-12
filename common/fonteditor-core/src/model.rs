//! The font project as the server stores it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Writes a whole number as an integer (`800`, not `800.0`), like the web editor: a font saved by the desktop
/// reads back the same text in a diff, and every JSON consumer sees the same number.
mod num {
    use serde::ser::{SerializeSeq, Serializer};
    use serde::Serialize;

    struct Num(f64);

    impl Serialize for Num {
        fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            if self.0.fract() == 0.0 && self.0.abs() < 9.0e15 {
                s.serialize_i64(self.0 as i64)
            } else {
                s.serialize_f64(self.0)
            }
        }
    }

    pub fn one<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
        Num(*v).serialize(s)
    }

    pub fn pair<S: Serializer>(v: &Option<[f64; 2]>, s: S) -> Result<S::Ok, S::Error> {
        match v {
            Some(p) => {
                let mut seq = s.serialize_seq(Some(2))?;
                seq.serialize_element(&Num(p[0]))?;
                seq.serialize_element(&Num(p[1]))?;
                seq.end()
            }
            None => s.serialize_none(),
        }
    }
}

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
    #[serde(serialize_with = "num::one")]
    pub x: f64,
    #[serde(serialize_with = "num::one")]
    pub y: f64,
    #[serde(rename = "hIn", default, skip_serializing_if = "Option::is_none", serialize_with = "num::pair")]
    pub h_in: Option<[f64; 2]>,
    #[serde(rename = "hOut", default, skip_serializing_if = "Option::is_none", serialize_with = "num::pair")]
    pub h_out: Option<[f64; 2]>,
    /// Fields this model does not know (a newer client wrote them): carried through a read and a write.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl FontPoint {
    /// A corner point (no handles).
    pub fn corner(x: f64, y: f64) -> Self {
        Self { x, y, h_in: None, h_out: None, extra: Map::new() }
    }

    /// Whether the point carries at least one Bezier handle (it is drawn round, the segments around it curve).
    pub fn has_handles(&self) -> bool {
        self.h_in.is_some() || self.h_out.is_some()
    }
}

/// A glyph: its code point, its advance width and its closed contours (the last point joins the first).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontGlyph {
    pub unicode: u32,
    #[serde(default, serialize_with = "num::one")]
    pub advance: f64,
    #[serde(default)]
    pub contours: Vec<Vec<FontPoint>>,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl FontGlyph {
    /// An empty glyph of code point `unicode`.
    pub fn new(unicode: u32, advance: f64) -> Self {
        Self { unicode, advance, contours: Vec::new(), extra: Map::new() }
    }
}

/// A kerning pair, by code points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontKernPair {
    pub left: u32,
    pub right: u32,
    #[serde(serialize_with = "num::one")]
    pub value: f64,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl FontKernPair {
    pub fn new(left: u32, right: u32, value: f64) -> Self {
        Self { left, right, value, extra: Map::new() }
    }
}

/// The whole font definition (`FontData` of `web/src/api.ts`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FontData {
    #[serde(rename = "familyName", default)]
    pub family_name: String,
    #[serde(rename = "styleName", default)]
    pub style_name: String,
    #[serde(rename = "unitsPerEm", default = "units_per_em", serialize_with = "num::one")]
    pub units_per_em: f64,
    #[serde(default, serialize_with = "num::one")]
    pub ascender: f64,
    /// Negative: below the baseline.
    #[serde(default, serialize_with = "num::one")]
    pub descender: f64,
    #[serde(rename = "capHeight", default, serialize_with = "num::one")]
    pub cap_height: f64,
    #[serde(rename = "xHeight", default, serialize_with = "num::one")]
    pub x_height: f64,
    /// Keyed by the decimal code point (`"65"` for A).
    #[serde(default)]
    pub glyphs: BTreeMap<String, FontGlyph>,
    #[serde(default)]
    pub kerning: Vec<FontKernPair>,
    /// Unknown fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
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
            extra: Map::new(),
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
        d.glyphs.insert("32".into(), FontGlyph::new(32, 600.0));
        let v = serde_json::to_value(&d).expect("v");
        assert_eq!(v["familyName"], "Mono");
        assert_eq!(v["xHeight"], json!(500), "a whole number is written as an integer, like the web");
        assert!(v.get("family_name").is_none());
        assert_eq!(serde_json::from_value::<FontData>(v).expect("back"), d);
    }

    #[test]
    fn a_save_reports_the_glyph_count() {
        let mut d = FontData::empty("A");
        d.glyphs.insert("65".into(), FontGlyph::new(65, 1.0));
        let v = serde_json::to_value(FontDataSave::of(d)).expect("v");
        assert_eq!(v["glyph_count"], 1);
        assert_eq!(serde_json::to_value(NewFontProject::default()).expect("v"), json!({}));
    }
}
