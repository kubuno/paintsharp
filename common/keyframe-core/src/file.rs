//! The animation as a file: what the desktop reads and writes locally (`--file`), in the same shape as the
//! server's `GET /animations/:id` answer (the row, its composition, `anim_data` and `assets`), so a file saved
//! here opens in the web editor's import and vice versa, with every unknown field preserved.

use serde_json::{json, Value};

use crate::layer::{Easing, Extra, Key, Layer, Prop, Properties};
use crate::model::{AnimData, Keyframe, KeyframeComposition, KeyframeSummary};

/// Reads a document from its JSON text. A bare `anim_data` file (`{ "layers": [...] }`, what
/// `PUT /animations/:id/data` sends) is accepted too and gets the default composition.
pub fn parse(text: &str) -> Result<Keyframe, String> {
    let mut v: Value = serde_json::from_str(text).map_err(|e| format!("invalid JSON: {e}"))?;
    let obj = v.as_object_mut().ok_or("the file is not a JSON object")?;
    if !obj.contains_key("anim_data") && obj.contains_key("layers") {
        let anim = Value::Object(std::mem::take(obj));
        obj.insert("anim_data".into(), anim);
    }
    obj.entry("id").or_insert_with(|| json!("local"));
    serde_json::from_value(v).map_err(|e| format!("not an animation: {e}"))
}

/// The document as pretty JSON text.
pub fn to_text(doc: &Keyframe) -> Result<String, String> {
    serde_json::to_string_pretty(doc).map_err(|e| e.to_string())
}

/// A new animation with the server's defaults and its demo content (a background and an animated rectangle).
pub fn new_document(title: &str, seed: u64) -> Keyframe {
    let comp = KeyframeComposition::default();
    let (w, h, dur) = (f64::from(comp.width), f64::from(comp.height), f64::from(comp.duration_frames));
    let id = |n: &str| format!("{n}-{seed:x}");
    let mut bg = layer("solid", &id("bg"), "Background", json!({ "type": "solid", "width": w, "height": h }), dur);
    bg.properties.fill_color = Some(Prop::constant(comp.background.clone()));
    let mut rect = layer("shape", &id("rect"), "Rectangle", json!({ "type": "shape", "shape": "rect", "width": 120, "height": 80, "cornerRadius": 8 }), dur);
    rect.properties.position_x = Prop::constant(w / 2.0 - 60.0);
    rect.properties.position_y = Prop::constant(h / 2.0 - 40.0);
    let mut x = Prop::constant(w / 2.0 - 60.0);
    for (i, (f, v, e)) in [(0.0, 80.0, Easing::ease_in_out()), (dur / 2.0, w - 200.0, Easing::ease_in_out()), (dur, 80.0, Easing::Linear)].into_iter().enumerate() {
        let mut k = Key::new(id(&format!("k{i}")), f, v);
        k.easing = e;
        x.keyframes.push(k);
    }
    rect.properties.position_x = x;
    rect.properties.fill_color = Some(Prop::constant("#e8824a".to_string()));
    rect.properties.stroke_color = Some(Prop::constant("transparent".to_string()));
    rect.properties.stroke_width = Some(Prop::constant(0.0));
    Keyframe {
        summary: KeyframeSummary {
            id: "local".into(),
            owner_id: String::new(),
            title: title.to_string(),
            composition: comp,
            thumbnail_path: None,
            thumbnail_dirty: false,
            updated_at: String::new(),
            created_at: String::new(),
        },
        file_id: None,
        is_trashed: false,
        anim_data: AnimData { layers: vec![rect, bg], bones: vec![], extra: Extra::new() },
        assets: vec![],
        extra: Extra::new(),
    }
}

fn layer(kind: &str, id: &str, name: &str, data: Value, out_point: f64) -> Layer {
    Layer {
        id: id.to_string(),
        kind: kind.to_string(),
        name: name.to_string(),
        parent_id: None,
        in_point: 0.0,
        out_point,
        solo: false,
        locked: false,
        visible: true,
        blend_mode: "normal".into(),
        data,
        effects: vec![],
        properties: Properties::default(),
        extra: Extra::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The server's default animation (`create_animation` of the paintsharp server), with its floats.
    fn server_sample() -> Value {
        serde_json::from_str(r##"{
            "id": "2f1c", "owner_id": "u1", "title": "Logo spin",
            "composition": { "width": 720, "height": 480, "fps": 24, "duration_frames": 120, "background": "#1a1a2e", "pixelRatio": 1 },
            "file_id": "f9", "thumbnail_path": null, "thumbnail_dirty": false, "is_trashed": false,
            "updated_at": "2026-12-01T10:00:00Z", "created_at": "2026-12-01T10:00:00Z",
            "futureServerField": { "a": [1, 2, 3] },
            "anim_data": {
                "layers": [
                    {
                        "id": "rect", "type": "shape", "name": "Rectangle", "parentId": null, "inPoint": 0, "outPoint": 120,
                        "solo": false, "locked": false, "visible": true, "blendMode": "normal",
                        "data": { "type": "shape", "shape": "rect", "width": 120, "height": 80, "cornerRadius": 8 },
                        "effects": [ { "kind": "blur", "radius": 3 } ],
                        "customLayerField": "kept",
                        "properties": {
                            "positionX": { "staticValue": 300, "keyframes": [
                                { "id": "a", "frame": 0, "value": 80, "interpolation": "bezier", "easing": { "type": "cubic-bezier", "cx1": 0.42, "cy1": 0, "cx2": 0.58, "cy2": 1 }, "handleIn": { "x": 0, "y": 0 }, "handleOut": { "x": 0, "y": 0 } },
                                { "id": "b", "frame": 60, "value": 520, "interpolation": "linear", "easing": { "type": "linear" }, "handleIn": { "x": 0, "y": 0 }, "handleOut": { "x": 0, "y": 0 }, "note": "x" },
                                { "id": "c", "frame": 90, "value": 1.5, "interpolation": "spring", "easing": { "type": "spring", "tension": 170, "friction": 26, "mass": 1 }, "handleIn": { "x": 0, "y": 0 }, "handleOut": { "x": 0, "y": 0 } }
                            ], "expression": "wiggle()" },
                            "positionY": { "staticValue": 200, "keyframes": [] },
                            "rotation": { "staticValue": 0, "keyframes": [] },
                            "scaleX": { "staticValue": 1, "keyframes": [] }, "scaleY": { "staticValue": 1, "keyframes": [] },
                            "opacity": { "staticValue": 100, "keyframes": [] },
                            "anchorX": { "staticValue": 0, "keyframes": [] }, "anchorY": { "staticValue": 0, "keyframes": [] },
                            "fillColor": { "staticValue": "#e8824a", "keyframes": [] },
                            "strokeColor": { "staticValue": "transparent", "keyframes": [] },
                            "strokeWidth": { "staticValue": 0, "keyframes": [] },
                            "blur": { "staticValue": 4, "keyframes": [] }
                        }
                    },
                    {
                        "id": "cel", "type": "paint", "name": "Drawing", "parentId": "rect", "inPoint": 0, "outPoint": 120,
                        "solo": false, "locked": true, "visible": true, "blendMode": "multiply",
                        "data": { "type": "paint", "width": 720, "height": 480, "frames": { "0": "data:image/png;base64,AAAA" },
                                  "vframes": { "0": { "elements": [ { "type": "path", "d": "M0 0L1 1" } ] } } },
                        "effects": [],
                        "properties": {
                            "positionX": { "staticValue": 0, "keyframes": [] }, "positionY": { "staticValue": 0, "keyframes": [] },
                            "rotation": { "staticValue": 0, "keyframes": [] }, "scaleX": { "staticValue": 1, "keyframes": [] },
                            "scaleY": { "staticValue": 1, "keyframes": [] }, "opacity": { "staticValue": 100, "keyframes": [] },
                            "anchorX": { "staticValue": 0, "keyframes": [] }, "anchorY": { "staticValue": 0, "keyframes": [] }
                        }
                    }
                ],
                "bones": [ { "id": "b1", "name": "Hip" } ],
                "futureAnimField": true
            },
            "assets": [ { "id": "img1", "path": "/x.png" } ]
        }"##).expect("sample")
    }

    /// Whether two JSON values are equal, comparing numbers by value (`300.0` equals `300`).
    pub(crate) fn same(a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
            (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
            (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w))),
            _ => a == b,
        }
    }

    #[test]
    fn a_server_document_round_trips_without_loss() {
        let sample = server_sample();
        let doc = parse(&sample.to_string()).expect("parse");
        assert_eq!(doc.anim_data.layers.len(), 2);
        assert_eq!(doc.anim_data.layers[1].kind, "paint");
        let back: Value = serde_json::from_str(&to_text(&doc).expect("text")).expect("json");
        assert!(same(&sample, &back), "lossless round trip:\nbefore {sample:#}\nafter {back:#}");
    }

    #[test]
    fn unknown_fields_survive_at_every_level() {
        let doc = parse(&server_sample().to_string()).expect("parse");
        let v = serde_json::to_value(&doc).expect("value");
        assert_eq!(v["futureServerField"]["a"][2], 3);
        assert_eq!(v["anim_data"]["futureAnimField"], true);
        assert_eq!(v["anim_data"]["layers"][0]["customLayerField"], "kept");
        assert_eq!(v["anim_data"]["layers"][0]["properties"]["blur"]["staticValue"], 4);
        assert_eq!(v["anim_data"]["layers"][0]["properties"]["positionX"]["expression"], "wiggle()");
        assert_eq!(v["anim_data"]["layers"][0]["properties"]["positionX"]["keyframes"][1]["note"], "x");
        assert_eq!(v["anim_data"]["layers"][1]["data"]["vframes"]["0"]["elements"][0]["d"], "M0 0L1 1");
    }

    #[test]
    fn integers_are_written_as_integers() {
        let doc = parse(&server_sample().to_string()).expect("parse");
        let text = to_text(&doc).expect("text");
        assert!(!text.contains("120.0") && !text.contains("300.0"), "{text}");
    }

    #[test]
    fn a_bare_anim_data_file_is_accepted() {
        let doc = parse(r#"{ "layers": [], "bones": [] }"#).expect("bare");
        assert_eq!(doc.anim_data.layers.len(), 0);
        assert_eq!(doc.summary.composition, KeyframeComposition::default());
        assert!(parse("[1]").is_err());
        assert!(parse("nope").is_err());
    }

    #[test]
    fn the_new_document_matches_the_servers_demo() {
        let doc = new_document("T", 1);
        assert_eq!(doc.anim_data.layers.len(), 2);
        assert_eq!(doc.anim_data.layers[0].properties.position_x.keyframes.len(), 3);
        let again = parse(&to_text(&doc).expect("text")).expect("parse");
        assert_eq!(again, doc);
    }
}
