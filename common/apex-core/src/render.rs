//! Painting a page through a renderer-neutral [`Surface`], the Apex counterpart of the whiteboard's
//! `render::Surface`. A platform implements the trait over its 2D API (the desktop window over the framework's
//! antialiased path painting, the tests over a recorder); the order, the paints and the geometry are the web
//! editor's (`web/src/apex/editor/render.ts`, `paintElement` and `renderCanvas`).
//!
//! Everything is expressed in world coordinates; the caller applies the viewport with
//! [`Surface::push_transform`] once.

use crate::doc::Doc;
use crate::element::{Element, Fill, Kind};
use crate::geom::{Affine, FillRule, Pt, Rect, Seg};
use crate::ops::{elem_bbox, fill_rule, local_segs, world_segs, world_transform};
use crate::tree::{render_order, RenderEntry};

/// A colour with straight (non-premultiplied) components in 0..1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const BLACK: Rgba = Rgba { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    pub const WHITE: Rgba = Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
    pub const fn new(r: f32, g: f32, b: f32, a: f32) -> Rgba {
        Rgba { r, g, b, a }
    }
    pub fn with_alpha(self, a: f32) -> Rgba {
        Rgba { a, ..self }
    }
    /// The colour scaled in opacity.
    pub fn faded(self, k: f64) -> Rgba {
        Rgba { a: (self.a as f64 * k.clamp(0.0, 1.0)) as f32, ..self }
    }
    /// `#rgb`, `#rrggbb`, `#rrggbbaa`, `rgb()`, `rgba()` and the common names; `None` for `none`,
    /// `transparent` and anything unknown.
    pub fn parse(css: &str) -> Option<Rgba> {
        let s = css.trim().to_ascii_lowercase();
        if let Some(hex) = s.strip_prefix('#') {
            let v = |i: usize, n: usize| u8::from_str_radix(hex.get(i..i + n)?, 16).ok();
            return match hex.len() {
                3 => {
                    let d = |i: usize| v(i, 1).map(|x| (x * 17) as f32 / 255.0);
                    Some(Rgba::new(d(0)?, d(1)?, d(2)?, 1.0))
                }
                6 => Some(Rgba::new(v(0, 2)? as f32 / 255.0, v(2, 2)? as f32 / 255.0, v(4, 2)? as f32 / 255.0, 1.0)),
                8 => Some(Rgba::new(v(0, 2)? as f32 / 255.0, v(2, 2)? as f32 / 255.0, v(4, 2)? as f32 / 255.0, v(6, 2)? as f32 / 255.0)),
                _ => None,
            };
        }
        if let Some(inner) = s.strip_prefix("rgba(").or_else(|| s.strip_prefix("rgb(")).and_then(|x| x.strip_suffix(')')) {
            let p: Vec<f32> = inner.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).collect();
            if p.len() >= 3 {
                return Some(Rgba::new(p[0] / 255.0, p[1] / 255.0, p[2] / 255.0, p.get(3).copied().unwrap_or(1.0)));
            }
            return None;
        }
        match s.as_str() {
            "white" => Some(Rgba::WHITE),
            "black" => Some(Rgba::BLACK),
            "red" => Some(Rgba::new(1.0, 0.0, 0.0, 1.0)),
            "green" => Some(Rgba::new(0.0, 0.5, 0.0, 1.0)),
            "blue" => Some(Rgba::new(0.0, 0.0, 1.0, 1.0)),
            "yellow" => Some(Rgba::new(1.0, 1.0, 0.0, 1.0)),
            "gray" | "grey" => Some(Rgba::new(0.5, 0.5, 0.5, 1.0)),
            _ => None,
        }
    }
    /// `#rrggbb` (alpha dropped).
    pub fn to_hex(self) -> String {
        let c = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", c(self.r), c(self.g), c(self.b))
    }
}

/// A gradient stop, `pos` in 0..1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradStop {
    pub pos: f32,
    pub color: Rgba,
}

/// What a path is painted with.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    Solid(Rgba),
    Linear { from: Pt, to: Pt, stops: Vec<GradStop> },
    Radial { center: Pt, radius: f64, stops: Vec<GradStop> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Cap {
    #[default]
    Butt,
    Round,
    Square,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Join {
    #[default]
    Miter,
    Round,
    Bevel,
}

/// The geometry of a stroke (its paint is separate).
#[derive(Debug, Clone, PartialEq)]
pub struct StrokeStyle {
    pub width: f64,
    pub cap: Cap,
    pub join: Join,
    pub miter_limit: f64,
    pub dash: Vec<f64>,
}

impl StrokeStyle {
    pub fn solid(width: f64) -> StrokeStyle {
        StrokeStyle { width, cap: Cap::Butt, join: Join::Miter, miter_limit: 10.0, dash: Vec::new() }
    }
}

/// A font as a text element names it.
#[derive(Debug, Clone, PartialEq)]
pub struct Font {
    pub size: f64,
    pub family: String,
    pub weight: u16,
    pub italic: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

impl TextAlign {
    pub fn parse(s: &str) -> TextAlign {
        match s {
            "center" => TextAlign::Center,
            "right" => TextAlign::Right,
            _ => TextAlign::Left,
        }
    }
}

/// The drawing surface (the subset of a 2D canvas the editor needs).
pub trait Surface {
    /// Applies `m` on top of the current transform until the matching [`Surface::pop_transform`].
    fn push_transform(&mut self, m: &Affine);
    fn pop_transform(&mut self);
    /// Restricts the drawing to the inside of `segs` until [`Surface::pop_clip`].
    fn push_clip(&mut self, segs: &[Seg], rule: FillRule);
    fn pop_clip(&mut self);
    fn fill_path(&mut self, segs: &[Seg], rule: FillRule, paint: &Paint);
    fn stroke_path(&mut self, segs: &[Seg], stroke: &StrokeStyle, paint: &Paint);
    /// One line of text whose top-left is `(x, y)` (`x` is the anchor for centred / right-aligned text).
    fn draw_text(&mut self, text: &str, x: f64, y: f64, font: &Font, align: TextAlign, color: Rgba);
    /// The width of one line of text.
    fn measure_text(&mut self, text: &str, font: &Font) -> f64;
    /// A raster image (a `data:` URL) stretched into `rect`; a surface that cannot decode it draws nothing.
    fn draw_image(&mut self, _src: &str, _rect: Rect, _opacity: f32) -> bool {
        false
    }
}

/// The line height of a text element (`fontSize * 1.25`, as the web draws it).
pub const LINE_HEIGHT: f64 = 1.25;

/// The estimated size of a text block before a surface has measured it.
pub fn estimate_text_size(text: &str, font_size: f64) -> (f64, f64) {
    let lines: Vec<&str> = text.split('\n').collect();
    let widest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
    ((widest * font_size * 0.56).max(font_size * 0.6), lines.len() as f64 * font_size * LINE_HEIGHT)
}

/// The font of a text element.
pub fn font_of(el: &Element) -> Font {
    Font {
        size: el.font_size.unwrap_or(16.0).max(1.0),
        family: el.font_family.clone().unwrap_or_else(|| "Inter".into()),
        weight: el.font_weight.unwrap_or(400.0) as u16,
        italic: el.italic.unwrap_or(false),
    }
}

fn stops_of(stops: &[crate::element::Stop], alpha: f64) -> Vec<GradStop> {
    let mut v: Vec<&crate::element::Stop> = stops.iter().collect();
    v.sort_by(|a, b| a.position.total_cmp(&b.position));
    v.iter()
        .map(|s| GradStop { pos: s.position.clamp(0.0, 1.0) as f32, color: Rgba::parse(&s.color).unwrap_or(Rgba::BLACK).faded(s.opacity / 100.0 * alpha) })
        .collect()
}

/// The paint of an element's fill in the element's local frame, `alpha` = the cascaded opacity (0..1).
pub fn fill_paint(el: &Element, alpha: f64) -> Option<Paint> {
    match &el.fill {
        Fill::Solid { color, opacity } => Rgba::parse(color).map(|c| Paint::Solid(c.faded(alpha * opacity / 100.0))),
        Fill::Linear { stops, angle } => {
            let b = elem_bbox(el);
            let a = angle.to_radians();
            let (cx, cy) = (b.x + b.w / 2.0, b.y + b.h / 2.0);
            let (dx, dy) = (a.cos(), a.sin());
            let half = (dx.abs() * b.w + dy.abs() * b.h) / 2.0;
            Some(Paint::Linear { from: Pt::new(cx - dx * half, cy - dy * half), to: Pt::new(cx + dx * half, cy + dy * half), stops: stops_of(stops, alpha) })
        }
        Fill::Radial { stops, .. } => {
            let b = elem_bbox(el);
            Some(Paint::Radial { center: b.center(), radius: (b.w.max(b.h) / 2.0).max(1e-6), stops: stops_of(stops, alpha) })
        }
        Fill::None | Fill::Other(_) => None,
    }
}

/// The geometry and the paint of an element's stroke.
pub fn stroke_paint(el: &Element, alpha: f64) -> Option<(StrokeStyle, Paint)> {
    let s = el.stroke.as_ref().filter(|s| s.width > 0.0)?;
    let color = Rgba::parse(&s.color)?.faded(alpha * s.opacity / 100.0);
    let cap = match s.cap.as_deref() {
        Some("round") => Cap::Round,
        Some("square") => Cap::Square,
        _ => Cap::Butt,
    };
    let join = match s.join.as_deref() {
        Some("round") => Join::Round,
        Some("bevel") => Join::Bevel,
        _ => Join::Miter,
    };
    Some((StrokeStyle { width: s.width, cap, join, miter_limit: s.miter_limit.unwrap_or(10.0), dash: s.dash_array.clone() }, Paint::Solid(color)))
}

/// Paints one leaf element, `alpha` = cascaded opacity (0..1); `outline` draws hairlines only (wireframe mode).
pub fn paint_element(s: &mut dyn Surface, el: &Element, alpha: f64, zoom: f64, outline: bool) {
    let rotated = el.rotation != 0.0;
    if rotated {
        s.push_transform(&world_transform(el));
    }
    paint_leaf(s, el, alpha, zoom, outline);
    if rotated {
        s.pop_transform();
    }
}

fn hairline(zoom: f64) -> (StrokeStyle, Paint) {
    (StrokeStyle::solid(1.0 / zoom), Paint::Solid(Rgba::new(0.54, 0.54, 0.54, 1.0)))
}

fn paint_leaf(s: &mut dyn Surface, el: &Element, alpha: f64, zoom: f64, outline: bool) {
    match el.kind() {
        Kind::Image => {
            let rect = Rect::new(el.x, el.y, el.w, el.h);
            if outline {
                let (st, p) = hairline(zoom);
                s.stroke_path(&crate::geom::rect_segs(rect.x, rect.y, rect.w, rect.h, [0.0; 4]), &st, &p);
                return;
            }
            let drawn = el.src.as_deref().map(|src| s.draw_image(src, rect, alpha as f32)).unwrap_or(false);
            if !drawn {
                // Not decoded (or not drawable): a light placeholder so the frame is visible.
                let segs = crate::geom::rect_segs(rect.x, rect.y, rect.w, rect.h, [0.0; 4]);
                s.fill_path(&segs, FillRule::NonZero, &Paint::Solid(Rgba::new(0.5, 0.5, 0.5, 0.15)));
                s.stroke_path(&segs, &StrokeStyle::solid(1.0 / zoom), &Paint::Solid(Rgba::new(0.5, 0.5, 0.5, 0.5)));
            }
        }
        Kind::Text => {
            let color = if outline {
                Rgba::new(0.54, 0.54, 0.54, 1.0)
            } else {
                match &el.fill {
                    Fill::Solid { color, opacity } => Rgba::parse(color).unwrap_or(Rgba::BLACK).faded(alpha * opacity / 100.0),
                    _ => Rgba::BLACK.faded(alpha),
                }
            };
            let font = font_of(el);
            let align = TextAlign::parse(el.align.as_deref().unwrap_or("left"));
            let ax = match align {
                TextAlign::Center => el.x + el.w / 2.0,
                TextAlign::Right => el.x + el.w,
                TextAlign::Left => el.x,
            };
            for (i, line) in el.text.as_deref().unwrap_or("").split('\n').enumerate() {
                if !line.is_empty() {
                    s.draw_text(line, ax, el.y + i as f64 * font.size * LINE_HEIGHT, &font, align, color);
                }
            }
        }
        Kind::Rect | Kind::Ellipse | Kind::Path => {
            let segs = local_segs(el);
            if segs.is_empty() {
                return;
            }
            if outline {
                let (st, p) = hairline(zoom);
                s.stroke_path(&segs, &st, &p);
                return;
            }
            if let Some(paint) = fill_paint(el, alpha) {
                s.fill_path(&segs, fill_rule(el), &paint);
            }
            if let Some((st, paint)) = stroke_paint(el, alpha) {
                s.stroke_path(&segs, &st, &paint);
            }
        }
        _ => {}
    }
}

/// Paints the elements of a page in depth-first order, with the clipping scopes of masked groups.
pub fn render_elements(s: &mut dyn Surface, els: &[Element], zoom: f64, outline: bool) {
    for entry in render_order(els) {
        match entry {
            RenderEntry::Leaf { el, alpha } => paint_element(s, el, alpha, zoom, outline),
            RenderEntry::ClipEnter(shapes) => {
                let mut segs = Vec::new();
                for m in shapes {
                    segs.extend(world_segs(m));
                }
                s.push_clip(&segs, FillRule::NonZero);
            }
            RenderEntry::ClipExit => s.pop_clip(),
        }
    }
}

/// An artboard's name label and background, with a soft drop shadow; a transparent background shows a
/// checkerboard.
pub fn render_artboards(s: &mut dyn Surface, doc: &Doc, zoom: f64) {
    for ab in &doc.artboards {
        let r = Rect::new(ab.x, ab.y, ab.width, ab.height);
        let box_segs = |r: Rect| crate::geom::rect_segs(r.x, r.y, r.w, r.h, [0.0; 4]);
        // A cheap soft shadow: a few growing translucent rectangles below the board.
        for i in 0..5 {
            let g = (i as f64 + 1.0) * 2.5 / zoom;
            s.fill_path(&box_segs(Rect::new(r.x - g, r.y - g + 4.0 / zoom, r.w + 2.0 * g, r.h + 2.0 * g)), FillRule::NonZero, &Paint::Solid(Rgba::new(0.0, 0.0, 0.0, 0.06)));
        }
        if ab.background == "transparent" {
            s.fill_path(&box_segs(r), FillRule::NonZero, &Paint::Solid(Rgba::WHITE));
            let sq = (8.0 / zoom).max(8.0);
            s.push_clip(&box_segs(r), FillRule::NonZero);
            let mut gy = 0;
            while (gy as f64) * sq < r.h {
                let mut gx = gy % 2;
                while (gx as f64) * sq < r.w {
                    s.fill_path(&box_segs(Rect::new(r.x + gx as f64 * sq, r.y + gy as f64 * sq, sq, sq)), FillRule::NonZero, &Paint::Solid(Rgba::new(0.886, 0.886, 0.886, 1.0)));
                    gx += 2;
                }
                gy += 1;
            }
            s.pop_clip();
        } else {
            let bg = Rgba::parse(&ab.background).unwrap_or(Rgba::WHITE);
            s.fill_path(&box_segs(r), FillRule::NonZero, &Paint::Solid(bg));
        }
        let font = Font { size: 12.0 / zoom, family: "Inter".into(), weight: 400, italic: false };
        s.draw_text(&ab.name, r.x, r.y - 18.0 / zoom, &font, TextAlign::Left, Rgba::new(0.6, 0.6, 0.6, 1.0));
    }
}

/// The artboards and the elements of a page.
pub fn render_page(s: &mut dyn Surface, doc: &Doc, zoom: f64, outline: bool) {
    render_artboards(s, doc, zoom);
    render_elements(s, &doc.elements, zoom, outline);
}

/// A surface that records what is drawn (tests and diagnostics).
#[derive(Debug, Default)]
pub struct Recorder {
    pub ops: Vec<String>,
    pub fills: Vec<(Vec<Seg>, FillRule, Paint)>,
    pub strokes: Vec<(Vec<Seg>, StrokeStyle, Paint)>,
    pub texts: Vec<(String, f64, f64, TextAlign)>,
}

impl Surface for Recorder {
    fn push_transform(&mut self, m: &Affine) {
        self.ops.push(format!("push_transform {:.3} {:.3}", m.a, m.b));
    }
    fn pop_transform(&mut self) {
        self.ops.push("pop_transform".into());
    }
    fn push_clip(&mut self, _segs: &[Seg], _rule: FillRule) {
        self.ops.push("push_clip".into());
    }
    fn pop_clip(&mut self) {
        self.ops.push("pop_clip".into());
    }
    fn fill_path(&mut self, segs: &[Seg], rule: FillRule, paint: &Paint) {
        self.ops.push("fill".into());
        self.fills.push((segs.to_vec(), rule, paint.clone()));
    }
    fn stroke_path(&mut self, segs: &[Seg], stroke: &StrokeStyle, paint: &Paint) {
        self.ops.push("stroke".into());
        self.strokes.push((segs.to_vec(), stroke.clone(), paint.clone()));
    }
    fn draw_text(&mut self, text: &str, x: f64, y: f64, _font: &Font, align: TextAlign, _color: Rgba) {
        self.ops.push("text".into());
        self.texts.push((text.to_string(), x, y, align));
    }
    fn measure_text(&mut self, text: &str, font: &Font) -> f64 {
        text.chars().count() as f64 * font.size * 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::Stroke;

    fn rect(id: &str) -> Element {
        let mut e = Element::with_type(id, "rect", id);
        (e.x, e.y, e.w, e.h) = (0.0, 0.0, 100.0, 50.0);
        e.fill = Fill::solid("#ff8000");
        e.stroke = Some(Stroke::new("#000000", 3.0));
        e
    }

    #[test]
    fn colours_parse_like_css() {
        assert_eq!(Rgba::parse("#fff"), Some(Rgba::WHITE));
        assert_eq!(Rgba::parse("#ff000080").map(|c| (c.r, c.a > 0.49 && c.a < 0.51)), Some((1.0, true)));
        assert_eq!(Rgba::parse("rgba(0, 0, 255, 0.5)").map(|c| (c.b, c.a)), Some((1.0, 0.5)));
        assert_eq!(Rgba::parse("none"), None);
        assert_eq!(Rgba::new(1.0, 0.5, 0.0, 1.0).to_hex(), "#ff8000");
    }

    #[test]
    fn a_filled_stroked_rect_paints_fill_then_stroke_with_cascaded_alpha() {
        let mut r = Recorder::default();
        paint_element(&mut r, &rect("a"), 0.5, 1.0, false);
        assert_eq!(r.ops, ["fill", "stroke"]);
        match &r.fills[0].2 {
            Paint::Solid(c) => assert!((c.a - 0.5).abs() < 1e-6),
            p => panic!("{p:?}"),
        }
        assert_eq!(r.strokes[0].1.width, 3.0);
    }

    #[test]
    fn a_rotated_element_is_drawn_inside_its_rotation() {
        let mut e = rect("a");
        e.rotation = 45.0;
        let mut r = Recorder::default();
        paint_element(&mut r, &e, 1.0, 1.0, false);
        assert_eq!(r.ops.first().map(String::as_str), Some("push_transform 0.707 0.707"));
        assert_eq!(r.ops.last().map(String::as_str), Some("pop_transform"));
    }

    #[test]
    fn a_gradient_runs_along_its_angle_across_the_box() {
        let mut e = rect("a");
        e.fill = Fill::from_value(&serde_json::json!({ "type": "linear-gradient", "angle": 0, "stops": [
            { "color": "#ff0000", "opacity": 100, "position": 1 }, { "color": "#0000ff", "opacity": 100, "position": 0 } ] }));
        match fill_paint(&e, 1.0) {
            Some(Paint::Linear { from, to, stops }) => {
                assert_eq!((from.x, to.x), (0.0, 100.0));
                assert_eq!(stops[0].color.b, 1.0, "sorted by position");
            }
            p => panic!("{p:?}"),
        }
    }

    #[test]
    fn hidden_elements_and_hairline_mode() {
        let mut hidden = rect("h");
        hidden.visible = false;
        let els = vec![rect("a"), hidden];
        let mut r = Recorder::default();
        render_elements(&mut r, &els, 1.0, false);
        assert_eq!(r.fills.len(), 1);
        let mut w = Recorder::default();
        render_elements(&mut w, &els, 2.0, true);
        assert_eq!((w.fills.len(), w.strokes.len()), (0, 1));
        assert_eq!(w.strokes[0].1.width, 0.5);
    }

    #[test]
    fn text_draws_one_line_per_row_anchored_by_its_alignment() {
        let mut t = Element::with_type("t", "text", "T");
        (t.x, t.y, t.w, t.h) = (10.0, 20.0, 100.0, 80.0);
        t.text = Some("one\ntwo".into());
        t.font_size = Some(20.0);
        t.align = Some("center".into());
        let mut r = Recorder::default();
        paint_element(&mut r, &t, 1.0, 1.0, false);
        assert_eq!(r.texts, vec![("one".into(), 60.0, 20.0, TextAlign::Center), ("two".into(), 60.0, 45.0, TextAlign::Center)]);
    }

    #[test]
    fn a_transparent_artboard_gets_a_checkerboard() {
        let mut doc = Doc::blank("a");
        doc.artboards[0].background = "transparent".into();
        doc.artboards[0].width = 32.0;
        doc.artboards[0].height = 32.0;
        let mut r = Recorder::default();
        render_artboards(&mut r, &doc, 1.0);
        assert!(r.ops.contains(&"push_clip".to_string()));
        assert!(r.fills.len() > 5);
    }
}
