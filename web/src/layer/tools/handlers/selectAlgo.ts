// Pure algorithms behind the advanced selection tools: polygon rasteriser,
// gradient / least-cost-path map (magnetic lasso), region growing (quick select).
// (Attribution: see the header of ./select.ts.)

export interface Pt { x: number; y: number }

export interface Box { x0: number; y0: number; x1: number; y1: number }   // x1/y1 exclusive

export const clamp = (v: number, lo: number, hi: number): number => (v < lo ? lo : v > hi ? hi : v)

// ─────────────────────────────────────────────────────────────────────────────
// Polygon rasteriser
//
// Even-odd scanline fill with 4 sub-scanlines per row and exact horizontal
// coverage, so a lasso lands soft (graded) edges instead of a staircase. A
// pixel fully inside still gets exactly 255, which keeps the pixel counts of
// axis-aligned shapes exact.
// ─────────────────────────────────────────────────────────────────────────────

export const SUB_SCANLINES = 4

export function addSpan(cov: Float32Array, xa: number, xb: number, w: number, weight: number): void {
  const a = Math.max(0, xa)
  const b = Math.min(w, xb)
  if (b <= a) return
  const ia = Math.floor(a)
  const ib = Math.min(w - 1, Math.ceil(b) - 1)
  if (ia === ib) { cov[ia] += (b - a) * weight; return }
  cov[ia] += (ia + 1 - a) * weight
  for (let x = ia + 1; x < ib; x++) cov[x] += weight
  cov[ib] += (b - ib) * weight
}

/** Rasterises a closed polygon (implicit last→first edge) into a new mask. */
export function rasterisePolygon(pts: Pt[], w: number, h: number): Uint8Array {
  const mask = new Uint8Array(w * h)
  const n = pts.length
  if (n < 3 || w <= 0 || h <= 0) return mask

  let minY = Infinity
  let maxY = -Infinity
  for (const p of pts) {
    if (p.y < minY) minY = p.y
    if (p.y > maxY) maxY = p.y
  }
  const y0 = clamp(Math.floor(minY), 0, h - 1)
  const y1 = clamp(Math.ceil(maxY), 0, h - 1)

  const cov = new Float32Array(w)
  const xs: number[] = []
  const weight = 1 / SUB_SCANLINES

  for (let y = y0; y <= y1; y++) {
    cov.fill(0)
    let touched = false
    for (let s = 0; s < SUB_SCANLINES; s++) {
      const sy = y + (s + 0.5) / SUB_SCANLINES
      xs.length = 0
      for (let i = 0; i < n; i++) {
        const a = pts[i]
        const b = pts[(i + 1) % n]
        if ((a.y <= sy && b.y > sy) || (b.y <= sy && a.y > sy)) {
          const t = (sy - a.y) / (b.y - a.y)
          xs.push(a.x + t * (b.x - a.x))
        }
      }
      if (xs.length < 2) continue
      xs.sort((p, q) => p - q)
      for (let k = 0; k + 1 < xs.length; k += 2) { addSpan(cov, xs[k], xs[k + 1], w, weight); touched = true }
    }
    if (!touched) continue
    const row = y * w
    for (let x = 0; x < w; x++) {
      const v = cov[x]
      if (v <= 0) continue
      mask[row + x] = v >= 1 ? 255 : Math.round(v * 255)
    }
  }
  return mask
}

// ─────────────────────────────────────────────────────────────────────────────
// Cost map - port of GIMP's gimptilehandleriscissors.c
//
// 3×3 smoothing, then a Sobel pair; per pixel the strongest response across the
// four channels wins (GIMP does the same over R'G'B'A). Byte 0 is the gradient
// magnitude, byte 1 the edge direction (255 = "too weak to have a direction").
// GIMP computes this lazily per tile; we build it once per gesture over the
// whole document, which is simpler and fast enough for editable sizes.
// ─────────────────────────────────────────────────────────────────────────────

export const MAX_GRADIENT = 179.606          // sqrt(127² + 127²), GIMP's normaliser
export const MIN_GRADIENT = 63               // below this a pixel is directionless

export interface GradientMap {
  grad: Uint8Array
  dir: Uint8Array
  w: number
  h: number
  /** Lazy maps compute the tiles covering `box` before it is read. */
  ensure?(box: Box): void
}

/** Blur + Sobel cost map of `box` (document coordinates, x1/y1 exclusive). */
export function buildGradientMap(px: Uint8Array, docW: number, docH: number, box: Box): GradientMap {
  const w = Math.max(0, box.x1 - box.x0)
  const h = Math.max(0, box.y1 - box.y0)
  const grad = new Uint8Array(w * h)
  const dir = new Uint8Array(w * h)
  if (w === 0 || h === 0) return { grad, dir, w, h }
  dir.fill(255)

  // Source sample, clamped to the document so the box borders read real pixels.
  const at = (x: number, y: number, c: number): number =>
    px[(clamp(y, 0, docH - 1) * docW + clamp(x, 0, docW - 1)) * 4 + c]

  // Pass 1 - GIMP's blur_32 kernel: centre 24, neighbours 1, divisor 32.
  // The interior takes a branch-free path with plain index arithmetic; only the
  // rows and columns that need document clamping go through `at()`.
  const blur = new Uint8Array(w * h * 4)
  const rowStride = docW * 4
  for (let y = 0; y < h; y++) {
    const dy = box.y0 + y
    const fastRow = dy >= 1 && dy < docH - 1
    for (let x = 0; x < w; x++) {
      const dx = box.x0 + x
      const o = (y * w + x) * 4
      if (fastRow && dx >= 1 && dx < docW - 1) {
        const p = (dy * docW + dx) * 4
        for (let c = 0; c < 4; c++) {
          const i = p + c
          const sum =
            px[i - rowStride - 4] + px[i - rowStride] + px[i - rowStride + 4] +
            px[i - 4] + px[i] * 24 + px[i + 4] +
            px[i + rowStride - 4] + px[i + rowStride] + px[i + rowStride + 4]
          blur[o + c] = (sum + 16) >> 5
        }
        continue
      }
      for (let c = 0; c < 4; c++) {
        const sum =
          at(dx - 1, dy - 1, c) + at(dx, dy - 1, c) + at(dx + 1, dy - 1, c) +
          at(dx - 1, dy, c) + at(dx, dy, c) * 24 + at(dx + 1, dy, c) +
          at(dx - 1, dy + 1, c) + at(dx, dy + 1, c) + at(dx + 1, dy + 1, c)
        blur[o + c] = clamp(Math.round(sum / 32), 0, 255)
      }
    }
  }

  // Pass 2 - Sobel pair, strongest channel wins, u8-clamped exactly like GIMP
  // (its convolution stores the derivative in a byte around 128). Only interior
  // pixels are evaluated, so every tap is in range: no clamping needed.
  const bStride = w * 4
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = y * w + x
      if (x === 0 || y === 0 || x === w - 1 || y === h - 1) { grad[i] = 0; dir[i] = 255; continue }
      let hmax = 0
      let vmax = 0
      const p = i * 4
      for (let c = 0; c < 4; c++) {
        const k = p + c
        const tl = blur[k - bStride - 4], tc = blur[k - bStride], tr = blur[k - bStride + 4]
        const ml = blur[k - 4], mrr = blur[k + 4]
        const bl = blur[k + bStride - 4], bc = blur[k + bStride], br = blur[k + bStride + 4]
        const hv = tl - tr + 2 * (ml - mrr) + bl - br
        const vv = tl + 2 * tc + tr - (bl + 2 * bc + br)
        const hc = hv < -128 ? -128 : hv > 127 ? 127 : hv
        const vc = vv < -128 ? -128 : vv > 127 ? 127 : vv
        if (Math.abs(hc) > Math.abs(hmax)) hmax = hc
        if (Math.abs(vc) > Math.abs(vmax)) vmax = vc
      }
      const g = Math.sqrt(hmax * hmax + vmax * vmax)
      grad[i] = clamp(Math.round((g * 255) / MAX_GRADIENT), 0, 255)
      if (g > MIN_GRADIENT) {
        const angle = hmax === 0 ? (vmax > 0 ? Math.PI / 2 : -Math.PI / 2) : Math.atan(vmax / hmax)
        dir[i] = clamp(Math.round((254 * (angle + Math.PI / 2)) / Math.PI), 0, 254)
      } else {
        dir[i] = 255
      }
    }
  }
  return { grad, dir, w, h }
}

/**
 * Lazily-built document-wide cost map.
 *
 * GIMP never computes the whole map either: its `GimpTileHandlerIscissors`
 * validates tiles on demand as the wire visits them. Same idea here - building
 * a 3 MP map up front costs seconds, while the handful of 128 px tiles a
 * gesture actually walks costs milliseconds. Tiles are computed with a two
 * pixel margin that is then discarded, so a tile seam never shows up as a fake
 * zero-gradient line.
 */
export class LazyCostMap implements GradientMap {
  readonly grad: Uint8Array
  readonly dir: Uint8Array
  readonly w: number
  readonly h: number
  private readonly px: Uint8Array
  private readonly tile: number
  private readonly tilesX: number
  private readonly ready: Uint8Array

  constructor(px: Uint8Array, w: number, h: number, tile = 128) {
    this.px = px
    this.w = w
    this.h = h
    this.tile = tile
    this.grad = new Uint8Array(w * h)
    this.dir = new Uint8Array(w * h).fill(255)
    this.tilesX = Math.ceil(w / tile)
    this.ready = new Uint8Array(this.tilesX * Math.ceil(h / tile))
  }

  ensure(box: Box): void {
    const t = this.tile
    const tx0 = clamp(Math.floor(box.x0 / t), 0, this.tilesX - 1)
    const tx1 = clamp(Math.floor((box.x1 - 1) / t), 0, this.tilesX - 1)
    const tilesY = Math.ceil(this.h / t)
    const ty0 = clamp(Math.floor(box.y0 / t), 0, tilesY - 1)
    const ty1 = clamp(Math.floor((box.y1 - 1) / t), 0, tilesY - 1)
    for (let ty = ty0; ty <= ty1; ty++) {
      for (let tx = tx0; tx <= tx1; tx++) {
        const slot = ty * this.tilesX + tx
        if (this.ready[slot]) continue
        this.ready[slot] = 1
        this.build(tx * t, ty * t, Math.min((tx + 1) * t, this.w), Math.min((ty + 1) * t, this.h))
      }
    }
  }

  private build(x0: number, y0: number, x1: number, y1: number): void {
    const m = 2
    const ex0 = clamp(x0 - m, 0, this.w)
    const ey0 = clamp(y0 - m, 0, this.h)
    const ex1 = clamp(x1 + m, 0, this.w)
    const ey1 = clamp(y1 + m, 0, this.h)
    const sub = buildGradientMap(this.px, this.w, this.h, { x0: ex0, y0: ey0, x1: ex1, y1: ey1 })
    for (let y = y0; y < y1; y++) {
      const src = (y - ey0) * sub.w + (x0 - ex0)
      const dst = y * this.w + x0
      for (let x = 0; x < x1 - x0; x++) {
        this.grad[dst + x] = sub.grad[src + x]
        this.dir[dst + x] = sub.dir[src + x]
      }
    }
  }
}

// ─────────────────────────────────────────────────────────────────────────────
// Least-cost path - port of gimpiscissorstool.c's cost model
// ─────────────────────────────────────────────────────────────────────────────

export const OMEGA_D = 0.2
export const OMEGA_G = 0.8
export const EXTEND_BY = 0.2
export const FIXED = 5
/** Above this many pixels in its search box, a segment falls back to a straight line. */
export const MAX_PATH_PIXELS = 240_000

export const DIAGONAL_WEIGHT = new Float64Array(256)
export const DIRECTION_VALUE: Int32Array[] = []
for (let i = 0; i < 256; i++) {
  DIAGONAL_WEIGHT[i] = i * Math.SQRT2
  const row = new Int32Array(4)
  row[0] = (127 - Math.abs(127 - i)) * 2
  row[1] = Math.abs(127 - i) * 2
  row[2] = Math.abs(191 - i) * 2
  row[3] = Math.abs(63 - i) * 2
  DIRECTION_VALUE.push(row)
}
// 255 marks a directionless pixel: worst cost in every direction.
DIRECTION_VALUE[255].fill(255)

/** GIMP's link index: 0/1 axis-aligned, 2/3 diagonal. */
export function linkIndex(dx: number, dy: number): number {
  if (dy === 0) return 0
  if (dx === 0) return 1
  return dx * dy < 0 ? 2 : 3
}

/** Cost of stepping from pixel `a` to neighbour `b` (GIMP `calculate_link`). */
export function linkCost(map: GradientMap, ai: number, bi: number, link: number): number {
  // A strong gradient must be cheap to walk on: cost = 255 - gradient.
  const g1 = 255 - map.grad[ai]
  let value = (link > 1 ? DIAGONAL_WEIGHT[g1] : g1) * OMEGA_G
  const d1 = map.dir[ai]
  const d2 = map.dir[bi]
  value += (DIRECTION_VALUE[d1][link] + DIRECTION_VALUE[d2][link]) * OMEGA_D
  return value
}

/** Growable binary min-heap over (cost, node) pairs. */
export class MinHeap {
  private cost = new Float64Array(64)
  private node = new Int32Array(64)
  private size = 0

  push(cost: number, node: number): void {
    if (this.size === this.cost.length) {
      const c = new Float64Array(this.size * 2)
      const n = new Int32Array(this.size * 2)
      c.set(this.cost); n.set(this.node)
      this.cost = c; this.node = n
    }
    let i = this.size++
    this.cost[i] = cost
    this.node[i] = node
    while (i > 0) {
      const parent = (i - 1) >> 1
      if (this.cost[parent] <= this.cost[i]) break
      this.swap(parent, i)
      i = parent
    }
  }

  pop(): number {
    if (this.size === 0) return -1
    const top = this.node[0]
    this.size--
    if (this.size > 0) {
      this.cost[0] = this.cost[this.size]
      this.node[0] = this.node[this.size]
      let i = 0
      for (;;) {
        const l = i * 2 + 1
        const r = l + 1
        let m = i
        if (l < this.size && this.cost[l] < this.cost[m]) m = l
        if (r < this.size && this.cost[r] < this.cost[m]) m = r
        if (m === i) break
        this.swap(m, i)
        i = m
      }
    }
    return top
  }

  get length(): number { return this.size }

  private swap(a: number, b: number): void {
    const c = this.cost[a]; this.cost[a] = this.cost[b]; this.cost[b] = c
    const n = this.node[a]; this.node[a] = this.node[b]; this.node[b] = n
  }
}

/**
 * Cheapest path from `from` to `to` across the cost map, as pixel centres.
 *
 * GIMP runs a dynamic-programming sweep over the segment's bounding box; the
 * cost function is identical here but the search is a plain Dijkstra, which is
 * the textbook formulation of the same "live wire" problem and is much easier
 * to keep correct. The box is expanded exactly like GIMP's (20 % + 5 px) so the
 * wire may bulge outside the two end points and follow a real edge.
 */
export function leastCostPath(map: GradientMap, from: Pt, to: Pt): Pt[] {
  const w = map.w
  const h = map.h
  const xs = clamp(Math.round(from.x), 0, w - 1)
  const ys = clamp(Math.round(from.y), 0, h - 1)
  const xe = clamp(Math.round(to.x), 0, w - 1)
  const ye = clamp(Math.round(to.y), 0, h - 1)
  if (w <= 0 || h <= 0) return [{ x: xs, y: ys }, { x: xe, y: ye }]
  if (xs === xe && ys === ye) return [{ x: xs, y: ys }]

  const ex = Math.round((Math.abs(xe - xs) + 1) * EXTEND_BY) + FIXED
  const ey = Math.round((Math.abs(ye - ys) + 1) * EXTEND_BY) + FIXED
  const bx0 = clamp(Math.min(xs, xe) - ex, 0, w - 1)
  const by0 = clamp(Math.min(ys, ye) - ey, 0, h - 1)
  const bx1 = clamp(Math.max(xs, xe) + ex + 1, 1, w)
  const by1 = clamp(Math.max(ys, ye) + ey + 1, 1, h)
  const bw = bx1 - bx0
  const bh = by1 - by0
  // Straight fallback rather than a multi-second freeze on a huge segment.
  if (bw * bh > MAX_PATH_PIXELS) return [{ x: xs, y: ys }, { x: xe, y: ye }]
  map.ensure?.({ x0: bx0, y0: by0, x1: bx1, y1: by1 })

  const total = bw * bh
  const dist = new Float64Array(total).fill(Infinity)
  const prev = new Int32Array(total).fill(-1)
  const done = new Uint8Array(total)
  const heap = new MinHeap()

  const startLocal = (ys - by0) * bw + (xs - bx0)
  const goalLocal = (ye - by0) * bw + (xe - bx0)
  dist[startLocal] = 0
  heap.push(0, startLocal)

  while (heap.length > 0) {
    const cur = heap.pop()
    if (cur < 0) break
    if (done[cur]) continue
    done[cur] = 1
    if (cur === goalLocal) break
    const lx = cur % bw
    const ly = (cur - lx) / bw
    const gx = bx0 + lx
    const gy = by0 + ly
    const gi = gy * w + gx
    for (let dy = -1; dy <= 1; dy++) {
      for (let dx = -1; dx <= 1; dx++) {
        if (dx === 0 && dy === 0) continue
        const nx = lx + dx
        const ny = ly + dy
        if (nx < 0 || ny < 0 || nx >= bw || ny >= bh) continue
        const nLocal = ny * bw + nx
        if (done[nLocal]) continue
        const nGlobal = (gy + dy) * w + (gx + dx)
        const nd = dist[cur] + linkCost(map, gi, nGlobal, linkIndex(dx, dy))
        if (nd < dist[nLocal]) {
          dist[nLocal] = nd
          prev[nLocal] = cur
          heap.push(nd, nLocal)
        }
      }
    }
  }

  if (!done[goalLocal] && prev[goalLocal] < 0) return [{ x: xs, y: ys }, { x: xe, y: ye }]
  const out: Pt[] = []
  let node = goalLocal
  let guard = total + 2
  while (node >= 0 && guard-- > 0) {
    const lx = node % bw
    const ly = (node - lx) / bw
    out.push({ x: bx0 + lx, y: by0 + ly })
    if (node === startLocal) break
    node = prev[node]
  }
  out.reverse()
  return out
}

/**
 * Nudges a point onto the strongest edge within `radius`, weighting candidates
 * by 1 / (1 + distance) - GIMP's `find_max_gradient()` and its distance table.
 */
export function snapToEdge(map: GradientMap, x: number, y: number, radius: number): Pt {
  const cx = clamp(Math.round(x), 0, map.w - 1)
  const cy = clamp(Math.round(y), 0, map.h - 1)
  const r = Math.max(1, Math.round(radius))
  const x0 = clamp(cx - r, 0, map.w - 1)
  const y0 = clamp(cy - r, 0, map.h - 1)
  const x1 = clamp(cx + r, 0, map.w - 1)
  const y1 = clamp(cy + r, 0, map.h - 1)
  map.ensure?.({ x0, y0, x1: x1 + 1, y1: y1 + 1 })
  let best = 0
  let bx = cx
  let by = cy
  for (let py = y0; py <= y1; py++) {
    for (let pxx = x0; pxx <= x1; pxx++) {
      const g = map.grad[py * map.w + pxx] / (1 + Math.hypot(pxx - cx, py - cy))
      if (g > best) { best = g; bx = pxx; by = py }
    }
  }
  return { x: bx, y: by }
}

// ─────────────────────────────────────────────────────────────────────────────
// Contiguous region growing - port of gimppickable-contiguous-region.cc
// ─────────────────────────────────────────────────────────────────────────────

/**
 * GIMP's `pixel_difference()` with the composite criterion: the largest channel
 * distance, turned into a coverage through the antialiasing ramp so a region
 * fades out over the last half-threshold instead of ending on a hard step.
 * Returns 0..1. Fully transparent pixels never match (GIMP does the same unless
 * "select transparent" is on).
 */
export function pixelCoverage(px: Uint8Array, i: number, ref: Int32Array, threshold: number): number {
  if (px[i + 3] === 0) return 0
  let max = Math.abs(px[i] - ref[0])
  const dg = Math.abs(px[i + 1] - ref[1])
  if (dg > max) max = dg
  const db = Math.abs(px[i + 2] - ref[2])
  if (db > max) max = db
  const da = Math.abs(px[i + 3] - ref[3])
  if (da > max) max = da
  if (threshold <= 0) return max === 0 ? 1 : 0
  const aa = 1.5 - max / threshold
  if (aa <= 0) return 0
  if (aa < 0.5) return aa * 2
  return 1
}

/**
 * Four-connected region growing from `seeds`, bounded by `box` and by
 * `maxPixels`. Uses an explicit stack - no recursion, so a full-page region can
 * never blow the JS stack. Writes graded coverage into `out` (document-sized)
 * and returns how many pixels it added.
 */
export function growRegion(
  px: Uint8Array, w: number, h: number,
  seeds: number[], ref: Int32Array, threshold: number,
  box: Box, out: Uint8Array, maxPixels: number,
): number {
  const bw = box.x1 - box.x0
  const bh = box.y1 - box.y0
  if (bw <= 0 || bh <= 0 || seeds.length === 0) return 0
  const seen = new Uint8Array(bw * bh)
  const stack: number[] = []
  for (const s of seeds) {
    const x = s % w
    const y = (s - x) / w
    if (x < box.x0 || y < box.y0 || x >= box.x1 || y >= box.y1) continue
    const local = (y - box.y0) * bw + (x - box.x0)
    if (seen[local]) continue
    seen[local] = 1
    stack.push(local)
  }
  let added = 0
  let visited = 0
  while (stack.length > 0) {
    const local = stack.pop()
    if (local === undefined) break
    if (++visited > maxPixels) break
    const lx = local % bw
    const ly = (local - lx) / bw
    const gx = box.x0 + lx
    const gy = box.y0 + ly
    const gi = gy * w + gx
    const cov = pixelCoverage(px, gi * 4, ref, threshold)
    if (cov <= 0) continue
    const v = cov >= 1 ? 255 : Math.round(cov * 255)
    if (v > out[gi]) out[gi] = v
    added++
    if (cov < 1) continue      // soft rim: do not grow past it
    if (lx > 0 && !seen[local - 1]) { seen[local - 1] = 1; stack.push(local - 1) }
    if (lx + 1 < bw && !seen[local + 1]) { seen[local + 1] = 1; stack.push(local + 1) }
    if (ly > 0 && !seen[local - bw]) { seen[local - bw] = 1; stack.push(local - bw) }
    if (ly + 1 < bh && !seen[local + bw]) { seen[local + bw] = 1; stack.push(local + bw) }
  }
  return added
}
