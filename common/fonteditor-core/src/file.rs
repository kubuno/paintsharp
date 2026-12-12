//! The `.kbfnt` file: what the server stores in Drive for a font project and what the desktop opens and saves
//! from a local path. It is `{"version": 1, "font": <FontData>}` (`server/src/services/content_files.rs`,
//! `font_content_from`); a bare font definition is also accepted when reading. Unknown fields - of the envelope
//! and of every glyph, point and kerning pair - are carried through a read and a write.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::model::FontData;

/// The envelope version the web writes.
pub const VERSION: u32 = 1;

fn version() -> u32 {
    VERSION
}

/// The content of a `.kbfnt` file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KbfntFile {
    #[serde(default = "version")]
    pub version: u32,
    pub font: FontData,
    /// Unknown envelope fields, preserved.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl KbfntFile {
    /// A file holding `font`.
    pub fn new(font: FontData) -> Self {
        Self { version: VERSION, font, extra: Map::new() }
    }

    /// Reads the text of a `.kbfnt` file (the envelope, or a bare font definition).
    pub fn parse(text: &str) -> Result<Self, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("not a JSON document: {e}"))?;
        if v.get("font").is_some_and(Value::is_object) {
            serde_json::from_value(v).map_err(|e| format!("not a font file: {e}"))
        } else if v.get("glyphs").is_some() || v.get("familyName").is_some() {
            serde_json::from_value::<FontData>(v).map(Self::new).map_err(|e| format!("not a font definition: {e}"))
        } else {
            Err("neither a .kbfnt envelope nor a font definition".to_string())
        }
    }

    /// The text to write (pretty-printed JSON).
    pub fn to_text(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("the font cannot be written: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn realistic() -> Value {
        json!({
            "version": 1,
            "savedBy": "web 0.1.10",
            "font": {
                "familyName": "Kubuno Sans", "styleName": "Bold", "unitsPerEm": 1000, "ascender": 800, "descender": -200,
                "capHeight": 700, "xHeight": 500, "license": "OFL",
                "glyphs": {
                    "65": { "unicode": 65, "advance": 640, "name": "A", "contours": [
                        [ { "x": 0, "y": 0, "tag": "base" }, { "x": 320, "y": 700, "hIn": [280, 700], "hOut": [360, 700] }, { "x": 640, "y": 0 } ],
                        [ { "x": 200, "y": 100 }, { "x": 320, "y": 400 }, { "x": 440, "y": 100 } ]
                    ] },
                    "32": { "unicode": 32, "advance": 300, "contours": [] }
                },
                "kerning": [ { "left": 65, "right": 86, "value": -40, "source": "manual" } ],
                "guides": [ { "y": 350 } ]
            }
        })
    }

    #[test]
    fn a_file_round_trips_losslessly_with_its_unknown_fields() {
        let original = realistic();
        let file = KbfntFile::parse(&original.to_string()).expect("parse");
        assert_eq!(file.font.glyph(65).map(|g| g.contours.len()), Some(2));
        assert_eq!(file.extra["savedBy"], "web 0.1.10");
        assert_eq!(file.font.extra["guides"], json!([{ "y": 350 }]));
        let back: Value = serde_json::from_str(&file.to_text().expect("text")).expect("json");
        // Numbers compare by value: 1000 and 1000.0 are the same number to the web.
        assert_eq!(back, original);
    }

    #[test]
    fn a_bare_font_definition_is_read_and_written_as_an_envelope() {
        let bare = realistic()["font"].clone();
        let file = KbfntFile::parse(&bare.to_string()).expect("bare");
        assert_eq!(file.version, VERSION);
        let text = file.to_text().expect("text");
        let v: Value = serde_json::from_str(&text).expect("json");
        assert_eq!(v["font"]["familyName"], "Kubuno Sans");
        assert_eq!(v["version"], 1);
    }

    #[test]
    fn what_is_not_a_font_is_refused_with_a_message() {
        assert!(KbfntFile::parse("not json").is_err());
        assert!(KbfntFile::parse("{\"hello\": 1}").is_err());
        assert!(KbfntFile::parse("[]").is_err());
    }

    #[test]
    fn a_new_font_matches_the_servers_empty_definition() {
        let empty = KbfntFile::new(FontData::empty("Untitled"));
        let v: Value = serde_json::from_str(&empty.to_text().expect("text")).expect("json");
        assert_eq!(
            v,
            json!({ "version": 1, "font": { "familyName": "Untitled", "styleName": "Regular", "unitsPerEm": 1000, "ascender": 800, "descender": -200, "capHeight": 700, "xHeight": 500, "glyphs": {}, "kerning": [] } })
        );
    }
}
