//! SVG export of a page (`web/src/apex/apexSvg.ts`, `pageDataToSvg`): groups become nested `<g>`, clipping
//! groups a real `<clipPath>`, gradients paint servers in `<defs>`, rotation a `transform`. The first artboard
//! gives the `viewBox`.

use std::collections::HashMap;

use crate::doc::Doc;
use crate::element::{Element, Fill, Kind, PathPoint};

/// Options of [`page_to_svg`].
#[derive(Debug, Clone, Copy)]
pub struct SvgOpts {
    /// Decimal places of the coordinates (0..=6).
    pub precision: u32,
    /// No fixed width / height on the root: a viewBox only.
    pub responsive: bool,
}

impl Default for SvgOpts {
    fn default() -> Self {
        Self { precision: 3, responsive: false }
    }
}

struct Ctx {
    pow: f64,
    defs: Vec<String>,
}

impl Ctx {
    fn num(&self, n: f64) -> String {
        let v = (n * self.pow).round() / self.pow;
        // `-0` prints as "0", whole numbers without a fraction (as JS does).
        if v == 0.0 {
            "0".into()
        } else {
            format!("{v}")
        }
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The `d` attribute of a point list (`pathToD`).
pub fn path_to_d(points: &[PathPoint], closed: bool, precision: u32) -> String {
    let cx = Ctx { pow: 10f64.powi(precision.min(6) as i32), defs: Vec::new() };
    path_d(&cx, points, closed)
}

fn path_d(cx: &Ctx, points: &[PathPoint], closed: bool) -> String {
    if points.is_empty() {
        return String::new();
    }
    let mut out: Vec<String> = Vec::new();
    let mut sub_start = 0usize;
    let ho = |p: &PathPoint| p.h_out.unwrap_or([0.0, 0.0]);
    let hi = |p: &PathPoint| p.h_in.unwrap_or([0.0, 0.0]);
    let curve = |a: &PathPoint, b: &PathPoint| {
        format!(
            "C {} {} {} {} {} {}",
            cx.num(a.x + ho(a)[0]),
            cx.num(a.y + ho(a)[1]),
            cx.num(b.x + hi(b)[0]),
            cx.num(b.y + hi(b)[1]),
            cx.num(b.x),
            cx.num(b.y)
        )
    };
    let close_sub = |out: &mut Vec<String>, end: usize, start: usize| {
        if closed && end > start {
            out.push(curve(&points[end], &points[start]));
            out.push("Z".into());
        }
    };
    out.push(format!("M {} {}", cx.num(points[0].x), cx.num(points[0].y)));
    for i in 1..points.len() {
        if points[i].is_move() {
            close_sub(&mut out, i - 1, sub_start);
            out.push(format!("M {} {}", cx.num(points[i].x), cx.num(points[i].y)));
            sub_start = i;
            continue;
        }
        out.push(curve(&points[i - 1], &points[i]));
    }
    close_sub(&mut out, points.len() - 1, sub_start);
    out.join(" ")
}

fn fill_attrs(cx: &mut Ctx, el: &Element) -> String {
    match &el.fill {
        Fill::None | Fill::Other(_) => "fill=\"none\"".into(),
        Fill::Solid { color, opacity } => {
            let mut s = format!("fill=\"{}\"", esc(color));
            if *opacity < 100.0 {
                s.push_str(&format!(" fill-opacity=\"{}\"", cx.num(opacity / 100.0)));
            }
            s
        }
        Fill::Linear { stops, angle } => grad(cx, el, stops, Some(*angle)),
        Fill::Radial { stops, .. } => grad(cx, el, stops, None),
    }
}

fn grad(cx: &mut Ctx, el: &Element, stops: &[crate::element::Stop], linear_angle: Option<f64>) -> String {
    let gid = format!("grad-{}", el.id);
    let mut sorted: Vec<&crate::element::Stop> = stops.iter().collect();
    sorted.sort_by(|a, b| a.position.total_cmp(&b.position));
    let stops_s: String = sorted
        .iter()
        .map(|s| {
            let op = if s.opacity < 100.0 { format!(" stop-opacity=\"{}\"", cx.num(s.opacity / 100.0)) } else { String::new() };
            format!("<stop offset=\"{}\" stop-color=\"{}\"{}/>", cx.num(s.position), esc(&s.color), op)
        })
        .collect();
    match linear_angle {
        Some(angle) => {
            let a = angle.to_radians();
            let (dx, dy) = (a.cos() / 2.0, a.sin() / 2.0);
            cx.defs.push(format!(
                "<linearGradient id=\"{gid}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{stops_s}</linearGradient>",
                cx.num(0.5 - dx),
                cx.num(0.5 - dy),
                cx.num(0.5 + dx),
                cx.num(0.5 + dy)
            ));
        }
        None => cx.defs.push(format!("<radialGradient id=\"{gid}\" cx=\"0.5\" cy=\"0.5\" r=\"0.5\">{stops_s}</radialGradient>")),
    }
    format!("fill=\"url(#{gid})\"")
}

fn stroke_attrs(cx: &Ctx, el: &Element) -> String {
    let Some(s) = el.stroke.as_ref().filter(|s| s.width > 0.0) else { return String::new() };
    let mut a = format!(" stroke=\"{}\" stroke-width=\"{}\"", esc(&s.color), cx.num(s.width));
    if s.opacity < 100.0 {
        a.push_str(&format!(" stroke-opacity=\"{}\"", cx.num(s.opacity / 100.0)));
    }
    if !s.dash_array.is_empty() {
        let d: Vec<String> = s.dash_array.iter().map(|v| cx.num(*v)).collect();
        a.push_str(&format!(" stroke-dasharray=\"{}\"", d.join(" ")));
    }
    if let Some(c) = s.cap.as_deref().filter(|c| *c != "butt") {
        a.push_str(&format!(" stroke-linecap=\"{c}\""));
    }
    if let Some(j) = s.join.as_deref().filter(|j| *j != "miter") {
        a.push_str(&format!(" stroke-linejoin=\"{j}\""));
    }
    if s.join.as_deref().is_none_or(|j| j == "miter") {
        if let Some(m) = s.miter_limit {
            a.push_str(&format!(" stroke-miterlimit=\"{}\"", cx.num(m)));
        }
    }
    a
}

fn blend_attr(el: &Element) -> String {
    match el.blend.as_deref() {
        None | Some("normal") | Some("source-over") | Some("") => String::new(),
        Some(b) => format!(" style=\"mix-blend-mode:{}\"", esc(b)),
    }
}

fn element_svg(cx: &mut Ctx, el: &Element) -> String {
    let mut common: Vec<String> = Vec::new();
    if el.opacity < 100.0 {
        common.push(format!("opacity=\"{}\"", cx.num(el.opacity / 100.0)));
    }
    if el.rotation != 0.0 {
        common.push(format!("transform=\"rotate({} {} {})\"", cx.num(el.rotation), cx.num(el.x + el.w / 2.0), cx.num(el.y + el.h / 2.0)));
    }
    let c = format!("{}{}", if common.is_empty() { String::new() } else { format!(" {}", common.join(" ")) }, blend_attr(el));
    let f = fill_attrs(cx, el);
    let s = stroke_attrs(cx, el);
    match el.kind() {
        Kind::Rect => {
            if let Some(corners) = el.corners.filter(|c| c.iter().any(|v| *v > 0.0)) {
                let (x, y, w, h) = (el.x, el.y, el.w, el.h);
                let cs: Vec<f64> = corners.iter().map(|v| v.max(0.0).min(w / 2.0).min(h / 2.0)).collect();
                let arc = |cx: &Ctx, r: f64, ex: f64, ey: f64| if r > 0.0 { format!("A {} {} 0 0 1 {} {} ", cx.num(r), cx.num(r), cx.num(ex), cx.num(ey)) } else { String::new() };
                let d = format!(
                    "M {} {} L {} {} {}L {} {} {}L {} {} {}L {} {} {}Z",
                    cx.num(x + cs[0]),
                    cx.num(y),
                    cx.num(x + w - cs[1]),
                    cx.num(y),
                    arc(cx, cs[1], x + w, y + cs[1]),
                    cx.num(x + w),
                    cx.num(y + h - cs[2]),
                    arc(cx, cs[2], x + w - cs[2], y + h),
                    cx.num(x + cs[3]),
                    cx.num(y + h),
                    arc(cx, cs[3], x, y + h - cs[3]),
                    cx.num(x),
                    cx.num(y + cs[0]),
                    arc(cx, cs[0], x + cs[0], y),
                );
                return format!("<path d=\"{d}\" {f}{s}{c}/>");
            }
            let rx = match el.corner_radius.filter(|r| *r > 0.0) {
                Some(r) => format!(" rx=\"{}\"", cx.num(r)),
                None => String::new(),
            };
            format!("<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"{rx} {f}{s}{c}/>", cx.num(el.x), cx.num(el.y), cx.num(el.w), cx.num(el.h))
        }
        Kind::Ellipse => format!(
            "<ellipse cx=\"{}\" cy=\"{}\" rx=\"{}\" ry=\"{}\" {f}{s}{c}/>",
            cx.num(el.x + el.w / 2.0),
            cx.num(el.y + el.h / 2.0),
            cx.num(el.w / 2.0),
            cx.num(el.h / 2.0)
        ),
        Kind::Path => format!("<path d=\"{}\" {f}{s}{c}/>", path_d(cx, el.pts(), el.is_closed())),
        Kind::Image => {
            let src = el.extra.get("src").and_then(|v| v.as_str()).unwrap_or("");
            format!("<image x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" href=\"{}\" preserveAspectRatio=\"none\"{c}/>", cx.num(el.x), cx.num(el.y), cx.num(el.w), cx.num(el.h), esc(src))
        }
        Kind::Text => {
            let align = el.align.as_deref().unwrap_or("left");
            let anchor = match align {
                "center" => "middle",
                "right" => "end",
                _ => "start",
            };
            let ax = match align {
                "center" => el.x + el.w / 2.0,
                "right" => el.x + el.w,
                _ => el.x,
            };
            let fill_c = match &el.fill {
                Fill::Solid { color, .. } => color.clone(),
                _ => "#000000".into(),
            };
            let size = el.font_size.unwrap_or(16.0);
            let text = el.text.clone().unwrap_or_default();
            let tspans: String = text
                .split('\n')
                .enumerate()
                .map(|(i, ln)| format!("<tspan x=\"{}\" dy=\"{}\">{}</tspan>", cx.num(ax), if i == 0 { cx.num(size) } else { cx.num(size * 1.25) }, esc(ln)))
                .collect();
            format!(
                "<text x=\"{}\" y=\"{}\" font-family=\"{}\" font-size=\"{}\" font-weight=\"{}\"{} text-anchor=\"{anchor}\" fill=\"{}\"{c}>{tspans}</text>",
                cx.num(ax),
                cx.num(el.y),
                esc(el.font_family.as_deref().unwrap_or("Inter")),
                cx.num(size),
                cx.num(el.font_weight.unwrap_or(400.0)),
                if el.italic == Some(true) { " font-style=\"italic\"" } else { "" },
                esc(&fill_c)
            )
        }
        _ => String::new(),
    }
}

/// The SVG document of the page's first artboard.
pub fn page_to_svg(doc: &Doc, opts: SvgOpts) -> String {
    let mut cx = Ctx { pow: 10f64.powi(opts.precision.min(6) as i32), defs: Vec::new() };
    let ab = doc.artboards.first();
    let (vx, vy, vw, vh) = ab.map_or((0.0, 0.0, 1000.0, 1000.0), |a| (a.x, a.y, a.width, a.height));
    let mut by_parent: HashMap<String, Vec<&Element>> = HashMap::new();
    for e in &doc.elements {
        by_parent.entry(e.parent_id.clone().unwrap_or_default()).or_default().push(e);
    }
    for v in by_parent.values_mut() {
        v.sort_by(|a, b| a.z_index.total_cmp(&b.z_index));
    }
    let body = emit(&mut cx, &by_parent, "", 1, None).join("\n");
    let bg = match ab.filter(|a| !a.background.is_empty() && a.background != "transparent") {
        Some(a) => format!("  <rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\"/>\n", cx.num(vx), cx.num(vy), cx.num(vw), cx.num(vh), esc(&a.background)),
        None => String::new(),
    };
    let defs = if cx.defs.is_empty() { String::new() } else { format!("  <defs>{}</defs>\n", cx.defs.join("")) };
    let size = if opts.responsive { String::new() } else { format!(" width=\"{}\" height=\"{}\"", cx.num(vw), cx.num(vh)) };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\"{size} viewBox=\"{} {} {} {}\">\n{defs}{bg}{body}{}</svg>\n",
        cx.num(vx),
        cx.num(vy),
        cx.num(vw),
        cx.num(vh),
        if body.is_empty() { "" } else { "\n" }
    )
}

fn mask_leaves<'a>(by_parent: &HashMap<String, Vec<&'a Element>>, el: &'a Element) -> Vec<&'a Element> {
    if el.is_container() {
        by_parent.get(&el.id).map(|k| k.iter().flat_map(|c| mask_leaves(by_parent, c)).collect()).unwrap_or_default()
    } else {
        vec![el]
    }
}

fn emit(cx: &mut Ctx, by_parent: &HashMap<String, Vec<&Element>>, parent: &str, depth: usize, exclude: Option<&str>) -> Vec<String> {
    let pad = "  ".repeat(depth);
    let mut out = Vec::new();
    let Some(kids) = by_parent.get(parent) else { return out };
    for el in kids {
        if !el.visible || Some(el.id.as_str()) == exclude {
            continue;
        }
        if el.is_container() {
            let mut attrs = vec![format!("id=\"{}\"", esc(&el.id))];
            if !el.name.is_empty() {
                attrs.push(format!("data-name=\"{}\"", esc(&el.name)));
            }
            if el.opacity < 100.0 {
                attrs.push(format!("opacity=\"{}\"", cx.num(el.opacity / 100.0)));
            }
            let sub = by_parent.get(&el.id).cloned().unwrap_or_default();
            let mask = if el.ty == "group" && el.clipped == Some(true) && sub.len() >= 2 { sub.last().copied() } else { None };
            if let Some(m) = mask {
                let cid = format!("clip-{}", el.id);
                let shapes: String = mask_leaves(by_parent, m).into_iter().map(|s| element_svg(cx, s)).collect();
                cx.defs.push(format!("<clipPath id=\"{}\">{shapes}</clipPath>", esc(&cid)));
                attrs.push(format!("clip-path=\"url(#{})\"", esc(&cid)));
            }
            let inner = emit(cx, by_parent, &el.id, depth + 1, mask.map(|m| m.id.as_str()));
            if inner.is_empty() {
                continue;
            }
            out.push(format!("{pad}<g {}{}>", attrs.join(" "), blend_attr(el)));
            out.extend(inner);
            out.push(format!("{pad}</g>"));
        } else {
            let s = element_svg(cx, el);
            if !s.is_empty() {
                out.push(format!("{pad}{s}"));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::Stroke;

    fn doc_with(els: Vec<Element>) -> Doc {
        let mut d = Doc::blank("ab");
        d.elements = els;
        d
    }

    #[test]
    fn a_rect_exports_with_fill_stroke_rotation_and_the_artboard_viewbox() {
        let mut r = Element::with_type("r1", "rect", "R");
        (r.x, r.y, r.w, r.h) = (10.0, 20.0, 100.0, 50.0);
        r.corner_radius = Some(8.0);
        r.fill = Fill::Solid { color: "#ff0000".into(), opacity: 50.0 };
        let mut s = Stroke::new("#000000", 2.5);
        s.cap = Some("round".into());
        r.stroke = Some(s);
        r.rotation = 30.0;
        r.opacity = 80.0;
        let svg = page_to_svg(&doc_with(vec![r]), SvgOpts::default());
        assert!(svg.contains("viewBox=\"80 80 1920 1080\""), "{svg}");
        assert!(svg.contains("width=\"1920\" height=\"1080\""));
        assert!(svg.contains("<rect x=\"10\" y=\"20\" width=\"100\" height=\"50\" rx=\"8\" fill=\"#ff0000\" fill-opacity=\"0.5\" stroke=\"#000000\" stroke-width=\"2.5\" stroke-linecap=\"round\" opacity=\"0.8\" transform=\"rotate(30 60 45)\"/>"), "{svg}");
        assert!(svg.contains("<rect x=\"80\" y=\"80\" width=\"1920\" height=\"1080\" fill=\"white\"/>"));
    }

    #[test]
    fn paths_export_cubic_segments_and_close_with_the_curve_back() {
        let mut a = PathPoint::at(0.0, 0.0);
        a.h_out = Some([10.0, 0.0]);
        let b = PathPoint::at(100.0, 0.0);
        let c = PathPoint::at(100.0, 100.0);
        let d = path_to_d(&[a, b, c], true, 3);
        assert_eq!(d, "M 0 0 C 10 0 100 0 100 0 C 100 0 100 100 100 100 C 100 100 0 0 0 0 Z");
        assert_eq!(path_to_d(&[], true, 3), "");
    }

    #[test]
    fn groups_gradients_hidden_elements_and_clip_masks() {
        let mut g = Element::with_type("g1", "group", "G");
        g.clipped = Some(true);
        let mut a = Element::with_type("a", "ellipse", "A");
        (a.w, a.h) = (100.0, 100.0);
        a.parent_id = Some("g1".into());
        a.fill = Fill::Linear { stops: vec![crate::element::Stop { color: "#000".into(), opacity: 100.0, position: 0.0 }, crate::element::Stop { color: "#fff".into(), opacity: 50.0, position: 1.0 }], angle: 0.0 };
        let mut mask = Element::with_type("m", "rect", "M");
        (mask.w, mask.h) = (50.0, 50.0);
        mask.parent_id = Some("g1".into());
        mask.z_index = 1.0;
        let mut hidden = Element::with_type("h", "rect", "H");
        hidden.visible = false;
        let svg = page_to_svg(&doc_with(vec![g, a, mask, hidden]), SvgOpts { precision: 2, responsive: true });
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox="), "{svg}");
        assert!(svg.contains("<linearGradient id=\"grad-a\" x1=\"0\" y1=\"0.5\" x2=\"1\" y2=\"0.5\">"), "{svg}");
        assert!(svg.contains("stop-opacity=\"0.5\""));
        assert!(svg.contains("<clipPath id=\"clip-g1\"><rect"), "{svg}");
        assert!(svg.contains("<g id=\"g1\" data-name=\"G\" clip-path=\"url(#clip-g1)\">"));
        assert!(!svg.contains("id=\"h\"") && svg.matches("<rect").count() == 2, "hidden skipped, the mask only in clipPath (+ background): {svg}");
    }

    #[test]
    fn text_exports_one_tspan_per_line_and_escapes() {
        let mut t = Element::with_type("t", "text", "T");
        (t.x, t.y, t.w, t.h) = (5.0, 6.0, 80.0, 40.0);
        t.text = Some("a<b\nc".into());
        t.font_size = Some(20.0);
        t.align = Some("center".into());
        t.fill = Fill::solid("#112233");
        let svg = page_to_svg(&doc_with(vec![t]), SvgOpts::default());
        assert!(svg.contains("text-anchor=\"middle\""));
        assert!(svg.contains("<tspan x=\"45\" dy=\"20\">a&lt;b</tspan><tspan x=\"45\" dy=\"25\">c</tspan>"), "{svg}");
    }
}
