//! The elements of an Apex page, typed but lossless.
//!
//! The server stores a page as JSON (`artboards`, `elements`, `guides`); the web editor's `VectorElement`
//! (`web/src/api.ts`) is one flat object with a `type` and the fields of that type. [`Element`] models every
//! field the editor reads or writes; whatever else an element carries (a field a later web version adds, a
//! legacy one) lands in `extra` and is written back untouched, so a document that goes through the desktop
//! editor loses nothing. Numbers that are whole are written as integers again ([`normalize_numbers`]), so a
//! document the web wrote round-trips byte for byte in value.

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{json, Map, Value};

/// One anchor of a bézier path. `h_in` / `h_out` are the handles, RELATIVE to the anchor.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PathPoint {
    pub x: f64,
    pub y: f64,
    #[serde(rename = "hIn", default, skip_serializing_if = "Option::is_none")]
    pub h_in: Option<[f64; 2]>,
    #[serde(rename = "hOut", default, skip_serializing_if = "Option::is_none")]
    pub h_out: Option<[f64; 2]>,
    /// Starts a new sub-path (a compound path made by merging objects).
    #[serde(rename = "move", default, skip_serializing_if = "Option::is_none")]
    pub move_to: Option<bool>,
    /// Auto-smooth node: its handles follow the neighbouring anchors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto: Option<bool>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl PathPoint {
    /// A corner anchor (no handles).
    pub fn at(x: f64, y: f64) -> Self {
        Self { x, y, ..Self::default() }
    }
    pub fn is_move(&self) -> bool {
        self.move_to == Some(true)
    }
    pub fn is_auto(&self) -> bool {
        self.auto == Some(true)
    }
}

/// A gradient stop (`position` 0..1, `opacity` 0..100).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    #[serde(default)]
    pub color: String,
    #[serde(default = "hundred")]
    pub opacity: f64,
    #[serde(default)]
    pub position: f64,
}

fn hundred() -> f64 {
    100.0
}
fn yes() -> bool {
    true
}

/// The fill of an element.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Fill {
    #[default]
    None,
    Solid { color: String, opacity: f64 },
    Linear { stops: Vec<Stop>, angle: f64 },
    Radial { stops: Vec<Stop>, angle: Option<f64> },
    /// A fill type this version does not know, carried verbatim.
    Other(Value),
}

impl Fill {
    pub fn solid(color: &str) -> Fill {
        Fill::Solid { color: color.to_string(), opacity: 100.0 }
    }
    pub fn is_none(&self) -> bool {
        matches!(self, Fill::None)
    }
    pub fn to_value(&self) -> Value {
        match self {
            Fill::None => json!({ "type": "none" }),
            Fill::Solid { color, opacity } => json!({ "type": "solid", "color": color, "opacity": opacity }),
            Fill::Linear { stops, angle } => json!({ "type": "linear-gradient", "stops": stops, "angle": angle }),
            Fill::Radial { stops, angle } => match angle {
                Some(a) => json!({ "type": "radial-gradient", "stops": stops, "angle": a }),
                None => json!({ "type": "radial-gradient", "stops": stops }),
            },
            Fill::Other(v) => v.clone(),
        }
    }
    pub fn from_value(v: &Value) -> Fill {
        let ty = v.get("type").and_then(Value::as_str).unwrap_or("none");
        let stops = || v.get("stops").and_then(|s| serde_json::from_value::<Vec<Stop>>(s.clone()).ok()).unwrap_or_default();
        match ty {
            "none" => Fill::None,
            "solid" => Fill::Solid {
                color: v.get("color").and_then(Value::as_str).unwrap_or("#000000").to_string(),
                opacity: v.get("opacity").and_then(Value::as_f64).unwrap_or(100.0),
            },
            "linear-gradient" => Fill::Linear { stops: stops(), angle: v.get("angle").and_then(Value::as_f64).unwrap_or(0.0) },
            "radial-gradient" => Fill::Radial { stops: stops(), angle: v.get("angle").and_then(Value::as_f64) },
            _ => Fill::Other(v.clone()),
        }
    }
}

impl Serialize for Fill {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.to_value().serialize(s)
    }
}
impl<'de> Deserialize<'de> for Fill {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let v = Value::deserialize(d)?;
        if !v.is_object() {
            return Err(D::Error::custom("a fill is an object"));
        }
        Ok(Fill::from_value(&v))
    }
}

/// The outline of an element.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stroke {
    #[serde(default)]
    pub color: String,
    #[serde(default = "hundred")]
    pub opacity: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(rename = "dashArray", default)]
    pub dash_array: Vec<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join: Option<String>,
    #[serde(rename = "miterLimit", default, skip_serializing_if = "Option::is_none")]
    pub miter_limit: Option<f64>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Stroke {
    pub fn new(color: &str, width: f64) -> Self {
        Self { color: color.to_string(), opacity: 100.0, width, dash_array: Vec::new(), cap: None, join: None, miter_limit: None, extra: Map::new() }
    }
}

/// The kind of an element.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rect,
    Ellipse,
    Path,
    Text,
    Group,
    Image,
    Symmetry,
    /// A type this version does not draw (kept in the document).
    Unknown,
}

/// One element of a page: the web's flat `VectorElement`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Element {
    pub id: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub rotation: f64,
    #[serde(default = "yes")]
    pub visible: bool,
    pub locked: bool,
    /// 0..100.
    pub opacity: f64,
    #[serde(rename = "zIndex")]
    pub z_index: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend: Option<String>,
    pub fill: Fill,
    pub stroke: Option<Stroke>,
    #[serde(rename = "parentId", skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    #[serde(rename = "groupId", skip_serializing_if = "Option::is_none")]
    pub group_id: Option<String>,
    #[serde(rename = "symOf", skip_serializing_if = "Option::is_none")]
    pub sym_of: Option<String>,
    #[serde(rename = "symIdx", skip_serializing_if = "Option::is_none")]
    pub sym_idx: Option<f64>,
    // rect
    #[serde(rename = "cornerRadius", skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corners: Option<[f64; 4]>,
    // path
    #[serde(skip_serializing_if = "Option::is_none")]
    pub points: Option<Vec<PathPoint>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub closed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shape: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sides: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spikes: Option<f64>,
    #[serde(rename = "innerRatio", skip_serializing_if = "Option::is_none")]
    pub inner_ratio: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Map<String, Value>>,
    // text
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(rename = "fontSize", skip_serializing_if = "Option::is_none")]
    pub font_size: Option<f64>,
    #[serde(rename = "fontFamily", skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
    #[serde(rename = "fontWeight", skip_serializing_if = "Option::is_none")]
    pub font_weight: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    // group / symmetry
    #[serde(skip_serializing_if = "Option::is_none")]
    pub collapsed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clipped: Option<bool>,
    #[serde(rename = "symMode", skip_serializing_if = "Option::is_none")]
    pub sym_mode: Option<String>,
    #[serde(rename = "symCount", skip_serializing_if = "Option::is_none")]
    pub sym_count: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cx: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cy: Option<f64>,
    // image
    #[serde(skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(rename = "natW", skip_serializing_if = "Option::is_none")]
    pub nat_w: Option<f64>,
    #[serde(rename = "natH", skip_serializing_if = "Option::is_none")]
    pub nat_h: Option<f64>,
    /// Every field not modelled above, written back as it came.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Default for Element {
    fn default() -> Self {
        Self {
            id: String::new(),
            ty: "rect".into(),
            name: String::new(),
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            rotation: 0.0,
            visible: true,
            locked: false,
            opacity: 100.0,
            z_index: 0.0,
            blend: None,
            fill: Fill::None,
            stroke: None,
            parent_id: None,
            group_id: None,
            sym_of: None,
            sym_idx: None,
            corner_radius: None,
            corners: None,
            points: None,
            closed: None,
            shape: None,
            sides: None,
            spikes: None,
            inner_ratio: None,
            params: None,
            text: None,
            font_size: None,
            font_family: None,
            font_weight: None,
            italic: None,
            align: None,
            collapsed: None,
            clipped: None,
            sym_mode: None,
            sym_count: None,
            cx: None,
            cy: None,
            src: None,
            nat_w: None,
            nat_h: None,
            extra: Map::new(),
        }
    }
}

impl Element {
    pub fn kind(&self) -> Kind {
        match self.ty.as_str() {
            "rect" => Kind::Rect,
            "ellipse" => Kind::Ellipse,
            "path" => Kind::Path,
            "text" => Kind::Text,
            "group" => Kind::Group,
            "image" => Kind::Image,
            "symmetry" => Kind::Symmetry,
            _ => Kind::Unknown,
        }
    }

    /// A group or a symmetry container: no geometry of its own, children point to it with `parentId`.
    pub fn is_container(&self) -> bool {
        matches!(self.kind(), Kind::Group | Kind::Symmetry)
    }

    pub fn parent(&self) -> Option<&str> {
        self.parent_id.as_deref()
    }

    /// The anchors of a path (empty for any other element).
    pub fn pts(&self) -> &[PathPoint] {
        self.points.as_deref().unwrap_or(&[])
    }

    pub fn is_closed(&self) -> bool {
        self.closed.unwrap_or(true)
    }

    /// A numeric parametric-shape parameter.
    pub fn param(&self, key: &str) -> Option<f64> {
        self.params.as_ref().and_then(|p| p.get(key)).and_then(Value::as_f64)
    }

    /// A new, unstyled element of type `ty`.
    pub fn with_type(id: &str, ty: &str, name: &str) -> Element {
        Element { id: id.to_string(), ty: ty.to_string(), name: name.to_string(), ..Element::default() }
    }

    /// The JSON the server stores for this element (whole numbers written as integers).
    pub fn to_json(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap_or(Value::Null);
        normalize_numbers(&mut v);
        v
    }

    pub fn from_json(v: &Value) -> Result<Element, String> {
        serde_json::from_value(v.clone()).map_err(|e| format!("an element is unreadable: {e}"))
    }
}

/// Rewrites every whole float of `v` as an integer, so `1920.0` is written `1920` as JavaScript does.
pub fn normalize_numbers(v: &mut Value) {
    match v {
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                if n.is_f64() && f.fract() == 0.0 && f.abs() < 9.0e15 {
                    *v = Value::from(f as i64);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(normalize_numbers),
        Value::Object(o) => o.values_mut().for_each(normalize_numbers),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_web_rect_round_trips_with_unknown_fields() {
        let web = json!({
            "id": "e1", "type": "rect", "name": "Rectangle", "x": 100, "y": 120.5, "w": 300, "h": 200,
            "rotation": 0, "visible": true, "locked": false, "opacity": 100, "zIndex": 3,
            "fill": { "type": "solid", "color": "#4a90d9", "opacity": 100 },
            "stroke": { "color": "#1a1a1a", "opacity": 100, "width": 2, "dashArray": [] },
            "cornerRadius": 8, "futureField": { "a": [1, 2] }
        });
        let el = Element::from_json(&web).expect("rect");
        assert_eq!(el.kind(), Kind::Rect);
        assert_eq!(el.corner_radius, Some(8.0));
        assert_eq!(el.to_json(), web);
    }

    #[test]
    fn a_path_keeps_handles_move_markers_and_unknown_point_fields() {
        let web = json!({
            "id": "p1", "type": "path", "name": "Path", "x": 0, "y": 0, "w": 10, "h": 10, "rotation": 30,
            "visible": true, "locked": false, "opacity": 50, "zIndex": 0, "fill": { "type": "none" },
            "stroke": null, "points": [
                { "x": 0, "y": 0, "hOut": [5, 0] },
                { "x": 10, "y": 10, "hIn": [-5, 0], "auto": true, "tag": "x" },
                { "x": 20, "y": 20, "move": true }
            ], "closed": false, "shape": "polygon", "sides": 5, "params": { "cornerRadius": 2 }
        });
        let el = Element::from_json(&web).expect("path");
        assert!(el.pts()[2].is_move() && el.pts()[1].is_auto());
        assert_eq!(el.param("cornerRadius"), Some(2.0));
        assert_eq!(el.to_json(), web);
    }

    #[test]
    fn gradients_and_unknown_fills_survive() {
        let grad = json!({ "type": "linear-gradient", "angle": 45, "stops": [
            { "color": "#ff0000", "opacity": 100, "position": 0 }, { "color": "#0000ff", "opacity": 80, "position": 1 } ] });
        let mut back = Fill::from_value(&grad).to_value();
        normalize_numbers(&mut back);
        assert_eq!(back, grad);
        let odd = json!({ "type": "mesh", "cells": 4 });
        assert_eq!(Fill::from_value(&odd).to_value(), odd);
    }

    #[test]
    fn integers_stay_integers_and_fractions_stay_fractions() {
        let mut v = json!({ "a": 1920.0, "b": [2.5, 3.0], "c": { "d": -4.0 } });
        normalize_numbers(&mut v);
        assert_eq!(v.to_string(), r#"{"a":1920,"b":[2.5,3],"c":{"d":-4}}"#);
    }
}
