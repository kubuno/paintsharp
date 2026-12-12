//! Draws a frame of the animation on a [`Surface`] (ported from `SceneRenderer` of the web editor): the
//! background, the visible layers with their transforms, the onion-skin ghosts and the selection overlay.
//!
//! The surface is the portable drawing abstraction every client implements (the Windows window's canvas, a
//! software rasteriser in the tests...). Coordinates are the composition's pixels; the caller sets the
//! base transform (zoom and pan) before calling.

use crate::color::{parse_color, Rgba};
use crate::layer::{ColorKey, Layer, NumKey};
use crate::model::AnimData;
use crate::scene::{color_at, handle_world, layer_size, local_to_world, num_at, ROTATE_HANDLE};

/// Horizontal alignment of text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// What a client must draw. The state (transform, alpha) is saved and restored as a stack.
pub trait Surface {
    fn save(&mut self);
    fn restore(&mut self);
    fn translate(&mut self, dx: f64, dy: f64);
    /// Rotates by `radians` (clockwise on screen).
    fn rotate(&mut self, radians: f64);
    fn scale(&mut self, sx: f64, sy: f64);
    /// Multiplies the opacity of everything drawn next.
    fn mul_alpha(&mut self, a: f64);
    /// Fills a rectangle (rounded when `radius > 0`).
    fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64, color: Rgba);
    /// Strokes a rectangle outline, `width` thick in the current units.
    fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64, radius: f64, color: Rgba, width: f64);
    fn fill_ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, color: Rgba);
    fn stroke_ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, color: Rgba, width: f64);
    /// One line of text with its top-left (or top-centre / top-right per `align`) at `(x, y)`.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, text: &str, x: f64, y: f64, size: f64, weight: u32, family: &str, align: TextAlign, color: Rgba);
    /// A polyline, optionally closed and dashed `(dash, gap)`.
    fn polyline(&mut self, points: &[(f64, f64)], closed: bool, color: Rgba, width: f64, dash: Option<(f64, f64)>);
    /// What stands for a layer the engine cannot draw (an embedded cel or an image): a hatched box with its label.
    fn placeholder(&mut self, w: f64, h: f64, label: &str);
}

/// What to draw besides the layers.
#[derive(Debug, Clone, Default)]
pub struct RenderOptions {
    /// The id of the selected layer (selection frame and handles).
    pub selected: Option<String>,
    /// The frames shown as ghosts (onion skin).
    pub onion_frames: Vec<f64>,
    /// The view zoom, so the overlay keeps a constant pixel size (1.0 = none).
    pub zoom: f64,
    /// Draw the background rectangle (`width` x `height` filled with `background`).
    pub background: Option<(f64, f64, String)>,
    /// Draw the selection overlay.
    pub overlay: bool,
}

/// Opacity of the onion-skin ghosts.
pub const ONION_ALPHA: f64 = 0.22;

/// The selection colour.
pub const SELECTION: Rgba = Rgba::rgb(0x4a, 0x90, 0xe8);

/// Draws `frame` of `anim`.
pub fn render<S: Surface + ?Sized>(s: &mut S, anim: &AnimData, frame: f64, opts: &RenderOptions) {
    if let Some((w, h, bg)) = &opts.background {
        s.fill_rect(0.0, 0.0, *w, *h, 0.0, parse_color(bg).unwrap_or(Rgba::rgb(0x1a, 0x1a, 0x2e)));
    }
    for &of in &opts.onion_frames {
        if of == frame || of < 0.0 {
            continue;
        }
        s.save();
        s.mul_alpha(ONION_ALPHA);
        for layer in anim.layers.iter().rev().filter(|l| l.active_at(of)) {
            draw_layer(s, layer, of);
        }
        s.restore();
    }
    for layer in anim.layers.iter().rev().filter(|l| l.active_at(frame)) {
        draw_layer(s, layer, frame);
    }
    if opts.overlay {
        if let Some(id) = &opts.selected {
            if let Some(layer) = anim.layers.iter().find(|l| &l.id == id && l.active_at(frame)) {
                draw_selection(s, layer, frame, opts.zoom.max(1e-6));
            }
        }
    }
}

fn draw_layer<S: Surface + ?Sized>(s: &mut S, layer: &Layer, frame: f64) {
    s.save();
    let n = |k: NumKey| num_at(layer, k, frame);
    s.mul_alpha(n(NumKey::Opacity) / 100.0);
    s.translate(n(NumKey::PositionX), n(NumKey::PositionY));
    s.rotate(n(NumKey::Rotation).to_radians());
    s.scale(n(NumKey::ScaleX), n(NumKey::ScaleY));
    s.translate(-n(NumKey::AnchorX), -n(NumKey::AnchorY));
    draw_content(s, layer, frame);
    s.restore();
}

fn draw_content<S: Surface + ?Sized>(s: &mut S, layer: &Layer, frame: f64) {
    let (w, h) = (layer.data_num("width").unwrap_or(100.0), layer.data_num("height").unwrap_or(100.0));
    let fill = color_at(layer, ColorKey::Fill, frame).unwrap_or_else(|| "#ffffff".into());
    let fill = parse_color(&fill).unwrap_or(Rgba::rgb(255, 255, 255));
    match layer.data_str("type").unwrap_or("") {
        kind @ ("solid" | "shape") => {
            let sw = layer.properties.stroke_width.as_ref().map_or(0.0, |p| crate::engine::interpolate_num(p, frame));
            let stroke = color_at(layer, ColorKey::Stroke, frame).and_then(|c| parse_color(&c));
            let shape = layer.data_str("shape").unwrap_or("rect");
            if kind == "shape" && shape == "ellipse" {
                s.fill_ellipse(w / 2.0, h / 2.0, w / 2.0, h / 2.0, fill);
                if let Some(c) = stroke.filter(|_| sw > 0.0) {
                    s.stroke_ellipse(w / 2.0, h / 2.0, w / 2.0, h / 2.0, c, sw);
                }
            } else if kind == "shape" && shape != "rect" {
                // A free path (`shape: "path"`) is drawn as a placeholder until the path engine exists.
                s.placeholder(w, h, "path");
            } else {
                let r = if kind == "shape" { layer.data_num("cornerRadius").unwrap_or(0.0) } else { 0.0 };
                s.fill_rect(0.0, 0.0, w, h, r, fill);
                if let Some(c) = stroke.filter(|_| sw > 0.0) {
                    s.stroke_rect(0.0, 0.0, w, h, r, c, sw);
                }
            }
        }
        "text" => {
            let size = layer.properties.font_size.as_ref().map_or_else(|| layer.data_num("fontSize").unwrap_or(32.0), |p| crate::engine::interpolate_num(p, frame));
            let weight = layer.data_num("fontWeight").unwrap_or(400.0) as u32;
            let family = layer.data_str("fontFamily").unwrap_or("Segoe UI");
            let align = match layer.data_str("textAlign") {
                Some("center") => TextAlign::Center,
                Some("right") => TextAlign::Right,
                _ => TextAlign::Left,
            };
            s.text(layer.data_str("content").unwrap_or(""), 0.0, 0.0, size, weight, family, align, fill);
        }
        "paint" => s.placeholder(w, h, "cel"),
        "image" => s.placeholder(w, h, "image"),
        "vector" => s.placeholder(w, h, "vector"),
        _ => {}
    }
}

/// Draws the selection overlay of one layer: its box, the rotation stem and the 9 handles (constant pixel size at `zoom`).
pub fn draw_selection<S: Surface + ?Sized>(s: &mut S, layer: &Layer, frame: f64, zoom: f64) {
    let (w, h) = layer_size(layer, frame);
    let corners: Vec<(f64, f64)> =
        [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].iter().map(|&(lx, ly)| local_to_world(layer, frame, lx, ly)).map(|p| (p.x, p.y)).collect();
    let line = 1.5 / zoom;
    s.polyline(&corners, true, SELECTION, line, Some((5.0 / zoom, 3.0 / zoom)));
    // The stem of the rotation handle.
    let top = handle_world(layer, frame, 1, zoom);
    let rot = handle_world(layer, frame, ROTATE_HANDLE, zoom);
    s.polyline(&[(top.x, top.y), (rot.x, rot.y)], false, SELECTION, line, None);
    for i in 0..=ROTATE_HANDLE {
        let p = handle_world(layer, frame, i, zoom);
        let r = 4.0 / zoom;
        if i == ROTATE_HANDLE {
            s.fill_ellipse(p.x, p.y, r + 0.5 / zoom, r + 0.5 / zoom, Rgba::rgb(255, 255, 255));
            s.stroke_ellipse(p.x, p.y, r + 0.5 / zoom, r + 0.5 / zoom, SELECTION, line);
        } else {
            s.fill_rect(p.x - r, p.y - r, 2.0 * r, 2.0 * r, 0.0, Rgba::rgb(255, 255, 255));
            s.stroke_rect(p.x - r, p.y - r, 2.0 * r, 2.0 * r, 0.0, SELECTION, line);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::layer::Prop;
    use crate::scene::tests::rect_layer;

    /// Records the calls, with the translation accumulated (no rotation in these tests).
    #[derive(Default)]
    pub struct Rec {
        pub calls: Vec<String>,
        tx: Vec<(f64, f64, f64)>,
        cur: (f64, f64, f64),
    }

    impl Surface for Rec {
        fn save(&mut self) {
            self.tx.push(self.cur);
        }
        fn restore(&mut self) {
            if let Some(c) = self.tx.pop() {
                self.cur = c;
            }
        }
        fn translate(&mut self, dx: f64, dy: f64) {
            self.cur.0 += dx;
            self.cur.1 += dy;
        }
        fn rotate(&mut self, _: f64) {}
        fn scale(&mut self, _: f64, _: f64) {}
        fn mul_alpha(&mut self, a: f64) {
            self.cur.2 = if self.cur.2 == 0.0 { a } else { self.cur.2 * a };
        }
        fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, _: f64, c: Rgba) {
            self.calls.push(format!("rect {} {} {w} {h} {} a={:.2}", x + self.cur.0, y + self.cur.1, c.to_hex(), self.cur.2));
        }
        fn stroke_rect(&mut self, _: f64, _: f64, _: f64, _: f64, _: f64, _: Rgba, _: f64) {}
        fn fill_ellipse(&mut self, _: f64, _: f64, _: f64, _: f64, _: Rgba) {
            self.calls.push("ellipse".into());
        }
        fn stroke_ellipse(&mut self, _: f64, _: f64, _: f64, _: f64, _: Rgba, _: f64) {}
        fn text(&mut self, t: &str, _: f64, _: f64, _: f64, _: u32, _: &str, _: TextAlign, _: Rgba) {
            self.calls.push(format!("text {t}"));
        }
        fn polyline(&mut self, p: &[(f64, f64)], _: bool, _: Rgba, _: f64, _: Option<(f64, f64)>) {
            self.calls.push(format!("poly {}", p.len()));
        }
        fn placeholder(&mut self, _: f64, _: f64, l: &str) {
            self.calls.push(format!("placeholder {l}"));
        }
    }

    fn anim() -> AnimData {
        let mut cel = rect_layer();
        cel.id = "cel".into();
        cel.data = serde_json::json!({ "type": "paint", "width": 10, "height": 10, "frames": {} });
        let mut r = rect_layer();
        r.properties.fill_color = Some(Prop::constant("#ff0000".to_string()));
        AnimData { layers: vec![r, cel], bones: vec![], extra: Default::default() }
    }

    #[test]
    fn layers_draw_bottom_up_with_their_position() {
        let mut rec = Rec::default();
        render(&mut rec, &anim(), 0.0, &RenderOptions::default());
        // The last layer (cel) is the bottom one: drawn first.
        assert_eq!(rec.calls[0], "placeholder cel");
        assert_eq!(rec.calls[1], "rect 200 100 100 50 #ff0000 a=1.00");
    }

    #[test]
    fn a_layer_outside_its_range_is_skipped() {
        let mut rec = Rec::default();
        render(&mut rec, &anim(), 150.0, &RenderOptions::default());
        assert!(rec.calls.is_empty());
    }

    #[test]
    fn onion_skin_draws_ghosts_first_then_the_frame() {
        let mut rec = Rec::default();
        let opts = RenderOptions { onion_frames: vec![1.0, 2.0], ..Default::default() };
        render(&mut rec, &anim(), 2.0, &opts);
        // Ghost of frame 1 (2 layers), frame 2 is skipped as it is the current frame, then the real 2 layers.
        assert_eq!(rec.calls.len(), 4);
        assert!(rec.calls[1].ends_with("a=0.22"), "{}", rec.calls[1]);
    }

    #[test]
    fn the_selection_overlay_draws_a_frame_a_stem_and_nine_handles() {
        let mut rec = Rec::default();
        let opts = RenderOptions { selected: Some("l".into()), overlay: true, zoom: 1.0, ..Default::default() };
        render(&mut rec, &anim(), 0.0, &opts);
        let polys = rec.calls.iter().filter(|c| c.starts_with("poly")).count();
        assert_eq!(polys, 2);
    }
}
