// Pen-tool path model and geometry: anchors/paths, Bezier math, Schneider curve
// fitting and the scan-line rasteriser. Pure functions - no tool state, no DOM.
// (Attribution for the curve-fitting algorithm: see the header of ./pen.ts.)
// ═══════════════════════════════════════════════════════════════════════════
//  Path model
// ═══════════════════════════════════════════════════════════════════════════

/** A point in DOCUMENT space. Every coordinate in this module is document space. */
export interface Vec { x: number; y: number }

/**
 * `smooth` keeps the two handles collinear and mirrored when one is dragged
 * (GIMP's `GIMP_ANCHOR_FEATURE_SYMMETRIC`); `corner` lets them move freely.
 */
export type AnchorKind = 'smooth' | 'corner'

/**
 * One anchor point and its two control handles, in ABSOLUTE document
 * coordinates (as GIMP stores them, rather than as offsets).
 *
 * `in` controls the segment ARRIVING at the anchor, `out` the segment LEAVING
 * it. A handle sitting exactly on the anchor means "no tangent on that side",
 * which is how a freshly clicked pen point starts out.
 */
export interface Anchor {
  x: number
  y: number
  ix: number
  iy: number
  ox: number
  oy: number
  kind: AnchorKind
}

/** A single sub-path: an ordered anchor list, open or closed. */
export interface Path {
  anchors: Anchor[]
  closed: boolean
}

/** A cubic Bézier segment: start, first control, second control, end. */
export type Cubic = readonly [Vec, Vec, Vec, Vec]

/** Which part of an anchor a reference points at. */
export type PointPart = 'anchor' | 'in' | 'out'

/** Identifies one draggable point in the model. */
export interface PointRef {
  path: number
  anchor: number
  part: PointPart
}

// ── Construction ────────────────────────────────────────────────────────────

/** A fresh anchor whose handles sit on the point itself (a corner). */
export function makeAnchor(x: number, y: number, kind: AnchorKind = 'corner'): Anchor {
  return { x, y, ix: x, iy: y, ox: x, oy: y, kind }
}

export const makePath = (anchors: Anchor[] = [], closed = false): Path => ({ anchors, closed })

export const cloneAnchor = (a: Anchor): Anchor => ({ ...a })

export const clonePath = (p: Path): Path => ({ anchors: p.anchors.map(cloneAnchor), closed: p.closed })

/** Number of drawable segments: `n` when closed, `n - 1` when open. */
export function segmentCount(p: Path): number {
  const n = p.anchors.length
  if (n < 2) return 0
  return p.closed ? n : n - 1
}

/** The two anchor indices bounding segment `i`. */
export function segmentEnds(p: Path, i: number): [number, number] | null {
  const n = p.anchors.length
  if (i < 0 || i >= segmentCount(p)) return null
  return [i, (i + 1) % n]
}

/** Control polygon of segment `i`, or null when the index is out of range. */
export function segmentCubic(p: Path, i: number): Cubic | null {
  const ends = segmentEnds(p, i)
  if (!ends) return null
  const a = p.anchors[ends[0]]
  const b = p.anchors[ends[1]]
  return [
    { x: a.x, y: a.y },
    { x: a.ox, y: a.oy },
    { x: b.ix, y: b.iy },
    { x: b.x, y: b.y },
  ]
}

// ── Small vector helpers ────────────────────────────────────────────────────

export const dist2 = (a: Vec, b: Vec): number => {
  const dx = a.x - b.x
  const dy = a.y - b.y
  return dx * dx + dy * dy
}
export const dist = (a: Vec, b: Vec): number => Math.sqrt(dist2(a, b))
export const sub = (a: Vec, b: Vec): Vec => ({ x: a.x - b.x, y: a.y - b.y })
export const add = (a: Vec, b: Vec): Vec => ({ x: a.x + b.x, y: a.y + b.y })
export const scale = (a: Vec, k: number): Vec => ({ x: a.x * k, y: a.y * k })
export const dot = (a: Vec, b: Vec): number => a.x * b.x + a.y * b.y
export function normalize(v: Vec): Vec {
  const len = Math.hypot(v.x, v.y)
  return len > 1e-12 ? { x: v.x / len, y: v.y / len } : { x: 0, y: 0 }
}

// ═══════════════════════════════════════════════════════════════════════════
//  Bézier geometry
// ═══════════════════════════════════════════════════════════════════════════

/** Point of a cubic at parameter `t`, evaluated with the Bernstein basis. */
export function cubicAt(c: Cubic, t: number): Vec {
  const mt = 1 - t
  const a = mt * mt * mt
  const b = 3 * mt * mt * t
  const d = 3 * mt * t * t
  const e = t * t * t
  return {
    x: a * c[0].x + b * c[1].x + d * c[2].x + e * c[3].x,
    y: a * c[0].y + b * c[1].y + d * c[2].y + e * c[3].y,
  }
}

/** First derivative of a cubic at `t` (the tangent vector, not normalised). */
export function cubicTangent(c: Cubic, t: number): Vec {
  const mt = 1 - t
  const a = 3 * mt * mt
  const b = 6 * mt * t
  const d = 3 * t * t
  return {
    x: a * (c[1].x - c[0].x) + b * (c[2].x - c[1].x) + d * (c[3].x - c[2].x),
    y: a * (c[1].y - c[0].y) + b * (c[2].y - c[1].y) + d * (c[3].y - c[2].y),
  }
}

export const mix = (a: Vec, b: Vec, t: number): Vec => ({
  x: a.x + (b.x - a.x) * t,
  y: a.y + (b.y - a.y) * t,
})

/**
 * De Casteljau subdivision at `t`. The two returned cubics reproduce the
 * original curve EXACTLY (up to floating-point round-off): the left one covers
 * `[0, t]`, the right one `[t, 1]`. This is the operation that makes
 * `anchor-add` non-destructive, and it mirrors
 * `gimp_bezier_stroke_anchor_insert()`.
 */
export function splitCubic(c: Cubic, t: number): [Cubic, Cubic] {
  const p01 = mix(c[0], c[1], t)
  const p12 = mix(c[1], c[2], t)
  const p23 = mix(c[2], c[3], t)
  const p012 = mix(p01, p12, t)
  const p123 = mix(p12, p23, t)
  const mid = mix(p012, p123, t)
  return [
    [c[0], p01, p012, mid],
    [mid, p123, p23, c[3]],
  ]
}

/** True when the control polygon is flat enough to be drawn as a line. */
export function isFlat(c: Cubic, tol: number): boolean {
  // Distance of both control points from the chord, compared without a sqrt.
  const ux = 3 * c[1].x - 2 * c[0].x - c[3].x
  const uy = 3 * c[1].y - 2 * c[0].y - c[3].y
  const vx = 3 * c[2].x - c[0].x - 2 * c[3].x
  const vy = 3 * c[2].y - c[0].y - 2 * c[3].y
  const m = Math.max(ux * ux, vx * vx) + Math.max(uy * uy, vy * vy)
  return m <= 16 * tol * tol
}

/** Adaptive flattening; appends every point but the first one to `out`. */
export function flattenCubic(c: Cubic, tol: number, out: Vec[], depth = 0): void {
  if (depth > 16 || isFlat(c, tol)) {
    out.push({ x: c[3].x, y: c[3].y })
    return
  }
  const [l, r] = splitCubic(c, 0.5)
  flattenCubic(l, tol, out, depth + 1)
  flattenCubic(r, tol, out, depth + 1)
}

/**
 * Polyline approximation of a path, in document space. The first point is
 * included; a closed path does NOT repeat its first point at the end.
 */
export function flattenPath(p: Path, tol = 0.15): Vec[] {
  const out: Vec[] = []
  if (p.anchors.length === 0) return out
  out.push({ x: p.anchors[0].x, y: p.anchors[0].y })
  const segs = segmentCount(p)
  for (let i = 0; i < segs; i++) {
    const c = segmentCubic(p, i)
    if (c) flattenCubic(c, tol, out)
  }
  if (p.closed && out.length > 1) out.pop() // the last point is the first one again
  return out
}

/** Closest point of one segment to `pt`, by coarse sampling then refinement. */
export function nearestOnCubic(c: Cubic, pt: Vec): { t: number; d: number } {
  const STEPS = 24
  let bestT = 0
  let bestD = Infinity
  for (let i = 0; i <= STEPS; i++) {
    const t = i / STEPS
    const d = dist2(cubicAt(c, t), pt)
    if (d < bestD) {
      bestD = d
      bestT = t
    }
  }
  // Ternary refinement over the bracketing interval - the distance function is
  // unimodal there for any reasonable segment.
  let lo = Math.max(0, bestT - 1 / STEPS)
  let hi = Math.min(1, bestT + 1 / STEPS)
  for (let i = 0; i < 40 && hi - lo > 1e-7; i++) {
    const m1 = lo + (hi - lo) / 3
    const m2 = hi - (hi - lo) / 3
    if (dist2(cubicAt(c, m1), pt) < dist2(cubicAt(c, m2), pt)) hi = m2
    else lo = m1
  }
  const t = (lo + hi) / 2
  return { t, d: dist(cubicAt(c, t), pt) }
}

/** Closest point over a whole path. */
export function nearestOnPath(p: Path, pt: Vec): { seg: number; t: number; d: number } | null {
  const segs = segmentCount(p)
  if (segs === 0) return null
  let best: { seg: number; t: number; d: number } | null = null
  for (let i = 0; i < segs; i++) {
    const c = segmentCubic(p, i)
    if (!c) continue
    const hit = nearestOnCubic(c, pt)
    if (!best || hit.d < best.d) best = { seg: i, t: hit.t, d: hit.d }
  }
  return best
}

/** Non-zero winding containment test against the flattened outline. */
export function pathContains(p: Path, pt: Vec): boolean {
  const poly = flattenPath(p)
  if (poly.length < 3) return false
  let winding = 0
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i]
    const b = poly[(i + 1) % poly.length]
    if (a.y <= pt.y) {
      if (b.y > pt.y && (b.x - a.x) * (pt.y - a.y) - (pt.x - a.x) * (b.y - a.y) > 0) winding++
    } else if (b.y <= pt.y && (b.x - a.x) * (pt.y - a.y) - (pt.x - a.x) * (b.y - a.y) < 0) {
      winding--
    }
  }
  return winding !== 0
}

// ═══════════════════════════════════════════════════════════════════════════
//  Path edition - the primitives the eight tools share
// ═══════════════════════════════════════════════════════════════════════════

/**
 * Insert an anchor on segment `seg` at parameter `t`, WITHOUT deforming the
 * curve: the segment is split with De Casteljau and the neighbouring handles
 * are retracted to the values the subdivision produced. Returns the index of
 * the new anchor, or -1 when the segment does not exist.
 *
 * Port of `gimp_bezier_stroke_anchor_insert()`.
 */
export function insertAnchor(p: Path, seg: number, t: number): number {
  const ends = segmentEnds(p, seg)
  const c = segmentCubic(p, seg)
  if (!ends || !c) return -1
  const clamped = Math.min(1, Math.max(0, t))
  const [left, right] = splitCubic(c, clamped)

  const a = p.anchors[ends[0]]
  const b = p.anchors[ends[1]]
  a.ox = left[1].x
  a.oy = left[1].y
  b.ix = right[2].x
  b.iy = right[2].y

  const mid: Anchor = {
    x: left[3].x,
    y: left[3].y,
    ix: left[2].x,
    iy: left[2].y,
    ox: right[1].x,
    oy: right[1].y,
    kind: 'smooth',
  }
  const at = ends[0] + 1
  p.anchors.splice(at, 0, mid)
  return at
}

/**
 * Delete an anchor. In GIMP an anchor always comes with its two handles and
 * `gimp_bezier_stroke_anchor_delete()` removes the three together, which joins
 * the neighbours through the handles they already own. Same here.
 *
 * A closed path that would drop under three anchors is re-opened; an empty
 * path is left empty for the caller to discard.
 */
export function removeAnchor(p: Path, index: number): boolean {
  if (index < 0 || index >= p.anchors.length) return false
  p.anchors.splice(index, 1)
  if (p.closed && p.anchors.length < 3) p.closed = false
  return true
}

/** Move an anchor to `to`, carrying its two handles along (GIMP semantics). */
export function moveAnchor(a: Anchor, to: Vec): void {
  const dx = to.x - a.x
  const dy = to.y - a.y
  a.x = to.x
  a.y = to.y
  a.ix += dx
  a.iy += dy
  a.ox += dx
  a.oy += dy
}

/**
 * Move one handle. When `symmetric` the opposite handle is mirrored through
 * the anchor, exactly like `GIMP_ANCHOR_FEATURE_SYMMETRIC`.
 */
export function moveHandle(a: Anchor, part: 'in' | 'out', to: Vec, symmetric: boolean): void {
  if (part === 'in') {
    a.ix = to.x
    a.iy = to.y
    if (symmetric) {
      a.ox = 2 * a.x - to.x
      a.oy = 2 * a.y - to.y
    }
  } else {
    a.ox = to.x
    a.oy = to.y
    if (symmetric) {
      a.ix = 2 * a.x - to.x
      a.iy = 2 * a.y - to.y
    }
  }
}

/** True when both handles rest on the anchor - a hard corner with no tangent. */
export function isEdgeAnchor(a: Anchor): boolean {
  const e = 1e-9
  return Math.abs(a.ix - a.x) < e && Math.abs(a.iy - a.y) < e
    && Math.abs(a.ox - a.x) < e && Math.abs(a.oy - a.y) < e
}

/**
 * Tangent an anchor would get from a Catmull-Rom interpolation of its
 * neighbours: `(P[i+1] - P[i-1]) / 6`, the value that turns a uniform
 * Catmull-Rom spline into C¹-continuous cubic Béziers. Endpoints of an open
 * path use the anchor itself as the missing neighbour.
 */
export function catmullTangent(p: Path, i: number): Vec {
  const n = p.anchors.length
  if (n < 2) return { x: 0, y: 0 }
  const cur = p.anchors[i]
  const prev = p.closed ? p.anchors[(i - 1 + n) % n] : p.anchors[Math.max(0, i - 1)]
  const next = p.closed ? p.anchors[(i + 1) % n] : p.anchors[Math.min(n - 1, i + 1)]
  return { x: (next.x - prev.x) / 6, y: (next.y - prev.y) / 6 }
}

/**
 * Recompute every tangent so the path passes smoothly through all its anchors -
 * the behaviour of the curvature pen. Anchors explicitly marked `corner`
 * keep their handles.
 */
export function smoothTangents(p: Path): void {
  const n = p.anchors.length
  for (let i = 0; i < n; i++) {
    const a = p.anchors[i]
    if (a.kind === 'corner' && !isEdgeAnchor(a)) continue
    const t = catmullTangent(p, i)
    a.kind = 'smooth'
    a.ox = a.x + t.x
    a.oy = a.y + t.y
    a.ix = a.x - t.x
    a.iy = a.y - t.y
  }
}

/**
 * Toggle one anchor between corner and smooth. Collapsing the handles onto the
 * anchor is GIMP's `GIMP_ANCHOR_FEATURE_EDGE`; the reverse direction rebuilds a
 * tangent from the neighbours.
 */
export function toggleAnchorKind(p: Path, i: number): void {
  const a = p.anchors[i]
  if (!a) return
  if (!isEdgeAnchor(a)) {
    a.kind = 'corner'
    a.ix = a.x
    a.iy = a.y
    a.ox = a.x
    a.oy = a.y
    return
  }
  const t = catmullTangent(p, i)
  if (Math.hypot(t.x, t.y) < 1e-9) return // nothing sensible to derive
  a.kind = 'smooth'
  a.ox = a.x + t.x
  a.oy = a.y + t.y
  a.ix = a.x - t.x
  a.iy = a.y - t.y
}

// ═══════════════════════════════════════════════════════════════════════════
//  Schneider curve fitting - the free-hand pen
// ═══════════════════════════════════════════════════════════════════════════

export const B0 = (u: number): number => (1 - u) ** 3
export const B1 = (u: number): number => 3 * u * (1 - u) ** 2
export const B2 = (u: number): number => 3 * u * u * (1 - u)
export const B3 = (u: number): number => u ** 3

/** Chord-length parameterisation of `pts[first..last]`, normalised to [0,1]. */
export function chordLengthParameterize(pts: Vec[], first: number, last: number): number[] {
  const u: number[] = [0]
  for (let i = first + 1; i <= last; i++) u.push(u[i - first - 1] + dist(pts[i], pts[i - 1]))
  const total = u[u.length - 1]
  if (total <= 0) return u.map((_, i) => (u.length > 1 ? i / (u.length - 1) : 0))
  return u.map(v => v / total)
}

/** Least-squares fit of one cubic to `pts[first..last]` with fixed end tangents. */
export function generateBezier(pts: Vec[], first: number, last: number, uPrime: number[], tHat1: Vec, tHat2: Vec): Cubic {
  const nPts = last - first + 1
  const a: [Vec, Vec][] = []
  for (let i = 0; i < nPts; i++) a.push([scale(tHat1, B1(uPrime[i])), scale(tHat2, B2(uPrime[i]))])

  let c00 = 0
  let c01 = 0
  let c11 = 0
  let x0 = 0
  let x1 = 0
  for (let i = 0; i < nPts; i++) {
    c00 += dot(a[i][0], a[i][0])
    c01 += dot(a[i][0], a[i][1])
    c11 += dot(a[i][1], a[i][1])
    const u = uPrime[i]
    const base = {
      x: pts[first].x * (B0(u) + B1(u)) + pts[last].x * (B2(u) + B3(u)),
      y: pts[first].y * (B0(u) + B1(u)) + pts[last].y * (B2(u) + B3(u)),
    }
    const tmp = sub(pts[first + i], base)
    x0 += dot(a[i][0], tmp)
    x1 += dot(a[i][1], tmp)
  }

  const detC0C1 = c00 * c11 - c01 * c01
  const detC0X = c00 * x1 - c01 * x0
  const detXC1 = x0 * c11 - c01 * x1

  let alphaL = detC0C1 === 0 ? 0 : detXC1 / detC0C1
  let alphaR = detC0C1 === 0 ? 0 : detC0X / detC0C1

  // Degenerate system, or a fit that folds back on itself: fall back on the
  // Wu/Barsky heuristic of a third of the chord length (as Graphics Gems does).
  const segLength = dist(pts[last], pts[first])
  const epsilon = 1e-6 * segLength
  if (alphaL < epsilon || alphaR < epsilon) {
    alphaL = segLength / 3
    alphaR = segLength / 3
  }
  return [
    { x: pts[first].x, y: pts[first].y },
    add(pts[first], scale(tHat1, alphaL)),
    add(pts[last], scale(tHat2, alphaR)),
    { x: pts[last].x, y: pts[last].y },
  ]
}

/** One Newton-Raphson step towards the parameter whose point is closest to `p`. */
export function newtonRaphsonRootFind(c: Cubic, p: Vec, u: number): number {
  const q = cubicAt(c, u)
  const q1: Vec[] = []
  for (let i = 0; i <= 2; i++) q1.push(scale(sub(c[i + 1], c[i]), 3))
  const q2: Vec[] = []
  for (let i = 0; i <= 1; i++) q2.push(scale(sub(q1[i + 1], q1[i]), 2))

  const evalQuad = (pts: Vec[], t: number): Vec => {
    const mt = 1 - t
    return {
      x: mt * mt * pts[0].x + 2 * mt * t * pts[1].x + t * t * pts[2].x,
      y: mt * mt * pts[0].y + 2 * mt * t * pts[1].y + t * t * pts[2].y,
    }
  }
  const evalLin = (pts: Vec[], t: number): Vec => mix(pts[0], pts[1], t)

  const d = sub(q, p)
  const qu = evalQuad(q1, u)
  const quu = evalLin(q2, u)
  const numerator = d.x * qu.x + d.y * qu.y
  const denominator = qu.x * qu.x + qu.y * qu.y + d.x * quu.x + d.y * quu.y
  if (Math.abs(denominator) < 1e-12) return u
  return u - numerator / denominator
}

export function reparameterize(pts: Vec[], first: number, last: number, u: number[], c: Cubic): number[] {
  return u.map((ui, i) => newtonRaphsonRootFind(c, pts[first + i], ui))
}

export function computeMaxError(pts: Vec[], first: number, last: number, c: Cubic, u: number[]): { error: number; split: number } {
  let maxDist = 0
  let split = Math.floor((last - first + 1) / 2)
  for (let i = first + 1; i < last; i++) {
    const d = dist2(cubicAt(c, u[i - first]), pts[i])
    if (d >= maxDist) {
      maxDist = d
      split = i
    }
  }
  return { error: maxDist, split }
}

export function fitCubicRec(pts: Vec[], first: number, last: number, tHat1: Vec, tHat2: Vec, error: number, out: Cubic[], depth: number): void {
  const nPts = last - first + 1

  // Two points: no fitting needed, the Wu/Barsky heuristic is exact enough.
  if (nPts === 2) {
    const d = dist(pts[last], pts[first]) / 3
    out.push([
      { x: pts[first].x, y: pts[first].y },
      add(pts[first], scale(tHat1, d)),
      add(pts[last], scale(tHat2, d)),
      { x: pts[last].x, y: pts[last].y },
    ])
    return
  }

  let u = chordLengthParameterize(pts, first, last)
  let bez = generateBezier(pts, first, last, u, tHat1, tHat2)
  let { error: maxError, split } = computeMaxError(pts, first, last, bez, u)
  if (maxError < error * error) {
    out.push(bez)
    return
  }

  // Close enough to converge: try reparameterising before giving up and splitting.
  if (maxError < (error * error) * 16) {
    for (let i = 0; i < 4; i++) {
      const uPrime = reparameterize(pts, first, last, u, bez)
      const nextBez = generateBezier(pts, first, last, uPrime, tHat1, tHat2)
      const next = computeMaxError(pts, first, last, nextBez, uPrime)
      u = uPrime
      bez = nextBez
      maxError = next.error
      split = next.split
      if (maxError < error * error) {
        out.push(bez)
        return
      }
    }
  }

  if (depth > 24 || split <= first || split >= last) {
    // Refuse to recurse forever on pathological input; keep the best fit found.
    out.push(bez)
    return
  }

  // Split at the worst point, with a tangent taken from its two neighbours.
  const tHatCenter = normalize(sub(pts[split - 1], pts[split + 1]))
  fitCubicRec(pts, first, split, tHat1, tHatCenter, error, out, depth + 1)
  fitCubicRec(pts, split, last, scale(tHatCenter, -1), tHat2, error, out, depth + 1)
}

/**
 * Fit a polyline with cubic Béziers so that no sample is farther than
 * `tolerance` document pixels from the result (Schneider, Graphics Gems).
 */
export function fitCurve(points: readonly Vec[], tolerance: number): Cubic[] {
  // Drop consecutive duplicates: they break the tangent estimation.
  const pts: Vec[] = []
  for (const p of points) {
    const prev = pts[pts.length - 1]
    if (!prev || dist2(prev, p) > 1e-12) pts.push({ x: p.x, y: p.y })
  }
  if (pts.length < 2) return []
  const tol = Math.max(0.05, tolerance)
  const tHat1 = normalize(sub(pts[1], pts[0]))
  const tHat2 = normalize(sub(pts[pts.length - 2], pts[pts.length - 1]))
  const out: Cubic[] = []
  fitCubicRec(pts, 0, pts.length - 1, tHat1, tHat2, tol, out, 0)
  return out
}

/** Turn a chain of cubics (each starting where the previous ended) into a path. */
export function pathFromCubics(cubics: readonly Cubic[], closed = false): Path {
  const path = makePath([], false)
  if (cubics.length === 0) return path
  for (let i = 0; i < cubics.length; i++) {
    const c = cubics[i]
    if (i === 0) {
      path.anchors.push({ x: c[0].x, y: c[0].y, ix: c[0].x, iy: c[0].y, ox: c[1].x, oy: c[1].y, kind: 'smooth' })
    } else {
      const prev = path.anchors[path.anchors.length - 1]
      prev.ox = c[1].x
      prev.oy = c[1].y
      // Collinear enough on both sides → the join really is smooth.
      const inV = normalize(sub({ x: prev.ix, y: prev.iy }, prev))
      const outV = normalize(sub({ x: prev.ox, y: prev.oy }, prev))
      prev.kind = dot(inV, outV) < -0.9 ? 'smooth' : 'corner'
    }
    path.anchors.push({ x: c[3].x, y: c[3].y, ix: c[2].x, iy: c[2].y, ox: c[3].x, oy: c[3].y, kind: 'smooth' })
  }
  if (closed && path.anchors.length > 2) {
    // Merge the last anchor into the first one and wrap the tangents around.
    const last = path.anchors.pop()
    if (last) {
      path.anchors[0].ix = last.ix
      path.anchors[0].iy = last.iy
      path.anchors[0].kind = 'smooth'
    }
    path.closed = true
  }
  return path
}

// ═══════════════════════════════════════════════════════════════════════════
//  Rasterisation - "path → selection"
// ═══════════════════════════════════════════════════════════════════════════

export interface RasterEdge {
  ymin: number
  ymax: number
  xAtYmin: number
  dxdy: number
  dir: number
}

export function collectEdges(p: Path, edges: RasterEdge[]): void {
  const poly = flattenPath(p)
  if (poly.length < 3) return
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i]
    const b = poly[(i + 1) % poly.length]
    if (a.y === b.y) continue
    const up = a.y < b.y
    const top = up ? a : b
    const bottom = up ? b : a
    edges.push({
      ymin: top.y,
      ymax: bottom.y,
      xAtYmin: top.x,
      dxdy: (bottom.x - top.x) / (bottom.y - top.y),
      dir: up ? 1 : -1,
    })
  }
}

/** Accumulate the horizontal coverage of `[xa, xb)` into one scan-line row. */
export function addSpan(acc: Float32Array, xa: number, xb: number, weight: number, w: number): void {
  const a = Math.max(0, xa)
  const b = Math.min(w, xb)
  if (b <= a) return
  const i0 = Math.floor(a)
  const i1 = Math.min(w, Math.ceil(b))
  if (i1 - i0 <= 1) {
    acc[i0] += (b - a) * weight
    return
  }
  acc[i0] += (i0 + 1 - a) * weight
  for (let i = i0 + 1; i < i1 - 1; i++) acc[i] += weight
  acc[i1 - 1] += (b - (i1 - 1)) * weight
}

export interface RasterOptions {
  /** Anti-alias the edges (default true). */
  antialias?: boolean
  /** Vertical sub-samples per pixel row, 1..16 (default 4 with AA). */
  samples?: number
}

/**
 * Rasterise paths into an 8-bit coverage mask, one byte per document pixel -
 * the exact shape `ctx.setSelection` / `ctx.combineSelection` expect. Filling
 * follows the NON-ZERO winding rule; open paths are filled as if closed, the
 * way SVG and PostScript do.
 *
 * Horizontal coverage is computed analytically (exact fractional spans) and
 * combined over `samples` sub-scanlines, so an axis-aligned rectangle comes out
 * with its exact area and oblique edges get real intermediate coverage.
 */
export function rasterizePathsToMask(
  paths: readonly Path[],
  w: number,
  h: number,
  opts: RasterOptions = {},
): Uint8Array {
  const width = Math.max(0, Math.floor(w))
  const height = Math.max(0, Math.floor(h))
  const out = new Uint8Array(width * height)
  if (width === 0 || height === 0) return out

  const aa = opts.antialias !== false
  const samples = Math.max(1, Math.min(16, Math.floor(opts.samples ?? (aa ? 4 : 1))))

  const edges: RasterEdge[] = []
  for (const p of paths) collectEdges(p, edges)
  if (edges.length === 0) return out

  let minY = Infinity
  let maxY = -Infinity
  for (const e of edges) {
    if (e.ymin < minY) minY = e.ymin
    if (e.ymax > maxY) maxY = e.ymax
  }
  const y0 = Math.max(0, Math.floor(minY))
  const y1 = Math.min(height, Math.ceil(maxY))
  if (y1 <= y0) return out

  edges.sort((a, b) => a.ymin - b.ymin)

  const acc = new Float32Array(width)
  const weight = 1 / samples
  const crossings: { x: number; dir: number }[] = []
  let active: RasterEdge[] = []
  let next = 0

  for (let y = y0; y < y1; y++) {
    acc.fill(0)
    for (let s = 0; s < samples; s++) {
      const sy = aa ? y + (s + 0.5) / samples : y + 0.5

      while (next < edges.length && edges[next].ymin <= sy) active.push(edges[next++])
      if (active.length === 0) continue
      if (active.some(e => e.ymax <= sy)) active = active.filter(e => e.ymax > sy)

      crossings.length = 0
      for (const e of active) {
        if (sy < e.ymin || sy >= e.ymax) continue
        crossings.push({ x: e.xAtYmin + (sy - e.ymin) * e.dxdy, dir: e.dir })
      }
      if (crossings.length < 2) continue
      crossings.sort((a, b) => a.x - b.x)

      let winding = 0
      let spanStart = 0
      for (const c of crossings) {
        const was = winding
        winding += c.dir
        if (was === 0 && winding !== 0) spanStart = c.x
        else if (was !== 0 && winding === 0) {
          // Aliased mode keeps whole pixels: a pixel is in when its centre is.
          if (aa) addSpan(acc, spanStart, c.x, weight, width)
          else addSpan(acc, Math.ceil(spanStart - 0.5), Math.ceil(c.x - 0.5), weight, width)
        }
      }
    }
    const row = y * width
    for (let x = 0; x < width; x++) {
      const v = acc[x]
      if (v <= 0) continue
      out[row + x] = v >= 1 ? 255 : Math.round(v * 255)
    }
  }
  return out
}
