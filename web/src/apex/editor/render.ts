import { type PathPoint, type VectorElement, type PathElement, type TextElement, type VectorPageData, type SymmetryElement } from '../../api'
import { applySymCloneForward, elBBox, isRoundableShape, radiusHandleLocal } from './geometry'
import { C, CanvasState, PenProgress } from './common'
import { SnapGuide, axisGap, gradientLine } from './snap'
import { groupBBox, orientedContainerBox, renderOrder, worldClipPath } from './tree'

// ── Path drawing helpers ───────────────────────────────────────────────────────

// "#rrggbb" + opacity(0-100) → "rgba(...)"
export function hexWithAlpha(hex: string, opacity: number): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim())
  if (!m) return hex
  const n = parseInt(m[1], 16)
  return `rgba(${(n >> 16) & 255},${(n >> 8) & 255},${n & 255},${Math.max(0, Math.min(1, opacity / 100))})`
}

// Minimal drawing surface shared by CanvasRenderingContext2D and Path2D.
export type PathSink = Pick<CanvasRenderingContext2D, 'moveTo' | 'bezierCurveTo' | 'closePath'>
export function bezierToSink(sink: PathSink, prev: PathPoint, curr: PathPoint) {
  sink.bezierCurveTo(
    prev.hOut ? prev.x + prev.hOut[0] : prev.x,
    prev.hOut ? prev.y + prev.hOut[1] : prev.y,
    curr.hIn  ? curr.x + curr.hIn[0]  : curr.x,
    curr.hIn  ? curr.y + curr.hIn[1]  : curr.y,
    curr.x, curr.y,
  )
}
export function buildPathInto(sink: PathSink, pts: PathPoint[], closed: boolean) {
  if (pts.length === 0) return
  sink.moveTo(pts[0].x, pts[0].y)
  // Sub-paths (compound path): a `move` point closes the current sub-path
  // (if closed) and starts a new one - this enables merging several objects.
  let subStart = 0
  const closeSub = (end: number) => {
    if (closed && end - subStart >= 1) { bezierToSink(sink, pts[end], pts[subStart]); sink.closePath() }
  }
  for (let i = 1; i < pts.length; i++) {
    if (pts[i].move) {
      closeSub(i - 1)
      sink.moveTo(pts[i].x, pts[i].y)
      subStart = i
      continue
    }
    bezierToSink(sink, pts[i - 1], pts[i])
  }
  closeSub(pts.length - 1)
}
export function buildPathShape(ctx: CanvasRenderingContext2D, pts: PathPoint[], closed: boolean) {
  ctx.beginPath()
  buildPathInto(ctx, pts, closed)
}

// ── Per-element geometry caches ────────────────────────────────────────────────
// Elements are updated immutably (a changed element is a NEW object), so caching
// by object identity is both safe and extremely effective: during a drag only
// the moved elements rebuild their Path2D / bbox, everything else is reused.
export const path2DCache = new WeakMap<VectorElement, Path2D | null>()
export function elPath2D(el: VectorElement): Path2D | null {
  const hit = path2DCache.get(el)
  if (hit !== undefined) return hit
  let p: Path2D | null = null
  if (el.type === 'rect') {
    p = new Path2D()
    const re = el as import('../../api').RectElement
    const r = re.cornerRadius ?? 0
    if (re.corners) p.roundRect(el.x, el.y, el.w, el.h, re.corners)
    else if (r > 0) p.roundRect(el.x, el.y, el.w, el.h, r)
    else            p.rect(el.x, el.y, el.w, el.h)
  } else if (el.type === 'ellipse') {
    p = new Path2D()
    p.ellipse(el.x + el.w / 2, el.y + el.h / 2, Math.abs(el.w / 2), Math.abs(el.h / 2), 0, 0, Math.PI * 2)
  } else if (el.type === 'path') {
    const pe = el as PathElement
    if (pe.points.length > 0) { p = new Path2D(); buildPathInto(p, pe.points, pe.closed) }
  }
  path2DCache.set(el, p)
  return p
}
export const bboxCache = new WeakMap<VectorElement, { x: number; y: number; w: number; h: number }>()
// Compound paths (with `move` sub-path markers) fill with the even-odd rule so
// merged objects punch real holes (ring = circle merged with inner circle).
export const compoundCache = new WeakMap<VectorElement, boolean>()
export function fillRule(el: VectorElement): CanvasFillRule {
  if (el.type !== 'path') return 'nonzero'
  let v = compoundCache.get(el)
  if (v === undefined) { v = (el as PathElement).points.some(p => p.move); compoundCache.set(el, v) }
  return v ? 'evenodd' : 'nonzero'
}

// ── Raster image cache (src → decoded bitmap) ──────────────────────────────────
// paintElement is a module-level function; when a bitmap finishes decoding, the
// editor's re-render hook (set by the component) repaints so the image pops in.
export const imageBitmapCache = new Map<string, HTMLImageElement>()
let onImageDecoded: (() => void) | null = null
/** Setter for the module-level decode callback (imports cannot assign live bindings). */
export function setOnImageDecoded(fn: (() => void) | null) { onImageDecoded = fn }
export function cachedImage(src: string): HTMLImageElement | null {
  const hit = imageBitmapCache.get(src)
  if (hit) return hit.complete && hit.naturalWidth > 0 ? hit : null
  const img = new Image()
  img.onload = () => { onImageDecoded?.() }
  img.src = src
  imageBitmapCache.set(src, img)
  return null
}

// Paint one leaf element into a world-space context. Shared by the main canvas
// renderer and the layer-panel thumbnails. `eff` = cascaded opacity, `outline`
// renders wireframe only (Illustrator's outline mode).
export function paintElement(ctx: CanvasRenderingContext2D, el: VectorElement, eff: number, zoom: number, outline: boolean) {
  if (el.rotation !== 0) {
    const cx = el.x + el.w / 2, cy = el.y + el.h / 2
    ctx.translate(cx, cy)
    ctx.rotate(el.rotation * Math.PI / 180)
    ctx.translate(-cx, -cy)
  }
  if (el.blend && el.blend !== 'source-over') ctx.globalCompositeOperation = el.blend as GlobalCompositeOperation

  if (el.type === 'image') {
    const ie = el as import('../../api').ImageElement
    if (outline) {
      ctx.strokeStyle = '#8a8a8a'; ctx.lineWidth = 1 / zoom; ctx.setLineDash([]); ctx.globalAlpha = 1
      ctx.strokeRect(el.x, el.y, el.w, el.h)
      return
    }
    const bmp = cachedImage(ie.src)
    ctx.globalAlpha = eff
    if (bmp) {
      ctx.drawImage(bmp, el.x, el.y, el.w, el.h)
    } else {
      // Bitmap still decoding → light placeholder so the frame is visible.
      ctx.fillStyle = 'rgba(128,128,128,0.15)'
      ctx.fillRect(el.x, el.y, el.w, el.h)
      ctx.strokeStyle = 'rgba(128,128,128,0.5)'; ctx.lineWidth = 1 / zoom
      ctx.strokeRect(el.x, el.y, el.w, el.h)
    }
    return
  }

  if (el.type === 'text') {
    const te = el as TextElement
    ctx.fillStyle = outline ? '#8a8a8a' : te.fill.type === 'solid' ? te.fill.color : '#000000'
    ctx.font = `${te.italic ? 'italic ' : ''}${te.fontWeight} ${te.fontSize}px ${te.fontFamily}, sans-serif`
    ctx.textBaseline = 'top'
    ctx.textAlign = te.align
    const ax = te.align === 'center' ? te.x + te.w / 2 : te.align === 'right' ? te.x + te.w : te.x
    const lines = te.text.split('\n')
    lines.forEach((ln, i) => ctx.fillText(ln, ax, te.y + i * te.fontSize * 1.25))
    ctx.textAlign = 'left'
    return
  }

  const p2d = elPath2D(el)
  if (!p2d) return

  if (outline) {
    // Wireframe: geometry only, uniform hairline - invaluable to inspect stacking.
    ctx.strokeStyle = '#8a8a8a'
    ctx.lineWidth = 1 / zoom
    ctx.setLineDash([])
    ctx.globalAlpha = 1
    ctx.stroke(p2d)
    return
  }

  const fill = el.fill
  if (fill.type === 'solid') {
    ctx.fillStyle = fill.color
    ctx.globalAlpha = eff * (fill.opacity / 100)
    ctx.fill(p2d, fillRule(el))
  } else if (fill.type === 'linear-gradient') {
    const b = elBBox(el)
    const ang = ((fill.angle ?? 0) * Math.PI) / 180
    const cx = b.x + b.w / 2, cy = b.y + b.h / 2
    const dx = Math.cos(ang), dy = Math.sin(ang)
    const half = (Math.abs(dx) * b.w + Math.abs(dy) * b.h) / 2
    const g = ctx.createLinearGradient(cx - dx * half, cy - dy * half, cx + dx * half, cy + dy * half)
    const stops = [...fill.stops].sort((a, z) => a.position - z.position)
    for (const s of stops) g.addColorStop(Math.max(0, Math.min(1, s.position)), hexWithAlpha(s.color, s.opacity))
    ctx.fillStyle = g
    ctx.globalAlpha = eff
    ctx.fill(p2d, fillRule(el))
  } else if (fill.type === 'radial-gradient') {
    const b = elBBox(el)
    const cx = b.x + b.w / 2, cy = b.y + b.h / 2
    const g = ctx.createRadialGradient(cx, cy, 0, cx, cy, Math.max(b.w, b.h) / 2)
    const stops = [...fill.stops].sort((a, z) => a.position - z.position)
    for (const s of stops) g.addColorStop(Math.max(0, Math.min(1, s.position)), hexWithAlpha(s.color, s.opacity))
    ctx.fillStyle = g
    ctx.globalAlpha = eff
    ctx.fill(p2d, fillRule(el))
  }
  if (el.stroke && el.stroke.width > 0) {
    ctx.strokeStyle = el.stroke.color
    ctx.lineWidth   = el.stroke.width
    ctx.lineCap     = el.stroke.cap  ?? 'butt'
    ctx.lineJoin    = el.stroke.join ?? 'miter'
    ctx.miterLimit  = el.stroke.miterLimit ?? 10
    ctx.setLineDash((el.stroke.dashArray ?? []).map(d => d))
    ctx.globalAlpha = eff * (el.stroke.opacity / 100)
    ctx.stroke(p2d)
    ctx.setLineDash([])
  }
}

// ── Renderer ───────────────────────────────────────────────────────────────────
export interface ViewOptions {
  rulers:    boolean
  guidesOn:  boolean
  outline:   boolean
  tempGuide?: { type: 'h' | 'v'; position: number } | null
  // Live symmetry drawing mode: axes drawn through (cx,cy).
  symmetry?: { mode: 'v' | 'h' | 'vh' | 'radial'; count: number; cx: number; cy: number; rot?: number } | null
  // Tangent-snap contact point (outlines kissing).
  snapTouch?: { x: number; y: number } | null
}
export const RULER_PX = 18
export const GUIDE_COLOR = '#1ba7ff'

export function renderCanvas(
  ctx: CanvasRenderingContext2D,
  w: number, h: number,
  pageData: VectorPageData,
  cs: CanvasState,
  selectedIds: string[],
  dpr: number,
  marquee?: { x: number; y: number; w: number; h: number } | null,
  guides?: { vx: SnapGuide[]; hy: SnapGuide[] },
  grid?: { size: number; on: boolean },
  view?: ViewOptions,
  symBoxClone?: string | null,   // clicked symmetry clone → draw its box on the clone
  hoverAngle?: { x: number; y: number; deg: number; a1: number; a2: number } | null,   // corner angle readout
  mode: 'full' | 'scene' | 'overlays' = 'full',
) {
  // Split rendering: the SCENE (bg + artboards + grid + elements) is expensive to
  // rasterise and rarely changes, so doRender caches it to an offscreen bitmap and
  // only repaints OVERLAYS (selection / hover / marquee / guides / rulers) on top for
  // interactive gestures that leave the artwork untouched.
  const drawScene = mode !== 'overlays'
  const drawOv = mode !== 'scene'
  ctx.save()
  ctx.imageSmoothingQuality = 'high'   // crisper downscaling of raster images
  ctx.scale(dpr, dpr)

  if (drawScene) {
    ctx.fillStyle = C.bg
    ctx.fillRect(0, 0, w, h)
  }

  ctx.save()
  ctx.translate(cs.panX, cs.panY)
  if (cs.rot) ctx.rotate(cs.rot)
  ctx.scale(cs.zoom, cs.zoom)

  if (drawScene) {
  // Artboards
  for (const ab of pageData.artboards) {
    ctx.save()
    ctx.shadowColor = 'rgba(0,0,0,0.5)'
    ctx.shadowBlur  = 20
    ctx.shadowOffsetY = 4
    if (ab.background === 'transparent') {
      // Checkerboard so transparency reads at a glance.
      ctx.fillStyle = '#ffffff'
      ctx.fillRect(ab.x, ab.y, ab.width, ab.height)
      ctx.shadowColor = 'transparent'
      ctx.fillStyle = '#e2e2e2'
      const sq = Math.max(8 / cs.zoom, 8)
      ctx.save()
      ctx.beginPath(); ctx.rect(ab.x, ab.y, ab.width, ab.height); ctx.clip()
      for (let gy = 0; gy * sq < ab.height; gy++)
        for (let gx = gy % 2; gx * sq < ab.width; gx += 2)
          ctx.fillRect(ab.x + gx * sq, ab.y + gy * sq, sq, sq)
      ctx.restore()
    } else {
      ctx.fillStyle = ab.background === 'white' ? '#ffffff' : ab.background
      ctx.fillRect(ab.x, ab.y, ab.width, ab.height)
    }
    ctx.restore()
    ctx.fillStyle   = '#999'
    ctx.font        = `${12 / cs.zoom}px Inter, sans-serif`
    ctx.textBaseline = 'bottom'
    ctx.fillText(ab.name, ab.x, ab.y - 4 / cs.zoom)
  }

  // Optional grid (clipped to each artboard so it reads as page guides).
  if (grid?.on && grid.size > 0) {
    ctx.save()
    ctx.strokeStyle = 'rgba(120,120,140,0.18)'
    ctx.lineWidth = 1 / cs.zoom
    for (const ab of pageData.artboards) {
      ctx.beginPath()
      for (let gx = ab.x; gx <= ab.x + ab.width + 0.5; gx += grid.size) { ctx.moveTo(gx, ab.y); ctx.lineTo(gx, ab.y + ab.height) }
      for (let gy = ab.y; gy <= ab.y + ab.height + 0.5; gy += grid.size) { ctx.moveTo(ab.x, gy); ctx.lineTo(ab.x + ab.width, gy) }
      ctx.stroke()
    }
    ctx.restore()
  }

  // Elements - depth-first tree order, with cascaded (parent×child) opacity.
  // Clip scopes (clipping-mask groups) translate to save/clip/restore pairs.
  for (const entry of renderOrder(pageData.elements)) {
    if ('clipEnter' in entry) { ctx.save(); ctx.clip(worldClipPath(entry.clipEnter), 'nonzero'); continue }
    if ('clipExit' in entry)  { ctx.restore(); continue }
    ctx.save()
    ctx.globalAlpha = entry.alpha
    paintElement(ctx, entry.el, entry.alpha, cs.zoom, view?.outline ?? false)
    ctx.restore()
  }
  }

  if (drawOv) {
  // Selection boxes
  for (const id of selectedIds) {
    const el = pageData.elements.find(e => e.id === id)
    if (!el) continue
    // A clicked symmetry clone shows its selection box on the CLONE, even though its
    // (hidden) source is what actually sits in `selectedIds` and gets edited. We draw
    // the SOURCE's box under the clone's forward isometry (reflected clones bake their
    // rotation into points, so their own bbox+angle can't reproduce a hugging box).
    const proxyClone = symBoxClone && el.type !== 'group' && el.type !== 'symmetry'
      ? pageData.elements.find(c => c.id === symBoxClone && c.symOf === el.id) : null
    // Distinct selection colour: VECTOR object (free path, editable with the
    // pen) in magenta; parametric SHAPE (rect/ellipse/polygon/star) in blue.
    const isVector = el.type === 'path' && !(el as PathElement).shape
    const isCont = el.type === 'group' || el.type === 'symmetry'
    const selColor = el.type === 'symmetry' ? '#b16ee8' : isVector ? '#d6249f' : C.handle
    // Containers select as a unit: an ORIENTED box (tilts with the symmetry rotation)
    // encloses the whole subtree.
    const ob = isCont ? orientedContainerBox(pageData.elements, el) : null
    const { x: bx, y: by, w: bw, h: bh } = ob
      ? { x: ob.lx, y: ob.ly, w: ob.lw, h: ob.lh }
      : (isCont ? (groupBBox(pageData.elements, el.id) ?? elBBox(el)) : elBBox(el))
    ctx.save()
    if (proxyClone) {
      const cont = pageData.elements.find(e => e.id === proxyClone.parentId)
      if (cont && cont.type === 'symmetry') applySymCloneForward(ctx, cont as SymmetryElement, proxyClone.symIdx!)
    }
    if (ob && ob.ang) {
      ctx.translate(ob.px, ob.py)
      ctx.rotate(ob.ang * Math.PI / 180)
      ctx.translate(-ob.px, -ob.py)
    } else if (!isCont && el.rotation !== 0) {
      const cx = bx + bw / 2, cy = by + bh / 2
      ctx.translate(cx, cy)
      ctx.rotate(el.rotation * Math.PI / 180)
      ctx.translate(-cx, -cy)
    }
    ctx.strokeStyle = selColor
    ctx.lineWidth   = 1.5 / cs.zoom
    ctx.setLineDash([])
    ctx.strokeRect(bx - 1 / cs.zoom, by - 1 / cs.zoom, bw + 2 / cs.zoom, bh + 2 / cs.zoom)

    const hSz = 6 / cs.zoom
    // All 8 handles (corners + edge midpoints) - containers resize their whole subtree.
    const handles = [
      [bx, by], [bx + bw / 2, by], [bx + bw, by],
      [bx, by + bh / 2],             [bx + bw, by + bh / 2],
      [bx, by + bh], [bx + bw / 2, by + bh], [bx + bw, by + bh],
    ]
    ctx.fillStyle   = '#fff'
    ctx.strokeStyle = selColor
    ctx.lineWidth   = 1.5 / cs.zoom
    handles.forEach(([hx, hy]) => {
      ctx.fillRect(hx - hSz / 2, hy - hSz / 2, hSz, hSz)
      ctx.strokeRect(hx - hSz / 2, hy - hSz / 2, hSz, hSz)
    })
    // Rotation handle (single selection)
    if (selectedIds.length === 1) {
      const rhx = bx + bw / 2, rhy = by - 22 / cs.zoom
      ctx.beginPath(); ctx.moveTo(bx + bw / 2, by); ctx.lineTo(rhx, rhy); ctx.stroke()
      ctx.beginPath(); ctx.arc(rhx, rhy, 4 / cs.zoom, 0, Math.PI * 2)
      ctx.fillStyle = '#fff'; ctx.fill(); ctx.stroke()
    }
    // Corner-radius handle (rect + roundable parametric shapes, single selection).
    if (selectedIds.length === 1 && (el.type === 'rect' || (el.type === 'path' && isRoundableShape((el as PathElement).shape)))) {
      const rh = radiusHandleLocal(el, cs.zoom)
      if (rh) {
        ctx.beginPath(); ctx.arc(rh.hx, rh.hy, hSz * 0.7, 0, Math.PI * 2)
        ctx.fillStyle = '#fff'; ctx.fill()
        ctx.strokeStyle = selColor; ctx.lineWidth = 1.5 / cs.zoom; ctx.stroke()
      }
    }
    ctx.restore()
  }

  // Marquee selection rectangle
  if (marquee) {
    ctx.save()
    ctx.fillStyle = C.accent + '22'; ctx.strokeStyle = C.accent
    ctx.lineWidth = 1 / cs.zoom; ctx.setLineDash([4 / cs.zoom, 3 / cs.zoom])
    ctx.fillRect(marquee.x, marquee.y, marquee.w, marquee.h)
    ctx.strokeRect(marquee.x, marquee.y, marquee.w, marquee.h)
    ctx.restore()
  }

  // User guides (cyan) + the guide currently being dragged out of a ruler.
  if (view?.guidesOn !== false) {
    const span = 100000
    ctx.save()
    ctx.strokeStyle = GUIDE_COLOR
    ctx.lineWidth = 1 / cs.zoom
    ctx.setLineDash([])
    ctx.beginPath()
    for (const g of pageData.guides ?? []) {
      if (g.type === 'v') { ctx.moveTo(g.position, -span); ctx.lineTo(g.position, span) }
      else                { ctx.moveTo(-span, g.position); ctx.lineTo(span, g.position) }
    }
    ctx.stroke()
    if (view?.tempGuide) {
      ctx.setLineDash([6 / cs.zoom, 4 / cs.zoom])
      ctx.beginPath()
      const tg = view.tempGuide
      if (tg.type === 'v') { ctx.moveTo(tg.position, -span); ctx.lineTo(tg.position, span) }
      else                 { ctx.moveTo(-span, tg.position); ctx.lineTo(span, tg.position) }
      ctx.stroke()
      ctx.setLineDash([])
    }
    ctx.restore()
  }

  // Live-symmetry axes (dashed accent) through the artboard centre.
  if (view?.symmetry) {
    const { mode, count, cx, cy, rot = 0 } = view.symmetry
    const span = 100000
    ctx.save()
    // Rotated frame: mirror axes / radial spokes turn about the centre.
    if (rot) { ctx.translate(cx, cy); ctx.rotate(rot * Math.PI / 180); ctx.translate(-cx, -cy) }
    ctx.strokeStyle = '#b16ee8'
    ctx.lineWidth = 1 / cs.zoom
    ctx.setLineDash([7 / cs.zoom, 5 / cs.zoom])
    ctx.beginPath()
    if (mode === 'v' || mode === 'vh') { ctx.moveTo(cx, -span); ctx.lineTo(cx, span) }
    if (mode === 'h' || mode === 'vh') { ctx.moveTo(-span, cy); ctx.lineTo(span, cy) }
    if (mode === 'radial') {
      const n = Math.max(2, count)
      for (let k = 0; k < n; k++) {
        const a = (k * 2 * Math.PI) / n - Math.PI / 2
        ctx.moveTo(cx, cy); ctx.lineTo(cx + Math.cos(a) * span, cy + Math.sin(a) * span)
      }
    }
    ctx.stroke()
    ctx.setLineDash([])
    // Centre HANDLE (draggable): filled disc + ring.
    ctx.beginPath(); ctx.arc(cx, cy, 5 / cs.zoom, 0, Math.PI * 2)
    ctx.fillStyle = '#ffffff'; ctx.fill()
    ctx.lineWidth = 1.6 / cs.zoom; ctx.stroke()
    ctx.beginPath(); ctx.arc(cx, cy, 1.8 / cs.zoom, 0, Math.PI * 2)
    ctx.fillStyle = '#b16ee8'; ctx.fill()
    ctx.restore()
  }

  // Tangent-snap contact marker: a small ring where the two outlines kiss.
  if (view?.snapTouch) {
    const { x, y } = view.snapTouch
    ctx.save()
    ctx.strokeStyle = '#12b76a'; ctx.lineWidth = 1.6 / cs.zoom
    ctx.beginPath(); ctx.arc(x, y, 4 / cs.zoom, 0, Math.PI * 2); ctx.stroke()
    ctx.fillStyle = '#12b76a'
    ctx.beginPath(); ctx.arc(x, y, 1.4 / cs.zoom, 0, Math.PI * 2); ctx.fill()
    ctx.restore()
  }

  // Smart alignment + distance overlays (Affinity-style, green). The MAGNETISM
  // line (alignment axis) is thick; the DISTANCE line (measured gap) is thin.
  if (guides && (guides.vx.length || guides.hy.length)) {
    ctx.save()
    ctx.setLineDash([])
    const z = cs.zoom
    const GREEN = '#12b76a'
    const thick = 2 / z, thin = 0.85 / z, tick = 4 / z, span = 100000
    const fmt = (n: number) => (Math.round(n * 10) / 10).toString().replace('.', ',')
    // Draws one axis-aligned snap guide. `axis` = orientation of the alignment
    // line ('x' → vertical line at coord; 'y' → horizontal line at coord).
    const drawGuide = (axis: 'x' | 'y', g: SnapGuide) => {
      const c = g.coord
      ctx.strokeStyle = GREEN
      if (g.a && g.b) {
        // MAGNETISM line = thick, but drawn only OVER each box (never across the
        // gap) so the empty span carries only the thin distance line, like Affinity.
        const aLo = axis === 'x' ? g.a.y : g.a.x, aHi = aLo + (axis === 'x' ? g.a.h : g.a.w)
        const bLo = axis === 'x' ? g.b.y : g.b.x, bHi = bLo + (axis === 'x' ? g.b.h : g.b.w)
        ctx.lineWidth = thick
        ctx.beginPath()
        if (axis === 'x') { ctx.moveTo(c, aLo); ctx.lineTo(c, aHi); ctx.moveTo(c, bLo); ctx.lineTo(c, bHi) }
        else              { ctx.moveTo(aLo, c); ctx.lineTo(aHi, c); ctx.moveTo(bLo, c); ctx.lineTo(bHi, c) }
        ctx.stroke()
        // Distance line inside the gap (thin) + end ticks + numeric label.
        const gap = axisGap(g.a, g.b, axis === 'x' ? 'y' : 'x')
        if (gap.dist > 0.05) {
          ctx.lineWidth = thin
          ctx.beginPath()
          if (axis === 'x') {
            ctx.moveTo(c, gap.from); ctx.lineTo(c, gap.to)
            ctx.moveTo(c - tick, gap.from); ctx.lineTo(c + tick, gap.from)
            ctx.moveTo(c - tick, gap.to);   ctx.lineTo(c + tick, gap.to)
          } else {
            ctx.moveTo(gap.from, c); ctx.lineTo(gap.to, c)
            ctx.moveTo(gap.from, c - tick); ctx.lineTo(gap.from, c + tick)
            ctx.moveTo(gap.to, c - tick);   ctx.lineTo(gap.to, c + tick)
          }
          ctx.stroke()
          // Label at the gap midpoint, drawn at constant screen size. For a vertical
          // magnetism line the text is rotated to read bottom-to-top (Affinity style).
          const mid = (gap.from + gap.to) / 2
          const label = fmt(gap.dist)
          ctx.save()
          ctx.font = `${9 / z}px system-ui, sans-serif`
          ctx.lineJoin = 'round'
          if (axis === 'x') {
            ctx.translate(c + 3 / z, mid); ctx.rotate(-Math.PI / 2)
            ctx.textAlign = 'center'; ctx.textBaseline = 'top'
          } else {
            ctx.translate(mid, c - 4 / z)
            ctx.textAlign = 'center'; ctx.textBaseline = 'bottom'
          }
          ctx.lineWidth = 2.5 / z
          ctx.strokeStyle = '#ffffff'
          ctx.strokeText(label, 0, 0)
          ctx.fillStyle = GREEN
          ctx.fillText(label, 0, 0)
          ctx.restore()
          ctx.strokeStyle = GREEN
        }
      } else {
        // Guide/grid/edge snap with no paired object → thin full-bleed line.
        ctx.lineWidth = thin
        ctx.beginPath()
        if (axis === 'x') { ctx.moveTo(c, -span); ctx.lineTo(c, span) } else { ctx.moveTo(-span, c); ctx.lineTo(span, c) }
        ctx.stroke()
      }
    }
    for (const g of guides.vx) drawGuide('x', g)
    for (const g of guides.hy) drawGuide('y', g)
    ctx.restore()
  }

  // Corner angle readout (hover): a small pill near the hovered vertex. Screen-constant
  // size via 1/zoom scaling; a right-angle corner is tinted green as an at-a-glance cue.
  if (hoverAngle) {
    const z = cs.zoom
    ctx.save()
    // Reset any inherited paint state (a prior element's blend/alpha/dash could otherwise
    // suppress these fills) before drawing the overlay.
    ctx.globalAlpha = 1
    ctx.globalCompositeOperation = 'source-over'
    ctx.setLineDash([])
    const label = `${hoverAngle.deg.toFixed(1)}°`
    const square = Math.abs(hoverAngle.deg - 90) < 0.15
    // Angle annotation: arms along both edges, then a right-angle square for 90° or an
    // arc spanning the interior angle otherwise. Every stroke gets a white CASING drawn
    // underneath so the coloured core stays visible over same-hue backgrounds (the white
    // separates it from a coloured fill; the coloured core stands out over white). Fully
    // automatic - no need to sample the background colour.
    const vx = hoverAngle.x, vy = hoverAngle.y, a1 = hoverAngle.a1, a2 = hoverAngle.a2
    const arm = 34 / z, rad = 18 / z
    const d1x = Math.cos(a1), d1y = Math.sin(a1), d2x = Math.cos(a2), d2y = Math.sin(a2)
    // Match the readout's colour code: green for a right angle, magenta otherwise.
    const angColor = square ? '#22a05a' : '#d6249f'
    ctx.lineCap = 'round'; ctx.lineJoin = 'round'
    const arms = new Path2D()
    arms.moveTo(vx, vy); arms.lineTo(vx + arm * d1x, vy + arm * d1y)
    arms.moveTo(vx, vy); arms.lineTo(vx + arm * d2x, vy + arm * d2y)
    const marker = new Path2D()
    if (square) {
      marker.moveTo(vx + rad * d1x, vy + rad * d1y)
      marker.lineTo(vx + rad * (d1x + d2x), vy + rad * (d1y + d2y))
      marker.lineTo(vx + rad * d2x, vy + rad * d2y)
    } else {
      let delta = a2 - a1                    // signed sweep of the interior angle
      while (delta <= -Math.PI) delta += 2 * Math.PI
      while (delta > Math.PI) delta -= 2 * Math.PI
      const steps = 24
      for (let i = 0; i <= steps; i++) {
        const a = a1 + (delta * i) / steps
        const px = vx + rad * Math.cos(a), py = vy + rad * Math.sin(a)
        if (i === 0) marker.moveTo(px, py); else marker.lineTo(px, py)
      }
    }
    ctx.strokeStyle = 'rgba(255,255,255,0.92)'; ctx.lineWidth = 3.6 / z   // casing
    ctx.stroke(arms); ctx.stroke(marker)
    ctx.strokeStyle = angColor; ctx.lineWidth = 1.5 / z                   // coloured core
    ctx.stroke(arms); ctx.stroke(marker)
    ctx.font = `${11 / z}px Inter, system-ui, sans-serif`
    ctx.textAlign = 'left'; ctx.textBaseline = 'middle'
    const padX = 5 / z, tw = ctx.measureText(label).width
    const bx = hoverAngle.x + 11 / z, by = hoverAngle.y - 11 / z
    const bw = tw + padX * 2, bh = 15 / z, rr = 4 / z
    // Pill: white casing outline (separates it from a same-hue fill) + colour-coded body.
    ctx.beginPath(); ctx.roundRect(bx, by - bh / 2, bw, bh, rr)
    ctx.lineWidth = 3 / z; ctx.strokeStyle = 'rgba(255,255,255,0.92)'; ctx.stroke()
    ctx.fillStyle = square ? 'rgba(24,150,84,0.97)' : 'rgba(20,20,24,0.95)'; ctx.fill()
    ctx.fillStyle = '#ffffff'
    ctx.fillText(label, bx + padX, by + 0.5 / z)
    // Marker dot on the vertex: white halo ring + coloured centre → visible on any fill.
    ctx.beginPath(); ctx.arc(vx, vy, 4.4 / z, 0, Math.PI * 2)
    ctx.fillStyle = 'rgba(255,255,255,0.95)'; ctx.fill()
    ctx.beginPath(); ctx.arc(vx, vy, 2.6 / z, 0, Math.PI * 2)
    ctx.fillStyle = angColor; ctx.fill()
    ctx.restore()
  }
  }

  ctx.restore()

  // Rulers - screen-space strips with adaptive world-unit ticks. Drawn last so
  // they overlay the content. Skipped while the view is rotated (ticks would lie).
  if (drawOv && view?.rulers && !cs.rot) {
    const R = RULER_PX
    ctx.save()
    ctx.fillStyle = '#232323'
    ctx.fillRect(0, 0, w, R)
    ctx.fillRect(0, 0, R, h)
    ctx.strokeStyle = '#3a3a3a'
    ctx.lineWidth = 1
    ctx.beginPath()
    ctx.moveTo(0, R + 0.5); ctx.lineTo(w, R + 0.5)
    ctx.moveTo(R + 0.5, 0); ctx.lineTo(R + 0.5, h)
    ctx.stroke()
    // Pick a world step so labelled ticks sit ≥ 55 px apart on screen.
    const steps = [1, 2, 5, 10, 25, 50, 100, 250, 500, 1000, 2500, 5000, 10000]
    const step = steps.find(s => s * cs.zoom >= 55) ?? 25000
    const minor = step / 5
    ctx.fillStyle = '#8d8d8d'
    ctx.strokeStyle = '#555'
    ctx.font = '9px Inter, sans-serif'
    ctx.textBaseline = 'top'
    // Horizontal ruler
    const wx0 = (R - cs.panX) / cs.zoom, wx1 = (w - cs.panX) / cs.zoom
    ctx.beginPath()
    for (let x = Math.floor(wx0 / minor) * minor; x <= wx1; x += minor) {
      const sx = cs.panX + x * cs.zoom
      const major = Math.abs(x / step - Math.round(x / step)) < 1e-6
      ctx.moveTo(sx + 0.5, major ? 4 : 12); ctx.lineTo(sx + 0.5, R)
      if (major) ctx.fillText(String(Math.round(x)), sx + 3, 2)
    }
    ctx.stroke()
    // Vertical ruler (labels rotated 90°)
    const wy0 = (R - cs.panY) / cs.zoom, wy1 = (h - cs.panY) / cs.zoom
    ctx.beginPath()
    for (let y = Math.floor(wy0 / minor) * minor; y <= wy1; y += minor) {
      const sy = cs.panY + y * cs.zoom
      const major = Math.abs(y / step - Math.round(y / step)) < 1e-6
      ctx.moveTo(major ? 4 : 12, sy + 0.5); ctx.lineTo(R, sy + 0.5)
      if (major) {
        ctx.save()
        ctx.translate(2, sy + 3)
        ctx.rotate(Math.PI / 2)
        ctx.fillText(String(Math.round(y)), 0, -9)
        ctx.restore()
      }
    }
    ctx.stroke()
    // Corner square
    ctx.fillStyle = '#232323'
    ctx.fillRect(0, 0, R, R)
    ctx.restore()
  }

  ctx.restore()
}

// ── Pen overlay renderer ───────────────────────────────────────────────────────
export function drawPenOverlay(
  ctx: CanvasRenderingContext2D,
  pen: PenProgress,
  cs: CanvasState,
  dpr: number,
) {
  ctx.save()
  ctx.scale(dpr, dpr)
  ctx.save()
  ctx.translate(cs.panX, cs.panY)
  if (cs.rot) ctx.rotate(cs.rot)
  ctx.scale(cs.zoom, cs.zoom)

  const pts   = pen.points
  const mouse = pen.mousePos
  const lw    = 1.5 / cs.zoom

  // Draw committed path segments
  if (pts.length >= 2) {
    ctx.strokeStyle = C.accent
    ctx.lineWidth   = lw
    ctx.setLineDash([])
    buildPathShape(ctx, pts, false)
    ctx.stroke()
  }

  // Preview segment from last point to mouse
  if (mouse && pts.length >= 1) {
    const last = pts[pts.length - 1]
    ctx.strokeStyle = C.accent + '80'
    ctx.lineWidth   = lw
    ctx.setLineDash([4 / cs.zoom, 4 / cs.zoom])
    ctx.beginPath()
    ctx.moveTo(last.x, last.y)
    const cp1x = last.hOut ? last.x + last.hOut[0] : last.x
    const cp1y = last.hOut ? last.y + last.hOut[1] : last.y
    ctx.bezierCurveTo(cp1x, cp1y, mouse.x, mouse.y, mouse.x, mouse.y)
    ctx.stroke()
    ctx.setLineDash([])
  }

  // Handle arms and handle dots
  for (const pt of pts) {
    const armLw = lw * 0.6
    const hDot  = 3 / cs.zoom
    if (pt.hOut) {
      ctx.strokeStyle = '#aaaaaa'
      ctx.lineWidth   = armLw
      ctx.beginPath()
      ctx.moveTo(pt.x, pt.y)
      ctx.lineTo(pt.x + pt.hOut[0], pt.y + pt.hOut[1])
      ctx.stroke()
      ctx.fillStyle = C.accent
      ctx.beginPath()
      ctx.arc(pt.x + pt.hOut[0], pt.y + pt.hOut[1], hDot, 0, Math.PI * 2)
      ctx.fill()
    }
    if (pt.hIn) {
      ctx.strokeStyle = '#aaaaaa'
      ctx.lineWidth   = armLw
      ctx.beginPath()
      ctx.moveTo(pt.x, pt.y)
      ctx.lineTo(pt.x + pt.hIn[0], pt.y + pt.hIn[1])
      ctx.stroke()
      ctx.fillStyle = C.accent
      ctx.beginPath()
      ctx.arc(pt.x + pt.hIn[0], pt.y + pt.hIn[1], hDot, 0, Math.PI * 2)
      ctx.fill()
    }
  }

  // Anchor point squares + first-point close affordance
  const ancSz = 4 / cs.zoom
  for (let i = 0; i < pts.length; i++) {
    const pt = pts[i]
    const isFirst  = i === 0
    const nearFirst = isFirst && mouse &&
      Math.hypot(mouse.x - pt.x, mouse.y - pt.y) < 12 / cs.zoom

    ctx.fillStyle   = nearFirst ? C.accent + '40' : '#ffffff'
    ctx.strokeStyle = C.accent
    ctx.lineWidth   = lw
    ctx.beginPath()
    ctx.rect(pt.x - ancSz / 2, pt.y - ancSz / 2, ancSz, ancSz)
    ctx.fill()
    ctx.stroke()

    if (isFirst && pts.length >= 2) {
      ctx.strokeStyle = nearFirst ? C.accent : C.accent + '50'
      ctx.lineWidth   = lw * 0.7
      ctx.beginPath()
      ctx.arc(pt.x, pt.y, 9 / cs.zoom, 0, Math.PI * 2)
      ctx.stroke()
    }
  }

  ctx.restore()
  ctx.restore()
}

// ── Freehand capture overlay (live pencil / brush preview) ─────────────────────
export function drawFreehandOverlay(
  ctx: CanvasRenderingContext2D,
  samples: { x: number; y: number }[],
  cs: CanvasState,
  dpr: number,
  width: number,
  color: string,
) {
  if (samples.length < 2) return
  ctx.save()
  ctx.scale(dpr, dpr)
  ctx.translate(cs.panX, cs.panY)
  if (cs.rot) ctx.rotate(cs.rot)
  ctx.scale(cs.zoom, cs.zoom)
  ctx.strokeStyle = color
  ctx.globalAlpha = 0.9
  ctx.lineWidth = width
  ctx.lineCap = 'round'
  ctx.lineJoin = 'round'
  ctx.beginPath()
  ctx.moveTo(samples[0].x, samples[0].y)
  for (let i = 1; i < samples.length; i++) ctx.lineTo(samples[i].x, samples[i].y)
  ctx.stroke()
  ctx.restore()
}

// ── Node-editing (direct selection) overlay & hit-testing ───────────────────────
export type NodeHit = { kind: 'anchor' | 'in' | 'out'; index: number }

export function hitNode(path: PathElement, px: number, py: number, zoom: number): NodeHit | null {
  const tol = 6 / zoom
  // Handles take priority over anchors (they sit further out and are smaller).
  for (let i = 0; i < path.points.length; i++) {
    const p = path.points[i]
    if (p.hOut && Math.hypot(px - (p.x + p.hOut[0]), py - (p.y + p.hOut[1])) <= tol) return { kind: 'out', index: i }
    if (p.hIn  && Math.hypot(px - (p.x + p.hIn[0]),  py - (p.y + p.hIn[1]))  <= tol) return { kind: 'in',  index: i }
  }
  for (let i = 0; i < path.points.length; i++) {
    const p = path.points[i]
    if (Math.hypot(px - p.x, py - p.y) <= tol + 1 / zoom) return { kind: 'anchor', index: i }
  }
  return null
}

export function renderNodeOverlay(
  ctx: CanvasRenderingContext2D,
  path: PathElement,
  cs: CanvasState,
  dpr: number,
  selIdx: number[],
  dim = false,   // symmetry clone overlay: editable but drawn faded to read as a mirror
) {
  ctx.save()
  ctx.globalAlpha = dim ? 0.5 : 1
  ctx.scale(dpr, dpr)
  ctx.translate(cs.panX, cs.panY)
  if (cs.rot) ctx.rotate(cs.rot)
  ctx.scale(cs.zoom, cs.zoom)
  // Apply the element's own rotation (same transform as the fill rendering)
  // so the node overlay matches the displayed shape exactly.
  if (path.rotation) {
    const cx = path.x + path.w / 2, cy = path.y + path.h / 2
    ctx.translate(cx, cy)
    ctx.rotate((path.rotation * Math.PI) / 180)
    ctx.translate(-cx, -cy)
  }
  const lw = 1.2 / cs.zoom
  // Path outline
  ctx.strokeStyle = C.accent
  ctx.lineWidth = lw
  ctx.setLineDash([])
  buildPathShape(ctx, path.points, path.closed)
  ctx.stroke()
  // Handle arms + dots
  const hd = 3 / cs.zoom
  for (let i = 0; i < path.points.length; i++) {
    const p = path.points[i]
    for (const h of [p.hIn, p.hOut]) {
      if (!h) continue
      ctx.strokeStyle = '#8aa9c9'; ctx.lineWidth = lw * 0.7
      ctx.beginPath(); ctx.moveTo(p.x, p.y); ctx.lineTo(p.x + h[0], p.y + h[1]); ctx.stroke()
      ctx.fillStyle = '#fff'; ctx.strokeStyle = C.accent; ctx.lineWidth = lw
      ctx.beginPath(); ctx.arc(p.x + h[0], p.y + h[1], hd, 0, Math.PI * 2); ctx.fill(); ctx.stroke()
    }
  }
  // Anchors (selected one filled accent)
  const a = 4 / cs.zoom
  for (let i = 0; i < path.points.length; i++) {
    const p = path.points[i]
    ctx.fillStyle = selIdx.includes(i) ? C.accent : '#fff'
    ctx.strokeStyle = C.accent; ctx.lineWidth = lw
    ctx.beginPath(); ctx.rect(p.x - a, p.y - a, a * 2, a * 2); ctx.fill(); ctx.stroke()
  }
  ctx.restore()
}

// ── Gradient editing overlay (line + endpoint handles + draggable stops) ────────
export function drawGradientOverlay(ctx: CanvasRenderingContext2D, el: VectorElement, cs: CanvasState, dpr: number) {
  const gl = gradientLine(el)
  if (!gl) return
  const f = el.fill
  if (f.type !== 'linear-gradient' && f.type !== 'radial-gradient') return
  ctx.save()
  ctx.scale(dpr, dpr)
  ctx.translate(cs.panX, cs.panY)
  if (cs.rot) ctx.rotate(cs.rot)
  ctx.scale(cs.zoom, cs.zoom)
  const lw = 1.5 / cs.zoom
  // Gradient line (white halo + accent core for contrast over any fill).
  ctx.setLineDash([])
  ctx.lineCap = 'round'
  ctx.strokeStyle = 'rgba(0,0,0,0.45)'; ctx.lineWidth = lw * 3
  ctx.beginPath(); ctx.moveTo(gl.sx, gl.sy); ctx.lineTo(gl.ex, gl.ey); ctx.stroke()
  ctx.strokeStyle = '#fff'; ctx.lineWidth = lw
  ctx.beginPath(); ctx.moveTo(gl.sx, gl.sy); ctx.lineTo(gl.ex, gl.ey); ctx.stroke()
  // Endpoint discs.
  const r = 5 / cs.zoom
  for (const [hx, hy] of [[gl.sx, gl.sy], [gl.ex, gl.ey]] as [number, number][]) {
    ctx.beginPath(); ctx.arc(hx, hy, r, 0, Math.PI * 2)
    ctx.fillStyle = '#fff'; ctx.fill()
    ctx.strokeStyle = C.accent; ctx.lineWidth = lw * 1.2; ctx.stroke()
  }
  // Colour stops as diamonds painted in their own colour.
  const d = 4 / cs.zoom
  for (const s of f.stops) {
    const px = gl.sx + (gl.ex - gl.sx) * s.position
    const py = gl.sy + (gl.ey - gl.sy) * s.position
    ctx.save(); ctx.translate(px, py); ctx.rotate(Math.PI / 4)
    ctx.fillStyle = s.color; ctx.fillRect(-d, -d, 2 * d, 2 * d)
    ctx.strokeStyle = '#fff'; ctx.lineWidth = lw; ctx.strokeRect(-d, -d, 2 * d, 2 * d)
    ctx.restore()
  }
  ctx.restore()
}

// ── Canvas coordinate helpers ──────────────────────────────────────────────────
export function toCanvas(
  e: { clientX: number; clientY: number },
  rect: DOMRect,
  cs: CanvasState,
) {
  const dx = e.clientX - rect.left - cs.panX
  const dy = e.clientY - rect.top  - cs.panY
  // Inverse of: screen = pan + R(rot)·(zoom·world) → world = R(-rot)·(screen-pan)/zoom
  if (cs.rot) {
    const c = Math.cos(-cs.rot), s = Math.sin(-cs.rot)
    return { x: (c * dx - s * dy) / cs.zoom, y: (s * dx + c * dy) / cs.zoom }
  }
  return {
    x: dx / cs.zoom,
    y: dy / cs.zoom,
  }
}

export function hitHandle(el: VectorElement, cx: number, cy: number, zoom: number): number {
  const { x: bx, y: by, w: bw, h: bh } = elBBox(el)
  const hSz = 6 / zoom
  const handles = [
    [bx, by], [bx + bw / 2, by], [bx + bw, by],
    [bx, by + bh / 2],             [bx + bw, by + bh / 2],
    [bx, by + bh], [bx + bw / 2, by + bh], [bx + bw, by + bh],
  ]
  for (let i = 0; i < handles.length; i++) {
    const [hx, hy] = handles[i]
    if (Math.abs(cx - hx) <= hSz && Math.abs(cy - hy) <= hSz) return i
  }
  return -1
}