//! Geometry of the stage: a layer's size, its local <-> world transform, hit-testing and the selection
//! handles (ported from `kf*` of `web/src/keyframe/editor/engine.ts`).

use crate::engine::{interpolate_num, interpolate_str};
use crate::layer::{ColorKey, Layer, NumKey, Prop};

/// A point.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

/// The value of an optional numeric property at `frame`, or `def`.
pub fn kf_num(prop: Option<&Prop<f64>>, frame: f64, def: f64) -> f64 {
    prop.map_or(def, |p| interpolate_num(p, frame))
}

/// A layer's numeric property at `frame`.
pub fn num_at(layer: &Layer, key: NumKey, frame: f64) -> f64 {
    let def = match key {
        NumKey::ScaleX | NumKey::ScaleY => 1.0,
        NumKey::Opacity => 100.0,
        _ => 0.0,
    };
    kf_num(layer.properties.num(key), frame, def)
}

/// A layer's colour property at `frame`.
pub fn color_at(layer: &Layer, key: ColorKey, frame: f64) -> Option<String> {
    layer.properties.color(key).map(|p| interpolate_str(p, frame))
}

/// The size of a layer in its own coordinates (text is estimated from its length, as the web does).
pub fn layer_size(layer: &Layer, frame: f64) -> (f64, f64) {
    if layer.data_str("type") == Some("text") {
        let fs = kf_num(layer.properties.font_size.as_ref(), frame, layer.data_num("fontSize").unwrap_or(32.0));
        let chars = layer.data_str("content").map_or(4, |c| c.chars().count()) as f64;
        return ((chars * fs * 0.55).max(20.0), fs * 1.25);
    }
    (layer.data_num("width").unwrap_or(100.0), layer.data_num("height").unwrap_or(100.0))
}

/// local `(lx, ly)` -> world, following `T(p) R S T(-a)`.
pub fn local_to_world(layer: &Layer, frame: f64, lx: f64, ly: f64) -> Pt {
    let px = num_at(layer, NumKey::PositionX, frame);
    let py = num_at(layer, NumKey::PositionY, frame);
    let rot = num_at(layer, NumKey::Rotation, frame).to_radians();
    let sx = num_at(layer, NumKey::ScaleX, frame);
    let sy = num_at(layer, NumKey::ScaleY, frame);
    let ax = num_at(layer, NumKey::AnchorX, frame);
    let ay = num_at(layer, NumKey::AnchorY, frame);
    let (x, y) = ((lx - ax) * sx, (ly - ay) * sy);
    let (c, s) = (rot.cos(), rot.sin());
    Pt { x: px + (c * x - s * y), y: py + (s * x + c * y) }
}

/// world -> local, the inverse of [`local_to_world`].
pub fn world_to_local(layer: &Layer, frame: f64, wx: f64, wy: f64) -> Pt {
    let px = num_at(layer, NumKey::PositionX, frame);
    let py = num_at(layer, NumKey::PositionY, frame);
    let rot = num_at(layer, NumKey::Rotation, frame).to_radians();
    let nz = |v: f64| if v == 0.0 { 1e-6 } else { v };
    let sx = nz(num_at(layer, NumKey::ScaleX, frame));
    let sy = nz(num_at(layer, NumKey::ScaleY, frame));
    let ax = num_at(layer, NumKey::AnchorX, frame);
    let ay = num_at(layer, NumKey::AnchorY, frame);
    let (x, y) = (wx - px, wy - py);
    let (c, s) = ((-rot).cos(), (-rot).sin());
    let (x, y) = (c * x - s * y, s * x + c * y);
    Pt { x: x / sx + ax, y: y / sy + ay }
}

/// Whether the world point is inside the layer's box.
pub fn hit_layer(layer: &Layer, frame: f64, wx: f64, wy: f64) -> bool {
    let (w, h) = layer_size(layer, frame);
    let p = world_to_local(layer, frame, wx, wy);
    p.x >= 0.0 && p.x <= w && p.y >= 0.0 && p.y <= h
}

/// The topmost visible, unlocked layer under the world point.
pub fn pick<'a>(layers: &'a [Layer], frame: f64, wx: f64, wy: f64) -> Option<&'a Layer> {
    layers.iter().find(|l| l.active_at(frame) && !l.locked && hit_layer(l, frame, wx, wy))
}

/// The resize handle opposite to each of the 8 handles (nw, n, ne, e, se, s, sw, w).
pub const OPPOSITE: [usize; 8] = [4, 5, 6, 7, 0, 1, 2, 3];

/// The 8 handles in local coordinates, in the order nw, n, ne, e, se, s, sw, w.
pub fn handle_locals(w: f64, h: f64) -> [(f64, f64); 8] {
    [(0.0, 0.0), (w / 2.0, 0.0), (w, 0.0), (w, h / 2.0), (w, h), (w / 2.0, h), (0.0, h), (0.0, h / 2.0)]
}

/// The index of the rotation handle (after the 8 resize handles).
pub const ROTATE_HANDLE: usize = 8;

/// The distance of the rotation handle above the top edge, in screen pixels.
pub const ROTATE_OFFSET_PX: f64 = 24.0;

/// The world position of handle `i` (`0..8` resize, [`ROTATE_HANDLE`] rotation; `zoom` converts the rotation
/// handle's pixel offset to world units).
pub fn handle_world(layer: &Layer, frame: f64, i: usize, zoom: f64) -> Pt {
    let (w, h) = layer_size(layer, frame);
    if i == ROTATE_HANDLE {
        let sy = num_at(layer, NumKey::ScaleY, frame);
        let off = ROTATE_OFFSET_PX / zoom.max(1e-6) / if sy == 0.0 { 1.0 } else { sy.abs() };
        return local_to_world(layer, frame, w / 2.0, -off);
    }
    let (lx, ly) = handle_locals(w, h)[i];
    local_to_world(layer, frame, lx, ly)
}

/// The handle under the world point (`tol` in world units).
pub fn hit_handle(layer: &Layer, frame: f64, wx: f64, wy: f64, tol: f64, zoom: f64) -> Option<usize> {
    (0..=ROTATE_HANDLE).find(|&i| {
        let p = handle_world(layer, frame, i, zoom);
        (p.x - wx).hypot(p.y - wy) <= tol
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layer::{Layer, Prop, Properties};
    use serde_json::json;

    pub(crate) fn rect_layer() -> Layer {
        Layer {
            id: "l".into(),
            kind: "shape".into(),
            name: "R".into(),
            parent_id: None,
            in_point: 0.0,
            out_point: 100.0,
            solo: false,
            locked: false,
            visible: true,
            blend_mode: "normal".into(),
            data: json!({ "type": "shape", "shape": "rect", "width": 100, "height": 50 }),
            effects: vec![],
            properties: Properties { position_x: Prop::constant(200.0), position_y: Prop::constant(100.0), ..Properties::default() },
            extra: Default::default(),
        }
    }

    #[test]
    fn local_and_world_are_inverse_with_rotation_and_scale() {
        let mut l = rect_layer();
        l.properties.rotation = Prop::constant(30.0);
        l.properties.scale_x = Prop::constant(2.0);
        l.properties.anchor_x = Prop::constant(10.0);
        let w = local_to_world(&l, 0.0, 40.0, 20.0);
        let back = world_to_local(&l, 0.0, w.x, w.y);
        assert!((back.x - 40.0).abs() < 1e-9 && (back.y - 20.0).abs() < 1e-9);
    }

    #[test]
    fn hit_testing_follows_the_box() {
        let l = rect_layer();
        assert!(hit_layer(&l, 0.0, 250.0, 120.0));
        assert!(!hit_layer(&l, 0.0, 199.0, 120.0));
        assert!(!hit_layer(&l, 0.0, 250.0, 151.0));
        let layers = vec![l];
        assert!(pick(&layers, 0.0, 250.0, 120.0).is_some());
        assert!(pick(&layers, 100.0, 250.0, 120.0).is_none(), "past the out point");
    }

    #[test]
    fn handles_sit_on_the_corners_and_the_rotation_handle_above() {
        let l = rect_layer();
        let se = handle_world(&l, 0.0, 4, 1.0);
        assert_eq!((se.x, se.y), (300.0, 150.0));
        let rot = handle_world(&l, 0.0, ROTATE_HANDLE, 1.0);
        assert_eq!((rot.x, rot.y), (250.0, 100.0 - ROTATE_OFFSET_PX));
        assert_eq!(hit_handle(&l, 0.0, 301.0, 151.0, 5.0, 1.0), Some(4));
        assert_eq!(hit_handle(&l, 0.0, 250.0, 125.0, 5.0, 1.0), None);
    }

    #[test]
    fn text_is_sized_from_its_length_and_font() {
        let mut l = rect_layer();
        l.data = json!({ "type": "text", "content": "Hello", "fontSize": 40 });
        let (w, h) = layer_size(&l, 0.0);
        assert!((w - 5.0 * 40.0 * 0.55).abs() < 1e-9 && (h - 50.0).abs() < 1e-9);
    }
}
