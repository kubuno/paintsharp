import { type PathPoint, type PathElement } from '../../api'
import { pathBounds, roundCorners } from './geometry'

// Regular polygon / star path points fitting the (cx,cy,rx,ry) ellipse.
export function genPolygon(cx: number, cy: number, rx: number, ry: number, sides: number): PathPoint[] {
  return Array.from({ length: sides }, (_, i) => {
    const a = -Math.PI / 2 + (i * 2 * Math.PI) / sides
    return { x: cx + rx * Math.cos(a), y: cy + ry * Math.sin(a) }
  })
}
export function genStar(cx: number, cy: number, rx: number, ry: number, points: number, innerRatio = 0.45): PathPoint[] {
  return Array.from({ length: points * 2 }, (_, i) => {
    const a = -Math.PI / 2 + (i * Math.PI) / points
    const k = i % 2 === 0 ? 1 : innerRatio
    return { x: cx + rx * k * Math.cos(a), y: cy + ry * k * Math.sin(a) }
  })
}
// ── Predefined-shape library ────────────────────────────────────────────────────
export type LibShape = 'arrow' | 'dblarrow' | 'heart' | 'cross' | 'gear' | 'pie' | 'bubble'
              | 'trapezoid' | 'flower' | 'crescent' | 'cloud' | 'drop' | 'spiral'
// Editable parameters per shape kind, rendered as sliders in the properties
// panel. Values live in PathElement.params (ratios 0..1, angles in degrees,
// counts as integers).
export const SHAPE_DEFS: Record<LibShape, { key: string; label: string; min: number; max: number; step: number; def: number }[]> = {
  arrow: [
    { key: 'head',  label: 'apex_param_head',  min: 0.1,  max: 0.9,  step: 0.01, def: 0.4 },
    { key: 'shaft', label: 'apex_param_shaft', min: 0.05, max: 0.95, step: 0.01, def: 0.45 },
  ],
  heart: [],
  cross: [
    { key: 'shaft', label: 'apex_param_shaft', min: 0.05, max: 0.95, step: 0.01, def: 0.34 },
  ],
  gear: [
    { key: 'teeth', label: 'apex_param_teeth', min: 4,    max: 40,   step: 1,    def: 8 },
    { key: 'depth', label: 'apex_param_depth', min: 0.4,  max: 0.95, step: 0.01, def: 0.72 },
    { key: 'hole',  label: 'apex_param_hole',  min: 0,    max: 0.8,  step: 0.01, def: 0.35 },
  ],
  pie: [
    { key: 'start', label: 'apex_param_start', min: 0,    max: 360,  step: 1,    def: 0 },
    { key: 'sweep', label: 'apex_param_sweep', min: 5,    max: 360,  step: 1,    def: 270 },
    { key: 'hole',  label: 'apex_param_hole',  min: 0,    max: 0.9,  step: 0.01, def: 0 },
  ],
  bubble: [
    { key: 'round', label: 'apex_param_round', min: 0,    max: 0.5,  step: 0.01, def: 0.22 },
    { key: 'tail',  label: 'apex_param_tail',  min: 0.05, max: 0.5,  step: 0.01, def: 0.22 },
  ],
  dblarrow: [
    { key: 'head',  label: 'apex_param_head',  min: 0.1,  max: 0.9,  step: 0.01, def: 0.35 },
    { key: 'shaft', label: 'apex_param_shaft', min: 0.05, max: 0.95, step: 0.01, def: 0.4 },
  ],
  trapezoid: [
    { key: 'top',   label: 'apex_param_top',   min: 0.05, max: 0.95, step: 0.01, def: 0.6 },
  ],
  flower: [
    { key: 'petals', label: 'apex_param_petals', min: 3,   max: 24,   step: 1,    def: 6 },
    { key: 'depth',  label: 'apex_param_depth',  min: 0.1, max: 0.9,  step: 0.01, def: 0.45 },
  ],
  cloud: [
    { key: 'petals', label: 'apex_param_bumps',  min: 4,   max: 24,   step: 1,    def: 8 },
    { key: 'depth',  label: 'apex_param_depth',  min: 0.3, max: 0.95, step: 0.01, def: 0.8 },
  ],
  crescent: [
    { key: 'depth', label: 'apex_param_depth',  min: 0.05, max: 0.9,  step: 0.01, def: 0.55 },
  ],
  drop: [],
  spiral: [
    { key: 'turns', label: 'apex_param_turns',  min: 1,    max: 8,    step: 1,    def: 3 },
  ],
}
export function shapeParam(el: PathElement, key: string): number {
  const def = SHAPE_DEFS[el.shape as LibShape]?.find(d => d.key === key)
  return el.params?.[key] ?? def?.def ?? 0
}
export function defaultShapeParams(kind: LibShape): Record<string, number> {
  return Object.fromEntries(SHAPE_DEFS[kind].map(d => [d.key, d.def]))
}

// Right-pointing arrow fitted to the box. head = head length ratio of the
// width, shaft = shaft thickness ratio of the height.
export function genArrow(cx: number, cy: number, rx: number, ry: number, head: number, shaft: number): PathPoint[] {
  const x0 = cx - rx, x2 = cx + rx
  const x1 = x2 - head * 2 * rx
  const hs = shaft * ry
  return [
    { x: x0, y: cy - hs }, { x: x1, y: cy - hs }, { x: x1, y: cy - ry },
    { x: x2, y: cy },
    { x: x1, y: cy + ry }, { x: x1, y: cy + hs }, { x: x0, y: cy + hs },
  ]
}
// Bezier heart (classic two-lobe curve), anchors + handles in unit space then
// mapped to the box.
export function genHeart(x: number, y: number, w: number, h: number): PathPoint[] {
  // [ux, uy, hInX, hInY, hOutX, hOutY] in unit coordinates (handles relative).
  const U: [number, number, number, number, number, number][] = [
    [0.50, 0.35,  0.00,  0.15,  0.00, -0.15],   // centre dip
    [0.20, 0.00,  0.15,  0.00, -0.15,  0.00],   // left lobe top
    [0.00, 0.35,  0.00, -0.15,  0.00,  0.20],   // left edge
    [0.50, 1.00, -0.30, -0.25,  0.30, -0.25],   // bottom tip
    [1.00, 0.35,  0.00,  0.20,  0.00, -0.15],   // right edge
    [0.80, 0.00,  0.15,  0.00, -0.15,  0.00],   // right lobe top
  ]
  return U.map(([ux, uy, ix, iy, ox, oy]) => ({
    x: x + ux * w, y: y + uy * h,
    hIn:  [ix * w, iy * h] as [number, number],
    hOut: [ox * w, oy * h] as [number, number],
  }))
}
// Plus / cross. shaft = arm thickness ratio.
export function genCross(cx: number, cy: number, rx: number, ry: number, shaft: number): PathPoint[] {
  const hx = shaft * rx, hy = shaft * ry
  return [
    { x: cx - hx, y: cy - ry }, { x: cx + hx, y: cy - ry }, { x: cx + hx, y: cy - hy },
    { x: cx + rx, y: cy - hy }, { x: cx + rx, y: cy + hy }, { x: cx + hx, y: cy + hy },
    { x: cx + hx, y: cy + ry }, { x: cx - hx, y: cy + ry }, { x: cx - hx, y: cy + hy },
    { x: cx - rx, y: cy + hy }, { x: cx - rx, y: cy - hy }, { x: cx - hx, y: cy - hy },
  ]
}
// Gear: flat-topped teeth + optional centre hole as a `move` subpath (the
// compound path fills even-odd, so the hole is real).
export function genGear(cx: number, cy: number, rx: number, ry: number, teeth: number, depth: number, hole: number): PathPoint[] {
  const out: PathPoint[] = []
  const n = Math.max(4, Math.round(teeth))
  const pitch = (Math.PI * 2) / n
  // Per tooth: 4 vertices - tooth top (2, at outer radius) then valley (2, at inner).
  for (let i = 0; i < n; i++) {
    const a = -Math.PI / 2 + i * pitch
    const angles = [a - pitch * 0.18, a + pitch * 0.18, a + pitch * 0.30, a + pitch * 0.70]
    const radii  = [1, 1, depth, depth]
    for (let k = 0; k < 4; k++) {
      out.push({ x: cx + rx * radii[k] * Math.cos(angles[k]), y: cy + ry * radii[k] * Math.sin(angles[k]) })
    }
  }
  if (hole > 0.02) {
    const kb = 0.5522847498
    const hrx = rx * hole, hry = ry * hole
    out.push(
      { x: cx,       y: cy - hry, move: true, hIn: [-kb * hrx, 0], hOut: [kb * hrx, 0] },
      { x: cx + hrx, y: cy,       hIn: [0, -kb * hry], hOut: [0, kb * hry] },
      { x: cx,       y: cy + hry, hIn: [kb * hrx, 0],  hOut: [-kb * hrx, 0] },
      { x: cx - hrx, y: cy,       hIn: [0, kb * hry],  hOut: [0, -kb * hry] },
    )
  }
  return out
}
// Elliptical arc (a0 → a1, ≤ 2π) as bezier anchors+handles, appended to `out`.
// `move` starts a new subpath at the first anchor.
export function arcAnchors(cx: number, cy: number, rx: number, ry: number, a0: number, a1: number, move: boolean): PathPoint[] {
  const out: PathPoint[] = []
  const total = a1 - a0
  const segs = Math.max(1, Math.ceil(Math.abs(total) / (Math.PI / 2)))
  const step = total / segs
  const k = (4 / 3) * Math.tan(step / 4)   // bezier arc constant per segment
  for (let i = 0; i <= segs; i++) {
    const a = a0 + i * step
    const cos = Math.cos(a), sin = Math.sin(a)
    const p: PathPoint = { x: cx + rx * cos, y: cy + ry * sin }
    // Tangent direction scaled by k gives the handle vectors.
    if (i > 0)    p.hIn  = [rx * sin * k, -ry * cos * k]
    if (i < segs) p.hOut = [-rx * sin * k, ry * cos * k]
    if (i === 0 && move) p.move = true
    out.push(p)
  }
  return out
}
// Pie / donut segment: outer arc, then either the centre or a reverse inner arc.
export function genPie(cx: number, cy: number, rx: number, ry: number, startDeg: number, sweepDeg: number, hole: number): PathPoint[] {
  const a0 = ((startDeg - 90) * Math.PI) / 180
  const sweep = (Math.max(1, Math.min(360, sweepDeg)) * Math.PI) / 180
  const full = sweep >= Math.PI * 2 - 1e-4
  const outer = arcAnchors(cx, cy, rx, ry, a0, a0 + (full ? Math.PI * 2 : sweep), false)
  if (full) outer.pop()   // full circle: last anchor duplicates the first
  if (hole > 0.02) {
    const inner = arcAnchors(cx, cy, rx * hole, ry * hole, a0 + (full ? Math.PI * 2 : sweep), a0, full)
    if (full) inner.pop()
    return [...outer, ...inner]
  }
  if (full) return outer
  return [...outer, { x: cx, y: cy }]
}
// Speech bubble: rounded rectangle over ~the top of the box + a tail reaching
// the bottom-left corner. round = corner ratio, tail = tail width ratio.
export function genBubble(x: number, y: number, w: number, h: number, round: number, tail: number): PathPoint[] {
  const bodyH = h * 0.78
  const c = Math.min(round * Math.min(w, bodyH), w / 2, bodyH / 2)
  const kb = c * 0.5522847498
  const by = y + bodyH
  const tx0 = x + w * 0.18                       // tail attach (left)
  const tx1 = Math.min(x + w * 0.18 + w * tail, x + w - c)
  const pts: PathPoint[] = [
    { x: x + c,     y: y,       hIn: [-kb, 0] },
    { x: x + w - c, y: y,       hOut: [kb, 0] },
    { x: x + w,     y: y + c,   hIn: [0, -kb] },
    { x: x + w,     y: by - c,  hOut: [0, kb] },
    { x: x + w - c, y: by,      hIn: [kb, 0] },
    // tail: attaches on the bottom edge, tip at the bottom-left of the box
    { x: tx1,       y: by },
    { x: x + w * 0.10, y: y + h },
    { x: tx0,       y: by },
    { x: x + c,     y: by,      hOut: [-kb, 0] },
    { x: x,         y: by - c,  hIn: [0, kb] },
    { x: x,         y: y + c,   hOut: [0, -kb] },
  ]
  return pts
}

// Give a closed polygon smooth Catmull-Rom handles (puffy outline) - used by
// the flower and cloud shapes on top of the star skeleton.
export function smoothClosed(pts: PathPoint[], amount = 0.25): PathPoint[] {
  const n = pts.length
  return pts.map((p, i) => {
    const prev = pts[(i - 1 + n) % n], next = pts[(i + 1) % n]
    const tx = (next.x - prev.x) * amount, ty = (next.y - prev.y) * amount
    return { ...p, hIn: [-tx, -ty] as [number, number], hOut: [tx, ty] as [number, number] }
  })
}
// Trapezoid. top = top-edge width ratio of the full width.
export function genTrapezoid(x: number, y: number, w: number, h: number, top: number): PathPoint[] {
  return [
    { x: x + (w * (1 - top)) / 2, y }, { x: x + (w * (1 + top)) / 2, y },
    { x: x + w, y: y + h }, { x, y: y + h },
  ]
}
// Double-headed horizontal arrow.
export function genDblArrow(cx: number, cy: number, rx: number, ry: number, head: number, shaft: number): PathPoint[] {
  const x0 = cx - rx, x3 = cx + rx
  const hl = head * rx, hs = shaft * ry
  return [
    { x: x0, y: cy }, { x: x0 + hl, y: cy - ry }, { x: x0 + hl, y: cy - hs },
    { x: x3 - hl, y: cy - hs }, { x: x3 - hl, y: cy - ry }, { x: x3, y: cy },
    { x: x3 - hl, y: cy + ry }, { x: x3 - hl, y: cy + hs },
    { x: x0 + hl, y: cy + hs }, { x: x0 + hl, y: cy + ry },
  ]
}
// Crescent moon: outer right-bulging semicircle + shallower return arc.
export function genCrescent(cx: number, cy: number, rx: number, ry: number, depth: number): PathPoint[] {
  const outer = arcAnchors(cx, cy, rx, ry, -Math.PI / 2, Math.PI / 2, false)
  const inner = arcAnchors(cx, cy, rx * (1 - depth), ry, Math.PI / 2, -Math.PI / 2, false)
  // Drop the duplicated junction anchors.
  inner.shift(); inner.pop()
  return [...outer, ...inner]
}
// Teardrop: pointed top, round belly.
export function genDrop(x: number, y: number, w: number, h: number): PathPoint[] {
  const cx = x + w / 2
  const kb = 0.5522847498 * (w / 2)
  const belly = y + h * 0.62
  return [
    { x: cx, y },                                                     // sharp tip
    { x: x + w, y: belly, hIn: [0, -h * 0.28], hOut: [0, kb] },
    { x: cx, y: y + h, hIn: [kb, 0], hOut: [-kb, 0] },
    { x, y: belly, hIn: [0, kb], hOut: [0, -h * 0.28] },
  ]
}
// Archimedean spiral (open, stroke-only): anchors every quarter turn with
// Catmull-Rom handles.
export function genSpiral(x: number, y: number, w: number, h: number, turns: number): PathPoint[] {
  const n = Math.max(1, Math.round(turns))
  const steps = n * 8
  const raw: { x: number; y: number }[] = []
  for (let i = 0; i <= steps; i++) {
    const t = i / steps
    const a = t * n * Math.PI * 2 - Math.PI / 2
    const r = t
    raw.push({ x: Math.cos(a) * r, y: Math.sin(a) * r })
  }
  const pts: PathPoint[] = raw.map((p, i) => {
    const prev = raw[Math.max(0, i - 1)], next = raw[Math.min(raw.length - 1, i + 1)]
    return { x: p.x, y: p.y, hIn: [-(next.x - prev.x) / 6, -(next.y - prev.y) / 6], hOut: [(next.x - prev.x) / 6, (next.y - prev.y) / 6] }
  })
  return fitPointsToBox(pts, x, y, w, h, false)
}

// Regenerate a parametric shape's points from its bounding box + params,
// so changing the parameters keeps it centred and fitted to the same box.
export function regenShapePoints(el: PathElement): PathPoint[] {
  const cx = el.x + el.w / 2, cy = el.y + el.h / 2, rx = el.w / 2, ry = el.h / 2
  // Uniform corner rounding (fillets) for the sharp-cornered shapes, driven by
  // params.cornerRadius (absolute px); 0 keeps the original sharp vertices.
  const cr = el.params?.cornerRadius ?? 0
  if (el.shape === 'star')
    return roundCorners(genStar(cx, cy, rx, ry, Math.max(3, Math.round(el.spikes ?? 5)),
                   Math.max(0.05, Math.min(0.95, el.innerRatio ?? 0.45))), cr)
  if (el.shape === 'polygon')
    return roundCorners(genPolygon(cx, cy, rx, ry, Math.max(3, Math.round(el.sides ?? 6))), cr)
  if (el.shape === 'arrow')  return genArrow(cx, cy, rx, ry, shapeParam(el, 'head'), shapeParam(el, 'shaft'))
  if (el.shape === 'heart')  return genHeart(el.x, el.y, el.w, el.h)
  if (el.shape === 'cross')  return genCross(cx, cy, rx, ry, shapeParam(el, 'shaft'))
  if (el.shape === 'gear')   return genGear(cx, cy, rx, ry, shapeParam(el, 'teeth'), shapeParam(el, 'depth'), shapeParam(el, 'hole'))
  // A partial pie doesn't fill its generation circle - refit so the stored
  // bbox and the geometry always agree (keeps regeneration idempotent).
  if (el.shape === 'pie')    return fitPointsToBox(genPie(cx, cy, rx, ry, shapeParam(el, 'start'), shapeParam(el, 'sweep'), shapeParam(el, 'hole')), el.x, el.y, el.w, el.h)
  if (el.shape === 'bubble') return genBubble(el.x, el.y, el.w, el.h, shapeParam(el, 'round'), shapeParam(el, 'tail'))
  if (el.shape === 'dblarrow')  return genDblArrow(cx, cy, rx, ry, shapeParam(el, 'head'), shapeParam(el, 'shaft'))
  if (el.shape === 'trapezoid') return roundCorners(genTrapezoid(el.x, el.y, el.w, el.h, shapeParam(el, 'top')), cr)
  if (el.shape === 'flower')    return smoothClosed(genStar(cx, cy, rx, ry, Math.max(3, Math.round(shapeParam(el, 'petals'))), shapeParam(el, 'depth')), 0.3)
  if (el.shape === 'cloud')     return fitPointsToBox(smoothClosed(genStar(cx, cy, rx, ry, Math.max(4, Math.round(shapeParam(el, 'petals'))), shapeParam(el, 'depth')), 0.22), el.x, el.y, el.w, el.h)
  if (el.shape === 'crescent')  return fitPointsToBox(genCrescent(cx, cy, rx, ry, shapeParam(el, 'depth')), el.x, el.y, el.w, el.h)
  if (el.shape === 'drop')      return genDrop(el.x, el.y, el.w, el.h)
  if (el.shape === 'spiral')    return genSpiral(el.x, el.y, el.w, el.h, shapeParam(el, 'turns'))
  return el.points
}
// Affine-map points (and their handles) so their true bounds fill the target box.
export function fitPointsToBox(pts: PathPoint[], x: number, y: number, w: number, h: number, closed = true): PathPoint[] {
  const b = pathBounds(pts, closed)
  if (b.w < 1e-6 || b.h < 1e-6) return pts
  const sx = w / b.w, sy = h / b.h
  return pts.map(p => ({
    ...p,
    x: x + (p.x - b.x) * sx,
    y: y + (p.y - b.y) * sy,
    hIn:  p.hIn  ? [p.hIn[0]  * sx, p.hIn[1]  * sy] as [number, number] : p.hIn,
    hOut: p.hOut ? [p.hOut[0] * sx, p.hOut[1] * sy] as [number, number] : p.hOut,
  }))
}