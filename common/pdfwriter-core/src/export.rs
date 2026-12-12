//! « Export PDF »: the document flattened into a real PDF 1.4 file, written from scratch (no PDF library): the pages
//! are blank sheets of the page size (an imported source PDF is not re-embedded by this build) with every annotation
//! painted over them, so the file looks the same in any reader.
//!
//! The annotations are painted by the same painters as on screen ([`crate::render`]) through [`PdfSurface`], a
//! [`Surface`] that writes PDF content-stream operators. Text uses the standard-14 fonts (Helvetica, Times,
//! Courier, mapped from the font family), encoded in WinAnsi; opacity goes through `ExtGState`.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::annotation::Rect;
use crate::color::Rgba;
use crate::document::{Document, Page};
use crate::render::{render_annotations, render_page_base, RenderOptions, Stroke, Surface, TextStyle};

/// The standard-14 font a family / weight / slant maps to.
pub fn base_font(family: &str, bold: bool, italic: bool) -> &'static str {
    let f = family.to_ascii_lowercase();
    let courier = f.contains("courier") || f.contains("mono") || f.contains("consolas");
    let times = !courier && !f.contains("sans") && (f.contains("times") || f.contains("serif") || f.contains("georgia") || f.contains("garamond") || f.contains("cambria"));
    match (courier, times, bold, italic) {
        (true, _, false, false) => "Courier",
        (true, _, true, false) => "Courier-Bold",
        (true, _, false, true) => "Courier-Oblique",
        (true, _, true, true) => "Courier-BoldOblique",
        (_, true, false, false) => "Times-Roman",
        (_, true, true, false) => "Times-Bold",
        (_, true, false, true) => "Times-Italic",
        (_, true, true, true) => "Times-BoldItalic",
        (_, _, false, false) => "Helvetica",
        (_, _, true, false) => "Helvetica-Bold",
        (_, _, false, true) => "Helvetica-Oblique",
        (_, _, true, true) => "Helvetica-BoldOblique",
    }
}

/// The widths of Helvetica for the ASCII characters 32..=126, in 1/1000 em.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556,
    833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500,
    500, 334, 260, 334, 584,
];

/// The width of `text` in `font`, in points at `size`.
pub fn text_width(text: &str, font: &str, size: f64) -> f64 {
    let per_char = |c: char| -> f64 {
        if font.starts_with("Courier") {
            return 600.0;
        }
        let w = if (' '..='~').contains(&c) { HELVETICA[c as usize - 32] as f64 } else { 556.0 };
        let w = if font.starts_with("Times") { w * 0.92 } else { w };
        if font.contains("Bold") { w * 1.05 } else { w }
    };
    text.chars().map(per_char).sum::<f64>() * size / 1000.0
}

/// The byte of `c` in WinAnsi, `?` when the standard fonts cannot show it.
fn win_ansi(c: char) -> u8 {
    match c {
        ' '..='~' => c as u8,
        '\u{A0}'..='\u{FF}' => c as u32 as u8,
        '\u{20AC}' => 0x80,
        '\u{2026}' => 0x85,
        '\u{2018}' => 0x91,
        '\u{2019}' => 0x92,
        '\u{201C}' => 0x93,
        '\u{201D}' => 0x94,
        '\u{2022}' => 0x95,
        '\u{2013}' => 0x96,
        '\u{2014}' => 0x97,
        _ => b'?',
    }
}

fn hex_string(bytes: impl Iterator<Item = u8>) -> String {
    let mut s = String::from("<");
    for b in bytes {
        let _ = write!(s, "{b:02X}");
    }
    s.push('>');
    s
}

fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

/// A [`Surface`] writing the content stream of one page.
pub struct PdfSurface {
    /// The page height, to flip the y axis.
    height: f64,
    pub content: String,
    /// The base fonts used.
    pub fonts: BTreeSet<&'static str>,
    /// The opacities used, in percent.
    pub alphas: BTreeSet<u32>,
}

impl PdfSurface {
    pub fn new(height: f64) -> Self {
        Self { height, content: String::new(), fonts: BTreeSet::new(), alphas: BTreeSet::new() }
    }

    fn y(&self, y: f64) -> f64 {
        self.height - y
    }

    fn color_ops(&mut self, c: Rgba, stroke: bool) {
        let _ = write!(self.content, "{} {} {} {} ", num(c.r as f64), num(c.g as f64), num(c.b as f64), if stroke { "RG" } else { "rg" });
    }

    fn alpha_op(&mut self, a: f32) {
        if a < 0.995 {
            let pct = (a.clamp(0.0, 1.0) * 100.0).round() as u32;
            self.alphas.insert(pct);
            let _ = write!(self.content, "/G{pct} gs ");
        }
    }

    fn stroke_ops(&mut self, st: &Stroke) {
        self.color_ops(st.color, true);
        let _ = write!(self.content, "{} w 1 J 1 j ", num(st.width.max(0.1)));
        if st.dash.is_empty() {
            self.content.push_str("[] 0 d ");
        } else {
            let d: Vec<String> = st.dash.iter().map(|v| num(*v)).collect();
            let _ = write!(self.content, "[{}] 0 d ", d.join(" "));
        }
    }

    /// Begins a painted shape: `q`, opacity, colours. Returns the paint operator to end with.
    fn begin(&mut self, fill: Option<Rgba>, stroke: Option<&Stroke>) -> Option<&'static str> {
        let fill = fill.filter(|c| c.a > 0.0);
        let stroke = stroke.filter(|s| s.color.a > 0.0 && s.width > 0.0);
        if fill.is_none() && stroke.is_none() {
            return None;
        }
        self.content.push_str("q ");
        // One opacity per shape: the stroke's when there is no fill, else the fill's (they are equal in practice).
        let alpha = fill.map(|c| c.a).or(stroke.map(|s| s.color.a)).unwrap_or(1.0);
        self.alpha_op(alpha);
        if let Some(c) = fill {
            self.color_ops(c, false);
        }
        if let Some(s) = stroke {
            self.stroke_ops(s);
        }
        Some(match (fill.is_some(), stroke.is_some()) {
            (true, true) => "B",
            (true, false) => "f",
            _ => "S",
        })
    }

    fn end(&mut self, op: &str) {
        let _ = writeln!(self.content, "{op} Q");
    }

    fn ellipse_path(&mut self, r: Rect) {
        const K: f64 = 0.552_284_749_8;
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let (rx, ry) = (r.w / 2.0, r.h / 2.0);
        let p = |s: &Self, x: f64, y: f64| format!("{} {}", num(x), num(s.y(y)));
        let _ = write!(self.content, "{} m ", p(self, cx + rx, cy));
        let segs = [
            ((cx + rx, cy + K * ry), (cx + K * rx, cy + ry), (cx, cy + ry)),
            ((cx - K * rx, cy + ry), (cx - rx, cy + K * ry), (cx - rx, cy)),
            ((cx - rx, cy - K * ry), (cx - K * rx, cy - ry), (cx, cy - ry)),
            ((cx + K * rx, cy - ry), (cx + rx, cy - K * ry), (cx + rx, cy)),
        ];
        for (a, b, c) in segs {
            let _ = write!(self.content, "{} {} {} c ", p(self, a.0, a.1), p(self, b.0, b.1), p(self, c.0, c.1));
        }
        self.content.push_str("h ");
    }

    fn rounded_path(&mut self, r: Rect, radius: f64) {
        let rad = radius.min(r.w / 2.0).min(r.h / 2.0).max(0.0);
        if rad <= 0.0 {
            let _ = write!(self.content, "{} {} {} {} re ", num(r.x), num(self.y(r.y + r.h)), num(r.w), num(r.h));
            return;
        }
        const K: f64 = 0.552_284_749_8;
        let k = rad * K;
        let (x0, y0, x1, y1) = (r.x, r.y, r.x + r.w, r.y + r.h);
        let pt = |s: &Self, x: f64, y: f64| format!("{} {}", num(x), num(s.y(y)));
        let _ = write!(self.content, "{} m ", pt(self, x0 + rad, y0));
        let _ = write!(self.content, "{} l ", pt(self, x1 - rad, y0));
        let _ = write!(self.content, "{} {} {} c ", pt(self, x1 - rad + k, y0), pt(self, x1, y0 + rad - k), pt(self, x1, y0 + rad));
        let _ = write!(self.content, "{} l ", pt(self, x1, y1 - rad));
        let _ = write!(self.content, "{} {} {} c ", pt(self, x1, y1 - rad + k), pt(self, x1 - rad + k, y1), pt(self, x1 - rad, y1));
        let _ = write!(self.content, "{} l ", pt(self, x0 + rad, y1));
        let _ = write!(self.content, "{} {} {} c ", pt(self, x0 + rad - k, y1), pt(self, x0, y1 - rad + k), pt(self, x0, y1 - rad));
        let _ = write!(self.content, "{} l ", pt(self, x0, y0 + rad));
        let _ = write!(self.content, "{} {} {} c h ", pt(self, x0, y0 + rad - k), pt(self, x0 + rad - k, y0), pt(self, x0 + rad, y0));
    }

    fn poly_path(&mut self, pts: &[(f64, f64)]) {
        for (i, p) in pts.iter().enumerate() {
            let _ = write!(self.content, "{} {} {} ", num(p.0), num(self.y(p.1)), if i == 0 { "m" } else { "l" });
        }
    }
}

impl Surface for PdfSurface {
    fn save(&mut self) {
        self.content.push_str("q ");
    }

    fn restore(&mut self) {
        self.content.push_str("Q\n");
    }

    fn rotate(&mut self, degrees: f64, cx: f64, cy: f64) {
        // Clockwise on the y-down page is anti-clockwise by -degrees on the y-up PDF plane.
        let phi = (-degrees).to_radians();
        let (s, c) = phi.sin_cos();
        let (px, py) = (cx, self.y(cy));
        let _ = write!(self.content, "{} {} {} {} {} {} cm ", num(c), num(s), num(-s), num(c), num(px - px * c + py * s), num(py - px * s - py * c));
    }

    fn rect(&mut self, r: Rect, radius: f64, fill: Option<Rgba>, stroke: Option<&Stroke>) {
        if let Some(op) = self.begin(fill, stroke) {
            self.rounded_path(r, radius);
            self.end(op);
        }
    }

    fn ellipse(&mut self, r: Rect, fill: Option<Rgba>, stroke: Option<&Stroke>) {
        if let Some(op) = self.begin(fill, stroke) {
            self.ellipse_path(r);
            self.end(op);
        }
    }

    fn polyline(&mut self, points: &[(f64, f64)], stroke: &Stroke) {
        if points.len() < 2 {
            return;
        }
        if let Some(op) = self.begin(None, Some(stroke)) {
            self.poly_path(points);
            self.end(op);
        }
    }

    fn polygon(&mut self, points: &[(f64, f64)], fill: Option<Rgba>, stroke: Option<&Stroke>) {
        if points.len() < 3 {
            return;
        }
        if let Some(op) = self.begin(fill, stroke) {
            self.poly_path(points);
            self.content.push_str("h ");
            self.end(op);
        }
    }

    fn text(&mut self, text: &str, x: f64, y: f64, style: &TextStyle) {
        if text.is_empty() || style.color.a <= 0.0 {
            return;
        }
        let font = base_font(&style.family, style.bold, style.italic);
        self.fonts.insert(font);
        // The font name is wrapped in `@` markers, which `export_pdf` strips once the page is complete.
        self.content.push_str("q ");
        self.alpha_op(style.color.a);
        self.color_ops(style.color, false);
        let baseline = y + style.size * 0.9;
        let _ = writeln!(self.content, "BT /@{font}@ {} Tf {} {} Td {} Tj ET Q", num(style.size), num(x), num(self.y(baseline)), hex_string(text.chars().map(win_ansi)));
    }

    fn measure(&mut self, text: &str, style: &TextStyle) -> f64 {
        text_width(text, base_font(&style.family, style.bold, style.italic), style.size)
    }
}

/// Writes `doc` as a PDF 1.4 file.
pub fn export_pdf(doc: &Document) -> Vec<u8> {
    // Render every page first: the fonts used decide the shared font objects.
    let mut rendered: Vec<(f64, f64, PdfSurface)> = Vec::new();
    for page in &doc.pages {
        rendered.push(render_one(page));
    }
    let mut font_names: BTreeSet<&'static str> = BTreeSet::new();
    for (_, _, s) in &rendered {
        font_names.extend(s.fonts.iter().copied());
    }
    let fonts: Vec<&'static str> = font_names.into_iter().collect();

    // Object numbers: 1 catalog, 2 pages, 3 info, then the fonts, then (page, content) pairs.
    let first_font = 4usize;
    let first_page = first_font + fonts.len();
    let page_obj = |i: usize| first_page + 2 * i;
    let total = first_page + 2 * rendered.len() - 1;

    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = vec![0; total];
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut obj = |out: &mut Vec<u8>, n: usize, body: &[u8]| {
        offsets[n - 1] = out.len();
        out.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };

    obj(&mut out, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = (0..rendered.len()).map(|i| format!("{} 0 R", page_obj(i))).collect();
    obj(&mut out, 2, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), rendered.len()).as_bytes());
    let title = hex_string(std::iter::once(0xFE).chain(std::iter::once(0xFF)).chain(doc.title.encode_utf16().flat_map(|u| u.to_be_bytes())));
    obj(&mut out, 3, format!("<< /Title {title} /Producer (Kubuno PdfWriter) >>").as_bytes());
    for (i, f) in fonts.iter().enumerate() {
        obj(&mut out, first_font + i, format!("<< /Type /Font /Subtype /Type1 /BaseFont /{f} /Encoding /WinAnsiEncoding >>").as_bytes());
    }
    for (i, (w, h, s)) in rendered.iter().enumerate() {
        let font_res: Vec<String> = fonts.iter().enumerate().filter(|(_, f)| s.fonts.contains(*f)).map(|(k, f)| format!("/{f} {} 0 R", first_font + k)).collect();
        let gs: Vec<String> = s.alphas.iter().map(|p| format!("/G{p} << /ca {} /CA {} >>", num(*p as f64 / 100.0), num(*p as f64 / 100.0))).collect();
        let resources = format!("<< /Font << {} >> /ExtGState << {} >> >>", font_res.join(" "), gs.join(" "));
        obj(
            &mut out,
            page_obj(i),
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources {resources} /Contents {} 0 R >>", num(*w), num(*h), page_obj(i) + 1).as_bytes(),
        );
        // The font resource placeholders `/@Name@` become the plain names.
        let stream = s.content.replace("/@", "/").replace('@', "");
        let mut body = format!("<< /Length {} >>\nstream\n", stream.len()).into_bytes();
        body.extend_from_slice(stream.as_bytes());
        body.extend_from_slice(b"\nendstream");
        obj(&mut out, page_obj(i) + 1, &body);
    }

    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", total + 1);
    for off in &offsets {
        let _ = writeln!(table, "{off:010} 00000 n ");
    }
    out.extend_from_slice(table.as_bytes());
    out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref}\n%%EOF\n", total + 1).as_bytes());
    out
}

fn render_one(page: &Page) -> (f64, f64, PdfSurface) {
    let (w, h) = page.display_size();
    let mut s = PdfSurface::new(h);
    let opts = RenderOptions { hide: None, source_note: "" };
    render_page_base(&mut s, page, &opts);
    render_annotations(&mut s, page, &opts);
    (w, h, s)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::annotation::Annotation;

    fn find(hay: &[u8], needle: &str) -> Option<usize> {
        hay.windows(needle.len()).position(|w| w == needle.as_bytes())
    }

    fn sample() -> Document {
        let mut d = Document::new("Contrat é", &["p1".to_string(), "p2".to_string()]);
        d.pages[0].annotations.push(Annotation::new_text("t", 1, 50.0, 60.0, "Hello (world) \\ é – ok", 14.0, "Times New Roman", "#112233", ""));
        d.pages[0].annotations.push(Annotation::new_shape("r", "rect", 1, 10.0, 10.0, 100.0, 40.0, "#ff0000", ""));
        d.pages[0].annotations.push(Annotation::new_shape("e", "ellipse", 1, 10.0, 100.0, 80.0, 40.0, "#00ff00", ""));
        d.pages[0].annotations.push(Annotation::new_shape("a", "arrow", 1, 100.0, 100.0, 50.0, 50.0, "#0000ff", ""));
        let mut rot = Annotation::new_stamp("s", 1, 200.0, 200.0, "approved", None, "");
        rot.set_rotation(20.0);
        d.pages[0].annotations.push(rot);
        d.pages[0].annotations.push(Annotation::new_markup("h", "highlight", 1, Rect::new(0.0, 300.0, 100.0, 12.0), "#ffff00", ""));
        d.pages[0].annotations.push(Annotation::new_freehand("f", 1, &[(0.0, 0.0), (20.0, 30.0), (40.0, 10.0)], "#000000", 2.0, ""));
        d.pages[0].annotations.push(Annotation::new_signature("g", 1, 300.0, 300.0, 100.0, 40.0, "M0,0 L50,20 L90,0", "#111111", ""));
        d.pages[1].rotation = 90;
        d
    }

    #[test]
    fn the_file_is_a_well_formed_pdf() {
        let pdf = export_pdf(&sample());
        assert!(pdf.starts_with(b"%PDF-1.4"));
        assert!(pdf.ends_with(b"%%EOF\n"));
        // Every xref offset points at its object header.
        let xref_pos = find(&pdf, "\nxref\n").expect("xref") + 1;
        let start: usize = String::from_utf8_lossy(&pdf[find(&pdf, "startxref\n").expect("startxref") + 10..]).lines().next().expect("offset").trim().parse().expect("number");
        assert_eq!(start, xref_pos);
        let table = String::from_utf8_lossy(&pdf[xref_pos..]).into_owned();
        let lines: Vec<&str> = table.lines().collect();
        let count: usize = lines[1].split(' ').nth(1).expect("count").parse().expect("n");
        for n in 1..count {
            let off: usize = lines[2 + n][..10].parse().expect("offset");
            assert!(pdf[off..].starts_with(format!("{n} 0 obj").as_bytes()), "object {n} is at {off}");
        }
    }

    #[test]
    fn pages_sizes_fonts_and_opacity_are_written() {
        let pdf = export_pdf(&sample());
        let text = String::from_utf8_lossy(&pdf).into_owned();
        assert!(text.contains("/Count 2"));
        assert!(text.contains("/MediaBox [0 0 595.28 841.89]"));
        assert!(text.contains("/MediaBox [0 0 841.89 595.28]"), "a rotated page is written in its displayed size");
        assert!(text.contains("/BaseFont /Times-Roman"));
        assert!(text.contains("/BaseFont /Helvetica-Bold"), "the stamp label is bold");
        assert!(text.contains("/G40 << /ca 0.4 /CA 0.4 >>"), "the highlight's opacity");
        assert!(text.contains(" Tj ET"));
        assert!(text.contains(" cm "), "the rotated stamp");
        assert!(text.contains(" c "), "the ellipse is made of curves");
    }

    #[test]
    fn text_is_encoded_in_win_ansi_hex() {
        // "é" is 0xE9 and the en dash 0x96; the parentheses need no escaping in a hex string.
        let pdf = export_pdf(&sample());
        let text = String::from_utf8_lossy(&pdf).into_owned();
        assert!(text.contains("48656C6C6F2028776F726C6429205C20E92096206F6B"), "{}", text.lines().find(|l| l.contains("Tj")).unwrap_or(""));
        assert_eq!(win_ansi('€'), 0x80);
        assert_eq!(win_ansi('日'), b'?');
    }

    #[test]
    fn the_title_is_utf16_in_the_info_dictionary() {
        let pdf = export_pdf(&sample());
        let text = String::from_utf8_lossy(&pdf).into_owned();
        assert!(text.contains("/Title <FEFF0043006F006E0074007200610074002000E9>"), "{text}");
    }

    #[test]
    fn widths_and_font_mapping() {
        assert_eq!(base_font("Arial", false, false), "Helvetica");
        assert_eq!(base_font("Times New Roman", true, true), "Times-BoldItalic");
        assert_eq!(base_font("Courier New", false, true), "Courier-Oblique");
        assert_eq!(base_font("Segoe UI Variable Sans", false, false), "Helvetica");
        assert!((text_width("Hello", "Helvetica", 10.0) - 22.78).abs() < 0.01);
        assert_eq!(text_width("abc", "Courier", 10.0), 18.0);
    }

    #[test]
    fn numbers_are_trimmed() {
        assert_eq!(num(1.0), "1");
        assert_eq!(num(0.5), "0.5");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(595.28), "595.28");
    }
}
