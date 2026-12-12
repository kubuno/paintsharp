//! A native TrueType (`.ttf`) writer for font projects, ported from `web/src/fonteditor/fontTtf.ts`.
//!
//! The editor's cubic Bezier contours become quadratic ones (adaptive splitting), and the sfnt tables
//! `cmap` (format 4), `glyf`, `head`, `hhea`, `hmtx`, `loca`, `maxp`, `name`, `OS/2` and `post` are emitted, plus
//! an old-style `kern` table when the project has kerning pairs. Only the Basic Multilingual Plane is written.

use std::collections::HashMap;

use crate::geometry::{normalize_windings, reverse_contour, segment_controls, Contour, Pt};
use crate::model::FontData;

/// JavaScript's `Math.round` (halves go up), so a font written here is the font the web writes.
fn js_round(v: f64) -> i64 {
    (v + 0.5).floor() as i64
}

#[derive(Debug, Clone, Copy)]
struct QPoint {
    x: i32,
    y: i32,
    on: bool,
}

struct Quad {
    cx: f64,
    cy: f64,
    x: f64,
    y: f64,
}

/// Splits one cubic segment into sub-cubics and approximates each by a quadratic.
fn cubic_to_quads(p0: Pt, c1: Pt, c2: Pt, p1: Pt, tol: f64) -> Vec<Quad> {
    // The error bound of one quad for the whole cubic: sqrt(3)/36 * |P3 - 3 P2 + 3 P1 - P0|.
    let ex = p1[0] - 3.0 * c2[0] + 3.0 * c1[0] - p0[0];
    let ey = p1[1] - 3.0 * c2[1] + 3.0 * c1[1] - p0[1];
    let err = (3.0_f64.sqrt() / 36.0) * ex.hypot(ey);
    let n = ((err / tol.max(0.1)).cbrt().ceil()).clamp(1.0, 8.0) as usize;
    let at = |t: f64| -> Pt {
        let mt = 1.0 - t;
        [
            mt * mt * mt * p0[0] + 3.0 * mt * mt * t * c1[0] + 3.0 * mt * t * t * c2[0] + t * t * t * p1[0],
            mt * mt * mt * p0[1] + 3.0 * mt * mt * t * c1[1] + 3.0 * mt * t * t * c2[1] + t * t * t * p1[1],
        ]
    };
    let deriv = |t: f64| -> Pt {
        let mt = 1.0 - t;
        [
            3.0 * mt * mt * (c1[0] - p0[0]) + 6.0 * mt * t * (c2[0] - c1[0]) + 3.0 * t * t * (p1[0] - c2[0]),
            3.0 * mt * mt * (c1[1] - p0[1]) + 6.0 * mt * t * (c2[1] - c1[1]) + 3.0 * t * t * (p1[1] - c2[1]),
        ]
    };
    let mut quads = Vec::with_capacity(n);
    for i in 0..n {
        let t0 = i as f64 / n as f64;
        let t1 = (i + 1) as f64 / n as f64;
        let (a, b) = (at(t0), at(t1));
        // The control is the intersection of the sub-curve's end tangents (the midpoint when they are parallel).
        let (d0, d1) = (deriv(t0), deriv(t1));
        let den = d0[0] * d1[1] - d0[1] * d1[0];
        let (cx, cy) = if den.abs() > 1e-6 {
            let s = ((b[0] - a[0]) * d1[1] - (b[1] - a[1]) * d1[0]) / den;
            (a[0] + d0[0] * s, a[1] + d0[1] * s)
        } else {
            ((a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0)
        };
        quads.push(Quad { cx, cy, x: b[0], y: b[1] });
    }
    quads
}

fn clamp_i32(v: i64) -> i32 {
    v.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
}

/// A cubic contour (y up, font units) as a TrueType quadratic point list.
fn contour_to_quad_points(contour: &[crate::model::FontPoint], tol: f64) -> Vec<QPoint> {
    let n = contour.len();
    let mut pts = Vec::new();
    if n < 2 {
        return pts;
    }
    for i in 0..n {
        let a = &contour[i];
        let b = &contour[(i + 1) % n];
        pts.push(QPoint { x: clamp_i32(js_round(a.x)), y: clamp_i32(js_round(a.y)), on: true });
        let (c1, c2, curved) = segment_controls(a, b);
        if !curved {
            continue;
        }
        let quads = cubic_to_quads([a.x, a.y], c1, c2, [b.x, b.y], tol);
        for (q, quad) in quads.iter().enumerate() {
            pts.push(QPoint { x: clamp_i32(js_round(quad.cx)), y: clamp_i32(js_round(quad.cy)), on: false });
            // The last quad's end point IS the next anchor, pushed by the next turn of the loop.
            if q + 1 < quads.len() {
                pts.push(QPoint { x: clamp_i32(js_round(quad.x)), y: clamp_i32(js_round(quad.y)), on: true });
            }
        }
    }
    pts
}

/// Big-endian binary writer.
#[derive(Default)]
struct W(Vec<u8>);

impl W {
    fn u8(&mut self, x: u8) {
        self.0.push(x);
    }
    fn u16(&mut self, x: u32) {
        self.0.extend_from_slice(&((x & 0xFFFF) as u16).to_be_bytes());
    }
    fn i16(&mut self, x: i64) {
        self.0.extend_from_slice(&(x.clamp(-32768, 32767) as i16).to_be_bytes());
    }
    fn u32(&mut self, x: u32) {
        self.0.extend_from_slice(&x.to_be_bytes());
    }
    fn tag(&mut self, s: &str) {
        for b in s.bytes().take(4) {
            self.u8(b);
        }
    }
    fn raw(&mut self, b: &[u8]) {
        self.0.extend_from_slice(b);
    }
    fn pad_to(&mut self, align: usize) {
        while !self.0.len().is_multiple_of(align) {
            self.0.push(0);
        }
    }
    fn len(&self) -> usize {
        self.0.len()
    }
}

fn checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    for chunk in data.chunks(4) {
        let mut w = [0u8; 4];
        w[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(w));
    }
    sum
}

struct TtfGlyph {
    unicode: u32,
    advance: u32,
    contours: Vec<Vec<QPoint>>,
    x_min: i32,
    y_min: i32,
    x_max: i32,
    y_max: i32,
    empty: bool,
}

fn prep_glyph(unicode: u32, advance: f64, cubic: &[Contour], tol: f64) -> TtfGlyph {
    // TrueType winding: outer contours CLOCKWISE (y up), the inverse of CFF.
    let usable: Vec<Contour> = cubic.iter().filter(|c| c.len() >= 2).cloned().collect();
    let contours: Vec<Vec<QPoint>> = normalize_windings(&usable)
        .iter()
        .map(|c| reverse_contour(c))
        .map(|c| contour_to_quad_points(&c, tol))
        .filter(|c| c.len() >= 3)
        .collect();
    let flat: Vec<&QPoint> = contours.iter().flatten().collect();
    let (mut x_min, mut y_min, mut x_max, mut y_max) = (0, 0, 0, 0);
    if !flat.is_empty() {
        x_min = flat.iter().map(|p| p.x).min().unwrap_or(0);
        x_max = flat.iter().map(|p| p.x).max().unwrap_or(0);
        y_min = flat.iter().map(|p| p.y).min().unwrap_or(0);
        y_max = flat.iter().map(|p| p.y).max().unwrap_or(0);
    }
    TtfGlyph { unicode, advance: js_round(advance).clamp(0, 65535) as u32, empty: flat.is_empty(), contours, x_min, y_min, x_max, y_max }
}

fn notdef_contours(upem: i64, cap: i64) -> Vec<Contour> {
    let w = js_round(upem as f64 * 0.5) as f64;
    let m = js_round(upem as f64 * 0.06) as f64;
    let cap = cap as f64;
    let pt = crate::model::FontPoint::corner;
    vec![
        vec![pt(m, 0.0), pt(w - m, 0.0), pt(w - m, cap), pt(m, cap)],
        vec![pt(2.0 * m, m), pt(2.0 * m, cap - m), pt(w - 2.0 * m, cap - m), pt(w - 2.0 * m, m)],
    ]
}

/// The `glyf` table and the `loca` offsets (one more than glyphs).
fn write_glyf(glyphs: &[TtfGlyph]) -> (Vec<u8>, Vec<u32>) {
    let mut w = W::default();
    let mut loca = vec![0u32];
    for g in glyphs {
        if g.empty {
            loca.push(w.len() as u32);
            continue;
        }
        w.i16(g.contours.len() as i64);
        w.i16(i64::from(g.x_min));
        w.i16(i64::from(g.y_min));
        w.i16(i64::from(g.x_max));
        w.i16(i64::from(g.y_max));
        let mut end: i64 = -1;
        for c in &g.contours {
            end += c.len() as i64;
            w.u16(end as u32);
        }
        w.u16(0); // no instructions
        let (mut flags, mut xs, mut ys) = (Vec::new(), W::default(), W::default());
        let (mut px, mut py) = (0i32, 0i32);
        for p in g.contours.iter().flatten() {
            let mut f: u8 = u8::from(p.on);
            let (dx, dy) = (p.x - px, p.y - py);
            if dx == 0 {
                f |= 0x10;
            } else if (-255..=255).contains(&dx) {
                f |= 0x02;
                if dx > 0 {
                    f |= 0x10;
                }
                xs.u8(dx.unsigned_abs() as u8);
            } else {
                xs.i16(i64::from(dx));
            }
            if dy == 0 {
                f |= 0x20;
            } else if (-255..=255).contains(&dy) {
                f |= 0x04;
                if dy > 0 {
                    f |= 0x20;
                }
                ys.u8(dy.unsigned_abs() as u8);
            } else {
                ys.i16(i64::from(dy));
            }
            flags.push(f);
            px = p.x;
            py = p.y;
        }
        for f in flags {
            w.u8(f);
        }
        w.raw(&xs.0);
        w.raw(&ys.0);
        w.pad_to(2);
        loca.push(w.len() as u32);
    }
    w.pad_to(4);
    (w.0, loca)
}

/// `cmap` format 4 (Unicode and Windows records sharing one subtable). `glyphs[0]` is `.notdef`.
fn write_cmap(glyphs: &[TtfGlyph]) -> Vec<u8> {
    struct Run {
        start: u32,
        end: u32,
        gid: usize,
    }
    let mut runs: Vec<Run> = Vec::new();
    for (i, g) in glyphs.iter().enumerate().skip(1) {
        let u = g.unicode;
        match runs.last_mut() {
            Some(last) if u == last.end + 1 && last.gid + (last.end - last.start) as usize + 1 == i => last.end = u,
            _ => runs.push(Run { start: u, end: u, gid: i }),
        }
    }
    let mut segs: Vec<(u32, u32, u32)> = runs.iter().map(|r| (r.start, r.end, (r.gid as i64 - i64::from(r.start)).rem_euclid(0x10000) as u32)).collect();
    segs.push((0xFFFF, 0xFFFF, 1));
    let seg_count = segs.len() as u32;
    let mut sub = W::default();
    sub.u16(4);
    sub.u16(16 + seg_count * 8);
    sub.u16(0);
    let seg_count_x2 = seg_count * 2;
    let search_range = 2u32.pow(seg_count.ilog2()) * 2;
    sub.u16(seg_count_x2);
    sub.u16(search_range);
    sub.u16((search_range / 2).ilog2());
    sub.u16(seg_count_x2 - search_range);
    for s in &segs {
        sub.u16(s.1);
    }
    sub.u16(0); // reservedPad
    for s in &segs {
        sub.u16(s.0);
    }
    for s in &segs {
        sub.u16(s.2);
    }
    for _ in 0..seg_count {
        sub.u16(0); // idRangeOffset
    }
    let mut w = W::default();
    w.u16(0);
    w.u16(2);
    w.u16(0);
    w.u16(3);
    w.u32(4 + 2 * 8);
    w.u16(3);
    w.u16(1);
    w.u32(4 + 2 * 8);
    w.raw(&sub.0);
    w.0
}

fn ascii_graphic(s: &str) -> String {
    s.chars().filter(|c| ('\u{21}'..='\u{7E}').contains(c)).collect()
}

fn write_name(family: &str, style: &str) -> Vec<u8> {
    let full = if style.eq_ignore_ascii_case("regular") { family.to_string() } else { format!("{family} {style}") };
    let ps: String = format!("{}-{}", ascii_graphic(family), ascii_graphic(style)).chars().filter(|c| !c.is_whitespace()).collect();
    let ps = if ps.is_empty() { "KubunoFont".to_string() } else { ps };
    let entries: [(u32, String); 5] = [(1, family.to_string()), (2, style.to_string()), (3, format!("{full};Kubuno FontEditor")), (4, full), (6, ps)];
    let mut storage = W::default();
    let mut records = Vec::new();
    for (id, s) in &entries {
        let off = storage.len();
        for ch in s.chars() {
            let cp = ch as u32;
            storage.u16(if cp > 0xFFFF { 0xFFFD } else { cp });
        }
        records.push((*id, off, storage.len() - off));
    }
    let mut w = W::default();
    w.u16(0);
    w.u16(records.len() as u32);
    w.u16(6 + records.len() as u32 * 12);
    for (id, off, len) in &records {
        w.u16(3);
        w.u16(1);
        w.u16(0x0409);
        w.u16(*id);
        w.u16(*len as u32);
        w.u16(*off as u32);
    }
    w.raw(&storage.0);
    w.0
}

fn write_kern(mut pairs: Vec<(u32, u32, i64)>) -> Vec<u8> {
    pairs.sort_by_key(|p| (p.0, p.1));
    let n = pairs.len() as u32;
    let mut w = W::default();
    w.u16(0);
    w.u16(1);
    w.u16(0);
    w.u16(14 + n * 6);
    w.u16(0x0001);
    w.u16(n);
    let log = n.max(1).ilog2();
    let search_range = 2u32.pow(log) * 6;
    w.u16(search_range);
    w.u16(log);
    w.u16(n * 6 - search_range);
    for (l, r, v) in pairs {
        w.u16(l);
        w.u16(r);
        w.i16(v);
    }
    w.0
}

/// The seconds between 1904-01-01 (the sfnt epoch) and 1970-01-01.
pub const SFNT_EPOCH_OFFSET: u64 = 2_082_844_800;

/// Builds the TrueType font of `data`. `unix_seconds` stamps the `head` table's created / modified dates (the
/// engine has no clock: the caller passes the time).
pub fn build_ttf(data: &FontData, unix_seconds: u64) -> Vec<u8> {
    let upem = js_round(data.units_per_em).max(16);
    let or_default = |v: f64, d: f64| if js_round(v) == 0 { js_round(d) } else { js_round(v) };
    let ascender = or_default(data.ascender, upem as f64 * 0.8).max(1);
    let descender = or_default(data.descender, -(upem as f64) * 0.2).min(-1);
    let cap_height = or_default(data.cap_height, upem as f64 * 0.7);
    let x_height = or_default(data.x_height, upem as f64 * 0.5);
    let tol = (upem as f64 / 500.0).max(1.0);

    // The glyph set: .notdef, the drawn glyphs of the BMP, and a space.
    let mut entries: Vec<&crate::model::FontGlyph> =
        data.glyphs.values().filter(|g| (!g.contours.is_empty() || g.unicode == 32) && g.unicode > 0 && g.unicode <= 0xFFFF).collect();
    entries.sort_by_key(|g| g.unicode);
    let mut glyphs: Vec<TtfGlyph> = vec![prep_glyph(0, js_round(upem as f64 * 0.5) as f64, &notdef_contours(upem, cap_height), tol)];
    let mut tail: Vec<TtfGlyph> = Vec::new();
    if !entries.iter().any(|g| g.unicode == 32) {
        tail.push(prep_glyph(32, js_round(upem as f64 * 0.3) as f64, &[], tol));
    }
    for g in &entries {
        tail.push(prep_glyph(g.unicode, g.advance, &g.contours, tol));
    }
    tail.sort_by_key(|g| g.unicode);
    glyphs.extend(tail);

    let gid_of: HashMap<u32, usize> = glyphs.iter().enumerate().filter(|(_, g)| g.unicode != 0).map(|(i, g)| (g.unicode, i)).collect();
    let drawn: Vec<&TtfGlyph> = glyphs.iter().filter(|g| !g.empty).collect();
    let x_min = drawn.iter().map(|g| g.x_min).min().unwrap_or(0);
    let y_min = drawn.iter().map(|g| g.y_min).min().unwrap_or(0);
    let x_max = drawn.iter().map(|g| g.x_max).max().unwrap_or(0);
    let y_max = drawn.iter().map(|g| g.y_max).max().unwrap_or(0);

    let (glyf, loca) = write_glyf(&glyphs);
    let mut loca_w = W::default();
    for off in &loca {
        loca_w.u32(*off);
    }
    let mut hmtx = W::default();
    for g in &glyphs {
        hmtx.u16(g.advance);
        hmtx.i16(if g.empty { 0 } else { i64::from(g.x_min) });
    }

    let mut head = W::default();
    head.u32(0x0001_0000);
    head.u32(0x0001_0000);
    head.u32(0); // checkSumAdjustment, patched below
    head.u32(0x5F0F_3CF5);
    head.u16(0x0003);
    head.u16(upem as u32);
    let now = (unix_seconds + SFNT_EPOCH_OFFSET) as u32;
    head.u32(0);
    head.u32(now);
    head.u32(0);
    head.u32(now);
    head.i16(i64::from(x_min));
    head.i16(i64::from(y_min));
    head.i16(i64::from(x_max));
    head.i16(i64::from(y_max));
    head.u16(0);
    head.u16(8);
    head.i16(2);
    head.i16(1); // indexToLocFormat: long
    head.i16(0);

    let mut hhea = W::default();
    hhea.u32(0x0001_0000);
    hhea.i16(ascender);
    hhea.i16(descender);
    hhea.i16(0);
    hhea.u16(glyphs.iter().map(|g| g.advance).max().unwrap_or(1).max(1));
    hhea.i16(drawn.iter().map(|g| i64::from(g.x_min)).min().unwrap_or(0));
    hhea.i16(drawn.iter().map(|g| i64::from(g.advance) - i64::from(g.x_max)).min().unwrap_or(0));
    hhea.i16(i64::from(x_max));
    hhea.i16(1);
    hhea.i16(0);
    hhea.i16(0);
    for _ in 0..4 {
        hhea.i16(0);
    }
    hhea.i16(0);
    hhea.u16(glyphs.len() as u32);

    let mut maxp = W::default();
    maxp.u32(0x0001_0000);
    maxp.u16(glyphs.len() as u32);
    maxp.u16(glyphs.iter().map(|g| g.contours.iter().map(Vec::len).sum::<usize>()).max().unwrap_or(0) as u32);
    maxp.u16(glyphs.iter().map(|g| g.contours.len()).max().unwrap_or(0) as u32);
    maxp.u16(0);
    maxp.u16(0);
    maxp.u16(2);
    for _ in 0..9 {
        maxp.u16(0);
    }

    let mut os2 = W::default();
    os2.u16(4);
    let avg = if glyphs.is_empty() { upem / 2 } else { js_round(glyphs.iter().map(|g| f64::from(g.advance)).sum::<f64>() / glyphs.len() as f64) };
    os2.i16(avg);
    os2.u16(400);
    os2.u16(5);
    os2.u16(0);
    let u = upem as f64;
    for v in [0.65, 0.6] {
        os2.i16(js_round(u * v));
    }
    os2.i16(0);
    os2.i16(js_round(u * 0.075));
    for v in [0.65, 0.6] {
        os2.i16(js_round(u * v));
    }
    os2.i16(0);
    os2.i16(js_round(u * 0.35));
    os2.i16(js_round(u * 0.05));
    os2.i16(js_round(x_height as f64 * 0.6));
    os2.i16(0);
    for _ in 0..10 {
        os2.u8(0);
    }
    os2.u32(0x0000_0003);
    os2.u32(0);
    os2.u32(0);
    os2.u32(0);
    os2.tag("KBNO");
    os2.u16(0x0040);
    os2.u16(glyphs.get(1).map_or(32, |g| g.unicode));
    os2.u16(glyphs.last().map_or(32, |g| g.unicode));
    os2.i16(ascender);
    os2.i16(descender);
    os2.i16(0);
    os2.u16(i64::from(y_max).max(ascender).max(0) as u32);
    os2.u16((-i64::from(y_min).min(descender)).max(0) as u32);
    os2.u32(0x0000_0001);
    os2.u32(0);
    os2.i16(x_height);
    os2.i16(cap_height);
    os2.u16(0);
    os2.u16(32);
    os2.u16(2);

    let mut post = W::default();
    post.u32(0x0003_0000);
    post.u32(0);
    post.i16(js_round(-u * 0.075));
    post.i16(js_round(u * 0.05));
    post.u32(0);
    for _ in 0..4 {
        post.u32(0);
    }

    let family = if data.family_name.is_empty() { "Sans titre" } else { data.family_name.as_str() };
    let style = if data.style_name.is_empty() { "Regular" } else { data.style_name.as_str() };
    let mut tables: Vec<(&str, Vec<u8>)> = vec![
        ("OS/2", os2.0),
        ("cmap", write_cmap(&glyphs)),
        ("glyf", glyf),
        ("head", head.0),
        ("hhea", hhea.0),
        ("hmtx", hmtx.0),
        ("loca", loca_w.0),
        ("maxp", maxp.0),
        ("name", write_name(family, style)),
        ("post", post.0),
    ];
    let kern: Vec<(u32, u32, i64)> = data
        .kerning
        .iter()
        .filter(|k| js_round(k.value) != 0)
        .filter_map(|k| Some((u32::try_from(*gid_of.get(&k.left)?).ok()?, u32::try_from(*gid_of.get(&k.right)?).ok()?, js_round(k.value))))
        .collect();
    if !kern.is_empty() {
        tables.push(("kern", write_kern(kern)));
    }
    tables.sort_by(|a, b| a.0.cmp(b.0));

    let num_tables = tables.len() as u32;
    let mut out = W::default();
    out.u32(0x0001_0000);
    out.u16(num_tables);
    let entry_selector = num_tables.ilog2();
    let search_range = 2u32.pow(entry_selector) * 16;
    out.u16(search_range);
    out.u16(entry_selector);
    out.u16(num_tables * 16 - search_range);
    let mut offset = 12 + num_tables * 16;
    let mut dir = Vec::new();
    for (tag, data) in &tables {
        dir.push((*tag, checksum(data), offset, data.len() as u32));
        offset += (data.len() as u32).div_ceil(4) * 4;
    }
    for (tag, sum, off, len) in &dir {
        out.tag(tag);
        out.u32(*sum);
        out.u32(*off);
        out.u32(*len);
    }
    for (_, data) in &tables {
        out.raw(data);
        out.pad_to(4);
    }
    let mut bytes = out.0;
    let adjustment = 0xB1B0_AFBAu32.wrapping_sub(checksum(&bytes));
    if let Some((_, _, off, _)) = dir.iter().find(|d| d.0 == "head") {
        let at = *off as usize + 8;
        bytes[at..at + 4].copy_from_slice(&adjustment.to_be_bytes());
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{ellipse_contour, rect_contour};
    use crate::model::{FontGlyph, FontKernPair};

    fn u16_at(b: &[u8], o: usize) -> u32 {
        u32::from(u16::from_be_bytes([b[o], b[o + 1]]))
    }
    fn u32_at(b: &[u8], o: usize) -> u32 {
        u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
    }
    fn i16_at(b: &[u8], o: usize) -> i32 {
        i32::from(i16::from_be_bytes([b[o], b[o + 1]]))
    }

    /// The `(tag, offset, length)` of every table, checking each table's checksum on the way.
    fn tables(b: &[u8]) -> HashMap<String, (usize, usize)> {
        let n = u16_at(b, 4) as usize;
        let mut m = HashMap::new();
        for i in 0..n {
            let e = 12 + i * 16;
            let tag = String::from_utf8_lossy(&b[e..e + 4]).to_string();
            let (sum, off, len) = (u32_at(b, e + 4), u32_at(b, e + 8) as usize, u32_at(b, e + 12) as usize);
            if tag != "head" {
                assert_eq!(checksum(&b[off..off + len]), sum, "checksum of {tag}");
            }
            m.insert(tag, (off, len));
        }
        m
    }

    /// Looks `cp` up in the format 4 subtable the way a rasteriser does.
    fn cmap_lookup(b: &[u8], t: &HashMap<String, (usize, usize)>, cp: u32) -> u32 {
        let (cm, _) = t["cmap"];
        let sub = cm + u32_at(b, cm + 8) as usize;
        let seg_x2 = u16_at(b, sub + 6) as usize;
        let ends = sub + 14;
        let starts = ends + seg_x2 + 2;
        let deltas = starts + seg_x2;
        for i in 0..seg_x2 / 2 {
            if cp <= u16_at(b, ends + i * 2) {
                if cp < u16_at(b, starts + i * 2) {
                    return 0;
                }
                return (cp + u16_at(b, deltas + i * 2)) & 0xFFFF;
            }
        }
        0
    }

    fn sample() -> FontData {
        let mut f = FontData::empty("Test Sans");
        let mut a = FontGlyph::new(65, 640.0);
        a.contours.push(rect_contour(50.0, 0.0, 590.0, 700.0));
        a.contours.push(rect_contour(150.0, 100.0, 490.0, 600.0)); // a counter
        let mut o = FontGlyph::new(66, 700.0);
        o.contours.push(ellipse_contour(40.0, 0.0, 660.0, 720.0));
        let c = FontGlyph::new(67, 500.0); // no contour: left out
        f.glyphs.insert("65".into(), a);
        f.glyphs.insert("66".into(), o);
        f.glyphs.insert("67".into(), c);
        f.glyphs.insert("68".into(), FontGlyph { contours: vec![rect_contour(0.0, 0.0, 300.0, 300.0)], ..FontGlyph::new(68, 400.0) });
        f.kerning.push(FontKernPair::new(65, 66, -40.0));
        f.kerning.push(FontKernPair::new(65, 67, -20.0)); // 67 is not in the font: dropped
        f
    }

    #[test]
    fn the_font_has_the_sfnt_header_every_table_and_a_valid_whole_checksum() {
        let b = build_ttf(&sample(), 1_800_000_000);
        assert_eq!(u32_at(&b, 0), 0x0001_0000);
        let t = tables(&b);
        for tag in ["OS/2", "cmap", "glyf", "head", "hhea", "hmtx", "loca", "maxp", "name", "post", "kern"] {
            assert!(t.contains_key(tag), "missing {tag}");
        }
        assert_eq!(checksum(&b), 0xB1B0_AFBA, "the checkSumAdjustment makes the whole font sum to the magic");
        let (head, _) = t["head"];
        assert_eq!(u32_at(&b, head + 12), 0x5F0F_3CF5);
        assert_eq!(u16_at(&b, head + 18), 1000, "unitsPerEm");
        // Tables are sorted by tag and four-byte aligned.
        let mut tags: Vec<_> = t.iter().collect();
        tags.sort_by_key(|(_, (off, _))| *off);
        let names: Vec<&str> = tags.iter().map(|(n, _)| n.as_str()).collect();
        let mut sorted = names.clone();
        sorted.sort_unstable();
        assert_eq!(names, sorted);
        assert!(t.values().all(|(off, _)| off % 4 == 0));
    }

    #[test]
    fn the_cmap_maps_each_drawn_code_point_to_its_glyph_in_order() {
        let b = build_ttf(&sample(), 0);
        let t = tables(&b);
        // .notdef is 0, then the space (32), then A B D (67 has no contour).
        assert_eq!(cmap_lookup(&b, &t, 32), 1);
        assert_eq!(cmap_lookup(&b, &t, 65), 2);
        assert_eq!(cmap_lookup(&b, &t, 66), 3);
        assert_eq!(cmap_lookup(&b, &t, 68), 4);
        assert_eq!(cmap_lookup(&b, &t, 67), 0, "an undrawn glyph is not mapped");
        assert_eq!(cmap_lookup(&b, &t, 0x20AC), 0);
        let (maxp, _) = t["maxp"];
        assert_eq!(u16_at(&b, maxp + 4), 5);
        let (hhea, _) = t["hhea"];
        assert_eq!(u16_at(&b, hhea + 34), 5, "numberOfHMetrics");
    }

    #[test]
    fn advances_bearings_and_bounds_come_from_the_glyphs() {
        let b = build_ttf(&sample(), 0);
        let t = tables(&b);
        let (hmtx, _) = t["hmtx"];
        // glyph 2 = A: advance 640, left bearing 50.
        assert_eq!(u16_at(&b, hmtx + 2 * 4), 640);
        assert_eq!(i16_at(&b, hmtx + 2 * 4 + 2), 50);
        // glyph 1 = space: advance 300 (the default), no outline.
        assert_eq!(u16_at(&b, hmtx + 4), 300);
        let (loca, _) = t["loca"];
        let (glyf, _) = t["glyf"];
        let off = |g: usize| u32_at(&b, loca + g * 4) as usize;
        assert_eq!(off(1), off(2), "the space has no outline");
        let a = glyf + off(2);
        assert_eq!(i16_at(&b, a), 2, "A has two contours");
        assert_eq!((i16_at(&b, a + 2), i16_at(&b, a + 4), i16_at(&b, a + 6), i16_at(&b, a + 8)), (50, 0, 590, 700));
        let (head, _) = t["head"];
        assert_eq!((i16_at(&b, head + 36), i16_at(&b, head + 42)), (0, 720), "head xMin / yMax");
    }

    #[test]
    fn kerning_pairs_use_glyph_ids_and_drop_missing_glyphs() {
        let b = build_ttf(&sample(), 0);
        let t = tables(&b);
        let (kern, _) = t["kern"];
        assert_eq!(u16_at(&b, kern + 10), 1, "one pair survives (A, C is dropped)");
        assert_eq!((u16_at(&b, kern + 18), u16_at(&b, kern + 20), i16_at(&b, kern + 22)), (2, 3, -40));
        let mut no_kern = sample();
        no_kern.kerning.clear();
        assert!(!tables(&build_ttf(&no_kern, 0)).contains_key("kern"));
    }

    #[test]
    fn the_name_table_carries_the_family_the_style_and_a_postscript_name() {
        let b = build_ttf(&sample(), 0);
        let t = tables(&b);
        let (name, _) = t["name"];
        let count = u16_at(&b, name + 2) as usize;
        let storage = name + u16_at(&b, name + 4) as usize;
        let mut by_id = HashMap::new();
        for i in 0..count {
            let r = name + 6 + i * 12;
            let (id, len, off) = (u16_at(&b, r + 6), u16_at(&b, r + 8) as usize, u16_at(&b, r + 10) as usize);
            let units: Vec<u16> = b[storage + off..storage + off + len].chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            by_id.insert(id, String::from_utf16_lossy(&units));
        }
        assert_eq!(by_id[&1], "Test Sans");
        assert_eq!(by_id[&2], "Regular");
        assert_eq!(by_id[&4], "Test Sans");
        assert_eq!(by_id[&6], "TestSans-Regular");
    }

    #[test]
    fn curves_become_quadratic_off_curve_points_and_straight_edges_stay_corners() {
        let mut f = FontData::empty("Round");
        let mut g = FontGlyph::new(79, 700.0);
        g.contours.push(ellipse_contour(40.0, 0.0, 660.0, 720.0));
        f.glyphs.insert("79".into(), g);
        let b = build_ttf(&f, 0);
        let t = tables(&b);
        let (loca, _) = t["loca"];
        let (glyf, _) = t["glyf"];
        let o = glyf + u32_at(&b, loca + 2 * 4) as usize; // .notdef, space, O
        assert_eq!(i16_at(&b, o), 1);
        let end = u16_at(&b, o + 10) as usize;
        let n_points = end + 1;
        let instr = u16_at(&b, o + 12) as usize;
        let flags = &b[o + 14 + instr..o + 14 + instr + n_points];
        let off_curve = flags.iter().filter(|f| *f & 1 == 0).count();
        assert!(off_curve >= 4, "a round contour has quadratic control points: {off_curve}");
        assert!(flags.iter().filter(|f| *f & 1 == 1).count() >= 4);
        // The rectangle of a counter-less square keeps only on-curve points.
        let sq = build_ttf(&sample(), 0);
        let t = tables(&sq);
        let (loca, _) = t["loca"];
        let (glyf, _) = t["glyf"];
        let d = glyf + u32_at(&sq, loca + 4 * 4) as usize;
        let n = u16_at(&sq, d + 10) as usize + 1;
        assert_eq!(n, 4);
    }

    #[test]
    fn an_empty_font_still_builds_a_valid_font() {
        let b = build_ttf(&FontData::empty("Empty"), 0);
        assert_eq!(checksum(&b), 0xB1B0_AFBA);
        let t = tables(&b);
        assert_eq!(u16_at(&b, t["maxp"].0 + 4), 2, ".notdef and the space");
    }

    #[test]
    fn js_rounding_goes_up_on_halves() {
        assert_eq!((js_round(2.5), js_round(-2.5), js_round(-0.4)), (3, -2, 0));
    }
}
