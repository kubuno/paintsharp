//! The layers of an animation, exactly as the web editor stores them (`AnimLayer` of `web/src/api.ts`).
//!
//! Every struct keeps the fields it does not know in `extra`, so a document read and written back loses nothing
//! (embedded Apex / Layer scenes of a `paint` layer, future fields...).

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{json, Value};

/// The unknown fields of an object.
pub type Extra = serde_json::Map<String, Value>;

/// Serialises a number as an integer when it is one (`5`, not `5.0`), as JavaScript's `JSON.stringify` does.
pub fn ser_num<S: Serializer>(v: &f64, s: S) -> Result<S::Ok, S::Error> {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9.0e15 {
        s.serialize_i64(*v as i64)
    } else {
        s.serialize_f64(*v)
    }
}

/// A value an animated property can hold (a number or a colour string).
pub trait Scalar: Serialize + DeserializeOwned + Clone + PartialEq {
    fn ser_scalar<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.serialize(s)
    }
}

impl Scalar for f64 {
    fn ser_scalar<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        ser_num(self, s)
    }
}

impl Scalar for String {}

fn ser_scalar<T: Scalar, S: Serializer>(v: &T, s: S) -> Result<S::Ok, S::Error> {
    v.ser_scalar(s)
}

/// The easing of a keyframe (`EasingDef`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Easing {
    #[serde(rename = "linear")]
    Linear,
    #[serde(rename = "hold")]
    Hold,
    #[serde(rename = "cubic-bezier")]
    CubicBezier {
        #[serde(serialize_with = "ser_num")]
        cx1: f64,
        #[serde(serialize_with = "ser_num")]
        cy1: f64,
        #[serde(serialize_with = "ser_num")]
        cx2: f64,
        #[serde(serialize_with = "ser_num")]
        cy2: f64,
    },
    #[serde(rename = "spring")]
    Spring {
        #[serde(serialize_with = "ser_num")]
        tension: f64,
        #[serde(serialize_with = "ser_num")]
        friction: f64,
        #[serde(serialize_with = "ser_num")]
        mass: f64,
    },
}

impl Easing {
    /// The default of a new keyframe: ease in-out.
    pub fn ease_in_out() -> Self {
        Easing::CubicBezier { cx1: 0.42, cy1: 0.0, cx2: 0.58, cy2: 1.0 }
    }

    /// The presets of the web's easing bar, `(id, easing)`.
    pub fn presets() -> Vec<(&'static str, Easing)> {
        let cb = |cx1, cy1, cx2, cy2| Easing::CubicBezier { cx1, cy1, cx2, cy2 };
        vec![
            ("linear", cb(0.0, 0.0, 1.0, 1.0)),
            ("ease", cb(0.25, 0.1, 0.25, 1.0)),
            ("ease_in", cb(0.42, 0.0, 1.0, 1.0)),
            ("ease_out", cb(0.0, 0.0, 0.58, 1.0)),
            ("ease_inout", cb(0.42, 0.0, 0.58, 1.0)),
            ("back", cb(0.34, 1.56, 0.64, 1.0)),
            ("hold", Easing::Hold),
        ]
    }

    /// The id of the preset equal to this easing, if any.
    pub fn preset_id(&self) -> Option<&'static str> {
        Self::presets().into_iter().find(|(_, e)| e == self).map(|(id, _)| id)
    }
}

impl Default for Easing {
    fn default() -> Self {
        Easing::ease_in_out()
    }
}

fn zero_handle() -> Value {
    json!({ "x": 0, "y": 0 })
}

fn bezier() -> String {
    "bezier".into()
}

/// One keyframe of a property (`AnimKeyframe`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Scalar", deserialize = "T: Scalar"))]
pub struct Key<T> {
    pub id: String,
    #[serde(serialize_with = "ser_num")]
    pub frame: f64,
    #[serde(serialize_with = "ser_scalar")]
    pub value: T,
    /// `linear | bezier | hold | spring`.
    #[serde(default = "bezier")]
    pub interpolation: String,
    #[serde(default)]
    pub easing: Easing,
    #[serde(rename = "handleIn", default = "zero_handle")]
    pub handle_in: Value,
    #[serde(rename = "handleOut", default = "zero_handle")]
    pub handle_out: Value,
    #[serde(flatten)]
    pub extra: Extra,
}

impl<T: Scalar> Key<T> {
    /// A new keyframe with the web's defaults (bezier, ease in-out).
    pub fn new(id: String, frame: f64, value: T) -> Self {
        Self {
            id,
            frame,
            value,
            interpolation: bezier(),
            easing: Easing::ease_in_out(),
            handle_in: zero_handle(),
            handle_out: zero_handle(),
            extra: Extra::new(),
        }
    }
}

/// An animatable property (`AnimProperty`): its static value and its keyframes, sorted by frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(serialize = "T: Scalar", deserialize = "T: Scalar"))]
pub struct Prop<T> {
    #[serde(rename = "staticValue", serialize_with = "ser_scalar")]
    pub static_value: T,
    #[serde(default)]
    pub keyframes: Vec<Key<T>>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl<T: Scalar> Prop<T> {
    pub fn constant(v: T) -> Self {
        Self { static_value: v, keyframes: Vec::new(), extra: Extra::new() }
    }

    /// Whether the property is animated.
    pub fn is_animated(&self) -> bool {
        !self.keyframes.is_empty()
    }

    /// Sorts the keyframes by frame (stable).
    pub fn sort(&mut self) {
        self.keyframes.sort_by(|a, b| a.frame.partial_cmp(&b.frame).unwrap_or(std::cmp::Ordering::Equal));
    }
}

fn num(v: f64) -> Prop<f64> {
    Prop::constant(v)
}
fn zero() -> Prop<f64> {
    num(0.0)
}
fn one() -> Prop<f64> {
    num(1.0)
}
fn hundred() -> Prop<f64> {
    num(100.0)
}

/// The numeric properties a layer can animate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NumKey {
    PositionX,
    PositionY,
    Rotation,
    ScaleX,
    ScaleY,
    Opacity,
    AnchorX,
    AnchorY,
    StrokeWidth,
    FontSize,
}

impl NumKey {
    /// The JSON key.
    pub fn json_key(self) -> &'static str {
        match self {
            NumKey::PositionX => "positionX",
            NumKey::PositionY => "positionY",
            NumKey::Rotation => "rotation",
            NumKey::ScaleX => "scaleX",
            NumKey::ScaleY => "scaleY",
            NumKey::Opacity => "opacity",
            NumKey::AnchorX => "anchorX",
            NumKey::AnchorY => "anchorY",
            NumKey::StrokeWidth => "strokeWidth",
            NumKey::FontSize => "fontSize",
        }
    }
}

/// The colour properties.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorKey {
    Fill,
    Stroke,
}

/// One row of the timeline: a numeric or a colour property.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrackKey {
    Num(NumKey),
    Color(ColorKey),
}

impl TrackKey {
    /// The rows the timeline shows (the web's `PROP_KEYS` plus the fill colour).
    pub const TIMELINE: [TrackKey; 7] = [
        TrackKey::Num(NumKey::PositionX),
        TrackKey::Num(NumKey::PositionY),
        TrackKey::Num(NumKey::Rotation),
        TrackKey::Num(NumKey::ScaleX),
        TrackKey::Num(NumKey::ScaleY),
        TrackKey::Num(NumKey::Opacity),
        TrackKey::Color(ColorKey::Fill),
    ];
}

/// The animated properties of a layer (`AnimLayerProperties`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Properties {
    #[serde(rename = "positionX", default = "zero")]
    pub position_x: Prop<f64>,
    #[serde(rename = "positionY", default = "zero")]
    pub position_y: Prop<f64>,
    #[serde(default = "zero")]
    pub rotation: Prop<f64>,
    #[serde(rename = "scaleX", default = "one")]
    pub scale_x: Prop<f64>,
    #[serde(rename = "scaleY", default = "one")]
    pub scale_y: Prop<f64>,
    #[serde(default = "hundred")]
    pub opacity: Prop<f64>,
    #[serde(rename = "anchorX", default = "zero")]
    pub anchor_x: Prop<f64>,
    #[serde(rename = "anchorY", default = "zero")]
    pub anchor_y: Prop<f64>,
    #[serde(rename = "fillColor", default, skip_serializing_if = "Option::is_none")]
    pub fill_color: Option<Prop<String>>,
    #[serde(rename = "strokeColor", default, skip_serializing_if = "Option::is_none")]
    pub stroke_color: Option<Prop<String>>,
    #[serde(rename = "strokeWidth", default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<Prop<f64>>,
    #[serde(rename = "fontSize", default, skip_serializing_if = "Option::is_none")]
    pub font_size: Option<Prop<f64>>,
    #[serde(rename = "letterSpacing", default, skip_serializing_if = "Option::is_none")]
    pub letter_spacing: Option<Prop<f64>>,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Default for Properties {
    fn default() -> Self {
        Self {
            position_x: zero(),
            position_y: zero(),
            rotation: zero(),
            scale_x: one(),
            scale_y: one(),
            opacity: hundred(),
            anchor_x: zero(),
            anchor_y: zero(),
            fill_color: None,
            stroke_color: None,
            stroke_width: None,
            font_size: None,
            letter_spacing: None,
            extra: Extra::new(),
        }
    }
}

impl Properties {
    pub fn num(&self, key: NumKey) -> Option<&Prop<f64>> {
        match key {
            NumKey::PositionX => Some(&self.position_x),
            NumKey::PositionY => Some(&self.position_y),
            NumKey::Rotation => Some(&self.rotation),
            NumKey::ScaleX => Some(&self.scale_x),
            NumKey::ScaleY => Some(&self.scale_y),
            NumKey::Opacity => Some(&self.opacity),
            NumKey::AnchorX => Some(&self.anchor_x),
            NumKey::AnchorY => Some(&self.anchor_y),
            NumKey::StrokeWidth => self.stroke_width.as_ref(),
            NumKey::FontSize => self.font_size.as_ref(),
        }
    }

    pub fn num_mut(&mut self, key: NumKey) -> Option<&mut Prop<f64>> {
        match key {
            NumKey::PositionX => Some(&mut self.position_x),
            NumKey::PositionY => Some(&mut self.position_y),
            NumKey::Rotation => Some(&mut self.rotation),
            NumKey::ScaleX => Some(&mut self.scale_x),
            NumKey::ScaleY => Some(&mut self.scale_y),
            NumKey::Opacity => Some(&mut self.opacity),
            NumKey::AnchorX => Some(&mut self.anchor_x),
            NumKey::AnchorY => Some(&mut self.anchor_y),
            NumKey::StrokeWidth => self.stroke_width.as_mut(),
            NumKey::FontSize => self.font_size.as_mut(),
        }
    }

    pub fn color(&self, key: ColorKey) -> Option<&Prop<String>> {
        match key {
            ColorKey::Fill => self.fill_color.as_ref(),
            ColorKey::Stroke => self.stroke_color.as_ref(),
        }
    }

    pub fn color_mut(&mut self, key: ColorKey) -> Option<&mut Prop<String>> {
        match key {
            ColorKey::Fill => self.fill_color.as_mut(),
            ColorKey::Stroke => self.stroke_color.as_mut(),
        }
    }
}

fn visible() -> bool {
    true
}
fn normal() -> String {
    "normal".into()
}
fn far() -> f64 {
    1.0e9
}

/// One layer (`AnimLayer`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layer {
    #[serde(default)]
    pub id: String,
    /// `shape | image | vector | text | group | camera | null | solid | paint`.
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "parentId", default)]
    pub parent_id: Option<String>,
    #[serde(rename = "inPoint", default, serialize_with = "ser_num")]
    pub in_point: f64,
    #[serde(rename = "outPoint", default = "far", serialize_with = "ser_num")]
    pub out_point: f64,
    #[serde(default)]
    pub solo: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default = "visible")]
    pub visible: bool,
    #[serde(rename = "blendMode", default = "normal")]
    pub blend_mode: String,
    /// The layer's content (`LayerDataDef`), kept as JSON: the shape, text, image or `paint` cels with their
    /// embedded Apex scenes.
    #[serde(default)]
    pub data: Value,
    #[serde(default)]
    pub effects: Vec<Value>,
    #[serde(default)]
    pub properties: Properties,
    #[serde(flatten)]
    pub extra: Extra,
}

impl Layer {
    /// Whether the layer is on screen at `frame`.
    pub fn active_at(&self, frame: f64) -> bool {
        self.visible && frame >= self.in_point && frame < self.out_point
    }

    /// `data.<key>` as text.
    pub fn data_str(&self, key: &str) -> Option<&str> {
        self.data.get(key).and_then(Value::as_str)
    }

    /// `data.<key>` as a number.
    pub fn data_num(&self, key: &str) -> Option<f64> {
        self.data.get(key).and_then(Value::as_f64)
    }

    /// Sets `data.<key>`.
    pub fn set_data(&mut self, key: &str, v: Value) {
        if !self.data.is_object() {
            self.data = json!({});
        }
        if let Some(o) = self.data.as_object_mut() {
            o.insert(key.to_string(), v);
        }
    }
}
