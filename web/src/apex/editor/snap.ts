import { type VectorPageData, type VectorElement } from '../../api'
import { elBBox, isContainer } from './geometry'
import { translateEl } from './pathEdit'
import { elementToRings } from './curveFit'

// ── Snapping ─────────────────────────────────────────────────────────────────
export const SNAP_PX = 6   // snap threshold in screen pixels
export type SnapBox = { x: number; y: number; w: number; h: number }
export type SnapCand = { coord: number; box: SnapBox | null }   // box=null for guides (no distance)
// A live snap line: the aligned axis coordinate, plus (when known) the dragged box
// `a` and the neighbour `b` it aligned with - used to draw the distance indicator.
export type SnapGuide = { coord: number; a?: SnapBox; b?: SnapBox }
// Candidate snap coordinates: every other element's edges/centre, the artboards,
// and the user guides - each carries its source bbox so we can measure distances.
export function snapTargets(pd: VectorPageData, exclude: Set<string>): { xs: SnapCand[]; ys: SnapCand[] } {
  const xs: SnapCand[] = [], ys: SnapCand[] = []
  for (const ab of pd.artboards) {
    const box: SnapBox = { x: ab.x, y: ab.y, w: ab.width, h: ab.height }
    xs.push({ coord: ab.x, box }, { coord: ab.x + ab.width / 2, box }, { coord: ab.x + ab.width, box })
    ys.push({ coord: ab.y, box }, { coord: ab.y + ab.height / 2, box }, { coord: ab.y + ab.height, box })
  }
  for (const el of pd.elements) {
    if (exclude.has(el.id) || !el.visible || isContainer(el)) continue
    const b = elBBox(el)
    const box: SnapBox = { x: b.x, y: b.y, w: b.w, h: b.h }
    xs.push({ coord: b.x, box }, { coord: b.x + b.w / 2, box }, { coord: b.x + b.w, box })
    ys.push({ coord: b.y, box }, { coord: b.y + b.h / 2, box }, { coord: b.y + b.h, box })
  }
  for (const g of pd.guides) (g.type === 'v' ? xs : ys).push({ coord: g.position, box: null })
  return { xs, ys }
}
// Best alignment of any of `positions` to any candidate within `thr`.
export function bestSnap(positions: number[], targets: SnapCand[], thr: number): { delta: number; coord: number } | null {
  let best: { delta: number; coord: number } | null = null
  for (const p of positions) {
    for (const tgt of targets) {
      const d = tgt.coord - p
      if (Math.abs(d) <= thr && (!best || Math.abs(d) < Math.abs(best.delta))) best = { delta: d, coord: tgt.coord }
    }
  }
  return best
}
// Distance from point p to segment a-b, with the foot of the perpendicular.
export function ptSegDist(px: number, py: number, ax: number, ay: number, bx: number, by: number): { d: number; fx: number; fy: number } {
  const vx = bx - ax, vy = by - ay
  const len2 = vx * vx + vy * vy
  let t = len2 > 1e-9 ? ((px - ax) * vx + (py - ay) * vy) / len2 : 0
  t = t < 0 ? 0 : t > 1 ? 1 : t
  const fx = ax + t * vx, fy = ay + t * vy
  return { d: Math.hypot(px - fx, py - fy), fx, fy }
}
// TANGENT / touch snap: translate `mv` by (ndx,ndy), then find the smallest gap
// between its flattened outline and any nearby element's outline. If the shapes are
// close but not yet touching (0 < gap ≤ thr), return the correction that slides `mv`
// so the two outlines just KISS (tangent contact), plus the contact point for the UI.
export function tangentSnap(pd: VectorPageData, mv: VectorElement, ndx: number, ndy: number,
                     exclude: Set<string>, thr: number): { dx: number; dy: number; tx: number; ty: number } | null {
  const mvT = translateEl(mv, ndx, ndy)
  const mvRings = elementToRings(mvT, 14)
  if (!mvRings.length) return null
  const mb = elBBox(mvT)
  let best: { gap: number; dx: number; dy: number; tx: number; ty: number } | null = null
  for (const el of pd.elements) {
    if (exclude.has(el.id) || !el.visible || isContainer(el) || el.type === 'text' || el.type === 'image') continue
    const b = elBBox(el)
    // Proximity reject: bounding boxes must be within the snap band to bother.
    if (b.x - (mb.x + mb.w) > thr || mb.x - (b.x + b.w) > thr ||
        b.y - (mb.y + mb.h) > thr || mb.y - (b.y + b.h) > thr) continue
    const rings = elementToRings(el, 14)
    for (const tr of rings) {
      for (let i = 0; i < tr.length - 1; i++) {
        const [ax, ay] = tr[i], [bx, by] = tr[i + 1]
        for (const mr of mvRings) {
          for (const [px, py] of mr) {
            const { d, fx, fy } = ptSegDist(px, py, ax, ay, bx, by)
            if (d > 0.001 && d <= thr && (!best || d < best.gap)) {
              // Slide the moving point onto the contact foot → outlines touch.
              best = { gap: d, dx: fx - px, dy: fy - py, tx: fx, ty: fy }
            }
          }
        }
      }
    }
  }
  return best ? { dx: best.dx, dy: best.dy, tx: best.tx, ty: best.ty } : null
}
// Signed gap between two boxes along one axis (0 when they overlap on that axis).
// Returns the empty span [from,to] so the distance line can be drawn in the gap.
export function axisGap(a: SnapBox, b: SnapBox, axis: 'x' | 'y'): { dist: number; from: number; to: number } {
  const aLo = axis === 'x' ? a.x : a.y, aHi = aLo + (axis === 'x' ? a.w : a.h)
  const bLo = axis === 'x' ? b.x : b.y, bHi = bLo + (axis === 'x' ? b.w : b.h)
  if (aLo >= bHi) return { dist: aLo - bHi, from: bHi, to: aLo }   // a after b
  if (bLo >= aHi) return { dist: bLo - aHi, from: aHi, to: bLo }   // a before b
  const m = Math.max(aLo, bLo)
  return { dist: 0, from: m, to: m }                               // overlap
}
// Build a SnapGuide for `coord` on `axis`: pick the nearest neighbour box (by the
// perpendicular gap) among candidates whose coordinate matches, for the distance UI.
export function snapGuideFor(axis: 'x' | 'y', coord: number, moved: SnapBox, cands: SnapCand[]): SnapGuide {
  const perp = axis === 'x' ? 'y' : 'x'
  const seen = new Set<SnapBox>()
  // Prefer the nearest SEPARATED neighbour (positive gap → a meaningful distance);
  // fall back to an overlapping one only if that's all there is.
  let bestGap: { box: SnapBox; dist: number } | null = null
  let bestAny: { box: SnapBox; dist: number } | null = null
  for (const c of cands) {
    if (!c.box || Math.abs(c.coord - coord) > 0.5 || seen.has(c.box)) continue
    seen.add(c.box)
    const g = axisGap(moved, c.box, perp)
    if (!bestAny || g.dist < bestAny.dist) bestAny = { box: c.box, dist: g.dist }
    if (g.dist > 0.05 && (!bestGap || g.dist < bestGap.dist)) bestGap = { box: c.box, dist: g.dist }
  }
  const best = bestGap ?? bestAny
  return best ? { coord, a: moved, b: best.box } : { coord }
}

// ── Gradient on-canvas editing ───────────────────────────────────────────────
// Endpoints of the gradient line in world coords - mirrors the renderer's extent
// so the handles sit exactly where the gradient is painted.
export function gradientLine(el: VectorElement): { sx: number; sy: number; ex: number; ey: number; cx: number; cy: number } | null {
  const f = el.fill
  if (f.type !== 'linear-gradient' && f.type !== 'radial-gradient') return null
  const b = elBBox(el)
  const cx = b.x + b.w / 2, cy = b.y + b.h / 2
  const ang = ((f.angle ?? 0) * Math.PI) / 180
  const dx = Math.cos(ang), dy = Math.sin(ang)
  if (f.type === 'radial-gradient') {
    const r = Math.max(b.w, b.h) / 2
    return { sx: cx, sy: cy, ex: cx + dx * r, ey: cy + dy * r, cx, cy }
  }
  const half = (Math.abs(dx) * b.w + Math.abs(dy) * b.h) / 2
  return { sx: cx - dx * half, sy: cy - dy * half, ex: cx + dx * half, ey: cy + dy * half, cx, cy }
}