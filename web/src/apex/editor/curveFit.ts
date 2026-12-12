import { type VectorElement, type PathPoint, type PathElement } from '../../api'
import { cubicAt, toPathElement } from './pathEdit'

// ── Pathfinder & path geometry (boolean ops, simplify, smooth, outline, offset) ──
// Vectors are flattened to polygons (rings of [x,y]), processed with the robust
// `polygon-clipping` library, then rebuilt as a PathElement. Bézier curvature is
// approximated by line sampling - the result is an editable polygonal path.
export type PCRing = [number, number][]
export type PCPoly = PCRing[]
export type PCMulti = PCPoly[]

// Apply an element's own rotation (around its bbox centre) to a world point -
// matches the transform used by the renderer/fill, so geometry is baked true.
export function bakeRotation(el: VectorElement, x: number, y: number): [number, number] {
  if (!el.rotation) return [x, y]
  const cx = el.x + el.w / 2, cy = el.y + el.h / 2
  const a = (el.rotation * Math.PI) / 180, c = Math.cos(a), s = Math.sin(a)
  const dx = x - cx, dy = y - cy
  return [cx + c * dx - s * dy, cy + s * dx + c * dy]
}

// Sample the cubic from anchor `a` to anchor `b` (excludes a, includes b).
export function sampleCubic(a: PathPoint, b: PathPoint, steps: number): [number, number][] {
  const out: [number, number][] = []
  // Straight segment when neither side carries a handle - keep it crisp (1 step).
  const curved = a.hOut || b.hIn
  const n = curved ? Math.max(2, steps) : 1
  for (let s = 1; s <= n; s++) {
    const p = cubicAt(a, b, s / n)
    out.push([p.x, p.y])
  }
  return out
}

// Key a flattened vertex for the boolean-op vertex-tag map (see elementToRings).
// polygon-clipping passes non-intersection input vertices through with their exact
// float coordinates, so a fixed-precision string key matches them reliably.
export function ringTagKey(x: number, y: number): string { return x.toFixed(6) + ',' + y.toFixed(6) }
// Per-vertex tag recorded while flattening for the boolean pipeline: role of the
// vertex (0 curve-interior sample, 1 smooth anchor, 2 corner anchor) plus, for
// anchors, the EXACT unit tangents (incoming travel direction `i`, outgoing `o`)
// derived from the Bézier handles - letting the refit reproduce the original
// cubics with zero error instead of estimating tangents from the polygon.
export type VertexTag = { f: 0 | 1 | 2; ix?: number; iy?: number; ox?: number; oy?: number }
// Analytic tangents at anchor `sub[i]`: incoming/outgoing directions of travel and
// whether they diverge (a genuine CORNER) - tightly-curved-but-smooth anchors
// (star tips, blob lobes) are NOT corners.
export function anchorTangents(sub: PathPoint[], i: number): { corner: boolean; din: [number, number] | null; dout: [number, number] | null } {
  const n = sub.length
  const p = sub[i], prev = sub[(i - 1 + n) % n], next = sub[(i + 1) % n]
  const din: [number, number] = p.hIn ? [-p.hIn[0], -p.hIn[1]]
    : prev.hOut ? [p.x - prev.x - prev.hOut[0], p.y - prev.y - prev.hOut[1]]
    : [p.x - prev.x, p.y - prev.y]
  const dout: [number, number] = p.hOut ? [p.hOut[0], p.hOut[1]]
    : next.hIn ? [next.x + next.hIn[0] - p.x, next.y + next.hIn[1] - p.y]
    : [next.x - p.x, next.y - p.y]
  const li = Math.hypot(din[0], din[1]), lo = Math.hypot(dout[0], dout[1])
  const dinN = li > 1e-9 ? [din[0] / li, din[1] / li] as [number, number] : null
  const doutN = lo > 1e-9 ? [dout[0] / lo, dout[1] / lo] as [number, number] : null
  const corner = !dinN || !doutN || (dinN[0] * doutN[0] + dinN[1] * doutN[1]) < Math.cos((28 * Math.PI) / 180)
  return { corner, din: dinN, dout: doutN }
}

// Flatten an element into one or more closed polygon rings (true world coords).
// When `tags` is given, every emitted vertex is recorded: key → 0 (curve-interior
// sample), 1 (smooth anchor) or 2 (corner anchor). The boolean pipeline uses this
// to rebuild results with the ORIGINAL node structure: intersection points
// (unmatched vertices) and corner anchors are sharp breaks, smooth anchors are
// smooth fit boundaries - so untouched outline portions keep exactly their source
// anchors (minimal, mirror-symmetric node count), no angle guessing involved.
export function elementToRings(el: VectorElement, steps = 20, tags?: Map<string, VertexTag>): PCRing[] {
  if (el.type === 'text' || el.type === 'group' || el.type === 'symmetry' || el.type === 'image') return []
  const pe = el.type === 'path' ? (el as PathElement) : toPathElement(el)
  const pts = pe.points
  if (pts.length < 2) return []
  // Split on `move` markers into independent subpaths (compound path).
  const subs: PathPoint[][] = []
  let cur: PathPoint[] = []
  pts.forEach((p, i) => { if (p.move && i > 0) { subs.push(cur); cur = [] } cur.push(p) })
  if (cur.length) subs.push(cur)
  const rings: PCRing[] = []
  for (const sub of subs) {
    if (sub.length < 2) continue
    // Tangent vectors must follow the element's rotation like the positions do.
    const rot = el.rotation ? (el.rotation * Math.PI) / 180 : 0
    const rc = Math.cos(rot), rs = Math.sin(rot)
    const tagAnchor = (w: [number, number], idx: number) => {
      if (!tags) return
      const { corner, din, dout } = anchorTangents(sub, idx)
      const tg: VertexTag = { f: corner ? 2 : 1 }
      if (din)  { tg.ix = rc * din[0]  - rs * din[1];  tg.iy = rs * din[0]  + rc * din[1] }
      if (dout) { tg.ox = rc * dout[0] - rs * dout[1]; tg.oy = rs * dout[0] + rc * dout[1] }
      tags.set(ringTagKey(w[0], w[1]), tg)
    }
    const first = bakeRotation(el, sub[0].x, sub[0].y)
    const ring: PCRing = [first]
    tagAnchor(first, 0)
    for (let i = 0; i < sub.length; i++) {
      const a = sub[i], b = sub[(i + 1) % sub.length]   // closing segment wraps to start
      const samples = sampleCubic(a, b, steps)
      for (let s = 0; s < samples.length; s++) {
        const w = bakeRotation(el, samples[s][0], samples[s][1])
        ring.push(w)
        // Last sample of the segment IS the anchor `b`; the rest are curve interior.
        if (s === samples.length - 1) tagAnchor(w, (i + 1) % sub.length)
        else if (tags) tags.set(ringTagKey(w[0], w[1]), { f: 0 })
      }
    }
    rings.push(ring)
  }
  return rings
}

// MultiPolygon → flat PathPoints (corner nodes), one subpath per ring.
export function multiToPathPoints(multi: PCMulti): PathPoint[] {
  const out: PathPoint[] = []
  for (const poly of multi) {
    for (const ring of poly) {
      if (ring.length < 4) continue
      // Drop the duplicated closing vertex (polygon-clipping returns closed rings).
      const last = ring.length - 1
      const closed = ring[0][0] === ring[last][0] && ring[0][1] === ring[last][1]
      const r = closed ? ring.slice(0, -1) : ring
      const startIdx = out.length
      r.forEach((pt, i) => out.push({ x: pt[0], y: pt[1], move: i === 0 && startIdx > 0 ? true : undefined }))
    }
  }
  return out
}

// ── Least-squares cubic Bézier fitting (Schneider) ──────────────────────────────
// Used to rebuild faithful Béziers from the dense polygon that boolean ops produce,
// so unions/intersections of curved shapes keep their curves instead of faceting.
export type FPt = { x: number; y: number }
export const fSub = (a: FPt, b: FPt): FPt => ({ x: a.x - b.x, y: a.y - b.y })
export const fAdd = (a: FPt, b: FPt): FPt => ({ x: a.x + b.x, y: a.y + b.y })
export const fMul = (a: FPt, s: number): FPt => ({ x: a.x * s, y: a.y * s })
export const fDot = (a: FPt, b: FPt): number => a.x * b.x + a.y * b.y
export const fLen = (a: FPt): number => Math.hypot(a.x, a.y)
export const fNorm = (a: FPt): FPt => { const l = fLen(a) || 1; return { x: a.x / l, y: a.y / l } }
export const fDist = (a: FPt, b: FPt): number => Math.hypot(a.x - b.x, a.y - b.y)
export const bB0 = (u: number) => (1 - u) ** 3, bB1 = (u: number) => 3 * (1 - u) ** 2 * u
export const bB2 = (u: number) => 3 * (1 - u) * u * u, bB3 = (u: number) => u ** 3
export function bezAt(c: FPt[], u: number): FPt {
  return { x: bB0(u) * c[0].x + bB1(u) * c[1].x + bB2(u) * c[2].x + bB3(u) * c[3].x,
           y: bB0(u) * c[0].y + bB1(u) * c[1].y + bB2(u) * c[2].y + bB3(u) * c[3].y }
}
// Chord-length parameters normalised to [0,1].
export function chordU(pts: FPt[]): number[] {
  const u = [0]
  for (let i = 1; i < pts.length; i++) u.push(u[i - 1] + fDist(pts[i], pts[i - 1]))
  const tot = u[u.length - 1] || 1
  return u.map(v => v / tot)
}
// Fit one cubic to pts given unit end tangents (t1 outward at start, t2 outward at
// end, i.e. pointing back into the curve) via the least-squares normal equations.
export function fitOneCubic(pts: FPt[], u: number[], t1: FPt, t2: FPt): FPt[] {
  const n = pts.length, p0 = pts[0], p3 = pts[n - 1]
  let c00 = 0, c01 = 0, c11 = 0, x0 = 0, x1 = 0
  for (let i = 0; i < n; i++) {
    const a1 = fMul(t1, bB1(u[i])), a2 = fMul(t2, bB2(u[i]))
    c00 += fDot(a1, a1); c01 += fDot(a1, a2); c11 += fDot(a2, a2)
    const part = fAdd(fMul(p0, bB0(u[i]) + bB1(u[i])), fMul(p3, bB2(u[i]) + bB3(u[i])))
    const tmp = fSub(pts[i], part)
    x0 += fDot(a1, tmp); x1 += fDot(a2, tmp)
  }
  const det = c00 * c11 - c01 * c01
  let a1len = det !== 0 ? (c11 * x0 - c01 * x1) / det : 0
  let a2len = det !== 0 ? (c00 * x1 - c01 * x0) / det : 0
  const seg = fDist(p0, p3)
  // Degenerate systems (thin/looping runs, bad tangents) can solve to negative or
  // ENORMOUS handle lengths - the classic "spikes shooting across the canvas".
  // Clamp to the Wu/Schneider fallback; the error check then splits the run.
  const maxA = seg * 1.5
  if (!isFinite(a1len) || !isFinite(a2len) ||
      a1len < 1e-6 * seg || a2len < 1e-6 * seg || a1len > maxA || a2len > maxA) { a1len = a2len = seg / 3 }
  return [p0, fAdd(p0, fMul(t1, a1len)), fAdd(p3, fMul(t2, a2len)), p3]
}
// First/second derivative of a cubic at u (for Newton reparameterization).
export function bezD1(c: FPt[], u: number): FPt {
  const t = 1 - u
  const d0 = fMul(fSub(c[1], c[0]), 3), d1 = fMul(fSub(c[2], c[1]), 3), d2 = fMul(fSub(c[3], c[2]), 3)
  return { x: t * t * d0.x + 2 * t * u * d1.x + u * u * d2.x, y: t * t * d0.y + 2 * t * u * d1.y + u * u * d2.y }
}
export function bezD2(c: FPt[], u: number): FPt {
  const e0 = fMul({ x: c[2].x - 2 * c[1].x + c[0].x, y: c[2].y - 2 * c[1].y + c[0].y }, 6)
  const e1 = fMul({ x: c[3].x - 2 * c[2].x + c[1].x, y: c[3].y - 2 * c[2].y + c[1].y }, 6)
  return { x: (1 - u) * e0.x + u * e1.x, y: (1 - u) * e0.y + u * e1.y }
}
// One Newton-Raphson step moving each parameter toward the point's true closest u.
export function reparamRun(pts: FPt[], u: number[], c: FPt[]): number[] {
  return u.map((ui, i) => {
    const q = bezAt(c, ui), q1 = bezD1(c, ui), q2 = bezD2(c, ui)
    const d = fSub(q, pts[i])
    const den = q1.x * q1.x + q1.y * q1.y + d.x * q2.x + d.y * q2.y
    if (Math.abs(den) < 1e-12) return ui
    const nu = ui - (d.x * q1.x + d.y * q1.y) / den
    return nu < 0 ? 0 : nu > 1 ? 1 : nu
  })
}
export function maxErrorOf(pts: FPt[], c: FPt[], u: number[]): [number, number] {
  let maxErr = 0, split = Math.floor(pts.length / 2)
  for (let i = 1; i < pts.length - 1; i++) { const d = fDist(bezAt(c, u[i]), pts[i]); if (d > maxErr) { maxErr = d; split = i } }
  return [maxErr, split]
}
// Recursively fit an OPEN run of points, splitting at the worst error. Cubics are
// pushed (in order) to `out`. Reparameterization (Newton) tightens the parameter
// values so a single cubic covers a much larger arc → far fewer, cleaner nodes.
export function fitRun(pts: FPt[], t1: FPt, t2: FPt, tol: number, out: FPt[][], depth = 0): void {
  const n = pts.length
  if (n === 2) {
    const d = fDist(pts[0], pts[1]) / 3
    out.push([pts[0], fAdd(pts[0], fMul(t1, d)), fAdd(pts[1], fMul(t2, d)), pts[1]])
    return
  }
  let u = chordU(pts)
  let c = fitOneCubic(pts, u, t1, t2)
  let [maxErr, split] = maxErrorOf(pts, c, u)
  if (maxErr <= tol) { out.push(c); return }
  // Close enough → try to converge by reparameterizing instead of splitting.
  if (maxErr <= tol * 4 && depth <= 24) {
    for (let it = 0; it < 4; it++) {
      u = reparamRun(pts, u, c)
      c = fitOneCubic(pts, u, t1, t2)
      ;[maxErr, split] = maxErrorOf(pts, c, u)
      if (maxErr <= tol) { out.push(c); return }
    }
  }
  if (depth > 24) { out.push(c); return }
  const v1 = fSub(pts[split - 1], pts[split]), v2 = fSub(pts[split], pts[split + 1])
  const tc = fNorm({ x: (v1.x + v2.x) / 2, y: (v1.y + v2.y) / 2 })
  fitRun(pts.slice(0, split + 1), t1, tc, tol, out, depth + 1)
  fitRun(pts.slice(split), fMul(tc, -1), t2, tol, out, depth + 1)
}
// Convert an ordered, closed list of cubics (each P3 == next P0, last P3 == first
// P0) into closed PathPoints: each anchor carries hOut from its cubic and hIn from
// the previous cubic - colinear where the fit is smooth, a cusp at real corners.
export function cubicsToPathPoints(cubics: FPt[][], startMove: boolean): PathPoint[] {
  const out: PathPoint[] = []
  const m = cubics.length
  for (let k = 0; k < m; k++) {
    const cur = cubics[k], prev = cubics[(k - 1 + m) % m]
    const a = cur[0]
    const hOut = fSub(cur[1], a), hIn = fSub(prev[2], prev[3])
    const p: PathPoint = { x: a.x, y: a.y, move: k === 0 && startMove ? true : undefined }
    if (fLen(hOut) > 1e-4) p.hOut = [hOut.x, hOut.y]
    if (fLen(hIn) > 1e-4) p.hIn = [hIn.x, hIn.y]
    out.push(p)
  }
  return out
}

// After a boolean op the result is a dense corner polygon (curves were flattened
// to run the clipper). Recover the Béziers: detect true corners, then LEAST-SQUARES
// fit cubics to each smooth run so curved shapes keep their curves (not facets),
// while genuine corners stay sharp.
export function refitCurves(points: PathPoint[], tags?: Map<string, VertexTag>, cornerDeg = 42, tolOverride?: number): PathPoint[] {
  let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity
  for (const p of points) { if (p.x < minX) minX = p.x; if (p.x > maxX) maxX = p.x; if (p.y < minY) minY = p.y; if (p.y > maxY) maxY = p.y }
  const diag = Math.hypot(maxX - minX, maxY - minY) || 1
  const tol = tolOverride ?? Math.max(0.45, diag * 0.002) // Bézier fit fidelity
  const win = Math.max(2, diag * 0.02)                    // arc-length window for tangents
  const cornerCos = Math.cos((cornerDeg * Math.PI) / 180)
  // Endpoint tangents estimated over an arc-length window (not the 2 nearest points,
  // which cluster/facet when the sampling is fine near a corner).
  const runStartDir = (run: FPt[]) => { let j = 0, acc = 0; while (j + 1 < run.length) { acc += fDist(run[j], run[j + 1]); j++; if (acc >= win) break } return fNorm(fSub(run[j], run[0])) }
  const runEndDir = (run: FPt[]) => { let j = run.length - 1, acc = 0; while (j - 1 >= 0) { acc += fDist(run[j], run[j - 1]); j--; if (acc >= win) break } return fNorm(fSub(run[j], run[run.length - 1])) }
  const subs: PathPoint[][] = []
  let cur: PathPoint[] = []
  points.forEach((p, i) => { if (p.move && i > 0) { subs.push(cur); cur = [] } cur.push(p) })
  if (cur.length) subs.push(cur)
  const out: PathPoint[] = []
  for (const sub of subs) {
    // Dedup near-coincident vertices (the clipper emits some) and drop the closing dup.
    const raw: FPt[] = sub.map(p => ({ x: p.x, y: p.y }))
    const R: FPt[] = []
    for (const p of raw) { const q = R[R.length - 1]; if (!q || fDist(p, q) > 1e-3) R.push(p) }
    if (R.length > 2 && fDist(R[0], R[R.length - 1]) < 1e-3) R.pop()
    const n = R.length
    const startMove = out.length > 0
    if (n < 3) { R.forEach((p, i) => out.push({ x: p.x, y: p.y, move: i === 0 && startMove ? true : undefined })); continue }
    // ── EXACT node recovery (boolean ops) ──────────────────────────────────────
    // Vertices matched in `tags` come straight from an input outline: 2 = corner
    // anchor (sharp break), 1 = smooth anchor (smooth fit boundary), 0 = curve-
    // interior sample. UNMATCHED vertices are intersection points computed by the
    // clipper - the exact spots where the result jumps from one shape's boundary
    // to the other's, i.e. true corners. Fitting each run BETWEEN original anchors
    // reproduces the source node structure on untouched outline portions - the
    // minimal node count, mirror-symmetric, no arbitrary recursive-split nodes.
    type Break = { i: number; sharp: boolean; tin?: FPt; tout?: FPt }
    let breaks: Break[] = []
    let exact = false
    if (tags) {
      let matched = 0
      const flags = R.map(p => { const v = tags.get(ringTagKey(p.x, p.y)); if (v !== undefined) matched++; return v })
      if (matched / n >= 0.5) {   // clipper kept input coords → trust the tags
        exact = true
        for (let i = 0; i < n; i++) {
          const f = flags[i]
          if (f === undefined) { breaks.push({ i, sharp: true }); continue }  // intersection point
          if (f.f === 0) continue                                             // curve-interior sample
          // Original anchor (sharp or smooth) with its EXACT tangents - the fit
          // reproduces the source cubics with ~zero error, so untouched outline
          // portions keep exactly their original node structure.
          breaks.push({
            i, sharp: f.f === 2,
            tin:  f.ix !== undefined ? { x: f.ix, y: f.iy! } : undefined,
            tout: f.ox !== undefined ? { x: f.ox, y: f.oy! } : undefined,
          })
        }
      }
    }
    if (!exact) {
      // Heuristic fallback (offset/outline results, or if the clipper perturbed
      // coordinates): arc-length-window turn detection, density-independent.
      const turn: number[] = new Array(n)
      for (let i = 0; i < n; i++) {
        let j = i, acc = 0
        for (;;) { const p = (j - 1 + n) % n; acc += fDist(R[j], R[p]); j = p; if (acc >= win || j === i) break }
        const back = fNorm(fSub(R[i], R[j]))
        let k = i, acc2 = 0
        for (;;) { const p = (k + 1) % n; acc2 += fDist(R[k], R[p]); k = p; if (acc2 >= win || k === i) break }
        const fwd = fNorm(fSub(R[k], R[i]))
        turn[i] = fDot(back, fwd)
      }
      // Keep each corner once: sharpest vertex of every flagged cluster, ≥ win apart.
      const arcGap = (a: number, b: number) => { let j = a, acc = 0; while (j !== b) { const p = (j + 1) % n; acc += fDist(R[j], R[p]); j = p } return acc }
      const flagged = turn.map((tn, i) => ({ i, tn })).filter(o => o.tn < cornerCos).sort((p, q) => p.tn - q.tn)
      const corners: number[] = []
      for (const { i } of flagged) if (corners.every(c => Math.min(arcGap(c, i), arcGap(i, c)) > win)) corners.push(i)
      breaks = corners.sort((a, b) => a - b).map(i => ({ i, sharp: true }))
    }
    // Windowed direction of travel THROUGH vertex i (spans both sides) - shared by
    // the two runs meeting at a smooth anchor, guaranteeing G1 continuity there.
    const jointDir = (i: number): FPt => {
      let j = i, acc = 0
      for (;;) { const p = (j - 1 + n) % n; acc += fDist(R[j], R[p]); j = p; if (acc >= win || j === i) break }
      let k = i, acc2 = 0
      for (;;) { const p = (k + 1) % n; acc2 += fDist(R[k], R[p]); k = p; if (acc2 >= win || k === i) break }
      return fNorm(fSub(R[k], R[j]))
    }
    const cubics: FPt[][] = []
    if (!breaks.length) {
      // Fully smooth closed ring → fit as one loop with a continuous seam tangent.
      const seq = R.concat([R[0]])
      const seam = jointDir(0)
      fitRun(seq, seam, fMul(seam, -1), tol, cubics)
    } else {
      // Fit each run between consecutive breaks. Sharp breaks (intersections /
      // corner anchors) estimate tangents per side; smooth breaks share jointDir.
      for (let ci = 0; ci < breaks.length; ci++) {
        const A = breaks[ci], B = breaks[(ci + 1) % breaks.length]
        const run: FPt[] = [R[A.i]]
        let i = A.i
        do { i = (i + 1) % n; run.push(R[i]) } while (i !== B.i)
        if (run.length < 2) continue
        // Prefer the anchors' EXACT tangents; fall back to windowed estimates
        // (intersection points, or estimates lost to clipper vertex reuse).
        const t1 = A.tout ?? (A.sharp ? runStartDir(run) : jointDir(A.i))
        const t2 = B.tin ? fMul(B.tin, -1) : (B.sharp ? runEndDir(run) : fMul(jointDir(B.i), -1))
        fitRun(run, t1, t2, tol, cubics)
      }
    }
    if (!cubics.length) { R.forEach((p, i) => out.push({ x: p.x, y: p.y, move: i === 0 && startMove ? true : undefined })); continue }
    out.push(...cubicsToPathPoints(cubics, startMove))
  }
  return out
}