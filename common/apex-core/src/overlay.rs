//! The editing chrome drawn over the page through a [`Surface`]: selection outlines and frame, resize / rotate
//! handles, path anchors and Bezier handles, the marquee, snap guides and the pen's path in progress. Sizes are
//! given in screen pixels and divided by `zoom`, because the surface works in world units.

use crate::editor::{Editor, Tool};
use crate::element::Kind;
use crate::geom::{ellipse_segs, rect_segs, FillRule, Pt, Rect, Seg};
use crate::ops::{local_segs, world_segs};
use crate::render::{Paint, Rgba, StrokeStyle, Surface};

/// The accent of the chrome.
pub const ACCENT: Rgba = Rgba::new(0.0, 0.45, 0.9, 1.0);
const WHITE: Rgba = Rgba::WHITE;
const GUIDE: Rgba = Rgba::new(1.0, 0.1, 0.5, 1.0);

fn line(s: &mut dyn Surface, a: Pt, b: Pt, w: f64, c: Rgba) {
    s.stroke_path(&[Seg::MoveTo(a), Seg::LineTo(b)], &StrokeStyle::solid(w), &Paint::Solid(c));
}

fn square(s: &mut dyn Surface, c: Pt, half: f64, fill: Rgba, stroke: Rgba, zoom: f64) {
    let segs = rect_segs(c.x - half, c.y - half, half * 2.0, half * 2.0, [0.0; 4]);
    s.fill_path(&segs, FillRule::NonZero, &Paint::Solid(fill));
    s.stroke_path(&segs, &StrokeStyle::solid(1.0 / zoom), &Paint::Solid(stroke));
}

fn dot(s: &mut dyn Surface, c: Pt, r: f64, fill: Rgba, stroke: Rgba, zoom: f64) {
    let segs = ellipse_segs(c.x - r, c.y - r, r * 2.0, r * 2.0);
    s.fill_path(&segs, FillRule::NonZero, &Paint::Solid(fill));
    s.stroke_path(&segs, &StrokeStyle::solid(1.0 / zoom), &Paint::Solid(stroke));
}

/// Draws the chrome of `ed` in world space.
pub fn draw_overlay(s: &mut dyn Surface, ed: &Editor, zoom: f64) {
    let px = 1.0 / zoom;
    // Outlines of every selected leaf.
    for el in ed.selected_leaves() {
        s.stroke_path(&world_segs(el), &StrokeStyle::solid(px), &Paint::Solid(ACCENT));
    }
    // Node editing replaces the frame with the anchors.
    if ed.tool == Tool::Node {
        if let Some(el) = ed.node_target().filter(|e| e.kind() == Kind::Path) {
            draw_nodes(s, ed, el, zoom);
        }
    } else if let Some(f) = ed.frame() {
        let c = f.corners;
        let segs = [Seg::MoveTo(c[0]), Seg::LineTo(c[1]), Seg::LineTo(c[2]), Seg::LineTo(c[3]), Seg::Close];
        s.stroke_path(&segs, &StrokeStyle::solid(px), &Paint::Solid(ACCENT));
        let rot = f.rotate_handle(24.0 * px);
        line(s, f.handles()[1], rot, px, ACCENT);
        dot(s, rot, 5.0 * px, WHITE, ACCENT, zoom);
        for h in f.handles() {
            square(s, h, 4.0 * px, WHITE, ACCENT, zoom);
        }
    }
    // Snap guides.
    for g in &ed.snap_lines {
        let (a, b) = if g.vertical { (Pt::new(g.pos, g.from), Pt::new(g.pos, g.to)) } else { (Pt::new(g.from, g.pos), Pt::new(g.to, g.pos)) };
        line(s, a, b, px, GUIDE);
    }
    if let Some(r) = ed.marquee() {
        draw_marquee(s, r, zoom);
    }
    if let Some(pen) = ed.pen_state() {
        draw_pen(s, ed, pen, zoom);
    }
}

fn draw_marquee(s: &mut dyn Surface, r: Rect, zoom: f64) {
    let segs = rect_segs(r.x, r.y, r.w, r.h, [0.0; 4]);
    s.fill_path(&segs, FillRule::NonZero, &Paint::Solid(ACCENT.with_alpha(0.12)));
    s.stroke_path(&segs, &StrokeStyle::solid(1.0 / zoom), &Paint::Solid(ACCENT));
}

fn draw_nodes(s: &mut dyn Surface, ed: &Editor, el: &crate::element::Element, zoom: f64) {
    let px = 1.0 / zoom;
    let pts = el.pts();
    for (i, p) in pts.iter().enumerate() {
        let a = Pt::new(p.x, p.y);
        let selected = ed.node_sel.contains(&i);
        if selected {
            for h in [p.h_in, p.h_out].into_iter().flatten() {
                let hp = Pt::new(p.x + h[0], p.y + h[1]);
                line(s, a, hp, px, ACCENT);
                dot(s, hp, 3.5 * px, WHITE, ACCENT, zoom);
            }
        }
        square(s, a, 4.0 * px, if selected { ACCENT } else { WHITE }, ACCENT, zoom);
    }
}

fn draw_pen(s: &mut dyn Surface, ed: &Editor, pen: &crate::gesture::PenState, zoom: f64) {
    let px = 1.0 / zoom;
    let pts = &pen.points;
    if pts.is_empty() {
        return;
    }
    let mut segs = vec![Seg::MoveTo(Pt::new(pts[0].x, pts[0].y))];
    for w in pts.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let o = a.h_out.unwrap_or([0.0, 0.0]);
        let i = b.h_in.unwrap_or([0.0, 0.0]);
        segs.push(Seg::CubicTo(Pt::new(a.x + o[0], a.y + o[1]), Pt::new(b.x + i[0], b.y + i[1]), Pt::new(b.x, b.y)));
    }
    s.stroke_path(&segs, &StrokeStyle::solid(1.5 * px), &Paint::Solid(ACCENT));
    // The rubber band to the pointer.
    if let (Some(h), Some(last)) = (pen.hover, pts.last()) {
        if !pen.dragging {
            let o = last.h_out.unwrap_or([0.0, 0.0]);
            let band = [Seg::MoveTo(Pt::new(last.x, last.y)), Seg::CubicTo(Pt::new(last.x + o[0], last.y + o[1]), h, h)];
            s.stroke_path(&band, &StrokeStyle { dash: vec![4.0 * px, 3.0 * px], ..StrokeStyle::solid(px) }, &Paint::Solid(ACCENT.with_alpha(0.7)));
        }
    }
    for (i, p) in pts.iter().enumerate() {
        let a = Pt::new(p.x, p.y);
        for h in [p.h_in, p.h_out].into_iter().flatten() {
            let hp = Pt::new(p.x + h[0], p.y + h[1]);
            line(s, a, hp, px, ACCENT);
            dot(s, hp, 3.0 * px, WHITE, ACCENT, zoom);
        }
        square(s, a, if i == 0 { 5.0 } else { 3.5 } * px, if i + 1 == pts.len() { ACCENT } else { WHITE }, ACCENT, zoom);
    }
    let _ = ed;
}

/// The segments of an element's local outline, for callers that want the chrome without a full editor.
pub fn outline_of(el: &crate::element::Element) -> Vec<Seg> {
    local_segs(el)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::tests::{add_rect, editor};
    use crate::render::Recorder;

    #[test]
    fn a_selected_shape_gets_an_outline_a_frame_and_nine_handles() {
        let mut ed = editor();
        let a = add_rect(&mut ed, 10.0, 10.0, 100.0, 100.0);
        ed.select_only(&a);
        let mut rec = Recorder::default();
        draw_overlay(&mut rec, &ed, 1.0);
        // 8 square handles (fill + stroke each) + the rotate dot (fill + stroke) + frame + line + outline.
        assert_eq!(rec.fills.len(), 9);
        assert!(rec.strokes.len() >= 12);
    }

    #[test]
    fn nothing_selected_draws_nothing_and_the_pen_draws_its_path() {
        let mut ed = editor();
        let mut rec = Recorder::default();
        draw_overlay(&mut rec, &ed, 1.0);
        assert!(rec.ops.is_empty());
        ed.set_tool(Tool::Pen);
        ed.pointer_down(Pt::new(0.0, 0.0), 1.0, Default::default(), 1);
        ed.pointer_up(Pt::new(0.0, 0.0), 1.0, Default::default());
        ed.pointer_hover(Pt::new(30.0, 30.0), 1.0);
        draw_overlay(&mut rec, &ed, 2.0);
        assert!(!rec.strokes.is_empty());
    }
}
