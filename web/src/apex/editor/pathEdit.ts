import { type VectorElement, type PathElement, type SymmetryElement, type PathPoint } from '../../api'
import { newId } from './common'

// Deep-clone an element with a fresh id (optionally offset).
export function cloneEl(el: VectorElement, dx = 0, dy = 0): VectorElement {
  const c = structuredClone(el)
  c.id = newId()
  c.x += dx; c.y += dy
  if (c.type === 'path') (c as PathElement).points = (c as PathElement).points.map(p => ({ ...p, x: p.x + dx, y: p.y + dy }))
  return c
}
// Translate an element by (dx,dy), keeping its id - moves path points too.
export function translateEl(el: VectorElement, dx: number, dy: number): VectorElement {
  const c = structuredClone(el)
  c.x += dx; c.y += dy
  if (c.type === 'path') (c as PathElement).points = (c as PathElement).points.map(p => ({ ...p, x: p.x + dx, y: p.y + dy }))
  // A symmetry container carries its centre so the whole pattern translates rigidly.
  if (c.type === 'symmetry') { (c as SymmetryElement).cx += dx; (c as SymmetryElement).cy += dy }
  return c
}
// Convert a rect/ellipse into an editable PathElement (bezier nodes).
export function toPathElement(el: VectorElement): PathElement {
  if (el.type === 'path') return el as PathElement
  const { x, y, w, h } = el
  let points: PathPoint[]
  if (el.type === 'ellipse') {
    const k = 0.5522847498
    const rx = w / 2, ry = h / 2, cx = x + rx, cy = y + ry
    points = [
      { x: cx,      y: y,       hIn: [-k * rx, 0], hOut: [k * rx, 0] },
      { x: x + w,   y: cy,      hIn: [0, -k * ry], hOut: [0, k * ry] },
      { x: cx,      y: y + h,   hIn: [k * rx, 0],  hOut: [-k * rx, 0] },
      { x: x,       y: cy,      hIn: [0, k * ry],  hOut: [0, -k * ry] },
    ]
  } else {
    const re = el as import('../../api').RectElement
    const r = re.cornerRadius ?? 0
    const rr = re.corners ?? [r, r, r, r]
    if (rr.some(v => v > 0)) {
      // Per-corner radii [TL, TR, BR, BL]: two anchors per rounded corner, one
      // per sharp corner (radius 0), clockwise from after the TL corner.
      const cs = rr.map(v => Math.min(Math.max(0, v), w / 2, h / 2))
      const ks = cs.map(c => c * 0.5522847498)
      points = []
      const add = (px: number, py: number, hIn?: [number, number], hOut?: [number, number]) => {
        const prev = points[points.length - 1]
        if (prev && Math.abs(prev.x - px) < 1e-6 && Math.abs(prev.y - py) < 1e-6) {
          if (hOut) prev.hOut = hOut     // merge coincident sharp-corner anchors
          return
        }
        points.push({ x: px, y: py, ...(hIn ? { hIn } : {}), ...(hOut ? { hOut } : {}) })
      }
      add(x + cs[0], y, cs[0] ? [-ks[0], 0] : undefined)                      // TL exit
      add(x + w - cs[1], y, undefined, cs[1] ? [ks[1], 0] : undefined)        // TR entry
      add(x + w, y + cs[1], cs[1] ? [0, -ks[1]] : undefined)                  // TR exit
      add(x + w, y + h - cs[2], undefined, cs[2] ? [0, ks[2]] : undefined)    // BR entry
      add(x + w - cs[2], y + h, cs[2] ? [ks[2], 0] : undefined)               // BR exit
      add(x + cs[3], y + h, undefined, cs[3] ? [-ks[3], 0] : undefined)       // BL entry
      add(x, y + h - cs[3], cs[3] ? [0, ks[3]] : undefined)                   // BL exit
      add(x, y + cs[0], undefined, cs[0] ? [0, -ks[0]] : undefined)           // TL entry
    } else {
      points = [{ x, y }, { x: x + w, y }, { x: x + w, y: y + h }, { x, y: y + h }]
    }
  }
  const { cornerRadius: _cr, corners: _co, ...rest } = el as import('../../api').RectElement & VectorElement
  void _co
  return { ...(rest as object), type: 'path', points, closed: true } as PathElement
}

// Transforms a WORLD point into an element's LOCAL frame (undoes its rotation), about
// the bbox centre used at render time (el.x+el.w/2). Exact inverse of the rotation
// applied to the fill, so node hit-testing/dragging matches the display.
export function worldToLocal(px: number, py: number, el: VectorElement): { x: number; y: number } {
  if (!el.rotation) return { x: px, y: py }
  const cx = el.x + el.w / 2, cy = el.y + el.h / 2
  const a = (-el.rotation * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a)
  const dx = px - cx, dy = py - cy
  return { x: cx + c * dx - s * dy, y: cy + s * dx + c * dy }
}
// Inverse of worldToLocal: element-local point → world (rotation-aware).
export function localToWorld(px: number, py: number, el: VectorElement): { x: number; y: number } {
  if (!el.rotation) return { x: px, y: py }
  const cx = el.x + el.w / 2, cy = el.y + el.h / 2
  const a = (el.rotation * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a)
  const dx = px - cx, dy = py - cy
  return { x: cx + c * dx - s * dy, y: cy + s * dx + c * dy }
}
// Point on the cubic segment from anchor `a` to anchor `b` at parameter t.
export function cubicAt(a: PathPoint, b: PathPoint, t: number): { x: number; y: number } {
  const p0x = a.x, p0y = a.y
  const p1x = a.x + (a.hOut?.[0] ?? 0), p1y = a.y + (a.hOut?.[1] ?? 0)
  const p2x = b.x + (b.hIn?.[0] ?? 0),  p2y = b.y + (b.hIn?.[1] ?? 0)
  const p3x = b.x, p3y = b.y
  const u = 1 - t
  const w0 = u*u*u, w1 = 3*u*u*t, w2 = 3*u*t*t, w3 = t*t*t
  return { x: w0*p0x + w1*p1x + w2*p2x + w3*p3x, y: w0*p0y + w1*p1y + w2*p2y + w3*p3y }
}
// Closest (segmentIndex, t, point, dist) on a path to (px,py). Honors closed loop.
export function nearestOnPath(path: PathElement, px: number, py: number) {
  const pts = path.points, n = pts.length
  if (n < 2) return null
  let best = { seg: -1, t: 0, x: 0, y: 0, d: Infinity }
  const last = path.closed ? n : n - 1
  for (let i = 0; i < last; i++) {
    const a = pts[i], b = pts[(i + 1) % n]
    for (let s = 0; s <= 24; s++) {
      const t = s / 24
      const p = cubicAt(a, b, t)
      const d = Math.hypot(p.x - px, p.y - py)
      if (d < best.d) best = { seg: i, t, x: p.x, y: p.y, d }
    }
  }
  return best
}
// Split the segment after anchor `seg` at parameter t (de Casteljau) - inserts a
// new anchor while preserving the curve exactly.
export function insertAnchor(path: PathElement, seg: number, t: number): PathElement {
  const pts = path.points.map(p => ({ ...p }))
  const n = pts.length
  const a = pts[seg], b = pts[(seg + 1) % n]
  const P0 = [a.x, a.y], P1 = [a.x + (a.hOut?.[0] ?? 0), a.y + (a.hOut?.[1] ?? 0)]
  const P2 = [b.x + (b.hIn?.[0] ?? 0), b.y + (b.hIn?.[1] ?? 0)], P3 = [b.x, b.y]
  const lerp = (u: number[], v: number[]) => [u[0] + (v[0]-u[0])*t, u[1] + (v[1]-u[1])*t]
  const ab = lerp(P0,P1), bc = lerp(P1,P2), cd = lerp(P2,P3)
  const abc = lerp(ab,bc), bcd = lerp(bc,cd)
  const f = lerp(abc,bcd)
  a.hOut = [ab[0]-a.x, ab[1]-a.y]
  b.hIn  = [cd[0]-b.x, cd[1]-b.y]
  const np: PathPoint = { x: f[0], y: f[1], hIn: [abc[0]-f[0], abc[1]-f[1]], hOut: [bcd[0]-f[0], bcd[1]-f[1]] }
  pts.splice(seg + 1, 0, np)
  return { ...path, points: pts }
}
// Toggle an anchor between corner (no handles) and smooth (symmetric handles
// derived from its neighbours).
export function toggleAnchorSmooth(path: PathElement, idx: number): PathElement {
  const pts = path.points.map(p => ({ ...p }))
  const p = pts[idx]
  if (p.hIn || p.hOut) { delete p.hIn; delete p.hOut; return { ...path, points: pts } }
  const n = pts.length
  const prev = pts[(idx - 1 + n) % n], next = pts[(idx + 1) % n]
  const tx = (next.x - prev.x) * 0.18, ty = (next.y - prev.y) * 0.18
  p.hIn = [-tx, -ty]; p.hOut = [tx, ty]
  return { ...path, points: pts }
}

// ── Node (anchor) type conversion - direct-selection contextual toolbar ─────────
// Affinity-style node kinds: sharp (cusp, no handles), smooth (colinear handles),
// symmetric (mirrored equal-length handles), smart (auto tangent from neighbours).
export type AnchorType = 'sharp' | 'smooth' | 'symmetric' | 'smart'

// Neighbours of anchor `idx` within its own subpath (bounded by `move` markers),
// honouring open ends and the closed wrap. Returns null on an open endpoint side.
export function anchorNeighbours(pts: PathPoint[], idx: number, closed: boolean): { prev: PathPoint | null; next: PathPoint | null } {
  let start = 0
  for (let i = idx; i >= 0; i--) { if (i === 0 || pts[i].move) { start = i; break } }
  let end = pts.length - 1
  for (let i = idx + 1; i < pts.length; i++) { if (pts[i].move) { end = i - 1; break } }
  const n = end - start + 1
  const rel = idx - start
  // Inner compound subpaths (started by a `move`, or not the trailing one) are rings;
  // the trailing/only subpath follows the element's own `closed` flag.
  const isTrailing = end === pts.length - 1
  const subClosed = (start > 0 || !isTrailing) ? true : closed
  const prev = rel > 0 ? pts[start + rel - 1] : (subClosed && n > 1 ? pts[end] : null)
  const next = rel < n - 1 ? pts[start + rel + 1] : (subClosed && n > 1 ? pts[start] : null)
  return { prev, next }
}

export function convertAnchor(path: PathElement, idx: number, type: AnchorType): PathElement {
  const pts = path.points.map(p => ({
    ...p,
    hIn:  p.hIn  ? [p.hIn[0],  p.hIn[1]]  as [number, number] : undefined,
    hOut: p.hOut ? [p.hOut[0], p.hOut[1]] as [number, number] : undefined,
  }))
  const p = pts[idx]
  if (!p) return path
  // Only the auto-smooth type keeps the live `auto` flag; every other type is manual.
  if (type !== 'smart') delete p.auto
  if (type === 'sharp') { delete p.hIn; delete p.hOut; return { ...path, points: pts } }
  const { prev, next } = anchorNeighbours(pts, idx, path.closed)
  // Tangent direction: chord prev→next, falling back to whichever neighbour exists.
  let tx: number, ty: number
  if (prev && next) { tx = next.x - prev.x; ty = next.y - prev.y }
  else if (next)    { tx = next.x - p.x;   ty = next.y - p.y }
  else if (prev)    { tx = p.x - prev.x;   ty = p.y - prev.y }
  else return { ...path, points: pts }
  const tl = Math.hypot(tx, ty) || 1
  tx /= tl; ty /= tl
  const dPrev = prev ? Math.hypot(p.x - prev.x, p.y - prev.y) : 0
  const dNext = next ? Math.hypot(next.x - p.x, next.y - p.y) : 0
  if (type === 'symmetric') {
    const cur = Math.max(
      p.hIn  ? Math.hypot(p.hIn[0],  p.hIn[1])  : 0,
      p.hOut ? Math.hypot(p.hOut[0], p.hOut[1]) : 0,
    )
    const L = cur > 0.01 ? cur : ((dPrev + dNext) / 2) * 0.33
    p.hIn  = prev ? [-tx * L, -ty * L] : undefined
    p.hOut = next ? [ tx * L,  ty * L] : undefined
  } else if (type === 'smart') {
    // Auto-smooth: mark it so the handles keep re-deriving from the neighbours.
    p.auto = true
    p.hIn  = prev ? [-tx * dPrev * 0.33, -ty * dPrev * 0.33] : undefined
    p.hOut = next ? [ tx * dNext * 0.33,  ty * dNext * 0.33] : undefined
  } else { // smooth: colinear, preserving existing handle magnitudes where present.
    const inLen  = p.hIn  ? Math.hypot(p.hIn[0],  p.hIn[1])  : dPrev * 0.33
    const outLen = p.hOut ? Math.hypot(p.hOut[0], p.hOut[1]) : dNext * 0.33
    p.hIn  = prev ? [-tx * inLen,  -ty * inLen]  : undefined
    p.hOut = next ? [ tx * outLen,  ty * outLen] : undefined
  }
  return { ...path, points: pts }
}

// Recompute the handles of every auto-smooth anchor from its current neighbours,
// so they re-adjust live whenever an adjacent anchor is moved/added/removed.
export function reflowAuto(points: PathPoint[], closed: boolean): PathPoint[] {
  if (!points.some(p => p.auto)) return points
  const pts = points.map(p => ({ ...p }))
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i]
    if (!p.auto) continue
    const { prev, next } = anchorNeighbours(pts, i, closed)
    let tx: number, ty: number
    if (prev && next) { tx = next.x - prev.x; ty = next.y - prev.y }
    else if (next)    { tx = next.x - p.x;   ty = next.y - p.y }
    else if (prev)    { tx = p.x - prev.x;   ty = p.y - prev.y }
    else continue
    const tl = Math.hypot(tx, ty) || 1; tx /= tl; ty /= tl
    const dPrev = prev ? Math.hypot(p.x - prev.x, p.y - prev.y) : 0
    const dNext = next ? Math.hypot(next.x - p.x, next.y - p.y) : 0
    p.hIn  = prev ? [-tx * dPrev * 0.33, -ty * dPrev * 0.33] : undefined
    p.hOut = next ? [ tx * dNext * 0.33,  ty * dNext * 0.33] : undefined
  }
  return pts
}

// Are two handle vectors colinear and opposite (a smooth/symmetric tangent)?
export function handlesColinear(a?: [number, number], b?: [number, number]): boolean {
  if (!a || !b) return false
  const la = Math.hypot(a[0], a[1]), lb = Math.hypot(b[0], b[1])
  if (la < 1e-6 || lb < 1e-6) return false
  const cross = a[0] * b[1] - a[1] * b[0]
  const dot   = a[0] * b[0] + a[1] * b[1]
  return Math.abs(cross) < la * lb * 0.08 && dot < 0
}

// Classify an anchor for toolbar active-state highlighting (null = cusp/broken).
export function classifyAnchor(path: PathElement, idx: number): AnchorType | null {
  const p = path.points[idx]
  if (!p) return null
  if (p.auto) return 'smart'
  if (!p.hIn && !p.hOut) return 'sharp'
  if (!p.hIn || !p.hOut) return 'smooth'
  const inL = Math.hypot(p.hIn[0], p.hIn[1]), outL = Math.hypot(p.hOut[0], p.hOut[1])
  const cross = p.hIn[0] * p.hOut[1] - p.hIn[1] * p.hOut[0]
  const dot   = p.hIn[0] * p.hOut[0] + p.hIn[1] * p.hOut[1]
  const colinear = Math.abs(cross) < inL * outL * 0.03 && dot < 0
  if (!colinear) return null
  return Math.abs(inL - outL) < Math.max(inL, outL, 1) * 0.06 ? 'symmetric' : 'smooth'
}
// Screen position of the rotation handle (above the bbox top-centre).
export function rotateHandlePos(bb: { x: number; y: number; w: number; h: number }, zoom: number) {
  return { x: bb.x + bb.w / 2, y: bb.y - 22 / zoom }
}