import { type VectorElement, type PathElement, type PathPoint } from '../../api'
import polygonClipping from 'polygon-clipping'
import { PCMulti, PCPoly, PCRing, VertexTag, elementToRings, multiToPathPoints, refitCurves } from './curveFit'
import { pathBounds } from './geometry'
import { newId } from './common'

// Build a PathElement from rings, inheriting style/name from `base`.
export function pathFromMulti(multi: PCMulti, base: VectorElement, name: string, tags?: Map<string, VertexTag>): PathElement | null {
  const points = refitCurves(multiToPathPoints(multi), tags)
  if (points.length < 2) return null
  const bb = pathBounds(points, true)
  const stroke = base.stroke ? structuredClone(base.stroke) : null
  return {
    id: newId(), type: 'path', name,
    x: bb.x, y: bb.y, w: bb.w || 1, h: bb.h || 1,
    rotation: 0, visible: true, locked: false, opacity: base.opacity,
    zIndex: base.zIndex,
    fill: structuredClone(base.fill), stroke,
    points, closed: true,
  }
}

export type BoolOp = 'union' | 'subtract' | 'intersect' | 'exclude'

// Combine elements (ordered bottom→top) with a boolean operation. When `tags` is
// given it accumulates the vertex-tag map of ALL inputs (for exact corner recovery).
export function booleanCombine(els: VectorElement[], op: BoolOp, tags?: Map<string, VertexTag>): PCMulti | null {
  const geoms = els.map(e => elementToRings(e, 48, tags)).filter(r => r.length > 0) as PCPoly[]
  if (geoms.length < 2) return null
  try {
    if (op === 'union')     return polygonClipping.union(geoms[0], ...geoms.slice(1))
    if (op === 'intersect') return polygonClipping.intersection(geoms[0], ...geoms.slice(1))
    if (op === 'subtract')  return polygonClipping.difference(geoms[0], ...geoms.slice(1))
    return polygonClipping.xor(geoms[0], ...geoms.slice(1))
  } catch { return null }
}

// Illustrator "Pathfinder" effects that yield SEVERAL faces (grouped), unlike the
// four shape-mode booleans above. `chosen` is ordered bottom→top.
//  • divide    - every atomic region of the arrangement (2^N subset algebra)
//  • trim      - each shape minus the shapes ABOVE it (colours kept, no merge)
//  • merge     - trim, then union faces that share the same fill colour
//  • crop      - everything clipped to the TOP shape, top removed
//  • minusback - front shape minus every shape behind it
export type PathfinderOp = 'divide' | 'trim' | 'merge' | 'crop' | 'minusback'
export function pathfinderMulti(chosen: VectorElement[], op: PathfinderOp): { multi: PCMulti; base: VectorElement }[] {
  const N = chosen.length
  if (N < 2) return []
  const geoms: PCMulti[] = chosen.map(e => [elementToRings(e, 48) as PCPoly])
  const U = (a: PCMulti, b: PCMulti): PCMulti => { try { return polygonClipping.union(a, b) } catch { return a } }
  const I = (a: PCMulti, b: PCMulti): PCMulti => { try { return polygonClipping.intersection(a, b) } catch { return [] } }
  const D = (a: PCMulti, b: PCMulti): PCMulti => { try { return polygonClipping.difference(a, b) } catch { return a } }
  const faces: { multi: PCMulti; base: VectorElement }[] = []
  const add = (m: PCMulti, base: VectorElement) => { if (m && m.length) faces.push({ multi: m, base }) }

  if (op === 'minusback') {
    let below: PCMulti = geoms[0]
    for (let i = 1; i < N - 1; i++) below = U(below, geoms[i])
    add(N >= 2 ? D(geoms[N - 1], below) : geoms[N - 1], chosen[N - 1])
  } else if (op === 'divide') {
    if (N > 7) return []   // 2^N subsets - capped so the arrangement stays fast
    for (let mask = 1; mask < (1 << N); mask++) {
      const inT: number[] = [], outT: number[] = []
      for (let i = 0; i < N; i++) (mask & (1 << i) ? inT : outT).push(i)
      let region: PCMulti = geoms[inT[0]]
      for (let k = 1; k < inT.length && region.length; k++) region = I(region, geoms[inT[k]])
      for (let k = 0; k < outT.length && region.length; k++) region = D(region, geoms[outT[k]])
      add(region, chosen[inT[inT.length - 1]])   // topmost input covering this region
    }
  } else {
    const clipToTop = op === 'crop'
    const top = geoms[N - 1]
    const start = clipToTop ? N - 2 : N - 1
    let above: PCMulti | null = null
    for (let i = start; i >= 0; i--) {
      let piece: PCMulti = geoms[i]
      if (clipToTop) piece = I(piece, top)
      if (above) piece = D(piece, above)
      add(piece, chosen[i])
      const contrib = clipToTop ? I(geoms[i], top) : geoms[i]
      above = above ? U(above, contrib) : contrib
    }
  }
  if (op === 'merge') {
    const groups = new Map<string, { multi: PCMulti; base: VectorElement }>()
    for (const f of faces) {
      const key = f.base.fill.type === 'solid' ? f.base.fill.color : JSON.stringify(f.base.fill)
      const g = groups.get(key)
      if (g) g.multi = U(g.multi, f.multi); else groups.set(key, { multi: f.multi, base: f.base })
    }
    return [...groups.values()]
  }
  return faces
}

// Illustrator distort effects, applied to an element's flattened outline (works for
// any type). Twist/pucker move points relative to the centroid; roughen/zigzag
// resample the outline then displace (jitter / alternating normal offset).
export type DistortFx = 'twist' | 'pucker' | 'roughen' | 'zigzag'
export function distortElement(el: VectorElement, fx: DistortFx, amount: number, detail: number): PathElement | null {
  const rings = elementToRings(el, 40) as PCPoly
  if (!rings.length) return null
  const flat = rings.flat()
  const cx = flat.reduce((s, p) => s + p[0], 0) / flat.length
  const cy = flat.reduce((s, p) => s + p[1], 0) / flat.length
  const xs = flat.map(p => p[0]), ys = flat.map(p => p[1])
  const diag = Math.hypot(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)) || 1
  const out: PathPoint[] = []
  rings.forEach((ring, ri) => {
    let pts = ring.map(([x, y]) => ({ x, y }))
    if (pts.length > 1 && pts[0].x === pts[pts.length - 1].x && pts[0].y === pts[pts.length - 1].y) pts.pop()
    if (pts.length < 3) return
    if (fx === 'twist') {
      const maxD = Math.max(...pts.map(p => Math.hypot(p.x - cx, p.y - cy))) || 1
      pts = pts.map(p => { const dx = p.x - cx, dy = p.y - cy, d = Math.hypot(dx, dy); const a = (amount * Math.PI / 180) * (d / maxD), c = Math.cos(a), s = Math.sin(a); return { x: cx + c * dx - s * dy, y: cy + s * dx + c * dy } })
    } else if (fx === 'pucker') {
      const f = amount / 100
      pts = pts.map(p => ({ x: p.x + (p.x - cx) * f, y: p.y + (p.y - cy) * f }))
    } else {
      const per = Math.max(1, Math.round(detail))
      const dense: { x: number; y: number }[] = []
      for (let i = 0; i < pts.length; i++) { const a = pts[i], bp = pts[(i + 1) % pts.length]; for (let k = 0; k < per; k++) { const tt = k / per; dense.push({ x: a.x + (bp.x - a.x) * tt, y: a.y + (bp.y - a.y) * tt }) } }
      const n = dense.length
      const size = (amount / 100) * diag * (fx === 'zigzag' ? 0.06 : 0.1)
      pts = dense.map((p, i) => {
        if (fx === 'roughen') return { x: p.x + (Math.random() * 2 - 1) * size, y: p.y + (Math.random() * 2 - 1) * size }
        const pv = dense[(i - 1 + n) % n], nx = dense[(i + 1) % n]
        let tx = nx.x - pv.x, ty = nx.y - pv.y; const tl = Math.hypot(tx, ty) || 1; tx /= tl; ty /= tl
        let rx = -ty, ry = tx
        if ((p.x - cx) * rx + (p.y - cy) * ry < 0) { rx = -rx; ry = -ry }
        const s = (i % 2 === 0 ? 1 : -1) * size
        return { x: p.x + rx * s, y: p.y + ry * s }
      })
    }
    pts.forEach((p, i) => out.push({ x: p.x, y: p.y, move: ri > 0 && i === 0 ? true : undefined }))
  })
  if (out.length < 3) return null
  const bb = pathBounds(out, true)
  return {
    id: newId(), type: 'path', name: el.name,
    x: bb.x, y: bb.y, w: bb.w || 1, h: bb.h || 1,
    rotation: 0, visible: true, locked: false, opacity: el.opacity, zIndex: el.zIndex,
    fill: structuredClone(el.fill), stroke: el.stroke ? structuredClone(el.stroke) : null,
    points: out, closed: true,
  }
}

// Ramer–Douglas–Peucker: drop anchors that lie within `eps` of the chord between
// their kept neighbours. Honours subpaths (`move`) and the closed wrap.
export function rdpIndices(pts: { x: number; y: number }[], eps: number): number[] {
  if (pts.length < 3) return pts.map((_, i) => i)
  const keep = new Set<number>([0, pts.length - 1])
  const stack: [number, number][] = [[0, pts.length - 1]]
  while (stack.length) {
    const [lo, hi] = stack.pop()!
    if (hi - lo < 2) continue
    const a = pts[lo], b = pts[hi]
    const dx = b.x - a.x, dy = b.y - a.y, len = Math.hypot(dx, dy) || 1
    let far = -1, fd = eps
    for (let i = lo + 1; i < hi; i++) {
      const d = Math.abs((pts[i].x - a.x) * dy - (pts[i].y - a.y) * dx) / len
      if (d > fd) { fd = d; far = i }
    }
    if (far !== -1) { keep.add(far); stack.push([lo, far], [far, hi]) }
  }
  return [...keep].sort((p, q) => p - q)
}
export function simplifyPath(pe: PathElement, eps: number): PathElement {
  // Operate per-subpath so compound paths keep their holes.
  const pts = pe.points
  const subs: { start: number; arr: PathPoint[] }[] = []
  let cur: PathPoint[] = []; let start = 0
  pts.forEach((p, i) => { if (p.move && i > 0) { subs.push({ start, arr: cur }); cur = []; start = i } cur.push(p) })
  if (cur.length) subs.push({ start, arr: cur })
  const next: PathPoint[] = []
  for (const { arr } of subs) {
    const keep = rdpIndices(arr, eps)
    keep.forEach((idx, k) => {
      const p = arr[idx]
      // Kept anchors lose handles (simplification → corner nodes).
      next.push({ x: p.x, y: p.y, move: k === 0 && next.length > 0 ? true : undefined })
    })
  }
  const xs = next.map(p => p.x), ys = next.map(p => p.y)
  const nx = Math.min(...xs), ny = Math.min(...ys)
  return { ...pe, points: next, x: nx, y: ny, w: Math.max(...xs) - nx || 1, h: Math.max(...ys) - ny || 1 }
}

// Smooth: give every anchor symmetric handles derived from its neighbours
// (Catmull-Rom-style), turning a polygonal path into a flowing curve.
export function smoothPath(pe: PathElement, amount = 0.2): PathElement {
  const pts = pe.points
  const subs: number[][] = []
  let cur: number[] = []
  pts.forEach((p, i) => { if (p.move && i > 0) { subs.push(cur); cur = [] } cur.push(i) })
  if (cur.length) subs.push(cur)
  const next = pts.map(p => ({ ...p }))
  for (const idxs of subs) {
    const n = idxs.length
    if (n < 3) continue
    for (let k = 0; k < n; k++) {
      const p = next[idxs[k]]
      const prev = pts[idxs[(k - 1 + n) % n]], nxt = pts[idxs[(k + 1) % n]]
      const tx = (nxt.x - prev.x) * amount, ty = (nxt.y - prev.y) * amount
      p.hIn = [-tx, -ty]; p.hOut = [tx, ty]
    }
  }
  // Smoothing adds handles → the curve now bulges past the anchors.
  const bb = pathBounds(next, pe.closed)
  return { ...pe, points: next, x: bb.x, y: bb.y, w: bb.w, h: bb.h }
}

// Outline a stroke into a filled path: union of per-segment quads + round joins,
// then subtract the inner area for unfilled closed shapes. Width in world units.
export function outlineStroke(el: VectorElement, steps = 16): PCMulti | null {
  const stroke = el.stroke
  if (!stroke || stroke.width <= 0) return null
  const hw = stroke.width / 2
  const rings = elementToRings(el, steps)
  if (!rings.length) return null
  const parts: PCPoly[] = []
  // Approximate a disc by an octagon scaled to the half-width (round joins/caps).
  const disc = (cx: number, cy: number): PCRing => {
    const r: PCRing = []
    for (let i = 0; i < 8; i++) { const a = (i / 8) * Math.PI * 2; r.push([cx + Math.cos(a) * hw, cy + Math.sin(a) * hw]) }
    r.push(r[0]); return r
  }
  for (const ring of rings) {
    for (let i = 0; i < ring.length - 1; i++) {
      const [ax, ay] = ring[i], [bx, by] = ring[i + 1]
      const dx = bx - ax, dy = by - ay, len = Math.hypot(dx, dy)
      if (len < 1e-6) continue
      const nx = (-dy / len) * hw, ny = (dx / len) * hw
      const quad: PCRing = [
        [ax + nx, ay + ny], [bx + nx, by + ny],
        [bx - nx, by - ny], [ax - nx, ay - ny], [ax + nx, ay + ny],
      ]
      parts.push([quad])
      parts.push([disc(ax, ay)])
    }
    parts.push([disc(ring[ring.length - 1][0], ring[ring.length - 1][1])])
  }
  if (!parts.length) return null
  try { return polygonClipping.union(parts[0], ...parts.slice(1)) } catch { return null }
}

// Offset a closed path outward (d>0) / inward (d<0). Naively offsets each vertex
// along its bisector normal, then re-unions to clean self-intersections.
export function offsetPath(el: VectorElement, d: number, steps = 20): PCMulti | null {
  const rings = elementToRings(el, steps)
  if (!rings.length) return null
  const out: PCPoly[] = []
  for (const ring of rings) {
    const r = ring[0][0] === ring[ring.length - 1][0] && ring[0][1] === ring[ring.length - 1][1] ? ring.slice(0, -1) : ring
    const n = r.length
    if (n < 3) continue
    // Outward direction depends on winding (signed area).
    let area = 0
    for (let i = 0; i < n; i++) { const [x1, y1] = r[i], [x2, y2] = r[(i + 1) % n]; area += x1 * y2 - x2 * y1 }
    const sign = area > 0 ? 1 : -1
    const offset: PCRing = []
    for (let i = 0; i < n; i++) {
      const [px, py] = r[(i - 1 + n) % n], [cx, cy] = r[i], [nx2, ny2] = r[(i + 1) % n]
      const e1x = cx - px, e1y = cy - py, e2x = nx2 - cx, e2y = ny2 - cy
      const l1 = Math.hypot(e1x, e1y) || 1, l2 = Math.hypot(e2x, e2y) || 1
      // Edge normals (outward), averaged into a vertex normal.
      const n1x = -e1y / l1 * sign, n1y = e1x / l1 * sign
      const n2x = -e2y / l2 * sign, n2y = e2x / l2 * sign
      let bx = n1x + n2x, by = n1y + n2y
      const bl = Math.hypot(bx, by) || 1
      bx /= bl; by /= bl
      // Miter length compensation.
      const cos = Math.max(0.3, n1x * bx + n1y * by)
      offset.push([cx + bx * d / cos, cy + by * d / cos])
    }
    offset.push(offset[0])
    out.push([offset])
  }
  if (!out.length) return null
  try { return polygonClipping.union(out[0], ...out.slice(1)) } catch { return null }
}