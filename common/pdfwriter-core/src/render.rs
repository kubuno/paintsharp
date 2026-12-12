//! Painting a page: a port of the web editor's annotation renderers (`editor/annotationRenderers.tsx`) onto a
//! renderer-neutral [`Surface`]. Everything is expressed in PDF points of the displayed page (origin top-left,
//! y downward); the platform's surface scales it to the screen. The platform implements [`Surface`] (Direct2D /
//! Canvas on Windows, a recorder in the tests); this crate never allocates a surface.

use crate::annotation::{parse_svg_path, svg_path_bounds, Annotation, Kind, Rect};
use crate::color::Rgba;
use crate::document::Page;

/// A line's style.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub color: Rgba,
    pub width: f64,
    /// Dash pattern in points (`[]` = solid).
    pub dash: Vec<f64>,
}

impl Stroke {
    pub fn solid(color: Rgba, width: f64) -> Self {
        Self { color, width, dash: Vec::new() }
    }
}

/// A text style: sizes are points of the page.
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    pub family: String,
    pub size: f64,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Rgba,
}

impl TextStyle {
    pub fn plain(size: f64, color: Rgba) -> Self {
        Self { family: "Helvetica".into(), size, bold: false, italic: false, underline: false, color }
    }
}

/// The drawing surface the painters use.
pub trait Surface {
    fn save(&mut self);
    fn restore(&mut self);
    /// Turns everything drawn until the matching `restore` by `degrees` clockwise around `(cx, cy)`.
    fn rotate(&mut self, degrees: f64, cx: f64, cy: f64);
    /// A (rounded) rectangle, filled and/or stroked.
    fn rect(&mut self, r: Rect, radius: f64, fill: Option<Rgba>, stroke: Option<&Stroke>);
    fn ellipse(&mut self, r: Rect, fill: Option<Rgba>, stroke: Option<&Stroke>);
    fn polyline(&mut self, points: &[(f64, f64)], stroke: &Stroke);
    fn polygon(&mut self, points: &[(f64, f64)], fill: Option<Rgba>, stroke: Option<&Stroke>);
    /// One line of text, `(x, y)` its top-left.
    fn text(&mut self, text: &str, x: f64, y: f64, style: &TextStyle);
    fn measure(&mut self, text: &str, style: &TextStyle) -> f64;
}

/// The line height of text, as a multiple of its size (the web's `lineHeight: 1.2`).
pub const LINE_HEIGHT: f64 = 1.2;

/// The English labels of the stamps (`STAMP_TYPES` of the web editor).
pub fn stamp_style(stamp_type: &str, custom_label: Option<&str>, custom_color: Option<&str>) -> (String, Rgba) {
    let (label, color): (String, &str) = match stamp_type {
        "approved" => ("APPROVED".into(), "#1e8e3e"),
        "not-approved" => ("NOT APPROVED".into(), "#d93025"),
        "rejected" => ("REJECTED".into(), "#d93025"),
        "confidential" => ("CONFIDENTIAL".into(), "#d93025"),
        "draft" => ("DRAFT".into(), "#f9ab00"),
        "revised" => ("REVISED".into(), "#1a73e8"),
        "final" => ("FINAL".into(), "#1e8e3e"),
        "for-review" => ("FOR REVIEW".into(), "#1a73e8"),
        "custom" => (custom_label.filter(|l| !l.is_empty()).unwrap_or("STAMP").to_uppercase(), custom_color.unwrap_or("#d93025")),
        other => (other.to_uppercase(), "#d93025"),
    };
    (label, Rgba::parse(color).unwrap_or(Rgba::BLACK))
}

/// The dash pattern of a shape's `lineStyle`.
pub fn dash_pattern(style: Option<&str>, width: f64) -> Vec<f64> {
    match style {
        Some("dashed") => vec![(width * 3.0).max(4.0), (width * 2.0).max(3.0)],
        Some("dotted") => vec![(width * 0.8).max(0.8), (width * 2.0).max(2.5)],
        _ => Vec::new(),
    }
}

/// Greedy word wrap on explicit newlines and `max_width`: the `(start, end)` char ranges of the lines (the spaces and
/// newlines the wrap swallowed are in no range). A word wider than the box keeps a line to itself.
pub fn wrap_ranges(s: &mut dyn Surface, text: &str, style: &TextStyle, max_width: f64) -> Vec<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let slice = |a: usize, b: usize| chars[a..b].iter().collect::<String>();
    let trim_end = |a: usize, mut b: usize| {
        while b > a && chars[b - 1] == ' ' {
            b -= 1;
        }
        b
    };
    let mut out = Vec::new();
    let mut ps = 0;
    loop {
        let pe = chars[ps..].iter().position(|c| *c == '\n').map_or(chars.len(), |p| ps + p);
        if max_width <= 4.0 || s.measure(&slice(ps, pe), style) <= max_width {
            out.push((ps, pe));
        } else {
            let (mut line_start, mut cur_end, mut w) = (ps, ps, ps);
            while w < pe {
                let mut we = w;
                while we < pe && chars[we] != ' ' {
                    we += 1;
                }
                while we < pe && chars[we] == ' ' {
                    we += 1;
                }
                if cur_end == line_start || s.measure(&slice(line_start, trim_end(line_start, we)), style) <= max_width {
                    cur_end = we;
                } else {
                    out.push((line_start, trim_end(line_start, cur_end)));
                    line_start = cur_end;
                    cur_end = we;
                }
                w = we;
            }
            out.push((line_start, trim_end(line_start, cur_end)));
        }
        if pe >= chars.len() {
            break;
        }
        ps = pe + 1;
    }
    out
}

/// Greedy word wrap on explicit newlines and `max_width`.
pub fn wrap_text(s: &mut dyn Surface, text: &str, style: &TextStyle, max_width: f64) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    wrap_ranges(s, text, style, max_width).into_iter().map(|(a, b)| chars[a..b].iter().collect()).collect()
}

/// The style a text annotation is painted with.
pub fn text_style_of(a: &Annotation) -> TextStyle {
    TextStyle {
        family: a.string("fontFamily").unwrap_or("Helvetica").to_string(),
        size: a.num_or("fontSize", 14.0).max(1.0),
        bold: a.flag("bold"),
        italic: a.flag("italic"),
        underline: a.flag("underline"),
        color: color_of(a, "color", "#000000"),
    }
}

/// Where the caret of a text annotation sits when it is at char index `caret`: `(x, y, height)` in page points,
/// in the unrotated frame of the annotation.
pub fn caret_position(s: &mut dyn Surface, a: &Annotation, caret: usize) -> (f64, f64, f64) {
    let b = a.bbox();
    let style = text_style_of(a);
    let pad = 2.0;
    let content = a.string("content").unwrap_or("");
    let chars: Vec<char> = content.chars().collect();
    let caret = caret.min(chars.len());
    let lines = wrap_ranges(s, content, &style, b.w - 2.0 * pad);
    let lh = style.size * LINE_HEIGHT;
    // The line holding the caret: the last one that starts at or before it.
    let (index, (start, end)) = lines.iter().copied().enumerate().rev().find(|(_, (st, _))| *st <= caret).unwrap_or((0, (0, 0)));
    let upto: String = chars[start..caret.min(end.max(start)).max(start)].iter().collect();
    let line: String = chars[start..end].iter().collect();
    let lw = s.measure(&line, &style);
    let before = s.measure(&upto, &style);
    let x0 = match a.string("align") {
        Some("center") => b.x + (b.w - lw) / 2.0,
        Some("right") => b.x + b.w - pad - lw,
        _ => b.x + pad,
    };
    (x0 + before, b.y + pad + index as f64 * lh, lh)
}

/// What the painters need besides the annotation.
#[derive(Debug, Clone, Default)]
pub struct RenderOptions<'a> {
    /// An annotation not to paint (its text is being edited in place).
    pub hide: Option<&'a str>,
    /// The note drawn on a page that has a source PDF this build cannot paint (`""`: none).
    pub source_note: &'a str,
}

/// Paints the page itself: white paper, and the note when the page stands for a source PDF page.
pub fn render_page_base(s: &mut dyn Surface, page: &Page, opts: &RenderOptions<'_>) {
    let (w, h) = page.display_size();
    s.rect(Rect::new(0.0, 0.0, w, h), 0.0, Some(Rgba::WHITE), None);
    if page.source_index.is_some() && !opts.source_note.is_empty() {
        let style = TextStyle::plain(13.0, Rgba::from_bytes(0x9a, 0xa0, 0xa6));
        let tw = s.measure(opts.source_note, &style);
        s.text(opts.source_note, (w - tw) / 2.0, h - 24.0, &style);
    }
}

/// Paints every annotation of the page, in order (the last is on top).
pub fn render_annotations(s: &mut dyn Surface, page: &Page, opts: &RenderOptions<'_>) {
    for a in &page.annotations {
        if opts.hide == Some(a.id()) {
            continue;
        }
        render_annotation(s, a);
    }
}

/// Paints one annotation (rotated around its box centre when it has a rotation).
pub fn render_annotation(s: &mut dyn Surface, a: &Annotation) {
    let rot = a.rotation();
    if rot != 0.0 && !a.kind().is_segment() {
        let c = a.bbox().center();
        s.save();
        s.rotate(rot, c.0, c.1);
        render_body(s, a);
        s.restore();
    } else {
        render_body(s, a);
    }
}

fn color_of(a: &Annotation, key: &str, fallback: &str) -> Rgba {
    a.string(key).and_then(Rgba::parse).or_else(|| Rgba::parse(fallback)).unwrap_or(Rgba::BLACK)
}

fn render_body(s: &mut dyn Surface, a: &Annotation) {
    let b = a.bbox();
    match a.kind() {
        Kind::Highlight => {
            let c = color_of(a, "color", "#ffff00").faded(a.num_or("opacity", 0.4));
            s.rect(b, 0.0, Some(c), None);
        }
        Kind::Underline | Kind::Strikethrough => {
            let c = color_of(a, "color", "#ffff00");
            let y = if a.kind() == Kind::Underline { b.y + b.h } else { b.y + b.h / 2.0 };
            s.polyline(&[(b.x, y), (b.x + b.w, y)], &Stroke::solid(c, 1.5));
        }
        Kind::Text => render_text(s, a, b),
        Kind::StickyNote => render_sticky(s, a, b),
        Kind::Freehand => {
            let pts = a.points();
            if pts.len() >= 2 {
                let c = color_of(a, "color", "#000000").faded(a.num_or("opacity", 1.0));
                s.polyline(&pts, &Stroke::solid(c, a.num_or("strokeWidth", 2.0)));
            }
        }
        Kind::Rect | Kind::Ellipse => {
            let sw = a.num_or("strokeWidth", 2.0);
            let opacity = a.num_or("opacity", 1.0);
            let fill = a.string("fillColor").and_then(Rgba::parse).map(|c| c.faded(a.num_or("fillOpacity", 0.0) * opacity));
            let stroke = Stroke { color: color_of(a, "strokeColor", "#000000").faded(opacity), width: sw, dash: dash_pattern(a.string("lineStyle"), sw) };
            if a.kind() == Kind::Rect {
                s.rect(b, a.num_or("cornerRadius", 0.0), fill, Some(&stroke));
            } else {
                s.ellipse(b, fill, Some(&stroke));
            }
        }
        Kind::Line | Kind::Arrow => render_segment(s, a),
        Kind::Stamp => render_stamp(s, a, b),
        Kind::Signature => render_signature(s, a, b),
        Kind::Image => {
            // The image bytes are not decoded by this build: a placeholder keeps the box visible and selectable.
            let stroke = Stroke::solid(Rgba::from_bytes(0xbd, 0xc1, 0xc6), 1.0);
            s.rect(b, 0.0, Some(Rgba::from_bytes(0xf1, 0xf3, 0xf4)), Some(&stroke));
            s.polyline(&[(b.x, b.y), (b.x + b.w, b.y + b.h)], &stroke);
            s.polyline(&[(b.x + b.w, b.y), (b.x, b.y + b.h)], &stroke);
        }
        Kind::FormText | Kind::FormOther => render_form(s, a, b, false),
        Kind::FormCheckbox => render_form(s, a, b, true),
        Kind::Other => {}
    }
}

fn render_text(s: &mut dyn Surface, a: &Annotation, b: Rect) {
    if a.flag("invisible") {
        return;
    }
    let style = text_style_of(a);
    let size = style.size;
    let content = a.string("content").unwrap_or("");
    // Text extracted from a PDF (`scaleX`) is a single line anchored at its origin.
    if a.num("scaleX").is_some() {
        s.text(content, b.x, b.y, &style);
        return;
    }
    let bg = a.string("backgroundColor").and_then(Rgba::parse);
    let border = a.string("borderColor").and_then(Rgba::parse).map(|c| Stroke::solid(c, 1.0));
    if bg.is_some() || border.is_some() {
        s.rect(b, 0.0, bg, border.as_ref());
    }
    let pad = 2.0;
    let lines = wrap_text(s, content, &style, b.w - 2.0 * pad);
    let lh = size * LINE_HEIGHT;
    for (i, line) in lines.iter().enumerate() {
        let y = b.y + pad + i as f64 * lh;
        if y + lh > b.y + b.h + 0.5 && i > 0 {
            break;
        }
        let tw = s.measure(line, &style);
        let x = match a.string("align") {
            Some("center") => b.x + (b.w - tw) / 2.0,
            Some("right") => b.x + b.w - pad - tw,
            _ => b.x + pad,
        };
        s.text(line, x, y, &style);
        if style.underline && !line.is_empty() {
            let uy = y + size * 1.05;
            s.polyline(&[(x, uy), (x + tw, uy)], &Stroke::solid(style.color, (size / 14.0).max(0.6)));
        }
    }
}

fn render_sticky(s: &mut dyn Surface, a: &Annotation, b: Rect) {
    let c = color_of(a, "color", "#ffff88");
    let edge = Stroke::solid(Rgba::new(0.0, 0.0, 0.0, 0.2), 1.0);
    s.rect(Rect::new(b.x, b.y, 20.0, 20.0), 2.0, Some(c), Some(&edge));
    if a.flag("isOpen") {
        let note = Rect::new(b.x + 22.0, b.y, 180.0, 100.0);
        s.rect(note, 4.0, Some(c), Some(&edge));
        let style = TextStyle::plain(11.0, Rgba::BLACK);
        let content = a.string("content").unwrap_or("");
        for (i, line) in wrap_text(s, content, &style, note.w - 12.0).iter().take(6).enumerate() {
            s.text(line, note.x + 6.0, note.y + 6.0 + i as f64 * 11.0 * LINE_HEIGHT, &style);
        }
    }
}

fn render_segment(s: &mut dyn Surface, a: &Annotation) {
    let sw = a.num_or("strokeWidth", 2.0);
    let opacity = a.num_or("opacity", 1.0);
    let color = color_of(a, "strokeColor", "#000000").faded(opacity);
    let p1 = (a.base.x, a.base.y);
    let p2 = (a.base.x + a.width(), a.base.y + a.height());
    let stroke = Stroke { color, width: sw, dash: dash_pattern(a.string("lineStyle"), sw) };
    s.polyline(&[p1, p2], &stroke);
    if a.kind() == Kind::Arrow {
        let ang = (p2.1 - p1.1).atan2(p2.0 - p1.0);
        let len = (sw * 4.5).max(9.0);
        let spread = std::f64::consts::PI / 7.0;
        let l = (p2.0 - len * (ang - spread).cos(), p2.1 - len * (ang - spread).sin());
        let r = (p2.0 - len * (ang + spread).cos(), p2.1 - len * (ang + spread).sin());
        s.polygon(&[p2, l, r], Some(color), None);
    }
}

fn render_stamp(s: &mut dyn Surface, a: &Annotation, b: Rect) {
    let (label, color) = stamp_style(a.string("stampType").unwrap_or("custom"), a.string("customLabel"), a.string("color"));
    let opacity = a.num_or("opacity", 1.0);
    let color = color.faded(opacity);
    s.rect(b, 3.0, None, Some(&Stroke::solid(color, 2.5)));
    let mut size = (b.h * 0.42).clamp(8.0, 20.0);
    let mut style = TextStyle { bold: true, ..TextStyle::plain(size, color) };
    // Shrink until the label fits the box (the export does the same).
    let mut tw = s.measure(&label, &style);
    while tw > b.w - 12.0 && size > 6.0 {
        size -= 1.0;
        style.size = size;
        tw = s.measure(&label, &style);
    }
    s.text(&label, b.x + (b.w - tw) / 2.0, b.y + (b.h - size * LINE_HEIGHT) / 2.0, &style);
}

fn render_signature(s: &mut dyn Surface, a: &Annotation, b: Rect) {
    let data = a.string("signatureData").unwrap_or("");
    if data.is_empty() {
        return;
    }
    if data.starts_with("data:") {
        // A typed or imported signature is a PNG: placeholder box (the bytes are not decoded by this build).
        s.rect(b, 2.0, None, Some(&Stroke::solid(Rgba::from_bytes(0xbd, 0xc1, 0xc6), 1.0)));
        return;
    }
    let Some(pb) = svg_path_bounds(data) else { return };
    let scale = (b.w / pb.w).min(b.h / pb.h);
    let (tx, ty) = (b.x - pb.x * scale + (b.w - pb.w * scale) / 2.0, b.y - pb.y * scale + (b.h - pb.h * scale) / 2.0);
    let stroke = Stroke::solid(color_of(a, "color", "#1a1a1a"), 1.5);
    for st in parse_svg_path(data) {
        let pts: Vec<(f64, f64)> = st.iter().map(|p| (tx + p.0 * scale, ty + p.1 * scale)).collect();
        if pts.len() == 1 {
            s.polyline(&[pts[0], (pts[0].0 + 0.1, pts[0].1)], &stroke);
        } else {
            s.polyline(&pts, &stroke);
        }
    }
}

fn render_form(s: &mut dyn Surface, a: &Annotation, b: Rect, checkbox: bool) {
    s.rect(b, 2.0, Some(Rgba::WHITE), Some(&Stroke::solid(Rgba::from_bytes(0xaa, 0xaa, 0xaa), 1.0)));
    if checkbox {
        if a.props.get("value").and_then(|v| v.as_bool()) == Some(true) {
            let blue = Rgba::from_bytes(0x1a, 0x73, 0xe8);
            s.polyline(&[(b.x + 3.0, b.y + b.h / 2.0), (b.x + b.w / 2.0 - 1.0, b.y + b.h - 3.0), (b.x + b.w - 2.0, b.y + 3.0)], &Stroke::solid(blue, 2.0));
        }
        return;
    }
    if let Some(label) = a.string("label").filter(|l| !l.is_empty()) {
        s.text(label, b.x + 4.0, b.y - 12.0, &TextStyle::plain(9.0, Rgba::from_bytes(0x66, 0x66, 0x66)));
    }
    let value = match a.props.get("value") {
        Some(serde_json::Value::String(v)) => v.clone(),
        _ => String::new(),
    };
    if !value.is_empty() {
        s.text(&value, b.x + 4.0, b.y + (b.h - 12.0 * LINE_HEIGHT) / 2.0, &TextStyle::plain(12.0, Rgba::from_bytes(0x33, 0x33, 0x33)));
    }
}

/// A surface that records what is drawn, for tests.
#[derive(Debug, Default)]
pub struct Recorder {
    pub ops: Vec<String>,
    pub depth: i32,
}

impl Surface for Recorder {
    fn save(&mut self) {
        self.depth += 1;
        self.ops.push("save".into());
    }
    fn restore(&mut self) {
        self.depth -= 1;
        self.ops.push("restore".into());
    }
    fn rotate(&mut self, degrees: f64, cx: f64, cy: f64) {
        self.ops.push(format!("rotate {degrees} {cx} {cy}"));
    }
    fn rect(&mut self, r: Rect, radius: f64, fill: Option<Rgba>, stroke: Option<&Stroke>) {
        self.ops.push(format!("rect {:.0},{:.0},{:.0},{:.0} r{radius} fill={} stroke={}", r.x, r.y, r.w, r.h, fill.is_some(), stroke.is_some()));
    }
    fn ellipse(&mut self, r: Rect, fill: Option<Rgba>, stroke: Option<&Stroke>) {
        self.ops.push(format!("ellipse {:.0},{:.0},{:.0},{:.0} fill={} stroke={}", r.x, r.y, r.w, r.h, fill.is_some(), stroke.is_some()));
    }
    fn polyline(&mut self, points: &[(f64, f64)], stroke: &Stroke) {
        self.ops.push(format!("polyline {} w{} dash{}", points.len(), stroke.width, stroke.dash.len()));
    }
    fn polygon(&mut self, points: &[(f64, f64)], fill: Option<Rgba>, _stroke: Option<&Stroke>) {
        self.ops.push(format!("polygon {} fill={}", points.len(), fill.is_some()));
    }
    fn text(&mut self, text: &str, x: f64, y: f64, style: &TextStyle) {
        self.ops.push(format!("text {text:?} at {x:.0},{y:.0} size{}", style.size));
    }
    fn measure(&mut self, text: &str, style: &TextStyle) -> f64 {
        text.chars().count() as f64 * style.size * 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn draw(a: &Annotation) -> Vec<String> {
        let mut r = Recorder::default();
        render_annotation(&mut r, a);
        assert_eq!(r.depth, 0, "save and restore are balanced");
        r.ops
    }

    #[test]
    fn shapes_paint_with_their_style() {
        let mut rect = Annotation::new_shape("r", "rect", 1, 10.0, 10.0, 100.0, 50.0, "#ff0000", "");
        rect.set("fillColor", "#00ff00");
        rect.set("lineStyle", "dashed");
        assert_eq!(draw(&rect), vec!["rect 10,10,100,50 r0 fill=true stroke=true"]);
        let ellipse = Annotation::new_shape("e", "ellipse", 1, 0.0, 0.0, 10.0, 10.0, "#000", "");
        assert_eq!(draw(&ellipse), vec!["ellipse 0,0,10,10 fill=false stroke=true"]);
        let arrow = Annotation::new_shape("a", "arrow", 1, 0.0, 0.0, 50.0, 50.0, "#000", "");
        assert_eq!(draw(&arrow), vec!["polyline 2 w2 dash0", "polygon 3 fill=true"]);
        assert_eq!(dash_pattern(Some("dashed"), 2.0), vec![6.0, 4.0]);
        assert!(dash_pattern(None, 2.0).is_empty());
    }

    #[test]
    fn a_rotated_element_is_wrapped_in_a_rotation() {
        let mut r = Annotation::new_shape("r", "rect", 1, 0.0, 0.0, 100.0, 50.0, "#000", "");
        r.set_rotation(30.0);
        let ops = draw(&r);
        assert_eq!(ops[0], "save");
        assert_eq!(ops[1], "rotate 30 50 25");
        assert_eq!(ops.last().map(String::as_str), Some("restore"));
    }

    #[test]
    fn text_wraps_in_its_box_and_hides_what_overflows() {
        let t = Annotation::new_text("t", 1, 0.0, 0.0, "aaaa bbbb cccc dddd", 10.0, "Helvetica", "#000", "");
        // Width 220: the Recorder measures 5 per character, so everything fits on one line.
        assert_eq!(draw(&t).len(), 1);
        let mut narrow = t.clone();
        narrow.set("width", 60.0);
        narrow.set("height", 40.0);
        assert_eq!(draw(&narrow).len(), 2, "wrapped on two lines");
        narrow.set("height", 15.0);
        assert_eq!(draw(&narrow).len(), 1, "the line that does not fit the box is not drawn");
        let invisible = {
            let mut i = t.clone();
            i.set("invisible", true);
            i
        };
        assert!(draw(&invisible).is_empty());
    }

    #[test]
    fn wrap_ranges_and_the_caret_follow_the_wrapped_lines() {
        let mut r = Recorder::default();
        let st = TextStyle::plain(10.0, Rgba::BLACK);
        // 5 per char: "aaa bbb ccc" at 20 wide wraps on every word.
        assert_eq!(wrap_ranges(&mut r, "aaa bbb ccc", &st, 20.0), vec![(0, 3), (4, 7), (8, 11)]);
        assert_eq!(wrap_ranges(&mut r, "ab\ncd", &st, 500.0), vec![(0, 2), (3, 5)]);
        assert_eq!(wrap_ranges(&mut r, "", &st, 500.0), vec![(0, 0)]);
        let mut t = Annotation::new_text("t", 1, 100.0, 50.0, "aaa bbb ccc", 10.0, "Helvetica", "#000", "");
        t.set("width", 24.0);
        // Caret after "bb": second line, 2 chars in.
        let (x, y, h) = caret_position(&mut r, &t, 6);
        assert_eq!((x, y, h), (100.0 + 2.0 + 10.0, 50.0 + 2.0 + 12.0, 12.0));
        // Caret at the very end: the end of the last line.
        let (x, y, _) = caret_position(&mut r, &t, 11);
        assert_eq!((x, y), (100.0 + 2.0 + 15.0, 50.0 + 2.0 + 24.0));
        // A caret in the swallowed space belongs to the line that follows it.
        let (_, y, _) = caret_position(&mut r, &t, 4);
        assert_eq!(y, 50.0 + 2.0 + 12.0);
    }

    #[test]
    fn wrap_text_keeps_explicit_newlines() {
        let mut r = Recorder::default();
        let st = TextStyle::plain(10.0, Rgba::BLACK);
        assert_eq!(wrap_text(&mut r, "one\n\ntwo", &st, 500.0), vec!["one", "", "two"]);
        assert_eq!(wrap_text(&mut r, "aaa bbb ccc", &st, 20.0), vec!["aaa", "bbb", "ccc"]);
    }

    #[test]
    fn a_signature_is_scaled_into_its_box() {
        let sig = Annotation::new_signature("s", 1, 100.0, 100.0, 100.0, 40.0, "M0,0 L50,20 M50,0 L0,20", "#111", "");
        assert_eq!(draw(&sig), vec!["polyline 2 w1.5 dash0", "polyline 2 w1.5 dash0"]);
        let png = Annotation::new_signature("s", 1, 0.0, 0.0, 10.0, 10.0, "data:image/png;base64,AAAA", "#111", "");
        assert_eq!(draw(&png), vec!["rect 0,0,10,10 r2 fill=false stroke=true"]);
    }

    #[test]
    fn stamps_name_their_label() {
        assert_eq!(stamp_style("approved", None, None).0, "APPROVED");
        assert_eq!(stamp_style("custom", Some("ok pour moi"), Some("#112233")).0, "OK POUR MOI");
        let stamp = Annotation::new_stamp("s", 1, 0.0, 0.0, "draft", None, "");
        let ops = draw(&stamp);
        assert!(ops[0].starts_with("rect") && ops[1].contains("\"DRAFT\""), "{ops:?}");
    }

    #[test]
    fn unknown_kinds_paint_nothing_and_the_hidden_one_is_skipped() {
        let mut page = Page::blank("p", 100.0, 100.0);
        page.annotations.push(Annotation::from_value(json!({ "id": "z", "type": "hologram", "x": 0, "y": 0 })).expect("parses"));
        page.annotations.push(Annotation::new_shape("keep", "rect", 1, 0.0, 0.0, 5.0, 5.0, "#000", ""));
        page.annotations.push(Annotation::new_shape("skip", "rect", 1, 0.0, 0.0, 5.0, 5.0, "#000", ""));
        let mut r = Recorder::default();
        render_annotations(&mut r, &page, &RenderOptions { hide: Some("skip"), source_note: "" });
        assert_eq!(r.ops.len(), 1);
    }

    #[test]
    fn a_source_page_carries_the_note() {
        let mut page = Page::blank("p", 200.0, 300.0);
        page.source_index = Some(0);
        let mut r = Recorder::default();
        render_page_base(&mut r, &page, &RenderOptions { hide: None, source_note: "Source page 1" });
        assert_eq!(r.ops.len(), 2);
        let mut blank = Recorder::default();
        page.source_index = None;
        render_page_base(&mut blank, &page, &RenderOptions { hide: None, source_note: "Source page 1" });
        assert_eq!(blank.ops.len(), 1);
    }
}
