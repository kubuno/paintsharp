//! The annotations of a page, exactly as the web editor stores them (`web/src/api.ts`, `Annotation`): a JSON
//! object with the common fields (`id`, `type`, `page`, `x`, `y`, `createdAt`, `rotation`) and the fields of its
//! kind (`width`, `height`, `color`, `points`, ...). Every field this crate does not know stays in
//! [`Annotation::props`], so a document written by the web editor (or a newer one) round-trips without loss.
//!
//! Coordinates are PDF points of the DISPLAYED page (rotation applied), origin top-left, y downward. A rotated
//! element turns clockwise around the centre of its bounding box.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Map, Value};

/// An axis-aligned box.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    /// The box spanned by two corners, in any order.
    pub fn from_corners(a: (f64, f64), b: (f64, f64)) -> Self {
        Self { x: a.0.min(b.0), y: a.1.min(b.1), w: (a.0 - b.0).abs(), h: (a.1 - b.1).abs() }
    }

    pub fn contains(&self, p: (f64, f64)) -> bool {
        p.0 >= self.x && p.0 <= self.x + self.w && p.1 >= self.y && p.1 <= self.y + self.h
    }

    pub fn intersects(&self, o: &Rect) -> bool {
        self.x < o.x + o.w && self.x + self.w > o.x && self.y < o.y + o.h && self.y + self.h > o.y
    }

    pub fn center(&self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn union(&self, o: &Rect) -> Rect {
        let x0 = self.x.min(o.x);
        let y0 = self.y.min(o.y);
        let x1 = (self.x + self.w).max(o.x + o.w);
        let y1 = (self.y + self.h).max(o.y + o.h);
        Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }
}

/// What kind of annotation an object is (its `type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Highlight,
    Underline,
    Strikethrough,
    StickyNote,
    Freehand,
    Rect,
    Ellipse,
    Line,
    Arrow,
    Stamp,
    Signature,
    Image,
    FormText,
    FormCheckbox,
    /// `form-radio`, `form-dropdown`, `form-date`.
    FormOther,
    /// A type this version does not know: carried untouched.
    Other,
}

impl Kind {
    pub fn parse(s: &str) -> Kind {
        match s {
            "text" => Kind::Text,
            "highlight" => Kind::Highlight,
            "underline" => Kind::Underline,
            "strikethrough" => Kind::Strikethrough,
            "sticky-note" => Kind::StickyNote,
            "freehand" => Kind::Freehand,
            "rect" => Kind::Rect,
            "ellipse" => Kind::Ellipse,
            "line" => Kind::Line,
            "arrow" => Kind::Arrow,
            "stamp" => Kind::Stamp,
            "signature" => Kind::Signature,
            "image" => Kind::Image,
            "form-text" => Kind::FormText,
            "form-checkbox" => Kind::FormCheckbox,
            "form-radio" | "form-dropdown" | "form-date" => Kind::FormOther,
            _ => Kind::Other,
        }
    }

    /// The `type` string of a kind this crate creates (`""` for the grouped / unknown ones).
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Highlight => "highlight",
            Kind::Underline => "underline",
            Kind::Strikethrough => "strikethrough",
            Kind::StickyNote => "sticky-note",
            Kind::Freehand => "freehand",
            Kind::Rect => "rect",
            Kind::Ellipse => "ellipse",
            Kind::Line => "line",
            Kind::Arrow => "arrow",
            Kind::Stamp => "stamp",
            Kind::Signature => "signature",
            Kind::Image => "image",
            Kind::FormText => "form-text",
            Kind::FormCheckbox => "form-checkbox",
            Kind::FormOther | Kind::Other => "",
        }
    }

    /// Whether the element is a segment (`line`, `arrow`): its box is its two end points.
    pub fn is_segment(self) -> bool {
        matches!(self, Kind::Line | Kind::Arrow)
    }

    /// Whether the element is drawn from a box (`x`, `y`, `width`, `height`) that handles can resize.
    pub fn is_boxed(self) -> bool {
        !matches!(self, Kind::Freehand | Kind::StickyNote | Kind::Line | Kind::Arrow)
    }
}

/// A number the web may have written as `1` or `1.0`.
fn lenient_u32<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let v = f64::deserialize(d)?;
    Ok(if v.is_finite() && v > 0.0 { v.round() as u32 } else { 0 })
}

/// The fields every annotation has.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Base {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    /// The 1-based number of the page the element was created on (informational: the page that holds the element
    /// is the one it is stored in).
    #[serde(default, deserialize_with = "lenient_u32")]
    pub page: u32,
    #[serde(default)]
    pub x: f64,
    #[serde(default)]
    pub y: f64,
    #[serde(rename = "createdAt", default, skip_serializing_if = "String::is_empty")]
    pub created_at: String,
    /// Clockwise degrees around the centre of the bounding box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation: Option<f64>,
}

/// One annotation: the common fields and the kind's own, kept as JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    #[serde(flatten)]
    pub base: Base,
    /// Every other field of the object (`width`, `height`, `color`, `points`, `content`, ...).
    #[serde(flatten)]
    pub props: Map<String, Value>,
}

/// The eight resize handles of a box, and the two ends of a segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Handle {
    N,
    Ne,
    E,
    Se,
    S,
    Sw,
    W,
    Nw,
    /// The first end of a line / arrow (`x`, `y`).
    Start,
    /// The second end (`x + width`, `y + height`).
    End,
}

/// The distance from `p` to the segment `a`-`b`.
pub fn distance_to_segment(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 <= f64::EPSILON { 0.0 } else { (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0) };
    let (cx, cy) = (a.0 + t * dx, a.1 + t * dy);
    ((p.0 - cx).powi(2) + (p.1 - cy).powi(2)).sqrt()
}

fn rotate_about(p: (f64, f64), c: (f64, f64), degrees: f64) -> (f64, f64) {
    if degrees == 0.0 {
        return p;
    }
    let rad = degrees.to_radians();
    let (s, co) = rad.sin_cos();
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    (c.0 + dx * co - dy * s, c.1 + dx * s + dy * co)
}

impl Annotation {
    /// A fresh annotation of `kind` at `(x, y)` with the fields of `props` (a JSON object).
    pub fn new(id: &str, kind: &str, page: u32, x: f64, y: f64, created_at: &str, props: Value) -> Annotation {
        let props = match props {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        Annotation {
            base: Base { id: id.to_string(), kind: kind.to_string(), page, x, y, created_at: created_at.to_string(), rotation: None },
            props,
        }
    }

    pub fn from_value(v: Value) -> Option<Annotation> {
        serde_json::from_value(v).ok()
    }

    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }

    pub fn id(&self) -> &str {
        &self.base.id
    }

    pub fn kind(&self) -> Kind {
        Kind::parse(&self.base.kind)
    }

    // -- Typed access to the kind's own fields ------------------------------------------------------------------

    pub fn num(&self, key: &str) -> Option<f64> {
        self.props.get(key).and_then(Value::as_f64)
    }

    pub fn num_or(&self, key: &str, default: f64) -> f64 {
        self.num(key).unwrap_or(default)
    }

    pub fn string(&self, key: &str) -> Option<&str> {
        self.props.get(key).and_then(Value::as_str)
    }

    pub fn flag(&self, key: &str) -> bool {
        self.props.get(key).and_then(Value::as_bool).unwrap_or(false)
    }

    pub fn set(&mut self, key: &str, value: impl Into<Value>) {
        self.props.insert(key.to_string(), value.into());
    }

    pub fn remove(&mut self, key: &str) {
        self.props.remove(key);
    }

    pub fn rotation(&self) -> f64 {
        self.base.rotation.unwrap_or(0.0)
    }

    /// Sets the rotation (degrees, normalised to `0..360`; `0` removes the field, as the web does).
    pub fn set_rotation(&mut self, degrees: f64) {
        let d = degrees.rem_euclid(360.0);
        self.base.rotation = if d == 0.0 { None } else { Some((d * 10.0).round() / 10.0) };
    }

    /// The vertices of a freehand stroke.
    pub fn points(&self) -> Vec<(f64, f64)> {
        self.props
            .get("points")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|p| {
                        let p = p.as_array()?;
                        Some((p.first()?.as_f64()?, p.get(1)?.as_f64()?))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn set_points(&mut self, points: &[(f64, f64)]) {
        self.props.insert("points".into(), Value::Array(points.iter().map(|p| json!([p.0, p.1])).collect()));
    }

    // -- Geometry -----------------------------------------------------------------------------------------------

    pub fn width(&self) -> f64 {
        self.num_or("width", 0.0)
    }

    pub fn height(&self) -> f64 {
        self.num_or("height", 0.0)
    }

    /// The bounding box, `bboxOf` of the web editor.
    pub fn bbox(&self) -> Rect {
        match self.kind() {
            Kind::Freehand => {
                let pts = self.points();
                if pts.is_empty() {
                    return Rect::new(self.base.x, self.base.y, 0.0, 0.0);
                }
                let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
                for p in &pts {
                    x0 = x0.min(p.0);
                    y0 = y0.min(p.1);
                    x1 = x1.max(p.0);
                    y1 = y1.max(p.1);
                }
                Rect::new(x0, y0, x1 - x0, y1 - y0)
            }
            Kind::StickyNote => Rect::new(self.base.x, self.base.y, 20.0, 20.0),
            _ => {
                let (w, h) = (self.width(), self.height());
                Rect::new(self.base.x.min(self.base.x + w), self.base.y.min(self.base.y + h), w.abs(), h.abs())
            }
        }
    }

    /// A point brought back into the element's unrotated frame.
    pub fn unrotate(&self, p: (f64, f64)) -> (f64, f64) {
        let rot = self.rotation();
        if rot == 0.0 || self.kind().is_segment() {
            return p;
        }
        rotate_about(p, self.bbox().center(), -rot)
    }

    /// Whether the page point `p` is on the element (`tolerance` extra points around it).
    pub fn hit(&self, p: (f64, f64), tolerance: f64) -> bool {
        let p = self.unrotate(p);
        match self.kind() {
            Kind::Freehand => {
                let pts = self.points();
                let reach = (self.num_or("strokeWidth", 2.0) / 2.0 + 3.0).max(4.0) + tolerance;
                match pts.len() {
                    0 => false,
                    1 => ((p.0 - pts[0].0).powi(2) + (p.1 - pts[0].1).powi(2)).sqrt() <= reach,
                    _ => pts.windows(2).any(|s| distance_to_segment(p, s[0], s[1]) <= reach),
                }
            }
            Kind::Line | Kind::Arrow => {
                let a = (self.base.x, self.base.y);
                let b = (self.base.x + self.width(), self.base.y + self.height());
                distance_to_segment(p, a, b) <= (self.num_or("strokeWidth", 2.0) / 2.0 + 4.0).max(5.0) + tolerance
            }
            Kind::Ellipse => {
                // Anywhere in the box, as on the web (a click inside an unfilled ellipse selects it).
                let b = self.bbox();
                Rect::new(b.x - 2.0 - tolerance, b.y - 2.0 - tolerance, b.w + 4.0 + 2.0 * tolerance, b.h + 4.0 + 2.0 * tolerance).contains(p)
            }
            _ => {
                let b = self.bbox();
                Rect::new(b.x - 2.0 - tolerance, b.y - 2.0 - tolerance, b.w + 4.0 + 2.0 * tolerance, b.h + 4.0 + 2.0 * tolerance).contains(p)
            }
        }
    }

    /// Moves the element by `(dx, dy)`.
    pub fn translate(&mut self, dx: f64, dy: f64) {
        if self.kind() == Kind::Freehand {
            let moved: Vec<(f64, f64)> = self.points().iter().map(|p| (p.0 + dx, p.1 + dy)).collect();
            self.set_points(&moved);
        } else {
            self.base.x += dx;
            self.base.y += dy;
        }
    }

    /// Moves the element so its bounding box starts at `(x, y)`.
    pub fn move_to(&mut self, x: f64, y: f64) {
        let b = self.bbox();
        self.translate(x - b.x, y - b.y);
    }

    /// Fits the element into `target` (a freehand stroke is scaled, a segment keeps its direction).
    pub fn set_bbox(&mut self, target: Rect) {
        match self.kind() {
            Kind::Freehand => {
                let b = self.bbox();
                let sx = if b.w > 0.0 { target.w / b.w } else { 1.0 };
                let sy = if b.h > 0.0 { target.h / b.h } else { 1.0 };
                let pts: Vec<(f64, f64)> = self.points().iter().map(|p| (target.x + (p.0 - b.x) * sx, target.y + (p.1 - b.y) * sy)).collect();
                self.set_points(&pts);
            }
            Kind::StickyNote => {
                self.base.x = target.x;
                self.base.y = target.y;
            }
            Kind::Line | Kind::Arrow => {
                let (sw, sh) = (self.width(), self.height());
                self.base.x = if sw >= 0.0 { target.x } else { target.x + target.w };
                self.base.y = if sh >= 0.0 { target.y } else { target.y + target.h };
                self.set("width", if sw >= 0.0 { target.w } else { -target.w });
                self.set("height", if sh >= 0.0 { target.h } else { -target.h });
            }
            _ => {
                self.base.x = target.x;
                self.base.y = target.y;
                self.set("width", target.w);
                self.set("height", target.h);
            }
        }
    }

    /// Where the resize handles of the element sit (page coordinates, rotation applied).
    pub fn handle_points(&self) -> Vec<(Handle, (f64, f64))> {
        let kind = self.kind();
        if kind.is_segment() {
            return vec![(Handle::Start, (self.base.x, self.base.y)), (Handle::End, (self.base.x + self.width(), self.base.y + self.height()))];
        }
        if !kind.is_boxed() {
            return Vec::new();
        }
        let b = self.bbox();
        let c = b.center();
        let rot = self.rotation();
        [
            (Handle::Nw, (b.x, b.y)),
            (Handle::N, (c.0, b.y)),
            (Handle::Ne, (b.x + b.w, b.y)),
            (Handle::E, (b.x + b.w, c.1)),
            (Handle::Se, (b.x + b.w, b.y + b.h)),
            (Handle::S, (c.0, b.y + b.h)),
            (Handle::Sw, (b.x, b.y + b.h)),
            (Handle::W, (b.x, c.1)),
        ]
        .into_iter()
        .map(|(h, p)| (h, rotate_about(p, c, rot)))
        .collect()
    }

    /// The handle under `p`, if any (`radius` in points).
    pub fn hit_handle(&self, p: (f64, f64), radius: f64) -> Option<Handle> {
        self.handle_points().into_iter().find(|(_, hp)| ((p.0 - hp.0).powi(2) + (p.1 - hp.1).powi(2)).sqrt() <= radius).map(|(h, _)| h)
    }

    /// The element resized by dragging `handle` to `p`, from `self` as it was when the drag began. A rotated element
    /// is resized in its own frame; `keep_ratio` (Shift on a corner) keeps its ratio.
    pub fn resized(&self, handle: Handle, p: (f64, f64), keep_ratio: bool) -> Annotation {
        let mut out = self.clone();
        let kind = self.kind();
        if kind.is_segment() {
            let (x1, y1) = (self.base.x + self.width(), self.base.y + self.height());
            match handle {
                Handle::Start => {
                    out.base.x = p.0;
                    out.base.y = p.1;
                    out.set("width", x1 - p.0);
                    out.set("height", y1 - p.1);
                }
                Handle::End => {
                    out.set("width", p.0 - self.base.x);
                    out.set("height", p.1 - self.base.y);
                }
                _ => {}
            }
            return out;
        }
        if !kind.is_boxed() {
            return out;
        }
        let b = self.bbox();
        let rot = self.rotation();
        // The pointer in the element's own (unrotated) frame, around the ORIGINAL centre.
        let lp = rotate_about(p, b.center(), -rot);
        let (mut x0, mut y0, mut x1, mut y1) = (b.x, b.y, b.x + b.w, b.y + b.h);
        let min = 8.0;
        if matches!(handle, Handle::E | Handle::Ne | Handle::Se) {
            x1 = lp.0.max(x0 + min);
        }
        if matches!(handle, Handle::W | Handle::Nw | Handle::Sw) {
            x0 = lp.0.min(x1 - min);
        }
        if matches!(handle, Handle::S | Handle::Se | Handle::Sw) {
            y1 = lp.1.max(y0 + min);
        }
        if matches!(handle, Handle::N | Handle::Ne | Handle::Nw) {
            y0 = lp.1.min(y1 - min);
        }
        if keep_ratio && matches!(handle, Handle::Ne | Handle::Nw | Handle::Se | Handle::Sw) && b.w > 0.0 && b.h > 0.0 {
            let ratio = b.w / b.h;
            let (mut nw, mut nh) = (x1 - x0, y1 - y0);
            if nw / nh > ratio {
                nw = nh * ratio;
            } else {
                nh = nw / ratio;
            }
            if matches!(handle, Handle::Nw | Handle::Sw) {
                x0 = x1 - nw;
            } else {
                x1 = x0 + nw;
            }
            if matches!(handle, Handle::Nw | Handle::Ne) {
                y0 = y1 - nh;
            } else {
                y1 = y0 + nh;
            }
        }
        out.set_bbox(Rect::new(x0, y0, x1 - x0, y1 - y0));
        out
    }

    /// Remaps the element for a +90 degrees clockwise rotation of its page: it stays glued to the content. `old_h` is
    /// the DISPLAYED height of the page before the rotation (`remapAnnotations90` of the web editor).
    pub fn remap_page_rotation(&mut self, old_h: f64) {
        match self.kind() {
            Kind::Freehand => {
                let pts: Vec<(f64, f64)> = self.points().iter().map(|p| (old_h - p.1, p.0)).collect();
                self.set_points(&pts);
                self.base.x = 0.0;
                self.base.y = 0.0;
            }
            Kind::Line | Kind::Arrow => {
                let (x, y, w, h) = (self.base.x, self.base.y, self.width(), self.height());
                let p1 = (old_h - y, x);
                let p2 = (old_h - (y + h), x + w);
                self.base.x = p1.0;
                self.base.y = p1.1;
                self.set("width", p2.0 - p1.0);
                self.set("height", p2.1 - p1.1);
            }
            _ => {
                let w = self.props.get("width").and_then(Value::as_f64).unwrap_or(20.0);
                let h = self.props.get("height").and_then(Value::as_f64).unwrap_or(20.0);
                let (cx, cy) = (self.base.x + w / 2.0, self.base.y + h / 2.0);
                let (ncx, ncy) = (old_h - cy, cx);
                self.base.x = ncx - w / 2.0;
                self.base.y = ncy - h / 2.0;
                let r = (self.rotation() + 90.0).rem_euclid(360.0);
                self.base.rotation = if r == 0.0 { None } else { Some(r) };
            }
        }
    }

    // -- Constructors with the web editor's defaults --------------------------------------------------------------

    /// A text box (`tool: text`).
    #[allow(clippy::too_many_arguments)]
    pub fn new_text(id: &str, page: u32, x: f64, y: f64, content: &str, font_size: f64, font_family: &str, color: &str, now: &str) -> Annotation {
        Annotation::new(
            id,
            "text",
            page,
            x,
            y,
            now,
            json!({
                "width": 220.0, "height": (font_size * 1.6).max(40.0), "content": content, "fontSize": font_size,
                "fontFamily": font_family, "color": color, "bold": false, "italic": false, "align": "left"
            }),
        )
    }

    /// A highlight, underline or strikethrough over a box.
    pub fn new_markup(id: &str, kind: &str, page: u32, rect: Rect, color: &str, now: &str) -> Annotation {
        Annotation::new(id, kind, page, rect.x, rect.y, now, json!({ "width": rect.w, "height": rect.h, "color": color, "opacity": 0.4 }))
    }

    #[allow(clippy::too_many_arguments)]
    /// A rectangle, ellipse, line or arrow. For a segment `w` and `h` are signed (the end minus the start).
    pub fn new_shape(id: &str, kind: &str, page: u32, x: f64, y: f64, w: f64, h: f64, stroke: &str, now: &str) -> Annotation {
        Annotation::new(id, kind, page, x, y, now, json!({ "width": w, "height": h, "strokeColor": stroke, "strokeWidth": 2.0, "fillOpacity": 0.1, "opacity": 1.0 }))
    }

    /// A freehand ink stroke.
    pub fn new_freehand(id: &str, page: u32, points: &[(f64, f64)], color: &str, stroke_width: f64, now: &str) -> Annotation {
        let mut a = Annotation::new(id, "freehand", page, 0.0, 0.0, now, json!({ "color": color, "strokeWidth": stroke_width, "opacity": 1.0 }));
        a.set_points(points);
        a
    }

    /// A stamp (`stamp_type`: `approved`, `draft`, ..., or `custom` with a label).
    pub fn new_stamp(id: &str, page: u32, x: f64, y: f64, stamp_type: &str, custom: Option<(&str, &str)>, now: &str) -> Annotation {
        let mut a = Annotation::new(id, "stamp", page, x, y, now, json!({ "stampType": stamp_type, "width": 160.0, "height": 40.0, "opacity": 1.0 }));
        if let Some((label, color)) = custom {
            a.set("customLabel", label);
            a.set("color", color);
        }
        a
    }

    #[allow(clippy::too_many_arguments)]
    /// A signature drawn as an SVG path (`M x,y L x,y ...`) of the signature pad.
    pub fn new_signature(id: &str, page: u32, x: f64, y: f64, w: f64, h: f64, path: &str, color: &str, now: &str) -> Annotation {
        Annotation::new(id, "signature", page, x, y, now, json!({ "signatureData": path, "width": w, "height": h, "color": color }))
    }

    /// A sticky note.
    pub fn new_sticky(id: &str, page: u32, x: f64, y: f64, now: &str) -> Annotation {
        Annotation::new(id, "sticky-note", page, x, y, now, json!({ "content": "", "color": "#ffff88", "isOpen": true }))
    }
}

/// The points of an `M`/`L` SVG path (the signature pad's format), in order.
pub fn parse_svg_path(d: &str) -> Vec<Vec<(f64, f64)>> {
    let mut strokes: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cmd = 'M';
    let mut nums: Vec<f64> = Vec::new();
    let flush = |cmd: char, nums: &mut Vec<f64>, strokes: &mut Vec<Vec<(f64, f64)>>| {
        for (i, pair) in nums.chunks(2).filter(|c| c.len() == 2).enumerate() {
            let pt = (pair[0], pair[1]);
            if cmd.eq_ignore_ascii_case(&'m') && i == 0 {
                strokes.push(vec![pt]);
            } else if let Some(s) = strokes.last_mut() {
                s.push(pt);
            } else {
                strokes.push(vec![pt]);
            }
        }
        nums.clear();
    };
    let mut token = String::new();
    let push_token = |token: &mut String, nums: &mut Vec<f64>| {
        if let Ok(v) = token.parse::<f64>() {
            nums.push(v);
        }
        token.clear();
    };
    for ch in d.chars() {
        if ch.is_ascii_alphabetic() && !matches!(ch, 'e' | 'E') {
            push_token(&mut token, &mut nums);
            flush(cmd, &mut nums, &mut strokes);
            cmd = ch;
        } else if ch == ',' || ch.is_whitespace() {
            push_token(&mut token, &mut nums);
        } else if ch == '-' && !token.is_empty() && !token.ends_with(['e', 'E']) {
            push_token(&mut token, &mut nums);
            token.push(ch);
        } else {
            token.push(ch);
        }
    }
    push_token(&mut token, &mut nums);
    flush(cmd, &mut nums, &mut strokes);
    strokes
}

/// The bounds of an SVG path (`svgPathBounds` of the web editor: at least 1 x 1).
pub fn svg_path_bounds(d: &str) -> Option<Rect> {
    let strokes = parse_svg_path(d);
    let mut it = strokes.iter().flatten();
    let first = it.next()?;
    let (mut x0, mut y0, mut x1, mut y1) = (first.0, first.1, first.0, first.1);
    for p in it {
        x0 = x0.min(p.0);
        y0 = y0.min(p.1);
        x1 = x1.max(p.0);
        y1 = y1.max(p.1);
    }
    Some(Rect::new(x0, y0, (x1 - x0).max(1.0), (y1 - y0).max(1.0)))
}

/// Turns the strokes drawn in a signature pad into the SVG path the web stores (`M x,y L x,y ...`, one decimal).
pub fn strokes_to_svg_path(strokes: &[Vec<(f64, f64)>]) -> String {
    let mut out = String::new();
    for s in strokes.iter().filter(|s| !s.is_empty()) {
        for (i, p) in s.iter().enumerate() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(&format!("{}{:.1},{:.1}", if i == 0 { 'M' } else { 'L' }, p.0, p.1));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape(kind: &str, x: f64, y: f64, w: f64, h: f64) -> Annotation {
        Annotation::new_shape("a", kind, 1, x, y, w, h, "#ff0000", "2026-01-01T00:00:00.000Z")
    }

    #[test]
    fn the_web_json_round_trips_with_unknown_fields() {
        let src = json!({
            "id": "t1", "type": "text", "page": 1, "x": 10, "y": 20, "width": 200, "height": 40, "content": "Hello",
            "fontSize": 14, "fontFamily": "Helvetica", "color": "#000", "bold": false, "italic": true, "align": "left",
            "createdAt": "2026-01-01T00:00:00Z", "futureField": { "nested": [1, 2, 3] }
        });
        let a = Annotation::from_value(src.clone()).expect("parses");
        assert_eq!(a.kind(), Kind::Text);
        assert_eq!(a.string("content"), Some("Hello"));
        assert_eq!(a.base.x, 10.0);
        let back = a.to_value();
        assert_eq!(back["futureField"], src["futureField"]);
        assert_eq!(back["type"], json!("text"));
        assert_eq!(back["createdAt"], src["createdAt"]);
        assert_eq!(back["width"].as_f64(), Some(200.0));
        // The base fields are not duplicated in the props.
        assert!(!a.props.contains_key("x") && !a.props.contains_key("id"));
    }

    #[test]
    fn an_unknown_type_is_carried_untouched() {
        let src = json!({ "id": "z", "type": "hologram", "page": 2, "x": 1, "y": 2, "spin": 7 });
        let a = Annotation::from_value(src).expect("parses");
        assert_eq!(a.kind(), Kind::Other);
        assert_eq!(a.to_value()["spin"], json!(7));
        assert_eq!(a.to_value()["type"], json!("hologram"));
    }

    #[test]
    fn a_float_page_number_is_read() {
        let a = Annotation::from_value(json!({ "id": "p", "type": "rect", "page": 3.0, "x": 0, "y": 0 })).expect("parses");
        assert_eq!(a.base.page, 3);
    }

    #[test]
    fn a_box_is_hit_with_its_margin_and_a_rotated_box_in_its_frame() {
        let r = shape("rect", 100.0, 100.0, 100.0, 20.0);
        assert!(r.hit((150.0, 110.0), 0.0));
        assert!(r.hit((98.5, 110.0), 0.0));
        assert!(!r.hit((90.0, 110.0), 0.0));
        let mut rot = r.clone();
        rot.set_rotation(90.0);
        // Rotated 90 degrees around (150, 110): the long side is vertical.
        assert!(rot.hit((150.0, 150.0), 0.0));
        assert!(!rot.hit((195.0, 110.0), 0.0));
    }

    #[test]
    fn a_line_is_hit_near_the_segment_only() {
        let l = shape("line", 0.0, 0.0, 100.0, 100.0);
        assert!(l.hit((50.0, 52.0), 0.0));
        assert!(!l.hit((80.0, 20.0), 0.0));
        let reversed = shape("arrow", 100.0, 100.0, -100.0, -100.0);
        assert!(reversed.hit((50.0, 50.0), 0.0));
    }

    #[test]
    fn a_freehand_stroke_is_hit_along_its_path() {
        let f = Annotation::new_freehand("f", 1, &[(0.0, 0.0), (100.0, 0.0), (100.0, 100.0)], "#000", 2.0, "");
        assert!(f.hit((50.0, 2.0), 0.0));
        assert!(f.hit((99.0, 60.0), 0.0));
        assert!(!f.hit((20.0, 60.0), 0.0), "inside the bounding box but away from the ink");
        assert_eq!(f.bbox(), Rect::new(0.0, 0.0, 100.0, 100.0));
    }

    #[test]
    fn translate_moves_ink_by_its_points_and_boxes_by_x_y() {
        let mut f = Annotation::new_freehand("f", 1, &[(0.0, 0.0), (10.0, 10.0)], "#000", 2.0, "");
        f.translate(5.0, -2.0);
        assert_eq!(f.points(), vec![(5.0, -2.0), (15.0, 8.0)]);
        assert_eq!((f.base.x, f.base.y), (0.0, 0.0));
        let mut r = shape("rect", 1.0, 2.0, 3.0, 4.0);
        r.translate(10.0, 10.0);
        assert_eq!((r.base.x, r.base.y), (11.0, 12.0));
    }

    #[test]
    fn handles_resize_a_box_and_keep_the_ratio_on_demand() {
        let r = shape("rect", 100.0, 100.0, 100.0, 50.0);
        assert_eq!(r.handle_points().len(), 8);
        assert_eq!(r.hit_handle((200.0, 150.0), 4.0), Some(Handle::Se));
        let grown = r.resized(Handle::Se, (300.0, 250.0), false);
        assert_eq!((grown.width(), grown.height()), (200.0, 150.0));
        let nw = r.resized(Handle::Nw, (50.0, 50.0), false);
        assert_eq!((nw.base.x, nw.base.y, nw.width(), nw.height()), (50.0, 50.0, 150.0, 100.0));
        let kept = r.resized(Handle::Se, (300.0, 150.0), true);
        assert!((kept.width() / kept.height() - 2.0).abs() < 1e-9);
        // Never collapses below 8 points.
        let tiny = r.resized(Handle::E, (0.0, 0.0), false);
        assert_eq!(tiny.width(), 8.0);
    }

    #[test]
    fn a_segment_is_resized_by_its_end_points() {
        let l = shape("line", 10.0, 10.0, 40.0, 40.0);
        let h = l.handle_points();
        assert_eq!(h.len(), 2);
        let moved = l.resized(Handle::End, (100.0, 20.0), false);
        assert_eq!((moved.width(), moved.height()), (90.0, 10.0));
        let start = l.resized(Handle::Start, (0.0, 0.0), false);
        assert_eq!((start.base.x, start.width(), start.height()), (0.0, 50.0, 50.0));
    }

    #[test]
    fn freehand_scales_into_a_new_box() {
        let mut f = Annotation::new_freehand("f", 1, &[(0.0, 0.0), (10.0, 20.0)], "#000", 2.0, "");
        f.set_bbox(Rect::new(100.0, 100.0, 20.0, 40.0));
        assert_eq!(f.points(), vec![(100.0, 100.0), (120.0, 140.0)]);
    }

    #[test]
    fn a_page_rotation_remaps_the_elements_like_the_web() {
        // A box at (10, 20) of 30 x 10 on a page 100 high: its centre (25, 25) becomes (75, 25), so its origin (60, 20).
        let mut r = shape("rect", 10.0, 20.0, 30.0, 10.0);
        r.remap_page_rotation(100.0);
        assert_eq!((r.base.x, r.base.y), (60.0, 20.0));
        assert_eq!(r.rotation(), 90.0);
        let mut l = shape("line", 10.0, 20.0, 30.0, 10.0);
        l.remap_page_rotation(100.0);
        assert_eq!((l.base.x, l.base.y, l.width(), l.height()), (80.0, 10.0, -10.0, 30.0));
        let mut f = Annotation::new_freehand("f", 1, &[(10.0, 20.0)], "#000", 2.0, "");
        f.remap_page_rotation(100.0);
        assert_eq!(f.points(), vec![(80.0, 10.0)]);
        // Four quarter turns bring a box back (the rotation field is dropped at 0).
        let mut b = shape("rect", 10.0, 20.0, 30.0, 10.0);
        for h in [100.0, 100.0, 100.0, 100.0] {
            b.remap_page_rotation(h);
        }
        assert_eq!(b.rotation(), 0.0);
        assert!(b.base.rotation.is_none());
    }

    #[test]
    fn the_signature_pad_path_parses_and_serialises() {
        let strokes = vec![vec![(0.0, 0.0), (10.5, 5.0)], vec![(20.0, 20.0), (30.0, 25.0)]];
        let d = strokes_to_svg_path(&strokes);
        assert_eq!(d, "M0.0,0.0 L10.5,5.0 M20.0,20.0 L30.0,25.0");
        assert_eq!(parse_svg_path(&d), strokes);
        assert_eq!(svg_path_bounds(&d), Some(Rect::new(0.0, 0.0, 30.0, 25.0)));
        assert_eq!(svg_path_bounds(""), None);
        assert_eq!(parse_svg_path("M1,2 L-3,-4"), vec![vec![(1.0, 2.0), (-3.0, -4.0)]]);
    }

    #[test]
    fn rects_intersect_and_union() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert!(a.intersects(&Rect::new(5.0, 5.0, 10.0, 10.0)));
        assert!(!a.intersects(&Rect::new(10.0, 0.0, 5.0, 5.0)));
        assert_eq!(a.union(&Rect::new(20.0, 20.0, 5.0, 5.0)), Rect::new(0.0, 0.0, 25.0, 25.0));
        assert_eq!(Rect::from_corners((10.0, 10.0), (0.0, 4.0)), Rect::new(0.0, 4.0, 10.0, 6.0));
    }
}
