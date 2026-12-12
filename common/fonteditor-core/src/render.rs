//! Rendering through a [`Surface`]: the portable drawing abstraction the Windows control (Canvas v2) and the tests
//! implement. The glyph editor canvas, the overview cells, the text preview and the kerning preview all draw
//! through it, so they look the same on every client.

use std::collections::HashMap;

use crate::geometry::{segment_controls, Contour};
use crate::model::{FontData, FontGlyph, FontPoint};

/// A colour with alpha, 8 bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }
    /// The same colour with its alpha replaced.
    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }
}

/// One path command (absolute coordinates).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PathCmd {
    Move(f64, f64),
    Line(f64, f64),
    Cubic(f64, f64, f64, f64, f64, f64),
    Close,
}

/// A path: sub-paths of lines and cubic Beziers.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Path(pub Vec<PathCmd>);

impl Path {
    pub fn new() -> Self {
        Self(Vec::new())
    }
    pub fn move_to(&mut self, x: f64, y: f64) {
        self.0.push(PathCmd::Move(x, y));
    }
    pub fn line_to(&mut self, x: f64, y: f64) {
        self.0.push(PathCmd::Line(x, y));
    }
    pub fn cubic_to(&mut self, c1: (f64, f64), c2: (f64, f64), p: (f64, f64)) {
        self.0.push(PathCmd::Cubic(c1.0, c1.1, c2.0, c2.1, p.0, p.1));
    }
    pub fn close(&mut self) {
        self.0.push(PathCmd::Close);
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// A rectangle (a closed four-corner sub-path).
    pub fn rect(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.move_to(x, y);
        self.line_to(x + w, y);
        self.line_to(x + w, y + h);
        self.line_to(x, y + h);
        self.close();
    }
    /// A circle as four cubic arcs.
    pub fn circle(&mut self, cx: f64, cy: f64, r: f64) {
        let k = 0.5523 * r;
        self.move_to(cx + r, cy);
        self.cubic_to((cx + r, cy + k), (cx + k, cy + r), (cx, cy + r));
        self.cubic_to((cx - k, cy + r), (cx - r, cy + k), (cx - r, cy));
        self.cubic_to((cx - r, cy - k), (cx - k, cy - r), (cx, cy - r));
        self.cubic_to((cx + k, cy - r), (cx + r, cy - k), (cx + r, cy));
        self.close();
    }
}

/// What a client draws on: filled and stroked paths, and one line of text.
pub trait Surface {
    /// Fills `path` (even-odd when `even_odd`, non-zero otherwise).
    fn fill_path(&mut self, path: &Path, color: Rgba, even_odd: bool);
    /// Strokes `path` with a line `width` in pixels and an optional dash pattern (pixels).
    fn stroke_path(&mut self, path: &Path, color: Rgba, width: f64, dash: &[f64]);
    /// One line of text, `x` its left edge (or its right edge when `right`) and `baseline_y` its baseline.
    fn text(&mut self, text: &str, x: f64, baseline_y: f64, size: f64, color: Rgba, right: bool);
}

/// The colours of the editing surfaces (a client maps its theme onto them).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub background: Rgba,
    pub text: Rgba,
    pub text_dim: Rgba,
    pub accent: Rgba,
    /// The handle colour (the blue of the web editor).
    pub handle: Rgba,
    pub guide: Rgba,
    pub guide_metric: Rgba,
    pub baseline: Rgba,
    pub origin: Rgba,
    pub em_band: Rgba,
    pub grid: Rgba,
    pub point_outline: Rgba,
    pub point_corner: Rgba,
    pub point_smooth: Rgba,
}

impl Palette {
    /// The dark palette of the web editor (`ui/theme.ts`).
    pub fn dark() -> Self {
        Self {
            background: Rgba::rgb(0x1e, 0x1e, 0x1e),
            text: Rgba::rgb(0xd6, 0xd6, 0xd6),
            text_dim: Rgba::rgb(0x8e, 0x8e, 0x8e),
            accent: Rgba::rgb(0x5a, 0x9b, 0xdc),
            handle: Rgba::rgb(0x5a, 0x9b, 0xdc),
            guide: Rgba::new(142, 142, 142, 140),
            guide_metric: Rgba::new(90, 155, 220, 140),
            baseline: Rgba::new(214, 214, 214, 204),
            origin: Rgba::new(214, 214, 214, 128),
            em_band: Rgba::new(255, 255, 255, 9),
            grid: Rgba::new(255, 255, 255, 13),
            point_outline: Rgba::rgb(0x1e, 0x1e, 0x1e),
            point_corner: Rgba::rgb(0xc9, 0xc9, 0xc9),
            point_smooth: Rgba::rgb(0x8e, 0x8e, 0x8e),
        }
    }
}

/// A point of the font plane mapped to pixels.
pub type Map<'a> = &'a dyn Fn(f64, f64) -> (f64, f64);

/// Appends the contours of a glyph to `path`, mapped to pixels by `tx` (the web's `buildGlyphPath`).
pub fn glyph_path(path: &mut Path, contours: &[Contour], tx: Map) {
    for contour in contours {
        if contour.len() < 2 {
            continue;
        }
        let first = &contour[0];
        let (sx, sy) = tx(first.x, first.y);
        path.move_to(sx, sy);
        for i in 0..contour.len() {
            let a = &contour[i];
            let b = &contour[(i + 1) % contour.len()];
            let (c1, c2, curved) = segment_controls(a, b);
            let (bx, by) = tx(b.x, b.y);
            if curved {
                path.cubic_to(tx(c1[0], c1[1]), tx(c2[0], c2[1]), (bx, by));
            } else {
                path.line_to(bx, by);
            }
        }
        path.close();
    }
}

/// The path of a glyph's contours.
pub fn glyph_to_path(contours: &[Contour], tx: Map) -> Path {
    let mut p = Path::new();
    glyph_path(&mut p, contours, tx);
    p
}

/// An overview cell: the glyph centred in a `size` square, or its template character greyed when it is not
/// drawn yet. `(x, y)` is the cell's top-left corner.
pub fn render_cell(s: &mut dyn Surface, font: &FontData, cp: u32, x: f64, y: f64, size: f64, pal: &Palette) {
    let upem = if font.units_per_em > 0.0 { font.units_per_em } else { 1000.0 };
    match font.glyph(cp).filter(|g| !g.contours.is_empty()) {
        Some(g) => {
            let scale = size * 0.62 / upem;
            let ox = x + (size - g.advance * scale) / 2.0;
            let oy = y + size * 0.74;
            let path = glyph_to_path(&g.contours, &|px, py| (ox + px * scale, oy - py * scale));
            s.fill_path(&path, pal.text, true);
        }
        None => {
            if let Some(ch) = char::from_u32(cp).filter(|c| !c.is_control() && *c != ' ') {
                let mut buf = [0u8; 4];
                let label: &str = ch.encode_utf8(&mut buf);
                let size_px = (size * 0.56).round();
                s.text(label, x + size / 2.0 - size_px * 0.27, y + size * 0.72, size_px, pal.text_dim.with_alpha(72), false);
            }
        }
    }
}

// ── The glyph editor canvas ─────────────────────────────────────────────────────

/// How the glyph editor maps the font plane to the canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub zoom: f64,
    pub pan_x: f64,
    pub pan_y: f64,
}

impl Default for View {
    fn default() -> Self {
        Self { zoom: 0.4, pan_x: 120.0, pan_y: 420.0 }
    }
}

impl View {
    pub fn to_screen(&self, x: f64, y: f64) -> (f64, f64) {
        (self.pan_x + x * self.zoom, self.pan_y - y * self.zoom)
    }
    pub fn to_font(&self, sx: f64, sy: f64) -> (f64, f64) {
        ((sx - self.pan_x) / self.zoom, (self.pan_y - sy) / self.zoom)
    }
    /// Zooms by `factor` around the screen point `(sx, sy)` (limits 0.03 to 12, as the web).
    pub fn zoom_at(&mut self, sx: f64, sy: f64, factor: f64) {
        let nz = (self.zoom * factor).clamp(0.03, 12.0);
        let k = nz / self.zoom;
        self.pan_x = sx - (sx - self.pan_x) * k;
        self.pan_y = sy - (sy - self.pan_y) * k;
        self.zoom = nz;
    }
    /// The view that fits the em box and the glyph's advance in a `w` x `h` canvas.
    pub fn fit(font: &FontData, advance: f64, w: f64, h: f64) -> Self {
        let pad = 70.0;
        let span_x = (advance + 200.0).max(font.units_per_em);
        let span_y = (font.ascender - font.descender) + 240.0;
        let zoom = ((w - pad) / span_x).min((h - pad) / span_y).clamp(0.03, 12.0);
        Self { zoom, pan_x: (w - advance * zoom) / 2.0, pan_y: h / 2.0 + (font.ascender + font.descender) / 2.0 * zoom }
    }
}

/// The vertical guides a user can drag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MetricKey {
    Ascender,
    CapHeight,
    XHeight,
    Descender,
}

impl MetricKey {
    pub const ALL: [MetricKey; 4] = [MetricKey::Ascender, MetricKey::CapHeight, MetricKey::XHeight, MetricKey::Descender];

    pub fn value(self, f: &FontData) -> f64 {
        match self {
            MetricKey::Ascender => f.ascender,
            MetricKey::CapHeight => f.cap_height,
            MetricKey::XHeight => f.x_height,
            MetricKey::Descender => f.descender,
        }
    }

    pub fn set(self, f: &mut FontData, v: f64) {
        match self {
            MetricKey::Ascender => f.ascender = v,
            MetricKey::CapHeight => f.cap_height = v,
            MetricKey::XHeight => f.x_height = v,
            MetricKey::Descender => f.descender = v,
        }
    }

    /// Keeps the guides ordered: descender < 0 < xHeight < capHeight < ascender.
    pub fn clamp(self, f: &FontData, v: f64) -> f64 {
        match self {
            MetricKey::Ascender => v.max(f.cap_height + 10.0),
            MetricKey::CapHeight => v.max(f.x_height + 10.0).min(f.ascender - 10.0),
            MetricKey::XHeight => v.max(10.0).min(f.cap_height - 10.0),
            MetricKey::Descender => v.min(-10.0),
        }
    }
}

/// A guide under the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Guide {
    Metric(MetricKey),
    Advance,
}

/// The labels the canvas writes next to the guides (localised by the client).
#[derive(Debug, Clone, PartialEq)]
pub struct GuideLabels {
    pub ascender: String,
    pub cap_height: String,
    pub x_height: String,
    pub baseline: String,
    pub descender: String,
}

impl Default for GuideLabels {
    fn default() -> Self {
        Self { ascender: "Ascender".into(), cap_height: "Cap height".into(), x_height: "x-height".into(), baseline: "Baseline".into(), descender: "Descender".into() }
    }
}

/// What the glyph canvas shows besides the font.
pub struct CanvasScene<'a> {
    pub font: &'a FontData,
    pub cp: u32,
    pub view: View,
    pub width: f64,
    pub height: f64,
    pub tool: crate::interaction::Tool,
    pub selected_contours: &'a std::collections::BTreeSet<usize>,
    pub selected_points: &'a std::collections::BTreeSet<(usize, usize)>,
    pub show_fill: bool,
    pub show_grid: bool,
    pub hot_guide: Option<Guide>,
    pub pen: Option<&'a [FontPoint]>,
    pub pen_mouse: Option<(f64, f64)>,
    pub pencil: Option<&'a [(f64, f64)]>,
    pub shape_draft: Option<(f64, f64, f64, f64)>,
    pub marquee: Option<(f64, f64, f64, f64)>,
    pub labels: &'a GuideLabels,
}

fn line(s: &mut dyn Surface, (x0, y0): (f64, f64), (x1, y1): (f64, f64), color: Rgba, width: f64, dash: &[f64]) {
    let mut p = Path::new();
    p.move_to(x0, y0);
    p.line_to(x1, y1);
    s.stroke_path(&p, color, width, dash);
}

/// Draws the glyph editor canvas (the web's `useCanvasRender`).
pub fn render_canvas(s: &mut dyn Surface, sc: &CanvasScene, pal: &Palette) {
    use crate::interaction::Tool;
    let (cw, ch) = (sc.width, sc.height);
    let font = sc.font;
    let v = sc.view;
    let mut bg = Path::new();
    bg.rect(0.0, 0.0, cw, ch);
    s.fill_path(&bg, pal.background, false);

    let glyph = font.glyph(sc.cp);
    let adv = glyph.map_or_else(|| crate::geometry::default_advance(font, sc.cp), |g| g.advance);

    // The em band between the origin and the advance.
    let (bx0, by0) = v.to_screen(0.0, font.ascender);
    let (bx1, by1) = v.to_screen(adv, font.descender);
    let mut band = Path::new();
    band.rect(bx0, by0, bx1 - bx0, by1 - by0);
    s.fill_path(&band, pal.em_band, false);

    // The unit grid.
    if sc.show_grid && v.zoom > 0.12 {
        let step = if 100.0 * v.zoom >= 24.0 { 50.0 } else { 100.0 };
        let (fx0, fy1) = v.to_font(0.0, ch);
        let (fx1, fy0) = v.to_font(cw, 0.0);
        let mut x = (fx0 / step).floor() * step;
        while x <= fx1 {
            let (sx, _) = v.to_screen(x, 0.0);
            line(s, (sx, 0.0), (sx, ch), pal.grid, 1.0, &[]);
            x += step;
        }
        let mut y = (fy1 / step).floor() * step;
        while y <= fy0 {
            let (_, sy) = v.to_screen(0.0, y);
            line(s, (0.0, sy), (cw, sy), pal.grid, 1.0, &[]);
            y += step;
        }
    }

    // The vertical metrics: the hot one is highlighted and gets a grab knob.
    let lines: [(Option<MetricKey>, f64, &str, Rgba); 5] = [
        (Some(MetricKey::Ascender), font.ascender, &sc.labels.ascender, pal.guide_metric),
        (Some(MetricKey::CapHeight), font.cap_height, &sc.labels.cap_height, pal.guide),
        (Some(MetricKey::XHeight), font.x_height, &sc.labels.x_height, pal.guide),
        (None, 0.0, &sc.labels.baseline, pal.baseline),
        (Some(MetricKey::Descender), font.descender, &sc.labels.descender, pal.guide_metric),
    ];
    for (key, y, label, color) in lines {
        let hot = key.is_some() && sc.hot_guide == key.map(Guide::Metric);
        let (_, sy) = v.to_screen(0.0, y);
        line(s, (0.0, sy), (cw, sy), if hot { pal.accent } else { color }, if hot { 1.5 } else { 1.0 }, &[]);
        let text = if key.is_some() { format!("{label} {}", y.round()) } else { label.to_string() };
        s.text(&text, 6.0, sy - 3.0, 10.0, if hot { pal.accent } else { pal.text_dim }, false);
        if hot {
            let mut knob = Path::new();
            knob.rect(cw - 12.0, sy - 3.0, 8.0, 6.0);
            s.fill_path(&knob, pal.accent, false);
        }
    }

    // The origin and the advance lines (the advance one is draggable).
    let adv_w = if sc.hot_guide == Some(Guide::Advance) { 2.5 } else { 1.5 };
    let (ox, _) = v.to_screen(0.0, 0.0);
    line(s, (ox, 0.0), (ox, ch), pal.origin, 1.0, &[]);
    let (ax, _) = v.to_screen(adv, 0.0);
    line(s, (ax, 0.0), (ax, ch), pal.accent, adv_w, &[]);
    s.text(&format!("{}", adv.round()), ax + 4.0, 14.0, 10.0, pal.accent, false);

    // The contours.
    if let Some(g) = glyph {
        draw_glyph(s, g, sc, pal);
    }
    draw_overlays(s, sc, pal, matches!(sc.tool, Tool::Rect));
}

fn draw_glyph(s: &mut dyn Surface, g: &FontGlyph, sc: &CanvasScene, pal: &Palette) {
    use crate::interaction::Tool;
    let v = sc.view;
    let tx = |x: f64, y: f64| v.to_screen(x, y);
    let mut sel_contours = sc.selected_contours.clone();
    sel_contours.extend(sc.selected_points.iter().map(|(c, _)| *c));
    let select_tool = sc.tool == Tool::Select;
    if sc.show_fill && !g.contours.is_empty() {
        let path = glyph_to_path(&g.contours, &tx);
        s.fill_path(&path, pal.text.with_alpha(if select_tool { 209 } else { 64 }), true);
    }
    for (ci, c) in g.contours.iter().enumerate() {
        let path = glyph_to_path(std::slice::from_ref(c), &tx);
        let selected = sel_contours.contains(&ci);
        let color = if selected {
            pal.accent
        } else if sc.show_fill && select_tool {
            Rgba::new(0, 0, 0, 89)
        } else {
            pal.text_dim
        };
        s.stroke_path(&path, color, if selected { 1.5 } else { 1.0 }, &[]);
    }
    let show_pts = matches!(sc.tool, Tool::Node | Tool::Pen) || !sel_contours.is_empty();
    if !show_pts {
        return;
    }
    for (ci, c) in g.contours.iter().enumerate() {
        let in_sel = sel_contours.contains(&ci);
        for (pi, p) in c.iter().enumerate() {
            let is_sel = sc.selected_points.contains(&(ci, pi));
            let (px, py) = tx(p.x, p.y);
            if (in_sel || is_sel) && sc.tool == Tool::Node {
                for h in [p.h_in, p.h_out].into_iter().flatten() {
                    let (hx, hy) = tx(h[0], h[1]);
                    line(s, (px, py), (hx, hy), pal.handle.with_alpha(153), 1.0, &[]);
                    let mut dot = Path::new();
                    dot.circle(hx, hy, 3.0);
                    s.fill_path(&dot, pal.handle, false);
                }
            }
            let fill = if is_sel {
                pal.accent
            } else if p.has_handles() {
                pal.point_smooth
            } else {
                pal.point_corner
            };
            let mut shape = Path::new();
            if p.has_handles() {
                shape.circle(px, py, 3.5);
            } else {
                shape.rect(px - 3.0, py - 3.0, 6.0, 6.0);
            }
            s.fill_path(&shape, fill, false);
            s.stroke_path(&shape, pal.point_outline, 1.0, &[]);
        }
    }
}

fn draw_overlays(s: &mut dyn Surface, sc: &CanvasScene, pal: &Palette, rect_tool: bool) {
    let v = sc.view;
    let tx = |x: f64, y: f64| v.to_screen(x, y);
    // The pen in progress.
    if let Some(pts) = sc.pen.filter(|p| !p.is_empty()) {
        let mut path = Path::new();
        let (p0x, p0y) = tx(pts[0].x, pts[0].y);
        path.move_to(p0x, p0y);
        for w in pts.windows(2) {
            let (c1, c2, _) = segment_controls(&w[0], &w[1]);
            path.cubic_to(tx(c1[0], c1[1]), tx(c2[0], c2[1]), tx(w[1].x, w[1].y));
        }
        s.stroke_path(&path, pal.accent, 1.2, &[]);
        if let Some((mx, my)) = sc.pen_mouse {
            let last = &pts[pts.len() - 1];
            let (lx, ly) = tx(last.x, last.y);
            let (m_x, m_y) = tx(mx, my);
            let mut rb = Path::new();
            rb.move_to(lx, ly);
            let c1 = last.h_out.map_or((lx, ly), |h| tx(h[0], h[1]));
            rb.cubic_to(c1, (m_x, m_y), (m_x, m_y));
            s.stroke_path(&rb, pal.accent, 1.0, &[4.0, 3.0]);
        }
        for (i, p) in pts.iter().enumerate() {
            let (px, py) = tx(p.x, p.y);
            if let Some(h) = p.h_out {
                let (hx, hy) = tx(h[0], h[1]);
                line(s, (px, py), (hx, hy), pal.handle.with_alpha(153), 1.0, &[]);
                let mut dot = Path::new();
                dot.circle(hx, hy, 2.6);
                s.fill_path(&dot, pal.handle, false);
            }
            let mut sq = Path::new();
            sq.rect(px - 3.0, py - 3.0, 6.0, 6.0);
            s.fill_path(&sq, pal.accent, false);
            if i == 0 && pts.len() >= 2 {
                let mut ring = Path::new();
                ring.circle(px, py, 7.0);
                s.stroke_path(&ring, pal.accent, 1.0, &[]);
            }
        }
    }
    // The pencil trace.
    if let Some(pts) = sc.pencil.filter(|p| p.len() >= 2) {
        let mut path = Path::new();
        let (x0, y0) = tx(pts[0].0, pts[0].1);
        path.move_to(x0, y0);
        for p in &pts[1..] {
            let (x, y) = tx(p.0, p.1);
            path.line_to(x, y);
        }
        s.stroke_path(&path, pal.accent, 1.4, &[]);
    }
    // The rectangle or ellipse being dragged.
    if let Some((x0, y0, x1, y1)) = sc.shape_draft {
        let (ax, ay) = tx(x0, y0);
        let (bx, by) = tx(x1, y1);
        let mut path = Path::new();
        if rect_tool {
            path.rect(ax.min(bx), ay.min(by), (bx - ax).abs(), (by - ay).abs());
        } else {
            let e = crate::geometry::ellipse_contour(x0, y0, x1, y1);
            glyph_path(&mut path, &[e], &tx);
        }
        s.stroke_path(&path, pal.accent, 1.0, &[4.0, 3.0]);
    }
    // The marquee.
    if let Some((x0, y0, x1, y1)) = sc.marquee {
        let (ax, ay) = tx(x0, y0);
        let (bx, by) = tx(x1, y1);
        let mut path = Path::new();
        path.rect(ax.min(bx), ay.min(by), (bx - ax).abs(), (by - ay).abs());
        s.fill_path(&path, pal.accent.with_alpha(24), false);
        s.stroke_path(&path, pal.accent, 1.0, &[4.0, 3.0]);
    }
}

// ── Text ────────────────────────────────────────────────────────────────────────

/// The advances and kerning of a font, for laying text out.
pub struct TextMetrics<'a> {
    font: &'a FontData,
    kern: HashMap<(u32, u32), f64>,
    scale: f64,
}

impl<'a> TextMetrics<'a> {
    /// Metrics of `font` at `size` pixels per em.
    pub fn new(font: &'a FontData, size: f64) -> Self {
        let upem = if font.units_per_em > 0.0 { font.units_per_em } else { 1000.0 };
        Self { font, kern: font.kerning.iter().map(|k| ((k.left, k.right), k.value)).collect(), scale: size / upem }
    }

    pub fn scale(&self) -> f64 {
        self.scale
    }

    fn upem(&self) -> f64 {
        if self.font.units_per_em > 0.0 {
            self.font.units_per_em
        } else {
            1000.0
        }
    }

    /// The advance of `cp` in pixels: a drawn glyph's, the space's, or the width of a missing-glyph box.
    pub fn advance(&self, cp: u32) -> f64 {
        let upem = self.upem();
        match self.font.glyph(cp) {
            Some(g) if !g.contours.is_empty() => g.advance * self.scale,
            Some(g) if cp == 32 => g.advance * self.scale,
            _ if cp == 32 => upem * 0.3 * self.scale,
            _ => upem * 0.45 * self.scale + 6.0,
        }
    }

    /// The kerning between two code points, in pixels.
    pub fn kern(&self, a: u32, b: Option<u32>) -> f64 {
        b.and_then(|b| self.kern.get(&(a, b))).copied().unwrap_or(0.0) * self.scale
    }

    fn run_width(&self, cps: &[u32]) -> f64 {
        cps.iter().enumerate().map(|(i, c)| self.advance(*c) + self.kern(*c, cps.get(i + 1).copied())).sum()
    }
}

/// Word-wraps `text` to `avail` pixels with the font's real advances and kerning, keeping explicit newlines
/// (the web's preview algorithm). Each line is a list of code points.
pub fn layout_text(m: &TextMetrics, text: &str, avail: f64) -> Vec<Vec<u32>> {
    let avail = avail.max(40.0);
    let mut lines: Vec<Vec<u32>> = Vec::new();
    for raw in text.split('\n') {
        let mut words: Vec<String> = Vec::new();
        let mut cur_word = String::new();
        let mut cur_space = None;
        for ch in raw.chars() {
            let is_space = ch.is_whitespace();
            if cur_space == Some(is_space) || cur_space.is_none() {
                cur_word.push(ch);
            } else {
                words.push(std::mem::take(&mut cur_word));
                cur_word.push(ch);
            }
            cur_space = Some(is_space);
        }
        if !cur_word.is_empty() {
            words.push(cur_word);
        }
        let mut cur: Vec<u32> = Vec::new();
        for word in &words {
            let wcps: Vec<u32> = word.chars().map(|c| c as u32).collect();
            let all_space = word.chars().all(char::is_whitespace);
            let mut joined = cur.clone();
            joined.extend(&wcps);
            if !cur.is_empty() && m.run_width(&joined) > avail {
                lines.push(std::mem::take(&mut cur));
                cur = if all_space { Vec::new() } else { wcps };
            } else {
                cur.extend(wcps);
            }
            // A single word longer than the line is broken glyph by glyph.
            while m.run_width(&cur) > avail && cur.len() > 1 {
                let mut overflow: Vec<u32> = Vec::new();
                while cur.len() > 1 && m.run_width(&cur) > avail {
                    if let Some(c) = cur.pop() {
                        overflow.insert(0, c);
                    }
                }
                lines.push(std::mem::take(&mut cur));
                cur = overflow;
            }
        }
        lines.push(cur);
    }
    lines
}

/// Draws laid-out `lines` with the font's glyphs; `(x, y)` is the top-left of the first line, `(line_h, size)` the
/// distance between baselines and the font size in pixels. A missing glyph is a hollow box. Returns the total height used.
pub fn render_lines(s: &mut dyn Surface, m: &TextMetrics, lines: &[Vec<u32>], (x, y): (f64, f64), (line_h, size): (f64, f64), pal: &Palette) -> f64 {
    let font = m.font;
    let scale = m.scale;
    let upem = m.upem();
    let mut baseline = y + size * 1.05;
    for cps in lines {
        let mut pen = x;
        for (i, cp) in cps.iter().enumerate() {
            match font.glyph(*cp).filter(|g| !g.contours.is_empty()) {
                Some(g) => {
                    let (px, by) = (pen, baseline);
                    let path = glyph_to_path(&g.contours, &|gx, gy| (px + gx * scale, by - gy * scale));
                    s.fill_path(&path, pal.text, true);
                }
                None if *cp != 32 => {
                    let bw = upem * 0.45 * scale;
                    let bh = (if font.cap_height > 0.0 { font.cap_height } else { upem * 0.7 }) * scale;
                    let mut b = Path::new();
                    b.rect(pen + 2.0, baseline - bh, bw, bh);
                    s.stroke_path(&b, pal.text_dim.with_alpha(128), 1.0, &[]);
                }
                None => {}
            }
            pen += m.advance(*cp) + m.kern(*cp, cps.get(i + 1).copied());
        }
        baseline += line_h;
    }
    y + lines.len() as f64 * line_h + size * 0.45
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::geometry::rect_contour;

    /// A surface that records what it was asked to draw.
    #[derive(Default)]
    pub struct Recorder {
        pub fills: Vec<(Path, Rgba, bool)>,
        pub strokes: Vec<(Path, Rgba, f64)>,
        pub texts: Vec<String>,
    }

    impl Surface for Recorder {
        fn fill_path(&mut self, path: &Path, color: Rgba, even_odd: bool) {
            self.fills.push((path.clone(), color, even_odd));
        }
        fn stroke_path(&mut self, path: &Path, color: Rgba, width: f64, _dash: &[f64]) {
            self.strokes.push((path.clone(), color, width));
        }
        fn text(&mut self, text: &str, _x: f64, _y: f64, _size: f64, _color: Rgba, _right: bool) {
            self.texts.push(text.to_string());
        }
    }

    fn font_with_a() -> FontData {
        let mut f = FontData::empty("T");
        let mut g = FontGlyph::new(65, 600.0);
        g.contours.push(rect_contour(50.0, 0.0, 550.0, 700.0));
        f.glyphs.insert("65".into(), g);
        f
    }

    #[test]
    fn a_square_glyph_becomes_a_closed_four_corner_path() {
        let path = glyph_to_path(&[rect_contour(0.0, 0.0, 10.0, 10.0)], &|x, y| (x, -y));
        assert_eq!(path.0.len(), 6);
        assert_eq!(path.0[0], PathCmd::Move(0.0, 0.0));
        assert_eq!(path.0[1], PathCmd::Line(10.0, -0.0));
        assert_eq!(path.0[2], PathCmd::Line(10.0, -10.0));
        assert_eq!(path.0.last(), Some(&PathCmd::Close));
    }

    #[test]
    fn a_drawn_cell_fills_the_glyph_and_an_empty_one_writes_its_template() {
        let f = font_with_a();
        let mut r = Recorder::default();
        render_cell(&mut r, &f, 65, 0.0, 0.0, 62.0, &Palette::dark());
        assert_eq!(r.fills.len(), 1);
        assert!(r.fills[0].2, "even-odd fill");
        let mut r = Recorder::default();
        render_cell(&mut r, &f, 66, 0.0, 0.0, 62.0, &Palette::dark());
        assert!(r.fills.is_empty());
        assert_eq!(r.texts, vec!["B".to_string()]);
    }

    #[test]
    fn the_view_maps_back_and_forth_and_zooms_around_a_point() {
        let mut v = View { zoom: 0.5, pan_x: 100.0, pan_y: 300.0 };
        let (sx, sy) = v.to_screen(200.0, 100.0);
        assert_eq!((sx, sy), (200.0, 250.0));
        assert_eq!(v.to_font(sx, sy), (200.0, 100.0));
        v.zoom_at(200.0, 250.0, 2.0);
        assert_eq!(v.to_screen(200.0, 100.0), (200.0, 250.0), "the point under the pointer stays put");
        assert_eq!(v.zoom, 1.0);
        v.zoom_at(0.0, 0.0, 1000.0);
        assert_eq!(v.zoom, 12.0);
    }

    #[test]
    fn fitting_centres_the_advance() {
        let f = FontData::empty("T");
        let v = View::fit(&f, 600.0, 800.0, 600.0);
        let (x0, _) = v.to_screen(0.0, 0.0);
        let (x1, _) = v.to_screen(600.0, 0.0);
        assert!(((x0 + x1) / 2.0 - 400.0).abs() < 1e-6);
    }

    #[test]
    fn metric_guides_stay_ordered() {
        let f = FontData::empty("T");
        assert_eq!(MetricKey::Ascender.clamp(&f, 100.0), f.cap_height + 10.0);
        assert_eq!(MetricKey::XHeight.clamp(&f, 9999.0), f.cap_height - 10.0);
        assert_eq!(MetricKey::Descender.clamp(&f, 50.0), -10.0);
    }

    #[test]
    fn text_wraps_with_kerning_and_keeps_newlines() {
        let mut f = font_with_a();
        f.kerning.push(crate::FontKernPair::new(65, 65, -100.0));
        let m = TextMetrics::new(&f, 100.0);
        assert!((m.advance(65) - 60.0).abs() < 1e-9);
        assert!((m.kern(65, Some(65)) + 10.0).abs() < 1e-9);
        let lines = layout_text(&m, "AA AA\nA", 1000.0);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[1], vec![65]);
        // 60 + 60 - 10 = 110 px: a 100 px line breaks the word glyph by glyph.
        let lines = layout_text(&m, "AA", 100.0);
        assert_eq!(lines.len(), 2);
    }

    #[test]
    fn the_canvas_draws_guides_the_glyph_and_the_points() {
        let f = font_with_a();
        let (cs, ps) = (std::collections::BTreeSet::new(), std::collections::BTreeSet::new());
        let labels = GuideLabels::default();
        let sc = CanvasScene {
            font: &f,
            cp: 65,
            view: View::default(),
            width: 800.0,
            height: 600.0,
            tool: crate::interaction::Tool::Node,
            selected_contours: &cs,
            selected_points: &ps,
            show_fill: true,
            show_grid: false,
            hot_guide: None,
            pen: None,
            pen_mouse: None,
            pencil: None,
            shape_draft: None,
            marquee: None,
            labels: &labels,
        };
        let mut r = Recorder::default();
        render_canvas(&mut r, &sc, &Palette::dark());
        assert!(r.fills.iter().any(|(_, _, eo)| *eo), "the glyph is filled even-odd");
        assert!(r.texts.iter().any(|t| t.starts_with("Ascender")));
        assert!(r.texts.iter().any(|t| t == "600"), "the advance is written");
        // 4 points drawn as squares (fill + outline each).
        assert!(r.strokes.len() >= 9);
    }
}
