import { type PathElement, type PathPoint, type VectorElement, type RectElement, type SymmetryElement, type TextElement } from '../../api'
import { genPolygon, genStar, genTrapezoid, shapeParam } from './shapes'
import { toPathElement, translateEl, worldToLocal } from './pathEdit'
import { bboxCache, elPath2D, fillRule } from './render'
import { descendantLeaves } from './tree'

// Parametric path shapes whose corners can be rounded (polygon covers triangle /
// diamond / pentagon / n-gon, star covers stars, trapezoid the trapezoid).
export const ROUNDABLE_SHAPES = new Set(['polygon', 'star', 'trapezoid'])
export function isRoundableShape(shape?: string): boolean {
  return !!shape && ROUNDABLE_SHAPES.has(shape)
}

// The un-rounded (sharp) vertices of a roundable parametric shape, in local coords.
export function baseShapePoints(pe: PathElement): PathPoint[] {
  const cx = pe.x + pe.w / 2, cy = pe.y + pe.h / 2, rx = pe.w / 2, ry = pe.h / 2
  if (pe.shape === 'polygon') return genPolygon(cx, cy, rx, ry, Math.max(3, Math.round(pe.sides ?? 6)))
  if (pe.shape === 'star')    return genStar(cx, cy, rx, ry, Math.max(3, Math.round(pe.spikes ?? 5)), Math.max(0.05, Math.min(0.95, pe.innerRatio ?? 0.45)))
  if (pe.shape === 'trapezoid') return genTrapezoid(pe.x, pe.y, pe.w, pe.h, shapeParam(pe, 'top'))
  return []
}

// Round the corners of a closed polygon of sharp anchors: trim each vertex back by
// `radius` along both edges and bridge with a bezier arc. Per-corner trim is capped
// to half the shorter adjacent edge so neighbouring fillets never overlap.
export function roundCorners(pts: PathPoint[], radius: number): PathPoint[] {
  const n = pts.length
  if (n < 3 || radius <= 0) return pts
  const K = 0.5523  // circle-arc bezier constant
  const out: PathPoint[] = []
  for (let i = 0; i < n; i++) {
    const V = pts[i], P = pts[(i - 1 + n) % n], N = pts[(i + 1) % n]
    const ivx = V.x - P.x, ivy = V.y - P.y, iLen = Math.hypot(ivx, ivy) || 1
    const ovx = N.x - V.x, ovy = N.y - V.y, oLen = Math.hypot(ovx, ovy) || 1
    const t = Math.min(radius, iLen / 2, oLen / 2)
    const dix = ivx / iLen, diy = ivy / iLen   // incoming edge dir (P→V)
    const dox = ovx / oLen, doy = ovy / oLen   // outgoing edge dir (V→N)
    out.push({ x: V.x - dix * t, y: V.y - diy * t, hOut: [dix * t * K, diy * t * K] })
    out.push({ x: V.x + dox * t, y: V.y + doy * t, hIn: [-dox * t * K, -doy * t * K] })
  }
  return out
}

// Unified corner-radius handle geometry (local coords): an origin corner, a unit
// drag direction (radius = projection of the pointer onto it) and the max radius.
// Rect → top-left corner, diagonal drag. Roundable shapes → top vertex, dragged
// toward the centre. Returns null for anything without an adjustable radius.
export function radiusHandleGeom(el: VectorElement): { ox: number; oy: number; ux: number; uy: number; maxR: number; r: number } | null {
  if (el.type === 'rect') {
    const { x: bx, y: by, w: bw, h: bh } = elBBox(el)
    const maxR = Math.min(bw, bh) / 2
    const r = Math.max(0, Math.min((el as RectElement).cornerRadius ?? 0, maxR))
    return { ox: bx, oy: by, ux: Math.SQRT1_2, uy: Math.SQRT1_2, maxR, r }
  }
  if (el.type === 'path' && isRoundableShape((el as PathElement).shape)) {
    const pe = el as PathElement
    const base = baseShapePoints(pe)
    if (base.length < 3) return null
    const cx = pe.x + pe.w / 2, cy = pe.y + pe.h / 2, V = base[0]
    let ux = cx - V.x, uy = cy - V.y; const l = Math.hypot(ux, uy) || 1; ux /= l; uy /= l
    let maxR = Infinity
    for (let i = 0; i < base.length; i++) { const A = base[i], B = base[(i + 1) % base.length]; maxR = Math.min(maxR, Math.hypot(B.x - A.x, B.y - A.y) / 2) }
    const r = Math.max(0, Math.min(pe.params?.cornerRadius ?? 0, maxR))
    return { ox: V.x, oy: V.y, ux, uy, maxR, r }
  }
  return null
}

// Local position of the corner-radius handle dot (with a floor so it stays
// grabbable near radius 0), derived from the unified geometry above.
export function radiusHandleLocal(el: VectorElement, zoom: number): { hx: number; hy: number } | null {
  const g = radiusHandleGeom(el); if (!g) return null
  const d = Math.max(g.r, 14 / zoom)
  return { hx: g.ox + g.ux * d, hy: g.oy + g.uy * d }
}

// Rotate a world point into an element's local (un-rotated) frame about its centre.
export function toElementLocal(el: VectorElement, px: number, py: number): { x: number; y: number } {
  if (!el.rotation) return { x: px, y: py }
  const { x: bx, y: by, w: bw, h: bh } = elBBox(el)
  const cx = bx + bw / 2, cy = by + bh / 2
  const a = -el.rotation * Math.PI / 180, dx = px - cx, dy = py - cy
  return { x: cx + dx * Math.cos(a) - dy * Math.sin(a), y: cy + dx * Math.sin(a) + dy * Math.cos(a) }
}

// Precise, rotation-aware hit-testing: point-in-fill / point-on-stroke against
// the cached Path2D (was a plain bounding-box test - impossible to click through
// the empty inside of a ring, or select overlapping shapes reliably).
export let _hitCtx: CanvasRenderingContext2D | null = null
export function hitTest(el: VectorElement, px: number, py: number, zoom = 1): boolean {
  if (isContainer(el)) return false   // containers have no geometry
  const lp = worldToLocal(px, py, el)     // undo the element's own rotation
  if (el.type === 'text' || el.type === 'image') {
    const pad = 2 / zoom
    return lp.x >= el.x - pad && lp.x <= el.x + el.w + pad && lp.y >= el.y - pad && lp.y <= el.y + el.h + pad
  }
  const p2d = elPath2D(el)
  if (!p2d) return false
  if (!_hitCtx) _hitCtx = document.createElement('canvas').getContext('2d')
  const hctx = _hitCtx
  if (!hctx) return false
  // Fill region counts whenever the shape carries a fill - a filled OPEN path is
  // rendered by implicitly closing it (ctx.fill), so its visible (non-transparent)
  // area is clickable too, exactly matching what the user sees.
  if (el.fill.type !== 'none' && hctx.isPointInPath(p2d, lp.x, lp.y, fillRule(el))) return true
  // Stroke band - with a comfortable minimum grab width at any zoom.
  const grab = 8 / zoom
  const sw = el.stroke && el.stroke.width > 0 ? el.stroke.width : 0
  hctx.lineWidth = Math.max(sw, grab)
  return hctx.isPointInStroke(p2d, lp.x, lp.y)
}

// ── Geometry helpers ───────────────────────────────────────────────────────────
// True bounding box of a bezier path INCLUDING curve extrema - a curve can bulge
// well past its anchors, so an anchors-only box clips the selection frame.
export function pathBounds(pts: PathPoint[], closed: boolean): { x: number; y: number; w: number; h: number } {
  if (!pts.length) return { x: 0, y: 0, w: 0, h: 0 }
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity
  const extend = (x: number, y: number) => {
    if (x < minX) minX = x; if (x > maxX) maxX = x
    if (y < minY) minY = y; if (y > maxY) maxY = y
  }
  // 1D cubic extrema: roots of the derivative inside (0,1).
  const axis = (p0: number, c1: number, c2: number, p3: number, out: number[]) => {
    const lo = Math.min(p0, p3), hi = Math.max(p0, p3)
    if (c1 >= lo && c1 <= hi && c2 >= lo && c2 <= hi) return   // hull inside endpoints
    const a = c1 - p0, b = c2 - c1, c = p3 - c2
    const A = a - 2 * b + c, B = 2 * (b - a), C = a
    const ts: number[] = []
    if (Math.abs(A) < 1e-12) { if (Math.abs(B) > 1e-12) ts.push(-C / B) }
    else {
      const disc = B * B - 4 * A * C
      if (disc >= 0) { const s = Math.sqrt(disc); ts.push((-B + s) / (2 * A), (-B - s) / (2 * A)) }
    }
    for (const t of ts) {
      if (t <= 0 || t >= 1) continue
      const u = 1 - t
      out.push(u * u * u * p0 + 3 * u * u * t * c1 + 3 * u * t * t * c2 + t * t * t * p3)
    }
  }
  const seg = (a: PathPoint, b: PathPoint) => {
    if (!a.hOut && !b.hIn) return   // straight segment: endpoints suffice
    const c1x = a.hOut ? a.x + a.hOut[0] : a.x, c1y = a.hOut ? a.y + a.hOut[1] : a.y
    const c2x = b.hIn  ? b.x + b.hIn[0]  : b.x, c2y = b.hIn  ? b.y + b.hIn[1]  : b.y
    const xs: number[] = [], ys: number[] = []
    axis(a.x, c1x, c2x, b.x, xs)
    axis(a.y, c1y, c2y, b.y, ys)
    for (const x of xs) { if (x < minX) minX = x; if (x > maxX) maxX = x }
    for (const y of ys) { if (y < minY) minY = y; if (y > maxY) maxY = y }
  }
  // Split into subpaths on `move` markers; honour the closing segment.
  const subs: PathPoint[][] = []
  let cur: PathPoint[] = []
  pts.forEach((p, i) => { if (p.move && i > 0) { subs.push(cur); cur = [] } cur.push(p) })
  if (cur.length) subs.push(cur)
  for (const sub of subs) {
    for (const p of sub) extend(p.x, p.y)
    for (let i = 0; i < sub.length - 1; i++) seg(sub[i], sub[i + 1])
    if (closed && sub.length > 2) seg(sub[sub.length - 1], sub[0])
  }
  return { x: minX, y: minY, w: maxX - minX, h: maxY - minY }
}
export function elBBox(el: VectorElement): { x: number; y: number; w: number; h: number } {
  if (el.type === 'path') {
    const cached = bboxCache.get(el)
    if (cached) return cached
    const pe = el as PathElement
    if (pe.points.length) {
      const b = pathBounds(pe.points, pe.closed)
      bboxCache.set(el, b)
      return b
    }
  }
  return { x: el.x, y: el.y, w: el.w, h: el.h }
}
// World-space corners of an element together with the interior angle (deg) between the
// two edges meeting there. Angles are rotation-invariant, so they are measured on the
// local outline; only the vertex position is rotated into world space. Used by the
// hover angle-readout (inspect whether e.g. a "rectangle" still has 90° corners).
// `a1`/`a2` are the WORLD-space directions (radians) of the two edges leaving the vertex -
// used to draw the angle's arms plus its arc / right-angle marker.
// `ptIndex` = index of the vertex in a PATH's `points` array (or -1 for the corners of a
// parametric rect/image/text, whose 90° corners are not point-editable). Enables the
// double-click / context-menu "edit angle" flow.
export function elCornerAngles(el: VectorElement): { x: number; y: number; deg: number; a1: number; a2: number; ptIndex: number }[] {
  const out: { x: number; y: number; deg: number; a1: number; a2: number; ptIndex: number }[] = []
  const subs: { x: number; y: number; gi: number }[][] = []
  let closed = true
  if (el.type === 'path') {
    const pe = el as PathElement
    closed = pe.closed
    let cur: { x: number; y: number; gi: number }[] = []
    pe.points.forEach((p, i) => { if (p.move && i > 0) { subs.push(cur); cur = [] } cur.push({ x: p.x, y: p.y, gi: i }) })
    if (cur.length) subs.push(cur)
  } else if (el.type === 'rect' || el.type === 'image' || el.type === 'text') {
    subs.push([{ x: el.x, y: el.y, gi: -1 }, { x: el.x + el.w, y: el.y, gi: -1 }, { x: el.x + el.w, y: el.y + el.h, gi: -1 }, { x: el.x, y: el.y + el.h, gi: -1 }])
  } else return out
  const rot = ((el.rotation || 0) * Math.PI) / 180, c = Math.cos(rot), s = Math.sin(rot)
  const bb = elBBox(el), ccx = bb.x + bb.w / 2, ccy = bb.y + bb.h / 2
  for (const sub of subs) {
    const n = sub.length
    if (n < 3) continue
    for (let i = 0; i < n; i++) {
      if (!closed && (i === 0 || i === n - 1)) continue   // open-path endpoints have no interior angle
      const V = sub[i], P = sub[(i - 1 + n) % n], N = sub[(i + 1) % n]
      const v1x = P.x - V.x, v1y = P.y - V.y, v2x = N.x - V.x, v2y = N.y - V.y
      const l1 = Math.hypot(v1x, v1y), l2 = Math.hypot(v2x, v2y)
      if (l1 < 1e-6 || l2 < 1e-6) continue
      const cosA = Math.max(-1, Math.min(1, (v1x * v2x + v1y * v2y) / (l1 * l2)))
      // Edge directions rotated into world space (rotation preserves the angle itself).
      const e1x = c * v1x - s * v1y, e1y = s * v1x + c * v1y
      const e2x = c * v2x - s * v2y, e2y = s * v2x + c * v2y
      out.push({
        x: ccx + c * (V.x - ccx) - s * (V.y - ccy),
        y: ccy + s * (V.x - ccx) + c * (V.y - ccy),
        deg: (Math.acos(cosA) * 180) / Math.PI,
        a1: Math.atan2(e1y, e1x),
        a2: Math.atan2(e2y, e2x),
        ptIndex: V.gi,
      })
    }
  }
  return out
}
// Set the interior angle at vertex `ptIndex` of a path to `deg`, by rotating the OUTGOING
// arm (V→next) about the vertex while keeping the incoming arm (prev→V) fixed. Returns a
// new points array (bbox recomputed by the caller). World-invariant elsewhere.
// Rigidly rotate an anchor (position AND its bezier handles) about a pivot.
export function rotPtAround(p: PathPoint, ox: number, oy: number, ang: number): PathPoint {
  const c = Math.cos(ang), s = Math.sin(ang)
  const dx = p.x - ox, dy = p.y - oy
  const np: PathPoint = { ...p, x: ox + c * dx - s * dy, y: oy + s * dx + c * dy }
  if (p.hIn)  np.hIn  = [c * p.hIn[0]  - s * p.hIn[1],  s * p.hIn[0]  + c * p.hIn[1]]
  if (p.hOut) np.hOut = [c * p.hOut[0] - s * p.hOut[1], s * p.hOut[0] + c * p.hOut[1]]
  return np
}
// Editing one corner necessarily cascades to the connected neighbours (the interior
// angles of a polyline sum to a fixed total). `strat` picks WHICH point absorbs the
// change: 'out' rotates the outgoing arm (moves the next vertex → shifts angles at
// next & next+1), 'in' rotates the incoming arm (moves the prev vertex → shifts
// prev & prev-1), 'split' rotates both half each about the bisector (symmetric).
export type AngleStrat = 'out' | 'in' | 'split'
export function setPathCornerAngle(pe: PathElement, ptIndex: number, deg: number, strat: AngleStrat = 'out'): PathPoint[] {
  const pts = pe.points
  const n = pts.length
  if (ptIndex < 0 || ptIndex >= n) return pts
  // Neighbours within the same subpath (respecting `move` breaks + closure).
  let start = ptIndex; while (start > 0 && !pts[start].move) start--
  let end = ptIndex; while (end + 1 < n && !pts[end + 1].move) end++
  const len = end - start + 1
  if (len < 3) return pts
  const rel = ptIndex - start
  const prevI = start + ((rel - 1 + len) % len)
  const nextI = start + ((rel + 1) % len)
  const V = pts[ptIndex], P = pts[prevI], N = pts[nextI]
  const v1x = P.x - V.x, v1y = P.y - V.y, v2x = N.x - V.x, v2y = N.y - V.y
  if (Math.hypot(v1x, v1y) < 1e-6 || Math.hypot(v2x, v2y) < 1e-6) return pts
  const cross = v1x * v2y - v1y * v2x
  const cur = Math.atan2(cross, v1x * v2x + v1y * v2y)   // signed angle prev→next in (-π,π]
  const sign = cur < 0 ? -1 : 1
  const target = sign * (deg * Math.PI) / 180
  const rotBy = target - cur
  if (strat === 'in')
    return pts.map((p, i) => i === prevI ? rotPtAround(P, V.x, V.y, -rotBy) : p)
  if (strat === 'split')
    return pts.map((p, i) => i === nextI ? rotPtAround(N, V.x, V.y, rotBy / 2)
                           : i === prevI ? rotPtAround(P, V.x, V.y, -rotBy / 2) : p)
  return pts.map((p, i) => i === nextI ? rotPtAround(N, V.x, V.y, rotBy) : p)
}
export function selBBox(els: VectorElement[]): { x: number; y: number; w: number; h: number } | null {
  if (!els.length) return null
  const bs = els.map(elBBox)
  const x = Math.min(...bs.map(b => b.x)), y = Math.min(...bs.map(b => b.y))
  const r = Math.max(...bs.map(b => b.x + b.w)), b = Math.max(...bs.map(b => b.y + b.h))
  return { x, y, w: r - x, h: b - y }
}

// ── Isometry helpers (Illustrator-style symmetry tools) ─────────────────────────
// Rotate an element around an ARBITRARY world pivot. Exact for every element
// type: rendering rotates an element about its own bbox centre, so carrying the
// centre along the rotation and adding the angle reproduces the full isometry.
// Container elements hold children via `parentId` and carry no geometry of their
// own: plain groups and symmetry containers.
export function isContainer(el: { type: string }): boolean { return el.type === 'group' || el.type === 'symmetry' }

export function rotateElementAround(el: VectorElement, px: number, py: number, angDeg: number): VectorElement {
  if (isContainer(el)) return el
  const rad = (angDeg * Math.PI) / 180, co = Math.cos(rad), si = Math.sin(rad)
  const cx = el.x + el.w / 2, cy = el.y + el.h / 2
  const nx = px + co * (cx - px) - si * (cy - py)
  const ny = py + si * (cx - px) + co * (cy - py)
  const moved = translateEl(el, nx - cx, ny - cy)
  return { ...moved, rotation: (((el.rotation + angDeg) % 360) + 360) % 360 }
}
// Reflect an element across the axis through (cx,cy) at `axisDeg`. Paths get their
// geometry truly mirrored (rotation baked in); symmetric shapes (rect/ellipse) use
// the exact centre+angle identity; text/images keep their content unmirrored
// (position and orientation reflect, like most vector editors' default).
export function reflectElement(el: VectorElement, cx: number, cy: number, axisDeg: number): VectorElement {
  if (isContainer(el)) return el
  const a = (axisDeg * Math.PI) / 180
  const dx = Math.cos(a), dy = Math.sin(a)
  const refl = (px: number, py: number): [number, number] => {
    const vx = px - cx, vy = py - cy
    const d = vx * dx + vy * dy
    return [cx + 2 * d * dx - vx, cy + 2 * d * dy - vy]
  }
  const reflVec = (vx: number, vy: number): [number, number] => {
    const d = vx * dx + vy * dy
    return [2 * d * dx - vx, 2 * d * dy - vy]
  }
  if (el.type === 'path') {
    const pe = el as PathElement
    // Bake the element's own rotation into the points, then mirror everything.
    const ecx = el.x + el.w / 2, ecy = el.y + el.h / 2
    const rot = (el.rotation * Math.PI) / 180, rc = Math.cos(rot), rs = Math.sin(rot)
    const bakePt = (px: number, py: number): [number, number] =>
      el.rotation ? [ecx + rc * (px - ecx) - rs * (py - ecy), ecy + rs * (px - ecx) + rc * (py - ecy)] : [px, py]
    const bakeVec = (vx: number, vy: number): [number, number] =>
      el.rotation ? [rc * vx - rs * vy, rs * vx + rc * vy] : [vx, vy]
    const pts = pe.points.map(p => {
      const [bx, by] = bakePt(p.x, p.y)
      const [px2, py2] = refl(bx, by)
      const hIn  = p.hIn  ? reflVec(...bakeVec(p.hIn[0],  p.hIn[1]))  : undefined
      const hOut = p.hOut ? reflVec(...bakeVec(p.hOut[0], p.hOut[1])) : undefined
      return { ...p, x: px2, y: py2, hIn, hOut }
    })
    const bb = pathBounds(pts, pe.closed)
    return { ...pe, points: pts, rotation: 0, x: bb.x, y: bb.y, w: bb.w, h: bb.h }
  }
  const ecx = el.x + el.w / 2, ecy = el.y + el.h / 2
  const [nx, ny] = refl(ecx, ecy)
  const out = { ...el, x: nx - el.w / 2, y: ny - el.h / 2,
    rotation: (((2 * axisDeg - el.rotation) % 360) + 360) % 360 } as VectorElement
  // Asymmetric per-corner radii: remap the corner order under H/V mirrors.
  if (el.type === 'rect' && (el as RectElement).corners) {
    const [tl, tr, br, bl] = (el as RectElement).corners!
    const m = ((axisDeg % 180) + 180) % 180
    if (Math.abs(m - 90) < 45) (out as RectElement).corners = [tr, tl, bl, br]   // vertical axis
    else                       (out as RectElement).corners = [bl, br, tr, tl]   // horizontal axis
  }
  return out
}

// Derived symmetry clones of ONE source element inside a symmetry container.
// Deterministic ids (`<src>::symK`) make reconciliation stable; clones are locked
// (uneditable), parented to the container and tagged so they never recurse.
export function genSymClones(container: SymmetryElement, src: VectorElement): VectorElement[] {
  if (isContainer(src) || src.symOf) return []
  const { symMode: mode, cx, cy } = container
  let k = 0
  const mk = (e: VectorElement): VectorElement => {
    const c = structuredClone(e)
    c.id = `${src.id}::sym${k}`
    c.parentId = container.id
    c.symOf = src.id; c.symIdx = k; c.locked = true
    k++
    return c
  }
  // The whole symmetry frame can be rotated (container.rotation): mirror axes turn
  // with it; the 180° and radial rotations are frame-angle-invariant.
  const rot = container.rotation || 0
  const out: VectorElement[] = []
  if (mode === 'v' || mode === 'vh') out.push(mk(reflectElement(src, cx, cy, 90 + rot)))
  if (mode === 'h' || mode === 'vh') out.push(mk(reflectElement(src, cx, cy, 0 + rot)))
  if (mode === 'vh') out.push(mk(rotateElementAround(src, cx, cy, 180)))
  if (mode === 'radial') {
    const n = Math.max(2, Math.min(72, container.symCount))
    for (let j = 1; j < n; j++) out.push(mk(rotateElementAround(src, cx, cy, (j * 360) / n)))
  }
  return out
}
// Inverse of the transform genSymClones applies to make clone `symIdx` - maps a
// canvas point from the clone's frame back to the source's, so edits on a clone can
// be redirected onto its source (all isometries → simple inverses).
export function symCloneInverse(container: SymmetryElement, symIdx: number): ((x: number, y: number) => { x: number; y: number }) | null {
  const { symMode: mode, cx, cy } = container
  const rot = container.rotation || 0
  const reflPt = (axisDeg: number) => (x: number, y: number) => {   // reflection is self-inverse
    const a = (axisDeg * Math.PI) / 180, dx = Math.cos(a), dy = Math.sin(a)
    const vx = x - cx, vy = y - cy, d = vx * dx + vy * dy
    return { x: cx + 2 * d * dx - vx, y: cy + 2 * d * dy - vy }
  }
  const rotPt = (ang: number) => (x: number, y: number) => {
    const r = (ang * Math.PI) / 180, c = Math.cos(r), s = Math.sin(r)
    const vx = x - cx, vy = y - cy
    return { x: cx + c * vx - s * vy, y: cy + s * vx + c * vy }
  }
  const list: ((x: number, y: number) => { x: number; y: number })[] = []
  if (mode === 'v' || mode === 'vh') list.push(reflPt(90 + rot))
  if (mode === 'h' || mode === 'vh') list.push(reflPt(0 + rot))
  if (mode === 'vh') list.push(rotPt(-180))
  if (mode === 'radial') {
    const n = Math.max(2, Math.min(72, container.symCount))
    for (let j = 1; j < n; j++) list.push(rotPt(-(j * 360) / n))
  }
  return list[symIdx] ?? null
}
// Apply, to a canvas context, the FORWARD isometry genSymClones used to place clone
// `symIdx`. Reflected clones bake their rotation into points (no `rotation` field), so
// their selection box can't be re-derived from a bbox+angle - instead we draw the
// SOURCE's (correct) box under this transform, landing it exactly on the clone.
export function applySymCloneForward(ctx: CanvasRenderingContext2D, container: SymmetryElement, symIdx: number): boolean {
  const { symMode: mode, cx, cy } = container
  const rot = container.rotation || 0
  const list: ({ refl: number } | { rot: number })[] = []
  if (mode === 'v' || mode === 'vh') list.push({ refl: 90 + rot })
  if (mode === 'h' || mode === 'vh') list.push({ refl: 0 + rot })
  if (mode === 'vh') list.push({ rot: 180 })
  if (mode === 'radial') { const n = Math.max(2, Math.min(72, container.symCount)); for (let j = 1; j < n; j++) list.push({ rot: (j * 360) / n }) }
  const t = list[symIdx]; if (!t) return false
  ctx.translate(cx, cy)
  if ('refl' in t) { const a = (t.refl * Math.PI) / 180; ctx.rotate(a); ctx.scale(1, -1); ctx.rotate(-a) }
  else ctx.rotate((t.rot * Math.PI) / 180)
  ctx.translate(-cx, -cy)
  return true
}
// Scale an element by (sx,sy) about `anchor` (given in the frame's LOCAL coords),
// where the frame is rotated by `ang` about pivot (px,py). Used to resize a whole
// container by dragging its (possibly tilted) selection box. Rect/ellipse keep their
// type for axis-aligned scaling; otherwise they fall back to an editable path.
export function scaleElementInFrame(el: VectorElement, px: number, py: number, ang: number,
                            ax: number, ay: number, sx: number, sy: number): VectorElement {
  const ar = (ang * Math.PI) / 180, c = Math.cos(ar), s = Math.sin(ar)
  const toLocal = (x: number, y: number): [number, number] => { const dx = x - px, dy = y - py; return [px + c * dx + s * dy, py - s * dx + c * dy] }
  const toWorld = (lx: number, ly: number): [number, number] => { const dx = lx - px, dy = ly - py; return [px + c * dx - s * dy, py + s * dx + c * dy] }
  const M = (x: number, y: number): [number, number] => { const [lx, ly] = toLocal(x, y); return toWorld(ax + (lx - ax) * sx, ay + (ly - ay) * sy) }
  const L = (vx: number, vy: number): [number, number] => { const llx = c * vx + s * vy, lly = -s * vx + c * vy; const X = llx * sx, Y = lly * sy; return [c * X - s * Y, s * X + c * Y] }
  const axisAligned = ang % 360 === 0
  if (el.type === 'symmetry') { const [ncx, ncy] = M((el as SymmetryElement).cx, (el as SymmetryElement).cy); return { ...el, cx: ncx, cy: ncy } as VectorElement }
  if (el.type === 'group') return el   // no geometry - its leaves scale individually
  if (el.type === 'path') {
    const pe = el as PathElement
    const pts = pe.points.map(p => {
      const [nx, ny] = M(p.x, p.y)
      return { ...p, x: nx, y: ny, hIn: p.hIn ? L(p.hIn[0], p.hIn[1]) : undefined, hOut: p.hOut ? L(p.hOut[0], p.hOut[1]) : undefined }
    })
    const bb = pathBounds(pts, pe.closed)
    return { ...pe, points: pts, x: bb.x, y: bb.y, w: bb.w, h: bb.h }
  }
  if (el.type === 'rect' || el.type === 'ellipse') {
    if (axisAligned && !el.rotation) {
      const [x1, y1] = M(el.x, el.y), [x2, y2] = M(el.x + el.w, el.y + el.h)
      const out = { ...el, x: Math.min(x1, x2), y: Math.min(y1, y2), w: Math.abs(x2 - x1), h: Math.abs(y2 - y1) } as VectorElement
      if (el.type === 'rect' && (el as RectElement).cornerRadius) (out as RectElement).cornerRadius = (el as RectElement).cornerRadius * Math.min(Math.abs(sx), Math.abs(sy))
      return out
    }
    return scaleElementInFrame(toPathElement(el), px, py, ang, ax, ay, sx, sy)
  }
  // text / image: scale position + box (text also scales its size).
  const [x1, y1] = M(el.x, el.y), [x2, y2] = M(el.x + el.w, el.y + el.h)
  const out = { ...el, x: Math.min(x1, x2), y: Math.min(y1, y2), w: Math.abs(x2 - x1), h: Math.abs(y2 - y1) } as VectorElement
  if (el.type === 'text') (out as TextElement).fontSize = Math.max(1, (el as TextElement).fontSize * Math.abs(sy))
  return out
}
// Rotate a symmetry container's frame around a pivot: spin its centre and add to
// the frame angle. Cascaded to its source leaves (rotated around the same pivot),
// this rigidly turns the whole pattern.
export function rotateContainerFrame(c: SymmetryElement, px: number, py: number, angDeg: number): SymmetryElement {
  const r = (angDeg * Math.PI) / 180, co = Math.cos(r), si = Math.sin(r)
  const vx = c.cx - px, vy = c.cy - py
  return { ...c, cx: px + co * vx - si * vy, cy: py + si * vx + co * vy,
    rotation: (((c.rotation + angDeg) % 360) + 360) % 360 }
}
// All derived clones for a symmetry container: every non-clone leaf it contains,
// reflected/rotated. Clones are flattened directly under the container.
export function genContainerClones(els: VectorElement[], container: SymmetryElement): VectorElement[] {
  const sources = descendantLeaves(els, container.id).filter(e => !e.symOf)
  const out: VectorElement[] = []
  for (const src of sources) out.push(...genSymClones(container, src))
  return out
}